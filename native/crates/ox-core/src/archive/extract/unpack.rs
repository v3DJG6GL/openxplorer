// SPDX-License-Identifier: AGPL-3.0-only
//! Writing the planned members into the staging folder and publishing it.
//! Ports the loop of `ZipExtractor.extract` in
//! `v2.0.0:desktop/zip_extraction.py`.
//!
//! Folders and files are written in archive order; a ZIP's or a 7z's
//! link target is read from its data on the way, so a solid 7z block is
//! decoded once. Links are created last (ARC-016), so a link never
//! stands where a later member needs a folder, whatever order the
//! archive lists them in.

use std::collections::HashMap;
use std::ffi::OsStr;

use super::limits::WrittenBytes;
use super::plan::{
    check_link_target, ExtractionPlan, ExtractionSummary, LeftOutMember, LeftOutMemberReason, PathKind,
    PlannedLink, PlannedMember, MAX_LINK_TARGET_LEN,
};
use super::staging::ExtractionStaging;
use super::ZipExtractor;
use crate::archive::progress::JobProgress;
use crate::archive::source::OpenedArchive;
use crate::archive::ArchiveError;
use crate::transfer::{Cancellation, Node};

/// The size of the blocks data is copied in (64 KiB).
const BLOCK_BYTES: usize = 64 * 1024;

/// An archive being read for extraction.
pub(super) type SourceArchive = OpenedArchive;

/// What unpacking found that the plan could not know.
#[derive(Debug, Default)]
pub(super) struct Unpacked {
    /// The links left out while unpacking, with their indexes: a ZIP's
    /// or a 7z's whose target is unsafe or not text, and those the
    /// destination could not create.
    pub(super) left_out: Vec<(usize, LeftOutMember)>,
    /// The links created.
    pub(super) links: usize,
    /// Some created link would lead out of the archive's top folder if
    /// that folder became the output (ARC-025).
    pub(super) keeps_outer_folder: bool,
}

impl Unpacked {
    fn leave_out(&mut self, index: usize, name: &str, reason: LeftOutMemberReason) {
        let name = name.to_owned();
        self.left_out.push((index, LeftOutMember { name, reason }));
    }
}

/// A link to create once every file and folder is written.
struct PendingLink<'a> {
    member: &'a PlannedMember,
    name: String,
    target: String,
}

/// One extraction writing into its staging folder.
pub(super) struct Unpacking<'a> {
    extractor: &'a mut ZipExtractor,
    summary: ExtractionSummary,
    cancel: &'a Cancellation,
    written: WrittenBytes,
    files_done: usize,
}

impl<'a> Unpacking<'a> {
    /// An extraction of an archive `summary` describes, by `extractor`.
    pub(super) fn new(
        extractor: &'a mut ZipExtractor,
        summary: ExtractionSummary,
        cancel: &'a Cancellation,
    ) -> Self {
        Self {
            extractor,
            summary,
            cancel,
            written: WrittenBytes::default(),
            files_done: 0,
        }
    }

    /// Makes `staging` private, writes every planned member into it and
    /// publishes it as `target`.
    ///
    /// # Errors
    ///
    /// The first failure; the caller then removes `staging`.
    pub(super) fn run(
        &mut self,
        archive: &mut SourceArchive,
        plan: &ExtractionPlan,
        staging: &mut ExtractionStaging,
        target: &dyn Node,
    ) -> Result<Unpacked, ArchiveError> {
        staging.make_private()?;
        let mut folders = StagedFolders::new(staging.folder());
        let mut unpacked = Unpacked::default();
        let mut links = Vec::new();
        for member in &plan.members {
            self.cancel.check()?;
            folders.create_folders(member, self.cancel)?;
            match (member.kind, &member.link_target) {
                (PathKind::File, _) => {
                    let file = folders.file(&member.segments);
                    self.write_file(archive, member.index, file.as_ref())?;
                }
                (PathKind::Link, Some(link)) => {
                    let name = archive.members()[member.index].name.clone();
                    let target = match link {
                        PlannedLink::Target(target) => Some(target.clone()),
                        PlannedLink::InData => self.read_link_target(archive, member.index)?,
                    };
                    match target {
                        None => unpacked.leave_out(member.index, &name, LeftOutMemberReason::UnreadableLink),
                        Some(target) if !check_link_target(&member.segments, &target) => {
                            unpacked.leave_out(member.index, &name, LeftOutMemberReason::UnsafeLink);
                        }
                        Some(target) => links.push(PendingLink { member, name, target }),
                    }
                }
                _ => {}
            }
        }
        for link in links {
            self.cancel.check()?;
            self.create_link(&folders, &link, &mut unpacked)?;
        }
        self.cancel.check()?;
        staging.publish(target, self.cancel)?;
        Ok(unpacked)
    }

