// SPDX-License-Identifier: AGPL-3.0-only
//! Checking every member before anything is extracted. Ports
//! `member_parts` and `plan` of `v2.0.0:desktop/zip_extraction.py`.
//!
//! All of these rules are checked before the staging folder exists, so a
//! refused archive leaves nothing behind:
//!
//! - ARC-014: a member path is relative and every segment is one plain
//!   name a Linux file system stores. Where the destination may not store
//!   it as it is ([`NameRules`]), the item gets a new name (see `rename`).
//! - ARC-015: no two members share a path, and no path is used as both a
//!   file and a folder. Names that differ only in case or Unicode
//!   normalisation are told apart by a number, except in a new folder on
//!   one of Linux's own file systems, so a folder that ignores case ends
//!   up with exactly the archive's contents.
//! - ARC-016: encrypted members, exotic compression and folders carrying
//!   data are refused. A symbolic link is extracted as a link when its
//!   target is relative and stays inside the extracted folder
//!   ([`check_link_target`]); every other link and every special file
//!   (FIFO, device, socket) is left out and named in
//!   [`ExtractionPlan::left_out`] rather than refusing the archive. A
//!   link is a leaf of the archive's paths even when it is left out, so
//!   a member below it (`link` and `link/x`) still refuses the archive
//!   and nothing is ever written through one.
//! - ARC-017: the [`ExtractionLimits`] against ZIP bombs.
//!
//! A ZIP and a 7z store a link's target as the link's data. It is not
//! read here but while the members are unpacked, in archive order with
//! the files (see `unpack`), so neither listing nor checking an archive
//! reads a member, and a link whose target turns out to be unsafe is
//! left out then.
//!
//! Copying items out of a ZIP (ARC-026) checks only the members it
//! copies, and takes only names every destination stores
//! ([`plan_selected`]): a link or a broken name elsewhere in the archive
//! does not stop the copy, and one the archive browser hides inside a
//! copied folder is left out and counted.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use super::limits::ExtractionLimits;
use super::rename::Renames;
use crate::archive::member_names::is_hidden_character;
use crate::archive::source::{MemberLink, OpenedArchive};
use crate::archive::zip::{MemberFileType, ZipMember};
use crate::archive::ArchiveError;
use crate::location::is_smb_location;
use crate::transfer::{forbids_windows_characters, stores_every_name, Cancellation, Node};

/// The longest member name, in characters.
const MAX_NAME_CHARS: usize = 4096;
/// The longest path segment, in UTF-8 bytes: the limit of Linux file
/// systems and SMB.
const MAX_SEGMENT_BYTES: usize = 255;
/// ARC-016: the longest link target read from a ZIP's or a 7z's data, in
/// bytes: Linux's `PATH_MAX`. A longer one is left out unread.
pub(in crate::archive) const MAX_LINK_TARGET_LEN: usize = 4096;
/// [`MAX_LINK_TARGET_LEN`] as a member size.
const MAX_LINK_TARGET_BYTES: u64 = MAX_LINK_TARGET_LEN as u64;

/// What an archive holds, as the Extract dialog summarises it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExtractionSummary {
    /// The files to extract, links included.
    pub file_count: usize,
    /// The folders to create, including those only implied by member
    /// paths.
    pub folder_count: usize,
    /// The uncompressed size of all files.
    pub unpacked_bytes: u64,
    /// The members of the archive, folder entries included.
    pub entry_count: usize,
    /// The members left out: of items copied out of the archive, those
    /// the archive browser hides (ARC-026); of an extraction, the links
    /// and special files [`super::ExtractedFolder::left_out`] names
    /// (ARC-016).
    pub left_out: usize,
    /// The symbolic links extracted (ARC-016).
    pub link_count: usize,
    /// Some extracted link would lead out of the archive's top folder
    /// if that folder became the output, so the output is never lifted
    /// (ARC-025).
    pub keeps_outer_folder: bool,
}

/// A member an extraction left out instead of refusing the archive
/// (ARC-016), named as the archive names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOutMember {
    /// Its path in the archive: `icons/apps/editor.svg`.
    pub name: String,
    /// Why it is not in the extracted folder.
    pub reason: LeftOutMemberReason,
}

