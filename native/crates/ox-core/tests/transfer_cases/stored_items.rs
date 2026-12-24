// SPDX-License-Identifier: AGPL-3.0-only
//! `README.txt` is at a destination that finds only the exact spelling, and
//! `readme.txt` arrives: it is taken for the same name and never replaced
//! unasked, a server that keeps both gets both, and it costs one listing.

use ox_core::transfer::Operation;

use super::*;

/// What was at the destination before holds this.
const OLD: &str = "old";

/// Skip leaves the item, Keep both puts the new one beside it, and Replace
/// puts it in its place under the name that was there. A server that keeps
/// both names gets both, whatever the answer.
///
/// parity: XFER-002, XFER-006, XFER-008, XFER-009, OPS-026
#[test]
fn an_item_spelled_differently_is_treated_as_one_of_the_same_name() {
    for kind in KINDS.into_iter().chain([Kind::AgreeingServer]) {
        for case in cases(kind) {
            for (policy, now) in [
                (ConflictPolicy::Skip, vec![("README.txt", OLD)]),
                (
                    ConflictPolicy::KeepBoth,
                    vec![("README.txt", OLD), ("readme - Copy.txt", "readme.txt")],
                ),
                (ConflictPolicy::Replace, vec![("README.txt", "readme.txt")]),
            ] {
                let mut setup = case.setup(none());
                write(&setup.fixture.destination_folder.join("README.txt"), OLD);
                let items = setup.selected(&["readme.txt"]);

                let result = setup.run(&items, case.request(policy));

                let context = format!("{case:?}, {policy:?}: {result:?}");
                assert!(result.errors.is_empty(), "{context}");
                if kind == Kind::LinuxServer {
                    let made = setup.destination.requests("create_directory");
                    let trials = made.iter().filter(|path| path.ends_with("README.txt")).count();
                    assert_eq!(trials, 1, "tried once: {context}");
                    let both = [("README.txt", OLD), ("readme.txt", "readme.txt")];
                    assert_eq!(setup.arrived(), expected(&both), "{context}");
                    continue;
                }
                assert_eq!(setup.arrived(), expected(&now), "{context}");
                let skips = policy == ConflictPolicy::Skip;
                assert_eq!(result.skipped.len(), usize::from(skips), "{context}");
                assert_eq!(items[0].exists(), skips || !case.moves, "{context}");
                if policy == ConflictPolicy::Replace {
                    let place = file_uri(&setup.fixture.destination_folder.join("README.txt"));
                    assert_eq!(result.landed[0].destination, place, "{context}");
                    assert_eq!(result.overwritten, [place], "{context}");
                }
                assert!(setup.destination.ghosts().is_empty(), "{context}");
            }
        }
    }
}

/// A folder that replaces, and so is merged into, one spelled differently
/// meets the items in it and in its folders the same way.
///
/// parity: XFER-002, XFER-009
#[test]
fn a_merged_folder_meets_the_items_spelled_differently_in_it() {
    for kind in KINDS {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            for path in ["NOTES/Plan.txt", "NOTES/Sub/A.txt", "NOTES/Sub/kept.txt"] {
                create(&setup.fixture.destination_folder, path);
            }
            let notes = setup.notes(&["plan.txt", "sub/a.txt", "sub/new.txt"]);

            let result = setup.run(&[notes], case.request(ConflictPolicy::Replace));

            let context = format!("{case:?}: {result:?}");
            assert!(result.errors.is_empty(), "{context}");
            let merged = [
                ("NOTES/Plan.txt", "plan.txt"),
                ("NOTES/Sub/A.txt", "sub/a.txt"),
                ("NOTES/Sub/kept.txt", "NOTES/Sub/kept.txt"),
                ("NOTES/Sub/new.txt", "sub/new.txt"),
            ];
            let beside = [
                ("NOTES/Plan.txt", "NOTES/Plan.txt"),
                ("NOTES/Sub/A.txt", "NOTES/Sub/A.txt"),
                ("NOTES/Sub/kept.txt", "NOTES/Sub/kept.txt"),
                ("notes/plan.txt", "plan.txt"),
                ("notes/sub/a.txt", "sub/a.txt"),
                ("notes/sub/new.txt", "sub/new.txt"),
            ];
            // A phone moves a file into place under the name it has.
            let moved = [
                ("NOTES/plan.txt", "plan.txt"),
                ("NOTES/Sub/a.txt", "sub/a.txt"),
                ("NOTES/Sub/kept.txt", "NOTES/Sub/kept.txt"),
                ("NOTES/Sub/new.txt", "sub/new.txt"),
            ];
            let now = match kind {
                Kind::LinuxServer => &beside[..],
                Kind::Phone => &moved[..],
                _ => &merged[..],
            };
            assert_eq!(setup.arrived(), expected(now), "{context}");
        }
    }
}

