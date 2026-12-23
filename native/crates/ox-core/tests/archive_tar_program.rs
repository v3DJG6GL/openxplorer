// SPDX-License-Identifier: AGPL-3.0-only
//! A large `.tar.zst` or `.tar.xz`, which the system's `zstd` or `xz`
//! unpacks where it is installed, is listed, checked and extracted, or
//! refused, as any other archive. Without the program the app's own decoder
//! passes these tests.

mod archive_support;

use std::fs;
use std::io::Write as _;
use std::process::Command;
use std::sync::Arc;

use ox_core::archive::{ArchiveBrowser, ZipExtractor};
use ox_core::transfer::{Cancellation, ProgressScope};

use archive_support::{
    file_uri, gio_factory, incompressible_bytes, opener, ExtractionFixture, LocalFileOutput,
};

/// Packs its argument into one Zstandard frame or XZ stream.
type Pack = fn(&[u8]) -> Vec<u8>;

const PACKS: [Pack; 2] = [
    |part| ruzstd::encoding::compress_to_vec(part, ruzstd::encoding::CompressionLevel::Fastest),
    |part| {
        let options = lzma_rust2::XzOptions::with_preset(0);
        let mut writer = lzma_rust2::XzWriter::new(Vec::new(), options).expect("a writer");
        writer.write_all(part).expect("packs");
        writer.finish().expect("packs")
    },
];

/// A fixture whose archive is a TAR of `Charts/coast.bin` (12 MB) and
/// `last.txt`, packed in two halves and more than 8 MiB.
fn large_archive(pack: Pack) -> (ExtractionFixture, Vec<u8>) {
    let fixture = ExtractionFixture::new();
    // Seven bits a byte: the program is there for data that is packed.
    let data: Vec<u8> = incompressible_bytes(12_000_000)
        .iter()
        .map(|byte| byte & 0x7f)
        .collect();
    let source = fixture.root.join("coast.bin");
    fs::write(&source, &data).expect("the data");
    let tar = fixture.root.join("sample.tar");
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], 'w') as archive:\n\
                  \x20   archive.add(sys.argv[2], 'Charts/coast.bin')\n\
                  \x20   member = tarfile.TarInfo('last.txt'); member.size = 4\n\
                  \x20   archive.addfile(member, io.BytesIO(b'tide'))\n";
    let status = Command::new("python3")
        .args(["-I", "-c", script])
        .args([&tar, &source])
        .status()
        .expect("Python 3 writes the archive");
    assert!(status.success());
    let tar = fs::read(tar).expect("the TAR");
    let (first, second) = tar.split_at(tar.len() / 2);
    let archive = [pack(first), pack(second)].concat();
    assert!(
        (8 << 20..11_500_000).contains(&archive.len()),
        "{}",
        archive.len()
    );
    fs::write(&fixture.archive, archive).expect("the archive");
    (fixture, data)
}

/// parity: ARC-008, ARC-011, ARC-024
#[test]
fn a_large_tar_is_listed_checked_and_extracted() {
    for pack in PACKS {
        let (fixture, data) = large_archive(pack);
        let browser = ArchiveBrowser::new(opener(), fixture.root.join("previews"));

        let listing = browser
            .list(&fixture.archive_uri(), "", &Cancellation::new())
            .expect("lists");
        let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Charts", "last.txt"]);
        fixture.extract("Unpacked").expect("extracts");

        let unpacked = fixture.destination.join("Unpacked");
        assert!(fs::read(unpacked.join("Charts/coast.bin")).expect("extracted") == data);
        assert_eq!(fs::read(unpacked.join("last.txt")).expect("extracted"), b"tide");
        let checked = fixture
            .events()
            .into_iter()
            .filter(|event| event.scope == ProgressScope::Check)
            .find_map(|event| event.bytes)
            .expect("how far the check is");
        assert!(
            checked.file_written * 2 < checked.file_size,
            "the first report says little is read: {checked:?}"
        );
    }
}

/// An extraction takes over the check of a large archive, and reads it
/// with the program again.
///
/// parity: ARC-008, ARC-024
#[test]
fn the_check_of_a_large_tar_is_taken_over() {
    for pack in PACKS {
        let (fixture, data) = large_archive(pack);
        let extractor =
            || ZipExtractor::new(opener(), gio_factory(), Arc::new(LocalFileOutput::owner_only()));
        let (check, inspection) = extractor().start_check(file_uri(&fixture.archive));
        let summary = glib::MainContext::new().block_on(inspection);
        assert_eq!(summary.expect("checked").file_count, 2);

        fixture
            .extract_with(&mut extractor().with_check(check), "Unpacked")
            .expect("extracts");

        let unpacked = fixture.destination.join("Unpacked/Charts/coast.bin");
        assert!(fs::read(unpacked).expect("extracted") == data);
    }
}

/// An archive cut short or damaged is refused as a small one is, with
/// nothing left behind.
///
/// parity: ARC-013, ARC-024
#[test]
fn a_cut_or_damaged_large_tar_leaves_nothing() {
    for pack in PACKS {
        let (fixture, _) = large_archive(pack);
        let whole = fs::read(&fixture.archive).expect("the archive");
        let cut = whole[..whole.len() - 1000].to_vec();
        let mut damaged = whole.clone();
        let second_half = damaged.len() * 3 / 4;
        damaged[second_half..].fill(0xff);
        for bytes in [cut, whole[..whole.len() / 2].to_vec(), damaged] {
            fs::write(&fixture.archive, bytes).expect("the archive");

            fixture.extract("Unpacked").expect_err("refused");

            fixture.assert_no_output();
        }
    }
}