/// Why an extraction left a member out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOutMemberReason {
    /// A symbolic link whose target is absolute or leads out of the
    /// extracted folder.
    UnsafeLink,
    /// A link whose target cannot be read safely: encrypted, longer than
    /// 4,096 bytes, compressed with a method the reader lacks or not
    /// text, a hard link, or a Windows link in a 7z.
    UnreadableLink,
    /// A FIFO, device or socket, which holds no data.
    SpecialFile,
    /// A link in an archive extracted into a folder that already exists,
    /// whose items could change where it leads (ARC-012).
    LinkIntoExistingFolder,
    /// A link to or through an item extracted under a new name
    /// ([`super::ExtractedFolder::renamed`]), which its target does not
    /// have.
    LinkToRenamedItem,
    /// A link to or through an item that was left out itself, such as
    /// another link.
    LinkToLeftOutItem,
    /// A link the destination could not create, such as a share that
    /// cannot store links.
    LinkNotCreated,
}

/// Whether a path is a file or a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathKind {
    /// A file, written from the member's data.
    File,
    /// A folder: a folder entry, or a folder a member path implies.
    Folder,
    /// A symbolic link to a place inside the extracted folder.
    Link,
}

impl PathKind {
    /// What `member` is: a folder entry, or a file.
    fn of(member: &ZipMember) -> Self {
        if member.is_directory() {
            PathKind::Folder
        } else {
            PathKind::File
        }
    }
}

/// Which names a destination stores as they are (ARC-014, ARC-015).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::archive) enum NameRules {
    /// Any destination: only names that local disks, SMB shares and
    /// Windows all keep, and none that differ only in case or Unicode
    /// normalisation.
    #[default]
    Portable,
    /// A destination known to be Windows' own: an SMB share, or a disk
    /// with FAT, exFAT or NTFS. As [`Self::Portable`], and an item whose
    /// name has another character Windows forbids (`*`, `?`, `"`, `<`,
    /// `>`, `|`) is renamed too.
    Windows,
    /// One of Linux's own file systems on this computer: a backslash, a
    /// colon, a dot or space at the end and Windows' device names are
    /// ordinary there, and names that differ in any byte are two names.
    /// A folder set to ignore case after all refuses the second one when
    /// it is created, as everything is created new, and the extraction is
    /// taken back (ARC-013).
    Linux,
}

impl NameRules {
    /// The rules of the file system `folder` is on. Another server, a
    /// device and a file system of another or an unknown type take
    /// [`Self::Portable`].
    pub(super) fn of(folder: &dyn Node, cancel: &Cancellation) -> Self {
        let uri = folder.uri();
        if is_smb_location(&uri) {
            return Self::Windows;
        }
        let is_local = uri.starts_with("file:");
        let filesystem = is_local.then(|| folder.filesystem(Some(cancel))).flatten();
        let kind = filesystem.and_then(|filesystem| filesystem.kind);
        if stores_every_name(kind.as_deref()) {
            Self::Linux
        } else if forbids_windows_characters(kind.as_deref()) {
            Self::Windows
        } else {
            Self::Portable
        }
    }

    /// `segment` as the destination compares names.
    fn key(self, segment: &str) -> String {
        match self {
            Self::Portable | Self::Windows => share_key(segment),
            Self::Linux => segment.to_owned(),
        }
    }
}

/// Where a planned link's target comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PlannedLink {
    /// A target the archive's headers record, which stays inside the
    /// extracted folder.
    Target(String),
    /// A ZIP's or a 7z's link, whose data is its target: read and
    /// checked while unpacking.
    InData,
}

/// One member that passed every check, with its path split into segments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PlannedMember {
    /// Its index in the archive's member list.
    pub(super) index: usize,
    /// The path it is extracted to; each segment is a safe name (ARC-014).
    pub(super) segments: Vec<String>,
    /// A folder entry, a file or a link.
    pub(super) kind: PathKind,
    /// Where a link's target comes from.
    pub(super) link_target: Option<PlannedLink>,
}

/// An archive that may be extracted: its members in archive order, its
/// summary, and the members left out with their indexes.
#[derive(Debug)]
pub(super) struct ExtractionPlan {
    pub(super) members: Vec<PlannedMember>,
    pub(super) summary: ExtractionSummary,
    pub(super) left_out: Vec<(usize, LeftOutMember)>,
    /// The paths of those members.
    pub(super) left_out_paths: HashSet<PathId>,
    /// The destination's rules, by which a link's target is checked while
    /// unpacking.
    pub(super) names: NameRules,
    /// The new names of the items the destination cannot store under
    /// their own.
    pub(super) renames: Renames,
}

