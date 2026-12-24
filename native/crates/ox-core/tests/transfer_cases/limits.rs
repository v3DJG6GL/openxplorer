// SPDX-License-Identifier: AGPL-3.0-only
//! What the destination's file system can hold (XFER-028): free space, the
//! FAT file size limit, and names and links FAT cannot store. Beyond the
//! Python app, which showed the raw GIO error of the failing item.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use ox_core::transfer::{
    Cancellation, ConflictPolicy, FailureAnswer, FilesystemInfo, ItemIdentity, Node, Operation,
    TransferError, UnstorableAnswer, UnstorableReason, FAT_MAX_FILE_SIZE,
};

use crate::transfer_support::{
    local::{LocalNode, Provider},
    *,
};

/// A USB stick formatted with FAT, with `free` bytes left.
struct FatStick {
    free: Option<u64>,
}

impl Provider for FatStick {
    fn filesystem(&self, _node: &LocalNode) -> Option<FilesystemInfo> {
        Some(FilesystemInfo {
            kind: Some("msdos".into()),
            free: self.free,
            id: None,
        })
    }
}

/// The Windows drive of a dual-boot computer, mounted with ntfs3.
struct WindowsDrive;

impl Provider for WindowsDrive {
    fn filesystem(&self, _node: &LocalNode) -> Option<FilesystemInfo> {
        Some(FilesystemInfo {
            kind: Some("ntfs3".into()),
            free: None,
            id: None,
        })
    }
}

/// Names Windows cannot use on its drive (device names with any
/// extension, a dot or space at the end) are asked about, at the top and
/// inside folders; Rename gives each a name Windows opens, ordinary names
/// are copied as they are, and Skip leaves an item out.
///
/// parity: XFER-028
#[test]
fn names_windows_cannot_use_are_renamed_or_left_out_on_its_drive() {
    let fixture = Fixture::new();
    let folder = fixture.source_folder.join("backup");
    fs::create_dir(&folder).unwrap();
    for name in ["CON", "nul.txt", "notes.", "draft ", "console.txt"] {
        write(&folder.join(name), name);
    }
    let left_out = fixture.source_folder.join("aux.log");
    write(&left_out, "aux");
    let asked = Arc::new(Mutex::new(Vec::new()));
    let questions = Arc::clone(&asked);
    let mut engine = fixture
        .engine(Arc::new(WindowsDrive))
        .with_unstorable_question(move |item| {
            questions.lock().unwrap().push((item.name.clone(), item.reason));
            if item.name == "aux.log" {
                UnstorableAnswer::Skip
            } else {
                UnstorableAnswer::Replace
            }
        });

    let result = fixture.run(
        &mut engine,
        &[&folder, &left_out],
        Request::Copy(ConflictPolicy::Skip),
    );

    assert!(result.errors.is_empty(), "{result:?}");
    assert_eq!(
        list(&fixture.destination_folder),
        ["backup"],
        "aux.log was skipped"
    );
    let copied = fixture.destination_folder.join("backup");
    assert_eq!(
        list(&copied),
        ["_CON", "_nul.txt", "console.txt", "draft_", "notes_"]
    );
    assert_eq!(read(&copied.join("_nul.txt")), "nul.txt");
    let mut asked: Vec<String> = asked
        .lock()
        .unwrap()
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    asked.sort();
    assert_eq!(asked, ["CON", "aux.log", "draft ", "notes.", "nul.txt"]);
    assert!(
        asked.iter().all(|name| name != "console.txt"),
        "an ordinary name is not asked about"
    );
    fixture.assert_no_staging();
}

/// parity: XFER-028
#[test]
fn a_copy_that_does_not_fit_is_refused_before_anything_is_written() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("video.mp4");
    fs::write(&source, random_bytes(2048)).unwrap();
    let mut engine = fixture.engine(Arc::new(FatStick { free: Some(1024) }));

    let refused = fixture.try_run(&mut engine, &[&source], Request::Copy(ConflictPolicy::Skip));

    assert_eq!(
        refused.unwrap_err().to_string(),
        "Not enough free space on destination: 2.0 KB needed, 1.0 KB free."
    );
    assert!(list(&fixture.destination_folder).is_empty());
}

