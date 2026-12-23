// SPDX-License-Identifier: AGPL-3.0-only
//! Symbolic links in ZIP archives (ARC-016), as GitHub's "Download ZIP" of
//! a repository holds them: the link's Unix mode says it is a link and
//! its data is its target. A relative link that stays inside the
//! extracted folder is extracted as a link, as a TAR's is; an absolute or
//! escaping link, an encrypted one and one whose target is too long or
//! not text are left out and named, and the rest is extracted. A path
//! through a link still refuses the archive. Links are created after
//! every file and folder, whatever the archive's order. Every archive is
//! built here from fictional names.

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
    lift_same_named_folder, lift_single_folder, private_extraction_name, ArchiveBrowser, ArchiveError,
    ExtractionLimits, ExtractionOutput, ExtractionRequest, LeftOutMember, LeftOutMemberReason, OutputFile,
};
use ox_core::transfer::{Cancellation, Node, TransferError};

use archive_support::{
    file_type, file_uri, gio_factory, left_out, opener, Compression, ExtractionFixture, LocalFileOutput,
    TestMember,
};
use transfer_support::local::{LocalNode, OnFilesystem};

/// A link member `name` to `target`, stored as `git archive` and Info-ZIP
/// store one.
fn link(name: &str, target: &str) -> TestMember {
    TestMember::with_unix_mode(name, file_type::SYMLINK | 0o777, target.as_bytes())
}

/// A fixture whose archive holds `members`.
fn fixture_with(members: &[TestMember]) -> ExtractionFixture {
    let fixture = ExtractionFixture::new();
    fixture.write_zip(members);
    fixture
}

/// True when `path` is a symbolic link.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// A library and its relative `libx.so -> libx.so.1` link extract as a
/// file and a link to it, stored or deflated.
///
/// parity: ARC-016
#[test]
fn a_relative_link_inside_the_folder_extracts_as_a_link() {
    for compression in [Compression::Stored, Compression::Deflated] {
        let fixture = fixture_with(&[
            TestMember::file("libx.so.1", b"library"),
            link("libx.so", "libx.so.1").compressed_with(compression),
        ]);

        let extracted = fixture.extract("Links").expect("the ZIP extracts");

        let link = fixture.destination.join("Links/libx.so");
        assert!(is_link(&link), "{compression:?}");
        assert_eq!(fs::read_link(&link).expect("a link"), Path::new("libx.so.1"));
        assert_eq!(fs::read(&link).expect("it leads to the file"), b"library");
        assert_eq!(
            (extracted.summary.file_count, extracted.summary.link_count),
            (2, 1),
            "the link counts as an item"
        );
        assert_eq!(extracted.left_out, Vec::<LeftOutMember>::new());
    }
}

/// Links that climb out of their own folder but stay inside the extracted
/// folder, links to folders and targets through `.` extract too.
///
/// parity: ARC-016
#[test]
fn links_that_stay_inside_through_parent_folders_extract() {
    let fixture = fixture_with(&[
        TestMember::folder("lib/"),
        TestMember::file("lib/libx.so.1", b"library"),
        TestMember::folder("bin/"),
        link("bin/tool", "../lib/libx.so.1"),
        link("docs", "lib"),
        link("alias", "./lib/libx.so.1"),
    ]);

    let extracted = fixture.extract("Unpacked").expect("the ZIP extracts");

    let root = fixture.destination.join("Unpacked");
    assert_eq!(fs::read(root.join("bin/tool")).expect("followed"), b"library");
    assert_eq!(
        fs::read_link(root.join("docs")).expect("a link"),
        Path::new("lib")
    );
    assert_eq!(
        fs::read(root.join("docs/libx.so.1")).expect("followed"),
        b"library"
    );
    assert_eq!(fs::read(root.join("alias")).expect("followed"), b"library");
    assert_eq!(extracted.summary.link_count, 3);
}

