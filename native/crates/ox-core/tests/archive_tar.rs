// SPDX-License-Identifier: AGPL-3.0-only
//! TAR archives, written by Python's `tarfile` as `tar` writes them, are
//! browsed and extracted by the ZIP rules (ARC-022, ARC-024).

mod archive_support;

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use ox_core::archive::{ArchiveBrowser, ArchiveError};

use archive_support::{file_uri, incompressible_bytes, opener, ExtractionFixture};

/// Writes `path` with Python's `tarfile` in `mode` (`w:gz`, `w:xz`,
/// `w:bz2`, `w`): a folder `Docs` with `Guide.txt`, and with `link` a
/// symbolic link.
fn write_tar(path: &Path, mode: &str, link: bool) {
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], sys.argv[2]) as archive:\n\
                  \x20   folder = tarfile.TarInfo('./Docs'); folder.type = tarfile.DIRTYPE; archive.addfile(folder)\n\
                  \x20   data = b'hello world'\n\
                  \x20   member = tarfile.TarInfo('./Docs/Guide.txt'); member.size = len(data)\n\
                  \x20   archive.addfile(member, io.BytesIO(data))\n\
                  \x20   if sys.argv[3] == 'link':\n\
                  \x20       link = tarfile.TarInfo('Docs/escape'); link.type = tarfile.SYMTYPE\n\
                  \x20       link.linkname = '/etc/passwd'; archive.addfile(link)\n";
    let output = Command::new("python3")
        .args(["-c", script])
        .arg(path)
        .args([mode, if link { "link" } else { "plain" }])
        .output()
        .expect("Python 3 is required to write reference archives");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// parity: ARC-024
#[test]
fn compressed_tars_extract_into_a_new_folder() {
    for mode in ["w", "w:gz", "w:bz2", "w:xz"] {
        let fixture = ExtractionFixture::new();
        write_tar(&fixture.archive, mode, false);

        let extracted = fixture.extract("Unpacked").expect("the TAR extracts");

        let guide = fixture.destination.join("Unpacked/Docs/Guide.txt");
        assert_eq!(fs::read(guide).expect("extracted"), b"hello world", "{mode}");
        assert_eq!(
            (extracted.summary.file_count, extracted.summary.folder_count),
            (1, 1)
        );
    }
}

/// parity: ARC-024
#[test]
fn a_tar_with_a_link_extracts_nothing() {
    let fixture = ExtractionFixture::new();
    write_tar(&fixture.archive, "w:gz", true);

    let refused = fixture.extract("Unpacked");

    // An absolute link is refused by name (ARC-016).
    assert_eq!(
        refused.unwrap_err(),
        ArchiveError::UnsafeLink("Docs/escape".to_owned())
    );
    assert!(!fixture.destination.join("Unpacked").exists());
}

/// parity: ARC-022
#[test]
fn a_tar_is_browsed_like_a_zip() {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let archive = temporary.path().join("docs.tar.xz");
    write_tar(&archive, "w:xz", true);
    let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));
    let cancel = ox_core::transfer::Cancellation::new();

    let listing = browser
        .list(&file_uri(&archive), "Docs/", &cancel)
        .expect("lists");
    let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["Guide.txt"], "the link is hidden");
    let copy = browser
        .preview_member(&file_uri(&archive), "Docs/Guide.txt", &cancel)
        .expect("a text member previews");
    assert_eq!(fs::read(copy.path).expect("the private copy"), b"hello world");
}

/// A compressed TAR that unpacks to far more than it takes, a TAR bomb, is
/// refused before anything is written, as such a ZIP is; one that
/// compresses ordinarily extracts.
///
/// parity: ARC-017
#[test]
fn a_tar_bomb_is_refused_before_anything_is_written() {
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], 'w:xz') as archive:\n\
                  \x20   data = bytes(int(sys.argv[2]))\n\
                  \x20   member = tarfile.TarInfo('zeros.bin'); member.size = len(data)\n\
                  \x20   archive.addfile(member, io.BytesIO(data))\n";
    let write = |path: &Path, size: usize| {
        let output = Command::new("python3")
            .args(["-c", script])
            .arg(path)
            .arg(size.to_string())
            .output()
            .expect("Python 3 is required to write reference archives");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    let fixture = ExtractionFixture::new();
    write(&fixture.archive, 64 * 1024 * 1024);
    let packed = fs::metadata(&fixture.archive).expect("written").len();
    assert!(packed * 1000 < 64 * 1024 * 1024, "{packed} bytes is no bomb");

    let refused = fixture.extract("Unpacked");

    assert_eq!(refused.unwrap_err(), ArchiveError::MemberTooLarge);
    fixture.assert_no_output();
    let cancel = ox_core::transfer::Cancellation::new();
    let inspected = fixture.extractor().inspect(&fixture.archive_uri(), &cancel);
    assert_eq!(inspected.unwrap_err(), ArchiveError::MemberTooLarge);
}