/// A copy that does not fit asks first, as Windows does: "There is not
/// enough space", with what it needs; Try Again reads the free space
/// again, so it copies once the user made room, and Cancel stops before
/// anything is written.
///
/// parity: XFER-028, OPS-047
#[test]
fn a_copy_that_does_not_fit_asks_and_checks_again_on_try_again() {
    use std::sync::atomic::{AtomicU64, Ordering};

    use ox_core::transfer::{FailedItem, FailureCause};

    /// A stick whose free space the test changes.
    struct FillingStick(Arc<AtomicU64>);
    impl Provider for FillingStick {
        fn filesystem(&self, _node: &LocalNode) -> Option<FilesystemInfo> {
            Some(FilesystemInfo {
                kind: Some("msdos".into()),
                free: Some(self.0.load(Ordering::SeqCst)),
                id: None,
            })
        }
    }

    for room_made in [false, true] {
        let fixture = Fixture::new();
        let source = fixture.source_folder.join("video.mp4");
        fs::write(&source, random_bytes(2048)).unwrap();
        let free = Arc::new(AtomicU64::new(1024));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let room = Arc::clone(&free);
        let mut engine = fixture
            .engine(Arc::new(FillingStick(Arc::clone(&free))))
            .with_failure_question(move |item: &FailedItem| {
                let mut asked = log.lock().unwrap();
                asked.push((item.cause, item.needed, item.destination_folder.is_some()));
                if asked.len() == 1 {
                    if room_made {
                        room.store(1 << 20, Ordering::SeqCst);
                    }
                    FailureAnswer::Retry
                } else {
                    FailureAnswer::Cancel
                }
            });

        let outcome = fixture.try_run(&mut engine, &[&source], Request::Copy(ConflictPolicy::Skip));

        let asked = asked.lock().unwrap().clone();
        if room_made {
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(asked, [(FailureCause::NoSpace, Some(2048), true)]);
            assert_eq!(list(&fixture.destination_folder), ["video.mp4"]);
        } else {
            assert_eq!(outcome.unwrap_err(), TransferError::Cancelled);
            assert_eq!(
                asked,
                [(FailureCause::NoSpace, Some(2048), true); 2],
                "asked again"
            );
            assert!(list(&fixture.destination_folder).is_empty());
        }
    }
}

/// parity: XFER-028
#[test]
fn a_file_over_4_gib_is_refused_on_fat_with_a_message_that_says_why() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("disk.img");
    // Sparse: no 4 GiB are written.
    fs::File::create(&source)
        .unwrap()
        .set_len(FAT_MAX_FILE_SIZE + 1)
        .unwrap();
    let mut engine = fixture.engine(Arc::new(FatStick { free: None }));

    let result = fixture.run(&mut engine, &[&source], Request::Copy(ConflictPolicy::Skip));

    assert_eq!(
        result.errors,
        ["disk.img: disk.img is too large for the destination file system, which only supports files up to 4 GiB."]
    );
    assert!(list(&fixture.destination_folder).is_empty());
}

/// "Replace all" gives every forbidden name `_` instead; "Skip" leaves a
/// link out, since FAT cannot store links.
///
/// parity: XFER-028
#[test]
fn names_and_links_fat_cannot_store_are_renamed_or_left_out_as_answered() {
    let fixture = Fixture::new();
    let folder = fixture.source_folder.join("notes");
    fs::create_dir(&folder).unwrap();
    write(&folder.join("a:b.txt"), "a");
    write(&folder.join("why?.txt"), "why");
    symlink("a:b.txt", folder.join("link")).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let questions = Arc::clone(&asked);
    let mut engine = fixture
        .engine(Arc::new(FatStick { free: None }))
        .with_unstorable_question(move |item| {
            questions.lock().unwrap().push((item.name.clone(), item.reason));
            match item.reason {
                UnstorableReason::InvalidCharacters => UnstorableAnswer::ReplaceAll,
                UnstorableReason::WindowsName | UnstorableReason::SymbolicLink => UnstorableAnswer::Skip,
            }
        });

    let result = fixture.run(&mut engine, &[&folder], Request::Copy(ConflictPolicy::Skip));

    assert!(result.errors.is_empty(), "{result:?}");
    let copied = fixture.destination_folder.join("notes");
    assert_eq!(list(&copied), ["a_b.txt", "why_.txt"]);
    assert_eq!(read(&copied.join("why_.txt")), "why");
    // One question per kind of problem: "Replace all" answers the second
    // name too.
    let asked = asked.lock().unwrap().clone();
    let count = |reason| asked.iter().filter(|(_, asked)| *asked == reason).count();
    assert_eq!(count(UnstorableReason::InvalidCharacters), 1, "{asked:?}");
    assert!(asked.contains(&("link".to_owned(), UnstorableReason::SymbolicLink)));
    fixture.assert_no_staging();
}

