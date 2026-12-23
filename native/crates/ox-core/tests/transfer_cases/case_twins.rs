// SPDX-License-Identifier: AGPL-3.0-only
//! Entries of one folder whose names the destination takes for the same,
//! such as `A.txt` and `a.txt` on a share: whatever fails, and whatever
//! the user answers, neither is lost, and the user is told.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ox_core::transfer::{
    Cancellation, ConflictPolicy, FailedItem, FailureAnswer, FilesystemInfo, ItemIdentity, JournalFolder,
    JournalRun, Node, NodeInfo, TransferEngine, TransferError, TransferMode, TransferResult,
};

use crate::transfer_support::{
    local::{LocalNode, Provider},
    *,
};

/// How the copy of an entry goes wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fails {
    /// The original cannot be read, which is found out before anything is
    /// created.
    Unreadable,
    /// The connection breaks after a part was written.
    Midway,
    /// As [`Self::Midway`], and the backend does not say that it created
    /// anything.
    MidwayUnsaid,
}

/// How the share tells its items apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// It says who an item is, as a FAT drive on this computer does.
    Identified,
    /// Only its listing does.
    Listed,
    /// Its listing would, but is refused.
    Unlistable,
    /// Only its listing does, and case counts.
    ListedWithCase,
}

/// A share at `root` that ignores case in names. Nothing is moved onto it
/// by a rename.
struct CaseShare {
    root: PathBuf,
    /// Another remote location instead, such as an SFTP server.
    other: bool,
    /// Lists `a.txt` before `A.txt`.
    lower_first: bool,
    names: Names,
    /// The names whose copy fails, or whose folder cannot be listed.
    failing: Mutex<HashSet<OsString>>,
    fails: Fails,
    /// The server finds a name free and takes it in one step.
    creating: Mutex<()>,
    /// How often a folder of the share was listed, and a file copied.
    listed: AtomicUsize,
    copied: AtomicUsize,
}

impl CaseShare {
    /// The share at `fixture`'s destination, on which every copy works.
    fn new(fixture: &Fixture, lower_first: bool) -> Arc<Self> {
        Arc::new(Self {
            root: fixture.destination_folder.clone(),
            other: false,
            lower_first,
            names: Names::Identified,
            failing: Mutex::default(),
            fails: Fails::Unreadable,
            creating: Mutex::default(),
            listed: AtomicUsize::default(),
            copied: AtomicUsize::default(),
        })
    }

    /// `node`'s item as the share finds it: under the name it was created
    /// with, whatever the case it is asked for in.
    fn stored(&self, node: &LocalNode) -> LocalNode {
        let Ok(below) = node.local_path().strip_prefix(&self.root) else {
            return node.clone();
        };
        if self.names == Names::ListedWithCase {
            return node.clone();
        }
        let mut path = self.root.clone();
        for name in below {
            let wanted = name.to_string_lossy().to_lowercase();
            let mut listed = fs::read_dir(&path).into_iter().flatten().flatten();
            let found = listed.find(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted);
            path.push(found.map_or_else(|| name.to_owned(), |entry| entry.file_name()));
        }
        node.at(path)
    }

    /// [`Self::stored`] of a node of this share behind the trait.
    fn stored_target(&self, node: &LocalNode, target: &dyn Node) -> LocalNode {
        self.stored(&node.at(local::local_path_of(target)))
    }

    fn is_inside(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    /// Nothing is renamed onto the share or off it.
    fn check_same_side(&self, node: &LocalNode, target: &dyn Node) -> Result<(), TransferError> {
        if self.is_inside(node.local_path()) == self.is_inside(&local::local_path_of(target)) {
            return Ok(());
        }
        Err(TransferError::NotSupported("Operation not supported".into()))
    }

    fn is_failing(&self, node: &LocalNode) -> bool {
        self.failing.lock().unwrap().contains(&node.name()) && !self.is_inside(node.local_path())
    }
}

impl Provider for CaseShare {
    fn is_on_share(&self, node: &LocalNode) -> bool {
        self.is_inside(node.local_path()) && !self.other
    }

    fn path(&self, node: &LocalNode) -> Option<PathBuf> {
        (!self.is_inside(node.local_path())).then(|| node.local_path().to_path_buf())
    }

    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        let kind = if self.is_on_share(node) { "cifs" } else { "ext4" };
        Some(FilesystemInfo {
            kind: Some(kind.into()),
            free: None,
            id: Some(kind.into()),
        })
    }

    fn exists(&self, node: &LocalNode, _cancel: Option<&Cancellation>) -> bool {
        self.stored(node).local_exists()
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        let mut info = self.stored(node).local_info(cancel)?;
        if self.names != Names::Identified && self.is_inside(node.local_path()) {
            info.identity = None;
        }
        Ok(info)
    }

