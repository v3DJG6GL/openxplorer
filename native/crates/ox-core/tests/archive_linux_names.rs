// SPDX-License-Identifier: AGPL-3.0-only
//! Archives made on Linux hold names Windows and shares cannot store: a
//! backslash, a colon, a dot or space at the end, a device name, names
//! that differ only in case. On a folder known to be on one of Linux's
//! own file systems they extract unchanged (ARC-014, ARC-015, ARC-016);
//! anywhere else, and where the file system is unknown, they refuse the
//! archive as before. Nothing else is relaxed: no name leaves the
//! extracted folder and nothing is replaced or merged.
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
    lift_single_folder, private_extraction_name, ArchiveError, ExtractedFolder, ExtractionOutput,
    LeftOutMember, LeftOutMemberReason, OutputFile, ZipExtractor,
};
use ox_core::location::normalise;
use ox_core::transfer::{Cancellation, FilesystemInfo, Node, TransferError};

use archive_support::{left_out, write_tar, ExtractionFixture, LocalFileOutput, TestMember};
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

/// The same names still refuse the archive with nothing written on every
/// other destination: Windows' file systems, also through FUSE, shares
/// and network mounts, and a file system whose type is unknown, cannot be
/// read or is not reported at all. The link is left out there.
///
/// parity: ARC-014, ARC-016
#[test]
fn every_other_destination_still_refuses_linux_names() {
    let others = [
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
    let expect_refusal = |fixture: &ExtractionFixture, provider: Box<dyn Provider>, name: &str| {
        let error = fixture
            .extract_with(&mut extractor_into(fixture, Boxed(provider)), "Unpacked")
            .expect_err(name);
        assert!(
            matches!(
                error,
                ArchiveError::UnsafeMemberPath
                    | ArchiveError::PathUnsafeForShares
                    | ArchiveError::ReservedDeviceName
            ),
            "{name}: {error:?}"
        );
        fixture.assert_no_output();
    };
    for name in LINUX_NAMES {
        let fixture = tar_fixture(&[&format!("f|{name}|text")]);
        for kind in others {
            expect_refusal(&fixture, Box::new(OnFilesystem(kind)), name);
        }
        expect_refusal(&fixture, Box::new(Unreported), name);
        expect_refusal(&fixture, Box::new(Share), name);
    }
    let fixture = tar_fixture(&["f|a.txt|a", "l|lock|127.0.0.1:+1234"]);
    for kind in others {
        let name = format!("On {kind:?}");
        let extracted = fixture
            .extract_with(&mut extractor_into(&fixture, OnFilesystem(kind)), &name)
            .expect("the rest extracts");
        assert_eq!(
            extracted.left_out,
            [left_out("lock", LeftOutMemberReason::UnsafeLink)]
        );
    }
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
