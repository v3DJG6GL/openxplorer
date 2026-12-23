// SPDX-License-Identifier: AGPL-3.0-only
//! Replace on local files: files are overwritten and folders merged, and
//! the existing item is never lost on the way. Ports the Replace cases of
//! `TransferTests` in `v2.0.0:desktop/tests/test_operations.py`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ox_core::transfer::{
    Cancellation, ConflictPolicy, Node, NodeInfo, NodeKind, TransferEngine, TransferError, MAX_DEPTH,
};

use crate::transfer_support::{
    local::{self, LocalNode, Provider},
    *,
};

/// Ported from `v2.0.0:desktop/tests/test_operations.py::TransferTests::test_replace_move_is_native_and_removes_source`.
///
/// parity: XFER-009, XFER-011
#[test]
fn a_move_with_replace_overwrites_the_existing_file_and_removes_the_source() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("a");
    write(&source, "new");
    write(&fixture.destination_folder.join("a"), "old");
    let mut engine = fixture.engine(local::local());

    let result = fixture.run(&mut engine, &[&source], Request::Move(ConflictPolicy::Replace));

    assert_eq!(result.done, [file_uri(&source)]);
    assert!(!exists_without_following_links(&source));
    assert_eq!(read(&fixture.destination_folder.join("a")), "new");
}

/// Ports `test_replace_merges_directories_and_keeps_destination_only_files`,
/// for copies and moves.
///
/// parity: XFER-009
#[test]
fn replace_merges_folders_and_retains_destination_only_children() {
    for request in [
        Request::Copy(ConflictPolicy::Replace),
        Request::Move(ConflictPolicy::Replace),
    ] {
        let fixture = Fixture::new();
        let source = fixture.source_folder.join("tree");
        let target = fixture.destination_folder.join("tree");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::create_dir_all(target.join("nested")).unwrap();
        write(&source.join("nested/shared.txt"), "new");
        write(&target.join("nested/shared.txt"), "old");
        write(&target.join("keep.txt"), "keep");
        let mut engine = fixture.engine(local::local());

        let result = fixture.run(&mut engine, &[&source], request);

        assert!(result.errors.is_empty(), "{result:?}");
        assert_eq!(result.done, [file_uri(&source)]);
        assert_eq!(read(&target.join("nested/shared.txt")), "new");
        assert_eq!(read(&target.join("keep.txt")), "keep");
        let is_copy = matches!(request, Request::Copy(_));
        assert_eq!(source.exists(), is_copy, "{request:?}");
        fixture.assert_no_staging();
    }
}

/// A backend that cannot overwrite in one step, like `NoDirectReplace` in
/// `v2.0.0:desktop/tests/test_operations.py`.
struct NoDirectReplace;

impl Provider for NoDirectReplace {
    fn replace_native(
        &self,
        _node: &LocalNode,
        _target: &dyn Node,
        _cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        Err(TransferError::ReplaceUnsupported(
            "overwrite flag unsupported".into(),
        ))
    }
}

/// Ported from `v2.0.0:desktop/tests/test_operations.py::TransferTests::test_replace_falls_back_to_reversible_rename_for_remote_backend`.
///
/// parity: XFER-010
#[test]
fn replace_without_direct_overwrite_renames_reversibly_and_leaves_no_backup() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("a");
    write(&source, "new");
    write(&fixture.destination_folder.join("a"), "old");

    let result = fixture.copy(Arc::new(NoDirectReplace), &[&source], ConflictPolicy::Replace);

    assert_eq!(result.done, [file_uri(&source)]);
    assert!(result.errors.is_empty(), "{result:?}");
    assert_eq!(read(&fixture.destination_folder.join("a")), "new");
    assert_eq!(read(&source), "new");
    assert!(fixture.leftovers().is_empty(), "{:?}", fixture.leftovers());
}

