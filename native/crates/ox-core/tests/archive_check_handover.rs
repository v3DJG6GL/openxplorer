// SPDX-License-Identifier: AGPL-3.0-only
//! An extraction that goes on from the Extract dialog's check of the
//! archive, running or finished, instead of reading a TAR once more: what
//! it reports and leaves behind, and that a file changed in between never
//! passes on what an earlier one was checked for.

mod archive_support;

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ox_core::archive::{
    ArchiveCheck, ArchiveError, ArchiveFingerprint, ArchiveOpener, ArchiveStream, ExtractionRequest,
    ExtractionSummary, GioArchiveOpener, ZipExtractor,
};
use ox_core::transfer::{Cancellation, Progress, ProgressScope};

use archive_support::{
    file_uri, gio_factory, incompressible_bytes, zip_bytes, ExtractionFixture, LocalFileOutput, TestMember,
};

/// How long a test waits for another thread before it fails.
const PATIENCE: Duration = Duration::from_secs(30);

/// Opens archives as the app does, but lets only the first `limit` bytes
/// of the archive through until it is opened, like a very slow disk.
#[derive(Clone)]
struct SlowOpener(Arc<Gate>);

struct Gate {
    limit: u64,
    is_open: Mutex<bool>,
    opened: Condvar,
    /// How many reads the gate held up.
    held: AtomicUsize,
}

impl SlowOpener {
    fn letting_through(limit: u64) -> Self {
        Self(Arc::new(Gate {
            limit,
            is_open: Mutex::new(false),
            opened: Condvar::new(),
            held: AtomicUsize::new(0),
        }))
    }

    fn open_the_gate(&self) {
        *self.0.is_open.lock().unwrap() = true;
        self.0.opened.notify_all();
    }

    fn wait_until_held(&self) {
        wait_until("a read to wait", || self.0.held.load(Ordering::SeqCst) > 0);
    }
}

impl ArchiveOpener for SlowOpener {
    fn open(&self, uri: &str, cancel: &Cancellation) -> Result<Box<dyn ArchiveStream>, ArchiveError> {
        Ok(self.open_identified(uri, cancel)?.0)
    }

    fn open_identified(
        &self,
        uri: &str,
        cancel: &Cancellation,
    ) -> Result<(Box<dyn ArchiveStream>, Option<ArchiveFingerprint>), ArchiveError> {
        let (stream, fingerprint) = GioArchiveOpener.open_identified(uri, cancel)?;
        let gate = Arc::clone(&self.0);
        Ok((Box::new(SlowStream { stream, gate }), fingerprint))
    }
}

struct SlowStream {
    stream: Box<dyn ArchiveStream>,
    gate: Arc<Gate>,
}

impl Read for SlowStream {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.stream.stream_position()? >= self.gate.limit {
            let mut is_open = self.gate.is_open.lock().unwrap();
            while !*is_open {
                self.gate.held.fetch_add(1, Ordering::SeqCst);
                is_open = self.gate.opened.wait(is_open).unwrap();
            }
        }
        self.stream.read(buffer)
    }
}

impl Seek for SlowStream {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.stream.seek(position)
    }
}

