// SPDX-License-Identifier: AGPL-3.0-only
//! Archives made on Linux hold names Windows and shares cannot store: a
//! backslash, a colon, a dot or space at the end, a device name, names
//! that differ only in case. On a folder known to be on one of Linux's
//! own file systems they extract unchanged (ARC-014, ARC-015, ARC-016),
//! except that into a folder that already exists the later of two names
//! that differ only in case gets a number. Anywhere else, and where the
//! file system is unknown, the items get new names. The result lists every
//! new name. Nothing else is relaxed: no name leaves
//! the extracted folder and nothing is replaced or merged.
//!
//! The tests with [`ExtractionFixture::extract`] use the real temporary
//! folder, which must be on such a file system (ext4, Btrfs, XFS, tmpfs).

mod archive_support;
#[allow(
    dead_code,
    unused_imports,
    reason = "archive tests use only the overridable local provider"
)]
mod transfer_support;

use std::fs;
use std::path::Path;
use std::sync::Arc;

use ox_core::archive::{
    lift_single_folder, private_extraction_name, ArchiveBrowser, ArchiveError, ExtractedFolder,
    ExtractionOutput, LeftOutMember, LeftOutMemberReason, OutputFile, RenamedMember, ZipExtractor,
};
use ox_core::location::normalise;
use ox_core::transfer::{Cancellation, FilesystemInfo, Node, TransferError};

use archive_support::{
    file_type, left_out, opener, write_tar, ExtractionFixture, LocalFileOutput, TestMember,
};
use transfer_support::local::{LocalNode, OnFilesystem, Provider};

/// A fixture whose archive is a TAR of `entries` (see [`write_tar`]).
fn tar_fixture(entries: &[&str]) -> ExtractionFixture {
    let fixture = ExtractionFixture::new();
    write_tar(&fixture.archive, entries);
    fixture
}

/// An extractor into folders that behave as `provider` says.
fn extractor_into(fixture: &ExtractionFixture, provider: impl Provider) -> ZipExtractor {
    fixture.extractor_with(
        LocalNode::factory(Arc::new(provider)),
        Arc::new(LocalFileOutput::owner_only()),
    )
}