/// What becomes of one member that passed the checks.
enum Disposition {
    /// It is extracted; a link with its target's source.
    Extracted(Option<PlannedLink>),
    /// It is left out, for this reason.
    LeftOut(LeftOutMemberReason),
}

/// Checks every member of `archive`, names each for a destination that
/// stores `names`, and summarises it (`plan`). Links that cannot be
/// extracted and special files are left out, and so is every link when
/// `into_existing` says the archive is extracted into a folder that
/// already exists.
///
/// # Errors
///
/// The first refusal of the rules in the module documentation, or
/// [`ArchiveError::Cancelled`].
pub(super) fn plan(
    archive: &OpenedArchive,
    names: NameRules,
    into_existing: bool,
    limits: &ExtractionLimits,
    cancel: &Cancellation,
) -> Result<ExtractionPlan, ArchiveError> {
    let members = archive.members();
    if members.len() > limits.max_entries {
        return Err(ArchiveError::TooManyEntries);
    }
    let mut paths = ArchivePaths::new(NameRules::Linux);
    let mut planned = Vec::with_capacity(members.len());
    let mut left_out = Vec::new();
    let mut left_out_paths = HashSet::new();
    let mut summary = ExtractionSummary {
        entry_count: members.len(),
        ..ExtractionSummary::default()
    };
    // ARC-017: every member counts towards the total, left out or not.
    let mut declared_bytes = 0u64;
    for (index, member) in members.iter().enumerate() {
        cancel.check()?;
        let (segments, kind, disposition) =
            member_plan(member, archive.link_of(index), into_existing, limits)?;
        declared_bytes = declared_bytes.saturating_add(member.size);
        if declared_bytes > limits.max_total_bytes {
            return Err(ArchiveError::ArchiveTooLarge);
        }
        let path = paths.add(&segments, kind)?;
        if paths.count() > limits.max_paths {
            return Err(ArchiveError::TooManyPaths);
        }
        match disposition {
            Disposition::Extracted(link_target) => {
                if kind != PathKind::Folder {
                    count_file(&mut summary, member.size, limits)?;
                }
                if kind == PathKind::Link {
                    summary.link_count += 1;
                }
                planned.push(PlannedMember {
                    index,
                    segments,
                    kind,
                    link_target,
                });
            }
            Disposition::LeftOut(reason) => {
                let name = member.name.trim_end_matches('/').to_owned();
                left_out.push((index, LeftOutMember { name, reason }));
                left_out_paths.extend(path);
                // The folders it is in are still made, as the archive
                // records them.
                if let Some((_, folders)) = segments.split_last().filter(|(_, folders)| !folders.is_empty()) {
                    planned.push(PlannedMember {
                        index,
                        segments: folders.to_vec(),
                        kind: PathKind::Folder,
                        link_target: None,
                    });
                }
            }
        }
    }
    summary.folder_count = paths.folder_count();
    summary.left_out = left_out.len();
    let renames = Renames::new(paths, &left_out_paths, names, into_existing, cancel)?;
    for member in &mut planned {
        renames.apply(&mut member.segments);
    }
    Ok(ExtractionPlan {
        members: planned,
        summary,
        left_out,
        left_out_paths,
        names,
        renames,
    })
}