/// "Do this for all such items" covers the whole operation: a paste whose
/// conflict answers split it into one run per policy is asked once.
///
/// parity: XFER-028
#[test]
fn an_answer_for_all_items_covers_every_run_of_the_operation() {
    let fixture = Fixture::new();
    let skipped = fixture.source_folder.join("a:b.txt");
    let kept_both = fixture.source_folder.join("c:d.txt");
    write(&skipped, "a");
    write(&kept_both, "c");
    let asked = Arc::new(Mutex::new(0));
    let questions = Arc::clone(&asked);
    let mut engine = fixture
        .engine(Arc::new(FatStick { free: None }))
        .with_unstorable_question(move |_| {
            *questions.lock().unwrap() += 1;
            UnstorableAnswer::ReplaceAll
        });

    fixture.run(&mut engine, &[&skipped], Request::Copy(ConflictPolicy::Skip));
    fixture.run(
        &mut engine,
        &[&kept_both],
        Request::Copy(ConflictPolicy::KeepBoth),
    );

    assert_eq!(*asked.lock().unwrap(), 1);
    assert_eq!(list(&fixture.destination_folder), ["a_b.txt", "c_d.txt"]);
}

/// A renamed top-level item is reported where it landed, so Undo and the
/// selection after a paste find `a_b.txt`, not `a:b.txt`.
///
/// parity: XFER-028
#[test]
fn a_renamed_item_is_reported_under_its_new_name() {
    let fixture = Fixture::new();
    let source = fixture.source_folder.join("a:b.txt");
    write(&source, "a");
    let mut engine = fixture
        .engine(Arc::new(FatStick { free: None }))
        .with_unstorable_question(|_| UnstorableAnswer::ReplaceAll);

    let result = fixture.run(&mut engine, &[&source], Request::Copy(ConflictPolicy::Skip));

    let landed = &result.landed[0];
    assert_eq!(landed.source, file_uri(&source));
    assert_eq!(
        landed.destination,
        file_uri(&fixture.destination_folder.join("a_b.txt"))
    );
}

/// Two file systems, told apart by `id::filesystem`: the destination
/// folder's and the source's.
struct TwoFilesystems {
    destination_folder: PathBuf,
    /// The source's id; the destination's makes a move a rename, and
    /// `None` reports no ids at all.
    source_id: Option<&'static str>,
}

impl Provider for TwoFilesystems {
    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        let is_destination = node.local_path().starts_with(&self.destination_folder);
        let id = match self.source_id {
            Some(_) if is_destination => Some("destination".into()),
            id => id.map(Into::into),
        };
        Some(FilesystemInfo {
            kind: Some("ext4".into()),
            free: Some(1024),
            id,
        })
    }
}

/// A move needs free space only when it crosses file systems; within one
/// it is a rename. When neither side reports a file system id, the move
/// is not counted, because it is most likely a rename.
///
/// parity: XFER-028
#[test]
fn a_move_needs_free_space_only_across_file_systems() {
    for (source_id, fits) in [(Some("destination"), true), (Some("other"), false), (None, true)] {
        let fixture = Fixture::new();
        let source = fixture.source_folder.join("video.mp4");
        fs::write(&source, random_bytes(2048)).unwrap();
        let provider = TwoFilesystems {
            destination_folder: fixture.destination_folder.clone(),
            source_id,
        };
        let mut engine = fixture.engine(Arc::new(provider));

        let run = fixture.try_run(&mut engine, &[&source], Request::Move(ConflictPolicy::Skip));

        assert_eq!(run.is_ok(), fits, "{source_id:?}: {run:?}");
    }
}

/// A share mounted at `root`, on which a backslash separates folders.
struct Share {
    root: PathBuf,
    /// False when the share does not say what its file system is.
    named: bool,
    /// The locations whose file system was asked for.
    asked: Mutex<Vec<PathBuf>>,
}