fn wait_until(what: &str, mut is_so: impl FnMut() -> bool) {
    let begun = Instant::now();
    while !is_so() {
        assert!(begun.elapsed() < PATIENCE, "waited too long for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Writes a TAR of `entries` (name, data) to `path`, as `compression` of
/// Python's `tarfile` (`gz`, `xz`, `bz2`, or empty for none).
fn write_tar(path: &Path, compression: &str, entries: &[(&str, &[u8])]) {
    let sources = tempfile::tempdir().expect("a folder for the data");
    let script = "import sys, tarfile\n\
                  with tarfile.open(sys.argv[1], 'w:' + sys.argv[2]) as archive:\n\
                  \x20   for name, source in zip(sys.argv[3::2], sys.argv[4::2]):\n\
                  \x20       archive.add(source, name)\n";
    let mut command = std::process::Command::new("python3");
    command.args(["-I", "-c", script]).arg(path).arg(compression);
    for (index, (name, data)) in entries.iter().enumerate() {
        let source = sources.path().join(index.to_string());
        fs::write(&source, data).expect("the data");
        command.arg(name).arg(source);
    }
    let status = command.status().expect("Python 3 writes the archive");
    assert!(status.success());
}

/// The dialog opens: a check of the fixture's archive reading with
/// `opener`, and the thread its result comes to.
fn open_dialog(
    fixture: &ExtractionFixture,
    opener: Arc<dyn ArchiveOpener>,
) -> (
    ArchiveCheck,
    thread::JoinHandle<Result<ExtractionSummary, ArchiveError>>,
) {
    let (check, inspection) = extractor(opener).start_check(fixture.archive_uri());
    let result = thread::spawn(move || glib::MainContext::new().block_on(inspection));
    (check, result)
}

/// [`open_dialog`] with the app's opener, once the check passed.
fn checked_in_dialog(fixture: &ExtractionFixture) -> ArchiveCheck {
    let (check, inspection) = open_dialog(fixture, opener());
    inspection.join().unwrap().expect("checked");
    check
}

/// A running extraction, and what it reported so far.
type Extraction = (
    thread::JoinHandle<Result<(), ArchiveError>>,
    Arc<Mutex<Vec<Progress>>>,
);

/// The user presses Extract: an extraction going on from `check`, on a
/// thread of its own, reading with `opener`.
fn press_extract(
    fixture: &ExtractionFixture,
    opener: Arc<dyn ArchiveOpener>,
    check: ArchiveCheck,
) -> Extraction {
    let events: Arc<Mutex<Vec<Progress>>> = Arc::default();
    let collected = Arc::clone(&events);
    let mut extractor = extractor(opener)
        .with_check(check)
        .with_progress(move |progress| collected.lock().unwrap().push(progress));
    let request = ExtractionRequest {
        archive_uri: fixture.archive_uri(),
        destination_uri: fixture.destination_uri(),
        folder_name: "Unpacked".to_owned(),
    };
    let cancel = fixture.cancel.clone();
    let running = thread::spawn(move || extractor.extract(&request, &cancel).map(|_| ()));
    (running, events)
}

fn extractor(opener: Arc<dyn ArchiveOpener>) -> ZipExtractor {
    ZipExtractor::new(opener, gio_factory(), Arc::new(LocalFileOutput::owner_only()))
}

/// Whether some report says how far a check read the archive.
fn reads_the_archive_again(events: &Mutex<Vec<Progress>>) -> bool {
    let events = events.lock().unwrap();
    events
        .iter()
        .any(|event| event.scope == ProgressScope::Check && event.bytes.is_some())
}

/// Extract while the dialog still checks: the extraction starts at once,
/// shows how far the check is, writes nothing before it ended, and then
/// goes on from it. The bar runs through both parts and never goes back.
///
/// parity: ARC-008, ARC-011, ARC-013
#[test]
fn extracting_during_the_check_goes_on_from_it() {
    let fixture = ExtractionFixture::new();
    let (first, second) = (incompressible_bytes(900_000), incompressible_bytes(400_000));
    write_tar(
        &fixture.archive,
        "gz",
        &[("first.bin", &first), ("second.bin", &second)],
    );
    let slow = SlowOpener::letting_through(500_000);
    let (check, inspection) = open_dialog(&fixture, Arc::new(slow.clone()));
    slow.wait_until_held();

    let (running, events) = press_extract(&fixture, opener(), check);
    wait_until("the first report", || reads_the_archive_again(&events));
    thread::sleep(Duration::from_millis(200));
    let is_waiting = !running.is_finished();
    let names_before = fixture.destination_names();
    slow.open_the_gate();
    running.join().unwrap().expect("extracts");

    assert!(is_waiting, "nothing is unpacked before every name is checked");
    assert_eq!(names_before, Vec::<String>::new());
    let unpacked = fixture.destination.join("Unpacked");
    assert_eq!(fs::read(unpacked.join("first.bin")).unwrap(), first);
    assert_eq!(fs::read(unpacked.join("second.bin")).unwrap(), second);
    assert_eq!(slow.0.held.load(Ordering::SeqCst), 1, "one reading did it");
    let summary = inspection.join().unwrap().expect("checked");
    assert_eq!(summary.file_count, 2);
    let events = events.lock().unwrap();
    let begun = events
        .iter()
        .position(|event| event.scope != ProgressScope::Check)
        .expect("the unpacking is reported");
    let (checking, unpacking) = events.split_at(begun);
    assert!(checking
        .iter()
        .all(|event| event.label == "Checking archive contents…"
            && event.name.as_deref() == Some("sample.zip")));
    assert!(unpacking.iter().all(|event| event.scope != ProgressScope::Check));
    let done: Vec<(u64, u64)> = events
        .iter()
        .filter_map(|event| event.bytes)
        .map(|bytes| (bytes.batch_written, bytes.batch_size.expect("a total")))
        .collect();
    let never_goes_back = done.windows(2).all(|pair| {
        u128::from(pair[0].0) * u128::from(pair[1].1) <= u128::from(pair[1].0) * u128::from(pair[0].1)
    });
    assert!(never_goes_back, "{done:?}");
    assert!(done.last().is_some_and(|(done, total)| done == total), "{done:?}");
}

fn opener() -> Arc<dyn ArchiveOpener> {
    Arc::new(GioArchiveOpener)
}

/// A finished check is not repeated, whatever the compression.
///
/// parity: ARC-008, ARC-024
#[test]
fn a_finished_check_is_not_repeated() {
    for compression in ["", "gz", "bz2", "xz"] {
        let fixture = ExtractionFixture::new();
        let data = incompressible_bytes(300_000);
        write_tar(
            &fixture.archive,
            compression,
            &[("maps/coast.bin", &data), ("notes.txt", b"tide")],
        );
        let check = checked_in_dialog(&fixture);

        let (running, events) = press_extract(&fixture, opener(), check);
        running.join().unwrap().expect("extracts");

        assert!(!reads_the_archive_again(&events), "{compression}");
        let unpacked = fixture.destination.join("Unpacked");
        assert_eq!(fs::read(unpacked.join("maps/coast.bin")).unwrap(), data);
        assert_eq!(fs::read(unpacked.join("notes.txt")).unwrap(), b"tide");
    }
}

/// Cancel while the archive is checked ends the extraction at once, even
/// with a read that hangs, leaves nothing, and stops the check.
///
/// parity: ARC-011, ARC-013
#[test]
fn cancelling_during_the_check_leaves_nothing() {
    let fixture = ExtractionFixture::new();
    write_tar(
        &fixture.archive,
        "gz",
        &[("first.bin", &incompressible_bytes(900_000))],
    );
    let slow = SlowOpener::letting_through(300_000);
    let (check, inspection) = open_dialog(&fixture, Arc::new(slow.clone()));
    slow.wait_until_held();
    let (running, events) = press_extract(&fixture, opener(), check);
    wait_until("the first report", || reads_the_archive_again(&events));

    fixture.cancel.cancel();
    wait_until("the extraction to end", || running.is_finished());

    assert_eq!(running.join().unwrap().unwrap_err(), ArchiveError::Cancelled);
    fixture.assert_no_output();
    slow.open_the_gate();
    let checked = inspection.join().unwrap();
    assert_eq!(checked.unwrap_err(), ArchiveError::Cancelled);
}

/// An unsafe name the check finds after Extract was pressed refuses the
/// extraction as it refuses the dialog, with nothing written.
///
/// parity: ARC-011, ARC-014
#[test]
fn a_refusal_during_the_check_writes_nothing() {
    let fixture = ExtractionFixture::new();
    let data = incompressible_bytes(600_000);
    write_tar(
        &fixture.archive,
        "gz",
        &[("a.bin", &data), ("up/../../b.txt", b"x")],
    );
    let slow = SlowOpener::letting_through(300_000);
    let (check, _inspection) = open_dialog(&fixture, Arc::new(slow.clone()));
    slow.wait_until_held();
    let (running, events) = press_extract(&fixture, opener(), check);
    wait_until("the first report", || reads_the_archive_again(&events));

    slow.open_the_gate();

    assert_eq!(
        running.join().unwrap().unwrap_err(),
        ArchiveError::PathUnsafeForShares
    );
    fixture.assert_no_output();
}

/// An archive changed or replaced after its check is read again, even
/// with the size and the modification time it had.
///
/// parity: ARC-008, ARC-014
#[test]
fn an_archive_changed_after_the_check_is_read_again() {
    for replaces in [false, true] {
        let fixture = ExtractionFixture::new();
        write_tar(&fixture.archive, "", &[("before.txt", b"the first tide")]);
        let modified = fs::metadata(&fixture.archive).unwrap().modified().unwrap();
        let check = checked_in_dialog(&fixture);
        let other = fixture.root.join("other.tar");
        write_tar(&other, "", &[("behind.txt", b"the other tide")]);
        if replaces {
            fs::rename(&other, &fixture.archive).unwrap();
        } else {
            fs::write(&fixture.archive, fs::read(&other).unwrap()).unwrap();
        }
        let file = File::options().write(true).open(&fixture.archive).unwrap();
        file.set_modified(modified).unwrap();

        let (running, _) = press_extract(&fixture, opener(), check);
        running.join().unwrap().expect("extracts what is there now");

        let unpacked = fixture.destination.join("Unpacked");
        assert!(!unpacked.join("before.txt").exists());
        assert_eq!(fs::read(unpacked.join("behind.txt")).unwrap(), b"the other tide");
    }
}

/// Reads another archive than the one checked while calling it the same,
/// unchanged file.
struct Forger {
    shown: String,
    read: String,
}

impl ArchiveOpener for Forger {
    fn open(&self, _uri: &str, cancel: &Cancellation) -> Result<Box<dyn ArchiveStream>, ArchiveError> {
        GioArchiveOpener.open(&self.read, cancel)
    }

    fn open_identified(
        &self,
        uri: &str,
        cancel: &Cancellation,
    ) -> Result<(Box<dyn ArchiveStream>, Option<ArchiveFingerprint>), ArchiveError> {
        let (_, fingerprint) = GioArchiveOpener.open_identified(&self.shown, cancel)?;
        Ok((self.open(uri, cancel)?, fingerprint))
    }
}

/// Should a file change without a trace, the data of a member with
/// another header than the checked one is never taken for the checked
/// member's: another name, another size, or the same items in another
/// order stop the extraction, with nothing left behind.
///
/// parity: ARC-013, ARC-014, ARC-017
#[test]
fn another_header_than_the_checked_one_stops_the_extraction() {
    let checked: &[(&str, &[u8])] = &[("a.txt", b"first"), ("b.txt", b"other")];
    let others: [&[(&str, &[u8])]; 4] = [
        &[("a.txt", b"first"), ("c.txt", b"other")],
        &[("a.txt", b"first"), ("b.txt", b"other and more")],
        &[("b.txt", b"other"), ("a.txt", b"first")],
        &[("extra", b""), ("a.txt", b"first"), ("b.txt", b"other")],
    ];
    for compression in ["", "gz"] {
        for other in others {
            let fixture = ExtractionFixture::new();
            write_tar(&fixture.archive, compression, checked);
            let changed = fixture.root.join("changed");
            write_tar(&changed, compression, other);
            let check = checked_in_dialog(&fixture);
            let forger = Forger {
                shown: fixture.archive_uri(),
                read: file_uri(&changed),
            };

            let (running, _) = press_extract(&fixture, Arc::new(forger), check);

            let error = running.join().unwrap().unwrap_err();
            assert_eq!(error, ArchiveError::TarChanged, "{compression} {other:?}");
            fixture.assert_no_output();
        }
    }
}

/// The same within one extraction: a TAR written to while its members are
/// unpacked.
///
/// parity: ARC-013, ARC-014
#[test]
fn a_tar_written_to_while_it_is_unpacked_stops_the_extraction() {
    let fixture = ExtractionFixture::new();
    let data = incompressible_bytes(200_000);
    let (before, after) = (fixture.root.join("before"), fixture.root.join("after"));
    write_tar(&before, "", &[("a.bin", &data), ("b.txt", b"tide")]);
    write_tar(&after, "", &[("a.bin", &data), ("c.txt", b"tide")]);
    fs::copy(&before, &fixture.archive).unwrap();
    let (archive, changed) = (fixture.archive.clone(), fs::read(&after).unwrap());
    let mut extractor = extractor(opener()).with_progress(move |progress| {
        if progress.scope == ProgressScope::File {
            let mut file = File::options().write(true).open(&archive).unwrap();
            file.write_all(&changed).unwrap();
        }
    });

    let result = fixture.extract_with(&mut extractor, "Unpacked");

    assert_eq!(result.unwrap_err(), ArchiveError::TarChanged);
    fixture.assert_no_output();
}

/// A ZIP's directory is read in no time, so an extraction never waits for
/// a check of one, however long that takes.
///
/// parity: ARC-008
#[test]
fn a_zip_is_extracted_without_waiting_for_its_check() {
    let fixture = ExtractionFixture::new();
    let data = incompressible_bytes(200_000);
    fs::write(&fixture.archive, zip_bytes(&[TestMember::file("a.bin", &data)])).unwrap();
    let slow = SlowOpener::letting_through(1000);
    let (check, _inspection) = open_dialog(&fixture, Arc::new(slow.clone()));
    slow.wait_until_held();

    let (running, events) = press_extract(&fixture, opener(), check);
    wait_until("the extraction to end", || running.is_finished());

    running.join().unwrap().expect("extracts");
    assert!(!reads_the_archive_again(&events));
    let unpacked = fixture.destination.join("Unpacked/a.bin");
    assert_eq!(fs::read(unpacked).unwrap(), data);
    slow.open_the_gate();
}