/// A link that leaves the extracted folder, by `..` or an absolute path,
/// is left out as unsafe; an encrypted link, one longer than 4,096 bytes
/// and one that is not text are left out unread or as unreadable. Each is
/// named, nothing asks for a password, and everything else is extracted.
///
/// parity: ARC-016
#[test]
fn unsafe_and_unreadable_links_are_left_out_and_named() {
    let too_long = "a/".repeat(2049);
    let fixture = fixture_with(&[
        TestMember::file("icons/editor.svg", b"<svg/>"),
        link("icons/outside", "../../outside"),
        link("icons/passwd", "/etc/passwd"),
        link("icons/locked", "editor.svg").encrypted_with("tidewater"),
        link("icons/long", &too_long),
        TestMember::with_unix_mode("icons/binary", file_type::SYMLINK | 0o777, b"\xff\xfeeditor"),
        link("icons/kept", "editor.svg"),
    ]);

    let extracted = fixture.extract("Unpacked").expect("the rest extracts");

    let icons = fixture.destination.join("Unpacked/icons");
    assert_eq!(fs::read(icons.join("kept")).expect("the safe link"), b"<svg/>");
    for name in ["outside", "passwd", "locked", "long", "binary"] {
        assert!(fs::symlink_metadata(icons.join(name)).is_err(), "{name}");
    }
    assert_eq!(
        extracted.left_out,
        [
            left_out("icons/outside", LeftOutMemberReason::UnsafeLink),
            left_out("icons/passwd", LeftOutMemberReason::UnsafeLink),
            left_out("icons/locked", LeftOutMemberReason::UnreadableLink),
            left_out("icons/long", LeftOutMemberReason::UnreadableLink),
            left_out("icons/binary", LeftOutMemberReason::UnreadableLink),
        ]
    );
    assert_eq!(
        (
            extracted.summary.file_count,
            extracted.summary.link_count,
            extracted.summary.left_out
        ),
        (2, 1, 5)
    );
}

/// The check counts what it can know without reading a member: the
/// encrypted and the long link are left out; the others are read only
/// when extracting.
///
/// A target that names a place by a name no member could have, which a
/// share or Windows would read as another place or not at all (`...`, a
/// trailing space or dot, a stream after a colon, a device name), or that
/// holds a character hidden from view or reordering the text (U+0085,
/// U+2028, a bidirectional override), is left out as unsafe. The folder is
/// on a FAT stick: a Linux disk takes the names (`archive_linux_names.rs`).
///
/// parity: ARC-014, ARC-016
#[test]
fn a_target_with_a_name_no_member_could_have_is_left_out() {
    let targets = [
        "...",
        ".. /etc",
        "notes.txt ",
        "notes.txt.",
        "notes.txt:hidden",
        "CON",
        "sub/aux.txt",
        "notes\u{85}.txt",
        "notes\u{2028}.txt",
        "\u{202e}txt.exe",
    ];
    let mut members = vec![TestMember::file("notes.txt", b"notes")];
    let names: Vec<String> = (0..targets.len()).map(|index| format!("link{index}")).collect();
    for (name, target) in names.iter().zip(targets) {
        members.push(link(name, target));
    }
    members.push(link("kept", "notes.txt"));
    let fixture = fixture_with(&members);
    let stick = LocalNode::factory(Arc::new(OnFilesystem(Some("msdos"))));
    let mut extractor = fixture.extractor_with(stick, Arc::new(LocalFileOutput::owner_only()));

    let extracted = fixture
        .extract_with(&mut extractor, "Unpacked")
        .expect("the rest extracts");

    let expected: Vec<LeftOutMember> = names
        .iter()
        .map(|name| left_out(name, LeftOutMemberReason::UnsafeLink))
        .collect();
    assert_eq!(extracted.left_out, expected);
    let unpacked = fixture.destination.join("Unpacked");
    assert_eq!(fs::read(unpacked.join("kept")).expect("the safe link"), b"notes");
    for name in &names {
        assert!(fs::symlink_metadata(unpacked.join(name)).is_err(), "{name}");
    }
}