impl Provider for Share {
    fn is_on_share(&self, node: &LocalNode) -> bool {
        node.local_path().starts_with(&self.root)
    }

    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        let kind = if self.is_on_share(node) { "cifs" } else { "ext4" };
        self.asked.lock().unwrap().push(node.local_path().to_path_buf());
        self.named.then(|| FilesystemInfo {
            kind: Some(kind.into()),
            free: None,
            id: Some(kind.into()),
        })
    }

    /// Lists `a_b` before `a\b`.
    fn children(
        &self,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<Vec<Box<dyn Node>>, TransferError> {
        let mut children = node.local_children(cancel)?;
        children.sort_by_key(|child| std::cmp::Reverse(child.name()));
        Ok(children)
    }

    /// Nothing is moved onto or off the share by a rename, so such a move is
    /// finished by copying.
    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        if self.is_on_share(node) != target.is_on_share() {
            return Err(TransferError::NotSupported("Operation not supported".into()));
        }
        node.local_move_native(target, cancel)
    }

    /// Items on a share have no identity to compare.
    fn flush(&self, _node: &LocalNode, _published: &[ItemIdentity]) -> Result<(), TransferError> {
        Ok(())
    }

    /// A copy onto a taken name fails as one whose source cannot be read,
    /// which is found out first: an error the user can skip. `a_b` takes a
    /// while, so workers would reach the entry after it meanwhile.
    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        if node.name() == "a_b" {
            thread::sleep(Duration::from_millis(200));
        }
        if target.exists(None) {
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        node.local_copy_file(target, cancel, progress)
    }
}

/// A share with the file `Budget.xlsx` and the folder `a/b` in it, and a
/// local file whose name leads from `a/b` to that file.
struct ShareFixture {
    fixture: Fixture,
    /// The folder on the share the items go into.
    folder: PathBuf,
    /// The local file `..\..\Budget.xlsx`.
    source: PathBuf,
}

impl ShareFixture {
    fn new() -> Self {
        let fixture = Fixture::new();
        write(&fixture.destination_folder.join("Budget.xlsx"), "theirs");
        let folder = fixture.destination_folder.join("a").join("b");
        fs::create_dir_all(&folder).unwrap();
        let source = fixture.source_folder.join("..\\..\\Budget.xlsx");
        write(&source, "mine");
        Self {
            fixture,
            folder,
            source,
        }
    }

    /// The share, telling its file system when `named`.
    fn share(&self, named: bool) -> Arc<Share> {
        let root = self.fixture.destination_folder.clone();
        Arc::new(Share {
            root,
            named,
            asked: Mutex::default(),
        })
    }

    /// The other file on the share, which no run may touch.
    fn assert_other_file_is_untouched(&self) {
        let root = &self.fixture.destination_folder;
        assert_eq!(read(&root.join("Budget.xlsx")), "theirs");
        assert_eq!(list(root), ["Budget.xlsx", "a"]);
    }
}

/// A share takes a backslash in a name for a separator, so a file called
/// `..\..\Budget.xlsx` is asked about like a name a USB stick cannot store.
/// Copied or moved, with any answer to a taken name, it lands in the chosen
/// folder under a storable name, where Undo finds it: on a share it
/// deletes the item the run reported.
///
/// parity: XFER-028
#[test]
fn a_backslash_in_a_name_is_replaced_on_a_share_and_never_leads_to_another_item() {
    for policy in [
        ConflictPolicy::Skip,
        ConflictPolicy::KeepBoth,
        ConflictPolicy::Replace,
    ] {
        for moves in [false, true] {
            let case = ShareFixture::new();
            let asked = Arc::new(Mutex::new(Vec::new()));
            let questions = Arc::clone(&asked);
            let mut engine = case
                .fixture
                .engine(case.share(true))
                .with_move_by_copying_question(|_| true)
                .with_unstorable_question(move |item| {
                    questions.lock().unwrap().push((item.name.clone(), item.reason));
                    UnstorableAnswer::Replace
                });
            let request = if moves {
                Request::MoveInto(&case.folder, policy)
            } else {
                Request::CopyInto(&case.folder, policy)
            };

            let result = case.fixture.run(&mut engine, &[&case.source], request);

            assert!(result.errors.is_empty(), "{request:?}: {result:?}");
            case.assert_other_file_is_untouched();
            let stored = case.folder.join(".._.._Budget.xlsx");
            assert_eq!(read(&stored), "mine", "{request:?}");
            assert_eq!(result.landed[0].destination, file_uri(&stored));
            assert_eq!(
                *asked.lock().unwrap(),
                [(
                    "..\\..\\Budget.xlsx".to_owned(),
                    UnstorableReason::InvalidCharacters
                )]
            );
            let landed = [result.landed[0].destination.clone()];
            let undone = engine.run(Operation::Delete, &landed, &case.fixture.cancel);
            assert!(undone.is_ok_and(|undone| undone.errors.is_empty()));
            assert!(list(&case.folder).is_empty(), "{request:?}");
            case.assert_other_file_is_untouched();
        }
    }
}