/// parity: XFER-009
#[test]
fn a_file_never_replaces_a_folder_spelled_differently() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            create(&setup.fixture.destination_folder, "Notes/kept.txt");
            write(&setup.fixture.source_folder.join("notes"), "file");
            let items = [setup.fixture.source_folder.join("notes")];

            let result = setup.run(&items, case.request(ConflictPolicy::Replace));

            assert_eq!(result.errors.len(), 1, "{case:?}: {result:?}");
            assert_eq!(
                setup.arrived(),
                expected(&[("Notes/kept.txt", "Notes/kept.txt")]),
                "{case:?}"
            );
            assert!(items[0].exists(), "{case:?}");
        }
    }
}

/// parity: OPS-028
#[test]
fn a_new_name_that_is_taken_in_another_spelling_is_refused() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let folder = setup.fixture.destination_folder.clone();
            write(&folder.join("README.txt"), OLD);
            let item = setup.selected(&["a.txt"]).remove(0);
            let result = setup
                .engine
                .run_renamed(
                    case.mode(),
                    &file_uri(&folder),
                    &file_uri(&item),
                    "readme.txt".as_ref(),
                    &Cancellation::new(),
                )
                .unwrap();
            assert_eq!(result.errors.len(), 1, "{case:?}: {result:?}");
            assert_eq!(setup.arrived(), expected(&[("README.txt", OLD)]), "{case:?}");
            assert_eq!(read(&item), "a.txt", "{case:?}");
        }
    }
}

/// A phone's own files too, whose name a move cannot change on the way.
///
/// parity: XFER-010, XFER-024
#[test]
fn a_file_moved_within_a_phone_replaces_one_spelled_differently() {
    for policy in [ConflictPolicy::Skip, ConflictPolicy::Replace] {
        let fixture = Fixture::new();
        let root = &fixture.destination_folder;
        for (path, text) in [("Camera/photo.jpg", "new"), ("Album/Photo.JPG", OLD)] {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            write(&root.join(path), text);
        }
        let phone = Arc::new(Overwriting::new(root, Kind::Phone, false, none()));
        let mut engine = fixture.engine(Arc::clone(&phone) as Arc<dyn Provider>);

        let item = root.join("Camera/photo.jpg");
        let request = Request::MoveInto(&root.join("Album"), policy);
        let result = fixture.run(&mut engine, &[&item], request);

        let now = if policy == ConflictPolicy::Skip {
            [("Album/Photo.JPG", OLD), ("Camera/photo.jpg", "new")].to_vec()
        } else {
            [("Album/photo.jpg", "new")].to_vec()
        };
        assert_eq!(files_in(root), expected(&now), "{result:?}");
        assert!(result.errors.is_empty(), "{result:?}");
        let landed: Vec<_> = result.landed.iter().map(|item| &item.destination).collect();
        let place = file_uri(&root.join("Album/photo.jpg"));
        assert_eq!(landed.len(), usize::from(policy == ConflictPolicy::Replace));
        assert!(landed.iter().all(|landed| **landed == place), "{result:?}");
        assert!(phone.ghosts().is_empty(), "{policy:?}");
    }
}

