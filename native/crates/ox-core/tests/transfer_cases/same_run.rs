// SPDX-License-Identifier: AGPL-3.0-only
//! Replace never takes away an item the same run just put there, whatever
//! address it is met under, and nothing else is refused. `case_twins` has
//! the names a destination takes for the same.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ox_core::transfer::{Cancellation, ConflictPolicy, NodeInfo, TransferError};

use crate::transfer_support::{
    device::Device,
    local::{LocalNode, Provider},
    *,
};

const REFUSED: &str = "An item named “plan.txt” already exists. Nothing was overwritten.";

/// The item `name` in the source folder `from`, holding `text`.
fn source(fixture: &Fixture, from: &str, name: &str, text: &str) -> PathBuf {
    let path = fixture.source_folder.join(from).join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write(&path, text);
    path
}

/// However the first item arrives, moved or copied, onto a free name or
/// over an older file, it is known under another address of the folder: a
/// symbolic link to it. So neither a file nor a folder merged into it
/// takes the first item away. Through GIO, as the app asks who an item is.
///
/// parity: XFER-009
#[test]
fn an_arrival_is_known_under_another_address_of_its_folder() {
    let (skip, replace) = (ConflictPolicy::Skip, ConflictPolicy::Replace);
    for (policy, over) in [(skip, false), (replace, false), (replace, true)] {
        for (moves, merges) in [(true, true), (true, false), (false, true), (false, false)] {
            let fixture = Fixture::new();
            let one = source(&fixture, "one", "plan.txt", "one");
            let two = source(&fixture, "two/Docs", "plan.txt", "two");
            let docs = fixture.destination_folder.join("Docs");
            fs::create_dir(&docs).unwrap();
            if over {
                write(&docs.join("plan.txt"), "old");
            }
            let alias = fixture.root.join("alias");
            symlink(&fixture.destination_folder, &alias).unwrap();
            let mut engine = gio_engine();

            let first = if moves {
                Request::MoveInto(&docs, policy)
            } else {
                Request::CopyInto(&docs, policy)
            };
            let done = fixture.run(&mut engine, &[&one], first);
            assert_eq!(done.done.len(), 1, "{done:?}");
            let below = alias.join("Docs");
            let (item, folder) = if merges {
                (two.parent().unwrap(), &alias)
            } else {
                (two.as_path(), &below)
            };
            let result = fixture.run(&mut engine, &[item], Request::MoveInto(folder, replace));

            let case = format!("{policy:?}, moves {moves}, over {over}, merges {merges}: {result:?}");
            assert_eq!(result.errors.len(), 1, "{case}");
            assert!(result.errors[0].ends_with(REFUSED), "{case}");
            assert_eq!(read(&docs.join("plan.txt")), "one", "{case}");
            assert_eq!(read(&two), "two", "{case}");
        }
    }
}

/// The first item is another name of the very file it meets (a hard link),
/// so only its own name goes. The file there is then the only one left of
/// it, and the second item does not replace it.
///
/// parity: XFER-009
#[test]
fn a_hard_link_that_arrived_is_not_replaced() {
    let fixture = Fixture::new();
    let one = source(&fixture, "one", "plan.txt", "one");
    let two = source(&fixture, "two", "plan.txt", "two");
    let there = fixture.destination_folder.join("plan.txt");
    fs::hard_link(&one, &there).unwrap();

    let result = fixture.run(
        &mut fixture.engine(local::local()),
        &[&one, &two],
        Request::Move(ConflictPolicy::Replace),
    );

    assert_eq!(result.errors, [format!("plan.txt: {REFUSED}")]);
    assert_eq!(read(&there), "one");
    assert_eq!(read(&two), "two");
}

/// An older file at the destination that is a hard link of an item that
/// just arrived is another item, with a name of its own: it is replaced.
///
/// parity: XFER-009
#[test]
fn an_older_hard_link_of_an_arrival_is_replaced() {
    for request in [
        Request::Move(ConflictPolicy::Replace),
        Request::Copy(ConflictPolicy::Replace),
    ] {
        let fixture = Fixture::new();
        let items = ["a.txt", "b.txt"].map(|name| source(&fixture, "", name, name));
        write(&fixture.destination_folder.join("a.txt"), "old");
        fs::hard_link(&items[0], fixture.destination_folder.join("b.txt")).unwrap();

        let result = fixture.run(
            &mut fixture.engine(local::local()),
            &[&items[0], &items[1]],
            request,
        );

        assert_eq!(result.done.len(), 2, "{result:?}");
        assert_eq!(read(&fixture.destination_folder.join("b.txt")), "b.txt");
    }
}

