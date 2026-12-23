// SPDX-License-Identifier: AGPL-3.0-only
//! Progress of compressing and extracting, in the terms a copy reports it
//! (OPS-021): the bytes processed against the whole job's size, the files
//! done out of all of them and the file being handled. The progress window
//! then shows the bar, its "N% complete" title, the speed graph, the time
//! left, the items remaining and the name as it does for a copy, moving
//! block by block through a single large file.

use gio::prelude::*;

use super::tar::TarRead;
use crate::transfer::{progress_fraction, ByteProgress, ItemCount, Progress, ProgressScope};

/// How far a job is: the bytes and files done and in all.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct JobProgress {
    /// Bytes processed, including earlier files.
    pub(super) bytes_done: u64,
    /// Bytes the whole job processes.
    pub(super) bytes_total: u64,
    /// Files finished.
    pub(super) files_done: u64,
    /// Files the whole job handles.
    pub(super) files_total: u64,
}

impl JobProgress {
    /// The files done of all of them, when the job handles any.
    fn items(&self) -> Option<ItemCount> {
        (self.files_total > 0).then_some(ItemCount {
            done: self.files_done.min(self.files_total),
            total: self.files_total,
        })
    }

    /// A report on the file `path` (an archive path, `Photos/a.jpg`),
    /// `written` bytes into its `size`, labelled `label`. `bytes_done`
    /// already counts `written`.
    pub(super) fn file_report(&self, label: String, path: &str, (written, size): (u64, u64)) -> Progress {
        Progress {
            label,
            fraction: progress_fraction(written, size),
            scope: ProgressScope::File,
            bytes: Some(ByteProgress {
                file_written: written,
                file_size: size,
                batch_written: self.bytes_done,
                batch_size: Some(self.bytes_total),
                file_started: written == 0,
                verifying: false,
                speed_limit_mib: 0,
            }),
            items: self.items(),
            name: Some(last_segment(path).to_owned()),
        }
    }

    /// The report that ends the job, labelled `label`: every item done.
    pub(super) fn finished_report(&self, label: String) -> Progress {
        Progress {
            label,
            fraction: 1.0,
            scope: ProgressScope::Batch,
            bytes: None,
            items: self.items().map(|items| ItemCount {
                done: items.total,
                ..items
            }),
            name: None,
        }
    }
}

/// Progress of the first step of an extraction: checking the archive.
///
/// Reading a compressed TAR's headers unpacks all of it, and unpacking its
/// files does so again, so the check is half of the job: its bytes, as
/// they are unpacked, count with those written next, and the bar, the
/// speed and the time left run through both. So it is with a RAR that
/// `bsdtar` converts into a TAR. Any other archive lists its files without
/// unpacking them and is checked in no time, without a report of how far.
#[derive(Debug)]
pub(super) struct CheckProgress {
    label: String,
    name: String,
    /// The unpacked bytes before the first report, read before the
    /// extraction began, by the check it goes on from.
    before: Option<u64>,
    /// The unpacked bytes read since then.
    bytes: u64,
}

impl CheckProgress {
    /// The check of the archive at `uri`.
    pub(super) fn of(uri: &str) -> Self {
        let name = gio::File::for_uri(uri).basename();
        Self {
            label: crate::i18n::gettext("Checking archive contents…"),
            name: name.map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            before: None,
            bytes: 0,
        }
    }

    /// The report that the check begins.
    pub(super) fn started(&self) -> Progress {
        Progress {
            label: self.label.clone(),
            fraction: 0.0,
            scope: ProgressScope::Check,
            bytes: None,
            items: None,
            name: Some(self.name.clone()),
        }
    }

    /// The report that the archive is read as far as `read`.
    pub(super) fn report(&mut self, read: TarRead) -> Progress {
        let before = *self.before.get_or_insert(read.unpacked);
        // An archive that changed since its check is read from the start.
        self.bytes = self.bytes.max(read.unpacked.saturating_sub(before));
        // What the archive unpacks to, by what the part read did, counted
        // twice: it is unpacked once more for its files.
        let unpacked = u128::from(read.unpacked) * u128::from(read.length) / u128::from(read.packed.max(1));
        let whole = u64::try_from(unpacked * 2).unwrap_or(u64::MAX);
        let total = whole.saturating_sub(before).max(self.bytes);
        Progress {
            fraction: progress_fraction(self.bytes, total),
            bytes: Some(ByteProgress {
                file_written: read.packed,
                file_size: read.length,
                batch_written: self.bytes,
                batch_size: Some(total),
                file_started: false,
                verifying: false,
                speed_limit_mib: 0,
            }),
            ..self.started()
        }
    }

    /// The bytes the check read, for the reports that follow it.
    pub(super) fn bytes(&self) -> u64 {
        self.bytes
    }
}

/// The last segment of an archive path: `a.jpg` of `Photos/a.jpg`.
fn last_segment(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed.rsplit('/').next().unwrap_or(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An archive that changed since its check is read from the start; the
    /// bar waits there until it is as far again.
    ///
    /// parity: ARC-008
    #[test]
    fn the_check_never_goes_back() {
        let read = |unpacked| TarRead {
            packed: unpacked / 2,
            length: 500,
            unpacked,
            is_converted: false,
        };
        let mut check = CheckProgress::of("file:///fixture/Tidewater.tar.gz");
        let reports = [100, 500, 50, 300, 900].map(|unpacked| check.report(read(unpacked)));

        let done = reports.map(|report| report.bytes.expect("bytes").batch_written);
        assert_eq!(done, [0, 400, 400, 400, 800]);
        assert_eq!(check.bytes(), 800);
    }

    #[test]
    fn a_report_names_the_file_and_counts_the_job() {
        let job = JobProgress {
            bytes_done: 150,
            bytes_total: 400,
            files_done: 1,
            files_total: 3,
        };

        let report = job.file_report(
            "Compressing Photos/a.jpg (2/3)".to_owned(),
            "Photos/a.jpg",
            (50, 200),
        );

        assert_eq!(report.name.as_deref(), Some("a.jpg"));
        assert_eq!(report.scope, ProgressScope::File);
        assert!((report.fraction - 0.25).abs() < f64::EPSILON);
        let bytes = report.bytes.unwrap();
        assert_eq!((bytes.batch_written, bytes.batch_size), (150, Some(400)));
        assert_eq!(report.items, Some(ItemCount { done: 1, total: 3 }));
        let finished = job.finished_report("Compressed Photos.zip".to_owned());
        assert_eq!(finished.items, Some(ItemCount { done: 3, total: 3 }));
        assert!((finished.fraction - 1.0).abs() < f64::EPSILON);
        assert_eq!(JobProgress::default().finished_report(String::new()).items, None);
    }
}