/// A target whose name joins or separates letters with U+200C or U+200D,
/// as Persian names and emoji sequences do, is an ordinary name: the
/// link extracts.
///
/// parity: ARC-016
#[test]
fn a_target_with_a_joiner_in_its_name_extracts_as_a_link() {
    let persian = "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}.txt";
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}.png";
    let fixture = fixture_with(&[
        TestMember::file(persian, b"notes"),
        TestMember::file(family, b"picture"),
        link("notes", persian),
        link("picture", family),
    ]);

    let extracted = fixture.extract("Unpacked").expect("the ZIP extracts");

    assert_eq!(extracted.left_out, Vec::<LeftOutMember>::new());
    let unpacked = fixture.destination.join("Unpacked");
    assert_eq!(
        fs::read_link(unpacked.join("notes")).expect("a link"),
        Path::new(persian)
    );
    assert_eq!(
        fs::read(unpacked.join("notes")).expect("it leads to the file"),
        b"notes"
    );
    assert_eq!(
        fs::read(unpacked.join("picture")).expect("it leads to the file"),
        b"picture"
    );
}

/// A link stored with a folder's ending (`Shared/`) is no folder to make
/// and no name a link could take: it is left out and named, and the rest
/// extracts.
///
/// parity: ARC-016
#[test]
fn a_link_named_like_a_folder_is_left_out() {
    let fixture = fixture_with(&[
        TestMember::file("Project/plan.txt", b"plan"),
        link("Project/Shared/", "plan.txt"),
    ]);

    let extracted = fixture.extract("Unpacked").expect("the rest extracts");

    assert_eq!(
        extracted.left_out,
        [left_out("Project/Shared", LeftOutMemberReason::UnreadableLink)]
    );
    let project = fixture.destination.join("Unpacked/Project");
    assert_eq!(fs::read(project.join("plan.txt")).expect("the file"), b"plan");
    assert!(fs::symlink_metadata(project.join("Shared")).is_err());
}

/// Left-out members count towards the archive's total size and are held
/// to the per-member limits as extracted ones are (ARC-017): a link or a
/// special file that declares more than the limits allow refuses the
/// archive, though it would not be written.
///
/// parity: ARC-016, ARC-017
#[test]
fn left_out_members_count_towards_the_limits() {
    let fixture = fixture_with(&[
        TestMember::file("readme.txt", b"read me"),
        TestMember::with_unix_mode("pipe", file_type::FIFO | 0o600, &[0u8; 4096]),
    ]);
    let request = |limits: ExtractionLimits| {
        fixture
            .extractor()
            .with_limits(limits)
            .inspect(&fixture.archive_uri(), &Cancellation::new())
    };

    let under_total = ExtractionLimits {
        max_total_bytes: 4096,
        ..ExtractionLimits::default()
    };
    assert_eq!(request(under_total).unwrap_err(), ArchiveError::ArchiveTooLarge);
    let under_member = ExtractionLimits {
        max_member_bytes: 4095,
        ..ExtractionLimits::default()
    };
    assert_eq!(request(under_member).unwrap_err(), ArchiveError::MemberTooLarge);
    let enough = ExtractionLimits {
        max_total_bytes: 4096 + 7,
        ..ExtractionLimits::default()
    };
    assert!(request(enough).is_ok());
}

/// parity: ARC-008, ARC-016
#[test]
fn the_check_counts_links_it_leaves_out_unread() {
    let too_long = "a/".repeat(2049);
    let fixture = fixture_with(&[
        TestMember::file("readme.txt", b"read me"),
        link("outside", "../outside"),
        link("locked", "readme.txt").encrypted_with("tidewater"),
        link("long", &too_long),
        TestMember::with_unix_mode("pipe", file_type::FIFO | 0o600, b""),
    ]);

    let summary = fixture
        .extractor()
        .inspect(&fixture.archive_uri(), &Cancellation::new())
        .expect("the check passes");

    assert_eq!(
        (summary.file_count, summary.link_count, summary.left_out),
        (2, 1, 3)
    );
}

/// ARC-017: a link is a member like any other for the ratio limit.
///
/// parity: ARC-016, ARC-017
#[test]
fn the_ratio_limit_applies_to_links() {
    let target = "a".repeat(4000);
    let fixture = fixture_with(&[link("bomb", &target).compressed_with(Compression::Deflated)]);
    let limits = ExtractionLimits {
        max_ratio: 2,
        ..ExtractionLimits::default()
    };

    let refused = fixture
        .extract_with(&mut fixture.extractor().with_limits(limits), "Unpacked")
        .unwrap_err();

    assert_eq!(refused, ArchiveError::MemberTooLarge);
    fixture.assert_no_output();
}

