// SPDX-License-Identifier: AGPL-3.0-only
//! Entries of one folder whose names the destination takes for the same,
//! such as `A.txt` and `a.txt` on a share: both arrive, the later one with
//! a number, and whatever fails, and whatever the user answers, neither is
//! lost.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ox_core::transfer::{
    Cancellation, ConflictPolicy, CopyOptions, CopyVerify, FailedItem, FailureAnswer, FilesystemInfo,
    ItemIdentity, JournalFolder, JournalRun, Node, NodeInfo, Operation, Progress, TransferEngine,
    TransferError, TransferMode, TransferResult, UnstorableAnswer, WriteStream,
};
use rustix::io::Errno;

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

/// The letters [`Trouble::Accents`] takes for an `e`.
const ACCENTED: [char; 9] = ['è', 'é', 'ê', 'ë', 'ē', 'ĕ', 'ė', 'ę', 'ě'];

/// What the destination is; each ignores case in names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// An SMB share.
    Share,
    /// Another remote location, such as an SFTP server.
    Remote,
    /// A USB stick formatted with FAT.
    Stick,
    /// A phone.
    Phone,
}

/// What goes wrong with the staging folder a file is copied into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trouble {
    /// Before the file of this name is copied, another program creates one
    /// called so, in capitals.
    Stranger(&'static str),
    /// Before `readme` is copied, another program takes `readme (2)`.
    NumberTaken,
    /// The server calls every name taken.
    AllTaken,
    /// The first question about this name gets no answer.
    NoAnswer(&'static str),
    /// The first two questions about this name are answered "not found", as
    /// a phone does for a file it did not list yet.
    Unlisted(&'static str),
    /// The user cancels while the question of this kind, about what a failed
    /// file left there, waits for its answer.
    Cancelled(&'static str),
    /// The server also takes names for one that differ in an accent.
    Accents,
    /// The app crashes when the file of this name is copied.
    Crash(&'static str),
    /// The file of this name takes long, so those handed out after it end
    /// before it.
    Slow(&'static str),
    /// The server cannot store a name with a `?`, and gives this error
    /// for each request about one.
    Refused(Errno),
    /// The copy of the file of this name leaves a part under another name,
    /// and each question about it gets no answer.
    Mangled(&'static str),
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
            place: Place::Share,
            trouble: None,
            questions: Mutex::default(),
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
        let key = |name: &OsStr| {
            let name = name.to_string_lossy().to_lowercase();
            if matches!(self.trouble, Some(Trouble::Accents)) {
                return name.replace(ACCENTED, "e");
            }
            name
        };
        let mut path = self.root.clone();
        for name in below {
            let wanted = key(name);
            let mut listed = fs::read_dir(&path).into_iter().flatten().flatten();
            let found = listed.find(|entry| key(&entry.file_name()) == wanted);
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

    /// The answer to a request about `node`, as [`Trouble::Refused`] says.
    fn accept(&self, node: &LocalNode) -> Result<(), TransferError> {
        match self.trouble {
            Some(Trouble::Refused(errno))
                if self.is_inside(node.local_path()) && node.name().as_bytes().contains(&b'?') =>
            {
                Err(errno.into())
            }
            _ => Ok(()),
        }
    }

    /// Records the question `kind` about an item on the share.
    fn asked(&self, kind: &'static str, node: &LocalNode) {
        if self.is_inside(node.local_path()) {
            self.questions.lock().unwrap().push((kind, node.name()));
        }
    }

    /// How often the question `kind` was asked about `node`'s name.
    fn times_asked(&self, kind: &'static str, node: &LocalNode) -> usize {
        let question = (kind, node.name());
        let questions = self.questions.lock().unwrap();
        questions.iter().filter(|asked| **asked == question).count()
    }

    /// Lets the user cancel at the question `kind` about `node`, as
    /// [`Trouble::Cancelled`] says.
    fn cancel_at(
        &self,
        kind: &str,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        let concerns_file = kind == "children" || node.name() == "7.txt";
        let is_time = matches!(self.trouble, Some(Trouble::Cancelled(at)) if at == kind);
        if let Some(cancel) = cancel.filter(|_| is_time && concerns_file && self.is_inside(node.local_path()))
        {
            cancel.cancel();
            return Err(TransferError::Cancelled);
        }
        Ok(())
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
            Place::Phone => "mtpfs",
        };
        Some(FilesystemInfo {
            kind: Some(kind.into()),
            // Known, so that the run counts its files.
            free: Some(1 << 40),
            id: Some(kind.into()),
        })
    }

    fn has_sibling_staging(&self) -> bool {
        self.place == Place::Phone
    }

    fn is_directory(&self, node: &LocalNode) -> bool {
        self.stored(node).local_path().is_dir()
    }

    fn exists(&self, node: &LocalNode, _cancel: Option<&Cancellation>) -> bool {
        self.asked("exists", node);
        self.stored(node).local_exists()
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        self.asked("info", node);
        self.cancel_at("info", node, cancel)?;
        self.accept(node)?;
        if self.is_inside(node.local_path()) {
            let times = self.times_asked("info", node);
            match self.trouble {
                Some(Trouble::NoAnswer(name)) if node.name() == name && times == 1 => {
                    return Err(TransferError::failed("Connection timed out"));
                }
                Some(Trouble::Mangled(name)) if node.name() == name => {
                    return Err(TransferError::failed("Connection timed out"));
                }
                Some(Trouble::Unlisted(name)) if node.name() == name && times <= 2 => {
                    return Err(TransferError::NotFound("File not found".into()));
                }
                _ => {}
            }
        }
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
        self.asked("children", node);
        self.cancel_at("children", node, cancel)?;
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
        self.accept(node)?;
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
        if matches!(self.trouble, Some(Trouble::Slow(name)) if node.name() == name) {
            std::thread::sleep(Duration::from_millis(300));
        }
        let _step = self.creating.lock().unwrap();
        self.copied.fetch_add(1, Ordering::SeqCst);
        match self.trouble {
            Some(Trouble::AllTaken) => return Err(TransferError::Exists("File exists".into())),
            Some(Trouble::Crash(name)) if node.name() == name => panic!("simulated crash"),
            Some(Trouble::Stranger(name)) if node.name() == name => {
                let theirs = local::local_path_of(target).with_file_name(name.to_uppercase());
                write(&theirs, "theirs");
            }
            Some(Trouble::Mangled(name)) if node.name() == name => {
                write(&local::local_path_of(target).with_file_name("7TXT~1"), "part");
                return Err(TransferError::failed("Connection timed out"));
            }
            Some(Trouble::NumberTaken) if node.name() == "readme" => {
                write(
                    &local::local_path_of(target).with_file_name("readme (2)"),
                    "theirs",
                );
            }
            _ => {}
        }
        let stored = self.stored_target(node, target);
        self.accept(&stored)?;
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

    /// As the app copies a small file to or from a share in one step.
    fn inspect_and_copy(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        _limit: u64,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Option<NodeInfo>, TransferError> {
        if self.place != Place::Share {
            return Ok(None);
        }
        let info = node.local_info(Some(cancel))?;
        self.copy_file(node, target, cancel, progress)?;
        Ok(Some(info))
    }

    fn create_stream(&self, node: &LocalNode) -> Result<Box<dyn WriteStream>, TransferError> {
        self.accept(node)?;
        let _step = self.creating.lock().unwrap();
        self.stored(node).local_create_stream()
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
            names: Names::Identified,
            failing: Mutex::new(self.failing.into_iter().map(OsString::from).collect()),
            fails: self.fails,
            creating: Mutex::default(),
            listed: AtomicUsize::default(),
            copied: AtomicUsize::default(),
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

    /// The entries listed as numbered, as (path, new name).
    fn numbered(&self) -> Vec<(&str, &str)> {
        let numbered = self.result.numbered.iter();
        numbered
            .map(|entry| (entry.path.as_str(), entry.new_name.as_str()))
            .collect()
    }

    fn left(&self) -> Vec<(String, String)> {
        files_in(&self.fixture.source_folder.join("notes"))
    }

    /// Asserts that both `twins` arrived whole, the later one under its
    /// name in `numbered` and the only one listed so, and that a move took
    /// both originals away.
    /// Side by side, either may come first.
    fn assert_both_arrived(&self, case: Case, twins: [(&'static str, &str); 2], numbered: [&'static str; 2]) {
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
        let later = usize::from(arrived == upper_first);
        let top = |path: &'static str| path.split('/').next().unwrap();
        assert_eq!(
            self.numbered(),
            [(
                format!("notes/{}", top(twins[later].0)).as_str(),
                top(numbered[later])
            )],
            "{case:?}"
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
    fn assert_answered(&self, case: Case, twins: [(&'static str, &str); 2], numbered: [&'static str; 2]) {
        if case.answer != FailureAnswer::Retry {
            assert!(self.numbered().is_empty(), "{case:?}: {:?}", self.result);
        }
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
            // Listed in the folder's order.
            let paths: Vec<&str> = ran.numbered().iter().map(|(path, _)| *path).collect();
            assert_eq!(paths.len(), 3, "{case:?}: {paths:?}");
            assert!(paths.is_sorted(), "{case:?}: {paths:?}");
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
                let numbered = [
                    ("notes/ReadMe", "ReadMe (3)"),
                    ("notes/Readme", "Readme (4)"),
                    (&format!("notes/{long_lower}"), &short),
                ];
                assert_eq!(ran.numbered(), numbered, "{case:?}");
            }
        }
    }
}

/// `a:b` stored as `a_b` beside an `a_b`, on a USB stick, and `a\b` on a
/// share: the entry whose name needs no change keeps it, wherever the
/// folder lists it, and the other one gets a number. Only that one is
/// listed: the user agreed to the other new names.
///
/// parity: XFER-028
#[test]
fn an_entry_whose_name_can_stay_keeps_it_beside_one_made_storable() {
    for (place, renamed, alone) in [
        (Place::Stick, "a:b.txt", "c:d.txt"),
        (Place::Share, "a\\b.txt", "c\\d.txt"),
    ] {
        for case in Case::readable(place) {
            // `a_b.txt` sorts after both, so the order decides which is first.
            let files = [(renamed, "renamed"), ("a_b.txt", "own"), (alone, "alone")];
            let ran = case.run(|folder| fill(folder, &files));

            assert!(ran.result.errors.is_empty(), "{case:?}: {:?}", ran.result);
            assert_eq!(
                ran.arrived(),
                listed(&[
                    ("a_b (2).txt", "renamed"),
                    ("a_b.txt", "own"),
                    ("c_d.txt", "alone")
                ]),
                "{case:?}"
            );
            let path = format!("notes/{renamed}");
            assert_eq!(ran.numbered(), [(path.as_str(), "a_b (2).txt")], "{case:?}");
            ran.assert_originals(case, &files);
        }
    }
}

/// A checked copy, which the engine writes itself, opens the original before
/// it creates anything: a twin that cannot be opened leaves nothing behind,
/// so nothing is removed.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_checked_copy_that_cannot_be_opened_never_takes_its_case_twin_with_it() {
    let options = CopyOptions {
        verify: CopyVerify::Full,
        speed_limit_mib: 0,
    };
    for case in Case::failing(["A.txt", "a.txt"], Fails::Unreadable) {
        if case.answer != FailureAnswer::Skip || case.place == Place::Stick {
            continue;
        }
        let failing = case.failing.unwrap();
        let ran = case.run_with(None, options, |folder| {
            two_files(folder);
            set_mode(&folder.join(failing), 0o000);
        });

        set_mode(&ran.fixture.source_folder.join("notes").join(failing), 0o600);
        ran.assert_answered(case, FILES, NUMBERED_FILES);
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
            assert!(ran.numbered().is_empty(), "{case:?}: {:?}", ran.result);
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
        assert!(undone.numbered.is_empty(), "{case:?}: {undone:?}");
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
        assert_eq!(result.numbered.len(), 1, "{case:?}: {result:?}");
    }
}

/// Two selected twins of which the first was being copied when the app
/// crashed: Resume brings both, the second with a number.
///
/// parity: XFER-002, OPS-038
#[test]
fn a_resumed_selection_numbers_its_case_twins() {
    let case = Case::readable(Place::Share)[0];
    let fixture = Fixture::new();
    two_files(&fixture.source_folder);
    let uris = FILES.map(|(name, _)| file_uri(&fixture.source_folder.join(name)));
    let journals = JournalFolder::new(fixture.root.join("journal")).saving_every(Duration::ZERO);
    let destination = file_uri(&fixture.destination_folder);
    let operation = Operation::Copy {
        destination_folder: &destination,
        policy: ConflictPolicy::Skip,
    };
    let crashing = Arc::new(CaseShare {
        trouble: Some(Trouble::Crash(FILES[0].0)),
        ..case.share(&fixture)
    });
    let crashed = catch_unwind(AssertUnwindSafe(|| {
        let run = journals.start(TransferMode::Copy, &destination, &uris).unwrap();
        let mut engine = fixture.engine(crashing).with_journal(Some(run.journal()));
        let _ = engine.run_merging(operation, &uris, &fixture.cancel);
    }));
    assert!(crashed.is_err(), "the copy crashed");

    let unfinished = journals.collect().remove(0);
    let mut engine = fixture
        .engine(Arc::new(case.share(&fixture)))
        .with_resume(unfinished.resume_point());
    let result = engine
        .run_merging(operation, &unfinished.remaining(), &fixture.cancel)
        .unwrap();

    let [upper, lower] = FILES;
    assert_eq!(numbered_in(&result), [(lower.0, "a (2).txt")], "{result:?}");
    assert!(
        result.skipped.is_empty() && result.errors.is_empty(),
        "{result:?}"
    );
    assert_eq!(read(&fixture.destination_folder.join(upper.0)), upper.1);
    assert_eq!(read(&fixture.destination_folder.join("a (2).txt")), lower.1);
}

/// The numbered entries are listed in the folder's order with their paths,
/// a folder before what is in it. A folder or a whole item that failed
/// after some were copied lists them once after Retry, and none after Skip.
///
/// parity: XFER-002, OPS-047
#[test]
fn numbered_entries_are_listed_once_with_their_folders() {
    for place in [Place::Share, Place::Remote] {
        for case in Case::readable(place) {
            for (answer, last) in [
                (FailureAnswer::Retry, "Docs/z.txt"),
                (FailureAnswer::Skip, "Docs/z.txt"),
                (FailureAnswer::Retry, "z.txt"),
                (FailureAnswer::Skip, "z.txt"),
            ] {
                if case.lower_first {
                    continue;
                }
                let case = Case {
                    failing: Some("z.txt"),
                    fails: Fails::MidwayUnsaid,
                    answer,
                    ..case
                };
                let ran = case.run(|folder| {
                    fill(folder, &[("Docs/A.txt", "1"), ("Docs/a.txt", "2"), (last, "3")]);
                    fill(folder, &[("docs/B.txt", "4"), ("docs/b.txt", "5")]);
                });

                let in_docs = ("notes/Docs/a.txt", "a (2).txt");
                let docs = [("notes/docs", "docs (2)"), ("notes/docs/b.txt", "b (2).txt")];
                let expected = match (answer, last) {
                    (FailureAnswer::Retry, _) => vec![in_docs, docs[0], docs[1]],
                    // Without `Docs`, `docs` keeps its name.
                    (_, "Docs/z.txt") => vec![docs[1]],
                    _ => Vec::new(),
                };
                assert_eq!(ran.numbered(), expected, "{case:?}: {:?}", ran.result);
            }
        }
    }
}

/// A move that keeps the original, as the stick stores no links, still
/// lists the numbered entry: its copy arrived.
///
/// parity: XFER-002, XFER-028
#[test]
fn a_copy_whose_original_is_kept_lists_its_numbered_twin() {
    let case = Case {
        moves: true,
        ..Case::readable(Place::Stick)[0]
    };
    let ran = case.run(|folder| {
        two_files(folder);
        std::os::unix::fs::symlink("A.txt", folder.join("link")).unwrap();
    });

    assert!(ran.result.done.is_empty(), "{:?}", ran.result);
    assert_eq!(ran.result.recovery.len(), 1, "{:?}", ran.result);
    assert_eq!(ran.numbered(), [("notes/a.txt", "a (2).txt")]);
}

/// After Cancel, what arrived before is listed, and nothing of the item
/// that was being copied.
///
/// parity: XFER-002, OPS-022
#[test]
fn a_cancelled_run_lists_the_twins_that_arrived() {
    let fixture = Fixture::new();
    let folders = ["Letters", "Project"].map(|name| fixture.source_folder.join(name));
    for folder in &folders {
        two_files(folder);
    }
    write(&folders[1].join("z.txt"), "last");
    let case = Case {
        failing: Some("z.txt"),
        ..Case::readable(Place::Share)[0]
    };
    let mut engine = fixture
        .engine(Arc::new(case.share(&fixture)))
        .with_failure_question(|_| FailureAnswer::Cancel);

    let result = fixture.run(
        &mut engine,
        &[&folders[0], &folders[1]],
        Request::Copy(ConflictPolicy::Skip),
    );

    assert!(result.cancelled, "{result:?}");
    assert_eq!(list(&fixture.destination_folder), ["Letters"]);
    let numbered: Vec<&str> = result.numbered.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(numbered, ["Letters/a.txt"]);
}

/// An ordinary folder costs a share no request for this, nor a phone, which
/// lists every folder down to a name it is asked about: none of its entries
/// is looked up, a big one neither, and the staging folder is never listed.
///
/// parity: XFER-002
#[test]
fn a_folder_without_twins_asks_a_share_or_a_phone_nothing_more() {
    let big = "b".repeat(1024 * 1024 + 1);
    let cases = [Place::Share, Place::Phone].map(Case::readable);
    for case in cases.into_iter().flatten() {
        let fixture = Fixture::new();
        let files = [("Docs/plan.txt", "plain"), ("big.txt", big.as_str())];
        let folder = notes(&fixture, |folder| fill(folder, &files));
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

/// A question that gets no answer is no proof that a name is free: the big
/// file that has it for its case twin stays when that one fails.
///
/// parity: XFER-002, OPS-047
#[test]
fn an_unanswered_question_never_makes_a_twins_copy_the_failing_files_own() {
    let big = "b".repeat(1024 * 1024 + 1);
    let lower = "c".repeat(1024 * 1024 + 1);
    let files = [("A.bin", big.as_str()), ("a.bin", lower.as_str())];
    for case in Case::failing(["a.bin", "a.bin"], Fails::Unreadable) {
        if case.answer != FailureAnswer::Skip || case.place != Place::Remote || case.lower_first {
            continue;
        }
        let trouble = Some(Trouble::NoAnswer("a.bin"));
        let ran = case.run_with(trouble, CopyOptions::default(), |folder| {
            fill(folder, &files);
        });

        assert_eq!(ran.asked, ["notes/a.bin"], "{case:?}: {:?}", ran.result);
        assert!(ran.arrived() == listed(&files[..1]), "{case:?}: A.bin is there");
    }
}

/// A phone may say "not found" for a file that is there, so its listing is
/// asked too: a part it still lists is never published, whether the backend
/// vouched for it or not.
///
/// parity: XFER-002, XFER-022
#[test]
fn a_part_a_phone_denies_but_lists_is_never_published() {
    for fails in [Fails::Midway, Fails::MidwayUnsaid] {
        for moves in [false, true] {
            let case = Case {
                workers: 1,
                moves,
                lower_first: false,
                failing: Some("7.txt"),
                fails,
                answer: FailureAnswer::Skip,
                place: Place::Phone,
            };
            let trouble = Some(Trouble::Unlisted("7.txt"));
            let ran = case.run_with(trouble, CopyOptions::default(), |_| {});

            assert_eq!(ran.asked, ["notes/7.txt", "notes"], "{case:?}: {:?}", ran.result);
            assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
            assert_eq!(list(&ran.fixture.source_folder.join("notes")).len(), 20);
        }
    }
}

/// A name the share cannot store concerns that entry alone, whatever the
/// share answers about it: it is asked about once, with the share's reason,
/// and everything beside it arrives, in a new folder, a kept-both one and
/// one that is merged. A move leaves only the refused entries behind.
///
/// parity: XFER-002, XFER-003, OPS-047
#[test]
fn a_name_the_share_refuses_leaves_only_that_entry_out() {
    const REFUSED: [&str; 3] = ["What?.txt", "Why?/a.txt", "sub/What?.txt"];
    const ASKED: [&str; 3] = ["notes/What?.txt", "notes/Why?", "notes/sub/What?.txt"];
    let answers = [
        (Errno::INVAL, "The parameter is incorrect."),
        (Errno::NAMETOOLONG, "The filename or extension is too long."),
        (Errno::IO, "I/O device error"),
    ];
    let cases = [Place::Share, Place::Remote].map(Case::readable);
    for case in cases.into_iter().flatten().filter(|case| !case.lower_first) {
        for (errno, reason) in answers {
            for policy in ConflictPolicy::ALL {
                let fixture = Fixture::new();
                let folder = notes(&fixture, |folder| {
                    fill(folder, &REFUSED.map(|path| (path, "refused")));
                    fill(folder, &[("sub/fine.txt", "fine")]);
                });
                // Skip would leave the whole folder out.
                let is_there = policy != ConflictPolicy::Skip;
                if is_there {
                    fill(&fixture.destination_folder, &[("notes/old.txt", "old")]);
                }
                let share = CaseShare {
                    trouble: Some(Trouble::Refused(errno)),
                    ..case.share(&fixture)
                };
                let asked = Arc::new(Mutex::new(Vec::new()));
                let log = Arc::clone(&asked);
                let mut engine = fixture
                    .engine(Arc::new(share))
                    .with_copy_workers(case.workers)
                    .with_move_by_copying_question(|_| true)
                    .with_failure_question(move |item: &FailedItem| {
                        log.lock().unwrap().push((item.name.clone(), item.error.clone()));
                        FailureAnswer::Skip
                    });
                let request = if case.moves {
                    Request::Move(policy)
                } else {
                    Request::Copy(policy)
                };
                let result = fixture.run(&mut engine, &[&folder], request);

                let context = format!("{case:?}, {errno:?}, {policy:?}: {result:?}");
                let mut asked = asked.lock().unwrap().clone();
                asked.sort();
                let names: Vec<_> = asked.iter().map(|(name, _)| name.as_str()).collect();
                assert_eq!(names, ASKED, "{context}");
                assert!(asked.iter().all(|(_, why)| why.contains(reason)), "{asked:?}");
                let into = match policy {
                    ConflictPolicy::KeepBoth => "notes - Copy",
                    _ => "notes",
                };
                let mut arrived = vec![("sub/fine.txt", "fine")];
                if policy == ConflictPolicy::Replace {
                    arrived.push(("old.txt", "old"));
                }
                let there = files_in(&fixture.destination_folder.join(into));
                assert_eq!(there, listed(&arrived), "{context}");
                assert!(fixture.leftovers().is_empty(), "{context}");
                let mut left = REFUSED.map(|path| (path, "refused")).to_vec();
                if case.moves {
                    assert_eq!(list(&folder), ["What?.txt", "Why?", "sub"], "{context}");
                    assert_eq!(list(&folder.join("sub")), ["What?.txt"], "{context}");
                } else {
                    left.push(("sub/fine.txt", "fine"));
                    assert_eq!(files_in(&folder), listed(&left), "{context}");
                }
            }
        }
    }
}

/// While the staging folder holds something nobody vouches for, under
/// whatever name, a name the share gives no answer about is not taken for a
/// refused one.
///
/// parity: XFER-002, OPS-047
#[test]
fn an_unknown_item_beside_an_unanswered_name_stops_the_folder() {
    for moves in [false, true] {
        let case = Case {
            workers: 1,
            moves,
            lower_first: false,
            failing: Some("7.txt"),
            fails: Fails::MidwayUnsaid,
            answer: FailureAnswer::Skip,
            place: Place::Share,
        };
        for trouble in [Trouble::NoAnswer("7.txt"), Trouble::Mangled("7.txt")] {
            let ran = case.run_with(Some(trouble), CopyOptions::default(), |_| {});

            let context = format!("{case:?}, {trouble:?}: {:?}", ran.result);
            assert_eq!(ran.asked.last().unwrap(), "notes", "{context}");
            assert!(list(&ran.fixture.destination_folder).is_empty(), "{context}");
            assert_eq!(list(&ran.fixture.source_folder.join("notes")).len(), 20);
        }
    }
}

/// A [`CaseShare`] whose connection is lost while `at` is copied: nothing on
/// it answers until it is back.
struct LostConnection {
    share: Arc<CaseShare>,
    at: &'static str,
    /// What the copy of `at` left there: nothing when [`Fails::Unreadable`].
    leaves: Fails,
    was_lost: AtomicBool,
    is_down: AtomicBool,
    /// Whether it comes back by itself for the next file.
    comes_back: bool,
}

impl LostConnection {
    /// `node`, when it can be reached.
    fn reach(&self, node: &LocalNode) -> Result<(), TransferError> {
        if self.is_down.load(Ordering::SeqCst) && self.share.is_inside(node.local_path()) {
            return Err(TransferError::failed("Connection timed out"));
        }
        Ok(())
    }

    /// Loses the connection when it is time to, while `node` is copied to
    /// `target`, which must be reached.
    fn copying(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        let target = node.at(local::local_path_of(target));
        if node.name() == self.at && !self.was_lost.swap(true, Ordering::SeqCst) {
            if self.leaves != Fails::Unreadable {
                write(target.local_path(), "part");
            }
            if self.leaves == Fails::Midway {
                progress(4, 8);
            }
            self.is_down.store(true, Ordering::SeqCst);
        } else if self.comes_back && node.name() != self.at {
            self.is_down.store(false, Ordering::SeqCst);
        }
        self.reach(&target)
    }
}

impl Provider for LostConnection {
    fn base(&self) -> Option<&dyn Provider> {
        Some(self.share.as_ref())
    }

    fn exists(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> bool {
        self.reach(node).is_ok() && self.share.exists(node, cancel)
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        self.reach(node)?;
        self.share.info(node, cancel)
    }

    fn children(
        &self,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<Vec<Box<dyn Node>>, TransferError> {
        self.reach(node)?;
        self.share.children(node, cancel)
    }

    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        self.copying(node, target, progress)?;
        self.share.copy_file(node, target, cancel, progress)
    }

    fn inspect_and_copy(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        limit: u64,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Option<NodeInfo>, TransferError> {
        self.copying(node, target, progress)?;
        self.share.inspect_and_copy(node, target, limit, cancel, progress)
    }

    fn delete(&self, node: &LocalNode) -> Result<(), TransferError> {
        self.reach(node)?;
        self.share.delete(node)
    }
}

/// Runs `case`, whose failing file loses the connection, over the twins and
/// the 20 other files. The connection is back when the user answers the
/// question number `back_at`, or, without one, by itself for the next file.
/// Every question is answered as the case says.
fn run_with_lost_connection(case: Case, back_at: Option<usize>) -> Ran {
    let fixture = Fixture::new();
    let folder = notes(&fixture, two_files);
    let share = Arc::new(LostConnection {
        share: Arc::new(CaseShare {
            failing: Mutex::default(),
            ..case.share(&fixture)
        }),
        at: case.failing.unwrap(),
        leaves: case.fails,
        was_lost: AtomicBool::new(false),
        is_down: AtomicBool::new(false),
        comes_back: back_at.is_none(),
    });
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&asked);
    let mut engine = fixture
        .engine(Arc::clone(&share) as Arc<dyn Provider>)
        .with_copy_workers(case.workers)
        .with_move_by_copying_question(|_| true)
        .with_failure_question(move |item: &FailedItem| {
            let mut log = log.lock().unwrap();
            log.push(item.name.clone());
            if back_at.is_some_and(|question| log.len() >= question) {
                share.is_down.store(false, Ordering::SeqCst);
            }
            case.answer
        });
    let request = if case.moves {
        Request::Move(ConflictPolicy::Skip)
    } else {
        Request::Copy(ConflictPolicy::Skip)
    };
    let result = fixture.run(&mut engine, &[&folder], request);
    let asked = asked.lock().unwrap().clone();
    Ran {
        fixture,
        result,
        asked,
        counted: (0, 0),
    }
}

/// The cases for a connection lost while `7.txt` is copied, which left
/// there what `fails` says, with every question answered `answer`.
fn lost_connections(fails: &[Fails], answer: FailureAnswer) -> Vec<Case> {
    let places = [Place::Share, Place::Remote].map(Case::readable);
    let mut cases = Vec::new();
    for case in places.into_iter().flatten() {
        for fails in fails {
            cases.push(Case {
                failing: Some("7.txt"),
                fails: *fails,
                answer,
                ..case
            });
        }
    }
    cases
}

/// What every file directly in `folder` holds, sorted.
fn contents_of(folder: &Path) -> Vec<String> {
    let names = list(folder);
    let mut contents: Vec<_> = names.iter().map(|name| read(&folder.join(name))).collect();
    contents.sort_unstable();
    contents
}

/// A lost connection is asked about for the files it failed, never for the
/// folder, which would be copied again from its start. Once it is back,
/// Retry copies them, twins under their numbers, and Skip leaves only them
/// out, without a part of them.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_lost_connection_is_asked_about_for_its_files_alone() {
    for answer in [FailureAnswer::Retry, FailureAnswer::Skip] {
        for case in lost_connections(&[Fails::Unreadable, Fails::Midway], answer) {
            let ran = run_with_lost_connection(case, Some(1));

            let asked = &ran.asked;
            assert!(asked.contains(&"notes/7.txt".into()), "{case:?}: {asked:?}");
            assert!(case.workers > 1 || asked.len() == 1, "{case:?}: {asked:?}");
            assert!(
                asked.iter().all(|name| name.starts_with("notes/")),
                "{case:?}: {asked:?}"
            );
            let arrived = contents_of(&ran.fixture.destination_folder.join("notes"));
            assert!(!arrived.contains(&"part".into()), "{case:?}: {arrived:?}");
            let left_out = if answer == FailureAnswer::Skip {
                asked.len()
            } else {
                0
            };
            assert_eq!(arrived.len(), 22 - left_out, "{case:?}: {:?}", ran.result);
            if answer == FailureAnswer::Retry {
                assert_eq!(arrived[..2], ["lower", "plain"], "{case:?}");
                assert_eq!(arrived[21], "upper", "{case:?}");
                assert!(ran.result.errors.is_empty(), "{case:?}: {:?}", ran.result);
            }
            let folder = ran.fixture.source_folder.join("notes");
            let left = if case.moves { left_out } else { 22 };
            let originals = fs::read_dir(folder).map_or(0, Iterator::count);
            assert_eq!(originals, left, "{case:?}: {:?}", ran.result);
            ran.fixture.assert_no_staging();
        }
    }
}

/// Retry before the connection is back asks about the same file again, also
/// where its part cannot be removed yet.
///
/// parity: XFER-002, OPS-047
#[test]
fn retry_without_a_connection_asks_about_the_same_file_again() {
    for case in lost_connections(&[Fails::Unreadable, Fails::Midway], FailureAnswer::Retry) {
        if case.workers > 1 {
            continue;
        }
        let ran = run_with_lost_connection(case, Some(3));

        assert_eq!(ran.asked, ["notes/7.txt"; 3], "{case:?}: {:?}", ran.result);
        ran.assert_both_arrived(case, FILES, NUMBERED_FILES);
        ran.fixture.assert_no_staging();
    }
}

/// Skip without a connection publishes nothing: a part of the file may still
/// be there, also when the connection is back right after. The folder fails
/// with one question, and the staging folder that cannot be removed is told
/// as a problem of that folder, not under a name the user never saw.
///
/// parity: XFER-002, XFER-003, OPS-047
#[test]
fn skip_without_a_connection_never_publishes_a_part() {
    let fails = [Fails::Unreadable, Fails::Midway, Fails::MidwayUnsaid];
    for case in lost_connections(&fails, FailureAnswer::Skip) {
        if case.workers > 1 {
            continue;
        }
        let ran = run_with_lost_connection(case, None);

        assert_eq!(
            ran.asked,
            ["notes/7.txt", "notes", "notes"],
            "{case:?}: {:?}",
            ran.result
        );
        let left = list(&ran.fixture.destination_folder);
        assert_eq!(left.len(), 1, "{case:?}: {left:?}");
        let stage = ran.fixture.destination_folder.join(&left[0]);
        assert!(is_staging_path(&stage), "{case:?}: {left:?}");
        let recovery = &ran.result.recovery;
        assert_eq!(recovery.len(), 1, "{case:?}: {recovery:?}");
        assert!(recovery[0].contains(&file_uri(&stage)), "{case:?}: {recovery:?}");
        assert_eq!(ran.left(), listed(&FILES), "{case:?}");
    }
}

/// Once the connection is back, a part that the backend did not vouch for
/// is found: the folder is asked about instead, as without an outage.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_part_nobody_vouches_for_is_found_once_the_connection_is_back() {
    for answer in [FailureAnswer::Retry, FailureAnswer::Skip] {
        for case in lost_connections(&[Fails::MidwayUnsaid], answer) {
            if case.workers > 1 {
                continue;
            }
            let ran = run_with_lost_connection(case, Some(1));

            assert_eq!(ran.asked, ["notes/7.txt", "notes"], "{case:?}: {:?}", ran.result);
            if answer == FailureAnswer::Retry {
                ran.assert_both_arrived(case, FILES, NUMBERED_FILES);
            } else {
                assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
                assert_eq!(ran.left(), listed(&FILES), "{case:?}");
            }
        }
    }
}

/// A run that is to number nothing, such as one of Undo, skips the second
/// of two twins, which stays where it is.
///
/// parity: XFER-006, XFER-013
#[test]
fn a_plain_run_skips_the_second_of_two_case_twins() {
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

/// Twins that get their number before a worker copies them, as the name is
/// known to be taken by then, are listed in the folder's order too, whichever
/// of them ends first.
///
/// parity: XFER-002
#[test]
fn twins_copied_side_by_side_are_listed_in_the_folders_order() {
    // Enough that `Ab.txt` was refused before `aB.txt` is handed out.
    let between: Vec<String> = (0..80).map(|number| format!("Ac{number:02}.txt")).collect();
    for (case, below) in Case::readable(Place::Share)
        .into_iter()
        .flat_map(|case| [(case, ""), (case, "2026/")])
    {
        if case.workers == 1 || case.lower_first {
            continue;
        }
        let slow = Some(Trouble::Slow("aB.txt"));
        let ran = case.run_with(slow, CopyOptions::default(), |folder| {
            let folder = folder.join(below);
            fs::create_dir_all(&folder).unwrap();
            for name in between
                .iter()
                .map(String::as_str)
                .chain(["AB.txt", "Ab.txt", "aB.txt", "ab.txt"])
            {
                write(&folder.join(name), name);
            }
        });

        let paths: Vec<&str> = ran.numbered().iter().map(|(path, _)| *path).collect();
        // Whichever of `AB.txt` and `Ab.txt` was copied first has the name.
        assert_eq!(paths.len(), 3, "{case:?}: {:?}", ran.result);
        assert_eq!(
            paths[1..],
            [format!("notes/{below}aB.txt"), format!("notes/{below}ab.txt")],
            "{case:?}: {paths:?}"
        );
    }
}

/// Whatever is answered after a lost connection, the list names the twin
/// that arrived with a number, once, and nothing that was left out or that
/// stayed in a staging folder.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_lost_connection_lists_only_the_twin_that_arrived() {
    for (answer, back_at) in [
        (FailureAnswer::Retry, Some(1)),
        (FailureAnswer::Skip, Some(1)),
        (FailureAnswer::Skip, None),
    ] {
        for case in lost_connections(&[Fails::Unreadable, Fails::Midway], answer) {
            for failing in ["7.txt", "a.txt"] {
                if failing == "a.txt" && case.fails == Fails::Midway {
                    continue;
                }
                let case = Case {
                    failing: Some(failing),
                    ..case
                };
                let ran = run_with_lost_connection(case, back_at);

                let folder = ran.fixture.destination_folder.join("notes");
                let expected: Vec<_> = [("notes/A.txt", "A (2).txt"), ("notes/a.txt", "a (2).txt")]
                    .into_iter()
                    .filter(|(_, new_name)| folder.join(new_name).exists())
                    .collect();
                assert_eq!(ran.numbered(), expected, "{case:?}: {:?}", ran.result);
                if case.workers == 1 {
                    let is_left_out =
                        answer == FailureAnswer::Skip && (back_at.is_none() || failing == "a.txt");
                    assert_eq!(expected.len(), usize::from(!is_left_out), "{case:?}");
                }
            }
        }
    }
}

/// The user's cancellation is not taken for a destination that does not
/// answer: no question follows it.
///
/// parity: XFER-002, OPS-022
#[test]
fn no_question_follows_a_cancellation_while_a_failed_file_is_looked_up() {
    for (kind, fails) in [("info", Fails::Unreadable), ("children", Fails::MidwayUnsaid)] {
        for case in Case::readable(Place::Share) {
            let case = Case {
                failing: Some("7.txt"),
                fails,
                ..case
            };
            let ran = case.run_with(Some(Trouble::Cancelled(kind)), CopyOptions::default(), two_files);

            assert!(ran.result.cancelled, "{case:?}: {:?}", ran.result);
            assert!(ran.asked.is_empty(), "{case:?}: {:?}", ran.asked);
            assert!(list(&ran.fixture.destination_folder).is_empty(), "{case:?}");
        }
    }
}

/// A twin whose name is not valid UTF-8 cannot get a number. The user is
/// asked about it, and it is never left out without a word.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_twin_that_cannot_get_a_number_is_told() {
    let twins = [&b"CAF\xe9"[..], &b"caf\xe9"[..]].map(OsStr::from_bytes);
    for case in Case::readable(Place::Remote) {
        let ran = case.run(|folder| {
            for name in twins {
                fs::write(folder.join(name), "text").unwrap();
            }
        });

        assert!(!ran.asked.is_empty(), "{case:?}: {:?}", ran.result);
        let errors = &ran.result.errors;
        assert!(
            errors.len() == 1 && errors[0].contains("already exists"),
            "{case:?}: {errors:?}"
        );
        assert!(ran.numbered().is_empty(), "{case:?}");
        let folder = ran.fixture.source_folder.join("notes");
        let left = twins.iter().filter(|name| folder.join(name).exists()).count();
        assert!(left >= 1, "{case:?}: the one left out is still there");
    }
}

/// A folder's number goes to its end, also after a dot, and a phone, where a
/// folder is built beside its place, numbers like any other destination.
///
/// parity: XFER-002, XFER-021
#[test]
fn folder_twins_with_a_dot_and_twins_on_a_phone_get_a_number() {
    for place in [Place::Share, Place::Phone] {
        for case in Case::readable(place) {
            let ran = case.run(|folder| {
                fill(folder, &[("V1.2/a.txt", "upper"), ("v1.2/a.txt", "lower")]);
            });

            ran.assert_both_arrived(
                case,
                [("V1.2/a.txt", "upper"), ("v1.2/a.txt", "lower")],
                ["V1.2 (2)/a.txt", "v1.2 (2)/a.txt"],
            );
        }
    }
}

/// How often names were refused counts for each entry alone: many entries
/// that only the server takes for one all arrive.
///
/// parity: XFER-002
#[test]
fn every_entry_may_be_refused_as_often_as_names_are_taken() {
    for case in Case::readable(Place::Remote) {
        let ran = case.run_with(Some(Trouble::Accents), CopyOptions::default(), |folder| {
            write(&folder.join("e.txt"), "e");
            for letter in ACCENTED {
                write(&folder.join(format!("{letter}.txt")), "e");
            }
        });

        assert!(ran.result.errors.is_empty(), "{case:?}: {:?}", ran.result);
        assert_eq!(ran.arrived().len(), 10, "{case:?}: {:?}", ran.arrived());
        assert_eq!(ran.numbered().len(), 9, "{case:?}");
    }
}

/// Many twins never list the unfinished folder: which entry has the refused
/// name is known without it.
///
/// parity: XFER-002
#[test]
fn twins_do_not_list_the_unfinished_folder() {
    for case in Case::readable(Place::Share) {
        let fixture = Fixture::new();
        let folder = notes(&fixture, |folder| {
            for number in 0..30 {
                write(&folder.join(format!("A{number}")), "upper");
                write(&folder.join(format!("a{number}")), "lower");
            }
        });
        let share = CaseShare::new(&fixture, case.lower_first);
        let mut engine = fixture
            .engine(Arc::clone(&share) as Arc<dyn Provider>)
            .with_copy_workers(case.workers);

        let result = fixture.run(&mut engine, &[&folder], Request::Copy(ConflictPolicy::Skip));

        assert_eq!(result.numbered.len(), 30, "{case:?}: {result:?}");
        let questions = share.questions.lock().unwrap();
        let listings = questions.iter().filter(|(kind, _)| *kind == "children").count();
        assert_eq!(listings, 0, "{case:?}");
    }
}

/// Runs `case` over what is in `folders`, each a name in the source folder
/// and one of the destination folder it is merged into.
fn merge(
    case: Case,
    fixture: &Fixture,
    engine: &mut TransferEngine,
    folders: &[(&str, &str)],
) -> TransferResult {
    let mut total = TransferResult::default();
    for (source, into) in folders {
        let source = fixture.source_folder.join(source);
        let mut names: Vec<_> = fs::read_dir(&source)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        names.sort();
        let uris: Vec<String> = names.iter().map(|path| file_uri(path)).collect();
        let into = file_uri(&fixture.destination_folder.join(into));
        let policy = ConflictPolicy::Skip;
        let operation = if case.moves {
            Operation::Move {
                destination_folder: &into,
                policy,
            }
        } else {
            Operation::Copy {
                destination_folder: &into,
                policy,
            }
        };
        let part = engine.run_merging(operation, &uris, &fixture.cancel).unwrap();
        total.errors.extend(part.errors);
        total.recovery.extend(part.recovery);
        total.skipped.extend(part.skipped);
        total.done.extend(part.done);
        total.numbered.extend(part.numbered);
    }
    total
}

/// The engine of `case` for [`merge`].
fn merging_engine(case: Case, fixture: &Fixture) -> TransferEngine {
    fixture
        .engine(Arc::new(case.share(fixture)))
        .with_move_by_copying_question(|_| true)
        .with_unstorable_question(|_| UnstorableAnswer::ReplaceAll)
        .with_failure_question(move |_: &FailedItem| case.answer)
}

/// The numbered entries of `result`, as (path, new name).
fn numbered_in(result: &TransferResult) -> Vec<(&str, &str)> {
    let numbered = result.numbered.iter();
    numbered
        .map(|entry| (entry.path.as_str(), entry.new_name.as_str()))
        .collect()
}

/// The twins of a folder that is merged into an existing one arrive as in a
/// new folder: the second gets a number that nothing there has, folders with
/// everything in them. What was there stays, and an item that meets it, as
/// something took its name since it was checked, gets a number too. The
/// folder is also one with so many items that a share lists it first.
///
/// parity: XFER-002, XFER-006, OPS-026
#[test]
fn twins_of_a_merged_folder_get_a_number_that_is_free_there() {
    let twins = [
        ("README", "1"),
        ("readme", "2"),
        ("Docs/a.txt", "3"),
        ("docs/a.txt", "4"),
        ("docs/A.txt", "5"),
    ];
    for place in [Place::Share, Place::Remote, Place::Stick, Place::Phone] {
        for case in Case::readable(place) {
            if case.lower_first || case.workers > 1 {
                continue;
            }
            for more in [0, 40] {
                let fixture = Fixture::new();
                fill(&fixture.source_folder.join("notes"), &twins);
                fill(&fixture.source_folder.join("notes"), &[("Plan.txt", "incoming")]);
                for number in 0..more {
                    write(&fixture.source_folder.join(format!("notes/{number}.txt")), "more");
                }
                let into = fixture.destination_folder.join("notes");
                fill(&into, &[("readme (2)", "theirs"), ("plan.txt", "theirs")]);
                let mut engine = merging_engine(case, &fixture);

                let result = merge(case, &fixture, &mut engine, &[("notes", "notes")]);

                assert!(
                    result.errors.is_empty() && result.skipped.is_empty(),
                    "{case:?}: {result:?}"
                );
                assert_eq!(
                    numbered_in(&result),
                    [
                        ("Plan.txt", "Plan (2).txt"),
                        ("docs", "docs (2)"),
                        ("docs/a.txt", "a (2).txt"),
                        ("readme", "readme (3)")
                    ],
                    "{case:?}"
                );
                let expected = [
                    ("README", "1"),
                    ("readme (2)", "theirs"),
                    ("readme (3)", "2"),
                    ("Docs/a.txt", "3"),
                    ("docs (2)/A.txt", "5"),
                    ("docs (2)/a (2).txt", "4"),
                    ("plan.txt", "theirs"),
                    ("Plan (2).txt", "incoming"),
                ];
                for (path, contents) in expected {
                    assert_eq!(read(&into.join(path)), contents, "{case:?}: {path}");
                }
                assert_eq!(list(&into).len(), 7 + more, "{case:?}: {:?}", list(&into));
                let left = list(&fixture.source_folder.join("notes"));
                assert!(!case.moves || left.is_empty(), "{case:?}: {left:?}");
                fixture.assert_no_staging();
            }
        }
    }
}

/// `Docs` and `docs` are both merged into the one folder of that name there:
/// what the second holds under a name of the first gets a number, also when
/// the first took that name as a number or to store another one.
///
/// parity: XFER-002, OPS-026
#[test]
fn what_two_folder_twins_hold_arrives_in_the_one_folder_there() {
    for case in Case::readable(Place::Stick) {
        let fixture = Fixture::new();
        let files = [
            ("\u{c9}t\u{e9}/a.txt", "1"),
            ("\u{e9}t\u{e9}/a.txt", "2"),
            ("\u{e9}t\u{e9}/b.txt", "3"),
            ("\u{c9}t\u{e9}/C", "4"),
            ("\u{c9}t\u{e9}/c", "5"),
            ("\u{e9}t\u{e9}/c (2)", "6"),
            ("\u{c9}t\u{e9}/d:e", "7"),
            ("\u{e9}t\u{e9}/d_e", "8"),
        ];
        fill(&fixture.source_folder, &files);
        let into = fixture.destination_folder.join("\u{c9}t\u{e9}");
        fs::create_dir(&into).unwrap();
        let mut engine = merging_engine(case, &fixture);

        let folders = [
            ("\u{c9}t\u{e9}", "\u{c9}t\u{e9}"),
            ("\u{e9}t\u{e9}", "\u{e9}t\u{e9}"),
        ];
        let result = merge(case, &fixture, &mut engine, &folders);

        assert_eq!(
            numbered_in(&result),
            [
                ("c", "c (2)"),
                ("a.txt", "a (2).txt"),
                ("c (2)", "c (2) (2)"),
                ("d_e", "d_e (2)")
            ],
            "{case:?}: {result:?}"
        );
        assert!(result.skipped.is_empty(), "{case:?}: {result:?}");
        assert_eq!(list(&into).len(), files.len(), "{case:?}");
        for (name, contents) in [
            ("a.txt", "1"),
            ("a (2).txt", "2"),
            ("c (2)", "5"),
            ("c (2) (2)", "6"),
            ("d_e", "7"),
            ("d_e (2)", "8"),
        ] {
            assert_eq!(read(&into.join(name)), contents, "{case:?}: {name}");
        }
    }
}

/// In a merged folder too, a name made storable never takes that of another
/// entry, a twin that cannot get a number is told, and a copy whose original
/// is kept is listed.
///
/// parity: XFER-002, XFER-028, OPS-047
#[test]
fn a_merged_folder_keeps_the_rules_of_a_new_one() {
    for case in Case::readable(Place::Stick) {
        if case.lower_first || case.workers > 1 {
            continue;
        }
        let fixture = Fixture::new();
        let folder = fixture.source_folder.join("notes");
        fill(
            &folder,
            &[("a:b", "1"), ("a_b", "2"), ("Docs/x", "3"), ("docs/x", "4")],
        );
        std::os::unix::fs::symlink("x", folder.join("docs/link")).unwrap();
        for name in [&b"CAF\xe9"[..], &b"caf\xe9"[..]] {
            fs::write(folder.join(OsStr::from_bytes(name)), "text").unwrap();
        }
        let into = fixture.destination_folder.join("notes");
        fs::create_dir(&into).unwrap();
        let mut engine = merging_engine(case, &fixture);

        let result = merge(case, &fixture, &mut engine, &[("notes", "notes")]);

        assert_eq!(
            numbered_in(&result),
            [("a:b", "a_b (2)"), ("docs", "docs (2)")],
            "{case:?}: {result:?}"
        );
        assert_eq!(read(&into.join("a_b")), "2", "{case:?}");
        assert_eq!(read(&into.join("a_b (2)")), "1", "{case:?}");
        let told: Vec<_> = result
            .errors
            .iter()
            .filter(|error| error.contains("already exists"))
            .collect();
        assert_eq!(told.len(), 1, "{case:?}: {result:?}");
        assert_eq!(
            result.recovery.len(),
            usize::from(case.moves),
            "{case:?}: {result:?}"
        );
        assert!(folder.join(OsStr::from_bytes(b"caf\xe9")).exists(), "{case:?}");
    }
}

/// When something else takes an item's name, or a twin's number, at the last
/// moment, the user is told: the item is not skipped without a word, its
/// original stays and nothing is overwritten. The share lists the folder
/// first, as many items go there.
///
/// parity: XFER-002, XFER-006
#[test]
fn a_name_or_number_taken_at_the_last_moment_is_told() {
    let twin = ("readme", "readme (2)");
    let troubles = [
        (Trouble::NumberTaken, "readme", twin.1, vec![]),
        (Trouble::Stranger("plan.txt"), "plan.txt", "PLAN.TXT", vec![twin]),
    ];
    for case in Case::readable(Place::Share) {
        for (trouble, name, taken, arrived) in &troubles {
            if case.lower_first || case.workers > 1 {
                continue;
            }
            let fixture = Fixture::new();
            let folder = fixture.source_folder.join("notes");
            fill(&folder, &[("README", "1"), ("readme", "2"), ("plan.txt", "2")]);
            for number in 0..40 {
                write(&folder.join(format!("{number}.txt")), "more");
            }
            let into = fixture.destination_folder.join("notes");
            fs::create_dir(&into).unwrap();
            let share = Arc::new(CaseShare {
                trouble: Some(*trouble),
                ..case.share(&fixture)
            });
            let told = Arc::new(Mutex::new(Vec::new()));
            let log = Arc::clone(&told);
            let mut engine = fixture
                .engine(share)
                .with_move_by_copying_question(|_| true)
                .with_failure_question(move |item: &FailedItem| {
                    log.lock().unwrap().push(item.name.clone());
                    FailureAnswer::Skip
                });

            let result = merge(case, &fixture, &mut engine, &[("notes", "notes")]);

            assert_eq!(*told.lock().unwrap(), [*name], "{case:?}: {result:?}");
            assert_eq!(result.errors.len(), 1, "{case:?}: {result:?}");
            assert!(result.skipped.is_empty(), "{case:?}: {result:?}");
            assert_eq!(numbered_in(&result), *arrived, "{case:?}: {result:?}");
            assert_eq!(read(&into.join("README")), "1", "{case:?}");
            assert_eq!(read(&into.join(taken)), "theirs", "{case:?}");
            assert_eq!(read(&folder.join(name)), "2", "{case:?}");
            fixture.assert_no_staging();
        }
    }
}

/// A run that gives no numbers, such as an Undo, skips an item whose name
/// was taken since the share listed the folder, as one found taken before.
///
/// parity: XFER-006
#[test]
fn a_run_without_numbers_skips_a_name_taken_since_the_listing() {
    let case = Case::readable(Place::Share)[0];
    let fixture = Fixture::new();
    let items: Vec<PathBuf> = (0..40)
        .map(|number| fixture.source_folder.join(format!("{number}.txt")))
        .collect();
    for item in &items {
        write(item, "mine");
    }
    let mut engine = fixture.engine(Arc::new(CaseShare {
        trouble: Some(Trouble::Stranger("7.txt")),
        ..case.share(&fixture)
    }));

    let selected: Vec<&Path> = items.iter().map(PathBuf::as_path).collect();
    let result = fixture.run(&mut engine, &selected, Request::Copy(ConflictPolicy::Skip));

    assert!(result.errors.is_empty(), "{result:?}");
    assert_eq!(result.skipped, [file_uri(&items[7])]);
    assert_eq!(read(&fixture.destination_folder.join("7.TXT")), "theirs");
}

/// Where names differ by case, only a name that is really taken gets a
/// number, also after a name that differs from it in case needed one.
///
/// parity: XFER-002, OPS-026
#[test]
fn a_free_name_is_kept_beside_a_numbered_one() {
    let case = Case::readable(Place::Share)[0];
    let fixture = Fixture::new();
    let files = [
        ("Spring/A.txt", "1"),
        ("Summer/A.txt", "2"),
        ("Summer/a.txt", "3"),
    ];
    fill(&fixture.source_folder, &files);
    let into = fixture.destination_folder.join("Photos");
    fs::create_dir(&into).unwrap();
    let mut engine = fixture.engine(local::local());

    let folders = [("Spring", "Photos"), ("Summer", "Photos")];
    let result = merge(case, &fixture, &mut engine, &folders);

    assert_eq!(numbered_in(&result), [("A.txt", "A (2).txt")], "{result:?}");
    assert_eq!(list(&into), ["A (2).txt", "A.txt", "a.txt"]);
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
            (replace, true, true),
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
            // It is on record as one that arrived.
            let folder = run.journals.join(if is_killed { "crashed" } else { "running" });
            let mut files = fs::read_dir(folder).unwrap().flatten().map(|file| file.path());
            let record = files.find(|path| path.extension() == Some("arrived".as_ref()));
            let record = read(&record.unwrap());
            assert!(!record.lines().last().unwrap().starts_with('?'), "{case}");
        }
    }
}

/// An item the share cannot rename onto itself, and whose copy failed, did
/// not arrive: the next one of its name replaces the old file.
///
/// parity: XFER-009
#[test]
fn an_item_that_could_not_be_moved_is_in_nobodys_way() {
    let name = Path::new("plan.txt");
    for is_there in [false, true] {
        let outside = tempfile::tempdir().unwrap();
        let [one, two] = ["one", "two"].map(|folder| outside.path().join(folder).join(name));
        let mut files = vec![(one.as_path(), "one"), (two.as_path(), "two")];
        if is_there {
            files.push((name, "old"));
        }
        let trouble: Interruption = Box::new(|| TransferError::failed("Connection reset by peer"));
        let mut run = UnsteadyRun::new(&files, None, Some(trouble));

        let first = run.move_item(&one, ConflictPolicy::Replace).expect("a result");
        let second = run.move_item(&two, ConflictPolicy::Replace).expect("a result");

        assert_eq!(
            (first.errors.len(), second.done.len()),
            (1, 1),
            "{first:?}, {second:?}"
        );
        assert_eq!(read(&run.fixture.destination_folder.join(name)), "two");
        assert_eq!(read(&one), "one");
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
