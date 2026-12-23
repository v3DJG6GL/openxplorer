// SPDX-License-Identifier: AGPL-3.0-only
//! Extracting a ZIP into a new folder, all or nothing. Ports
//! `ZipExtractor` of `v2.0.0:desktop/zip_extraction.py` and the checks the
//! `archiveExtract` branch of `dispatch` in `v2.0.0:desktop/winspace.py` runs
//! before it.
//!
//! An extraction never touches existing content:
//!
//! - ARC-012: the output is always a new folder in a real destination
//!   folder; an existing name, even a file or a dangling link, stops it.
//! - ARC-014 to ARC-017: every member is checked before anything is
//!   written (see `plan`). An item whose name the real destination cannot
//!   store gets a new one (see `rename`) and is named
//!   ([`ExtractedFolder::renamed`]); one of Linux's own file systems on
//!   this computer stores every name.
//!   Links that cannot be extracted safely and special files are left out
//!   and named ([`ExtractedFolder::left_out`]) instead of refusing the
//!   archive.
//! - ARC-020: the write guard is asked about the destination folder, the
//!   new folder and every path inside it before anything is written.
//! - ARC-013: the contents are built in a private staging folder and
//!   published by a rename that never replaces anything. Any failure,
//!   damaged data or cancellation removes the staging folder (see
//!   `staging`).
//! - ARC-018: files are created new and owner-only through an
//!   [`ExtractionOutput`]; archive permissions are never applied.
//!
//! | Module | Responsibility |
//! |---|---|
//! | `check` | [`ArchiveCheck`]: the dialog's check, which an extraction goes on from |
//! | `plan` | Checking every member and summarising the archive |
//! | `rename` | New names for what the destination cannot store as it is |
//! | `limits` | [`ExtractionLimits`] and the byte checks while writing |
//! | `staging` | The staging folder: creating, securing, publishing, removing |
//! | `parents` | The missing folders above the new one: creating, taking away |
//! | `output` | [`ExtractionOutput`]: creating and writing the files |
//! | `unpack` | Writing the planned members into the staging folder |
//! | `lift` | Extract here: a lone top-level folder becomes the output |

mod check;
mod lift;
mod limits;
mod links;
mod output;
mod parents;
mod plan;
pub(super) use plan::{check_link_target, is_readable_link, NameRules};
mod rename;
mod staging;
mod unpack;

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub use check::ArchiveCheck;
pub use lift::{lift_same_named_folder, lift_single_folder, private_extraction_name};
pub use limits::ExtractionLimits;
pub use output::{ExtractionOutput, GioExtractionOutput, OutputFile};
pub use plan::{ExtractionSummary, LeftOutMember, LeftOutMemberReason};
pub use rename::RenamedMember;

use super::progress::{CheckProgress, JobProgress};
use super::source::{open_archive_to_extract, reopen_checked, ArchiveOpener, OpenedArchive};
use super::worker::on_worker;
use super::{ArchiveError, ArchivePassword};
use crate::location::{is_smb_server, normalise, validate_name};
use crate::transfer::{Cancellation, Node, NodeFactory, NodeKind, Progress, TransferError, WriteGuard};
use parents::MadeParents;
use plan::{plan, plan_selected, ExtractionPlan, PathKind};
pub(super) use staging::is_staging_name;
use staging::{ExtractionStaging, Output};
use unpack::Unpacking;

/// Receives progress on the worker thread the extraction runs on.
type ProgressCallback = Box<dyn FnMut(Progress) + Send>;

/// What to extract, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractionRequest {
    /// The ZIP to extract.
    pub archive_uri: String,
    /// The folder to create the new folder in.
    pub destination_uri: String,
    /// The new folder's name; nothing may have it yet.
    pub folder_name: String,
}

/// A finished extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedFolder {
    /// The new folder holding the archive's contents.
    pub uri: String,
    /// The new folder's name.
    pub name: String,
    /// The archive, which is unchanged.
    pub archive_uri: String,
    /// The folder the new folder was created in.
    pub destination_uri: String,
    /// What was extracted.
    pub summary: ExtractionSummary,
    /// The links and special files left out (ARC-016), in archive order,
    /// for the app to name.
    pub left_out: Vec<LeftOutMember>,
    /// The items extracted under a new name, as the destination cannot
    /// store their own (ARC-014, ARC-015), in the order the archive first
    /// mentions them, for the app to name. What is below a renamed folder
    /// is not listed for that.
    pub renamed: Vec<RenamedMember>,
}