/// The checked path of `member` in the archive, what kind of path it
/// takes, and whether it is extracted or left out. `link` says whether it
/// is a link and where its target is. What only some destinations store is
/// not refused here.
///
/// # Errors
///
/// The refusal of the first rule `member` breaks.
fn member_plan(
    member: &ZipMember,
    link: MemberLink<'_>,
    into_existing: bool,
    limits: &ExtractionLimits,
) -> Result<(Vec<String>, PathKind, Disposition), ArchiveError> {
    let names = NameRules::Linux;
    let file_type = member.file_type();
    let is_link = link != MemberLink::None || file_type == MemberFileType::Symlink;
    if is_link {
        let segments = link_segments(member, names, limits)?;
        // A link named like a folder (`link/`, a Windows folder link in a
        // 7z) is no folder to create and no name a link could take.
        let disposition = if member.name.ends_with('/') {
            Disposition::LeftOut(LeftOutMemberReason::UnreadableLink)
        } else if into_existing {
            Disposition::LeftOut(LeftOutMemberReason::LinkIntoExistingFolder)
        } else {
            match link {
                MemberLink::Target(target) if check_link_target(&segments, target, names) => {
                    Disposition::Extracted(Some(PlannedLink::Target(target.to_owned())))
                }
                MemberLink::Target(_) => Disposition::LeftOut(LeftOutMemberReason::UnsafeLink),
                MemberLink::TargetInData if is_readable_link(member) => {
                    Disposition::Extracted(Some(PlannedLink::InData))
                }
                MemberLink::TargetInData | MemberLink::None => {
                    Disposition::LeftOut(LeftOutMemberReason::UnreadableLink)
                }
            }
        };
        return Ok((segments, PathKind::Link, disposition));
    }
    if file_type == MemberFileType::Special {
        let segments = checked_segments(member, names, limits)?;
        check_limits(member, limits)?;
        let disposition = Disposition::LeftOut(LeftOutMemberReason::SpecialFile);
        return Ok((segments, PathKind::File, disposition));
    }
    let segments = member_segments(member, names, limits)?;
    Ok((segments, PathKind::of(member), Disposition::Extracted(None)))
}

/// ARC-016: true for a ZIP's or a 7z's link whose data may be read as its
/// target: not encrypted, compressed with a method the reader has, and
/// no longer than [`MAX_LINK_TARGET_BYTES`].
pub(in crate::archive) fn is_readable_link(member: &ZipMember) -> bool {
    !member.is_encrypted() && member.method_refusal().is_none() && member.size <= MAX_LINK_TARGET_BYTES
}

/// Checks the members at or below one of `selected` (path segments, as
/// the archive browser names them) and summarises them, for copying items
/// out of the archive (ARC-026). Members elsewhere are not looked at; a
/// member inside the selection that the browser hides (a link, a special
/// file, an unsafe name) is left out and counted; every other selected
/// member must pass every rule of [`plan`], or the copy is refused. Where
/// the copies end up is not known yet, so the names must be
/// [`NameRules::Portable`].
///
/// # Errors
///
/// The first refusal of the rules in the module documentation for a
/// copied member, or [`ArchiveError::Cancelled`].
pub(super) fn plan_selected(
    members: &[ZipMember],
    selected: &[Vec<String>],
    limits: &ExtractionLimits,
    cancel: &Cancellation,
) -> Result<ExtractionPlan, ArchiveError> {
    if members.len() > limits.max_entries {
        return Err(ArchiveError::TooManyEntries);
    }
    let names = NameRules::Portable;
    let mut paths = ArchivePaths::new(names);
    let mut planned = Vec::new();
    let mut summary = ExtractionSummary::default();
    for (index, member) in members.iter().enumerate() {
        cancel.check()?;
        if !is_selected(&member.name, selected) {
            continue;
        }
        if !crate::archive::browse::is_listable(member) {
            summary.left_out += 1;
            continue;
        }
        let segments = member_segments(member, names, limits)?;
        let kind = PathKind::of(member);
        paths.add(&segments, kind)?;
        if paths.count() > limits.max_paths {
            return Err(ArchiveError::TooManyPaths);
        }
        if kind == PathKind::File {
            count_file(&mut summary, member.size, limits)?;
        }
        planned.push(PlannedMember {
            index,
            segments,
            kind,
            link_target: None,
        });
    }
    summary.entry_count = planned.len();
    summary.folder_count = paths.folder_count();
    Ok(ExtractionPlan {
        members: planned,
        summary,
        left_out: Vec::new(),
        left_out_paths: HashSet::new(),
        names,
        renames: Renames::default(),
    })
}

/// Whether the member `name` is at or below one of `selected`, compared
/// segment by segment as the archive browser splits names.
fn is_selected(name: &str, selected: &[Vec<String>]) -> bool {
    let segments: Vec<&str> = name.trim_end_matches('/').split('/').collect();
    selected.iter().any(|chosen| {
        chosen.len() <= segments.len() && chosen.iter().zip(&segments).all(|(want, have)| want == have)
    })
}