/// `p.txt` and `P.txt` where case counts, into a folder opened through a
/// link: they are two items there.
///
/// parity: XFER-009
#[test]
fn twins_in_a_linked_folder_where_case_counts_are_both_replaced() {
    let fixture = Fixture::new();
    let items = ["p.txt", "P.txt"].map(|name| {
        write(&fixture.destination_folder.join(name), "old");
        source(&fixture, "", name, name)
    });
    let alias = fixture.root.join("alias");
    symlink(&fixture.destination_folder, &alias).unwrap();

    let result = fixture.run(
        &mut gio_engine(),
        &[&items[0], &items[1]],
        Request::MoveInto(&alias, ConflictPolicy::Replace),
    );

    assert_eq!(result.done.len(), 2, "{result:?}");
    for name in ["p.txt", "P.txt"] {
        assert_eq!(read(&fixture.destination_folder.join(name)), name);
    }
}

/// An arrival another program removed meanwhile is in nobody's way.
///
/// parity: XFER-009
#[test]
fn an_arrival_that_is_gone_refuses_nothing() {
    let fixture = Fixture::new();
    let one = source(&fixture, "one", "plan.txt", "one");
    let two = source(&fixture, "two", "plan.txt", "two");
    let mut engine = fixture.engine(local::local());
    let there = fixture.destination_folder.join("plan.txt");

    fixture.run(&mut engine, &[&one], Request::Copy(ConflictPolicy::Replace));
    fs::remove_file(&there).unwrap();
    let result = fixture.run(&mut engine, &[&two], Request::Copy(ConflictPolicy::Replace));

    assert_eq!(result.done.len(), 1, "{result:?}");
    assert_eq!(read(&there), "two");
}

/// A drive with a short name for each long one, as FAT has them, on which
/// `PLANFO~1.TXT` is `Plan for May.txt`.
struct ShortNames;

const SHORT: &str = "PLANFO~1.TXT";
const LONG: &str = "Plan for May.txt";

impl ShortNames {
    fn long(node: &LocalNode, path: &Path) -> LocalNode {
        let in_destination = path
            .parent()
            .is_some_and(|folder| folder.ends_with("destination"));
        if in_destination && path.ends_with(SHORT) {
            node.at(path.with_file_name(LONG))
        } else {
            node.at(path)
        }
    }
}

impl Provider for ShortNames {
    fn exists(&self, node: &LocalNode, _cancel: Option<&Cancellation>) -> bool {
        Self::long(node, node.local_path()).local_exists()
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        Self::long(node, node.local_path()).local_info(cancel)
    }

    fn replace_native(
        &self,
        node: &LocalNode,
        target: &dyn ox_core::transfer::Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        node.local_replace_native(&Self::long(node, &local::local_path_of(target)), cancel)
    }
}

/// A name that is not listed, as it is the short form of one that is, is no
/// hard link: it says the arrival again.
///
/// parity: XFER-009
#[test]
fn an_arrival_is_known_under_its_short_name() {
    let fixture = Fixture::new();
    let items = [LONG, SHORT].map(|name| source(&fixture, "", name, name));
    write(&fixture.destination_folder.join(LONG), "old");

    let result = fixture.run(
        &mut fixture.engine(Arc::new(ShortNames)),
        &[&items[0], &items[1]],
        Request::Move(ConflictPolicy::Replace),
    );

    assert_eq!(result.errors.len(), 1, "{result:?}");
    assert_eq!(read(&fixture.destination_folder.join(LONG)), LONG);
    assert_eq!(read(&items[1]), SHORT);
}

/// A phone that says who no item is, and fails to delete the first backup.
struct KeepsBackup {
    device: Device,
    failed: AtomicBool,
}

impl Provider for KeepsBackup {
    fn base(&self) -> Option<&dyn Provider> {
        Some(&self.device)
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        let info = self.device.info(node, cancel)?;
        Ok(NodeInfo {
            identity: None,
            ..info
        })
    }

    fn delete(&self, node: &LocalNode) -> Result<(), TransferError> {
        if is_backup(node) && !self.failed.swap(true, Ordering::SeqCst) {
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        self.device.delete(node)
    }
}

/// On a phone the new file is installed, but the old file's backup cannot
/// be removed, which is reported. The new file is there all the same, so
/// the next item of that name does not replace it.
///
/// parity: XFER-009, XFER-010
#[test]
fn an_arrival_whose_backup_stays_is_not_replaced() {
    let fixture = Fixture::with_destination("phone");
    let items = ["one", "two"].map(|folder| {
        let path = fixture.destination_folder.join(folder).join("plan.txt");
        fs::create_dir(path.parent().unwrap()).unwrap();
        write(&path, folder);
        path
    });
    write(&fixture.destination_folder.join("plan.txt"), "old");
    let phone = KeepsBackup {
        device: Device::default(),
        failed: AtomicBool::default(),
    };

    let result = fixture.run(
        &mut fixture.engine(Arc::new(phone)),
        &[&items[0], &items[1]],
        Request::Move(ConflictPolicy::Replace),
    );

    assert_eq!(result.recovery.len(), 1, "{result:?}");
    assert_eq!(result.errors.len(), 2, "{result:?}");
    assert!(result.errors[1].ends_with(REFUSED), "{result:?}");
    assert_eq!(read(&fixture.destination_folder.join("plan.txt")), "one");
    assert_eq!(read(&items[1]), "two");
}
