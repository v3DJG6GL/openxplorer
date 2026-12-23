// SPDX-License-Identifier: AGPL-3.0-only
//! An extraction that goes on from the Extract dialog's check of the
//! archive, running or finished, instead of reading a TAR once more: what
//! it reports and leaves behind, and that a file changed in between never
//! passes on what an earlier one was checked for.

mod archive_support;

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ox_core::archive::{
    ArchiveCheck, ArchiveError, ArchiveFingerprint, ArchiveOpener, ArchiveStream, ExtractionRequest,
    ExtractionSummary, GioArchiveOpener, ZipExtractor,
};
use ox_core::transfer::{Cancellation, Progress, ProgressScope};

use archive_support::{
    file_uri, gio_factory, incompressible_bytes, rar_bytes, zip_bytes, ExtractionFixture, LocalFileOutput,
    RarEntry, TestMember, WriteBehaviour,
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
    /// A read that was held up panics once the gate opens.
    panics: AtomicBool,
}

impl SlowOpener {
    fn letting_through(limit: u64) -> Self {
        Self(Arc::new(Gate {
            limit,
            is_open: Mutex::new(false),
            opened: Condvar::new(),
            held: AtomicUsize::new(0),
            panics: AtomicBool::new(false),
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
            drop(is_open);
            let panics = self.gate.panics.load(Ordering::SeqCst);
            assert!(!panics, "a parser met data it never foresaw");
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
    let extractor = extractor(opener).with_check(check);
    start(fixture, extractor, &fixture.destination, fixture.cancel.clone())
}

/// Extracts the fixture's archive with `extractor` as `Unpacked` in
/// `destination`, on a thread of its own.
fn start(
    fixture: &ExtractionFixture,
    extractor: ZipExtractor,
    destination: &Path,
    cancel: Cancellation,
) -> Extraction {
    let events: Arc<Mutex<Vec<Progress>>> = Arc::default();
    let collected = Arc::clone(&events);
    let mut extractor = extractor.with_progress(move |progress| collected.lock().unwrap().push(progress));
    let request = ExtractionRequest {
        archive_uri: fixture.archive_uri(),
        destination_uri: file_uri(destination),
        folder_name: "Unpacked".to_owned(),
    };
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

/// The bytes read to check the archive count with those unpacked, so the
/// bar goes on from the check.
///
/// parity: ARC-011
#[test]
fn the_bytes_checked_count_with_those_unpacked() {
    let fixture = ExtractionFixture::new();
    let data = incompressible_bytes(900_000);
    write_tar(&fixture.archive, "gz", &[("first.bin", &data)]);

    fixture.extract("Unpacked").expect("extracts");

    let events = fixture.events();
    let bytes_of = |checking: bool| {
        let events = events.iter();
        let events = events.filter(move |event| (event.scope == ProgressScope::Check) == checking);
        events
            .filter_map(|event| event.bytes)
            .map(|bytes| (bytes.batch_written, bytes.batch_size))
    };
    let (checked, _) = bytes_of(true).next_back().expect("the check is reported");
    assert!(checked > 700_000, "{checked}");
    let (begun, _) = bytes_of(false).next().expect("the unpacking is reported");
    assert!(begun >= checked, "{begun} after {checked}");
    let all = checked + 900_000;
    assert_eq!(bytes_of(false).next_back(), Some((all, Some(all))));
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
            assert_eq!(error, ArchiveError::Changed, "{compression} {other:?}");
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

    assert_eq!(result.unwrap_err(), ArchiveError::Changed);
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

/// `bsdtar` converts all of a RAR to list it, but an extraction cannot take
/// that over, so it never waits for a check of one either.
///
/// parity: ARC-008, ARC-022
#[test]
fn a_rar_is_extracted_without_waiting_for_its_check() {
    if glib::find_program_in_path("bsdtar").is_none() {
        eprintln!("bsdtar is not installed: the RAR is not read");
        return;
    }
    let fixture = ExtractionFixture::new();
    let data = incompressible_bytes(2_000_000);
    fs::write(&fixture.archive, rar_bytes(&[RarEntry::file("a.bin", &data)])).unwrap();
    let slow = SlowOpener::letting_through(1_500_000);
    let (check, _inspection) = open_dialog(&fixture, Arc::new(slow.clone()));
    slow.wait_until_held();

    let (running, _) = press_extract(&fixture, opener(), check);
    wait_until("the extraction to end", || running.is_finished());

    running.join().unwrap().expect("extracts");
    let unpacked = fixture.destination.join("Unpacked/a.bin");
    assert_eq!(fs::read(unpacked).unwrap(), data);
    slow.open_the_gate();
}

/// `git archive` starts a TAR with a pax header for the whole archive. It
/// belongs to no member: the archive extracts, from a check or without.
///
/// parity: ARC-008, ARC-024
#[test]
fn a_tar_with_a_header_for_the_whole_archive_extracts() {
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], 'w:' + sys.argv[2], format=tarfile.PAX_FORMAT,\n\
                  \x20                 pax_headers={'comment': 'a' * 40}) as archive:\n\
                  \x20   for name in ('tide.txt', 'n' * 150):\n\
                  \x20       member = tarfile.TarInfo(name); member.size = 4\n\
                  \x20       archive.addfile(member, io.BytesIO(b'high'))\n";
    for compression in ["", "gz"] {
        let fixture = ExtractionFixture::new();
        let mut command = std::process::Command::new("python3");
        command
            .args(["-I", "-c", script])
            .arg(&fixture.archive)
            .arg(compression);
        assert!(command.status().expect("Python 3 writes the archive").success());

        let check = checked_in_dialog(&fixture);
        let (running, events) = press_extract(&fixture, opener(), check);
        running.join().unwrap().expect("extracts from the check");
        fixture.extract("Again").expect("extracts without one");

        assert!(!reads_the_archive_again(&events), "{compression}");
        for folder in ["Unpacked", "Again"] {
            let folder = fixture.destination.join(folder);
            assert_eq!(fs::read(folder.join("tide.txt")).unwrap(), b"high");
            assert_eq!(fs::read(folder.join("n".repeat(150))).unwrap(), b"high");
        }
    }
}

/// On a share nothing identifies the file, so an extraction neither waits
/// for the check nor goes on from it: it reads the archive again.
///
/// parity: ARC-007, ARC-008
#[test]
fn an_archive_that_cannot_be_identified_is_read_again() {
    let fixture = ExtractionFixture::new();
    let data = incompressible_bytes(600_000);
    write_tar(&fixture.archive, "gz", &[("a.bin", &data), ("b.txt", b"tide")]);
    // As the opener of a share, it says nothing about the file.
    let on_a_share = |opener: SlowOpener| -> Arc<dyn ArchiveOpener> {
        Arc::new(move |uri: &str, cancel: &Cancellation| opener.open(uri, cancel))
    };
    for finishes in [false, true] {
        let slow = SlowOpener::letting_through(300_000);
        let (check, inspection) = open_dialog(&fixture, on_a_share(slow.clone()));
        slow.wait_until_held();
        if finishes {
            slow.open_the_gate();
            inspection.join().unwrap().expect("checked");
        }

        let (running, events) =
            press_extract(&fixture, on_a_share(SlowOpener::letting_through(u64::MAX)), check);
        wait_until("the extraction to end", || running.is_finished());

        running.join().unwrap().expect("extracts");
        assert!(reads_the_archive_again(&events), "{finishes}");
        let unpacked = fixture.destination.join("Unpacked");
        assert_eq!(fs::read(unpacked.join("a.bin")).unwrap(), data);
        fs::remove_dir_all(unpacked).unwrap();
        slow.open_the_gate();
    }
}

/// A check whose reader panics ends as damaged, and so does the extraction
/// that waits for it.
///
/// parity: ARC-008, ARC-013
#[test]
fn a_check_that_panics_ends_the_extraction_waiting_for_it() {
    let fixture = ExtractionFixture::new();
    write_tar(
        &fixture.archive,
        "gz",
        &[("a.bin", &incompressible_bytes(600_000))],
    );
    let slow = SlowOpener::letting_through(300_000);
    slow.0.panics.store(true, Ordering::SeqCst);
    let (check, inspection) = open_dialog(&fixture, Arc::new(slow.clone()));
    slow.wait_until_held();
    let (running, events) = press_extract(&fixture, opener(), check);
    wait_until("the first report", || reads_the_archive_again(&events));

    slow.open_the_gate();
    wait_until("the extraction to end", || running.is_finished());

    assert_eq!(running.join().unwrap().unwrap_err(), ArchiveError::DamagedArchive);
    let checked = inspection.join().unwrap();
    assert_eq!(checked.unwrap_err(), ArchiveError::DamagedArchive);
    fixture.assert_no_output();
}

/// Two extractions into one folder that was missing: the one that created
/// it is cancelled and takes it away, while the other still checks its
/// archive. The other creates it again before it asks which names the
/// folder stores, and when it is cancelled too, nothing is left.
///
/// parity: ARC-011, ARC-013, ARC-014
#[test]
fn an_extraction_never_loses_the_folder_another_one_created() {
    for also_cancelled in [false, true] {
        let fixture = ExtractionFixture::new();
        write_tar(
            &fixture.archive,
            "gz",
            &[("high: tide.bin", &incompressible_bytes(600_000))],
        );
        let shared = fixture.destination.join("Charts/2026");
        let start_slowly = |cancel: &Cancellation| {
            let slow = SlowOpener::letting_through(300_000);
            let extractor = extractor(Arc::new(slow.clone())).making_missing_parents();
            let (running, _) = start(&fixture, extractor, &shared, cancel.clone());
            slow.wait_until_held();
            (slow, running)
        };
        let (first_cancel, second_cancel) = (Cancellation::new(), Cancellation::new());
        let (first, first_running) = start_slowly(&first_cancel);
        let was_created = shared.is_dir();
        let (second, second_running) = start_slowly(&second_cancel);

        first_cancel.cancel();
        first.open_the_gate();
        let cancelled = first_running.join().unwrap();
        let is_gone = fixture.destination_names().is_empty();
        if also_cancelled {
            second_cancel.cancel();
        }
        second.open_the_gate();
        let extracted = second_running.join().unwrap();

        assert!(was_created);
        assert_eq!(cancelled.unwrap_err(), ArchiveError::Cancelled);
        assert!(is_gone, "nothing was extracted into it");
        if also_cancelled {
            assert_eq!(extracted.unwrap_err(), ArchiveError::Cancelled);
            fixture.assert_no_output();
        } else {
            extracted.expect("extracts into the folder created again");
            assert!(shared.join("Unpacked/high: tide.bin").is_file());
        }
    }
}

/// A failure tells whether the archive was refused, as its check in the
/// dialog refuses it, or something else went wrong.
///
/// parity: ARC-008, ARC-010
#[test]
fn a_refusal_of_the_archive_is_told_from_other_failures() {
    let was_refused_writing = |fixture: &ExtractionFixture, output| {
        let refused = Arc::new(AtomicBool::new(false));
        let extractor = fixture.extractor_with(gio_factory(), Arc::new(output));
        let mut extractor = extractor.telling_refusal(Arc::clone(&refused));
        let extracted = fixture.extract_with(&mut extractor, "Unpacked");
        assert!(extracted.is_err());
        refused.load(Ordering::SeqCst)
    };
    let was_refused = |fixture: &_| was_refused_writing(fixture, LocalFileOutput::owner_only());
    let fixture = ExtractionFixture::new();

    write_tar(&fixture.archive, "", &[("up/../../b.txt", b"x")]);
    assert!(was_refused(&fixture), "an unsafe name");
    fs::write(&fixture.archive, b"no archive").unwrap();
    assert!(was_refused(&fixture), "no archive");
    write_tar(&fixture.archive, "", &[("b.txt", b"tide")]);
    let full = LocalFileOutput::failing(WriteBehaviour::DiskFull);
    assert!(!was_refused_writing(&fixture, full), "the disk is full");
    fs::create_dir(fixture.destination.join("Unpacked")).unwrap();
    assert!(!was_refused(&fixture), "the name is taken");
}