/// Checks and extracts ZIP archives.
///
/// Like the transfer engine, it resolves URIs with a [`NodeFactory`], asks
/// an optional write guard before writing, and reports [`Progress`].
pub struct ZipExtractor {
    opener: Arc<dyn ArchiveOpener>,
    factory: NodeFactory,
    output: Arc<dyn ExtractionOutput>,
    /// Named after `self.emit` of the Python extractor.
    emit: ProgressCallback,
    write_guard: Option<Box<WriteGuard>>,
    limits: ExtractionLimits,
    /// The members to extract, as path segments, when only some are:
    /// files, and folders with everything in them.
    selection: Option<Vec<Vec<String>>>,
    /// The new folder is a private step of an extraction into the existing
    /// destination folder.
    into_existing: bool,
    /// The password encrypted members are decrypted with.
    password: Option<ArchivePassword>,
    /// A check of the archive the extraction goes on from.
    check: Option<ArchiveCheck>,
    /// The destination folder is created when it is missing.
    makes_parents: bool,
    /// Set when the check refuses the archive.
    refused: Option<Arc<AtomicBool>>,
}

impl fmt::Debug for ZipExtractor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ZipExtractor")
            .field("has_write_guard", &self.write_guard.is_some())
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// The destination of an extraction, checked and resolved.
struct Destination {
    /// The folder the new folder goes in.
    folder: Box<dyn Node>,
    /// The new folder, which does not exist yet.
    new_folder: Box<dyn Node>,
}

impl ZipExtractor {
    /// An extractor reading archives with `opener`, resolving destination
    /// URIs with `factory` and writing files with `output`, without
    /// progress reports or a write guard, and with the default limits.
    pub fn new(
        opener: Arc<dyn ArchiveOpener>,
        factory: NodeFactory,
        output: Arc<dyn ExtractionOutput>,
    ) -> Self {
        Self {
            opener,
            factory,
            output,
            emit: Box::new(|_| {}),
            write_guard: None,
            limits: ExtractionLimits::default(),
            selection: None,
            into_existing: false,
            password: None,
            check: None,
            makes_parents: false,
            refused: None,
        }
    }

    /// Extracts only `members` (as the archive browser names them: `Docs/`
    /// for a folder and everything in it, `Docs/a.txt` for a file), at
    /// their paths inside the new folder, for copying items out of a ZIP
    /// (ARC-026). Only those members are checked, with every rule; a
    /// link, special file or unsafe name inside them is left out and
    /// counted in [`ExtractionSummary::left_out`].
    #[must_use]
    pub fn with_selection(mut self, members: &[String]) -> Self {
        let selected = members
            .iter()
            .map(|member| {
                member
                    .trim_end_matches('/')
                    .split('/')
                    .map(str::to_owned)
                    .collect::<Vec<String>>()
            })
            .filter(|segments| segments.iter().all(|segment| !segment.is_empty()))
            .collect();
        self.selection = Some(selected);
        self
    }

    /// Marks the new folder as the private folder of an extraction into
    /// the existing destination folder, whose items the caller then moves
    /// in (see [`private_extraction_name`]). Errors then name the
    /// destination folder rather than the private folder.
    #[must_use]
    pub fn into_existing_folder(mut self) -> Self {
        self.into_existing = true;
        self
    }

    /// Creates the destination folder and its parents where they are
    /// missing. Those it created are taken away again when the extraction
    /// fails, unless they hold anything by then.
    #[must_use]
    pub fn making_missing_parents(mut self) -> Self {
        self.makes_parents = true;
        self
    }

    /// Sets `refused` when the extraction fails because the check of the
    /// archive, its first step, refuses it, for the reasons
    /// [`Self::inspect`] does.
    #[must_use]
    pub fn telling_refusal(mut self, refused: Arc<AtomicBool>) -> Self {
        self.refused = Some(refused);
        self
    }