/// Packs its argument into one gzip member, bzip2, XZ or Zstandard stream.
type Pack = fn(&[u8]) -> Vec<u8>;

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    packed.write_all(data).expect("packs");
    packed.finish().expect("packs")
}

fn bzip2(data: &[u8]) -> Vec<u8> {
    let mut packed = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    packed.write_all(data).expect("packs");
    packed.finish().expect("packs")
}

fn xz(data: &[u8]) -> Vec<u8> {
    let options = lzma_rust2::XzOptions::with_preset(0);
    let mut packed = lzma_rust2::XzWriter::new(Vec::new(), options).expect("a writer");
    packed.write_all(data).expect("packs");
    packed.finish().expect("packs")
}

fn zstandard(data: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
}

/// A TAR of `data.bin` with `data`, not compressed.
fn tar_with(data: &[u8]) -> Vec<u8> {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    fs::write(temporary.path().join("data.bin"), data).expect("the data");
    let output = Command::new("tar")
        .args(["-cf", "-", "-C"])
        .arg(temporary.path())
        .arg("data.bin")
        .output()
        .expect("GNU tar is required to write reference archives");
    assert!(output.status.success());
    output.stdout
}

/// A bit that changed in a file's data, which only the checksum at the end
/// of the compressed stream tells, refuses the archive before anything is
/// written, as `tar` refuses it.
///
/// parity: ARC-013, ARC-024
#[test]
fn a_tar_whose_data_does_not_match_its_checksum_is_refused() {
    let data = incompressible_bytes(300_000);
    for (pack, name) in [
        (gzip as Pack, "gzip"),
        (bzip2, "bzip2"),
        (xz, "XZ"),
        (zstandard, "Zstandard"),
    ] {
        let fixture = ExtractionFixture::new();
        let mut archive = pack(&tar_with(&data));
        fs::write(&fixture.archive, &archive).expect("the archive");
        fixture.extract("Unpacked").expect(name);
        let unpacked = fixture.destination.join("Unpacked");
        assert!(fs::read(unpacked.join("data.bin")).expect("extracted") == data);
        fs::remove_dir_all(unpacked).expect("removed");
        let middle = archive.len() / 2;
        archive[middle] ^= 1;
        fs::write(&fixture.archive, archive).expect("the archive");

        let refused = fixture.extract("Unpacked");

        assert_eq!(refused.unwrap_err(), ArchiveError::DamagedArchive, "{name}");
        fixture.assert_no_output();
        let cancel = ox_core::transfer::Cancellation::new();
        let inspected = fixture.extractor().inspect(&fixture.archive_uri(), &cancel);
        assert_eq!(inspected.unwrap_err(), ArchiveError::DamagedArchive, "{name}");
    }
}

/// What `tar` accepts after an archive is no damage: data after the end
/// blocks, another compressed member, and zeros or, after bzip2, anything.
///
/// parity: ARC-024
#[test]
fn a_tar_with_more_after_its_end_extracts() {
    let tar = tar_with(b"tide");
    let (start, rest) = tar.split_at(700);
    let after_the_end = [&tar[..], &incompressible_bytes(3000)].concat();
    let zeros = [0; 1002];
    for (archive, name) in [
        (gzip(&after_the_end), "gzip, data after the end blocks"),
        (xz(&after_the_end), "XZ, data after the end blocks"),
        (zstandard(&after_the_end), "Zstandard, data after the end blocks"),
        ([gzip(start), gzip(rest), gzip(b"")].concat(), "gzip members"),
        ([bzip2(start), bzip2(rest)].concat(), "bzip2 streams"),
        ([&gzip(&tar)[..], &zeros].concat(), "gzip, zeros"),
        ([&bzip2(&tar)[..], &zeros].concat(), "bzip2, zeros"),
        ([&bzip2(&tar)[..], b"flotsam"].concat(), "bzip2, text"),
        ([&xz(&tar)[..], &zeros[..1000]].concat(), "XZ, zeros"),
    ] {
        let fixture = ExtractionFixture::new();
        fs::write(&fixture.archive, archive).expect("the archive");

        fixture.extract("Unpacked").expect(name);

        let extracted = fs::read(fixture.destination.join("Unpacked/data.bin"));
        assert_eq!(extracted.expect(name), b"tide");
    }
}
