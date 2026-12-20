// SPDX-License-Identifier: AGPL-3.0-only
//! Symbolic links in TAR archives (ARC-016, ARC-024): a relative link
//! whose target stays inside the extracted folder is extracted as a link,
//! as `tar` extracts it; an absolute link, a link that leaves the folder,
//! hard links and special files are left out and named, and the rest is
//! extracted. A path through a link still stops the extraction before
//! anything is written. Compress to › TAR File writes a plain TAR that the
//! archive browser reads back (ARC-023).

mod archive_support;

use std::fs;
use std::path::Path;
use std::process::Command;

use ox_core::archive::{
    private_extraction_name, ArchiveBrowser, ArchiveError, CompressionRequest, ExtractionRequest,
    LeftOutMember, LeftOutMemberReason, ZipCompressor,
};
use ox_core::transfer::Cancellation;

use archive_support::{file_uri, opener, ExtractionFixture};

/// Writes a `.tar.gz` at `path` from `entries`, each `kind:name[:value]`:
/// `f` a file holding `value`, `d` a folder, `l` a symbolic link to
/// `value`, `h` a hard link to `value`, `p` a FIFO.
fn write_tar(path: &Path, entries: &[&str]) {
    let script = "import io, sys, tarfile\n\
                  kinds = {'f': tarfile.REGTYPE, 'd': tarfile.DIRTYPE, 'l': tarfile.SYMTYPE,\n\
                  \x20        'h': tarfile.LNKTYPE, 'p': tarfile.FIFOTYPE}\n\
                  with tarfile.open(sys.argv[1], 'w:gz', format=tarfile.PAX_FORMAT) as archive:\n\
                  \x20   for entry in sys.argv[2:]:\n\
                  \x20       kind, name, value = (entry.split(':', 2) + [''])[:3]\n\
                  \x20       member = tarfile.TarInfo(name); member.type = kinds[kind]\n\
                  \x20       if kind == 'f':\n\
                  \x20           data = value.encode(); member.size = len(data)\n\
                  \x20           archive.addfile(member, io.BytesIO(data))\n\
                  \x20       else:\n\
                  \x20           member.linkname = value; archive.addfile(member)\n";
    let output = Command::new("python3")
        .args(["-c", script])
        .arg(path)
        .args(entries)
        .output()
        .expect("Python 3 is required to write reference archives");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The fixture's archive written from `entries`.
fn fixture_with(entries: &[&str]) -> ExtractionFixture {
    let fixture = ExtractionFixture::new();
    write_tar(&fixture.archive, entries);
    fixture
}

/// A library and its relative `libx.so -> libx.so.1` link extract as a
/// file and a link to it, as `tar` extracts them.
///
/// parity: ARC-016, ARC-024
#[test]
fn a_relative_link_inside_the_folder_extracts_as_a_link() {
    let fixture = fixture_with(&["f:libx.so.1:library", "l:libx.so:libx.so.1"]);

    let extracted = fixture.extract("Links").expect("the TAR extracts");

    let link = fixture.destination.join("Links/libx.so");
    let metadata = fs::symlink_metadata(&link).expect("the link exists");
    assert!(metadata.file_type().is_symlink());
    assert_eq!(fs::read_link(&link).expect("a link"), Path::new("libx.so.1"));
    assert_eq!(fs::read(&link).expect("it leads to the file"), b"library");
    assert_eq!(extracted.summary.file_count, 2, "the link counts as an item");
}

/// Links that climb out of their own folder but stay inside the extracted
/// folder, links to folders, targets through `.` and long targets extract
/// too.
///
/// parity: ARC-016, ARC-024
#[test]
fn links_that_stay_inside_through_parent_folders_extract() {
    let long_folder = "a".repeat(120);
    let long_file = format!("f:{long_folder}/data.txt:far");
    let long_link = format!("l:lib/far:../{long_folder}/data.txt");
    let fixture = fixture_with(&[
        "d:lib",
        "f:lib/libx.so.1:library",
        "d:bin",
        "l:bin/tool:../lib/libx.so.1",
        "l:docs:lib",
        "l:alias:./lib/libx.so.1",
        "l:lib/self:.",
        &long_file,
        &long_link,
    ]);

    fixture.extract("Unpacked").expect("the TAR extracts");

    let root = fixture.destination.join("Unpacked");
    assert_eq!(fs::read(root.join("bin/tool")).expect("followed"), b"library");
    assert_eq!(
        fs::read_link(root.join("docs")).expect("a link"),
        Path::new("lib")
    );
    assert_eq!(fs::read(root.join("lib/far")).expect("followed"), b"far");
    assert_eq!(fs::read(root.join("alias")).expect("followed"), b"library");
    assert_eq!(
        fs::read(root.join("lib/self/libx.so.1")).expect("followed"),
        b"library"
    );
}

/// A link leaving the extracted folder, by `..` or by an absolute path,
/// is left out and named, and everything else is extracted.
///
/// parity: ARC-016, ARC-024
#[test]
fn links_that_leave_the_folder_are_left_out_by_name() {
    let cases: [&[&str]; 6] = [
        &["f:a.txt:a", "l:outside:../outside"],
        &["f:a.txt:a", "l:passwd:/etc/passwd"],
        &["f:a.txt:a", "d:lib", "l:lib/up:../../x"],
        // `..` after a link: `d/s` leads to the top, so `d/s/..` would
        // be its parent.
        &["f:a.txt:a", "d:d", "l:d/s:..", "l:t:d/s/../x"],
        &["f:a.txt:a", "l:empty:"],
        // `.` stays put, so `./..` still climbs out.
        &["f:a.txt:a", "l:dotted:./../x"],
    ];
    let names = ["outside", "passwd", "lib/up", "t", "empty", "dotted"];
    for (entries, name) in cases.into_iter().zip(names) {
        let fixture = fixture_with(entries);

        let extracted = fixture.extract("Unpacked").expect("the rest extracts");

        let root = fixture.destination.join("Unpacked");
        assert_eq!(
            fs::read(root.join("a.txt")).expect("extracted"),
            b"a",
            "{entries:?}"
        );
        assert!(fs::symlink_metadata(root.join(name)).is_err(), "{entries:?}");
        assert_eq!(
            extracted.left_out,
            [LeftOutMember {
                name: name.to_owned(),
                reason: LeftOutMemberReason::UnsafeLink,
            }],
            "{entries:?}"
        );
    }
}

/// FIFOs are special files and hard links keep no target the app
/// extracts: both are left out and named. Nothing is ever written
/// through a link: a path below a link still refuses the archive.
///
/// parity: ARC-015, ARC-016
#[test]
fn special_files_are_left_out_and_paths_through_a_link_still_refused() {
    let fifo = fixture_with(&["f:a.txt:a", "p:pipe"]);
    let hard = fixture_with(&["f:a.txt:a", "h:b.txt:a.txt"]);
    let through = fixture_with(&["d:real", "l:alias:real", "f:alias/evil.txt:x"]);

    let fifo_left_out = fifo.extract("Unpacked").expect("the rest extracts").left_out;
    let hard_left_out = hard.extract("Unpacked").expect("the rest extracts").left_out;

    assert_eq!(
        fifo_left_out,
        [LeftOutMember {
            name: "pipe".to_owned(),
            reason: LeftOutMemberReason::SpecialFile,
        }]
    );
    assert_eq!(
        hard_left_out,
        [LeftOutMember {
            name: "b.txt".to_owned(),
            reason: LeftOutMemberReason::UnreadableLink,
        }]
    );
    for fixture in [&fifo, &hard] {
        let root = fixture.destination.join("Unpacked");
        assert_eq!(fs::read(root.join("a.txt")).expect("extracted"), b"a");
    }
    assert_eq!(
        through.extract("Unpacked").unwrap_err(),
        ArchiveError::AmbiguousPaths
    );
    through.assert_no_output();
}

/// The archive browser lists a relative link that stays inside the
/// archive, as extracting it keeps it (ARC-016): `bundle/lib/libx.so ->
/// libx.so.1` shows beside its library. A link that leaves the archive,
/// an absolute link and special files stay hidden and are counted.
///
/// parity: ARC-004, ARC-016
#[test]
fn the_browser_lists_safe_links_and_hides_the_rest() {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let archive = temporary.path().join("Bundle.tar.gz");
    write_tar(
        &archive,
        &[
            "f:bundle/lib/libx.so.1:library",
            "l:bundle/lib/libx.so:libx.so.1",
            "l:bundle/lib/docs:../docs",
            "f:bundle/docs/readme.txt:read me",
            "l:bundle/lib/escape:../../../outside",
            "l:bundle/lib/hosts:/etc/hosts",
            "p:bundle/lib/pipe",
        ],
    );
    let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));

    let listing = browser
        .list(&file_uri(&archive), "bundle/lib/", &Cancellation::new())
        .expect("lists");

    let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["docs", "libx.so", "libx.so.1"]);
    assert_eq!(
        listing.hidden_unsafe_count, 3,
        "the escaping link, the absolute link and the pipe"
    );
    let link = &listing.entries[1];
    assert!(!link.can_open, "a link is not opened as a copy of its own");
}

