// SPDX-License-Identifier: AGPL-3.0-only
//! An archive read once for a preview: every folder in it is listed from
//! memory, within the preview's limits, with nothing written and no
//! password asked (ARC-003, ARC-004, ARC-005).

mod archive_support;

use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ox_core::archive::{
    ArchiveBrowser, ArchiveContents, ArchiveEntryKind, ArchiveError, ArchiveOpener, ArchiveStream,
    ContentsLimits, MAX_LISTED_ENTRIES,
};
use ox_core::transfer::Cancellation;

use archive_support::{
    incompressible_bytes, iso_image, memory_opener, rar_bytes, seven_zip_bytes, zip_bytes, Compression,
    IsoEntry, IsoNaming, RarEntry, SevenEntry, TestMember,
};

const URI: &str = "file:///fixture/Lake trip";

/// Reads what `opener`'s archive holds, as a preview does.
fn read_with(
    opener: Arc<dyn ArchiveOpener>,
    limits: ContentsLimits,
    cancel: &Cancellation,
) -> Result<ArchiveContents, ArchiveError> {
    let root = tempfile::tempdir().expect("a temporary folder");
    let previews = root.path().join("previews");
    let browser = ArchiveBrowser::new(opener, previews.clone());
    let read = glib::MainContext::new().block_on(browser.contents_in_background(
        URI.to_owned(),
        limits,
        cancel.clone(),
    ));
    assert!(!previews.exists(), "a preview writes nothing");
    read
}

fn read(archive: Vec<u8>) -> Result<ArchiveContents, ArchiveError> {
    read_with(
        memory_opener(archive),
        ContentsLimits::PREVIEW,
        &Cancellation::new(),
    )
}

/// The names in the folder `prefix`, a folder's with a slash.
fn names(contents: &ArchiveContents, prefix: &str) -> Vec<String> {
    let listing = contents.folder(prefix).expect("a safe folder");
    assert_eq!(listing.item_count, listing.entries.len());
    let name = |entry: &ox_core::archive::ArchiveEntry| match entry.kind {
        ArchiveEntryKind::Folder => format!("{}/", entry.name),
        ArchiveEntryKind::File { .. } => entry.name.clone(),
    };
    listing.entries.iter().map(name).collect()
}

/// A TAR of `files`, each a path and its length, in Python's `mode`
/// (`w:gz`, `w:xz`, `w:bz2`, `w`).
fn tar_bytes(mode: &str, files: &[(&str, usize)]) -> Vec<u8> {
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], sys.argv[2]) as archive:\n\
                  \x20   for name, size in zip(sys.argv[3::2], sys.argv[4::2]):\n\
                  \x20       member = tarfile.TarInfo(name); member.size = int(size)\n\
                  \x20       archive.addfile(member, io.BytesIO(bytes(member.size)))\n";
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("archive.tar");
    let mut command = Command::new("python3");
    command.args(["-I", "-c", script]).arg(&path).arg(mode);
    for (name, size) in files {
        command.arg(name).arg(size.to_string());
    }
    let status = command
        .status()
        .expect("Python 3 is required to write reference archives");
    assert!(status.success());
    std::fs::read(&path).expect("the TAR")
}

/// Every archive holds `Photos/Day 1/sunrise.jpg` and `Read me.txt`; no
/// format but the ZIP is told of the folders themselves.
fn one_of_each_kind() -> Vec<(&'static str, Vec<u8>)> {
    let deep = "Photos/Day 1/sunrise.jpg";
    let top = "Read me.txt";
    let mut kinds = vec![
        (
            "zip",
            zip_bytes(&[
                TestMember::file(deep, b"picture"),
                TestMember::file(top, b"hello"),
            ]),
        ),
        (
            "7z",
            seven_zip_bytes(
                &[
                    SevenEntry::file(deep, b"picture"),
                    SevenEntry::file(top, b"hello"),
                ],
                true,
            ),
        ),
        (
            "iso",
            iso_image(
                &[
                    IsoEntry::folder("Photos"),
                    IsoEntry::folder("Photos/Day 1"),
                    IsoEntry::file(deep, b"picture"),
                    IsoEntry::file(top, b"hello"),
                ],
                IsoNaming {
                    rock_ridge: true,
                    joliet: false,
                },
            ),
        ),
    ];
    for mode in ["w", "w:gz", "w:bz2", "w:xz"] {
        kinds.push((mode, tar_bytes(mode, &[(deep, 7), (top, 5)])));
    }
    let tar = tar_bytes("w", &[(deep, 7), (top, 5)]);
    let level = ruzstd::encoding::CompressionLevel::Fastest;
    kinds.push(("zst", ruzstd::encoding::compress_to_vec(&tar[..], level)));
    if previews_rar() {
        kinds.push((
            "rar",
            rar_bytes(&[RarEntry::file(deep, b"picture"), RarEntry::file(top, b"hello")]),
        ));
    }
    kinds
}