    fn children(
        &self,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<Vec<Box<dyn Node>>, TransferError> {
        if self.is_failing(node) {
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        if self.is_inside(node.local_path()) {
            self.listed.fetch_add(1, Ordering::SeqCst);
            if self.names == Names::Unlistable {
                return Err(TransferError::PermissionDenied("Permission denied".into()));
            }
        }
        let mut children = self.stored(node).local_children(cancel)?;
        children.sort_by_key(|child| child.name());
        if self.lower_first {
            children.reverse();
        }
        Ok(children)
    }

    /// As some servers do, refuses a taken name with a denied permission.
    fn create_directory(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<(), TransferError> {
        let stored = self.stored(node);
        if stored.local_exists() {
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        stored.local_create_directory(cancel)
    }

    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        let _step = self.creating.lock().unwrap();
        self.copied.fetch_add(1, Ordering::SeqCst);
        let stored = self.stored_target(node, target);
        if !self.is_failing(node) {
            return node.local_copy_file(&stored, cancel, progress);
        }
        if self.fails == Fails::Unreadable {
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        if stored.local_exists() {
            return Err(TransferError::Exists("File exists".into()));
        }
        write(stored.local_path(), "part");
        if self.fails == Fails::Midway {
            progress(4, 8);
        }
        Err(TransferError::NoSpace("No space left on device".into()))
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        self.check_same_side(node, target)?;
        self.stored(node)
            .local_move_native(&self.stored_target(node, target), cancel)
    }

    fn replace_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        self.check_same_side(node, target)?;
        self.stored(node)
            .local_replace_native(&self.stored_target(node, target), cancel)
    }

    fn delete(&self, node: &LocalNode) -> Result<(), TransferError> {
        self.stored(node).local_delete()
    }

    fn flush(&self, _node: &LocalNode, _published: &[ItemIdentity]) -> Result<(), TransferError> {
        Ok(())
    }
}

/// One run over the folder `notes`, which holds the twins and other files.
#[derive(Debug, Clone, Copy)]
struct Case {
    workers: usize,
    moves: bool,
    lower_first: bool,
    /// The twin that fails.
    failing: Option<&'static str>,
    fails: Fails,
    answer: FailureAnswer,
    /// Into another remote location than a share.
    other: bool,
}

/// What became of the folder.
struct Ran {
    fixture: Fixture,
    result: TransferResult,
    /// The entries the user was asked about.
    asked: Vec<String>,
}

impl Case {
    /// Every combination of one file at a time or several, copy or move,
    /// either twin first, and either of `twins` failing with each answer.
    fn all(twins: [&'static str; 2], fails: Fails) -> Vec<Self> {
        let mut cases = Vec::new();
        for workers in [1, 4] {
            for moves in [false, true] {
                for lower_first in [false, true] {
                    for failing in twins {
                        for answer in [FailureAnswer::Skip, FailureAnswer::Retry, FailureAnswer::Cancel] {
                            cases.push(Self {
                                workers,
                                moves,
                                lower_first,
                                failing: Some(failing),
                                fails,
                                answer,
                                other: false,
                            });
                        }
                    }
                }
            }
        }
        cases
    }

    /// True when the failing twin's turn comes first.
    fn fails_first(&self) -> bool {
        self.failing
            .is_some_and(|name| name.starts_with(char::is_lowercase) == self.lower_first)
    }

    /// Runs over a folder that `fill` fills. Retry is answered once the
    /// failing entry works again.
    fn run(self, fill: impl Fn(&Path)) -> Ran {
        let fixture = Fixture::new();
        let folder = fixture.source_folder.join("notes");
        fs::create_dir(&folder).unwrap();
        for number in 0..20 {
            write(&folder.join(format!("{number}.txt")), "plain");
        }
        fill(&folder);
        let share = Arc::new(CaseShare {
            root: fixture.destination_folder.clone(),
            other: self.other,
            lower_first: self.lower_first,
            names: Names::Identified,
            failing: Mutex::new(self.failing.into_iter().map(OsString::from).collect()),
            fails: self.fails,
            creating: Mutex::default(),
            listed: AtomicUsize::default(),
            copied: AtomicUsize::default(),
        });
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let mut engine = fixture
            .engine(Arc::clone(&share) as Arc<dyn Provider>)
            .with_copy_workers(self.workers)
            .with_move_by_copying_question(|_| true)
            .with_failure_question(move |item: &FailedItem| {
                log.lock().unwrap().push(item.name.clone());
                share.failing.lock().unwrap().clear();
                self.answer
            });
        let request = if self.moves {
            Request::Move(ConflictPolicy::Skip)
        } else {
            Request::Copy(ConflictPolicy::Skip)
        };
        let result = fixture.run(&mut engine, &[&folder], request);
        fixture.assert_no_staging();
        let asked = asked.lock().unwrap().clone();
        Ran {
            fixture,
            result,
            asked,
        }
    }
}

impl Ran {
    /// What `path` holds below the source and below the destination.
    fn both(&self, path: &str) -> [Option<String>; 2] {
        let source = self.fixture.source_folder.join("notes").join(path);
        let landed = self.fixture.destination_folder.join("notes").join(path);
        [source, landed].map(|path| fs::read_to_string(path).ok())
    }

    /// Asserts that each file of `files` still is as it was, on one side
    /// or the other, and on the share only as a whole.
    fn assert_nothing_lost(&self, case: Case, files: [(&str, &str); 2]) {
        for (path, contents) in files {
            let both = self.both(path);
            let whole = both.iter().flatten().all(|found| found == contents);
            assert!(
                whole && both.iter().any(Option::is_some),
                "{case:?}: {path} is lost: {both:?}, {:?}",
                self.result
            );
        }
    }
}

const FILES: [(&str, &str); 2] = [("A.txt", "upper"), ("a.txt", "lower")];

fn two_files(folder: &Path) {
    for (name, contents) in FILES {
        write(&folder.join(name), contents);
    }
}

/// `A.txt` and `a.txt`, one of them unreadable: the copy of the other is
/// never removed as what the unreadable one left behind, so a move never
/// removes an original whose copy is gone. The unreadable one is asked
/// about while its name is free; once the other one has the name, the
/// folder is not copied, and the message names the file.
///
/// parity: XFER-002, XFER-013, OPS-047
#[test]
fn an_unreadable_file_never_takes_its_case_twin_with_it() {
    for case in Case::all(["A.txt", "a.txt"], Fails::Unreadable) {
        let ran = case.run(two_files);

        ran.assert_nothing_lost(case, FILES);
        let failing = case.failing.unwrap();
        if case.workers == 1 && case.fails_first() {
            assert_eq!(
                ran.asked[0],
                format!("notes/{failing}"),
                "{case:?}: {:?}",
                ran.result
            );
        }
        let published = ran.fixture.destination_folder.join("notes").exists();
        if case.answer == FailureAnswer::Cancel && ran.asked[0] != "notes" {
            assert!(ran.result.cancelled && !published, "{case:?}: {:?}", ran.result);
            continue;
        }
        let told = ran.result.errors.iter().any(|error| error.contains(".txt"));
        assert!(told, "{case:?}: {:?}", ran.result);
        if case.workers == 1 {
            let skipped = case.fails_first() && case.answer == FailureAnswer::Skip;
            assert_eq!(published, skipped, "{case:?}: {:?}", ran.result);
        }
    }
}

/// The same when the connection breaks midway: the part that was written
/// is the failing file's own, so it is removed, and only it.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_half_copied_file_is_removed_and_its_case_twin_is_kept() {
    for case in Case::all(["A.txt", "a.txt"], Fails::Midway) {
        let ran = case.run(two_files);

        ran.assert_nothing_lost(case, FILES);
        if case.workers == 1 && case.fails_first() && case.answer == FailureAnswer::Skip {
            let other = if case.lower_first { "A.txt" } else { "a.txt" };
            let landed = list(&ran.fixture.destination_folder.join("notes"));
            assert!(landed.contains(&other.to_owned()), "{case:?}: {landed:?}");
            assert_eq!(landed.len(), 21, "{case:?}: {landed:?}");
        }
    }
}

/// Where the backend does not say whether what is there is the failing
/// copy's, nothing is removed by name and no part is published: the folder
/// fails with the copy's own error, and its originals stay.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_part_nobody_vouches_for_stops_the_folder() {
    for (workers, moves) in [(1, false), (1, true), (4, false), (4, true)] {
        let case = Case {
            workers,
            moves,
            lower_first: false,
            failing: Some("7.txt"),
            fails: Fails::MidwayUnsaid,
            answer: FailureAnswer::Skip,
            other: false,
        };
        let ran = case.run(|_| {});

        assert_eq!(ran.asked, ["notes"], "{case:?}");
        assert_eq!(ran.result.errors, ["notes: No space left on device"]);
        assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
        assert_eq!(list(&ran.fixture.source_folder.join("notes")).len(), 20);
    }
}

/// A big file's name is known to be free before it is copied, where the
/// backend copies it by itself: a full drive leaves only that file out, as
/// before, with its part removed.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_part_of_a_big_file_is_removed_without_a_word_from_the_backend() {
    let case = Case {
        workers: 4,
        moves: true,
        lower_first: false,
        failing: Some("big.bin"),
        fails: Fails::MidwayUnsaid,
        answer: FailureAnswer::Skip,
        other: true,
    };
    let ran = case.run(|folder| write(&folder.join("big.bin"), &"b".repeat(1024 * 1024 + 1)));

    assert_eq!(ran.asked, ["notes/big.bin"], "{:?}", ran.result);
    assert_eq!(list(&ran.fixture.destination_folder.join("notes")).len(), 20);
    assert_eq!(list(&ran.fixture.source_folder.join("notes")), ["big.bin"]);
}

/// The folders `Docs` and `docs` are never merged, and one that cannot be
/// listed, or that the share refuses to create, never takes the other
/// one's copy with it.
///
/// parity: XFER-002, XFER-013, OPS-047
#[test]
fn a_folder_that_fails_never_takes_its_case_twin_with_it() {
    let files = [("Docs/plan.txt", "upper"), ("docs/list.txt", "lower")];
    let mut cases = Case::all(["Docs", "docs"], Fails::Unreadable);
    cases.extend(cases.clone().into_iter().map(|case| Case {
        failing: None,
        ..case
    }));
    for case in cases {
        let ran = case.run(|folder| {
            for (path, contents) in files {
                let path = folder.join(path);
                fs::create_dir(path.parent().unwrap()).unwrap();
                write(&path, contents);
            }
        });

        ran.assert_nothing_lost(case, files);
        assert!(
            ran.result.cancelled || !ran.result.errors.is_empty(),
            "{case:?}: {:?}",
            ran.result
        );
    }
}

/// Two readable twins are not merged and none overwrites the other: the
/// folder is not copied, its originals stay, and the message names the
/// file.
///
/// parity: XFER-002, XFER-013
#[test]
fn two_readable_case_twins_stop_the_folder() {
    for (workers, moves) in [(1, false), (1, true), (4, false), (4, true)] {
        let case = Case {
            workers,
            moves,
            lower_first: false,
            failing: None,
            fails: Fails::Unreadable,
            answer: FailureAnswer::Skip,
            other: false,
        };
        let ran = case.run(two_files);

        let taken = |name| format!("notes: An item named “{name}” already exists. Nothing was overwritten.");
        assert_eq!(ran.result.errors.len(), 1, "{case:?}: {:?}", ran.result);
        // Side by side, either may come first.
        let told = &ran.result.errors[0];
        assert!(
            *told == taken("a.txt") || workers > 1 && *told == taken("A.txt"),
            "{case:?}: {told}"
        );
        assert_eq!(ran.asked, ["notes"], "told while it happens: {case:?}");
        assert!(ran.result.done.is_empty(), "{case:?}: {:?}", ran.result);
        assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
        assert_eq!(list(&ran.fixture.source_folder.join("notes")).len(), 22);
    }
}

/// Two selected twins: the second finds its name taken by the first and is
/// skipped, so it stays where it is.
///
/// parity: XFER-006, XFER-013
#[test]
fn the_second_of_two_selected_case_twins_stays_where_it_is() {
    let fixture = Fixture::new();
    two_files(&fixture.source_folder);
    let mut engine = fixture
        .engine(CaseShare::new(&fixture, false))
        .with_move_by_copying_question(|_| true);
    let [upper, lower] = FILES.map(|(name, _)| fixture.source_folder.join(name));

    let result = fixture.run(
        &mut engine,
        &[&upper, &lower],
        Request::Move(ConflictPolicy::Skip),
    );

    assert_eq!(result.done, [file_uri(&upper)], "{result:?}");
    assert_eq!(result.skipped, [file_uri(&lower)], "{result:?}");
    assert_eq!(list(&fixture.destination_folder), ["A.txt"]);
    assert_eq!(read(&lower), "lower");
}

/// Both selected twins are answered Replace, in one step or, as the
/// answers of a paste are carried out, in one each: the first replaces the
/// item that was there, whichever way that is spelled, and the second,
/// which would replace the first, is asked about and stays. Nothing of it
/// is copied first.
///
/// parity: XFER-009, XFER-013, OPS-047
#[test]
fn replace_never_takes_a_case_twin_the_same_run_put_there() {
    for (moves, steps, existing) in [
        (true, 1, "A.txt"),
        (true, 2, "a.txt"),
        (false, 1, "a.txt"),
        (false, 2, "A.txt"),
    ] {
        let fixture = Fixture::new();
        two_files(&fixture.source_folder);
        write(&fixture.destination_folder.join(existing), "old");
        let share = CaseShare::new(&fixture, false);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let mut engine = fixture
            .engine(Arc::clone(&share) as Arc<dyn Provider>)
            .with_move_by_copying_question(|_| true)
            .with_failure_question(move |item: &FailedItem| {
                let mut asked = log.lock().unwrap();
                asked.push(item.name.clone());
                if asked.len() == 1 {
                    FailureAnswer::Retry
                } else {
                    FailureAnswer::Skip
                }
            });
        let [upper, lower] = FILES.map(|(name, _)| fixture.source_folder.join(name));
        let request = || {
            if moves {
                Request::Move(ConflictPolicy::Replace)
            } else {
                Request::Copy(ConflictPolicy::Replace)
            }
        };

        let results: Vec<TransferResult> = [upper.as_path(), lower.as_path()]
            .chunks(3 - steps)
            .map(|items| fixture.run(&mut engine, items, request()))
            .collect();

        let case = format!("move {moves}, {steps} steps, {existing}: {results:?}");
        let last = results.last().unwrap();
        assert_eq!(results[0].done, [file_uri(&upper)], "{case}");
        assert_eq!(
            last.errors,
            ["a.txt: An item named “a.txt” already exists. Nothing was overwritten."],
            "{case}"
        );
        assert_eq!(
            *asked.lock().unwrap(),
            ["a.txt"; 2],
            "Try Again never replaces it"
        );
        assert_eq!(upper.exists(), !moves, "{case}");
        assert_eq!(read(&lower), "lower", "{case}");
        let landed = list(&fixture.destination_folder);
        assert_eq!(landed.len(), 1, "{case}: {landed:?}");
        assert_eq!(read(&fixture.destination_folder.join(&landed[0])), "upper");
        assert_eq!(share.copied.load(Ordering::SeqCst), 1, "{case}");
        assert_eq!(
            share.listed.load(Ordering::SeqCst),
            0,
            "a drive says who they are"
        );
        fixture.assert_no_staging();
    }
}

/// Where case counts, `A.txt` and `a.txt` are two items, and each
/// replaces its own.
///
/// parity: XFER-009
#[test]
fn two_items_the_destination_tells_apart_are_both_replaced() {
    let fixture = Fixture::new();
    two_files(&fixture.source_folder);
    let twins = FILES.map(|(name, _)| {
        write(&fixture.destination_folder.join(name), "old");
        fixture.source_folder.join(name)
    });

    let result = fixture.run(
        &mut fixture.engine(local::local()),
        &[&twins[0], &twins[1]],
        Request::Move(ConflictPolicy::Replace),
    );

    assert_eq!(result.done.len(), 2, "{result:?}");
    for (name, contents) in FILES {
        assert_eq!(read(&fixture.destination_folder.join(name)), contents);
    }
}

/// Two folders that merge into one, whether that was there or is the
/// first of them: a file the first one brought is not replaced by the
/// second one's of the same name, which stays in its folder.
///
/// parity: XFER-009, XFER-013
#[test]
fn a_merged_folder_never_replaces_what_an_earlier_one_brought() {
    for merges in [true, false] {
        let fixture = Fixture::new();
        let sources = ["one/Docs", "two/docs"].map(|folder| fixture.source_folder.join(folder));
        for (folder, contents) in sources.iter().zip(["one", "two"]) {
            fs::create_dir_all(folder.join("inner")).unwrap();
            write(&folder.join("inner/plan.txt"), contents);
        }
        if merges {
            fs::create_dir_all(fixture.destination_folder.join("DOCS/inner")).unwrap();
            write(&fixture.destination_folder.join("DOCS/inner/plan.txt"), "old");
        }
        let mut engine = fixture
            .engine(CaseShare::new(&fixture, false))
            .with_move_by_copying_question(|_| true);

        let result = fixture.run(
            &mut engine,
            &[&sources[0], &sources[1]],
            Request::Move(ConflictPolicy::Replace),
        );

        assert_eq!(result.done, [file_uri(&sources[0])], "{result:?}");
        assert_eq!(
            result.errors,
            ["docs: An item named “plan.txt” already exists. Nothing was overwritten."]
        );
        assert_eq!(read(&sources[1].join("inner/plan.txt")), "two", "{merges}");
        let folder = list(&fixture.destination_folder);
        assert_eq!(folder.len(), 1, "{folder:?}");
        let landed = fixture.destination_folder.join(&folder[0]).join("inner/plan.txt");
        assert_eq!(read(&landed), "one", "{merges}");
        fixture.assert_no_staging();
    }
}

/// Replacing files on a share lists none of its folders: names that are
/// not alike need no question.
///
/// parity: XFER-009
#[test]
fn replacing_items_of_other_names_lists_no_folder() {
    let fixture = Fixture::new();
    let sources: Vec<PathBuf> = (0..20)
        .map(|number| {
            let name = format!("{number}.txt");
            write(&fixture.destination_folder.join(&name), "old");
            write(&fixture.source_folder.join(&name), "new");
            fixture.source_folder.join(name)
        })
        .collect();
    let share = CaseShare::new(&fixture, false);
    let mut engine = fixture.engine(Arc::clone(&share) as Arc<dyn Provider>);
    let sources: Vec<&Path> = sources.iter().map(PathBuf::as_path).collect();

    let result = fixture.run(&mut engine, &sources, Request::Copy(ConflictPolicy::Replace));

    assert_eq!(result.done.len(), 20, "{result:?}");
    assert_eq!(share.listed.load(Ordering::SeqCst), 0);
}

/// A share does not say who an item is, so its listing decides: with one
/// name in it the twins are one item and the second is refused, also when
/// the folder cannot be listed; with both, each replaces its own.
///
/// parity: XFER-009, XFER-013
#[test]
fn a_share_tells_twins_apart_by_its_listing() {
    for (names, replaced) in [
        (Names::Listed, 1),
        (Names::Unlistable, 1),
        (Names::ListedWithCase, 2),
    ] {
        let fixture = Fixture::new();
        two_files(&fixture.source_folder);
        write(&fixture.destination_folder.join("A.txt"), "old");
        if names == Names::ListedWithCase {
            write(&fixture.destination_folder.join("a.txt"), "old");
        }
        let mut share = Arc::into_inner(CaseShare::new(&fixture, false)).unwrap();
        share.names = names;
        let mut engine = fixture
            .engine(Arc::new(share))
            .with_move_by_copying_question(|_| true);
        let twins = FILES.map(|(name, _)| fixture.source_folder.join(name));

        let result = fixture.run(
            &mut engine,
            &[&twins[0], &twins[1]],
            Request::Move(ConflictPolicy::Replace),
        );

        assert_eq!(result.done.len(), replaced, "{result:?}");
        assert_eq!(result.errors.len(), 2 - replaced, "{result:?}");
        assert_eq!(read(&fixture.destination_folder.join("A.txt")), "upper");
        assert_eq!(twins[1].exists(), replaced == 1);
        let left = [&twins[1], &fixture.destination_folder.join("a.txt")];
        assert!(left
            .into_iter()
            .any(|path| path.exists() && read(path) == "lower"));
    }
}

/// A run resumed after a crash knows the twin that arrived before it, on a
/// share that says nothing of who an item is: its journal has only digests,
/// so the listing says how the twin is spelled.
///
/// parity: OPS-038, XFER-009
#[test]
fn a_resumed_run_knows_a_twin_that_arrived_before_the_crash() {
    for (names, replaced) in [
        (Names::Listed, false),
        (Names::Unlistable, false),
        (Names::ListedWithCase, true),
    ] {
        let fixture = Fixture::new();
        two_files(&fixture.source_folder);
        for (name, _) in FILES {
            write(&fixture.destination_folder.join(name), "old");
            if names != Names::ListedWithCase {
                break;
            }
        }
        let mut share = Arc::into_inner(CaseShare::new(&fixture, false)).unwrap();
        share.names = names;
        let share: Arc<dyn Provider> = Arc::new(share);
        let twins = FILES.map(|(name, _)| fixture.source_folder.join(name));
        let [running, crashed] = ["running", "crashed"].map(|name| fixture.source_folder.join(name));
        fs::create_dir(&crashed).unwrap();
        let replace = |twin: &Path, run: &JournalRun| {
            let mut engine = fixture
                .engine(Arc::clone(&share))
                .with_move_by_copying_question(|_| true)
                .with_journal(Some(run.journal()));
            fixture.run(&mut engine, &[twin], Request::Move(ConflictPolicy::Replace))
        };
        let uris = twins.clone().map(|twin| file_uri(&twin));
        let run = JournalFolder::new(&running)
            .start(TransferMode::Move, "file:///fictional", &uris)
            .unwrap();
        let first = replace(&twins[0], &run);
        // What the disk holds as the app stops here.
        for file in fs::read_dir(&running).unwrap().flatten() {
            fs::copy(file.path(), crashed.join(file.file_name())).unwrap();
        }
        let resumed = JournalFolder::new(&crashed)
            .collect()
            .remove(0)
            .resume(&uris[1..]);
        let second = replace(&twins[1], &resumed);
        let results = [first, second];

        assert_eq!(results[0].done.len(), 1, "{names:?}: {results:?}");
        assert_eq!(
            results[1].done.len(),
            usize::from(replaced),
            "{names:?}: {results:?}"
        );
        assert_eq!(read(&fixture.destination_folder.join("A.txt")), "upper");
        assert_eq!(twins[1].exists(), !replaced);
    }
}

/// What happens at a request, once: an error, or a panic as the app is
/// killed.
type Interruption = Box<dyn FnOnce() -> TransferError + Send>;

/// A [`CaseShare`] on which one request goes wrong.
struct Unsteady {
    share: CaseShare,
    /// After the first rename was made, or refused.
    after_rename: Mutex<Option<Interruption>>,
    /// Instead of the first copy.
    at_copy: Mutex<Option<Interruption>>,
}

impl Unsteady {
    fn renamed(&self, result: Result<(), TransferError>) -> Result<(), TransferError> {
        let trouble = self.after_rename.lock().unwrap().take();
        trouble.map_or(result, |trouble| Err(trouble()))
    }
}

impl Provider for Unsteady {
    fn base(&self) -> Option<&dyn Provider> {
        Some(&self.share)
    }

    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        let trouble = self.at_copy.lock().unwrap().take();
        if let Some(trouble) = trouble {
            return Err(trouble());
        }
        self.share.copy_file(node, target, cancel, progress)
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        self.renamed(self.share.move_native(node, target, cancel))
    }