/// A link stored with a folder's ending (`link/`, `link//`) is hidden and
/// counted; extracting leaves it out and names it, as it is no folder to
/// make and no name a link could take, and extracts the rest.
///
/// parity: ARC-004, ARC-016
#[test]
fn a_link_named_like_a_folder_is_hidden_and_left_out() {
    for name in ["bundle/lib/folder/", "bundle/lib/folder//"] {
        let temporary = tempfile::tempdir().expect("a temporary folder");
        let archive = temporary.path().join("Bundle.tar.gz");
        let link = format!("l:{name}:libx.so.1");
        write_tar(&archive, &["f:bundle/lib/libx.so.1:library", &link]);
        let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));

        let listing = browser
            .list(&file_uri(&archive), "bundle/lib/", &Cancellation::new())
            .expect("lists");

        let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["libx.so.1"], "{name}");
        assert_eq!(listing.hidden_unsafe_count, 1, "{name}");

        let fixture = fixture_with(&["f:bundle/lib/libx.so.1:library", &link]);
        let extracted = fixture.extract("Unpacked").expect("the rest extracts");
        assert_eq!(
            extracted.left_out,
            [LeftOutMember {
                name: "bundle/lib/folder".to_owned(),
                reason: LeftOutMemberReason::UnreadableLink,
            }],
            "{name}"
        );
        let lib = fixture.destination.join("Unpacked/bundle/lib");
        assert!(lib.join("libx.so.1").is_file(), "{name}");
        assert!(fs::symlink_metadata(lib.join("folder")).is_err(), "{name}");
    }
}