    /// ARC-016: creates the checked relative `link`, new; nothing is ever
    /// written through it. A destination that cannot store it, such as a
    /// share without links, leaves it out rather than stopping the
    /// extraction.
    ///
    /// # Errors
    ///
    /// [`ArchiveError::Cancelled`].
    fn create_link(
        &mut self,
        folders: &StagedFolders<'_>,
        link: &PendingLink<'_>,
        unpacked: &mut Unpacked,
    ) -> Result<(), ArchiveError> {
        let node = folders.file(&link.member.segments);
        let created = self
            .extractor
            .output
            .create_link(node.as_ref(), &link.target, self.cancel);
        if created.is_err() {
            self.cancel.check()?;
            unpacked.leave_out(link.member.index, &link.name, LeftOutMemberReason::LinkNotCreated);
            return Ok(());
        }
        self.files_done += 1;
        unpacked.links += 1;
        // ARC-025: lifting the top folder out drops the first segment; the
        // link must stay inside without it.
        let inner = link.member.segments.get(1..).unwrap_or_default();
        if inner.is_empty() || !check_link_target(inner, &link.target) {
            unpacked.keeps_outer_folder = true;
        }
        Ok(())
    }

    /// The target of the ZIP's or 7z's link at `index`, read from its
    /// data, which the plan found no longer than
    /// [`MAX_LINK_TARGET_LEN`] bytes and not encrypted; `None` when it is not
    /// text.
    ///
    /// # Errors
    ///
    /// Damaged data, a member that yields more or fewer bytes than it
    /// declares, or the source's error.
    fn read_link_target(
        &mut self,
        archive: &mut SourceArchive,
        index: usize,
    ) -> Result<Option<String>, ArchiveError> {
        let declared_size = archive.members()[index].size;
        let mut source = archive.open_member(index, None)?;
        // One byte more than the longest target, so a reader yielding
        // more than the member declares is caught below.
        let mut block = [0u8; MAX_LINK_TARGET_LEN + 1];
        let mut data = Vec::new();
        self.written.start_member();
        loop {
            self.cancel.check()?;
            let count = source.read_chunk(&mut block)?;
            if count == 0 {
                break;
            }
            self.written.add(count);
            // ARC-017: never more than the member declares.
            self.extractor.limits.check_written(self.written, declared_size)?;
            data.extend_from_slice(&block[..count]);
        }
        if self.written.member != declared_size {
            return Err(ArchiveError::TruncatedMember);
        }
        Ok(String::from_utf8(data).ok())
    }

