// SPDX-License-Identifier: AGPL-3.0-only
//! Browsing a ZIP as read-only folders without extracting it. Ports
//! `Archives.list` in `v2.0.0:desktop/archives.py`.
//!
//! A listing reads the central directory only; no member is decompressed
//! and nothing is written (ARC-003). Members with unsafe names, altered
//! names, links and special files are left out and counted (ARC-004).

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use super::extract::check_link_target;
use super::member_names::{is_previewable, is_safe_member};
use super::preview::MAX_PREVIEW_BYTES;
use super::source::{open_archive, ArchiveOpener};
use super::worker::on_worker;
use super::zip::{CompressionMethod, Encryption, MemberFileType, ZipMember};
use super::{ArchiveError, ArchivePassword};
use crate::transfer::Cancellation;

/// ARC-003: a listing shows at most this many rows.
pub const MAX_LISTED_ENTRIES: usize = 5000;

/// Lists archives as folders and opens single members as private copies.
///
/// Cloning is cheap; clones share the opener.
#[derive(Clone)]
pub struct ArchiveBrowser {
    pub(super) opener: Arc<dyn ArchiveOpener>,
    /// Where opened members are copied to.
    pub(super) preview_root: PathBuf,
    /// The password encrypted members are opened with.
    pub(super) password: Option<ArchivePassword>,
}

impl fmt::Debug for ArchiveBrowser {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ArchiveBrowser")
            .field("preview_root", &self.preview_root)
            .finish_non_exhaustive()
    }
}

/// What a row of the archive browser shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveEntryKind {
    /// A folder: a folder entry, or a folder implied by a member's path.
    Folder,
    /// A file.
    File {
        /// The uncompressed size in bytes.
        size: u64,
        /// The compressed size in bytes.
        compressed_size: u64,
    },
}

/// One row of an archive folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// The file or folder name.
    pub name: String,
    /// The member path to list or open: `Docs/` for a folder, `Docs/a.txt`
    /// for a file.
    pub member: String,
    /// A folder or a file with its sizes.
    pub kind: ArchiveEntryKind,
    /// Seconds since the Unix epoch, like [`Entry::modified`]; `None` for
    /// an impossible date, which the Python app sent as 0.
    ///
    /// [`Entry::modified`]: crate::entry::Entry::modified
    pub modified: Option<u64>,
    /// True when the member is encrypted.
    pub is_encrypted: bool,
    /// ARC-006: true for a file that can be opened as a private copy: not
    /// encrypted, at most 256 MiB, and a document, image or media file.
    pub can_open: bool,
}

/// One folder of an archive, read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveListing {
    /// The archive's URI.
    pub archive_uri: String,
    /// The folder listed: empty for the top, otherwise ending with `/`.
    pub prefix: String,
    /// Folders first, then files, each by name ignoring case.
    pub entries: Vec<ArchiveEntry>,
    /// ARC-004: how many members were hidden for unsafe or altered names,
    /// or for being links or special files.
    pub hidden_unsafe_count: usize,
    /// How many rows the folder has, also when not all are listed.
    pub item_count: usize,
    /// True when the folder has more than [`MAX_LISTED_ENTRIES`] rows, the
    /// most listed.
    pub is_truncated: bool,
}

impl ArchiveBrowser {
    /// A browser reading archives with `opener` and copying opened members
    /// into new private folders under `preview_root`, which is created when
    /// needed. The app uses [`default_preview_root`].
    pub fn new(opener: Arc<dyn ArchiveOpener>, preview_root: PathBuf) -> Self {
        Self {
            opener,
            preview_root,
            password: None,
        }
    }

    /// This browser, opening encrypted members with `password` (ARC-006).
    #[must_use]
    pub fn with_password(mut self, password: ArchivePassword) -> Self {
        self.password = Some(password);
        self
    }

    /// Lists the folder `prefix` (empty for the top) of the archive at
    /// `uri`. Blocking; see [`Self::list_in_background`].
    ///
    /// # Errors
    ///
    /// [`ArchiveError::InvalidFolder`] for an unsafe `prefix`, the errors
    /// of reading the archive, or [`ArchiveError::Cancelled`].
    pub fn list(
        &self,
        uri: &str,
        prefix: &str,
        cancel: &Cancellation,
    ) -> Result<ArchiveListing, ArchiveError> {
        let prefix = folder_prefix(prefix)?;
        Ok(self.contents(uri, cancel)?.listing(prefix))
    }

    /// [`Self::list`] on a GIO worker thread, for the main loop to await.
    ///
    /// # Errors
    ///
    /// See [`Self::list`].
    pub async fn list_in_background(
        &self,
        uri: String,
        prefix: String,
        cancel: Cancellation,
    ) -> Result<ArchiveListing, ArchiveError> {
        let browser = self.clone();
        on_worker(move || browser.list(&uri, &prefix, &cancel)).await
    }
}