/// Writes a `.tar.gz` at `path` with Python's `tarfile` in GNU format,
/// one member per `(name, typeflag)`, each holding `hello world` unless it
/// is a device or FIFO.
fn write_typed_tar(path: &Path, members: &[(&str, char)]) {
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], 'w:gz', format=tarfile.GNU_FORMAT) as archive:\n\
                  \x20   for entry in sys.argv[2:]:\n\
                  \x20       kind, name = entry[0], entry[2:]\n\
                  \x20       data = b'' if kind in '346' else b'hello world'\n\
                  \x20       member = tarfile.TarInfo(name); member.type = kind.encode(); member.size = len(data)\n\
                  \x20       archive.addfile(member, io.BytesIO(data))\n";
    let entries: Vec<String> = members
        .iter()
        .map(|(name, kind)| format!("{kind}:{name}"))
        .collect();
    let output = Command::new("python3")
        .args(["-I", "-c", script])
        .arg(path)
        .args(&entries)
        .output()
        .expect("Python 3 is required to write reference archives");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A GNU sparse file (`S`), the continuation of a multi-volume file (`M`),
/// a dump directory (`D`) and a vendor type (`A`) hold data in a form the
/// reader does not rebuild: rather than leave such a file out as if it
/// held nothing, or write its raw data, extracting refuses the archive
/// before anything is written, as before.
///
/// parity: ARC-016, ARC-024
#[test]
fn tar_types_the_reader_cannot_rebuild_refuse_the_archive() {
    for kind in ['S', 'M', 'D', 'A'] {
        let fixture = ExtractionFixture::new();
        write_typed_tar(&fixture.archive, &[("ok.txt", '0'), ("disk.img", kind)]);

        let refused = fixture.extract("Unpacked").unwrap_err();

        assert_eq!(refused, ArchiveError::UnsupportedItemType, "{kind}");
        fixture.assert_no_output();
    }
}

/// Character and block devices and FIFOs are left out and named as
/// special files; a volume label names the archive, not a member, and is
/// skipped without a word.
///
/// parity: ARC-016, ARC-024
#[test]
fn devices_and_fifos_are_left_out_and_a_volume_label_skipped() {
    let fixture = ExtractionFixture::new();
    write_typed_tar(
        &fixture.archive,
        &[
            ("Backup 2026", 'V'),
            ("ok.txt", '0'),
            ("tty", '3'),
            ("disk", '4'),
            ("pipe", '6'),
        ],
    );

    let extracted = fixture.extract("Unpacked").expect("the rest extracts");

    let special = |name: &str| LeftOutMember {
        name: name.to_owned(),
        reason: LeftOutMemberReason::SpecialFile,
    };
    assert_eq!(
        extracted.left_out,
        [special("tty"), special("disk"), special("pipe")]
    );
    let names: Vec<String> = fs::read_dir(fixture.destination.join("Unpacked"))
        .expect("listed")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["ok.txt"]);
}