    fn replace_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        self.renamed(self.share.replace_native(node, target, cancel))
    }
}

/// Moves on the share at the destination of `fixture`, which says nothing
/// of who an item is, with a journal. A kill leaves the journal's files,
/// and the next run goes on from them.
struct UnsteadyRun {
    fixture: Fixture,
    share: Arc<Unsteady>,
    engine: TransferEngine,
    journals: PathBuf,
    /// Held while a run lives.
    runs: Vec<JournalRun>,
}

impl UnsteadyRun {
    /// `files` are at the destination, or where their path says.
    fn new(
        files: &[(&Path, &str)],
        after_rename: Option<Interruption>,
        at_copy: Option<Interruption>,
    ) -> Self {
        let fixture = Fixture::new();
        for (path, text) in files {
            write_below(&fixture.destination_folder.join(path), text);
        }
        let mut share = Arc::into_inner(CaseShare::new(&fixture, false)).unwrap();
        share.names = Names::Listed;
        let share = Arc::new(Unsteady {
            share,
            after_rename: Mutex::new(after_rename),
            at_copy: Mutex::new(at_copy),
        });
        let journals = fixture.source_folder.join("journals");
        let run = JournalFolder::new(journals.join("running"))
            .start(
                TransferMode::Move,
                "file:///fictional",
                &["file:///fictional/a".into()],
            )
            .unwrap();
        let mut this = Self {
            engine: fixture.engine(local::local()),
            fixture,
            share,
            journals,
            runs: Vec::new(),
        };
        this.go_on_with(run);
        this
    }