/// ARC-017: adds a file of `size` bytes to the summary, refusing an archive
/// over the total size limit.
fn count_file(
    summary: &mut ExtractionSummary,
    size: u64,
    limits: &ExtractionLimits,
) -> Result<(), ArchiveError> {
    summary.file_count += 1;
    summary.unpacked_bytes = summary.unpacked_bytes.saturating_add(size);
    if summary.unpacked_bytes > limits.max_total_bytes {
        return Err(ArchiveError::ArchiveTooLarge);
    }
    Ok(())
}

/// The path segments of `member`, after checking its name, type and sizes
/// (`member_parts`).
///
/// # Errors
///
/// The refusal of the first rule `member` breaks.
fn member_segments(
    member: &ZipMember,
    names: NameRules,
    limits: &ExtractionLimits,
) -> Result<Vec<String>, ArchiveError> {
    let segments = checked_segments(member, names, limits)?;
    check_type(member)?;
    check_size(member, limits)?;
    Ok(segments)
}

/// The path segments of `member`, after checking its name and each
/// segment (ARC-014) and its depth (ARC-017).
fn checked_segments(
    member: &ZipMember,
    names: NameRules,
    limits: &ExtractionLimits,
) -> Result<Vec<String>, ArchiveError> {
    check_name(member, names)?;
    let segments: Vec<String> = member
        .name
        .trim_end_matches('/')
        .split('/')
        .map(str::to_owned)
        .collect();
    // ARC-017: deep nesting exhausts path lengths and recursive tools.
    if segments.len() > limits.max_depth {
        return Err(ArchiveError::NestingTooDeep);
    }
    for segment in &segments {
        check_segment(segment, names)?;
    }
    Ok(segments)
}

/// The path segments of the symbolic link `member`, after checking its
/// name as [`member_segments`] does, and its sizes against the limits.
/// Its type is not refused: it is a link. A link named like a folder
/// (`link/`) takes the path without the slash, a leaf as any link is.
/// Its target is checked by the caller.
///
/// # Errors
///
/// The refusal of the first rule `member` breaks.
fn link_segments(
    member: &ZipMember,
    names: NameRules,
    limits: &ExtractionLimits,
) -> Result<Vec<String>, ArchiveError> {
    let segments = checked_segments(member, names, limits)?;
    check_limits(member, limits)?;
    Ok(segments)
}

/// ARC-016: a link at path `segments` may point to `target` only when the
/// target stays inside the extracted folder however the links in it
/// resolve. It must be relative plain text; `.` is skipped; `..` may
/// only come first and may climb no higher than the extracted folder,
/// through the real folders that hold the link; then come plain names
/// only, so no `..` follows a name that could itself be a link. Each link
/// therefore leads to a place inside the folder, and so does any path
/// through it. Every name must also be one a member could have by the
/// rules `names` ([`check_segment`]: for [`NameRules::Portable`] no `...`,
/// trailing space or dot, colon or device name, and no backslash), and no
/// character may be hidden or reorder the text ([`is_hidden_character`]),
/// so the destination reads the target as it is written.
pub(in crate::archive) fn check_link_target(segments: &[String], target: &str, names: NameRules) -> bool {
    let is_plain_text = !target.is_empty()
        && target.chars().count() <= MAX_NAME_CHARS
        && !has_foreign_separator(target, names)
        && !target.chars().any(is_hidden_character);
    if !is_plain_text || target.starts_with('/') {
        return false;
    }
    let parent_depth = segments.len().saturating_sub(1);
    let mut climbs = 0usize;
    let mut has_descended = false;
    for component in target.split('/') {
        match component {
            // `.` stays where it is, so `./libx.so` or `.` is as safe as
            // the rest of the target.
            "." => {}
            ".." if !has_descended => climbs += 1,
            "" | ".." => return false,
            name if check_segment(name, names).is_err() => return false,
            _ => has_descended = true,
        }
    }
    climbs <= parent_depth
}

/// ARC-014: true for a path with a backslash where the destination could
/// read it as a folder separator. On Linux's own file systems it is a
/// character like any other: paths are only ever split at `/`.
fn has_foreign_separator(path: &str, names: NameRules) -> bool {
    names != NameRules::Linux && path.contains('\\')
}