/// The phone moves the old file aside and then refuses the new one: the old
/// one gets its own name back.
///
/// parity: XFER-010
#[test]
fn a_file_put_back_has_its_own_spelling() {
    let fixture = Fixture::new();
    let root = &fixture.destination_folder;
    for (path, text) in [("Camera/photo.jpg", "new"), ("Album/Photo.JPG", OLD)] {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        write(&root.join(path), text);
    }
    let refuses: Trouble = Box::new(|request, path| {
        let is_it = request == "move_native" && path.ends_with("Album/photo.jpg");
        is_it.then(|| TransferError::failed("General error"))
    });
    let phone = Arc::new(Overwriting::new(root, Kind::Phone, false, refuses));
    let mut engine = fixture.engine(phone as Arc<dyn Provider>);

    let item = root.join("Camera/photo.jpg");
    let request = Request::MoveInto(&root.join("Album"), ConflictPolicy::Replace);
    let result = fixture.run(&mut engine, &[&item], request);

    assert_eq!(result.errors.len(), 1, "{result:?}");
    let before = [("Album/Photo.JPG", OLD), ("Camera/photo.jpg", "new")];
    assert_eq!(files_in(root), expected(&before), "{result:?}");
}

/// What a folder brought into one spelled differently is known as its own
/// when a file in it is copied again.
///
/// parity: XFER-009
#[test]
fn an_item_replaces_its_own_copy_in_a_folder_spelled_differently() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind).into_iter().filter(|case| !case.moves) {
            let mut setup = case.setup(none());
            create(&setup.fixture.destination_folder, "NOTES/kept.txt");
            let notes = setup.notes(&["a.txt"]);
            let replace = case.request(ConflictPolicy::Replace);
            setup.run(std::slice::from_ref(&notes), replace);
            let item = notes.join("a.txt");
            write(&item, "again");

            let folder = setup.fixture.destination_folder.join("NOTES");
            let request = Request::CopyInto(&folder, ConflictPolicy::Replace);
            let result = setup.fixture.run(&mut setup.engine, &[&item], request);

            assert!(result.errors.is_empty(), "{case:?}: {result:?}");
            assert_eq!(read(&folder.join("a.txt")), "again", "{case:?}");
        }
    }
}

/// One listing of the destination answers for all items and runs, and one
/// of each folder that is merged into.
///
/// parity: XFER-002
#[test]
fn a_destination_is_listed_once() {
    for kind in KINDS {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            create(&setup.fixture.destination_folder, "notes/old");
            let items = setup.selected(&["a", "b", "c"]);
            let notes = setup.notes(&["d"]);
            for item in items.iter().chain([&notes]) {
                let result = setup.run(std::slice::from_ref(item), case.request(ConflictPolicy::Replace));
                assert_eq!(result.done.len(), 1, "{case:?}: {result:?}");
            }

            let listed = setup.destination.requests("children");
            for folder in ["", "notes"] {
                let folder = setup.fixture.destination_folder.join(folder);
                let count = listed.iter().filter(|path| **path == folder).count();
                // Phones confirm a move by listing the folder again.
                let is_once = count == 1 || (kind == Kind::Phone && count > 1);
                assert!(is_once, "{case:?}, {folder:?}: {listed:?}");
            }
        }
    }
}

/// A server is asked once whether case makes a name another, not for each.
///
/// parity: XFER-002
#[test]
fn names_that_differ_only_in_case_are_tried_once() {
    for kind in [Kind::Server, Kind::LinuxServer] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let old = ["A.txt", "B.txt", "C.txt"];
            for name in old {
                write(&setup.fixture.destination_folder.join(name), OLD);
            }
            let items = setup.selected(&["a.txt", "b.txt", "c.txt"]);

            let result = setup.run(&items, case.request(ConflictPolicy::Skip));

            let made = setup.destination.requests("create_directory");
            let trials = made
                .iter()
                .filter(|path| old.iter().any(|name| path.ends_with(name)));
            assert_eq!(trials.count(), 1, "{case:?}: {made:?}");
            let skipped = if kind == Kind::Server { 3 } else { 0 };
            assert_eq!(result.skipped.len(), skipped, "{case:?}: {result:?}");
        }
    }
}