/// Every file, link and empty folder below `folder`, as paths inside it
/// in order.
fn tree(folder: &Path) -> Vec<String> {
    fn collect(folder: &Path, prefix: &str, found: &mut Vec<String>) {
        let mut children: Vec<_> = fs::read_dir(folder)
            .expect("list a folder")
            .map(|child| child.expect("a child"))
            .collect();
        children.sort_by_key(fs::DirEntry::file_name);
        if children.is_empty() {
            found.push(prefix.to_owned());
        }
        for child in children {
            let path = format!("{prefix}/{}", child.file_name().to_str().expect("UTF-8"));
            if child.file_type().expect("its type").is_dir() {
                collect(&child.path(), &path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    collect(folder, "", &mut found);
    found
}

/// Names Windows and shares cannot store, in the shape a user's profile
/// holds them. None contains `/` beyond its folders, whatever the
/// backslashes and dots look like.
const LINUX_NAMES: [&str; 12] = [
    "...",
    "..\\..\\outside.txt",
    "AUX/nul.txt",
    "C:\\Logs\\debug.txt",
    "CON",
    "\\\\server\\share.txt",
    "draft ",
    "notes.",
    "profile/tool/dir\\.name/file.txt",
    "reports:2026/plan:a.txt",
    "ends in a space /x.txt",
    "z:",
];

/// Every one of those names extracts exactly as the archive has it, into
/// the new folder and nowhere else, and so does a relative link whose
/// target has a colon. The check before the destination is chosen passes
/// too.
///
/// parity: ARC-008, ARC-014, ARC-016
#[test]
fn a_linux_disk_keeps_every_linux_name() {
    let mut entries: Vec<String> = LINUX_NAMES.iter().map(|name| format!("f|{name}|text")).collect();
    entries.push("l|profile/lock|127.0.0.1:+1234".to_owned());
    let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
    let fixture = tar_fixture(&entries);

    let summary = fixture
        .extractor()
        .inspect(&fixture.archive_uri(), &fixture.cancel)
        .expect("the check passes");
    let extracted = fixture.extract("Unpacked").expect("the archive extracts");

    assert_eq!((summary.file_count, summary.left_out), (13, 0));
    assert_eq!(extracted.left_out, Vec::<LeftOutMember>::new());
    assert_eq!(extracted.renamed, Vec::<RenamedMember>::new());
    let folder = fixture.destination.join("Unpacked");
    let mut expected: Vec<String> = LINUX_NAMES.iter().map(|name| format!("/{name}")).collect();
    expected.push("/profile/lock".to_owned());
    let mut found = tree(&folder);
    expected.sort();
    found.sort();
    assert_eq!(found, expected);
    assert_eq!(
        fs::read_link(folder.join("profile/lock")).expect("a link"),
        Path::new("127.0.0.1:+1234")
    );
    assert_eq!(fixture.destination_names(), ["Unpacked"]);
}

/// The file systems, as GIO names them, that do not store every Linux
/// name or are not known to: Windows' own, also through FUSE, network
/// mounts, and a type that is unknown or cannot be read.
const OTHER_FILESYSTEMS: [Option<&str>; 9] = [
    Some("msdos"),
    Some("exfat"),
    Some("ntfs3"),
    Some("fuseblk"),
    Some("fuse"),
    Some("cifs"),
    Some("nfs"),
    Some("somethingnew"),
    None,
];

/// A fake destination and what to call it in a failure.
type OtherDestination = (String, Box<dyn Provider>);

/// Every destination that is not one of Linux's own file systems.
fn other_destinations() -> Vec<OtherDestination> {
    let mut others: Vec<OtherDestination> = OTHER_FILESYSTEMS
        .iter()
        .map(|kind| {
            (
                format!("{kind:?}"),
                Box::new(OnFilesystem(*kind)) as Box<dyn Provider>,
            )
        })
        .collect();
    others.push(("no file system reported".to_owned(), Box::new(Unreported)));
    others.push(("a share".to_owned(), Box::new(Share)));
    others
}

/// Extracts the fixture's archive as `Unpacked` into a folder that behaves
/// as `provider` says, returns the result and what was written, then
/// clears it away.
fn unpack_into(fixture: &ExtractionFixture, provider: impl Provider) -> (ExtractedFolder, Vec<String>) {
    let extracted = fixture
        .extract_with(&mut extractor_into(fixture, provider), "Unpacked")
        .expect("the archive extracts");
    let folder = fixture.destination.join("Unpacked");
    let found = tree(&folder);
    fs::remove_dir_all(folder).expect("cleared");
    (extracted, found)
}

/// What a TAR of `entries`, whose files hold their expected new paths,
/// gives in a folder on the file system `kind`: every file is where its
/// text says. Returns the renamed items as `old > new`.
fn renamed_on(kind: Option<&'static str>, entries: &[&str]) -> Vec<String> {
    let fixture = tar_fixture(entries);
    let extracted = fixture
        .extract_with(&mut extractor_into(&fixture, OnFilesystem(kind)), "Unpacked")
        .expect("the archive extracts");
    let folder = fixture.destination.join("Unpacked");
    let files: Vec<String> = tree(&folder).iter().map(|path| path[1..].to_owned()).collect();
    for file in &files {
        let text = fs::read_to_string(folder.join(file)).expect("a file");
        assert_eq!(&text, file, "{entries:?} on {kind:?}");
    }
    let expected = entries.iter().filter(|entry| entry.starts_with('f')).count();
    assert_eq!(files.len(), expected, "{entries:?} on {kind:?}: {files:?}");
    let as_text = |item: &RenamedMember| format!("{} > {}", item.name, item.new_name());
    extracted.renamed.iter().map(as_text).collect()
}

/// Every other destination gets the same archive complete, under names it
/// stores, and the result lists each renamed item once: not what is below
/// a renamed folder.
///
/// parity: ARC-014
#[test]
fn every_other_destination_gets_new_names_and_lists_them() {
    let entries: Vec<String> = LINUX_NAMES.iter().map(|name| format!("f|{name}|text")).collect();
    let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
    let fixture = tar_fixture(&entries);
    let mut expected_paths = [
        "/___",
        "/.._.._outside.txt",
        "/_AUX/_nul.txt",
        "/C__Logs_debug.txt",
        "/_CON",
        "/__server_share.txt",
        "/draft_",
        "/notes_",
        "/profile/tool/dir_.name/file.txt",
        "/reports_2026/plan_a.txt",
        "/ends in a space_/x.txt",
        "/z_",
    ];
    expected_paths.sort_unstable();
    let expected_renames = [
        ("...", "___"),
        ("..\\..\\outside.txt", ".._.._outside.txt"),
        ("AUX", "_AUX"),
        ("AUX/nul.txt", "_nul.txt"),
        ("C:\\Logs\\debug.txt", "C__Logs_debug.txt"),
        ("CON", "_CON"),
        ("\\\\server\\share.txt", "__server_share.txt"),
        ("draft ", "draft_"),
        ("notes.", "notes_"),
        ("profile/tool/dir\\.name", "dir_.name"),
        ("reports:2026", "reports_2026"),
        ("reports:2026/plan:a.txt", "plan_a.txt"),
        ("ends in a space ", "ends in a space_"),
        ("z:", "z_"),
    ];

    for (destination, provider) in other_destinations() {
        let (extracted, mut found) = unpack_into(&fixture, Boxed(provider));

        found.sort();
        assert_eq!(found, expected_paths, "{destination}");
        let renamed = extracted.renamed.iter();
        let renamed: Vec<_> = renamed
            .map(|item| (item.name.as_str(), item.new_name()))
            .collect();
        assert_eq!(renamed, expected_renames, "{destination}");
        assert_eq!(extracted.summary.file_count, LINUX_NAMES.len(), "{destination}");
    }
}

/// `*`, `?`, `"`, `<`, `>` and `|` are replaced only where they are known
/// to be forbidden: on Windows' file systems and on shares. Elsewhere such
/// names extract as they are.
///
/// parity: ARC-014
#[test]
fn other_forbidden_characters_change_only_on_windows_disks_and_shares() {
    let fixture = ExtractionFixture::new();
    fixture.write_zip(&[TestMember::file("why?/a*b\"c<d>e|f.txt", b"text")]);
    for (destination, provider) in other_destinations() {
        let is_windows = ["msdos", "exfat", "ntfs3", "fuseblk", "cifs", "a share"]
            .iter()
            .any(|name| destination.contains(name));

        let (extracted, found) = unpack_into(&fixture, Boxed(provider));

        if is_windows {
            assert_eq!(found, ["/why_/a_b_c_d_e_f.txt"], "{destination}");
            assert_eq!(extracted.renamed.len(), 2, "{destination}");
        } else {
            assert_eq!(found, ["/why?/a*b\"c<d>e|f.txt"], "{destination}");
            assert_eq!(extracted.renamed, [], "{destination}");
        }
    }
}

/// Two names that would become one stay two items: the one that can keep
/// its name keeps it, wherever the archive lists it, and the other gets
/// the first number no member has. Names that differ only in case or in
/// how a letter is composed are such names too.
///
/// parity: ARC-015
#[test]
fn a_new_name_never_takes_another_members_name() {
    let stick = Some("msdos");
    for kind in [stick, Some("nfs")] {
        for entries in [["f|a:b|a_b (2)", "f|a_b|a_b"], ["f|a_b|a_b", "f|a:b|a_b (2)"]] {
            assert_eq!(renamed_on(kind, &entries), ["a:b > a_b (2)"]);
        }
        assert_eq!(
            renamed_on(kind, &["f|README|README", "f|readme|readme (2)"]),
            ["readme > readme (2)"]
        );
        // The numbers other members have are left to them.
        assert_eq!(
            renamed_on(
                kind,
                &[
                    "f|Note.txt|Note.txt",
                    "f|note.txt|note (4).txt",
                    "f|NOTE (2).txt|NOTE (2).txt",
                    "f|note (3).txt|note (3).txt",
                ]
            ),
            ["note.txt > note (4).txt"]
        );
        assert_eq!(
            renamed_on(kind, &["f|Caf\u{e9}|Caf\u{e9}", "f|Cafe\u{301}|Cafe\u{301} (2)"]),
            ["Cafe\u{301} > Cafe\u{301} (2)"]
        );
        // A file and a folder.
        assert_eq!(
            renamed_on(kind, &["f|a:b|a_b (2)", "f|A_b/c|A_b/c"]),
            ["a:b > a_b (2)"]
        );
    }
    assert_eq!(
        renamed_on(stick, &["f|a:b|a_b", "f|a?b|a_b (2)", "f|a\\b|a_b (3)"]),
        ["a:b > a_b", "a?b > a_b (2)", "a\\b > a_b (3)"]
    );
    assert_eq!(
        renamed_on(Some("nfs"), &["f|a:b|a_b", "f|a?b|a?b"]),
        ["a:b > a_b"]
    );
}

/// A renamed folder keeps one name for everything in it, also when the
/// archive only implies it or lists it after its contents, and two such
/// folders are never merged.
///
/// parity: ARC-014, ARC-015
#[test]
fn a_renamed_folder_holds_everything_the_archive_has_in_it() {
    for kind in [Some("msdos"), Some("nfs")] {
        assert_eq!(
            renamed_on(
                kind,
                &[
                    "f|x:y/a|x_y (2)/a",
                    "f|Docs/a|Docs/a",
                    "f|docs/a|docs (2)/a",
                    "f|x:y/sub./a|x_y (2)/sub_/a",
                    "f|x_y/a|x_y/a",
                    "d|x:y",
                    "d|docs",
                    "f|docs/b|docs (2)/b",
                    "f|Docs/b|Docs/b",
                    "f|x:y/c|x_y (2)/c",
                ]
            ),
            ["x:y > x_y (2)", "docs > docs (2)", "x:y/sub. > sub_"]
        );
    }
}

/// A new name stays within 255 bytes: the part before the extension is
/// shortened for a number or for the `_` before a device name, and an
/// extension that leaves no room is cut too.
///
/// parity: ARC-014, ARC-015
#[test]
fn new_names_stay_within_255_bytes() {
    let new_name = |entries: &[String]| {
        let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
        let fixture = tar_fixture(&entries);
        let (extracted, found) = unpack_into(&fixture, OnFilesystem(Some("msdos")));
        assert_eq!((found.len(), extracted.renamed.len()), (entries.len(), 1));
        let mut names = found.iter().flat_map(|path| path.split('/'));
        assert!(names.all(|name| name.len() <= 255), "{found:?}");
        found
    };
    let long = "é".repeat(125);
    let numbered = new_name(&[format!("f|{long}:.txt|1"), format!("f|{long}_.txt|2")]);
    assert_eq!(
        numbered,
        [format!("/{} (2).txt", "é".repeat(123)), format!("/{long}_.txt")]
    );
    let extension = "y".repeat(253);
    let cut = new_name(&[format!("f|:.{extension}|1"), format!("f|_.{extension}|2")]);
    assert_eq!(cut[0], format!("/_.{} (2)", "y".repeat(249)));
    let device = new_name(&[format!("f|con.{}|1", "z".repeat(251))]);
    assert_eq!(device, [format!("/co.{}", "z".repeat(251))]);
    // The folder's cut name would end in a space.
    let folder = new_name(&[format!("f|con.{} z/a|1", "z".repeat(249))]);
    assert_eq!(folder, [format!("/_con.{}_/a", "z".repeat(249))]);
}

/// Thousands of names that become the same one each get their own, always
/// the same ones.
///
/// parity: ARC-015
#[test]
fn many_equal_new_names_are_numbered_in_archive_order() {
    let names: Vec<String> = (0..4096_u32)
        .map(|bits| {
            (0..12)
                .map(|bit| if bits >> bit & 1 == 0 { ':' } else { '\\' })
                .collect()
        })
        .collect();
    let entries: Vec<String> = names.iter().map(|name| format!("f|{name}|x")).collect();
    let fixture = tar_fixture(&entries.iter().map(String::as_str).collect::<Vec<_>>());

    let (extracted, found) = unpack_into(&fixture, OnFilesystem(Some("nfs")));

    assert_eq!(found.len(), 4096);
    assert_eq!(extracted.renamed[0].new_name(), "____________");
    assert_eq!(extracted.renamed[1].new_name(), "____________ (2)");
    assert_eq!(extracted.renamed[4095].new_name(), "____________ (4096)");
}

/// A link may get a new name itself. One whose target leads to or through
/// a renamed item is left out and says so, not pointed elsewhere, and one
/// whose target the destination cannot store is left out as before. So is
/// a link that leads out, whatever its target is called.
///
/// parity: ARC-014, ARC-016
#[test]
fn links_to_renamed_items_are_left_out() {
    let links = [
        ("in:side", "docs/a.txt"),
        ("to-file", "docs/plan:a.txt"),
        ("docs/up", "../x:y/deep"),
        ("to-folder", "x:y"),
        ("twin", "docs/A.txt"),
        ("x:y/beside", "deep"),
        ("alias", "docs"),
        ("behind", "alias/A.txt"),
        ("fine-behind", "alias/a.txt"),
        ("missing", "no:such"),
        ("out", "../x:y"),
    ];
    let files = ["docs/a.txt", "docs/A.txt", "docs/plan:a.txt", "x:y/deep"];
    let tar: Vec<String> = links
        .iter()
        .map(|(name, target)| format!("l|{name}|{target}"))
        .chain(files.iter().map(|name| format!("f|{name}|text")))
        .collect();
    let from_tar = tar_fixture(&tar.iter().map(String::as_str).collect::<Vec<_>>());
    // A ZIP's targets are only read while unpacking.
    let zip: Vec<TestMember> = links
        .iter()
        .map(|(name, target)| TestMember::with_unix_mode(name, file_type::SYMLINK | 0o777, target.as_bytes()))
        .chain(files.iter().map(|name| TestMember::file(name, b"text")))
        .collect();
    let from_zip = ExtractionFixture::new();
    from_zip.write_zip(&zip);

    for fixture in [from_tar, from_zip] {
        let (extracted, found) = unpack_into(&fixture, OnFilesystem(Some("nfs")));

        let renamed = LeftOutMemberReason::LinkToRenamedItem;
        assert_eq!(
            extracted.left_out,
            [
                left_out("to-file", renamed),
                left_out("docs/up", renamed),
                left_out("to-folder", renamed),
                left_out("twin", renamed),
                left_out("behind", renamed),
                left_out("missing", LeftOutMemberReason::UnsafeLink),
                left_out("out", LeftOutMemberReason::UnsafeLink),
            ]
        );
        assert_eq!(
            found,
            [
                "/alias",
                "/docs/A (2).txt",
                "/docs/a.txt",
                "/docs/plan_a.txt",
                "/fine-behind",
                "/in_side",
                "/x_y/beside",
                "/x_y/deep",
            ]
        );
        let renamed: Vec<&str> = extracted.renamed.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(renamed, ["in:side", "x:y", "docs/A.txt", "docs/plan:a.txt"]);
        let summary = extracted.summary;
        assert_eq!(
            (summary.file_count, summary.link_count, summary.left_out),
            (8, 4, 7)
        );
    }
}

/// A link is left out and named when its way leads through an item that
/// is not there, however many links it takes to get to it and whatever
/// the archive's order; one that leads past it, a circle and a link to
/// nothing stay links, as in the archive.
///
/// parity: ARC-016
#[test]
fn links_that_lead_through_an_item_left_out_are_left_out_too() {
    let entries = [
        "f|dir:n/x|text",
        "f|real/x|text",
        "l|b|a/x",
        "l|a|l2",
        "l|l2|dir:n",
        "l|out|/etc",
        "l|to-out|./out",
        "p|pipe|",
        "l|real/to-pipe|../pipe",
        "l|far|real/to-pipe",
        "l|folder|real",
        "l|through|folder/to-pipe",
        "l|past|folder/x",
        "l|one|two",
        "l|two|one/x",
        "l|nothing|gone/x",
    ];
    let through = LeftOutMemberReason::LinkToLeftOutItem;
    let everywhere = [
        left_out("out", LeftOutMemberReason::UnsafeLink),
        left_out("to-out", through),
        left_out("pipe", LeftOutMemberReason::SpecialFile),
        left_out("real/to-pipe", through),
        left_out("far", through),
        left_out("through", through),
    ];
    let to_new_name = [
        left_out("b", through),
        left_out("a", through),
        left_out("l2", LeftOutMemberReason::LinkToRenamedItem),
    ];
    let fixture = tar_fixture(&entries);

    let (linux, found) = unpack_into(&fixture, OnFilesystem(Some("btrfs")));
    assert_eq!(linux.left_out, everywhere);
    for link in ["/b", "/a", "/l2", "/past", "/one", "/two", "/nothing"] {
        assert!(found.iter().any(|path| path == link), "{link} in {found:?}");
    }
    let (other, found) = unpack_into(&fixture, OnFilesystem(Some("nfs")));
    assert_eq!(other.left_out, [&to_new_name[..], &everywhere[..]].concat());
    assert_eq!(
        found,
        ["/dir_n/x", "/folder", "/nothing", "/one", "/past", "/real/x", "/two"]
    );
    assert_eq!((other.summary.link_count, other.summary.left_out), (5, 9));
}

/// A chain of links to the last one, which is left out, leaves all of them
/// out, in a time that grows with their number and not its square.
///
/// parity: ARC-016, ARC-017
#[test]
fn a_long_chain_of_links_to_an_item_left_out_takes_seconds() {
    let count = 40_000;
    let mut entries: Vec<String> = (0..count).map(|link| format!("l|{link}|{}", link + 1)).collect();
    entries.push(format!("l|{count}|/etc"));
    let fixture = tar_fixture(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    let started = std::time::Instant::now();

    let extracted = fixture.extract("Unpacked").expect("extracts");

    assert_eq!(extracted.left_out.len(), entries.len());
    let mut created = fs::read_dir(fixture.destination.join("Unpacked")).expect("the folder");
    assert!(created.next().is_none(), "no link is created");
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
}

/// A link or special file that is left out is not listed as renamed, and
/// takes no name from an item that is extracted.
///
/// parity: ARC-014, ARC-016
#[test]
fn an_item_left_out_is_not_renamed() {
    let fixture = tar_fixture(&["p|Pipe|", "l|a:b|/etc/passwd", "l|c:d|n:o", "f|pipe|x", "f|a_b|x"]);

    let (extracted, found) = unpack_into(&fixture, OnFilesystem(Some("cifs")));

    assert_eq!(extracted.renamed, []);
    assert_eq!(extracted.left_out.len(), 3);
    assert_eq!(found, ["/a_b", "/pipe"]);
}

/// What no destination takes is refused on the others as well, with
/// nothing written.
///
/// parity: ARC-014, ARC-015
#[test]
fn renaming_makes_no_unsafe_path_or_duplicate_acceptable() {
    let long = format!("f|{}:|x", "x".repeat(255));
    let cases: [(&[&str], ArchiveError); 11] = [
        (&["f|/etc/x:y|x"], ArchiveError::UnsafeMemberPath),
        (&["f|a:\u{1}b|x"], ArchiveError::UnsafeMemberPath),
        (&["f|a:b/../../outside|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a\\b/..|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a:b/./c|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a:b//c|x"], ArchiveError::PathUnsafeForShares),
        (&["f|C:/outside.txt|x"], ArchiveError::PathUnsafeForShares),
        (&[&long], ArchiveError::PathUnsafeForShares),
        (&["f|a:b|1", "f|a:b|2"], ArchiveError::DuplicateNames),
        (&["f|a:b|1", "f|a:b/c|2"], ArchiveError::AmbiguousPaths),
        (&["l|a:b|c", "f|a:b/c|2"], ArchiveError::AmbiguousPaths),
    ];
    for (entries, refusal) in cases {
        let fixture = tar_fixture(entries);
        for (destination, provider) in other_destinations() {
            let error = fixture
                .extract_with(&mut extractor_into(&fixture, Boxed(provider)), "Unpacked")
                .expect_err("refused");
            assert_eq!(error, refusal, "{entries:?}: {destination}");
            fixture.assert_no_output();
        }
    }
}

/// The write guard is asked about the names that are really written.
///
/// parity: ARC-014, ARC-020
#[test]
fn the_write_guard_sees_the_new_names() {
    let fixture = tar_fixture(&["f|a.txt|x", "f|key:ring/x|x"]);
    let mut extractor = extractor_into(&fixture, OnFilesystem(Some("cifs"))).with_write_guard(|uri| {
        if uri.ends_with("/key_ring") {
            return Err(TransferError::failed("protected".to_owned()));
        }
        Ok(())
    });

    fixture
        .extract_with(&mut extractor, "Unpacked")
        .expect_err("the guard stops it");

    fixture.assert_no_output();
}

/// Extracting into an existing folder unpacks under the new names, which
/// are then moved in like any others, and a lone top folder is lifted
/// under its new name.
///
/// parity: ARC-012, ARC-014, ARC-025
#[test]
fn new_names_move_in_and_lift_like_any_other() {
    let fixture = tar_fixture(&["f|top:1/a|text", "l|top:1/b|a"]);
    let private = private_extraction_name().expect("random");
    let mut extractor = extractor_into(&fixture, OnFilesystem(Some("nfs"))).into_existing_folder();
    fixture
        .extract_with(&mut extractor, &private)
        .expect("the archive extracts");
    assert_eq!(tree(&fixture.destination.join(&private)), ["/top_1/a"]);
    fs::remove_dir_all(fixture.destination.join(&private)).expect("cleared");

    let extracted = fixture
        .extract_with(
            &mut extractor_into(&fixture, OnFilesystem(Some("nfs"))),
            "Unpacked",
        )
        .expect("the archive extracts");
    let lifted = lift_single_folder(extracted);

    assert_eq!(lifted.name, "top_1");
    assert_eq!(tree(&fixture.destination), ["/top_1/a", "/top_1/b"]);
    assert_eq!(lifted.renamed.len(), 1);
}

/// A renamed top folder that is lifted out next to a folder of its new
/// name is listed under the name it ends up with.
///
/// parity: ARC-014, ARC-025
#[test]
fn a_lifted_folder_is_listed_under_its_final_name() {
    let fixture = tar_fixture(&["f|top:1/a:b|text"]);
    fs::create_dir(fixture.destination.join("top_1")).expect("a taken name");
    let mut extractor = extractor_into(&fixture, OnFilesystem(Some("nfs")));

    let lifted = lift_single_folder(
        fixture
            .extract_with(&mut extractor, "Unpacked")
            .expect("extracts"),
    );

    assert_eq!(lifted.name, "top_1 (2)");
    let renamed: Vec<_> = lifted
        .renamed
        .iter()
        .map(|item| (item.name.as_str(), item.new_path.as_str()))
        .collect();
    assert_eq!(renamed, [("top:1", "top_1 (2)"), ("top:1/a:b", "top_1 (2)/a_b")]);
}

/// A provider chosen at run time.
struct Boxed(Box<dyn Provider>);

impl Provider for Boxed {
    fn base(&self) -> Option<&dyn Provider> {
        Some(self.0.as_ref())
    }
}

/// A folder whose backend reports no file system at all.
struct Unreported;

impl Provider for Unreported {}

/// A share whose server says its folder is on Btrfs: what the server
/// stores says nothing about what the share takes.
struct Share;

impl Provider for Share {
    fn uri(&self, node: &LocalNode) -> String {
        format!("smb://server.example{}", node.local_path().display())
    }

    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        OnFilesystem(Some("btrfs")).filesystem(node)
    }
}

/// Names that differ only in case or in how a letter is composed are two
/// names on a Linux disk; both extract with their own contents.
///
/// parity: ARC-015
#[test]
fn a_linux_disk_keeps_names_that_differ_only_in_case_or_composition() {
    let fixture = tar_fixture(&[
        "f|Note.txt|upper",
        "f|note.txt|lower",
        "f|Docs/a|1",
        "f|docs/a|2",
        "f|Caf\u{e9}/a|3",
        "f|Cafe\u{301}/a|4",
    ]);

    let extracted = fixture.extract("Unpacked").expect("the archive extracts");

    let folder = fixture.destination.join("Unpacked");
    for (name, text) in [
        ("Note.txt", "upper"),
        ("note.txt", "lower"),
        ("Docs/a", "1"),
        ("docs/a", "2"),
        ("Caf\u{e9}/a", "3"),
        ("Cafe\u{301}/a", "4"),
    ] {
        assert_eq!(fs::read_to_string(folder.join(name)).expect(name), text);
    }
    assert_eq!(
        (extracted.summary.file_count, extracted.summary.folder_count),
        (6, 4)
    );
}

/// What no destination may take is refused on a Linux disk as well: a
/// path that leaves or re-enters a folder, an absolute one, a control
/// character, a name over 255 bytes, a path twice, and a path that is
/// both a file and a folder.
///
/// parity: ARC-014, ARC-015
#[test]
fn a_linux_disk_still_refuses_unsafe_and_ambiguous_paths() {
    let long = format!("f|{}|x", "x".repeat(256));
    let cases: [(&[&str], ArchiveError); 13] = [
        (&["f|/etc/x|x"], ArchiveError::UnsafeMemberPath),
        (&["f|a\u{1}b|x"], ArchiveError::UnsafeMemberPath),
        (&["f|../outside|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a\\b/../../outside|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a/..|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a/./b|x"], ArchiveError::PathUnsafeForShares),
        (&["f|a//b|x"], ArchiveError::PathUnsafeForShares),
        (&["f|C:/outside.txt|x"], ArchiveError::PathUnsafeForShares),
        (&[&long], ArchiveError::PathUnsafeForShares),
        (&["f|a:b|1", "f|a:b|2"], ArchiveError::DuplicateNames),
        (&["f|a\\b|1", "f|a\\b/c|2"], ArchiveError::AmbiguousPaths),
        (&["f|a\\b/c|1", "f|a\\b|2"], ArchiveError::AmbiguousPaths),
        (&["l|a:b|c", "f|a:b/c|2"], ArchiveError::AmbiguousPaths),
    ];
    for (entries, refusal) in cases {
        let fixture = tar_fixture(entries);

        assert_eq!(
            fixture.extract("Unpacked").unwrap_err(),
            refusal,
            "{entries:?} on a Linux disk"
        );
        fixture.assert_no_output();
    }
}

/// A link's target may hold any Linux name on a Linux disk, but it must
/// stay inside the extracted folder as strictly as anywhere: relative,
/// `..` only first and no higher than the folder, nothing hidden. A
/// backslash climbs nowhere.
///
/// parity: ARC-016
#[test]
fn link_targets_take_linux_names_and_stay_inside_the_folder() {
    let kept = [
        "a:b",
        "..\\..\\outside",
        "CON",
        "sub/nul.txt",
        "notes.",
        "../top:1",
    ];
    let unsafe_targets = [
        "/etc/passwd",
        "../../outside",
        "a:b/../../../outside",
        "a\\b/..",
        "a:b//c",
        "a:\u{202e}b",
        "a:\u{85}b",
    ];
    let mut entries = vec!["d|dir".to_owned()];
    entries.extend(
        (0..)
            .zip(kept)
            .map(|(index, target)| format!("l|dir/kept{index}|{target}")),
    );
    entries.extend(
        (0..)
            .zip(unsafe_targets)
            .map(|(index, target)| format!("l|dir/unsafe{index}|{target}")),
    );
    let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
    let fixture = tar_fixture(&entries);

    let extracted = fixture.extract("Unpacked").expect("the archive extracts");

    let folder = fixture.destination.join("Unpacked/dir");
    for (index, target) in (0..).zip(kept) {
        let link = fs::read_link(folder.join(format!("kept{index}"))).expect(target);
        assert_eq!(link, Path::new(target));
    }
    let expected: Vec<LeftOutMember> = (0..unsafe_targets.len())
        .map(|index| left_out(&format!("dir/unsafe{index}"), LeftOutMemberReason::UnsafeLink))
        .collect();
    assert_eq!(extracted.left_out, expected);
}

/// A folder that ignores case although its file system need not (ext4
/// and tmpfs folders with `chattr +F`): the kernel finds the first of two
/// names under the second.
struct CaseIgnoringFolder;

impl CaseIgnoringFolder {
    /// The kernel's refusal when an item in the same folder has `path`'s
    /// name in another case.
    fn check(path: &Path) -> Result<(), TransferError> {
        let name = |path: &Path| path.file_name().map(|name| name.to_string_lossy().to_lowercase());
        let siblings = fs::read_dir(path.parent().expect("a folder")).expect("list the folder");
        if siblings
            .flatten()
            .any(|sibling| name(&sibling.path()) == name(path))
        {
            return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into());
        }
        Ok(())
    }
}

impl Provider for CaseIgnoringFolder {
    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        OnFilesystem(Some("ext3/ext4")).filesystem(node)
    }

    fn create_directory(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<(), TransferError> {
        Self::check(node.local_path())?;
        node.local_create_directory(cancel)
    }
}

impl ExtractionOutput for CaseIgnoringFolder {
    fn create(&self, file: &dyn Node, cancel: &Cancellation) -> Result<Box<dyn OutputFile>, TransferError> {
        Self::check(&file.path().expect("a local file"))?;
        LocalFileOutput::owner_only().create(file, cancel)
    }

    fn create_link(&self, link: &dyn Node, target: &str, cancel: &Cancellation) -> Result<(), TransferError> {
        Self::check(&link.path().expect("a local link"))?;
        LocalFileOutput::owner_only().create_link(link, target, cancel)
    }
}

/// There the second of two such names stops the extraction, whether it is
/// a file, a folder or a link, and everything is taken back: nothing is
/// overwritten, merged or silently left out.
///
/// parity: ARC-013, ARC-015, ARC-016
#[test]
fn a_folder_that_ignores_case_takes_neither_of_two_such_names() {
    for entries in [
        ["f|Note.txt|1", "f|note.txt|2"],
        ["f|Docs/a|1", "f|docs/b|2"],
        ["f|Note.txt|1", "l|note.txt|other"],
        ["l|Note.txt|other", "l|note.txt|other"],
        ["f|Docs/a|1", "f|docs|2"],
    ] {
        let fixture = tar_fixture(&entries);
        let mut extractor = fixture.extractor_with(
            LocalNode::factory(Arc::new(CaseIgnoringFolder)),
            Arc::new(CaseIgnoringFolder),
        );

        let error = fixture
            .extract_with(&mut extractor, "Unpacked")
            .expect_err("stops");

        assert!(
            matches!(error, ArchiveError::Backend(TransferError::Exists(_))),
            "{entries:?}: {error:?}"
        );
        fixture.assert_no_output();
    }
}

/// Extracting into an existing folder takes the names too, and a lone top
/// folder with a backslash in its name is lifted as it is. Every address
/// this makes comes back unchanged when it is normalised, as Undo and the
/// tabs do, so the backslash never turns into a folder separator.
///
/// parity: ARC-012, ARC-014, ARC-025
#[test]
fn a_backslash_stays_one_name_when_moving_in_and_lifting() {
    let fixture = tar_fixture(&["f|top\\..\\x:y/a\\b.txt|text"]);
    let is_canonical = |folder: &ExtractedFolder| {
        let path = gio::prelude::FileExt::path(&gio::File::for_uri(&folder.uri)).expect("a path");
        let uri = normalise(&folder.uri).expect("a location");
        gio::prelude::FileExt::path(&gio::File::for_uri(&uri)) == Some(path)
    };

    let private = private_extraction_name().expect("random");
    let unpacked = fixture
        .extract_with(&mut fixture.extractor().into_existing_folder(), &private)
        .expect("extracts");
    assert!(is_canonical(&unpacked));
    assert_eq!(
        tree(&fixture.destination.join(&private)),
        ["/top\\..\\x:y/a\\b.txt"]
    );
    fs::remove_dir_all(fixture.destination.join(&private)).expect("cleared");

    let lifted = lift_single_folder(fixture.extract("Unpacked").expect("extracts"));

    assert_eq!(lifted.name, "top\\..\\x:y");
    assert!(is_canonical(&lifted), "{}", lifted.uri);
    assert_eq!(tree(&fixture.destination), ["/top\\..\\x:y/a\\b.txt"]);
}

/// Into a folder that already exists, the later of two names that differ
/// only in case or composition gets a number on a Linux disk too: a folder
/// the items are merged into may ignore case or be a share, where the
/// second would be taken for the first. Every other Linux name stays.
///
/// parity: ARC-012, ARC-015
#[test]
fn twins_are_numbered_in_an_existing_folder_on_a_linux_disk() {
    let fixture = tar_fixture(&[
        "f|sub/Tide:1.txt|x",
        "f|sub/tide:1.txt|x",
        "f|sub/Docs/a|x",
        "f|sub/docs/b|x",
        "f|sub/A\\b.|x",
        "f|sub/a\\b.|x",
        "f|CON|x",
    ]);
    let private = private_extraction_name().expect("random");

    let extracted = fixture
        .extract_with(&mut fixture.extractor().into_existing_folder(), &private)
        .expect("extracts");

    let renamed: Vec<(&str, &str)> = extracted
        .renamed
        .iter()
        .map(|item| (item.name.as_str(), item.new_name()))
        .collect();
    assert_eq!(
        renamed,
        [
            ("sub/tide:1.txt", "tide:1 (2).txt"),
            ("sub/docs", "docs (2)"),
            ("sub/a\\b.", "a_b (2)."),
        ]
    );
    let mut found = tree(&fixture.destination.join(&private));
    found.sort();
    assert_eq!(
        found,
        [
            "/CON",
            "/sub/A\\b.",
            "/sub/Docs/a",
            "/sub/Tide:1.txt",
            "/sub/a_b (2).",
            "/sub/docs (2)/b",
            "/sub/tide:1 (2).txt",
        ]
    );
}

/// What the check before the choice of a destination accepts, no
/// destination refuses for a name afterwards: names at the length limit,
/// device names, endings and every character, each with a twin.
///
/// parity: ARC-008, ARC-014, ARC-015
#[test]
fn no_name_the_check_accepts_is_refused_later() {
    // `start`, then as many of `unit` as fit in 255 bytes before `end`.
    let long = |start: &str, unit: &str, end: &str| {
        let count = (255 - start.len() - end.len()) / unit.len();
        format!("{start}{}{end}", unit.repeat(count))
    };
    let mut names: Vec<String> = [
        "...",
        " ",
        ". .",
        "con",
        "con.",
        "nul .txt",
        "a\\b",
        "\\",
        ":",
        "::",
        "a.b.",
        ".x:",
        "*?\"<>",
        "\u{85}",
        "\u{202e}x",
        "ß",
        "z:",
    ]
    .map(str::to_owned)
    .to_vec();
    for start in ["", "con.", "."] {
        for unit in ["x", "é", "😀", ":", "\\", ".", " ", "?"] {
            for end in ["", ".", " ", ".txt", ":", "\\"] {
                names.push(long(start, unit, end));
            }
        }
    }
    // The same names in capitals: a twin of each that has letters.
    let capitals: Vec<String> = names.iter().map(|name| name.to_uppercase()).collect();
    names.extend(capitals);
    names.sort();
    names.dedup();
    let entries: Vec<String> = names.iter().map(|name| format!("f|one/{name}|x")).collect();
    let fixture = tar_fixture(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    fixture
        .extractor()
        .inspect(&fixture.archive_uri(), &fixture.cancel)
        .expect("the check passes");

    let mut destinations = other_destinations();
    destinations.push(("Linux".to_owned(), Box::new(OnFilesystem(Some("btrfs")))));
    for (destination, provider) in destinations {
        let mut extractor = extractor_into(&fixture, Boxed(provider)).into_existing_folder();
        let extracted = fixture
            .extract_with(&mut extractor, "Unpacked")
            .unwrap_or_else(|error| panic!("{destination}: {error:?}"));
        assert_eq!(extracted.summary.file_count, entries.len(), "{destination}");
        let folder = fixture.destination.join("Unpacked");
        assert_eq!(tree(&folder).len(), entries.len(), "{destination}");
        fs::remove_dir_all(folder).expect("cleared");
    }
}

/// A ZIP's link target written with backslashes is left out and named on a
/// Linux disk as everywhere, rather than extracted as a link to nothing.
/// Its other Linux characters are kept, and so is a backslash in a TAR's
/// target.
///
/// parity: ARC-016
#[test]
fn a_zips_link_target_with_a_backslash_is_left_out() {
    let link = |name: &str, target: &str| {
        TestMember::with_unix_mode(name, file_type::SYMLINK | 0o777, target.as_bytes())
    };
    let fixture = ExtractionFixture::new();
    fixture.write_zip(&[
        TestMember::file("dir/a:b.txt", b"text"),
        link("sub/up", "..\\dir\\a:b.txt"),
        link("windows", "C:\\Windows"),
        link("colon", "dir/a:b.txt"),
    ]);

    let extracted = fixture.extract("Unpacked").expect("the rest extracts");

    assert_eq!(
        extracted.left_out,
        [
            left_out("sub/up", LeftOutMemberReason::UnsafeLink),
            left_out("windows", LeftOutMemberReason::UnsafeLink),
        ]
    );
    let kept = fixture.destination.join("Unpacked/colon");
    assert_eq!(fs::read_to_string(kept).expect("a link"), "text");
    let tar = tar_fixture(&["f|a\\b|text", "l|kept|a\\b"]);
    assert_eq!(tar.extract("Unpacked").expect("extracts").left_out, []);
}

/// A lone top folder is lifted although a link in it has a target only
/// Linux can store: the target stays inside that folder.
///
/// parity: ARC-016, ARC-025
#[test]
fn a_folder_with_a_linux_link_target_is_lifted() {
    let fixture = tar_fixture(&["f|top/plan:a|text", "l|top/lock|plan:a"]);

    let lifted = lift_single_folder(fixture.extract("Unpacked").expect("extracts"));

    assert_eq!(lifted.name, "top");
    assert_eq!(tree(&fixture.destination), ["/top/lock", "/top/plan:a"]);
}

/// The archive browser shows a link only when every destination keeps it,
/// whatever this computer's disk could store.
///
/// parity: ARC-004, ARC-016
#[test]
fn the_browser_hides_a_link_only_linux_can_store() {
    let fixture = tar_fixture(&["f|a.txt|text", "l|plain|a.txt", "l|lock|127.0.0.1:+1234"]);
    let previews = tempfile::tempdir().expect("a folder");
    let browser = ArchiveBrowser::new(opener(), previews.path().to_owned());

    let listing = browser
        .list(&fixture.archive_uri(), "", &fixture.cancel)
        .expect("lists");

    let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["a.txt", "plain"]);
    assert_eq!(listing.hidden_unsafe_count, 1);
}

/// Items copied out of an archive wait in the user's cache, and may be
/// pasted on a stick or a share: they keep the strict rules although the
/// cache is on a Linux disk.
///
/// parity: ARC-014, ARC-026
#[test]
fn copies_out_of_an_archive_keep_the_strict_names() {
    let fixture = ExtractionFixture::new();
    fixture.write_zip(&[TestMember::file("docs/plan:a.txt", b"plan")]);
    let selection = ["docs/".to_owned()];

    let error = fixture
        .extract_with(&mut fixture.extractor().with_selection(&selection), "copy")
        .unwrap_err();

    assert_eq!(error, ArchiveError::PathUnsafeForShares);
    fixture.assert_no_output();
    fixture.extract("all").expect("Extract all takes the name");
    assert_eq!(tree(&fixture.destination), ["/all/docs/plan:a.txt"]);
}