    /// Writes the member at `index` into the new file `file`.
    ///
    /// # Errors
    ///
    /// Damaged data, a write the destination did not fully accept, a
    /// member that yields more or fewer bytes than it declares, or the
    /// backend's error.
    fn write_file(
        &mut self,
        archive: &mut SourceArchive,
        index: usize,
        file: &dyn Node,
    ) -> Result<(), ArchiveError> {
        let member = &archive.members()[index];
        let (name, declared_size) = (member.name.clone(), member.size);
        let modified = member.modified.to_unix_seconds();
        let mut source = archive.open_member(index, self.extractor.password.as_ref())?;
        let mut output = self.extractor.output.create(file, self.cancel)?;
        let mut block = vec![0u8; BLOCK_BYTES];
        self.written.start_member();
        // OPS-021: every file, even an empty one, is reported as it starts,
        // as compression and copies report it.
        self.report_file(&name, (0, declared_size));
        loop {
            self.cancel.check()?;
            let count = source.read_chunk(&mut block)?;
            if count == 0 {
                break;
            }
            self.written.add(count);
            self.extractor.limits.check_written(self.written, declared_size)?;
            let accepted = output.write_block(&block[..count], self.cancel)?;
            // ARC-013: a short write would leave a silently truncated file.
            if accepted != count {
                return Err(ArchiveError::IncompleteWrite);
            }
            self.report_file(&name, (self.written.member, declared_size));
        }
        output.close(modified)?;
        // ARC-017: a member that ends early is damaged or forged.
        if self.written.member != declared_size {
            return Err(ArchiveError::TruncatedMember);
        }
        self.files_done += 1;
        Ok(())
    }

    /// Reports the file being extracted, `written` bytes into its
    /// `size`, with the bytes and files of the whole extraction (OPS-021),
    /// as a copy reports them.
    fn report_file(&mut self, name: &str, (written, size): (u64, u64)) {
        let file_number = self.files_done + 1;
        let file_count = self.summary.file_count;
        let label = crate::i18n::ngettext(
            "Extracting {name} · {number}/{count} file",
            "Extracting {name} · {number}/{count} files",
            count(file_count),
        );
        let label = crate::i18n::format_message(
            &label,
            &[
                ("name", name),
                ("number", &file_number.to_string()),
                ("count", &file_count.to_string()),
            ],
        );
        let job = JobProgress {
            bytes_done: self.written.total,
            bytes_total: self.summary.unpacked_bytes,
            files_done: count(self.files_done),
            files_total: count(file_count),
        };
        self.extractor.emit(job.file_report(label, name, (written, size)));
    }
}

/// `files` as a progress count.
pub(super) fn count(files: usize) -> u64 {
    u64::try_from(files).unwrap_or(u64::MAX)
}

/// The folders created in the staging folder so far, by path.
struct StagedFolders<'a> {
    root: &'a dyn Node,
    /// Created folders, keyed by their segments joined with `/`.
    created: HashMap<String, Box<dyn Node>>,
}

impl<'a> StagedFolders<'a> {
    fn new(root: &'a dyn Node) -> Self {
        Self {
            root,
            created: HashMap::new(),
        }
    }

    /// ARC-019: creates the folders `member`'s path implies, and the member
    /// itself for a folder entry, unless an earlier member created them.
    ///
    /// # Errors
    ///
    /// The backend's error when a folder cannot be created.
    fn create_folders(&mut self, member: &PlannedMember, cancel: &Cancellation) -> Result<(), ArchiveError> {
        let segments = &member.segments;
        let folder_depth = match member.kind {
            PathKind::Folder => segments.len(),
            PathKind::File | PathKind::Link => segments.len() - 1,
        };
        for depth in 1..=folder_depth {
            let key = segments[..depth].join("/");
            if self.created.contains_key(&key) {
                continue;
            }
            let folder = self.child(&segments[..depth - 1], &segments[depth - 1]);
            folder.create_directory(Some(cancel))?;
            self.created.insert(key, folder);
        }
        Ok(())
    }

    /// The node of the file with path `segments`, whose folders exist.
    fn file(&self, segments: &[String]) -> Box<dyn Node> {
        let (name, folder) = segments
            .split_last()
            .expect("a planned member path has at least one segment");
        self.child(folder, name)
    }

    /// The item `name` in the created folder `folder_segments`, or in the
    /// staging folder itself when that is empty.
    fn child(&self, folder_segments: &[String], name: &str) -> Box<dyn Node> {
        let parent = if folder_segments.is_empty() {
            self.root
        } else {
            self.created
                .get(&folder_segments.join("/"))
                .expect("folders are created parents first")
                .as_ref()
        };
        // ARC-014: `name` is a checked, single path component.
        parent.child(OsStr::new(name))
    }
}