    fn go_on_with(&mut self, run: JournalRun) {
        let share = Arc::clone(&self.share) as Arc<dyn Provider>;
        let engine = self.fixture.engine(share).with_journal(Some(run.journal()));
        self.engine = engine.with_move_by_copying_question(|_| true);
        self.runs.push(run);
    }

    /// Moves the item at `path` to the destination; `None` when the app
    /// was killed, which then goes on with a new engine.
    fn move_item(&mut self, path: &Path, policy: ConflictPolicy) -> Option<TransferResult> {
        let item = self.fixture.destination_folder.join(path);
        let moved = catch_unwind(AssertUnwindSafe(|| {
            self.fixture
                .run(&mut self.engine, &[&item], Request::Move(policy))
        }));
        if moved.is_err() {
            let crashed = self.journals.join("crashed");
            fs::create_dir(&crashed).unwrap();
            for file in fs::read_dir(self.journals.join("running")).unwrap().flatten() {
                fs::copy(file.path(), crashed.join(file.file_name())).unwrap();
            }
            let left = JournalFolder::new(&crashed).collect().remove(0);
            self.go_on_with(left.resume(&["file:///fictional/b".into()]));
        }
        moved.ok()
    }
}

/// The answer to a rename that puts the first item at the destination gets
/// lost, or the app is killed before it comes. The item is there, and the
/// second one does not replace it, whether it has the same name or one the
/// share takes for the same.
///
/// parity: OPS-038, XFER-009
#[test]
fn an_item_whose_move_nobody_confirmed_is_not_replaced() {
    let (skip, replace) = (ConflictPolicy::Skip, ConflictPolicy::Replace);
    for second in ["two/plan.txt", "two/PLAN.txt"].map(Path::new) {
        for (policy, is_there, is_killed) in [
            (skip, false, false),
            (skip, false, true),
            (replace, false, false),
            (replace, false, true),
            (replace, true, false),
        ] {
            let first = Path::new("one/plan.txt");
            let mut files = vec![(first, "one"), (second, "two")];
            if is_there {
                files.push((Path::new("plan.txt"), "old"));
            }
            let trouble: Interruption = Box::new(move || {
                assert!(!is_killed, "killed");
                TransferError::failed("Connection reset by peer")
            });
            let mut run = UnsteadyRun::new(&files, Some(trouble), None);

            let moved = run.move_item(first, policy);
            let result = run.move_item(second, replace).expect("a result");

            let case = format!("{second:?}, {policy:?}, {is_there}, {is_killed}: {moved:?}, {result:?}");
            assert_eq!(moved.is_none(), is_killed, "{case}");
            let there = &run.fixture.destination_folder;
            assert_eq!(read(&there.join("plan.txt")), "one", "{case}");
            assert_eq!(read(&there.join(second)), "two", "{case}");
            let name = second.file_name().unwrap().to_string_lossy();
            let refused = format!("An item named “{name}” already exists. Nothing was overwritten.");
            assert_eq!(result.errors, [format!("{name}: {refused}")], "{case}");
        }
    }
}

