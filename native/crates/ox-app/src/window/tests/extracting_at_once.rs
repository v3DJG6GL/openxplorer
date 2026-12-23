// SPDX-License-Identifier: AGPL-3.0-only
//! Extract all… pressed while the dialog still checks the archive: the
//! extraction starts at once and shows that check as its first step.
//!
//! With `OX_NATIVE_CAPTURE_DIR` set, these also save
//! `native-extract-checking-{light,dark}.png`,
//! `native-extract-checking-rar-{light,dark}.png`,
//! `native-extract-checking-details-{light,dark}.png` and
//! `native-extract-refused-{light,dark}.png`.

use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use gtk::prelude::*;
use ox_core::archive::{ArchiveError, ArchiveFingerprint, ArchiveOpener, ArchiveStream, GioArchiveOpener};
use ox_core::location::file_uri;
use ox_core::transfer::Cancellation;

use super::item_dialogs::{press, texts};
use crate::dialog::DialogFrame;
use crate::test_support::harness::{capture_in_both_themes, descendants, wait_until, Fixture, TestWindow};
use crate::window::archive_actions::open_archives_with_for_tests;
use crate::window::progress_window::ProgressWindow;

const CHECKING: &str = "Checking archive contents…";

/// Lets only so many quarters of an archive through, and holds up reads
/// after them, like an archive that takes long to read.
struct Gate {
    quarters: Mutex<u64>,
    moved: Condvar,
    held_a_read: AtomicBool,
}

impl Gate {
    fn let_through(&self, quarters: u64) {
        *self.quarters.lock().expect("the gate") = quarters;
        self.moved.notify_all();
    }

    /// Holds nothing up any more, not even the read that finds the end.
    fn open(&self) {
        self.let_through(5);
    }
}

struct SlowOpener(Arc<Gate>);

impl ArchiveOpener for SlowOpener {
    fn open(&self, uri: &str, cancel: &Cancellation) -> Result<Box<dyn ArchiveStream>, ArchiveError> {
        Ok(self.open_identified(uri, cancel)?.0)
    }

    fn open_identified(
        &self,
        uri: &str,
        cancel: &Cancellation,
    ) -> Result<(Box<dyn ArchiveStream>, Option<ArchiveFingerprint>), ArchiveError> {
        let (mut stream, fingerprint) = GioArchiveOpener.open_identified(uri, cancel)?;
        let length = stream.seek(SeekFrom::End(0))?;
        stream.rewind()?;
        let gate = Arc::clone(&self.0);
        Ok((Box::new(SlowStream { stream, length, gate }), fingerprint))
    }
}

struct SlowStream {
    stream: Box<dyn ArchiveStream>,
    length: u64,
    gate: Arc<Gate>,
}

impl Read for SlowStream {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let position = self.stream.stream_position()?;
        let mut quarters = self.gate.quarters.lock().expect("the gate");
        while position * 4 >= self.length * *quarters {
            self.gate.held_a_read.store(true, Ordering::SeqCst);
            quarters = self.gate.moved.wait(quarters).expect("the gate");
        }
        drop(quarters);
        self.stream.read(buffer)
    }
}

impl Seek for SlowStream {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.stream.seek(position)
    }
}

/// Writes a gzipped TAR of a big file and one named as the second argument.
const WRITE_TAR: &str = "import io, random, sys, tarfile\n\
    data = random.Random(1).randbytes(1500000)\n\
    with tarfile.open(sys.argv[1], 'w:gz') as archive:\n\
    \x20   for name, data in (('Charts/coast.bin', data), (sys.argv[2], b'high')):\n\
    \x20       member = tarfile.TarInfo(name); member.size = len(data)\n\
    \x20       archive.addfile(member, io.BytesIO(data))\n";
/// Writes a RAR 4 that stores one big file named as the second argument.
const WRITE_RAR: &str = "import random, struct, sys, zlib\n\
    data = random.Random(1).randbytes(6000000)\n\
    name = sys.argv[2].encode()\n\
    def block(kind, flags, fields):\n\
    \x20   header = struct.pack('<BHH', kind, flags, 7 + len(fields)) + fields\n\
    \x20   return struct.pack('<H', zlib.crc32(header) & 0xffff) + header\n\
    fields = struct.pack('<IIBIIBBHI', len(data), len(data), 3, zlib.crc32(data), 0x5d880000,\n\
    \x20                    20, 0x30, len(name), 0o100644) + name\n\
    with open(sys.argv[1], 'wb') as archive:\n\
    \x20   archive.write(b'Rar!\\x1a\\x07\\x00' + block(0x73, 0, bytes(6)) + block(0x74, 0x8000, fields)\n\
    \x20                 + data + block(0x7b, 0x4000, b''))\n";