/// A share that does not name its file system, or a caller without a
/// question, gets no such name written: the item fails, at the top and
/// inside a folder, and nothing else changes.
///
/// parity: XFER-028
#[test]
fn a_backslash_in_a_name_is_refused_on_a_share_when_nothing_asks_about_it() {
    for named in [false, true] {
        for policy in [ConflictPolicy::Skip, ConflictPolicy::Replace] {
            let case = ShareFixture::new();
            let inside = case.fixture.source_folder.join("notes");
            fs::create_dir(&inside).unwrap();
            write(&inside.join("..\\..\\..\\Budget.xlsx"), "mine");
            let mut engine = case.fixture.engine(case.share(named));

            let request = Request::CopyInto(&case.folder, policy);
            let result = case.fixture.run(&mut engine, &[&case.source, &inside], request);

            assert_eq!(result.errors.len(), 2, "{result:?}");
            assert!(
                result.errors[0].ends_with("A name cannot contain slashes or control characters."),
                "{result:?}"
            );
            case.assert_other_file_is_untouched();
            assert_eq!(list(&case.folder), ["notes"], "without the refused entry");
            assert!(list(&case.folder.join("notes")).is_empty());
        }
    }
}

/// Inside a folder too, and an entry that already has the name another one
/// gets stops the folder instead of taking its place.
///
/// parity: XFER-028
#[test]
fn backslashes_inside_a_folder_are_replaced_on_a_share_without_losing_an_entry() {
    let case = ShareFixture::new();
    let folder = case.fixture.source_folder.join("notes");
    fs::create_dir(&folder).unwrap();
    // Enough small files to be copied several at a time.
    for number in 0..40 {
        write(&folder.join(format!("{number}.txt")), "plain");
    }
    write(&folder.join("..\\..\\Budget.xlsx"), "mine");
    let guarded = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&guarded);
    let mut engine = case
        .fixture
        .engine(case.share(true))
        .with_write_guard(move |uri: &str| {
            seen.lock().unwrap().push(uri.to_owned());
            Ok(())
        })
        .with_copy_workers(4)
        .with_unstorable_question(|_| UnstorableAnswer::ReplaceAll);

    let request = Request::CopyInto(&case.folder, ConflictPolicy::Skip);
    let result = case.fixture.run(&mut engine, &[&folder], request);

    assert!(result.errors.is_empty(), "{result:?}");
    case.assert_other_file_is_untouched();
    let copied = case.folder.join("notes");
    assert_eq!(list(&copied).len(), 41);
    assert_eq!(read(&copied.join(".._.._Budget.xlsx")), "mine");
    let (share, chosen) = (file_uri(&case.fixture.destination_folder), file_uri(&case.folder));
    let guarded = guarded.lock().unwrap().clone();
    assert!(
        guarded
            .iter()
            .all(|uri| !uri.starts_with(&share) || uri.starts_with(&chosen)),
        "the write protection is asked about the items written: {guarded:?}"
    );

    // Two entries for one name: the folder stops, and skipping the second
    // never removes the first one's copy.
    write(&folder.join(".._.._Budget.xlsx"), "another");
    fs::remove_dir_all(&copied).unwrap();
    let mut engine = engine.with_failure_question(|_| FailureAnswer::Skip);
    let result = case.fixture.run(&mut engine, &[&folder], request);

    assert_eq!(result.errors.len(), 1, "{result:?}");
    assert!(result.errors[0].contains("already exists"), "{result:?}");
    assert!(list(&case.folder).is_empty(), "nothing half copied");
}