/// Nothing is ever written through a link: a member below a link refuses
/// the archive in either order, even when the link itself would be left
/// out.
///
/// parity: ARC-015, ARC-016
#[test]
fn a_path_through_a_link_still_refuses_the_archive() {
    let cases = [
        vec![
            TestMember::folder("real/"),
            link("alias", "real"),
            TestMember::file("alias/evil.txt", b"x"),
        ],
        vec![TestMember::file("alias/evil.txt", b"x"), link("alias", "real")],
        vec![link("escape", "/tmp"), TestMember::file("escape/evil.txt", b"x")],
    ];
    for members in cases {
        let fixture = fixture_with(&members);

        let refused = fixture.extract("Unpacked").unwrap_err();

        assert_eq!(refused, ArchiveError::AmbiguousPaths, "{members:?}");
        fixture.assert_no_output();
    }
}

/// Links are made after every file and folder: a link listed before its
/// target, or before the folder that holds it, still extracts.
///
/// parity: ARC-016, ARC-019
#[test]
fn links_are_created_last_whatever_the_archive_order() {
    let fixture = fixture_with(&[
        link("current", "v2"),
        link("v2/latest.txt", "notes.txt"),
        link("readme", "v2/notes.txt"),
        TestMember::file("v2/notes.txt", b"notes"),
        TestMember::folder("v2/"),
    ]);

    fixture.extract("Unpacked").expect("the ZIP extracts");

    let root = fixture.destination.join("Unpacked");
    assert!(root.join("v2").is_dir() && !is_link(&root.join("v2")));
    assert_eq!(
        fs::read(root.join("current/latest.txt")).expect("followed"),
        b"notes"
    );
    assert_eq!(fs::read(root.join("readme")).expect("followed"), b"notes");
}

/// Extract all into a folder that already exists goes through a private
/// folder whose items are moved in beside what is there, so every link is
/// left out there and named; into a new folder the same archive keeps it.
///
/// parity: ARC-012, ARC-016
#[test]
fn links_are_left_out_when_extracting_into_an_existing_folder() {
    let fixture = fixture_with(&[TestMember::file("maps/a.txt", b"a"), link("maps/leak", "a.txt")]);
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
        [left_out("maps/leak", LeftOutMemberReason::LinkIntoExistingFolder)]
    );
    let maps = fixture.destination.join(&private).join("maps");
    assert_eq!(fs::read(maps.join("a.txt")).expect("extracted"), b"a");
    assert!(fs::symlink_metadata(maps.join("leak")).is_err());
    let into_new = fixture.extract("Unpacked").expect("into a new folder");
    assert!(is_link(&fixture.destination.join("Unpacked/maps/leak")));
    assert_eq!(into_new.left_out, Vec::<LeftOutMember>::new());
}

/// Writes files as [`LocalFileOutput`] does, on a destination that cannot
/// store links, as some shares cannot.
struct NoLinksOutput(LocalFileOutput);

impl ExtractionOutput for NoLinksOutput {
    fn create(&self, file: &dyn Node, cancel: &Cancellation) -> Result<Box<dyn OutputFile>, TransferError> {
        self.0.create(file, cancel)
    }

    fn create_link(
        &self,
        _link: &dyn Node,
        _target: &str,
        _cancel: &Cancellation,
    ) -> Result<(), TransferError> {
        Err(TransferError::failed("Operation not supported"))
    }
}

/// A destination that cannot store links leaves them out and names them;
/// the files are extracted.
///
/// parity: ARC-016
#[test]
fn a_destination_without_links_leaves_them_out() {
    let fixture = fixture_with(&[
        TestMember::file("libx.so.1", b"library"),
        link("libx.so", "libx.so.1"),
    ]);
    let mut extractor = fixture.extractor_with(
        gio_factory(),
        Arc::new(NoLinksOutput(LocalFileOutput::owner_only())),
    );

    let extracted = fixture
        .extract_with(&mut extractor, "Unpacked")
        .expect("the files extract");

    let root = fixture.destination.join("Unpacked");
    assert_eq!(fs::read(root.join("libx.so.1")).expect("extracted"), b"library");
    assert!(fs::symlink_metadata(root.join("libx.so")).is_err());
    assert_eq!(
        extracted.left_out,
        [left_out("libx.so", LeftOutMemberReason::LinkNotCreated)]
    );
    assert_eq!(
        (extracted.summary.file_count, extracted.summary.link_count),
        (1, 0)
    );
}