/// Whether this computer has `bsdtar` and a sandbox to run it in.
fn previews_rar() -> bool {
    let has_sandbox = Command::new("bwrap")
        .args(["--unshare-all", "--ro-bind", "/", "/", "true"])
        .status()
        .is_ok_and(|status| status.success());
    let previews = has_sandbox && glib::find_program_in_path("bsdtar").is_some();
    if !previews {
        eprintln!("bsdtar or a working bubblewrap is missing: the RAR is not read");
    }
    previews
}

/// parity: ARC-003, ARC-022
#[test]
fn every_kind_is_read_once_and_each_folder_listed_from_memory() {
    for (kind, archive) in one_of_each_kind() {
        let opened = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&opened);
        let inner = memory_opener(archive);
        let opener = move |uri: &str, cancel: &Cancellation| {
            counted.fetch_add(1, Ordering::SeqCst);
            inner.open(uri, cancel)
        };
        let contents = read_with(Arc::new(opener), ContentsLimits::PREVIEW, &Cancellation::new())
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
        let after_reading = opened.load(Ordering::SeqCst);

        assert_eq!(names(&contents, ""), ["Photos/", "Read me.txt"], "{kind}");
        assert_eq!(names(&contents, "Photos"), ["Day 1/"], "{kind}");
        assert_eq!(names(&contents, "Photos/Day 1/"), ["sunrise.jpg"], "{kind}");
        assert!(names(&contents, "Maps").is_empty(), "{kind}");
        assert_eq!(
            opened.load(Ordering::SeqCst),
            after_reading,
            "{kind} is not read again"
        );
        assert!(!contents.is_password_protected(), "{kind}");
    }
}

/// parity: ARC-004
#[test]
fn unsafe_names_are_hidden_and_an_unsafe_folder_is_refused() {
    let contents = read(zip_bytes(&[
        TestMember::file("../escape.txt", b"x"),
        TestMember::file("/etc/passwd", b"x"),
        TestMember::file("Notes/plan.txt", b"x"),
    ]))
    .expect("lists");

    assert_eq!(names(&contents, ""), ["Notes/"]);
    let listing = contents.folder("Notes").expect("a safe folder");
    assert_eq!(listing.hidden_unsafe_count, 2, "the whole archive's");
    for prefix in ["../", "/etc", "a//b"] {
        assert_eq!(contents.folder(prefix).unwrap_err(), ArchiveError::InvalidFolder);
    }
}

/// parity: ARC-006
#[test]
fn a_password_protected_archive_is_listed_without_asking() {
    let contents = read(zip_bytes(&[
        TestMember::folder("Drafts/"),
        TestMember::file("Drafts/lease.txt", b"rent").encrypted_with("lighthouse"),
        TestMember::file("terms.txt", b"open"),
    ]))
    .expect("the names are readable");

    assert!(contents.is_password_protected());
    assert!(contents.folder("Drafts").expect("lists").entries[0].is_encrypted);
    assert!(!contents.folder("").expect("lists").entries[1].is_encrypted);
}

/// parity: ARC-005, PERF-005
#[test]
fn a_long_folder_counts_every_item_and_shows_the_first_5000() {
    let mut members: Vec<TestMember> = (0..MAX_LISTED_ENTRIES + 7)
        .map(|index| TestMember::file(&format!("logs/{index}.txt"), b"").compressed_with(Compression::Stored))
        .collect();
    members.push(TestMember::file("last.txt", b""));
    let contents = read(zip_bytes(&members)).expect("lists");

    let logs = contents.folder("logs").expect("lists");
    assert_eq!((logs.entries.len(), logs.item_count), (MAX_LISTED_ENTRIES, 5007));
    assert!(logs.is_truncated);
    let top = contents.folder("").expect("lists");
    assert_eq!(
        (top.entries.len(), top.item_count),
        (2, 2),
        "members after the 5,000th"
    );
    assert!(!top.is_truncated);
}

/// parity: ARC-005
#[test]
fn a_folder_of_exactly_5000_items_shows_them_all() {
    let members: Vec<TestMember> = (0..MAX_LISTED_ENTRIES)
        .map(|index| TestMember::file(&format!("{index}.txt"), b"").compressed_with(Compression::Stored))
        .collect();
    let contents = read(zip_bytes(&members)).expect("lists");

    let top = contents.folder("").expect("lists");
    assert_eq!((top.entries.len(), top.item_count), (5000, 5000));
    assert!(!top.is_truncated);
}