/// Ported from `v2.0.0:desktop/tests/test_operations.py::TransferTests::test_replace_type_mismatch_preserves_existing_folder`, in both
/// directions.
///
/// parity: XFER-009
#[test]
fn replacement_type_mismatch_preserves_both_items() {
    for source_kind in [NodeKind::Directory, NodeKind::File] {
        let fixture = Fixture::new();
        let source = fixture.source_folder.join("conflict");
        let destination = fixture.destination_folder.join("conflict");
        let (folder, file) = if source_kind == NodeKind::Directory {
            (&source, &destination)
        } else {
            (&destination, &source)
        };
        fs::create_dir(folder).unwrap();
        write(&folder.join("retained"), "folder content");
        write(file, "file content");
        let mut engine = fixture.engine(local::local());

        let result = fixture.run(&mut engine, &[&source], Request::Copy(ConflictPolicy::Replace));

        assert!(result.done.is_empty());
        assert_eq!(result.errors.len(), 1);
        assert!(result.errors[0].contains("file and folder"));
        assert_eq!(read(&folder.join("retained")), "folder content");
        assert_eq!(read(file), "file content");
        fixture.assert_no_staging();
    }
}

/// A Replace merge deeper than the nesting limit stops before anything is
/// moved, even when no write guard walked the tree first.
#[test]
fn a_deep_move_merge_is_bounded_even_without_a_write_guard() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("tree");
    let destination = fixture.destination_folder.join("tree");
    let mut source_nested = source.clone();
    let mut target_nested = destination.clone();
    for _ in 0..=MAX_DEPTH {
        source_nested.push("d");
        target_nested.push("d");
    }
    fs::create_dir_all(&source_nested).unwrap();
    fs::create_dir_all(&target_nested).unwrap();
    write(&source_nested.join("incoming"), "incoming");
    write(&target_nested.join("original"), "original");
    let mut engine = fixture.engine(local::local());

    let result = fixture.run(&mut engine, &[&source], Request::Move(ConflictPolicy::Replace));

    assert!(result.done.is_empty());
    assert_eq!(result.errors.len(), 1);
    assert!(result.errors[0].contains("nesting"));
    assert_eq!(read(&source_nested.join("incoming")), "incoming");
    assert_eq!(read(&target_nested.join("original")), "original");
}

/// A share that does not say who an item is. `other`, a link to its
/// folder, stands for the folder's second address, which nothing tells.
struct TwoAddresses {
    other: PathBuf,
    /// The second address is a mount of its own: no item is renamed from
    /// it to the other one, and it does not notice at once that one is
    /// gone. Otherwise a rename onto a taken name removes what has the
    /// name first, as libsmbclient does.
    own_mount: bool,
    /// How many items were renamed to a backup name.
    set_aside: AtomicUsize,
}

impl Provider for TwoAddresses {
    fn path(&self, _node: &LocalNode) -> Option<PathBuf> {
        None
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        Ok(NodeInfo {
            identity: None,
            ..node.local_info(cancel)?
        })
    }

    /// Keeps the date, as the backends do.
    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        node.local_copy_file(target, cancel, progress)?;
        let modified = fs::metadata(node.local_path())?.modified()?;
        fs::File::options()
            .write(true)
            .open(local::local_path_of(target))?
            .set_modified(modified)?;
        Ok(())
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        if is_backup(target) {
            self.set_aside.fetch_add(1, Ordering::Relaxed);
        }
        if self.own_mount && node.local_path().starts_with(&self.other) {
            return Err(TransferError::NotSupported("Native move unsupported.".into()));
        }
        node.local_move_native(target, cancel)
    }

    fn replace_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        fs::remove_file(local::local_path_of(target))?;
        node.local_replace_native(target, cancel)
    }

    fn flush(
        &self,
        _node: &LocalNode,
        _published: &[ox_core::transfer::ItemIdentity],
    ) -> Result<(), TransferError> {
        Ok(())
    }
}

/// Such a share, whose second address leads to `fixture`'s destination.
fn two_addresses(fixture: &Fixture, own_mount: bool) -> Arc<TwoAddresses> {
    let provider = TwoAddresses {
        other: fixture.root.join("other"),
        own_mount,
        set_aside: AtomicUsize::new(0),
    };
    symlink(&fixture.destination_folder, &provider.other).unwrap();
    Arc::new(provider)
}