/// ARC-014: the member name as a whole.
fn check_name(member: &ZipMember, names: NameRules) -> Result<(), ArchiveError> {
    let name = &member.name;
    // A NUL cuts the name Python's `zipfile` shows short of the name the
    // archive records: the member would be extracted under another name.
    let is_overlong = name.chars().count() > MAX_NAME_CHARS;
    if !member.has_unaltered_name() || name.is_empty() || is_overlong {
        return Err(ArchiveError::InvalidMemberName);
    }
    let has_control_character = name.chars().any(|character| character.is_ascii_control());
    // Absolute and Windows-style paths could escape the new folder.
    if name.starts_with('/') || has_foreign_separator(name, names) || has_control_character {
        return Err(ArchiveError::UnsafeMemberPath);
    }
    // `C:/x`, as a ZIP's or a 7z's `C:\x` is read, is absolute on Windows.
    if matches!(name.as_bytes(), [letter, b':', b'/', ..] if letter.is_ascii_alphabetic()) {
        return Err(ArchiveError::PathUnsafeForShares);
    }
    Ok(())
}

/// ARC-014: one path segment must be a plain name the destination stores
/// unchanged by the rules `names`.
pub(super) fn check_segment(segment: &str, names: NameRules) -> Result<(), ArchiveError> {
    // `..` and `.` would leave or re-enter a folder; an empty segment means
    // `//`. SMB and Windows drop trailing spaces and dots and read a colon
    // as a stream name and a backslash as a folder separator.
    let is_relative = matches!(segment, "" | "." | "..");
    let is_portable = names != NameRules::Linux;
    let is_altered_by_smb = is_portable && (segment.contains([':', '\\']) || segment.ends_with([' ', '.']));
    if is_relative || is_altered_by_smb || segment.len() > MAX_SEGMENT_BYTES {
        return Err(ArchiveError::PathUnsafeForShares);
    }
    if is_portable && crate::location::is_reserved_device_name(segment) {
        return Err(ArchiveError::ReservedDeviceName);
    }
    Ok(())
}

/// ARC-016: only plain files and folders, unencrypted or encrypted with
/// the traditional method the reader decrypts, with a compression method
/// the reader supports. The password itself is asked when the extraction
/// starts. Links and special files are left out before this is asked.
fn check_type(member: &ZipMember) -> Result<(), ArchiveError> {
    let is_link_or_special = match member.file_type() {
        MemberFileType::Unrecorded | MemberFileType::Regular => false,
        MemberFileType::Directory => !member.is_directory(),
        MemberFileType::Symlink | MemberFileType::Special | MemberFileType::Unknown => true,
    };
    if is_link_or_special {
        return Err(ArchiveError::UnsupportedItemType);
    }
    if let Some(refusal) = member.encryption_refusal().or_else(|| member.method_refusal()) {
        return Err(refusal);
    }
    Ok(())
}

/// ARC-016 and ARC-017: a folder carries no data, and a file is within the
/// per-member size and compression ratio limits.
fn check_size(member: &ZipMember, limits: &ExtractionLimits) -> Result<(), ArchiveError> {
    if member.is_directory() && member.size != 0 {
        return Err(ArchiveError::InconsistentSizes);
    }
    check_limits(member, limits)
}

/// ARC-017: any member, extracted or left out, is within the per-member
/// size and compression ratio limits.
fn check_limits(member: &ZipMember, limits: &ExtractionLimits) -> Result<(), ArchiveError> {
    let ratio_limit = member.compressed_size.max(1).saturating_mul(limits.max_ratio);
    if member.size > limits.max_member_bytes || member.size > ratio_limit {
        return Err(ArchiveError::MemberTooLarge);
    }
    Ok(())
}

/// The position of a path in [`ArchivePaths::paths`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct PathId(usize);

/// How a path is found: the folder it is in, and its last segment keyed
/// the way the destination compares names.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) struct PathKey {
    /// The folder the path is in; `None` at the top of the archive.
    folder: Option<PathId>,
    /// The [`NameRules::key`] of the path's last segment.
    segment_key: String,
}

impl PathKey {
    /// The key of the item `name` in `folder` on a case-insensitive share.
    pub(super) fn shared(folder: Option<PathId>, name: &str) -> Self {
        Self {
            folder,
            segment_key: share_key(name),
        }
    }
}