/// A GitHub download holds one top folder (`tidewater-icons-main/`) whose
/// links stay inside it: Extract all lifts that folder out, as for any
/// such archive, and its links still lead where they did.
///
/// parity: ARC-016, ARC-025
#[test]
fn a_github_style_top_folder_is_lifted_when_its_links_stay_inside() {
    for lift in [lift_single_folder as fn(_) -> _, lift_same_named_folder] {
        let fixture = fixture_with(&[
            TestMember::folder("tidewater-icons-main/"),
            TestMember::folder("tidewater-icons-main/apps/"),
            TestMember::file("tidewater-icons-main/apps/editor.svg", b"<svg/>"),
            link("tidewater-icons-main/apps/text-editor.svg", "editor.svg"),
            link("tidewater-icons-main/current", "apps"),
        ]);

        let extracted = fixture.extract("tidewater-icons-main").expect("it extracts");
        assert!(!extracted.summary.keeps_outer_folder);
        let output = lift(extracted);

        assert_eq!(output.name, "tidewater-icons-main");
        let root = fixture.destination.join("tidewater-icons-main");
        assert!(!root.join("tidewater-icons-main").exists(), "lifted");
        assert_eq!(
            fs::read(root.join("apps/text-editor.svg")).expect("followed"),
            b"<svg/>"
        );
        assert_eq!(
            fs::read(root.join("current/editor.svg")).expect("followed"),
            b"<svg/>"
        );
    }
}

/// A link that climbs out of the top folder stays inside the new folder,
/// but would lead out beside it if the top folder were lifted: that
/// archive stays nested.
///
/// parity: ARC-016, ARC-025
#[test]
fn a_top_folder_is_not_lifted_when_a_link_would_leave_it() {
    let fixture = fixture_with(&[
        TestMember::file("tidewater-icons-main/apps/editor.svg", b"<svg/>"),
        link("tidewater-icons-main/shared", "../shared"),
    ]);
    fs::create_dir(fixture.destination.join("shared")).expect("a folder beside the output");

    let extracted = fixture.extract("tidewater-icons-main").expect("it extracts");
    assert!(extracted.summary.keeps_outer_folder);
    let output = lift_same_named_folder(extracted);

    assert_eq!(output.name, "tidewater-icons-main");
    let nested = fixture
        .destination
        .join("tidewater-icons-main/tidewater-icons-main");
    assert!(is_link(&nested.join("shared")), "it stays nested");
}

/// The archive browser lists a ZIP's links as files that do not open,
/// without reading their targets.
///
/// parity: ARC-004, ARC-016
#[test]
fn the_browser_lists_links_that_extracting_may_keep() {
    let temporary = tempfile::tempdir().expect("a temporary folder");
    let archive = temporary.path().join("tidewater-icons-main.zip");
    fs::write(
        &archive,
        archive_support::zip_bytes(&[
            TestMember::file("tidewater-icons-main/apps/editor.svg", b"<svg/>"),
            link("tidewater-icons-main/apps/text-editor.svg", "editor.svg"),
            link("tidewater-icons-main/apps/folder/", "editor.svg"),
        ]),
    )
    .expect("written");
    let browser = ArchiveBrowser::new(opener(), temporary.path().join("previews"));

    let listing = browser
        .list(
            &file_uri(&archive),
            "tidewater-icons-main/apps/",
            &Cancellation::new(),
        )
        .expect("lists");

    let names: Vec<&str> = listing.entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["editor.svg", "text-editor.svg"]);
    assert!(listing.entries[0].can_open);
    assert!(!listing.entries[1].can_open, "a link does not open as a copy");
    assert_eq!(listing.hidden_unsafe_count, 1, "a link named like a folder");
}