/// A move that was not made leaves nothing that stands in the way of the
/// same item later: neither one that failed, nor one the share cannot make,
/// whose copy the app was killed in.
///
/// parity: OPS-038, OPS-047, XFER-009
#[test]
fn an_item_that_never_arrived_is_moved_later() {
    let name = Path::new("plan.txt");
    for is_there in [false, true] {
        for is_killed in [false, true] {
            let outside = tempfile::tempdir().unwrap();
            let item = outside.path().join(name);
            let mut files = vec![(item.as_path(), "new")];
            if is_there {
                files.push((name, "old"));
            }
            let trouble: Interruption = Box::new(move || {
                assert!(!is_killed, "killed");
                TransferError::failed("Connection reset by peer")
            });
            // Nothing is renamed onto the share from elsewhere.
            let mut run = if is_killed {
                UnsteadyRun::new(&files, None, Some(trouble))
            } else {
                UnsteadyRun::new(&files, Some(trouble), None)
            };

            let first = run.move_item(&item, ConflictPolicy::Replace);
            let second = run.move_item(&item, ConflictPolicy::Replace).expect("a result");

            let case = format!("{is_there}, {is_killed}: {first:?}, {second:?}");
            assert_eq!(first.is_none(), is_killed, "{case}");
            assert_eq!(second.done.len(), 1, "{case}");
            assert_eq!(read(&run.fixture.destination_folder.join(name)), "new", "{case}");
            assert!(!item.exists(), "{case}");
        }
    }
}