/// A move by copying goes through a folder one entry at a time once a name
/// was made storable, so an unreadable `a\b` that is left out never takes
/// the copy of `a_b` with it, whose original is then removed.
///
/// parity: XFER-028, OPS-047
#[test]
fn an_entry_left_out_never_takes_another_ones_copy_with_it_on_a_share() {
    let case = ShareFixture::new();
    let folder = case.fixture.source_folder.join("notes");
    fs::create_dir(&folder).unwrap();
    for number in 0..40 {
        write(&folder.join(format!("{number}.txt")), "plain");
    }
    write(&folder.join("a_b"), "readable");
    write(&folder.join("a\\b"), "unreadable");
    set_mode(&folder.join("a\\b"), 0o000);
    let mut engine = case
        .fixture
        .engine(case.share(true))
        .with_copy_workers(4)
        .with_move_by_copying_question(|_| true)
        .with_unstorable_question(|_| UnstorableAnswer::ReplaceAll)
        .with_failure_question(|_| FailureAnswer::Skip);

    let request = Request::MoveInto(&case.folder, ConflictPolicy::Skip);
    let result = case.fixture.run(&mut engine, &[&folder], request);

    assert_eq!(result.errors.len(), 1, "{result:?}");
    assert!(result.errors[0].contains("already exists"), "{result:?}");
    assert_eq!(read(&folder.join("a_b")), "readable", "{result:?}");
    assert_eq!(list(&folder).len(), 42, "the folder stays whole");
    assert!(list(&case.folder).is_empty(), "nothing half copied");
}

/// A share the kernel mounted at `root`: its items have local paths, and it
/// stores the names that are already on it.
struct MountedShare(Share);

impl Provider for MountedShare {
    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        self.0.filesystem(node)
    }
}

/// Within one share nothing is asked: not on a kernel mount, which may
/// store backslashes, nor on an `smb:` one, whose names have none, and
/// where asking an item for its file system costs a round trip.
///
/// parity: XFER-028
#[test]
fn a_transfer_within_one_share_asks_nothing_about_names() {
    let case = ShareFixture::new();
    let share = |fixture: &ShareFixture| Share {
        root: fixture.fixture.destination_folder.clone(),
        named: true,
        asked: Mutex::default(),
    };
    let item = case.fixture.destination_folder.join("a\\b");
    write(&item, "mine");
    let request = Request::MoveInto(&case.folder, ConflictPolicy::Skip);
    let mut engine = case
        .fixture
        .engine(Arc::new(MountedShare(share(&case))))
        .with_unstorable_question(|item| panic!("asked about {item:?}"));
    let result = case.fixture.run(&mut engine, &[&item], request);
    assert!(result.errors.is_empty(), "{result:?}");
    assert_eq!(read(&case.folder.join("a\\b")), "mine");

    let provider = case.share(true);
    let item = case.fixture.destination_folder.join("Budget.xlsx");
    let mut engine = case.fixture.engine(Arc::clone(&provider) as Arc<dyn Provider>);
    let result = case.fixture.run(&mut engine, &[&item], request);
    assert!(result.errors.is_empty(), "{result:?}");
    assert!(!provider.asked.lock().unwrap().contains(&item));
}

/// Local names a share takes for a part of the file named before the
/// colon, and the name each gets there.
const COLON_NAMES: [(&str, &str); 3] = [
    ("12:30.txt", "12_30.txt"),
    ("notes:", "notes_"),
    ("a:b:$DATA", "a_b_$DATA"),
];

impl ShareFixture {
    /// Fills `folder` with the files of [`COLON_NAMES`].
    fn write_colon_names(folder: &Path) -> [PathBuf; 3] {
        COLON_NAMES.map(|(name, _)| {
            write(&folder.join(name), "mine");
            folder.join(name)
        })
    }
}