/// The user learns that the folder is listed, and Cancel stops it.
///
/// parity: XFER-002, OPS-021
#[test]
fn the_listing_is_announced_and_can_be_cancelled() {
    for case in cases(Kind::Server) {
        let cancel = Cancellation::new();
        let from = cancel.clone();
        let mut setup = case.setup(Box::new(move |request, path| {
            (request == "children" && path.ends_with("destination")).then(|| {
                from.cancel();
                TransferError::Cancelled
            })
        }));
        setup.fixture.cancel = cancel;
        write(&setup.fixture.destination_folder.join("README.txt"), OLD);
        let labels = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = Arc::clone(&labels);
        setup.engine = setup
            .engine
            .with_progress(move |progress| seen.lock().unwrap().push(progress.label));
        let items = setup.selected(&["readme.txt"]);

        let folder = file_uri(&setup.fixture.destination_folder);
        let operation = Operation::from_request(case.mode(), Some(&folder), ConflictPolicy::Replace);
        let uris = [file_uri(&items[0])];
        let run = setup.engine.run(operation.unwrap(), &uris, &setup.fixture.cancel);

        assert_eq!(run, Err(TransferError::Cancelled));
        assert_eq!(labels.lock().unwrap()[0], "Checking free space…");
        assert_eq!(setup.arrived(), expected(&[("README.txt", OLD)]), "{case:?}");
        assert!(items[0].exists());
    }
}

/// A folder that cannot be listed, or an item in it that does not answer,
/// makes no name free: the item is asked about, and Retry asks again.
///
/// parity: XFER-002, OPS-047
#[test]
fn no_answer_about_the_folder_replaces_nothing() {
    for kind in KINDS {
        for case in cases(kind) {
            for (request, place) in [("children", "destination"), ("info", "destination/README.txt")] {
                for answer in [FailureAnswer::Skip, FailureAnswer::Retry] {
                    // The listing made ahead and the first item's own.
                    let failures = if request == "children" { 2 } else { 1 };
                    let seen = AtomicUsize::new(0);
                    let mut setup = case.setup(Box::new(move |asked, path| {
                        let is_it = asked == request && path.ends_with(place);
                        let fails = is_it && seen.fetch_add(1, Ordering::SeqCst) < failures;
                        fails.then(|| TransferError::failed("Connection timed out"))
                    }));
                    setup.engine = setup.engine.with_failure_question(move |_| answer);
                    write(&setup.fixture.destination_folder.join("README.txt"), OLD);
                    let items = setup.selected(&["readme.txt"]);

                    let result = setup.run(&items, case.request(ConflictPolicy::KeepBoth));

                    let context = format!("{case:?}, {request}, {answer:?}: {result:?}");
                    let arrived = setup.arrived();
                    assert!(arrived.contains(&("README.txt".into(), OLD.into())), "{context}");
                    let is_retry = answer == FailureAnswer::Retry;
                    assert_eq!(arrived.len(), if is_retry { 2 } else { 1 }, "{context}");
                    assert_eq!(result.errors.len(), usize::from(!is_retry), "{context}");
                }
            }
        }
    }
}

/// An item that is gone since the folder was listed has no name any more.
///
/// parity: XFER-002
#[test]
fn an_item_gone_since_the_listing_takes_no_name() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let old = setup.fixture.destination_folder.join("README.txt");
            write(&old, OLD);
            let items = setup.selected(&["a.txt", "readme.txt"]);
            setup.run(&items[..1], case.request(ConflictPolicy::Skip));
            std::fs::remove_file(old).unwrap();

            let result = setup.run(&items[1..], case.request(ConflictPolicy::Skip));

            assert_eq!(
                setup.arrived(),
                expected(&[("a.txt", "a.txt"), ("readme.txt", "readme.txt")]),
                "{case:?}: {result:?}"
            );
        }
    }
}