/// What one path of the archive is, and how the archive spells its last
/// segment. The segments above it are spelled by its folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct KnownPath {
    pub(super) kind: PathKind,
    /// The folder it is in; `None` at the top of the archive.
    pub(super) folder: Option<PathId>,
    pub(super) segment: String,
}

/// ARC-015: every path an extraction would create, keyed the way the
/// destination compares names.
///
/// ARC-017: a path is stored once, as its last segment and a link to its
/// folder, so the memory this takes grows with the length of the member
/// names and not with their depth times their length. Python's `plan`
/// keeps one copy of each segment too: its path tuples share the segment
/// strings. Storing every folder's whole path instead would let a crafted
/// archive of deep, long names within every limit cost gigabytes just to
/// be checked.
#[derive(Debug, Default)]
pub(super) struct ArchivePaths {
    /// How names are compared.
    names: NameRules,
    /// The member paths themselves: their segments' keys, joined by
    /// `/`, which no segment contains.
    members: HashSet<String>,
    /// Every path's position in `paths`.
    ids: HashMap<PathKey, PathId>,
    /// Every path, including the folders member paths imply.
    paths: Vec<KnownPath>,
}

impl ArchivePaths {
    /// No paths yet, for a destination that compares names by `names`.
    fn new(names: NameRules) -> Self {
        Self {
            names,
            ..Self::default()
        }
    }

    /// Adds the member of `kind` with path `segments` and returns its id.
    ///
    /// # Errors
    ///
    /// [`ArchiveError::DuplicateNames`] for a member path that is already
    /// taken, and [`ArchiveError::AmbiguousPaths`] for a path that another
    /// member uses as the other kind or spells differently.
    fn add(&mut self, segments: &[String], kind: PathKind) -> Result<Option<PathId>, ArchiveError> {
        let keys: Vec<String> = segments.iter().map(|segment| self.names.key(segment)).collect();
        // The whole path is compared first, as Python does: a member
        // repeated in another case is a duplicate, not an ambiguous path.
        if !self.members.insert(keys.join("/")) {
            return Err(ArchiveError::DuplicateNames);
        }
        let mut folder = None;
        for (depth, (segment, segment_key)) in segments.iter().zip(keys).enumerate() {
            // Every path above the member itself is a folder.
            let is_member_itself = depth + 1 == segments.len();
            let path = KnownPath {
                kind: if is_member_itself { kind } else { PathKind::Folder },
                folder,
                segment: segment.clone(),
            };
            let key = PathKey { folder, segment_key };
            folder = Some(self.record(key, path)?);
        }
        Ok(folder)
    }

    /// Records `path` under `key` and returns its id, refusing a different
    /// earlier record. The folders above `path` were compared before it, so
    /// comparing its last segment compares its whole spelling.
    fn record(&mut self, key: PathKey, path: KnownPath) -> Result<PathId, ArchiveError> {
        match self.ids.entry(key) {
            Entry::Occupied(known) => {
                let id = *known.get();
                if self.paths[id.0] == path {
                    Ok(id)
                } else {
                    Err(ArchiveError::AmbiguousPaths)
                }
            }
            Entry::Vacant(new) => {
                let id = PathId(self.paths.len());
                self.paths.push(path);
                new.insert(id);
                Ok(id)
            }
        }
    }

    /// The item `segment` in `folder`, if the archive has it.
    pub(super) fn find(&self, folder: Option<PathId>, segment: &str) -> Option<PathId> {
        let segment_key = self.names.key(segment);
        self.ids.get(&PathKey { folder, segment_key }).copied()
    }

    /// The path `id`.
    pub(super) fn path(&self, id: PathId) -> &KnownPath {
        &self.paths[id.0]
    }

    /// Every path, in the order the archive first mentions them, so a
    /// folder comes before what it holds.
    pub(super) fn iter(&self) -> impl Iterator<Item = (PathId, &KnownPath)> {
        self.paths
            .iter()
            .enumerate()
            .map(|(index, path)| (PathId(index), path))
    }

    /// The path `id`, `profile/dir\.name`, with each segment as `name`
    /// gives it for the item and what the archive calls it.
    pub(super) fn full_name<'a>(&'a self, id: PathId, name: impl Fn(PathId, &'a str) -> &'a str) -> String {
        let folders = std::iter::successors(Some(id), |id| self.path(*id).folder);
        let mut segments: Vec<&str> = folders.map(|id| name(id, &self.path(id).segment)).collect();
        segments.reverse();
        segments.join("/")
    }

