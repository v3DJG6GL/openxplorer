// SPDX-License-Identifier: AGPL-3.0-only
//! Entries of one folder whose names the destination takes for the same,
//! such as `A.txt` and `a.txt` on a share: both arrive, the later one with
//! a number, and whatever fails, and whatever the user answers, neither is
//! lost.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ox_core::transfer::{
    Cancellation, ConflictPolicy, CopyOptions, CopyVerify, FailedItem, FailureAnswer, FilesystemInfo,
    ItemIdentity, JournalFolder, Node, NodeInfo, Operation, Progress, TransferError, TransferMode,
    TransferResult, UnstorableAnswer, WriteStream,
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

/// What the destination is; each ignores case in names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// An SMB share.
    Share,
    /// Another remote location, such as an SFTP server.
    Remote,
    /// A USB stick formatted with FAT.
    Stick,
}

/// What goes wrong with the staging folder a file is copied into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trouble {
    /// Before the file of this name is copied, another program creates one
    /// called so, in capitals.
    Stranger(&'static str),
    /// The server calls every name taken.
    AllTaken,
    /// The app crashes when the file of this name is copied.
    Crash(&'static str),
}

/// A destination at `root` that ignores case in names. Nothing is moved
/// onto it by a rename.
struct CaseShare {
    root: PathBuf,
    place: Place,
    trouble: Option<Trouble>,
    /// The questions the destination was asked, by the name they are about.
    questions: Mutex<Vec<(&'static str, OsString)>>,
    /// Lists `a.txt` before `A.txt`.
    lower_first: bool,
    /// The names whose copy fails, or whose folder cannot be listed.
    failing: Mutex<HashSet<OsString>>,
    fails: Fails,
    /// The server finds a name free and takes it in one step.
    creating: Mutex<()>,
}

impl CaseShare {
    /// The share at `fixture`'s destination, on which every copy works.
    fn new(fixture: &Fixture, lower_first: bool) -> Arc<Self> {
        Arc::new(Self {
            root: fixture.destination_folder.clone(),
            place: Place::Share,
            trouble: None,
            questions: Mutex::default(),
            lower_first,
            failing: Mutex::default(),
            fails: Fails::Unreadable,
            creating: Mutex::default(),
        })
    }

    /// `node`'s item as the share finds it: under the name it was created
    /// with, whatever the case it is asked for in.
    fn stored(&self, node: &LocalNode) -> LocalNode {
        let Ok(below) = node.local_path().strip_prefix(&self.root) else {
            return node.clone();
        };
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

    /// Records the question `kind` about an item on the share.
    fn asked(&self, kind: &'static str, node: &LocalNode) {
        if self.is_inside(node.local_path()) {
            self.questions.lock().unwrap().push((kind, node.name()));
        }
    }

    fn is_failing(&self, node: &LocalNode) -> bool {
        self.failing.lock().unwrap().contains(&node.name()) && !self.is_inside(node.local_path())
    }
}

impl Provider for CaseShare {
    fn is_on_share(&self, node: &LocalNode) -> bool {
        self.is_inside(node.local_path()) && self.place == Place::Share
    }

    fn path(&self, node: &LocalNode) -> Option<PathBuf> {
        (!self.is_inside(node.local_path())).then(|| node.local_path().to_path_buf())
    }

    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        let kind = match self.place {
            _ if !self.is_inside(node.local_path()) => "ext4",
            Place::Share => "cifs",
            Place::Remote => "sftp",
            Place::Stick => "msdos",
        };
        Some(FilesystemInfo {
            kind: Some(kind.into()),
            // Known, so that the run counts its files.
            free: Some(1 << 40),
            id: Some(kind.into()),
        })
    }

    fn exists(&self, node: &LocalNode, _cancel: Option<&Cancellation>) -> bool {
        self.asked("exists", node);
        self.stored(node).local_exists()
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        self.asked("info", node);
        self.stored(node).local_info(cancel)
    }

    fn children(
        &self,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<Vec<Box<dyn Node>>, TransferError> {
        if self.is_failing(node) {
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        self.asked("children", node);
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
        match self.trouble {
            Some(Trouble::AllTaken) => return Err(TransferError::Exists("File exists".into())),
            Some(Trouble::Crash(name)) if node.name() == name => panic!("simulated crash"),
            Some(Trouble::Stranger(name)) if node.name() == name => {
                let theirs = local::local_path_of(target).with_file_name(name.to_uppercase());
                write(&theirs, "theirs");
            }
            _ => {}
        }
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

    fn create_stream(&self, node: &LocalNode) -> Result<Box<dyn WriteStream>, TransferError> {
        let _step = self.creating.lock().unwrap();
        self.stored(node).local_create_stream()
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        if self.is_inside(node.local_path()) != self.is_inside(&local::local_path_of(target)) {
            return Err(TransferError::NotSupported("Operation not supported".into()));
        }
        self.stored(node)
            .local_move_native(&self.stored_target(node, target), cancel)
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
    place: Place,
}

/// What became of the folder.
struct Ran {
    fixture: Fixture,
    result: TransferResult,
    /// The entries the user was asked about.
    asked: Vec<String>,
    /// The bytes copied and the files finished, as the last report while a
    /// file was copied counts them.
    counted: (u64, u64),
}

impl Case {
    /// Every combination of one file at a time or several, copy or move,
    /// and either twin first, where everything can be read.
    fn readable(place: Place) -> Vec<Self> {
        let mut cases = Vec::new();
        for workers in [1, 4] {
            for moves in [false, true] {
                for lower_first in [false, true] {
                    cases.push(Self {
                        workers,
                        moves,
                        lower_first,
                        failing: None,
                        fails: Fails::Unreadable,
                        answer: FailureAnswer::Skip,
                        place,
                    });
                }
            }
        }
        cases
    }

    /// Each of [`Self::readable`] on every place, with either of `twins`
    /// failing and each answer.
    fn failing(twins: [&'static str; 2], fails: Fails) -> Vec<Self> {
        let mut cases = Vec::new();
        for place in [Place::Share, Place::Remote, Place::Stick] {
            for case in Self::readable(place) {
                for failing in twins {
                    for answer in [FailureAnswer::Skip, FailureAnswer::Retry, FailureAnswer::Cancel] {
                        cases.push(Self {
                            failing: Some(failing),
                            fails,
                            answer,
                            ..case
                        });
                    }
                }
            }
        }
        cases
    }

    /// The first of `twins` in the folder's order, then the other.
    fn in_order<T: Copy>(&self, twins: [T; 2]) -> [T; 2] {
        let [upper, lower] = twins;
        if self.lower_first {
            [lower, upper]
        } else {
            [upper, lower]
        }
    }

    fn share(&self, fixture: &Fixture) -> CaseShare {
        CaseShare {
            root: fixture.destination_folder.clone(),
            place: self.place,
            trouble: None,
            questions: Mutex::default(),
            lower_first: self.lower_first,
            failing: Mutex::new(self.failing.into_iter().map(OsString::from).collect()),
            fails: self.fails,
            creating: Mutex::default(),
        }
    }

    /// Runs over a folder that `fill` fills. Retry is answered once the
    /// failing entry works again.
    fn run(self, fill: impl Fn(&Path)) -> Ran {
        self.run_with(None, CopyOptions::default(), fill)
    }

    /// [`Self::run`] with `trouble` in the staging folder, and files copied
    /// as `options` says.
    fn run_with(self, trouble: Option<Trouble>, options: CopyOptions, fill: impl Fn(&Path)) -> Ran {
        let fixture = Fixture::new();
        let folder = notes(&fixture, fill);
        let share = Arc::new(CaseShare {
            trouble,
            ..self.share(&fixture)
        });
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let counts = Arc::new(Mutex::new((0, 0)));
        let counted = Arc::clone(&counts);
        let mut engine = fixture
            .engine(Arc::clone(&share) as Arc<dyn Provider>)
            .with_copy_options(options)
            .with_copy_workers(self.workers)
            .with_move_by_copying_question(|_| true)
            .with_unstorable_question(|_| UnstorableAnswer::ReplaceAll)
            .with_progress(move |progress: Progress| {
                if let (Some(bytes), Some(files)) = (progress.bytes, progress.items) {
                    *counted.lock().unwrap() = (bytes.batch_written, files.done);
                }
            })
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
        let counted = *counts.lock().unwrap();
        Ran {
            fixture,
            result,
            asked,
            counted,
        }
    }
}

/// The folder `notes` in `fixture`'s source folder, with 20 ordinary files
/// and what `fill` adds.
fn notes(fixture: &Fixture, fill: impl Fn(&Path)) -> PathBuf {
    let folder = fixture.source_folder.join("notes");
    fs::create_dir(&folder).unwrap();
    for number in 0..20 {
        write(&folder.join(format!("{number}.txt")), "plain");
    }
    fill(&folder);
    folder
}

/// The files below `folder`, by path, with what each holds; the 20
/// ordinary ones of [`notes`] are checked and left out. Empty without
/// `folder`.
fn files_in(folder: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let below = path.strip_prefix(folder).unwrap().to_str().unwrap().to_owned();
                files.push((below, read(&path)));
            }
        }
    }
    files.sort();
    let all = files.len();
    files.retain(|(_, contents)| contents != "plain");
    assert!(all == 0 || all - files.len() == 20, "an ordinary file is missing");
    files
}

/// `files` as [`files_in`] lists them.
fn listed(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut files: Vec<_> = files
        .iter()
        .map(|(path, contents)| ((*path).to_owned(), (*contents).to_owned()))
        .collect();
    files.sort();
    files
}

impl Ran {
    /// The files that arrived, and those still in the source folder.
    fn arrived(&self) -> Vec<(String, String)> {
        files_in(&self.fixture.destination_folder.join("notes"))
    }

    fn left(&self) -> Vec<(String, String)> {
        files_in(&self.fixture.source_folder.join("notes"))
    }

    /// Asserts that both `twins` arrived whole, the later one under its
    /// name in `numbered`, and that a move took both originals away.
    /// Side by side, either may come first.
    fn assert_both_arrived(&self, case: Case, twins: [(&str, &str); 2], numbered: [&str; 2]) {
        let [upper, lower] = twins;
        let upper_first = listed(&[upper, (numbered[1], lower.1)]);
        let lower_first = listed(&[lower, (numbered[0], upper.1)]);
        let expected = case.in_order([&upper_first, &lower_first]);
        let arrived = self.arrived();
        assert!(
            arrived == *expected[0] || case.workers > 1 && arrived == *expected[1],
            "{case:?}: {arrived:?}, {:?}",
            self.result
        );
        assert!(self.result.errors.is_empty(), "{case:?}: {:?}", self.result);
        assert_eq!(self.result.done.len(), 1, "{case:?}");
        self.assert_originals(case, &twins);
    }

    /// Asserts that a copy left all of `twins`, and a move nothing, not even
    /// the folder.
    fn assert_originals(&self, case: Case, twins: &[(&str, &str)]) {
        if case.moves {
            let folder = self.fixture.source_folder.join("notes");
            assert!(!folder.exists(), "{case:?}: {:?}", list(&folder));
        } else {
            assert_eq!(self.left(), listed(twins), "{case:?}");
        }
    }

    /// Asserts what the answer about the failing one of `twins` promises:
    /// Retry copies it too, Skip leaves only it out, and stays where it
    /// is, and Cancel changes nothing.
    fn assert_answered(&self, case: Case, twins: [(&str, &str); 2], numbered: [&str; 2]) {
        let failing = case.failing.unwrap();
        assert_eq!(self.asked, [format!("notes/{failing}")], "{case:?}");
        let is_failing = |twin: &(&str, &str)| twin.0.split('/').next() == Some(failing);
        match case.answer {
            FailureAnswer::Retry => self.assert_both_arrived(case, twins, numbered),
            FailureAnswer::Skip => {
                let index = twins.iter().position(|twin| !is_failing(twin)).unwrap();
                let (name, contents) = twins[index];
                let arrived = self.arrived();
                assert_eq!(arrived, listed(&[(name, contents)]), "{case:?}");
                let left = if case.moves {
                    &twins[1 - index..][..1]
                } else {
                    &twins[..]
                };
                let folder = self.fixture.source_folder.join("notes");
                if case.moves {
                    assert_eq!(list(&folder), [failing], "{case:?}");
                    assert_eq!(read(&folder.join(left[0].0)), left[0].1);
                } else {
                    assert_eq!(self.left(), listed(left), "{case:?}");
                }
                // A move also says how many items it kept.
                let messages = if case.moves { 2 } else { 1 };
                assert_eq!(self.result.errors.len(), messages, "{case:?}: {:?}", self.result);
                assert!(
                    self.result.errors[messages - 1].contains(failing),
                    "{:?}",
                    self.result
                );
            }
            _ => {
                assert!(self.result.cancelled, "{case:?}: {:?}", self.result);
                assert!(list(&self.fixture.destination_folder).is_empty(), "{case:?}");
                assert_eq!(self.left(), listed(&twins), "{case:?}");
            }
        }
    }
}

const FILES: [(&str, &str); 2] = [("A.txt", "upper"), ("a.txt", "lower")];
const NUMBERED_FILES: [&str; 2] = ["A (2).txt", "a (2).txt"];
const FOLDERS: [(&str, &str); 2] = [("Docs/plan.txt", "upper"), ("docs/list.txt", "lower")];
const NUMBERED_FOLDERS: [&str; 2] = ["Docs (2)/plan.txt", "docs (2)/list.txt"];

/// Writes `files` below `folder`.
fn fill(folder: &Path, files: &[(&str, &str)]) {
    for (path, contents) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write(&path, contents);
    }
}

fn two_files(folder: &Path) {
    fill(folder, &FILES);
}

/// `A.txt` and `a.txt` both arrive, the later one as `a (2).txt`, without a
/// question, on a share, another remote location and a USB stick, and the
/// progress counts each file and its bytes once.
///
/// parity: XFER-002, XFER-013, XFER-028
#[test]
fn the_second_of_two_case_twins_gets_a_number() {
    for place in [Place::Share, Place::Remote, Place::Stick] {
        for case in Case::readable(place) {
            let ran = case.run(two_files);

            ran.assert_both_arrived(case, FILES, NUMBERED_FILES);
            assert!(ran.asked.is_empty(), "{case:?}: {:?}", ran.asked);
            assert_eq!(ran.counted, (22 * 5, 21), "{case:?}: the last of 22 files");
        }
    }
}

/// The folders `Docs` and `docs` are never merged: the later one arrives
/// with everything in it as `docs (2)`, also where the server calls a taken
/// name a denied permission.
///
/// parity: XFER-002, XFER-013
#[test]
fn the_second_of_two_folder_twins_gets_a_number_and_keeps_what_is_in_it() {
    for place in [Place::Share, Place::Remote, Place::Stick] {
        for case in Case::readable(place) {
            let ran = case.run(|folder| fill(folder, &FOLDERS));

            ran.assert_both_arrived(case, FOLDERS, NUMBERED_FOLDERS);
            assert!(ran.asked.is_empty(), "{case:?}: {:?}", ran.asked);
        }
    }
}

/// `A.txt` and `a.txt`, one of them unreadable: the user is asked about it
/// alone, and the copy of the other is never removed as what the unreadable
/// one left behind, so a move never removes an original whose copy is gone.
///
/// parity: XFER-002, XFER-013, OPS-047
#[test]
fn an_unreadable_file_never_takes_its_case_twin_with_it() {
    for case in Case::failing(["A.txt", "a.txt"], Fails::Unreadable) {
        let ran = case.run(two_files);

        ran.assert_answered(case, FILES, NUMBERED_FILES);
    }
}

/// The same when the connection breaks midway: the part that was written
/// is the failing file's own, so it is removed, and only it.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_half_copied_file_is_removed_and_its_case_twin_is_kept() {
    for case in Case::failing(["A.txt", "a.txt"], Fails::Midway) {
        let ran = case.run(two_files);

        ran.assert_answered(case, FILES, NUMBERED_FILES);
    }
}

/// The same for the folders `Docs` and `docs`, one of which cannot be
/// listed.
///
/// parity: XFER-002, XFER-013, OPS-047
#[test]
fn a_folder_that_fails_never_takes_its_case_twin_with_it() {
    for case in Case::failing(["Docs", "docs"], Fails::Unreadable) {
        let ran = case.run(|folder| fill(folder, &FOLDERS));

        ran.assert_answered(case, FOLDERS, NUMBERED_FOLDERS);
    }
}

/// Three and more twins count on, no number takes the name another entry
/// has already, and a long name is shortened to fit.
///
/// parity: XFER-002
#[test]
fn numbers_go_on_and_never_take_another_entrys_name() {
    let long = "n".repeat(251);
    let (long_upper, long_lower) = (format!("{}.txt", long.to_uppercase()), format!("{long}.txt"));
    for place in [Place::Share, Place::Stick] {
        for case in Case::readable(place).into_iter().filter(|case| !case.lower_first) {
            let files = [
                ("README", "1"),
                ("ReadMe", "2"),
                ("Readme", "3"),
                // Listed after those that need a number.
                ("readme (2)", "4"),
                (long_upper.as_str(), "5"),
                (long_lower.as_str(), "6"),
            ];
            let ran = case.run(|folder| fill(folder, &files));

            assert!(ran.result.errors.is_empty(), "{case:?}: {:?}", ran.result);
            ran.assert_originals(case, &files);
            let arrived = ran.arrived();
            let mut contents: Vec<&str> = arrived.iter().map(|(_, contents)| contents.as_str()).collect();
            contents.sort_unstable();
            assert_eq!(contents, ["1", "2", "3", "4", "5", "6"], "{case:?}: {arrived:?}");
            assert!(
                arrived.contains(&("readme (2)".into(), "4".into())),
                "{arrived:?}"
            );
            if case.workers == 1 {
                let short = format!("{} (2).txt", "n".repeat(247));
                let expected = [
                    ("README", "1"),
                    ("ReadMe (3)", "2"),
                    ("Readme (4)", "3"),
                    ("readme (2)", "4"),
                    (long_upper.as_str(), "5"),
                    (short.as_str(), "6"),
                ];
                assert_eq!(arrived, listed(&expected), "{case:?}");
            }
        }
    }
}

/// `a:b` stored as `a_b` beside an `a_b`, on a USB stick, and `a\b` on a
/// share: the entry whose name needs no change keeps it, wherever the
/// folder lists it, and the other one gets a number.
///
/// parity: XFER-028
#[test]
fn an_entry_whose_name_can_stay_keeps_it_beside_one_made_storable() {
    for (place, renamed) in [(Place::Stick, "a:b.txt"), (Place::Share, "a\\b.txt")] {
        for case in Case::readable(place) {
            // `a_b.txt` sorts after both, so the order decides which is first.
            let files = [(renamed, "renamed"), ("a_b.txt", "own")];
            let ran = case.run(|folder| fill(folder, &files));

            assert!(ran.result.errors.is_empty(), "{case:?}: {:?}", ran.result);
            assert_eq!(
                ran.arrived(),
                listed(&[("a_b (2).txt", "renamed"), ("a_b.txt", "own")]),
                "{case:?}"
            );
            ran.assert_originals(case, &files);
        }
    }
}

/// Copies checked by reading them back keep both twins too.
///
/// parity: XFER-002
#[test]
fn checked_copies_number_case_twins() {
    let options = CopyOptions {
        verify: CopyVerify::Full,
        speed_limit_mib: 0,
    };
    for case in Case::readable(Place::Share) {
        let ran = case.run_with(None, options, two_files);

        ran.assert_both_arrived(case, FILES, NUMBERED_FILES);
    }
}

/// A name that something else took in the staging folder, or a server that
/// calls every name taken, leads to no number: the folder stops with the
/// name in its message, nothing of it is published, and the originals stay.
///
/// parity: XFER-002, XFER-013
#[test]
fn a_name_no_entry_took_stops_the_folder() {
    for case in Case::readable(Place::Share) {
        for (trouble, name) in [
            (Trouble::Stranger("z.txt"), Some("z.txt")),
            (Trouble::AllTaken, None),
        ] {
            let files = [FILES[0], FILES[1], ("z.txt", "last")];
            let ran = case.run_with(Some(trouble), CopyOptions::default(), |folder| {
                fill(folder, &files);
            });

            assert_eq!(ran.result.errors.len(), 1, "{case:?}: {:?}", ran.result);
            let told = &ran.result.errors[0];
            assert!(
                told.ends_with("already exists. Nothing was overwritten."),
                "{told}"
            );
            // Side by side, a twin may meet the other program's file first.
            assert!(
                name.is_none_or(|name| told.contains(name) || case.workers > 1),
                "{case:?}: {told}"
            );
            assert_eq!(ran.asked, ["notes"], "{case:?}");
            assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
            assert_eq!(ran.left(), listed(&files), "{case:?}");
        }
    }
}

/// The same after an entry that failed midway was left out: its part, which
/// is removed, does not hide the other program's file.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_removed_part_hides_no_strangers_file() {
    for case in Case::failing(["A.txt", "a.txt"], Fails::Midway) {
        // The other way round, `z.txt` is copied before the entry fails.
        if case.answer != FailureAnswer::Skip || case.workers > 1 || case.lower_first {
            continue;
        }
        let files = [FILES[0], FILES[1], ("z.txt", "last")];
        let stranger = Some(Trouble::Stranger("z.txt"));
        let ran = case.run_with(stranger, CopyOptions::default(), |folder| fill(folder, &files));

        let failing = format!("notes/{}", case.failing.unwrap());
        assert_eq!(
            ran.asked,
            [failing.as_str(), "notes"],
            "{case:?}: {:?}",
            ran.result
        );
        assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
        assert_eq!(ran.left(), listed(&files), "{case:?}");
    }
}

/// With Replace the folder may be merged into one that is there, whose
/// `a (2).txt` nobody agreed to overwrite: twins stop it, as before.
///
/// parity: XFER-002, XFER-009
#[test]
fn case_twins_stop_a_folder_that_replaces() {
    let fixture = Fixture::new();
    let folder = notes(&fixture, two_files);
    let existing = fixture.destination_folder.join("notes");
    fill(&existing, &[("a (2).txt", "theirs")]);

    let result = fixture.copy(
        CaseShare::new(&fixture, false),
        &[&folder],
        ConflictPolicy::Replace,
    );

    assert_eq!(
        result.errors,
        ["notes: An item named “a.txt” already exists. Nothing was overwritten."]
    );
    assert_eq!(list(&existing), ["a (2).txt"]);
    assert_eq!(read(&existing.join("a (2).txt")), "theirs");
    fixture.assert_no_staging();
}

/// Undo of a copy deletes the folder that arrived, with the numbered twin.
/// Undo of a move brings everything back; the twin keeps its number.
///
/// parity: OPS-029, XFER-002
#[test]
fn undo_reaches_the_numbered_twin() {
    for case in Case::readable(Place::Share)
        .into_iter()
        .filter(|case| !case.lower_first)
    {
        let ran = case.run(two_files);
        let arrived = ran.arrived();
        let fixture = &ran.fixture;
        let landed = fixture.destination_folder.join("notes");
        assert_eq!(ran.result.landed[0].destination, file_uri(&landed));
        let mut engine = fixture
            .engine(CaseShare::new(fixture, false))
            .with_move_by_copying_question(|_| true);

        let undone = if case.moves {
            let back = Request::MoveInto(&fixture.source_folder, ConflictPolicy::Skip);
            fixture.run(&mut engine, &[&landed], back)
        } else {
            fixture.run(&mut engine, &[&landed], Request::Delete)
        };

        assert!(undone.errors.is_empty(), "{case:?}: {undone:?}");
        assert!(list(&fixture.destination_folder).is_empty(), "{case:?}");
        let expected = if case.moves { arrived } else { listed(&FILES) };
        assert_eq!(ran.left(), expected, "{case:?}");
    }
}

/// A move that is a rename has nothing to number: both twins keep their
/// names.
///
/// parity: XFER-011
#[test]
fn a_move_by_a_rename_keeps_the_names_of_case_twins() {
    let fixture = Fixture::new();
    let folder = notes(&fixture, two_files);
    let mut engine = fixture.engine(local::local());

    let result = fixture.run(&mut engine, &[&folder], Request::Move(ConflictPolicy::Skip));

    assert!(result.errors.is_empty(), "{result:?}");
    assert_eq!(
        files_in(&fixture.destination_folder.join("notes")),
        listed(&FILES)
    );
}

/// A folder whose copy the app never finished is copied again from its
/// start, so its twins are numbered as in any copy, once.
///
/// parity: XFER-002
#[test]
fn a_resumed_folder_numbers_its_case_twins_once() {
    let files = [FILES[0], FILES[1], ("z.txt", "last")];
    for case in Case::readable(Place::Share)
        .into_iter()
        .filter(|case| !case.moves)
    {
        let fixture = Fixture::new();
        let folder = notes(&fixture, |folder| fill(folder, &files));
        let journals = JournalFolder::new(fixture.root.join("journal")).saving_every(Duration::ZERO);
        let destination = file_uri(&fixture.destination_folder);
        let operation = Operation::Copy {
            destination_folder: &destination,
            policy: ConflictPolicy::Skip,
        };
        let crashing = Arc::new(CaseShare {
            trouble: Some(Trouble::Crash("z.txt")),
            ..case.share(&fixture)
        });
        let crashed = catch_unwind(AssertUnwindSafe(|| {
            let uris = [file_uri(&folder)];
            let run = journals.start(TransferMode::Copy, &destination, &uris).unwrap();
            let mut engine = fixture
                .engine(crashing)
                .with_copy_workers(case.workers)
                .with_journal(Some(run.journal()));
            let _ = engine.run(operation, &uris, &fixture.cancel);
        }));
        assert!(crashed.is_err(), "{case:?}: the copy crashed");
        assert_eq!(list(&fixture.destination_folder).len(), 1, "its staging stays");

        let unfinished = journals.collect().remove(0);
        let remaining = unfinished.remaining();
        let point = unfinished.resume_point();
        let mut engine = fixture
            .engine(Arc::new(case.share(&fixture)))
            .with_copy_workers(case.workers)
            .with_resume(point);
        let result = engine.run(operation, &remaining, &fixture.cancel).unwrap();

        assert!(result.errors.is_empty(), "{case:?}: {result:?}");
        assert_eq!(list(&fixture.destination_folder), ["notes"], "{case:?}");
        let arrived = files_in(&fixture.destination_folder.join("notes"));
        let mut contents: Vec<&str> = arrived.iter().map(|(_, contents)| contents.as_str()).collect();
        contents.sort_unstable();
        assert_eq!(contents, ["last", "lower", "upper"], "{case:?}: {arrived:?}");
    }
}

/// An ordinary folder costs a share no request for this: none of its
/// entries is looked up, and the staging folder is never listed.
///
/// parity: XFER-002
#[test]
fn a_folder_without_twins_asks_a_share_nothing_more() {
    for case in Case::readable(Place::Share) {
        let fixture = Fixture::new();
        let folder = notes(&fixture, |folder| fill(folder, &[("Docs/plan.txt", "plain")]));
        let share = Arc::new(case.share(&fixture));
        let mut engine = fixture
            .engine(Arc::clone(&share) as Arc<dyn Provider>)
            .with_copy_workers(case.workers)
            .with_move_by_copying_question(|_| true);
        let request = if case.moves {
            Request::Move(ConflictPolicy::Skip)
        } else {
            Request::Copy(ConflictPolicy::Skip)
        };

        let result = fixture.run(&mut engine, &[&folder], request);

        assert!(result.errors.is_empty(), "{case:?}: {result:?}");
        let questions = share.questions.lock().unwrap();
        let about_entries: Vec<_> = questions
            .iter()
            .filter(|(kind, name)| {
                let name = name.to_string_lossy();
                name.ends_with(".txt") || name == "Docs" || *kind == "children" && name == "payload"
            })
            .collect();
        assert!(about_entries.is_empty(), "{case:?}: {about_entries:?}");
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
            place: Place::Share,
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
        place: Place::Remote,
    };
    let ran = case.run(|folder| write(&folder.join("big.bin"), &"b".repeat(1024 * 1024 + 1)));

    assert_eq!(ran.asked, ["notes/big.bin"], "{:?}", ran.result);
    assert_eq!(list(&ran.fixture.destination_folder.join("notes")).len(), 20);
    assert_eq!(list(&ran.fixture.source_folder.join("notes")), ["big.bin"]);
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