/// The Extract dialog of an archive whose check a gate holds up half-way.
struct SlowCheck {
    gate: Arc<Gate>,
    test: TestWindow,
    frame: DialogFrame,
    fixture: Fixture,
}

impl SlowCheck {
    /// The dialog for `Tidewater.tar.gz` of a big file and `last`.
    fn of_an_archive_with(last: &str) -> Self {
        Self::of("Tidewater.tar.gz", WRITE_TAR, last)
    }

    /// The dialog for the archive `name` that the Python `script` writes,
    /// given `member`.
    fn of(name: &str, script: &str, member: &str) -> Self {
        let fixture = Fixture::standard();
        let status = std::process::Command::new("python3")
            .args(["-I", "-c", script])
            .arg(fixture.path(name))
            .arg(member)
            .status()
            .expect("Python 3 writes the fixture archive");
        assert!(status.success());
        let gate = Arc::new(Gate {
            quarters: Mutex::new(2),
            moved: Condvar::new(),
            held_a_read: AtomicBool::new(false),
        });
        open_archives_with_for_tests(Some(Arc::new(SlowOpener(Arc::clone(&gate)))));
        let test = TestWindow::open(&fixture.uri());
        test.select_named(name);
        test.activate("extract-all", None);
        let frame = test.wait_for_dialog("the Extract dialog");
        wait_until("the check to be under way", || {
            gate.held_a_read.load(Ordering::SeqCst)
        });
        Self {
            gate,
            test,
            frame,
            fixture,
        }
    }

    /// Presses Extract for the folder `target`.
    fn press_extract_to(&self, target: &Path) {
        descendants::<gtk::Entry>(&self.frame)[0].set_text(&target.display().to_string());
        press(&self.frame, "Extract");
    }

    /// Presses Extract for the missing folder `Unpacked/2026`, and waits
    /// until the progress says that the archive is checked.
    fn extract(&self) {
        self.press_extract_to(&self.fixture.path("Unpacked/2026"));
        let panel = self.test.window.transfer_panel();
        wait_until("the check to show", || panel.status_text() == CHECKING);
    }
}

impl Drop for SlowCheck {
    fn drop(&mut self) {
        self.gate.open();
        open_archives_with_for_tests(None);
    }
}

/// Extract never waits for the dialog's check: the dialog closes, and the
/// progress window says what is checked and how far it is. Nothing is
/// extracted until the whole archive passed.
///
/// parity: ARC-008, ARC-009, ARC-011
#[gtk::test]
fn extract_starts_at_once_and_shows_the_check() {
    let slow = SlowCheck::of_an_archive_with("notes.txt");
    let window = ProgressWindow::of(&slow.test.context);
    window.set_show_delay(Duration::ZERO);

    slow.extract();

    let panel = slow.test.window.transfer_panel();
    let dialog_is_open = slow.test.shown_dialog().is_some();
    wait_until("the progress window", || window.is_visible());
    let share_at_first = panel.fraction();
    slow.gate.let_through(3);
    wait_until("the bar to move", || panel.fraction() > 0.12);
    let shown = texts(&window);
    let share = panel.fraction();
    capture_in_both_themes(&window, "native-extract-checking");
    window.press_details();
    capture_in_both_themes(&window, "native-extract-checking-details");
    window.press_details();
    let target = slow.fixture.path("Unpacked/2026");
    let extracted_early = target.exists();
    slow.gate.open();
    wait_until("the extracted folder", || {
        slow.test.window.current_uri() == Some(file_uri(&target))
    });

    assert!(!dialog_is_open, "the dialog closes at once");
    assert!(shown.iter().any(|text| text == CHECKING), "{shown:?}");
    // Of the second half of the check and the unpacking, a quarter of an
    // archive out of one and a half is done.
    assert!(share_at_first < 0.01, "{share_at_first}");
    assert!((0.12..0.2).contains(&share), "{share}");
    assert!(!extracted_early);
    assert_eq!(
        std::fs::read(target.join("notes.txt")).expect("extracted"),
        b"high"
    );
    super::file_ops_support::assert_ended_without_a_message(&slow.test);
}