    /// Decrypts encrypted members with `password` (ARC-016). Without it,
    /// an archive with an encrypted member to extract is refused with
    /// [`ArchiveError::PasswordRequired`] before anything is written.
    #[must_use]
    pub fn with_password(mut self, password: ArchivePassword) -> Self {
        self.password = Some(password);
        self
    }

    /// Receives progress for the transfer panel. It is called on the
    /// thread the extraction runs on.
    #[must_use]
    pub fn with_progress(mut self, emit: impl FnMut(Progress) + Send + 'static) -> Self {
        self.emit = Box::new(emit);
        self
    }

    /// ARC-020: rejects writes into protected locations such as snapshot
    /// folders.
    #[must_use]
    pub fn with_write_guard(
        mut self,
        guard: impl Fn(&str) -> Result<(), TransferError> + Send + Sync + 'static,
    ) -> Self {
        self.write_guard = Some(Box::new(guard));
        self
    }

    /// Replaces the default [`ExtractionLimits`].
    #[must_use]
    pub fn with_limits(mut self, limits: ExtractionLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Extracts the archive into a new folder, all or nothing. Blocking;
    /// see [`Self::extract_in_background`].
    ///
    /// # Errors
    ///
    /// A refusal of the rules in the module documentation, the errors of
    /// reading the archive or writing the destination, or
    /// [`ArchiveError::Cancelled`]. Nothing is left behind, not even a
    /// parent that was created ([`Self::making_missing_parents`]), except a
    /// staging folder that could not be removed, which
    /// [`ArchiveError::StagingLeftBehind`] reports.
    pub fn extract(
        &mut self,
        request: &ExtractionRequest,
        cancel: &Cancellation,
    ) -> Result<ExtractedFolder, ArchiveError> {
        let mut parents = MadeParents::default();
        let extracted = self.extract_below(&mut parents, request, cancel);
        if extracted.is_err() {
            parents.remove();
        }
        extracted
    }

    /// [`Self::extract`], leaving the parents it created in `parents`.
    fn extract_below(
        &mut self,
        parents: &mut MadeParents,
        request: &ExtractionRequest,
        cancel: &Cancellation,
    ) -> Result<ExtractedFolder, ArchiveError> {
        // Once the user cancelled, GIO aborts the call in progress with an
        // error of its own; each step that asks GIO maps it to Cancelled.
        let archive_uri = normalise(&request.archive_uri)?;
        let destination_uri = normalise(&request.destination_uri)?;
        let destination = self
            .prepare_destination(&destination_uri, &request.folder_name, parents, cancel)
            .map_err(|error| error.unless_cancelled(cancel))?;
        let name = request.folder_name.clone();
        let opened = self.open_checking(&archive_uri, cancel);
        let (mut archive, checked_bytes) = self.tell_refusal(opened, cancel)?;
        // Another extraction that created the same parents may have taken
        // them away during the check; and what names the folder keeps can
        // only be asked of one that is there.
        self.make_parents(&destination_uri, parents, cancel)?;
        let plan = self.plan_members(&archive, destination.folder.as_ref(), cancel);
        let plan = self.tell_refusal(plan, cancel)?;
        self.check_password(&mut archive, &plan)
            .map_err(|error| error.unless_cancelled(cancel))?;
        self.check_member_destinations(destination.new_folder.as_ref(), &plan, cancel)
            .map_err(|error| error.unless_cancelled(cancel))?;
        cancel.check()?;
        let output = if self.into_existing {
            Output::InsideExisting(&name)
        } else {
            Output::NewFolder(&name)
        };
        let mut staging = ExtractionStaging::create(destination.folder.as_ref(), output, cancel)
            .map_err(|error| error.unless_cancelled(cancel))?;
        let mut unpacking = Unpacking::new(self, plan.summary, checked_bytes, cancel);
        let unpacked = match unpacking.run(&mut archive, &plan, &mut staging, destination.new_folder.as_ref())
        {
            Ok(unpacked) => unpacked,
            Err(error) => return Err(staging.discard(error.unless_cancelled(cancel))),
        };
        let mut summary = plan.summary;
        let links_left_out = unpacked.left_out.len();
        let mut renames = plan.renames;
        for (index, _) in &unpacked.left_out {
            renames.leave_out(&archive.members()[*index].name);
        }
        // Named in archive order, whether the plan or unpacking left
        // them out.
        let mut left_out = plan.left_out;
        left_out.extend(unpacked.left_out);
        left_out.sort_by_key(|(index, _)| *index);
        let left_out = left_out.into_iter().map(|(_, member)| member).collect();
        summary.file_count = summary.file_count.saturating_sub(links_left_out);
        summary.left_out += links_left_out;
        summary.link_count = unpacked.links;
        summary.keeps_outer_folder = unpacked.keeps_outer_folder;
        let files = summary.file_count;
        let finished = JobProgress {
            files_total: unpack::count(files),
            ..JobProgress::default()
        };
        let label = crate::i18n::ngettext(
            "Extracted {count} file into {name}",
            "Extracted {count} files into {name}",
            unpack::count(files),
        );
        let label = crate::i18n::format_message(&label, &[("count", &files.to_string()), ("name", &name)]);
        self.emit(finished.finished_report(label));
        Ok(ExtractedFolder {
            uri: destination.new_folder.uri(),
            name,
            archive_uri,
            destination_uri,
            summary,
            left_out,
            renamed: renames.list(),
        })
    }

    /// [`Self::extract`] on a GIO worker thread, for the main loop to await.
    ///
    /// # Errors
    ///
    /// See [`Self::extract`].
    pub async fn extract_in_background(
        mut self,
        request: ExtractionRequest,
        cancel: Cancellation,
    ) -> Result<ExtractedFolder, ArchiveError> {
        on_worker(move || self.extract(&request, &cancel)).await
    }

    /// Opens the archive at `archive_uri` as the first step of the
    /// extraction, going on from the check it was given when there is one,
    /// and reports how far the archive is read. Also returns the bytes read
    /// here, which count with those unpacked next.
    fn open_checking(
        &mut self,
        archive_uri: &str,
        cancel: &Cancellation,
    ) -> Result<(OpenedArchive, u64), ArchiveError> {
        let emit = &mut self.emit;
        let mut checking = CheckProgress::of(archive_uri);
        emit(checking.started());
        let mut report = |read| emit(checking.report(read));
        if let Some(check) = self.check.take() {
            if let Some(checked) = check.finish(&mut report, cancel)? {
                if let Some(archive) = reopen_checked(&self.opener, archive_uri, checked, cancel)? {
                    return Ok((archive, checking.bytes()));
                }
            }
        }
        let archive = open_archive_to_extract(&self.opener, archive_uri, &mut report, cancel)?;
        Ok((archive, checking.bytes()))
    }

    /// `checked`, a result of the check of the archive, the extraction's
    /// first step, after telling whether it is a refusal
    /// ([`Self::telling_refusal`]).
    fn tell_refusal<T>(
        &self,
        checked: Result<T, ArchiveError>,
        cancel: &Cancellation,
    ) -> Result<T, ArchiveError> {
        if let Some(refused) = &self.refused {
            refused.store(checked.is_err(), Ordering::Release);
        }
        checked.map_err(|error| error.unless_cancelled(cancel))
    }

    /// Checks every member of `archive` and plans what becomes of it in
    /// `folder`.
    fn plan_members(
        &self,
        archive: &OpenedArchive,
        folder: &dyn Node,
        cancel: &Cancellation,
    ) -> Result<ExtractionPlan, ArchiveError> {
        // ARC-026: a copy out of the archive checks only what it copies.
        // The copies wait in a private folder on this computer, and where
        // they are pasted or dropped is not known here, so `plan_selected`
        // takes only names every destination keeps.
        if let Some(selected) = &self.selection {
            plan_selected(archive.members(), selected, &self.limits, cancel)
        } else {
            // ARC-012, ARC-016: a link is checked against the folder the
            // archive is unpacked in. Into an existing folder that is a
            // private folder whose items are then moved in beside what the
            // folder already holds, through which a link could lead
            // anywhere, so every link is left out there.
            let names = NameRules::of(folder, cancel);
            plan(archive, names, self.into_existing, &self.limits, cancel)
        }
    }

    /// Creates the destination folder at `destination_uri` where it is
    /// missing and the extraction is to create it.
    fn make_parents(
        &self,
        destination_uri: &str,
        parents: &mut MadeParents,
        cancel: &Cancellation,
    ) -> Result<(), ArchiveError> {
        if !self.makes_parents {
            return Ok(());
        }
        let folder = (self.factory)(destination_uri)?;
        let made = parents.make(folder, cancel);
        made.map_err(|error| error.unless_cancelled(cancel))
    }

    /// Checks the destination folder and the new folder's name before
    /// anything is read or written, in the order of the Python app, and
    /// creates the folder where it is missing ([`Self::make_parents`]).
    fn prepare_destination(
        &self,
        destination_uri: &str,
        folder_name: &str,
        parents: &mut MadeParents,
        cancel: &Cancellation,
    ) -> Result<Destination, ArchiveError> {
        self.check_writable(destination_uri)?;
        // A server's list of shares cannot hold folders.
        if is_smb_server(destination_uri) {
            return Err(ArchiveError::ServerListingDestination);
        }
        // ARC-012: the new folder's name is one plain path component.
        let folder_name = validate_name(folder_name)?;
        self.make_parents(destination_uri, parents, cancel)?;
        let folder = (self.factory)(destination_uri)?;
        // ARC-012: `info` does not follow links, so a link to a folder is
        // refused too.
        if folder.info(Some(cancel))?.kind != NodeKind::Directory {
            return Err(ArchiveError::NotARealFolder);
        }
        let new_folder = folder.child(OsStr::new(folder_name));
        self.check_writable(&new_folder.uri())?;
        // ARC-012: an existing file, folder or dangling link keeps its name;
        // nothing is ever merged into it.
        if new_folder.exists(Some(cancel)) {
            return Err(ArchiveError::DestinationExists);
        }
        Ok(Destination { folder, new_folder })
    }

    /// ARC-016: before anything is written, an encrypted file to extract
    /// needs the password, and the password must open each one's
    /// encryption header. One wrong password in 256 passes that check; the
    /// file's CRC-32 then stops the extraction, which removes everything.
    /// Files of a 7z encrypted with the same key are checked by the first
    /// of them: checking each would decode a whole solid block here, or
    /// make the slow key once more for every block.
    fn check_password(&self, archive: &mut OpenedArchive, plan: &ExtractionPlan) -> Result<(), ArchiveError> {
        let mut checked_key = None;
        for member in &plan.members {
            let is_encrypted = archive.members()[member.index].is_encrypted();
            if member.kind != PathKind::File || !is_encrypted {
                continue;
            }
            let key = archive.key_source_of(member.index);
            if key.is_none() || key != checked_key {
                archive.open_member(member.index, self.password.as_ref())?;
                checked_key = key;
            }
        }
        Ok(())
    }

    /// ARC-020: asks the write guard about every path the extraction would
    /// create below `folder`, so a member such as `.snapshot/…` stops it
    /// before anything is written.
    fn check_member_destinations(
        &self,
        folder: &dyn Node,
        plan: &ExtractionPlan,
        cancel: &Cancellation,
    ) -> Result<(), ArchiveError> {
        if self.write_guard.is_none() {
            return Ok(());
        }
        let mut checked = HashSet::new();
        for member in &plan.members {
            cancel.check()?;
            for uri in descendant_uris(folder, &member.segments) {
                if !checked.contains(&uri) {
                    self.check_writable(&uri)?;
                    checked.insert(uri);
                }
            }
        }
        Ok(())
    }

    /// Asks the write guard, if there is one, about `uri`.
    fn check_writable(&self, uri: &str) -> Result<(), ArchiveError> {
        match &self.write_guard {
            Some(guard) => Ok(guard(uri)?),
            None => Ok(()),
        }
    }

    /// Sends `progress` to the transfer panel.
    fn emit(&mut self, progress: Progress) {
        (self.emit)(progress);
    }
}

/// The URIs of `folder`'s descendants along `segments`: `folder/a`,
/// `folder/a/b` and so on.
fn descendant_uris(folder: &dyn Node, segments: &[String]) -> Vec<String> {
    let mut uris = Vec::with_capacity(segments.len());
    let mut current: Option<Box<dyn Node>> = None;
    for segment in segments {
        // ARC-014: every segment is a checked, single path component.
        let parent = current.as_deref().unwrap_or(folder);
        let child = parent.child(OsStr::new(segment));
        uris.push(child.uri());
        current = Some(child);
    }
    uris
}
