// SPDX-License-Identifier: AGPL-3.0-only
//! `Photo.JPG` and `photo.jpg` on a phone, which takes the two for one and
//! replaces the first without saying so (OPS-026, OPS-008, XFER-002): the
//! check for name conflicts, the answers and the single operations through
//! the production GIO adapter, on a simulated phone.

mod ops_support;
#[allow(
    dead_code,
    unused_imports,
    clippy::duplicate_mod,
    reason = "these tests use the simulated phone only, not the other transfer doubles; both load `common/uri.rs`"
)]
mod transfer_support;

use std::sync::Arc;

use ox_core::archive::{
    lift_single_folder, ArchiveError, CompressionRequest, ExtractedFolder, ExtractionRequest,
    ExtractionSummary, GioArchiveOpener, GioExtractionOutput, ZipCompressor, ZipExtractor,
};
use ox_core::location::ItemKind;
use ox_core::ops::{
    create_folder_path, create_from_template, create_item, create_numbered_document, create_numbered_folder,
    removed_by_undo, rename_bulk, rename_item, reverse, reverse_deleting, run_resolved_transfer,
    run_transfer, scan_name_conflicts, BuiltinTemplate, BulkRename, ConflictScan, NameConflict, NewDocument,
    NewFromTemplate, OperationContext, OpsError, PlannedKind, Resolution, TemplateId, TransferRequest,
    UndoRecord,
};
use ox_core::transfer::{Cancellation, ConflictPolicy, Node, TransferMode};

use ops_support::block_on;
use transfer_support::mtp_device::{DeviceCall, FakeDevice};

/// A phone with a file for each of `paths`, which are escaped.
fn phone(paths: &[&str]) -> Arc<FakeDevice> {
    let phone = FakeDevice::android();
    for path in paths {
        phone.add_file(path);
    }
    phone
}

/// The check of moving `items` into `folder`.
fn scan(phone: &FakeDevice, items: &[&str], folder: &str) -> ConflictScan {
    let uris: Vec<String> = items.iter().map(|item| phone.uri(item)).collect();
    block_on(scan_name_conflicts(
        TransferMode::Move,
        &uris,
        &phone.uri(folder),
        &Cancellation::new(),
    ))
    .expect("a plan")
}

/// `files` as [`FakeDevice::files`] lists them.
fn expected(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut files: Vec<_> = files
        .iter()
        .map(|(now, before)| ((*now).to_owned(), (*before).to_owned()))
        .collect();
    files.sort();
    files
}

/// Each of `paths` still where it was added.
fn unchanged(paths: &[&str]) -> Vec<(String, String)> {
    expected(&paths.iter().map(|path| (*path, *path)).collect::<Vec<_>>())
}

/// The extractor the app uses.
fn extractor() -> ZipExtractor {
    let factory = Arc::new(|uri: &str| Ok(Box::new(ox_core::gio_node::GioNode::new(uri)) as Box<dyn Node>));
    ZipExtractor::new(Arc::new(GioArchiveOpener), factory, Arc::new(GioExtractionOutput))
}

/// `Unpacked` on `phone` as an extraction reports it.
fn unpacked(phone: &FakeDevice) -> ExtractedFolder {
    ExtractedFolder {
        uri: phone.uri("Unpacked"),
        name: "Unpacked".into(),
        archive_uri: phone.uri("Unpacked.zip"),
        destination_uri: phone.uri(""),
        summary: ExtractionSummary::default(),
    }
}

/// The refusal that names `name`.
fn taken(name: &str) -> OpsError {
    OpsError::Exists(format!(
        "An item named “{name}” already exists. Nothing was overwritten."
    ))
}