/// A compressed TAR is read through to list it, so it stops at the limit;
/// an uncompressed one is skipped through and a ZIP read by its directory.
///
/// parity: ARC-005
#[test]
fn reading_stops_at_the_limit_of_bytes() {
    let limits = ContentsLimits {
        bytes: 64 * 1024,
        ..ContentsLimits::PREVIEW
    };
    let read = |archive| read_with(memory_opener(archive), limits, &Cancellation::new());
    let data = incompressible_bytes(1024 * 1024);
    let large = zip_bytes(&[TestMember::file("large.bin", &data).compressed_with(Compression::Stored)]);

    assert!(read(large).is_ok());
    assert!(read(tar_bytes("w", &[("a.bin", 4 << 20), ("b.bin", 4 << 20)])).is_ok());
    let compressed = gzip_stored(&tar_bytes("w", &[("a.bin", 1 << 20)]));
    assert_eq!(
        read(compressed.clone()).unwrap_err(),
        ArchiveError::TooLargeToPreview
    );
    assert!(read_with(
        memory_opener(compressed),
        ContentsLimits::PREVIEW,
        &Cancellation::new()
    )
    .is_ok());
    if previews_rar() {
        let rar = rar_bytes(&[RarEntry::file("large.bin", &data)]);
        assert_eq!(read(rar).unwrap_err(), ArchiveError::TooLargeToPreview);
    }
}

/// `data` as gzip that does not compress it.
fn gzip_stored(data: &[u8]) -> Vec<u8> {
    let script = "import gzip, sys\n\
                  sys.stdout.buffer.write(gzip.compress(open(sys.argv[1], 'rb').read(), 0))\n";
    let folder = tempfile::tempdir().expect("a temporary folder");
    let path = folder.path().join("data");
    std::fs::write(&path, data).expect("write the data");
    let output = Command::new("python3")
        .args(["-I", "-c", script])
        .arg(&path)
        .output()
        .expect("Python 3 is required to write reference archives");
    assert!(output.status.success());
    output.stdout
}

/// A file on a disk that takes 2 ms for every 512 bytes.
struct Slow(Cursor<Vec<u8>>);

impl Read for Slow {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(2));
        let count = buffer.len().min(512);
        self.0.read(&mut buffer[..count])
    }
}

impl Seek for Slow {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(position)
    }
}

/// Opens a compressed TAR that takes four seconds to read through.
fn slow_opener() -> Arc<dyn ArchiveOpener> {
    let archive = gzip_stored(&tar_bytes("w", &[("a.bin", 1 << 20)]));
    let opener = move |_: &str, _: &Cancellation| -> Result<Box<dyn ArchiveStream>, ArchiveError> {
        Ok(Box::new(Slow(Cursor::new(archive.clone()))))
    };
    Arc::new(opener)
}

/// parity: ARC-005
#[test]
fn reading_stops_when_the_time_is_up_and_the_worker_with_it() {
    let limits = ContentsLimits {
        time: Duration::from_millis(200),
        ..ContentsLimits::PREVIEW
    };
    let cancel = Cancellation::new();
    let started = Instant::now();

    let stopped = read_with(slow_opener(), limits, &cancel);

    assert_eq!(stopped.unwrap_err(), ArchiveError::TooSlowToPreview);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(cancel.is_cancelled(), "the worker is told to stop");
}

#[test]
fn a_cancelled_reading_says_so() {
    let cancel = Cancellation::new();
    cancel.cancel();

    let stopped = read_with(slow_opener(), ContentsLimits::PREVIEW, &cancel);

    assert!(stopped.unwrap_err().is_cancelled());
}

/// parity: ARC-005
#[test]
fn a_damaged_archive_and_one_of_too_many_members_say_so() {
    let mut cut = tar_bytes("w:gz", &[("a.bin", 100_000)]);
    cut.truncate(cut.len() / 2);
    assert_eq!(read(cut).unwrap_err(), ArchiveError::DamagedArchive);
    let mut plain = tar_bytes("w", &[("a.bin", 100_000)]);
    plain.truncate(50_000);
    assert_eq!(read(plain).unwrap_err(), ArchiveError::DamagedArchive);
    let members: Vec<TestMember> = (0..=100_000)
        .map(|index| TestMember::file(&format!("f{index}"), b"").compressed_with(Compression::Stored))
        .collect();
    assert_eq!(
        read(zip_bytes(&members)).unwrap_err(),
        ArchiveError::TooManyMembers
    );
}

#[test]
fn a_missing_archive_is_an_error() {
    let missing = Path::new("/nonexistent/fixture/Lake trip.zip");
    let browser = ArchiveBrowser::new(archive_support::opener(), missing.join("previews"));
    let read = glib::MainContext::new().block_on(browser.contents_in_background(
        archive_support::file_uri(missing),
        ContentsLimits::PREVIEW,
        Cancellation::new(),
    ));
    assert!(read.is_err());
}