/// Try Again after a folder's merge stopped half way replaces what the
/// first attempt put there, as its originals are all still in place; but
/// not what another item brought.
///
/// parity: XFER-009, OPS-047
#[test]
fn try_again_replaces_what_the_first_attempt_put_there() {
    for (moves, brought) in [(true, false), (false, false), (true, true)] {
        let fixture = Fixture::new();
        let folder = fixture.source_folder.join("Docs");
        for name in ["a.txt", "b.txt", "c.txt"] {
            write_below(&folder.join(name), "new");
            write_below(&fixture.destination_folder.join("Docs").join(name), "old");
        }
        let other = fixture.source_folder.join("other/Docs");
        write_below(&other.join("a.txt"), "other");
        // A folder where `b.txt` goes stops the merge until it is removed.
        let clash = fixture.destination_folder.join("Docs/b.txt");
        fs::remove_file(&clash).unwrap();
        fs::create_dir(&clash).unwrap();
        let mut engine = fixture
            .engine(CaseShare::new(&fixture, false))
            .with_move_by_copying_question(|_| true)
            .with_failure_question(move |_: &FailedItem| {
                if fs::remove_dir(&clash).is_ok() {
                    FailureAnswer::Retry
                } else {
                    FailureAnswer::Skip
                }
            });
        let items: &[&Path] = if brought { &[&other, &folder] } else { &[&folder] };
        let request = if moves {
            Request::Move(ConflictPolicy::Replace)
        } else {
            Request::Copy(ConflictPolicy::Replace)
        };

        let result = fixture.run(&mut engine, items, request);

        assert_eq!(result.errors.len(), usize::from(brought), "{result:?}");
        let landed = fixture.destination_folder.join("Docs");
        assert_eq!(read(&landed.join("a.txt")), if brought { "other" } else { "new" });
        if !brought {
            assert_eq!(read(&landed.join("c.txt")), "new");
        }
        assert_eq!(folder.join("a.txt").exists(), !moves || brought);
    }
}

/// Writes `text` to `path`, whose folders are made first.
fn write_below(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write(path, text);
}