/// The question comes with the name the phone's item has, also inside a
/// folder that is merged into one spelled differently, and each answer does
/// what it says.
///
/// parity: OPS-026, OPS-027, OPS-028
#[test]
fn an_item_spelled_differently_is_asked_about_by_its_own_name() {
    const OLD: [&str; 3] = ["Album/Photo.JPG", "Album/Trip/A.jpg", "Album/Trip/kept.jpg"];
    const NEW: [&str; 4] = ["In/photo.jpg", "In/free.jpg", "In/trip/a.jpg", "In/trip/b.jpg"];
    let all = [&OLD[..], &NEW[..]].concat();
    for answer in [Resolution::Skip, Resolution::Replace] {
        let phone = phone(&all);

        let scan = scan(&phone, &["In/photo.jpg", "In/free.jpg", "In/trip"], "Album");

        let names: Vec<String> = scan.conflicts.iter().map(NameConflict::name).collect();
        assert_eq!(names, ["Photo.JPG", "A.jpg"]);
        assert_eq!(scan.merged_folders, [phone.uri("In/trip")]);
        assert!(
            scan.items
                .iter()
                .any(|item| item.kind == PlannedKind::Free
                    && item.destination_folder == phone.uri("Album/Trip"))
        );
        assert_eq!(phone.files(), unchanged(&all));

        let context = OperationContext::default();
        let outcome =
            block_on(run_resolved_transfer(&scan, &[answer; 2], &context, |_| {})).expect("an outcome");

        assert!(outcome.result.errors.is_empty(), "{:?}", outcome.result);
        let arrived = [
            ("Album/free.jpg", "In/free.jpg"),
            ("Album/Trip/b.jpg", "In/trip/b.jpg"),
            ("Album/Trip/kept.jpg", "Album/Trip/kept.jpg"),
        ];
        let answered = if answer == Resolution::Skip {
            // One listing answers for the check and the run.
            assert_eq!(phone.listings("Album"), 1);
            assert_eq!(phone.listings("Album/Trip"), 1);
            [OLD[0], OLD[1], NEW[0], NEW[2]].map(|path| (path, path)).to_vec()
        } else {
            [("Album/photo.jpg", NEW[0]), ("Album/Trip/a.jpg", NEW[2])].to_vec()
        };
        assert_eq!(phone.files(), expected(&[&arrived[..], &answered].concat()));
        let merged = phone.uri("Album/Trip");
        assert!(outcome.created.contains(&merged), "{:?}", outcome.created);
    }
}

/// A number that is taken in another spelling is passed over. The phone
/// cannot rename a file it moves, so it stays, as with the same spelling.
///
/// parity: OPS-028
#[test]
fn keeping_both_never_takes_a_number_spelled_differently() {
    let paths = ["Album/PHOTO.jpg", "Album/PHOTO%20(2).jpg", "In/photo.jpg"];
    let phone = phone(&paths);
    let scan = scan(&phone, &["In/photo.jpg"], "Album");
    let context = OperationContext::default();
    let run = run_resolved_transfer(&scan, &[Resolution::KeepBoth], &context, |_| {});
    let outcome = block_on(run).expect("an outcome");
    assert_eq!(outcome.result.errors.len(), 1, "{:?}", outcome.result);
    assert!(
        outcome.result.errors[0].contains("rename it"),
        "{:?}",
        outcome.result
    );
    assert_eq!(phone.files(), unchanged(&paths));
}

/// A folder below a merged one is merged into the one that is there too,
/// which a phone finds by its exact spelling only.
///
/// parity: XFER-002, XFER-009
#[test]
fn a_merge_goes_into_the_folders_as_they_are_spelled() {
    let phone = phone(&["Album/Trip/Day/kept.jpg", "In/trip/day/new.jpg"]);
    let request = TransferRequest {
        mode: TransferMode::Move,
        uris: vec![phone.uri("In/trip")],
        destination_folder: Some(phone.uri("Album")),
        policy: ConflictPolicy::Replace,
    };
    let outcome = block_on(run_transfer(&request, &OperationContext::default(), |_| {})).expect("a move");
    let now = [
        ("Album/Trip/Day/kept.jpg", "Album/Trip/Day/kept.jpg"),
        ("Album/Trip/Day/new.jpg", "In/trip/day/new.jpg"),
    ];
    assert_eq!(phone.files(), expected(&now), "{:?}", outcome.result);
}

