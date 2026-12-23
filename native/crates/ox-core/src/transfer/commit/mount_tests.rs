// SPDX-License-Identifier: AGPL-3.0-only
//! An item is never replaced by itself: one folder can have several
//! addresses that no comparison of paths tells, and removing the "source"
//! of a move would then delete the only copy. The tests mount in a user
//! and mount namespace of their own.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use crate::gio_node::GioNode;
use crate::location::file_uri;
use crate::test_support::{in_private_mount_namespace, temporary_folder, BindMount};
use crate::transfer::{
    are_hard_links, Cancellation, ConflictPolicy, Node, NodeInfo, NodeKind, Operation, TransferEngine,
    TransferError, TransferResult,
};

/// The name of a test here, for its mount namespace.
macro_rules! in_namespace {
    ($test:literal) => {
        in_private_mount_namespace(concat!(module_path!(), "::", $test))
    };
}

/// The folder `name` in `root`.
fn folder(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    fs::create_dir_all(&path).expect("the folder is created");
    path
}

/// Copies or moves `item` into `into` with `policy`, as the app does.
fn run(moves: bool, item: &Path, into: &Path, policy: ConflictPolicy) -> TransferResult {
    let into = file_uri(into);
    let destination_folder = into.as_str();
    let operation = if moves {
        Operation::Move {
            destination_folder,
            policy,
        }
    } else {
        Operation::Copy {
            destination_folder,
            policy,
        }
    };
    TransferEngine::new(Arc::new(|uri: &str| Ok(Box::new(GioNode::new(uri)) as _)))
        .with_move_by_copying_question(|_| true)
        .run(operation, &[file_uri(item)], &Cancellation::new())
        .expect("the run starts")
}

/// The error every refused item ends with.
const REFUSAL: &str = "An item cannot replace itself.";

/// A file or folder moved onto itself through a bind mount or a symbolic
/// link of its folder is where it goes already, and stays.
///
/// parity: XFER-009, XFER-012, OPS-028
#[test]
fn an_item_moved_onto_itself_under_another_address_stays() {
    if !in_namespace!("an_item_moved_onto_itself_under_another_address_stays") {
        return;
    }
    let root = temporary_folder();
    let real = folder(root.path(), "real");
    let bind = folder(root.path(), "bind");
    let _mounted = BindMount::new(&real, &bind);
    let link = root.path().join("link");
    std::os::unix::fs::symlink(&real, &link).expect("the link is made");
    fs::write(real.join("plan.txt"), "the only copy").expect("the file is written");
    // Two names of one file: its number of names alone proves nothing.
    fs::hard_link(real.join("plan.txt"), root.path().join("other.txt")).expect("a second name");
    fs::write(folder(&real, "Trip").join("map.txt"), "the only map").expect("the file is written");
    folder(&real, "Empty");

    for (from, into) in [(&bind, &real), (&real, &bind), (&link, &real), (&real, &link)] {
        for name in ["plan.txt", "Trip", "Empty"] {
            for policy in [
                ConflictPolicy::Replace,
                ConflictPolicy::KeepBoth,
                ConflictPolicy::Skip,
            ] {
                let moved = run(true, &from.join(name), into, policy);
                assert!(moved.done.is_empty(), "{from:?} {name} {policy:?}: {moved:?}");
                assert_eq!(moved.skipped.len(), 1, "{from:?} {name} {policy:?}: {moved:?}");
            }
            let copied = run(false, &from.join(name), into, ConflictPolicy::Replace);
            assert!(copied.errors[0].ends_with(REFUSAL), "{copied:?}");
        }
    }

    assert_eq!(
        fs::read(real.join("plan.txt")).expect("still there"),
        b"the only copy"
    );
    assert_eq!(
        fs::read(real.join("Trip/map.txt")).expect("still there"),
        b"the only map"
    );
    assert_eq!(
        fs::read_dir(&real).expect("the folder").count(),
        3,
        "nothing else is left"
    );
}

/// A folder that meets itself below the destination, where it is mounted
/// a second time, is refused whole: a merge would delete everything in it.
///
/// parity: XFER-009, OPS-028
#[test]
fn a_folder_is_never_merged_into_itself() {
    if !in_namespace!("a_folder_is_never_merged_into_itself") {
        return;
    }
    let root = temporary_folder();
    // Where a folder has several links, as most file systems count them.
    let _tmpfs = BindMount::with(["-t", "tmpfs", "tmpfs"], root.path()).expect("a tmpfs");
    let trip = folder(root.path(), "real/Trip");
    fs::write(trip.join("map.txt"), "the only map").expect("the file is written");
    let empty = folder(root.path(), "real/Empty");
    let shown_empty = folder(root.path(), "source/Empty");
    let _empty = BindMount::new(&empty, &shown_empty);
    let outer = folder(root.path(), "source/All");
    fs::create_dir(outer.join("Trip")).expect("the mount point is created");
    let _mounted = BindMount::new(&trip, &outer.join("Trip"));
    let real = folder(root.path(), "into/All");
    let _shown_there = BindMount::new(&folder(root.path(), "real"), &real);

    for item in [shown_empty, outer.join("Trip"), outer] {
        let into = if item.ends_with("All") {
            root.path().join("into")
        } else {
            real.clone()
        };
        let result = run(true, &item, &into, ConflictPolicy::Replace);

        assert!(result.done.is_empty(), "{result:?}");
        assert!(result.errors[0].ends_with(REFUSAL), "{result:?}");
        assert_eq!(
            fs::read(trip.join("map.txt")).expect("still there"),
            b"the only map"
        );
        assert!(empty.is_dir());
    }
}