/// Listing a RAR takes as long as unpacking it, so its check shows how far
/// it is too.
///
/// parity: ARC-011, ARC-022
#[gtk::test]
fn the_check_of_a_rar_shows_how_far_it_is() {
    if glib::find_program_in_path("bsdtar").is_none() {
        eprintln!("bsdtar is not installed: the RAR is not read");
        return;
    }
    let slow = SlowCheck::of("Tidewater.rar", WRITE_RAR, "coast.bin");
    let window = ProgressWindow::of(&slow.test.context);
    window.set_show_delay(Duration::ZERO);

    slow.extract();

    let panel = slow.test.window.transfer_panel();
    wait_until("the progress window", || window.is_visible());
    // Half of the RAR is a quarter of checking and unpacking it.
    wait_until("the bar to move", || panel.fraction() > 0.2);
    let share = panel.fraction();
    capture_in_both_themes(&window, "native-extract-checking-rar");
    slow.gate.open();
    let target = slow.fixture.path("Unpacked/2026");
    wait_until("the extracted folder", || {
        slow.test.window.current_uri() == Some(file_uri(&target))
    });

    assert!(share < 0.26, "{share}");
    let extracted = std::fs::metadata(target.join("coast.bin")).expect("extracted");
    assert_eq!(extracted.len(), 6_000_000);
}

/// A refusal after Extract was pressed shows as any extraction error, with
/// Open in archive manager, as the dialog offers it for a refusal; and the
/// folder typed for it, created with its parents, is gone again.
///
/// parity: ARC-009, ARC-010, ARC-013, ARC-014
#[gtk::test]
fn a_refusal_while_extracting_shows_and_leaves_no_folder() {
    let slow = SlowCheck::of_an_archive_with("up/../../notes.txt");
    slow.extract();

    slow.gate.open();
    let refusal = slow.test.wait_for_dialog("why nothing was extracted");

    let reason = ArchiveError::PathUnsafeForShares.to_string();
    let shown = texts(&refusal);
    assert!(shown.iter().any(|text| text.contains(&reason)), "{shown:?}");
    assert!(!slow.test.window.is_writing_files());
    assert!(!slow.fixture.path("Unpacked").exists());
    assert_eq!(refusal.button_labels(), ["Open in archive manager", "OK"]);
    capture_in_both_themes(&slow.test.window, "native-extract-refused");
    press(&refusal, "Open in archive manager");
    let launches = || slow.test.context.recorded_launches();
    wait_until("the launch", || !launches().is_empty());
    assert_eq!(launches(), [slow.fixture.uri_of("Tidewater.tar.gz")]);
    assert!(slow.test.shown_dialog().is_none());
}

/// Any other failure has nothing to do with the archive, so the archive
/// manager is not offered: here the folder typed cannot be created.
///
/// parity: ARC-010, ARC-011
#[gtk::test]
fn a_folder_that_cannot_be_created_offers_no_archive_manager() {
    let slow = SlowCheck::of_an_archive_with("notes.txt");
    let locked = slow.fixture.path("Locked");
    std::fs::create_dir(&locked).expect("a folder");
    let permissions = |mode| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(mode));
    permissions(0o555).expect("read-only");

    slow.press_extract_to(&locked.join("Unpacked/2026"));
    let failure = slow.test.wait_for_dialog("why nothing was extracted");
    permissions(0o755).expect("writable again");

    assert_eq!(failure.title(), "Extraction stopped");
    assert_eq!(failure.button_labels(), ["OK"]);
}

/// Cancel during the check works at once, says nothing and leaves nothing,
/// not even the parents of the folder typed.
///
/// parity: ARC-011, ARC-013
#[gtk::test]
fn cancel_during_the_check_leaves_nothing() {
    let slow = SlowCheck::of_an_archive_with("notes.txt");
    slow.extract();
    assert!(
        slow.fixture.path("Unpacked").exists(),
        "created for the extraction"
    );

    slow.test.window.transfer_panel().press_cancel();
    super::file_ops_support::assert_ended_without_a_message(&slow.test);

    assert!(slow.test.shown_dialog().is_none());
    assert!(!slow.fixture.path("Unpacked").exists());
    let quarters = *slow.gate.quarters.lock().expect("the gate");
    assert_eq!(quarters, 2, "the read still hangs");
}