/// An Undo lists each folder once: its check and its move share it.
///
/// parity: XFER-002, OPS-042
#[test]
fn an_undo_lists_a_folder_once() {
    let phone = phone(&["Album/a.jpg", "In/b.jpg"]);
    let record = UndoRecord::Move {
        items: vec![ox_core::ops::MovedItem {
            original_uri: phone.uri("Album/b.jpg"),
            moved_uri: phone.uri("In/b.jpg"),
        }],
    };
    let undone = block_on(reverse(&record, &OperationContext::default(), |_| {})).expect("an undo");
    assert!(undone.result.errors.is_empty(), "{:?}", undone.result);
    assert_eq!(
        phone.files(),
        expected(&[("Album/a.jpg", "Album/a.jpg"), ("Album/b.jpg", "In/b.jpg")])
    );
    assert_eq!(phone.listings("Album"), 1);
}

/// An item that takes the old name while the user answers or before an
/// Undo is not replaced either.
///
/// parity: OPS-041, OPS-042
#[test]
fn undo_leaves_an_item_whose_name_is_taken_in_another_spelling() {
    let phone = phone(&["Album/Photo.JPG", "In/photo.jpg"]);
    let record = UndoRecord::Move {
        items: vec![ox_core::ops::MovedItem {
            original_uri: phone.uri("Album/photo.jpg"),
            moved_uri: phone.uri("In/photo.jpg"),
        }],
    };
    let undone = block_on(reverse(&record, &OperationContext::default(), |_| {})).expect("an undo");
    assert_eq!(
        phone.files(),
        unchanged(&["Album/Photo.JPG", "In/photo.jpg"]),
        "{undone:?}"
    );
    let told = undone.result.errors.concat();
    assert!(told.contains("Undo left it in “In”"), "{undone:?}");
}

/// parity: OPS-007, OPS-008
#[test]
fn creating_refuses_a_name_spelled_differently_and_asks_the_phone_for_nothing() {
    let phone = phone(&["Notes.txt", "New%20Text%20Document.txt", "New%20Folder/a"]);
    let folder = phone.uri("");
    let context = OperationContext::default;
    let create = |name, kind| block_on(create_item(&folder, name, kind, &context()));

    assert_eq!(create("notes.txt", ItemKind::File), Err(taken("Notes.txt")));
    assert_eq!(create("NOTES.TXT", ItemKind::Folder), Err(taken("Notes.txt")));
    let nested = block_on(create_folder_path(&folder, &["new folder", "x"], &context()));
    assert_eq!(nested, Err(taken("New Folder")));
    // A number that is free is tried: this phone takes no new files.
    let document = block_on(create_numbered_document(
        &folder,
        "new text document",
        NewDocument::TextDocument,
        &context(),
    ));
    assert!(matches!(
        document,
        Err(OpsError::NotSupported(_) | OpsError::Failed(_))
    ));
    let letter = NewFromTemplate {
        folder_uri: folder.clone(),
        name: "notes.txt".into(),
        template: TemplateId::Builtin(BuiltinTemplate::Text),
        templates_folder: "/fictional/Templates".into(),
    };
    let letter = block_on(create_from_template(&letter, &context()));
    assert_eq!(letter, Err(taken("Notes.txt")));
    assert_eq!(phone.calls(), [], "nothing was tried");

    let numbered = block_on(create_numbered_folder(&folder, "new folder", &context())).expect("a folder");
    assert_eq!(numbered.uri, phone.uri("new%20folder%20(2)"));
    assert_eq!(phone.calls(), [DeviceCall::MakeFolder(numbered.uri)]);
}