    /// The number of paths, implied folders included.
    fn count(&self) -> usize {
        self.paths.len()
    }

    /// The number of folders, implied ones included.
    fn folder_count(&self) -> usize {
        self.paths
            .iter()
            .filter(|path| path.kind == PathKind::Folder)
            .count()
    }
}

/// `segment` as a case-insensitive share compares it: composed Unicode
/// (NFC), then case-folded, as `v2.0.0:desktop/zip_extraction.py` does.
fn share_key(segment: &str) -> String {
    // `DefaultCompose` is NFC.
    let composed = glib::normalize(segment, glib::NormalizeMode::DefaultCompose);
    glib::casefold(composed).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The path keys of `segments`.
    fn keys(segments: &[&str]) -> Vec<String> {
        segments.iter().map(|segment| share_key(segment)).collect()
    }

    #[test]
    fn share_keys_ignore_case_and_unicode_composition() {
        assert_eq!(keys(&["Café", "NOTE.txt"]), keys(&["cafe\u{301}", "note.TXT"]));
        // Full case folding, like Python's `str.casefold`.
        assert_eq!(keys(&["Straße", "ﬁle"]), keys(&["STRASSE", "FILE"]));
        // Compatibility forms stay distinct: the normalisation is NFC.
        assert_ne!(keys(&["x²"]), keys(&["x2"]));
        assert_ne!(keys(&["a"]), keys(&["b"]));
    }

    /// parity: ARC-014
    #[test]
    fn reserved_device_names_are_refused_with_any_extension_and_case() {
        for segment in ["CON", "nul.txt", "Com1.tar.gz", "lpt9"] {
            assert_eq!(
                check_segment(segment, NameRules::Portable),
                Err(ArchiveError::ReservedDeviceName),
                "{segment}"
            );
            assert_eq!(check_segment(segment, NameRules::Linux), Ok(()), "{segment}");
        }
        for segment in ["console", "com10", "nulled.txt", "lpt"] {
            assert_eq!(check_segment(segment, NameRules::Portable), Ok(()), "{segment}");
        }
    }

    /// `segments` as the owned segments of a member path.
    fn owned(segments: &[&str]) -> Vec<String> {
        segments.iter().map(|segment| (*segment).to_owned()).collect()
    }

    /// parity: ARC-015, ARC-019
    #[test]
    fn implied_folders_count_once_and_a_parent_after_its_child_agrees() {
        let mut paths = ArchivePaths::default();

        paths
            .add(&owned(&["a", "b.txt"]), PathKind::File)
            .expect("a new file");
        paths
            .add(&owned(&["a"]), PathKind::Folder)
            .expect("its folder, listed after it");

        assert_eq!((paths.count(), paths.folder_count()), (2, 1));
    }

    /// Python compares whole member paths before their folders, so a member
    /// repeated in another case is a duplicate even though its folder is
    /// spelled differently too.
    ///
    /// parity: ARC-015
    #[test]
    fn a_member_repeated_in_another_case_is_a_duplicate_not_an_ambiguous_folder() {
        let mut paths = ArchivePaths::default();
        paths
            .add(&owned(&["Docs", "a.txt"]), PathKind::File)
            .expect("a new file");

        let repeated = paths.add(&owned(&["docs", "A.TXT"]), PathKind::File);
        let beside_it = paths.add(&owned(&["docs", "b.txt"]), PathKind::File);

        assert_eq!(repeated, Err(ArchiveError::DuplicateNames));
        assert_eq!(beside_it, Err(ArchiveError::AmbiguousPaths));
    }

    /// ARC-017: a deep member costs one stored segment per level, not one
    /// stored path per level.
    ///
    /// parity: ARC-017
    #[test]
    fn a_deep_member_stores_each_segment_once() {
        let segments: Vec<String> = (0..128).map(|level| format!("{level:031}")).collect();
        let mut paths = ArchivePaths::default();

        paths.add(&segments, PathKind::File).expect("a new deep file");

        let stored_bytes: usize = paths.paths.iter().map(|path| path.segment.len()).sum();
        assert_eq!(stored_bytes, 128 * 31);
        assert_eq!((paths.count(), paths.folder_count()), (128, 127));
    }
}