/// What the commit makes of `source` and `destination`.
fn judged(source: &Path, destination: &Path) -> Result<bool, TransferError> {
    let [source, destination] = [source, destination].map(|path| GioNode::new(&file_uri(path)));
    let info = |node: &GioNode| node.info(None).expect("it is there");
    are_hard_links(&source, &info(&source), &destination, &info(&destination))
}

/// Only a name that is certainly another one of the file is taken for a
/// hard link, whose deletion leaves the file.
///
/// parity: XFER-009, OPS-028
#[test]
fn one_entry_of_a_folder_is_never_taken_for_two_names() {
    if !in_namespace!("one_entry_of_a_folder_is_never_taken_for_two_names") {
        return;
    }
    let refused = Err(TransferError::failed(REFUSAL));
    let root = temporary_folder();
    let real = folder(root.path(), "real");
    let bind = folder(root.path(), "bind");
    let _mounted = BindMount::new(&real, &bind);
    fs::write(real.join("a.txt"), "one file").expect("the file is written");
    assert_eq!(judged(&bind.join("a.txt"), &real.join("a.txt")), refused);
    fs::hard_link(real.join("a.txt"), real.join("b.txt")).expect("a second name");
    fs::hard_link(real.join("a.txt"), root.path().join("a.txt")).expect("a third name");

    assert_eq!(judged(&bind.join("a.txt"), &real.join("a.txt")), refused);
    assert_eq!(judged(&real.join("a.txt"), &real.join("b.txt")), Ok(true));
    assert_eq!(judged(&bind.join("a.txt"), &real.join("b.txt")), Ok(true));
    assert_eq!(judged(&root.path().join("a.txt"), &real.join("a.txt")), Ok(true));
    fs::write(real.join("c.txt"), "one file").expect("the file is written");
    assert_eq!(judged(&real.join("a.txt"), &real.join("c.txt")), Ok(false));

    // The same two names, were the item a folder: it can have only one.
    let [first, second] = ["a.txt", "b.txt"].map(|name| GioNode::new(&file_uri(&real.join(name))));
    let folder_info = NodeInfo {
        kind: NodeKind::Directory,
        ..first.info(None).expect("it is there")
    };
    assert_eq!(
        are_hard_links(&first, &folder_info, &second, &folder_info),
        refused
    );

    // A file mounted on a name in another folder has one name of its own.
    let shown = folder(root.path(), "shown").join("c.txt");
    fs::write(&shown, "").expect("the mount point is created");
    let file = BindMount::new(&real.join("c.txt"), &shown);
    assert_eq!(judged(&real.join("c.txt"), &shown), refused);
    drop(file);
    // Several names elsewhere do not make the mount one of them.
    let _file = BindMount::new(&real.join("a.txt"), &shown);
    assert_eq!(judged(&real.join("a.txt"), &shown), refused);
    assert_eq!(judged(&shown, &real.join("a.txt")), refused);

    // A folder that ignores case, where the kernel has them for tmpfs.
    let mount = folder(root.path(), "folding");
    let Some(_mounted) = BindMount::with(["-t", "tmpfs", "-o", "casefold", "tmpfs"], &mount) else {
        eprintln!("no folder that ignores case here");
        return;
    };
    let folding = folder(&mount, "Papers");
    let set = Command::new("chattr").arg("+F").arg(&folding).status();
    assert!(set.is_ok_and(|status| status.success()), "chattr +F");
    fs::write(folding.join("Plan.txt"), "the only copy").expect("the file is written");
    let result = judged(&folding.join("Plan.txt"), &folding.join("plan.txt"));
    fs::hard_link(folding.join("Plan.txt"), folding.join("other.txt")).expect("a second name");
    let with_two_names = judged(&folding.join("Plan.txt"), &folding.join("plan.txt"));
    let two_names = judged(&folding.join("Plan.txt"), &folding.join("other.txt"));

    assert_eq!(result, refused);
    assert_eq!(with_two_names, refused);
    assert_eq!(two_names, Ok(true));
}