/// Another item's name is refused; a new spelling of the item's own is not.
///
/// parity: OPS-008, OPS-014
#[test]
fn renaming_refuses_a_name_spelled_differently_but_not_the_items_own() {
    let paths = ["Notes.txt", "a.txt", "b.txt", "c.txt"];
    let phone = phone(&paths);
    let context = OperationContext::default();
    let renamed = block_on(rename_item(&phone.uri("a.txt"), "notes.txt", &context));
    assert_eq!(renamed, Err(taken("Notes.txt")));
    assert_eq!(phone.calls(), []);

    let own = block_on(rename_item(&phone.uri("Notes.txt"), "NOTES.txt", &context));
    assert_eq!(own.expect("a new spelling").uri, phone.uri("NOTES.txt"));

    // `a.txt` takes a name first, which `b.txt` then does not take again.
    let rename = |name: &str, new_name: &str| BulkRename {
        uri: phone.uri(name),
        name: name.to_owned(),
        new_name: new_name.to_owned(),
    };
    let listed = phone.listings("");
    let renames = [
        rename("a.txt", "x.txt"),
        rename("b.txt", "X.txt"),
        rename("c.txt", "y.txt"),
    ];
    let outcome = block_on(rename_bulk(&renames, &OperationContext::default())).expect("an outcome");
    assert_eq!(outcome.result.done.len(), 2, "{:?}", outcome.result);
    assert_eq!(outcome.result.errors.len(), 1, "{:?}", outcome.result);
    assert!(
        outcome.result.errors[0].contains("“x.txt”"),
        "{:?}",
        outcome.result
    );
    assert_eq!(phone.listings("") - listed, 1, "listed once for all");
    let now = expected(&[
        ("NOTES.txt", "Notes.txt"),
        ("x.txt", "a.txt"),
        ("b.txt", "b.txt"),
        ("y.txt", "c.txt"),
    ]);
    assert_eq!(phone.files(), now);

    // Undo finds the first name taken by an item that came since.
    phone.add_file("A.TXT");
    let undone = block_on(reverse(
        &outcome.undo.expect("an undo"),
        &OperationContext::default(),
        |_| {},
    ));
    assert_eq!(undone.expect("an undo").result.errors.len(), 1);
    assert!(phone.files().contains(&("A.TXT".into(), "A.TXT".into())));
    assert!(phone.files().contains(&("x.txt".into(), "a.txt".into())));
}

/// The first item leaves the name that the second asks for, but only for
/// another spelling of it.
///
/// parity: OPS-008, OPS-014
#[test]
fn a_name_given_up_for_another_spelling_is_still_taken() {
    let phone = phone(&["a.txt", "b.txt"]);
    let rename = |name: &str, new_name: &str| BulkRename {
        uri: phone.uri(name),
        name: name.to_owned(),
        new_name: new_name.to_owned(),
    };
    let renames = [rename("a.txt", "A.txt"), rename("b.txt", "a.txt")];
    let outcome = block_on(rename_bulk(&renames, &OperationContext::default())).expect("an outcome");
    assert_eq!(outcome.result.errors.len(), 1, "{:?}", outcome.result);
    let now = expected(&[("A.txt", "a.txt"), ("b.txt", "b.txt")]);
    assert_eq!(phone.files(), now, "{:?}", outcome.result);
}

/// parity: ARC-012, ARC-023, ARC-025
#[test]
fn archives_never_take_the_place_of_an_item_spelled_differently() {
    let temp = tempfile::tempdir().expect("a folder");
    std::fs::write(temp.path().join("a.txt"), "a").expect("a file");
    let local = |name: &str| ops_support::file_uri(&temp.path().join(name));
    let phone = phone(&["Backup.zip", "Photos/kept.jpg", "Unpacked/photos/new.jpg"]);

    let request = CompressionRequest {
        uris: vec![local("a.txt")],
        destination_uri: phone.uri(""),
        archive_name: "backup.zip".into(),
    };
    let compressed = ZipCompressor::new().compress(&request, &Cancellation::new());
    assert_eq!(compressed, Err(ArchiveError::ArchiveExists));

    let request = CompressionRequest {
        uris: vec![local("a.txt")],
        destination_uri: local(""),
        archive_name: "a.zip".into(),
    };
    ZipCompressor::new()
        .compress(&request, &Cancellation::new())
        .expect("an archive");
    let request = ExtractionRequest {
        archive_uri: local("a.zip"),
        destination_uri: phone.uri(""),
        folder_name: "photos".into(),
    };
    let extracted = extractor().extract(&request, &Cancellation::new());
    assert_eq!(extracted, Err(ArchiveError::DestinationExists));
    assert_eq!(phone.calls(), []);

    // A lone folder is not lifted out of its archive's folder either.
    let extracted = unpacked(&phone);
    assert_eq!(lift_single_folder(extracted.clone()), extracted);
    let tried = |call: &DeviceCall| matches!(call, DeviceCall::Move { to, .. } if to.ends_with("/photos"));
    assert!(!phone.calls().iter().any(tried), "{:?}", phone.calls());
    assert_eq!(
        phone.files(),
        unchanged(&["Backup.zip", "Photos/kept.jpg", "Unpacked/photos/new.jpg"])
    );
}