/// Where the app copies opened members: a folder in the user's private
/// runtime directory (`$XDG_RUNTIME_DIR/winspace-archive-previews`), which
/// the session removes at logout.
pub fn default_preview_root() -> PathBuf {
    glib::user_runtime_dir().join("winspace-archive-previews")
}

impl ArchiveBrowser {
    /// Every file and folder the archive at `uri` records whose own name
    /// `matches` (given in lower case), at any depth, as the browser would
    /// list each in its folder; members it hides stay hidden, and so do
    /// links. At most [`MAX_LISTED_ENTRIES`]. Blocking: a search walking
    /// folders calls it off the main thread.
    ///
    /// # Errors
    ///
    /// The errors of reading the archive, or [`ArchiveError::Cancelled`].
    pub fn matching_members(
        &self,
        uri: &str,
        matches: &dyn Fn(&str) -> bool,
        cancel: &Cancellation,
    ) -> Result<Vec<ArchiveEntry>, ArchiveError> {
        let archive = open_archive(&self.opener, uri, cancel)?;
        let mut found = Vec::new();
        for member in archive.members() {
            cancel.check()?;
            if !is_listable(member) {
                continue;
            }
            let trimmed = member.name.trim_end_matches('/');
            let (folder, name) = trimmed
                .rsplit_once('/')
                .map_or(("", trimmed), |(folder, name)| (folder, name));
            if !matches(&name.to_lowercase()) {
                continue;
            }
            let prefix = if folder.is_empty() {
                String::new()
            } else {
                format!("{folder}/")
            };
            let relative = &member.name[prefix.len()..];
            found.push(entry_for(&prefix, relative, member));
            if found.len() >= MAX_LISTED_ENTRIES {
                break;
            }
        }
        Ok(found)
    }
}

/// The folder to list as a member prefix: empty, or ending with one `/`.
pub(super) fn folder_prefix(prefix: &str) -> Result<String, ArchiveError> {
    if prefix.is_empty() {
        return Ok(String::new());
    }
    if !is_safe_member(prefix) {
        return Err(ArchiveError::InvalidFolder);
    }
    Ok(format!("{}/", prefix.trim_end_matches('/')))
}

/// ARC-004: true for a member the browser may show: a safe name the
/// archive records unaltered, and a regular file, a folder or no type.
pub(crate) fn is_listable(member: &ZipMember) -> bool {
    is_safe_member(&member.name)
        && member.has_unaltered_name()
        && member.file_type() != MemberFileType::LinkOrSpecial
}

/// ARC-004, ARC-016: true for a TAR's symbolic link to `target` that the
/// browser shows, as extracting keeps it: a safe name the archive
/// records unaltered, and a relative target that stays inside the
/// archive (the rule of [`check_link_target`]). A link named with a
/// folder's ending (`link/`) is hidden, as extracting refuses its empty
/// last segment. Every other link, and every special file, stays hidden.
pub(super) fn is_listable_link(member: &ZipMember, target: &str) -> bool {
    if !is_safe_member(&member.name) || !member.has_unaltered_name() {
        return false;
    }
    // The segments extracting checks: the name as stored, not trimmed.
    let segments: Vec<String> = member.name.split('/').map(str::to_owned).collect();
    if segments.iter().any(String::is_empty) {
        return false;
    }
    check_link_target(&member.name, &segments, target).is_ok()
}

/// The first name of `relative`, `member`'s path below a listed folder,
/// and whether it names a folder: the row the member shows there.
pub(super) fn first_name<'a>(relative: &'a str, member: &ZipMember) -> (&'a str, bool) {
    let trimmed = relative.trim_end_matches('/');
    match trimmed.split_once('/') {
        Some((first, _rest)) => (first, true),
        None => (trimmed, member.is_directory()),
    }
}

/// The row for `member`, whose path below the listed folder is `relative`.
pub(super) fn entry_for(prefix: &str, relative: &str, member: &ZipMember) -> ArchiveEntry {
    let (name, is_folder) = first_name(relative, member);
    let kind = if is_folder {
        ArchiveEntryKind::Folder
    } else {
        ArchiveEntryKind::File {
            size: member.size,
            compressed_size: member.compressed_size,
        }
    };
    // ARC-006: the same rules `preview_member` applies before opening.
    // An encrypted member asks for its password when it is opened, unless
    // its encryption is one the reader cannot decrypt.
    let is_decryptable = member.encryption() != Encryption::Unsupported;
    let is_decodable =
        !matches!(member.method, CompressionMethod::SevenZip(_)) || member.method_refusal().is_none();
    let is_openable_file = !is_folder && is_decryptable && is_decodable && member.size <= MAX_PREVIEW_BYTES;
    let folder_slash = if is_folder { "/" } else { "" };
    ArchiveEntry {
        name: name.to_owned(),
        member: format!("{prefix}{name}{folder_slash}"),
        kind,
        modified: member.modified.to_unix_seconds(),
        is_encrypted: member.is_encrypted(),
        can_open: is_openable_file && is_previewable(name),
    }
}