/// A TAR member whose time is 0, as tools that strip times write it, has
/// no Date modified: a TAR counts from 1970, and 1/1/1980 (the earliest
/// date a ZIP can hold) is no date it ever recorded. A real time shows.
///
/// parity: ARC-004
#[test]
fn a_zero_tar_time_has_no_date() {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let archive = temporary.path().join("Epoch.tar.gz");
    // The writer leaves every member's time at 0.
    write_tar(&archive, &["f:readme.txt:read me", "d:docs"]);
    let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));

    let listing = browser
        .list(&file_uri(&archive), "", &Cancellation::new())
        .expect("lists");

    for entry in &listing.entries {
        assert_eq!(entry.modified, None, "{}", entry.name);
    }

    let dated = temporary.path().join("Dated.tar.gz");
    let script = "import io, sys, tarfile\n\
                  with tarfile.open(sys.argv[1], 'w:gz') as archive:\n\
                  \x20   member = tarfile.TarInfo('notes.txt'); member.size = 5\n\
                  \x20   member.mtime = 1789378200\n\
                  \x20   archive.addfile(member, io.BytesIO(b'notes'))\n";
    let output = Command::new("python3")
        .args(["-c", script])
        .arg(&dated)
        .output()
        .expect("Python 3 writes the reference archive");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let listing = browser
        .list(&file_uri(&dated), "", &Cancellation::new())
        .expect("lists");
    let modified = listing.entries[0].modified.expect("a real time shows");
    assert!(modified.abs_diff(1_789_378_200) <= 2, "{modified}");
}

/// Compressing into a name ending `.tar` writes a plain TAR, which the
/// browser lists and the extractor unpacks.
///
/// parity: ARC-023, ARC-024
#[test]
fn a_tar_file_is_written_plain_and_reads_back() {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let sources = temporary.path().join("sources");
    fs::create_dir_all(sources.join("Docs")).expect("a folder");
    fs::write(sources.join("Docs/a.txt"), b"first").expect("a file");
    fs::write(sources.join("notes.txt"), b"notes").expect("a file");
    let output = temporary.path().join("out");
    fs::create_dir(&output).expect("a folder");
    let request = CompressionRequest {
        uris: vec![
            file_uri(&sources.join("Docs")),
            file_uri(&sources.join("notes.txt")),
        ],
        destination_uri: file_uri(&output),
        archive_name: "Docs.tar".to_owned(),
    };

    ZipCompressor::new()
        .compress(&request, &Cancellation::new())
        .expect("the TAR is written");

    let archive = output.join("Docs.tar");
    let bytes = fs::read(&archive).expect("written");
    assert_eq!(&bytes[257..262], b"ustar", "a plain, uncompressed TAR");
    let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));
    let listing = browser
        .list(&file_uri(&archive), "", &Cancellation::new())
        .expect("the TAR is browsed");
    let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["Docs", "notes.txt"]);
}

/// The Create archive dialog's formats: a TAR compressed with gzip or
/// bzip2 by its ending, read back by the archive browser, and the
/// compression level, which makes a smaller archive at the Smaller end.
///
/// parity: ARC-023
#[test]
fn tar_gz_and_tar_bz2_are_written_and_the_level_changes_the_size() {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let sources = temporary.path().join("sources");
    fs::create_dir_all(&sources).expect("a folder");
    let mut text = String::new();
    for n in 0..20_000 {
        text.push_str("line ");
        text.push_str(&(n % 997).to_string());
        text.push_str(" of the report\n");
    }
    fs::write(sources.join("report.txt"), &text).expect("a file");
    let output = temporary.path().join("out");
    fs::create_dir(&output).expect("a folder");
    let compress = |name: &str, level: Option<u32>| {
        let request = CompressionRequest {
            uris: vec![file_uri(&sources.join("report.txt"))],
            destination_uri: file_uri(&output),
            archive_name: name.to_owned(),
        };
        let mut compressor = ZipCompressor::new();
        if let Some(level) = level {
            compressor = compressor.with_level(level);
        }
        compressor
            .compress(&request, &Cancellation::new())
            .expect("the archive is written");
        fs::read(output.join(name)).expect("written")
    };

    let gzip = compress("report.tar.gz", None);
    let bzip2 = compress("report.tar.bz2", None);
    assert_eq!(&gzip[..2], &[0x1f, 0x8b], "gzip");
    assert_eq!(&bzip2[..3], b"BZh", "bzip2");
    let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));
    for name in ["report.tar.gz", "report.tar.bz2"] {
        let listing = browser
            .list(&file_uri(&output.join(name)), "", &Cancellation::new())
            .expect("browsed");
        let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["report.txt"], "{name}");
    }
    let faster = compress("faster.zip", Some(1)).len();
    let smaller = compress("smaller.zip", Some(9)).len();
    assert!(smaller < faster, "{smaller} < {faster}");
}