/// Extract here on an FTP server, where `photos` is taken: the extracted
/// folder gets a number, so its Undo leaves the folder that was there.
///
/// parity: ARC-025, OPS-030
#[test]
fn undoing_an_extraction_leaves_the_folder_that_had_its_name() {
    let temp = tempfile::tempdir().expect("a folder");
    std::fs::create_dir_all(temp.path().join("photos/summer")).expect("a folder");
    let local = |name: &str| ops_support::file_uri(&temp.path().join(name));
    let request = CompressionRequest {
        uris: vec![local("photos")],
        destination_uri: local(""),
        archive_name: "holiday.zip".into(),
    };
    ZipCompressor::new()
        .compress(&request, &Cancellation::new())
        .expect("an archive");
    let server = FakeDevice::ftp();
    server.add_file("photos/old.jpg");
    let request = ExtractionRequest {
        archive_uri: local("holiday.zip"),
        destination_uri: server.uri(""),
        folder_name: "holiday".into(),
    };

    let extracted = extractor()
        .extract(&request, &Cancellation::new())
        .expect("a folder");
    let lifted = lift_single_folder(extracted);

    assert_eq!(lifted.uri, server.uri("photos%20(2)"));
    let now = ["photos", "photos%20(2)", "photos%20(2)/summer", "photos/old.jpg"];
    assert_eq!(server.items(), now);

    let record = UndoRecord::Copy {
        copies: vec![lifted.uri],
    };
    let deleted = removed_by_undo(&record);
    let undone = block_on(reverse_deleting(
        &record,
        &deleted,
        &OperationContext::default(),
        |_| {},
    ));

    let undone = undone.expect("an undo");
    assert!(undone.result.errors.is_empty(), "{:?}", undone.result);
    assert_eq!(server.items(), ["photos", "photos/old.jpg"]);
}

/// Nothing says which names are free where the folder cannot be listed, so
/// the lone folder stays in the one named after the archive.
///
/// parity: ARC-025
#[test]
fn a_folder_that_cannot_be_listed_gets_no_lifted_folder() {
    let phone = phone(&["Photos/kept.jpg", "Unpacked/photos/new.jpg"]);
    phone.refuse_next_listing("");
    let extracted = unpacked(&phone);
    assert_eq!(lift_single_folder(extracted.clone()), extracted);
    let tried = |call: &DeviceCall| matches!(call, DeviceCall::Move { to, .. } if to.ends_with("/photos"));
    assert!(!phone.calls().iter().any(tried), "{:?}", phone.calls());
}

/// A listing that fails stops the check: with no question about an item,
/// it would be skipped without a word.
///
/// parity: OPS-026, OPS-027
#[test]
fn a_check_stops_where_the_folder_cannot_be_listed() {
    let phone = phone(&["Album/Photo.JPG", "In/photo.jpg"]);
    phone.refuse_next_listing("Album");
    let scan = block_on(scan_name_conflicts(
        TransferMode::Move,
        &[phone.uri("In/photo.jpg")],
        &phone.uri("Album"),
        &Cancellation::new(),
    ));
    assert!(matches!(scan, Err(OpsError::Failed(_))), "{scan:?}");
}

/// Undo takes no name for free in a folder that cannot be listed.
///
/// parity: OPS-041, OPS-042
#[test]
fn undo_leaves_an_item_whose_folder_cannot_be_listed() {
    let server = FakeDevice::ftp();
    server.add_file("Album/a.jpg");
    server.add_file("In/photo%20(2).jpg");
    server.refuse_next_listing("Album");
    let record = UndoRecord::Move {
        items: vec![ox_core::ops::MovedItem {
            original_uri: server.uri("Album/photo.jpg"),
            moved_uri: server.uri("In/photo%20(2).jpg"),
        }],
    };
    let undone = block_on(reverse(&record, &OperationContext::default(), |_| {})).expect("an undo");
    assert_eq!(undone.result.errors.len(), 1, "{:?}", undone.result);
    assert_eq!(server.calls(), []);
}
