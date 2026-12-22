// SPDX-License-Identifier: AGPL-3.0-only
//! Everything an archive holds, read once, so that every folder in it is
//! listed from memory: the archive browser's listings, and the previews
//! that open folders inside an archive.
//!
//! Only names, sizes and dates are kept; no member is written anywhere and
//! no password is asked (ARC-003). A preview reads an archive because it
//! was selected, not because the user opened it, so it gives up sooner
//! than opening does ([`ContentsLimits`]): a TAR has no directory, and
//! listing a compressed one or a RAR decompresses all of it.

use std::collections::HashSet;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::browse::{
    entry_for, first_name, folder_prefix, is_listable, is_listable_link, ArchiveBrowser, ArchiveEntryKind,
    ArchiveListing, MAX_LISTED_ENTRIES,
};
use super::source::{open_archive, ArchiveOpener, ArchiveStream};
use super::worker::on_worker;
use super::zip::ZipMember;
use super::ArchiveError;
use crate::transfer::Cancellation;

/// How much of an archive is read to list it, and for how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentsLimits {
    /// The most bytes of the archive file read. What the bytes unpack to
    /// is bounded by `time`, and what is kept of it by ARC-005's limits.
    /// `lsar`, which reads a RAR's file itself, is bounded by `time` alone.
    pub bytes: u64,
    /// The longest it may take.
    pub time: Duration,
}

impl ContentsLimits {
    /// What a preview may read: 512 MiB, for 30 seconds. A ZIP, a 7z or a
    /// disc image has a directory and an uncompressed TAR is skipped
    /// through, so of them far less is read however large they are.
    pub const PREVIEW: Self = Self {
        bytes: 512 * 1024 * 1024,
        time: Duration::from_secs(30),
    };
}

/// The members of an archive the browser may show (ARC-004), as they were
/// when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveContents {
    archive_uri: String,
    members: Vec<ShownMember>,
    hidden_unsafe_count: usize,
}

/// A member the browser may show.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShownMember {
    member: ZipMember,
    is_link: bool,
}

impl ArchiveContents {
    /// The folder `prefix` (empty for the top), listed without reading the
    /// archive again. A folder the archive does not have is empty.
    ///
    /// # Errors
    ///
    /// [`ArchiveError::InvalidFolder`] for an unsafe `prefix`.
    pub fn folder(&self, prefix: &str) -> Result<ArchiveListing, ArchiveError> {
        folder_prefix(prefix).map(|prefix| self.listing(prefix))
    }

    /// The archive's URI.
    pub fn archive_uri(&self) -> &str {
        &self.archive_uri
    }

    /// Whether some file in the archive is encrypted.
    pub fn is_password_protected(&self) -> bool {
        self.members.iter().any(|shown| shown.member.is_encrypted())
    }

    /// The rows of the folder `prefix`: each member directly in it, and
    /// each folder of its own that a member is inside, once.
    pub(super) fn listing(&self, prefix: String) -> ArchiveListing {
        let mut entries = Vec::new();
        let mut names = HashSet::new();
        for ShownMember { member, is_link } in &self.members {
            let Some(relative) = member.name.strip_prefix(prefix.as_str()) else {
                continue;
            };
            if relative.is_empty()
                || !names.insert(first_name(relative, member))
                || entries.len() >= MAX_LISTED_ENTRIES
            {
                continue;
            }
            let mut entry = entry_for(&prefix, relative, member);
            if *is_link && matches!(entry.kind, ArchiveEntryKind::File { .. }) {
                // A link holds no data of its own to open as a copy.
                entry.can_open = false;
            }
            entries.push(entry);
        }
        // Folders first and each group by case-folded name.
        entries.sort_by_cached_key(|entry| {
            let is_file = matches!(entry.kind, ArchiveEntryKind::File { .. });
            (is_file, glib::casefold(&entry.name))
        });
        ArchiveListing {
            archive_uri: self.archive_uri.clone(),
            prefix,
            item_count: names.len(),
            is_truncated: names.len() > entries.len(),
            entries,
            hidden_unsafe_count: self.hidden_unsafe_count,
        }
    }
}