/// An engine over `provider` whose user agrees to finish moves by copying.
fn consenting(fixture: &Fixture, provider: &Arc<TwoAddresses>) -> TransferEngine {
    fixture
        .engine(Arc::clone(provider) as Arc<dyn Provider>)
        .with_move_by_copying_question(|_| true)
}

/// A file moved onto itself on a share that shows its folder under two
/// addresses is still there afterwards, and the user is told; so it is
/// where the move is finished by copying. Two files alike in size and date
/// are replaced as any others.
///
/// parity: XFER-009, XFER-013, OPS-028
#[test]
fn a_file_of_a_share_never_replaces_itself_under_another_address() {
    for own_mount in [false, true] {
        let fixture = Fixture::new();
        let file = fixture.destination_folder.join("plan.txt");
        write(&file, "the only copy");
        let provider = two_addresses(&fixture, own_mount);
        let mut engine = consenting(&fixture, &provider);
        let replace = Request::Move(ConflictPolicy::Replace);

        let itself = fixture.run(&mut engine, &[&provider.other.join("plan.txt")], replace);

        assert_eq!(itself.errors.len(), 1, "{own_mount}: {itself:?}");
        assert!(itself.done.is_empty(), "{own_mount}: {itself:?}");
        assert_eq!(list(&fixture.destination_folder), ["plan.txt"]);
        assert_eq!(read(&file), "the only copy", "{own_mount}");

        let another = fixture.source_folder.join("plan.txt");
        write(&another, "another one!!");
        let modified = fs::metadata(&file).unwrap().modified().unwrap();
        let options = fs::File::options().write(true).open(&another).unwrap();
        options.set_modified(modified).unwrap();
        let moved = fixture.run(&mut engine, &[&another], replace);

        assert!(moved.errors.is_empty(), "{own_mount}: {moved:?}");
        assert_eq!(list(&fixture.destination_folder), ["plan.txt"]);
        assert_eq!(read(&file), "another one!!");
        assert!(list(&fixture.source_folder).is_empty());
    }
}

/// An empty folder of such a share stays when it is merged into itself,
/// and another one goes.
///
/// parity: XFER-009, XFER-013
#[test]
fn an_empty_folder_of_a_share_is_never_merged_into_itself() {
    for own_mount in [false, true] {
        let fixture = Fixture::new();
        let empty = fixture.destination_folder.join("Empty");
        fs::create_dir(&empty).unwrap();
        let provider = two_addresses(&fixture, own_mount);
        let mut engine = consenting(&fixture, &provider);
        let replace = Request::Move(ConflictPolicy::Replace);

        let itself = fixture.run(&mut engine, &[&provider.other.join("Empty")], replace);

        assert_eq!(itself.errors.len(), 1, "{own_mount}: {itself:?}");
        assert!(itself.done.is_empty(), "{own_mount}: {itself:?}");
        assert!(list(&empty).is_empty(), "{own_mount}");

        let another = fixture.source_folder.join("Empty");
        fs::create_dir(&another).unwrap();
        let moved = fixture.run(&mut engine, &[&another], replace);

        assert!(moved.errors.is_empty(), "{own_mount}: {moved:?}");
        assert!(empty.is_dir() && !another.exists(), "{own_mount}");
    }
}

/// A copy over a file it matches is swapped in at once there: its staging
/// is never what it replaces, so nothing is set aside first.
///
/// parity: XFER-009
#[test]
fn a_copy_over_a_file_alike_on_a_share_sets_nothing_aside() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("plan.txt");
    write(&source, "unchanged");
    let provider = two_addresses(&fixture, false);
    let mut engine = consenting(&fixture, &provider);

    for _ in 0..2 {
        let copied = fixture.run(&mut engine, &[&source], Request::Copy(ConflictPolicy::Replace));
        assert!(copied.errors.is_empty(), "{copied:?}");
    }

    assert_eq!(read(&fixture.destination_folder.join("plan.txt")), "unchanged");
    assert_eq!(provider.set_aside.load(Ordering::Relaxed), 0);
}