/// A share never stores a colon as part of a name: the item is asked about
/// before it is written, alone and inside a folder, and lands whole under a
/// storable name. The files its address leads to are neither changed nor
/// made.
///
/// parity: XFER-028
#[test]
fn a_colon_in_a_name_is_replaced_on_a_share_and_never_becomes_a_part_of_another_file() {
    for policy in ConflictPolicy::ALL {
        for (moves, inside) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = ShareFixture::new();
            let sources = if inside {
                let folder = case.fixture.source_folder.join("album");
                fs::create_dir(&folder).unwrap();
                ShareFixture::write_colon_names(&folder);
                write(&folder.join("fine.txt"), "fine");
                vec![folder]
            } else {
                write(&case.folder.join("12"), "theirs");
                ShareFixture::write_colon_names(&case.fixture.source_folder).to_vec()
            };
            let asked = Arc::new(Mutex::new(Vec::new()));
            let questions = Arc::clone(&asked);
            let mut engine = case
                .fixture
                .engine(case.share(true))
                .with_copy_workers(4)
                .with_move_by_copying_question(|_| true)
                .with_unstorable_question(move |item| {
                    questions.lock().unwrap().push(item.name.clone());
                    UnstorableAnswer::Replace
                });
            let request = if moves {
                Request::MoveInto(&case.folder, policy)
            } else {
                Request::CopyInto(&case.folder, policy)
            };
            let paths: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();

            let result = case.fixture.run(&mut engine, &paths, request);

            let context = format!("{request:?}, inside {inside}: {result:?}");
            assert!(result.errors.is_empty(), "{context}");
            let mut asked = asked.lock().unwrap().clone();
            asked.sort();
            assert_eq!(asked, ["12:30.txt", "a:b:$DATA", "notes:"], "{context}");
            let (landed, other) = if inside {
                (case.folder.join("album"), "fine.txt")
            } else {
                (case.folder.clone(), "12")
            };
            for (_, stored) in COLON_NAMES {
                assert_eq!(read(&landed.join(stored)), "mine", "{context}");
            }
            let mut names = COLON_NAMES.map(|(_, stored)| stored).to_vec();
            names.push(other);
            names.sort_unstable();
            assert_eq!(list(&landed), names, "nothing else: {context}");
            assert_eq!(read(&landed.join(other)), if inside { "fine" } else { "theirs" });
            assert!(sources.iter().all(|source| source.exists() != moves), "{context}");
        }
    }
}

/// Left out, by the user's answer or because nothing asks, an item with a
/// colon in its name stays where it is, and nothing is written for it.
///
/// parity: XFER-028
#[test]
fn a_file_with_a_colon_in_its_name_that_is_left_out_of_a_share_stays() {
    for answer in [None, Some(UnstorableAnswer::Skip)] {
        for moves in [false, true] {
            let case = ShareFixture::new();
            let folder = case.fixture.source_folder.join("album");
            fs::create_dir(&folder).unwrap();
            ShareFixture::write_colon_names(&folder);
            write(&folder.join("fine.txt"), "fine");
            let alone = case.fixture.source_folder.join("12:30.txt");
            write(&alone, "mine");
            let mut engine = case
                .fixture
                .engine(case.share(true))
                .with_copy_workers(4)
                .with_move_by_copying_question(|_| true);
            if let Some(answer) = answer {
                engine = engine.with_unstorable_question(move |_| answer);
            } else {
                engine = engine.with_failure_question(|_| FailureAnswer::Skip);
            }
            let request = if moves {
                Request::MoveInto(&case.folder, ConflictPolicy::Skip)
            } else {
                Request::CopyInto(&case.folder, ConflictPolicy::Skip)
            };

            let result = case.fixture.run(&mut engine, &[&alone, &folder], request);

            assert_eq!(list(&case.folder), ["album"], "{result:?}");
            assert_eq!(list(&case.folder.join("album")), ["fine.txt"], "{result:?}");
            assert_eq!(read(&alone), "mine");
            for (name, _) in COLON_NAMES {
                assert_eq!(read(&folder.join(name)), "mine", "{result:?}");
            }
            if answer.is_none() {
                assert!(
                    result.errors[0].contains("can't contain any of the following characters"),
                    "{result:?}"
                );
            }
        }
    }
}

/// A kernel mount stores a colon, so nothing is asked about one there.
///
/// parity: XFER-028
#[test]
fn a_kernel_mount_of_a_share_takes_a_colon_unasked() {
    let case = ShareFixture::new();
    let share = Share {
        root: case.fixture.destination_folder.clone(),
        named: true,
        asked: Mutex::default(),
    };
    let sources = ShareFixture::write_colon_names(&case.fixture.source_folder);
    let mut engine = case
        .fixture
        .engine(Arc::new(MountedShare(share)))
        .with_unstorable_question(|item| panic!("asked about {item:?}"));

    let request = Request::CopyInto(&case.folder, ConflictPolicy::Skip);
    let paths = sources.each_ref().map(PathBuf::as_path);
    let result = case.fixture.run(&mut engine, &paths, request);

    assert!(result.errors.is_empty(), "{result:?}");
    assert_eq!(list(&case.folder), ["12:30.txt", "a:b:$DATA", "notes:"]);
}