/// Extracting into a folder that already exists goes through a private
/// folder inside it whose items are then moved in, where a link checked
/// against the private folder could resolve through what the existing
/// folder already holds: `leak -> existing/secret`, with `existing`
/// already a link elsewhere. Every link is therefore left out there, and
/// named; into a new folder the same archive extracts with its link.
///
/// parity: ARC-012, ARC-016
#[test]
fn a_link_is_left_out_when_extracting_into_an_existing_folder() {
    let fixture = fixture_with(&["f:a.txt:a", "l:leak:existing/secret"]);
    let outside = tempfile::tempdir().expect("a folder outside");
    std::os::unix::fs::symlink(outside.path(), fixture.destination.join("existing"))
        .expect("a link already in the destination");
    let private = private_extraction_name().expect("random");
    let request = ExtractionRequest {
        archive_uri: fixture.archive_uri(),
        destination_uri: fixture.destination_uri(),
        folder_name: private.clone(),
    };

    let extracted = fixture
        .extractor()
        .into_existing_folder()
        .extract(&request, &Cancellation::new())
        .expect("the rest extracts");

    assert_eq!(
        extracted.left_out,
        [LeftOutMember {
            name: "leak".to_owned(),
            reason: LeftOutMemberReason::LinkIntoExistingFolder,
        }]
    );
    let unpacked = fixture.destination.join(&private);
    assert_eq!(fs::read(unpacked.join("a.txt")).expect("extracted"), b"a");
    assert!(fs::symlink_metadata(unpacked.join("leak")).is_err(), "no link");
    let into_new = fixture
        .extract("Unpacked")
        .expect("into a new folder it extracts");
    assert_eq!(into_new.left_out, Vec::<LeftOutMember>::new());
    let link = fixture.destination.join("Unpacked/leak");
    assert!(fs::symlink_metadata(link).is_ok_and(|metadata| metadata.file_type().is_symlink()));
}

/// Extract here and Extract all lift a lone top-level folder out of the
/// new folder; a link inside it was checked against the new folder, so
/// lifting could lead it out beside the output (`pkg/leak ->
/// ../outside/secret`, with `outside` already beside it). Such an
/// archive is therefore never lifted: it stays in the new folder. Links
/// that stay inside the top folder (`pkg/lib/libx.so -> libx.so.1`) do
/// not stop the lift.
///
/// parity: ARC-016, ARC-025
#[test]
fn a_link_leading_out_of_the_top_folder_keeps_it_nested() {
    for lift in [
        ox_core::archive::lift_single_folder as fn(_) -> _,
        ox_core::archive::lift_same_named_folder,
    ] {
        let fixture = fixture_with(&["d:pkg", "f:pkg/a.txt:a", "l:pkg/leak:../outside/secret"]);
        fs::create_dir(fixture.destination.join("outside")).expect("a folder beside the output");

        let extracted = fixture.extract("pkg").expect("into a new folder it extracts");
        assert!(extracted.summary.keeps_outer_folder);
        let output = lift(extracted);

        assert_eq!(output.name, "pkg");
        let link = fixture.destination.join("pkg/pkg/leak");
        assert!(
            fs::symlink_metadata(&link).is_ok_and(|metadata| metadata.file_type().is_symlink()),
            "the link stays inside the new folder"
        );

        let inside = fixture_with(&["f:pkg/lib/libx.so.1:library", "l:pkg/lib/libx.so:libx.so.1"]);
        let extracted = inside.extract("pkg").expect("it extracts");
        assert!(!extracted.summary.keeps_outer_folder);
        let output = lift(extracted);

        assert_eq!(output.name, "pkg");
        let link = inside.destination.join("pkg/lib/libx.so");
        assert_eq!(
            fs::read(link).expect("lifted, and it still leads to the file"),
            b"library"
        );
        assert!(!inside.destination.join("pkg/pkg").exists());
    }
}