/// An item that arrived although the answer about it was lost takes its
/// name all the same.
///
/// parity: XFER-002, OPS-047
#[test]
fn an_item_whose_arrival_nobody_told_is_not_replaced() {
    for kind in [Kind::Server, Kind::AgreeingServer, Kind::Phone] {
        for case in cases(kind) {
            for policy in [ConflictPolicy::Skip, ConflictPolicy::KeepBoth] {
                let is_first = AtomicBool::new(true);
                let mut setup = case.setup(Box::new(move |request, path| {
                    let is_it = request == "move_native" && is_first.swap(false, Ordering::SeqCst);
                    is_it.then(|| {
                        write(path, "README.txt");
                        TransferError::failed("Connection reset by peer")
                    })
                }));
                let items = setup.selected(&["README.txt", "readme.txt"]);

                let result = setup.run(&items, case.request(policy));

                let context = format!("{case:?}, {policy:?}: {result:?}");
                let arrived = setup.arrived();
                assert!(
                    arrived.contains(&("README.txt".into(), "README.txt".into())),
                    "{context}: {arrived:?}"
                );
            }
        }
    }
}

/// The first of two items replaces `README.txt` and takes its name. The
/// second does not replace it again, whether it is called `README.txt`
/// itself or something like it, and Retry of one item is no second item.
///
/// parity: XFER-002, XFER-009
#[test]
fn an_item_that_took_the_place_of_another_is_not_replaced() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            for second in ["b/README.txt", "b/Readme.txt"] {
                let mut setup = case.setup(none());
                write(&setup.fixture.destination_folder.join("README.txt"), OLD);
                let mut items = Vec::new();
                for path in ["a/readme.txt", second] {
                    create(&setup.fixture.source_folder, path);
                    items.push(setup.fixture.source_folder.join(path));
                }

                let result = setup.run(&items, case.request(ConflictPolicy::Replace));

                let context = format!("{case:?}, {second}: {result:?}");
                assert_eq!(
                    setup.arrived(),
                    expected(&[("README.txt", "a/readme.txt")]),
                    "{context}"
                );
                assert_eq!(result.errors.len(), 1, "{context}");
                assert!(items[1].exists(), "{context}");
            }

            let attempts = AtomicUsize::new(0);
            let mut setup = case.setup(Box::new(move |request, _| {
                let is_first = request == "copy_file" && attempts.fetch_add(1, Ordering::SeqCst) == 0;
                is_first.then(|| TransferError::failed("Connection timed out"))
            }));
            setup.engine = setup.engine.with_failure_question(|_| FailureAnswer::Retry);
            write(&setup.fixture.destination_folder.join("README.txt"), OLD);
            let items = setup.selected(&["readme.txt"]);
            let result = setup.run(&items, case.request(ConflictPolicy::Replace));
            assert_eq!(
                setup.arrived(),
                expected(&[("README.txt", "readme.txt")]),
                "{case:?}: {result:?}"
            );
        }
    }
}

/// What does not fit is not counted for an item that is skipped.
///
/// parity: XFER-028
#[test]
fn an_item_that_will_be_skipped_needs_no_room() {
    for kind in [Kind::Server, Kind::Phone] {
        let case = cases(kind)[0];
        let mut setup = case.setup(none());
        setup.destination.set_free(4);
        write(&setup.fixture.destination_folder.join("README.txt"), OLD);
        let items = setup.selected(&["readme.txt"]);
        let result = setup.run(&items, case.request(ConflictPolicy::Skip));
        assert_eq!(result.skipped.len(), 1, "{kind:?}: {result:?}");
    }
}