impl ArchiveBrowser {
    /// Reads what the archive at `uri` holds, as opening it does: within
    /// ARC-005's limits only. Blocking.
    ///
    /// # Errors
    ///
    /// The errors of reading the archive, or [`ArchiveError::Cancelled`].
    pub(super) fn contents(&self, uri: &str, cancel: &Cancellation) -> Result<ArchiveContents, ArchiveError> {
        let archive = open_archive(&self.opener, uri, cancel)?;
        let link_targets = archive.link_targets();
        let mut contents = ArchiveContents {
            archive_uri: uri.to_owned(),
            members: Vec::with_capacity(archive.members().len()),
            hidden_unsafe_count: 0,
        };
        for (index, member) in archive.members().iter().enumerate() {
            cancel.check()?;
            let link_target = link_targets.and_then(|targets| targets.get(&index));
            let is_shown =
                link_target.map_or_else(|| is_listable(member), |target| is_listable_link(member, target));
            if is_shown {
                contents.members.push(ShownMember {
                    member: member.clone(),
                    is_link: link_target.is_some(),
                });
            } else {
                contents.hidden_unsafe_count += 1;
            }
        }
        Ok(contents)
    }

    /// Reads what the archive at `uri` holds for a preview, on a GIO
    /// worker thread, for the main loop to await. `cancel` belongs to this
    /// reading alone: it is cancelled when the time is up or the reading is
    /// no longer awaited, so the worker and a RAR's program stop too. A RAR
    /// is read only where its program runs in a sandbox.
    ///
    /// # Errors
    ///
    /// [`ArchiveError::TooLargeToPreview`] or
    /// [`ArchiveError::TooSlowToPreview`] past `limits`,
    /// [`ArchiveError::NoSandbox`] for a RAR where none works, the errors of
    /// reading the archive, or [`ArchiveError::Cancelled`].
    pub async fn contents_in_background(
        &self,
        uri: String,
        limits: ContentsLimits,
        cancel: Cancellation,
    ) -> Result<ArchiveContents, ArchiveError> {
        let budget = Arc::new(Budget {
            limit: limits.bytes,
            read: AtomicU64::new(0),
        });
        let mut browser = self.clone();
        browser.opener = Arc::new(LimitedOpener {
            opener: Arc::clone(&self.opener),
            budget: Arc::clone(&budget),
        });
        let token = cancel.clone();
        let reading = on_worker(move || {
            let read = browser.contents(&uri, &token);
            token.check()?;
            // Whatever the format's reader made of the refused read: the
            // program that converts a RAR takes it for the archive's end.
            if budget.is_spent() {
                return Err(ArchiveError::TooLargeToPreview);
            }
            read
        });
        let _ends_with_this = CancelOnDrop(cancel);
        glib::future_with_timeout(limits.time, reading)
            .await
            .unwrap_or(Err(ArchiveError::TooSlowToPreview))
    }
}

/// Cancels a reading nobody waits for any more: its time is up, or what
/// awaited it is gone.
struct CancelOnDrop(Cancellation);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// How many bytes one reading has read of how many it may, shared by
/// every stream of it (a RAR is fed to its program from a thread of its
/// own).
#[derive(Debug)]
struct Budget {
    limit: u64,
    read: AtomicU64,
}

impl Budget {
    fn is_spent(&self) -> bool {
        self.read.load(Ordering::SeqCst) > self.limit
    }

    /// Counts `count` bytes read, or fails when that is too many.
    fn take(&self, count: usize) -> io::Result<()> {
        self.read.fetch_add(count as u64, Ordering::SeqCst);
        if self.is_spent() {
            return Err(io::Error::other("the archive is too large to preview"));
        }
        Ok(())
    }
}

/// Opens archives for a preview, whose reads take from `budget`.
struct LimitedOpener {
    opener: Arc<dyn ArchiveOpener>,
    budget: Arc<Budget>,
}

impl ArchiveOpener for LimitedOpener {
    fn open(&self, uri: &str, cancel: &Cancellation) -> Result<Box<dyn ArchiveStream>, ArchiveError> {
        Ok(Box::new(LimitedStream {
            stream: self.opener.open(uri, cancel)?,
            budget: Arc::clone(&self.budget),
        }))
    }

    fn only_in_sandbox(&self) -> bool {
        true
    }
}

struct LimitedStream {
    stream: Box<dyn ArchiveStream>,
    budget: Arc<Budget>,
}

impl Read for LimitedStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.stream.read(buffer)?;
        self.budget.take(count)?;
        Ok(count)
    }
}

impl Seek for LimitedStream {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.stream.seek(position)
    }
}
