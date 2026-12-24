// SPDX-License-Identifier: AGPL-3.0-only
//! Replace on shares, servers and phones whose connection breaks at any
//! step, or where the app is killed there: the old or the new file is always
//! there under a name the user is told, and no message names a file that
//! does not exist (XFER-010, XFER-026).

use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gio::prelude::*;
use ox_core::transfer::{
    is_own_backup_name, Cancellation, ConflictPolicy, FilesystemInfo, ItemIdentity, JournalFolder, Node,
    NodeInfo, ResumePoint, TransferError, TransferJournal, TransferMode, TransferResult, UnfinishedTransfer,
};

use crate::transfer_support::{
    local::{ignoring_case, local_path_of, LocalNode, Provider},
    *,
};

/// How a place replaces a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// An SMB share: not in one step. It ignores case, says who an item is,
    /// and does not delete a file that is read-only.
    Share,
    /// An SFTP server: not in one step.
    Server,
    /// A phone: not in one step.
    Phone,
    /// An FTP server: in one step.
    OneStep,
    /// A `WebDAV` server: in one step for the app, but it deletes the old
    /// file first.
    DeletesFirst,
}

const PLACES: [Place; 5] = [
    Place::Share,
    Place::Server,
    Place::Phone,
    Place::OneStep,
    Place::DeletesFirst,
];

/// What happens at a call that changes something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// The connection breaks before it is made.
    Before,
    /// It is made, but the answer gets lost.
    After,
    /// The app is killed before it is made.
    KilledBefore,
    /// The app is killed once it was made.
    KilledAfter,
}

impl Cut {
    fn kills(self) -> bool {
        matches!(self, Cut::KilledBefore | Cut::KilledAfter)
    }

    fn is_after(self) -> bool {
        matches!(self, Cut::After | Cut::KilledAfter)
    }
}

/// Where the connection breaks, or the app is killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Trouble {
    /// The number of the changing call.
    at: usize,
    cut: Cut,
    /// How many of the next calls fail too, questions included.
    outage: usize,
}

/// The connection for good.
const FOR_GOOD: usize = usize::MAX;

/// The folder at `root` as a place whose connection can break.
struct Remote {
    root: PathBuf,
    place: Place,
    trouble: Mutex<Vec<Trouble>>,
    /// The changing calls so far.
    changes: AtomicUsize,
    /// How many calls still fail.
    down: AtomicUsize,
    /// Refuses to rename this file, as one another program has open.
    in_use: Option<PathBuf>,
}

impl Remote {
    fn has(&self, node: &LocalNode) -> bool {
        node.local_path().starts_with(&self.root)
    }

    fn stored(&self, node: &LocalNode) -> LocalNode {
        if self.place == Place::Share {
            node.at(ignoring_case(&self.root, node.local_path()))
        } else {
            node.clone()
        }
    }

    fn target(&self, node: &LocalNode, target: &dyn Node) -> LocalNode {
        self.stored(&node.at(local_path_of(target)))
    }

    /// Whether the connection answers a call now.
    fn answer(&self) -> Result<(), TransferError> {
        let next = |left: usize| (left == FOR_GOOD).then_some(left).or(left.checked_sub(1));
        match self.down.try_update(Ordering::SeqCst, Ordering::SeqCst, next) {
            Ok(_) => Err(Self::broken()),
            Err(_) => Ok(()),
        }
    }

    fn broken() -> TransferError {
        TransferError::failed("Connection reset by peer")
    }

    /// Makes a change of several `steps`: the trouble can come before and
    /// after each.
    fn change(
        &self,
        steps: &mut [&mut dyn FnMut() -> Result<(), TransferError>],
    ) -> Result<(), TransferError> {
        self.answer()?;
        for step in steps {
            let number = self.changes.fetch_add(1, Ordering::SeqCst);
            let trouble = self
                .trouble
                .lock()
                .unwrap()
                .iter()
                .find(|trouble| trouble.at == number)
                .copied();
            let Some(trouble) = trouble else {
                step()?;
                continue;
            };
            if trouble.cut.is_after() {
                // Nobody hears it if this is refused either.
                let _ = step();
            }
            if trouble.cut.kills() {
                // Not a panic of a test: nothing is printed.
                std::panic::resume_unwind(Box::new("killed"));
            }
            self.down.store(trouble.outage, Ordering::SeqCst);
            return Err(Self::broken());
        }
        Ok(())
    }

    /// As a server does, refuses what goes from one place to another.
    fn check_same_place(&self, node: &LocalNode, target: &dyn Node) -> Result<(), TransferError> {
        if self.has(node) == local_path_of(target).starts_with(&self.root) {
            return Ok(());
        }
        Err(TransferError::NotSupported("Operation not supported".into()))
    }

    fn check_not_in_use(&self, node: &LocalNode) -> Result<(), TransferError> {
        if self.in_use.as_deref() == Some(node.local_path()) {
            return Err(TransferError::Busy("The file is in use".into()));
        }
        Ok(())
    }
}

impl Provider for Remote {
    fn is_on_share(&self, node: &LocalNode) -> bool {
        self.place == Place::Share && self.has(node)
    }

    fn has_sibling_staging(&self) -> bool {
        self.place == Place::Phone
    }

    fn path(&self, node: &LocalNode) -> Option<PathBuf> {
        (!self.has(node)).then(|| node.local_path().to_path_buf())
    }

    fn filesystem(&self, node: &LocalNode) -> Option<FilesystemInfo> {
        let kind = if self.has(node) { "cifs" } else { "ext4" };
        Some(FilesystemInfo {
            kind: Some(kind.into()),
            free: None,
            id: Some(kind.into()),
        })
    }

    fn exists(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> bool {
        self.info(node, cancel).is_ok()
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        if !self.has(node) {
            return node.local_info(cancel);
        }
        self.answer()?;
        let mut info = self.stored(node).local_info(cancel)?;
        if self.place != Place::Share {
            info.identity = None;
        }
        info.mode = None;
        Ok(info)
    }

    fn children(
        &self,
        node: &LocalNode,
        cancel: Option<&Cancellation>,
    ) -> Result<Vec<Box<dyn Node>>, TransferError> {
        if self.has(node) {
            self.answer()?;
        }
        let mut children = self.stored(node).local_children(cancel)?;
        children.sort_by_key(|child| child.name());
        Ok(children)
    }

    fn create_directory(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<(), TransferError> {
        self.change(&mut [&mut || self.stored(node).local_create_directory(cancel)])
    }

    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        let target = self.target(node, target);
        self.change(&mut [&mut || node.local_copy_file(&target, cancel, progress)])
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        self.check_same_place(node, target)?;
        let (node, target) = (self.stored(node), self.target(node, target));
        self.check_not_in_use(&node)?;
        if self.place == Place::Share && self.answer().is_err() {
            // GVfs takes a name it cannot ask about for a free one, and
            // libsmbclient then deletes what is there.
            return self.change(&mut [&mut || node.local_replace_native(&target, cancel)]);
        }
        self.change(&mut [&mut || node.local_move_native(&target, cancel)])
    }

    fn replace_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        let in_one_step = matches!(self.place, Place::OneStep | Place::DeletesFirst);
        if !in_one_step || self.check_same_place(node, target).is_err() {
            return Err(TransferError::ReplaceUnsupported("Not in one step.".into()));
        }
        let target = self.target(node, target);
        self.check_not_in_use(&target)?;
        if self.place == Place::OneStep {
            return self.change(&mut [&mut || node.local_replace_native(&target, cancel)]);
        }
        self.change(&mut [&mut || target.local_delete(), &mut || {
            node.local_move_native(&target, cancel)
        }])
    }

    fn flush(&self, node: &LocalNode, published: &[ItemIdentity]) -> Result<(), TransferError> {
        if self.has(node) {
            return self.answer();
        }
        node.local_flush(published)
    }

    fn delete(&self, node: &LocalNode) -> Result<(), TransferError> {
        let node = self.stored(node);
        let is_read_only = fs::symlink_metadata(node.local_path())
            .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().readonly());
        if is_read_only && self.is_on_share(&node) {
            self.answer()?;
            return Err(TransferError::PermissionDenied("Permission denied".into()));
        }
        self.change(&mut [&mut || node.local_delete()])
    }
}

/// How the item gets to the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Copy,
    /// From another folder of the place.
    Move,
    /// From this computer, which copies it and then deletes the original.
    MoveByCopying,
}

const WAYS: [Way; 3] = [Way::Copy, Way::Move, Way::MoveByCopying];

/// The files of an item: their path in the source, the one the old file has
/// at the destination, and whether there is an old one.
#[derive(Debug, Clone, Copy)]
struct Item {
    name: &'static str,
    files: &'static [(&'static str, &'static str, bool)],
    is_read_only: bool,
}

const FILE: Item = Item {
    name: "plan.txt",
    files: &[("plan.txt", "plan.txt", true)],
    is_read_only: false,
};
const FOLDER: Item = Item {
    name: "Docs",
    files: &[
        ("Docs/a.txt", "Docs/a.txt", true),
        ("Docs/b.txt", "Docs/b.txt", false),
        ("Docs/Old/c.txt", "Docs/Old/c.txt", true),
    ],
    is_read_only: false,
};
const OTHER_CASE: Item = Item {
    name: "plan.txt",
    files: &[("plan.txt", "PLAN.TXT", true)],
    is_read_only: false,
};
const READ_ONLY: Item = Item {
    name: "plan.txt",
    files: &[("plan.txt", "plan.txt", true)],
    is_read_only: true,
};

/// The items that are worth a try in `place`.
fn items(place: Place) -> Vec<Item> {
    let mut items = vec![FILE, FOLDER];
    if place == Place::Share {
        items.extend([OTHER_CASE, READ_ONLY]);
    }
    items
}

/// One Replace of an [`Item`], with trouble on the way.
struct Scene {
    fixture: Fixture,
    from: PathBuf,
    into: PathBuf,
    journals: PathBuf,
    remote: Arc<Remote>,
    item: Item,
    way: Way,
}

impl Scene {
    fn new(place: Place, item: Item, way: Way, trouble: &[Trouble]) -> Self {
        let fixture = Fixture::with_destination("remote");
        let root = fixture.destination_folder.clone();
        let into = root.join("into");
        let from = if way == Way::Move {
            root.join("from")
        } else {
            fixture.source_folder.join("from")
        };
        for (name, old_name, is_there) in item.files {
            write_below(&from.join(name), &format!("new {name}"));
            if *is_there {
                let old = into.join(old_name);
                write_below(&old, &format!("old {name}"));
                if item.is_read_only {
                    set_mode(&old, 0o444);
                }
            }
        }
        fs::create_dir_all(&into).unwrap();
        let remote = Arc::new(Remote {
            root,
            place,
            trouble: Mutex::new(trouble.to_vec()),
            changes: AtomicUsize::new(0),
            down: AtomicUsize::new(0),
            in_use: None,
        });
        Self {
            journals: fixture.root.join("journals"),
            fixture,
            from,
            into,
            remote,
            item,
            way,
        }
    }

    fn mode(&self) -> TransferMode {
        if self.way == Way::Copy {
            TransferMode::Copy
        } else {
            TransferMode::Move
        }
    }

    /// Runs the transfer; `Err` with what the journal kept when the app was
    /// killed.
    fn run(&self) -> Result<TransferResult, Box<UnfinishedTransfer>> {
        let (running, crashed) = (self.journals.join("running"), self.journals.join("crashed"));
        let source = self.from.join(self.item.name);
        let run = JournalFolder::new(&running)
            .start(self.mode(), &file_uri(&self.into), &[file_uri(&source)])
            .unwrap();
        let ended = catch_unwind(AssertUnwindSafe(|| self.go(run.journal(), None)));
        ended.map_err(|_| {
            // What the disk holds, without the lock of a run.
            fs::create_dir(&crashed).unwrap();
            for file in fs::read_dir(&running).unwrap().flatten() {
                fs::copy(file.path(), crashed.join(file.file_name())).unwrap();
            }
            Box::new(JournalFolder::new(&crashed).collect().remove(0))
        })
    }

    fn go(&self, journal: TransferJournal, resume: Option<ResumePoint>) -> TransferResult {
        let provider = Arc::clone(&self.remote) as Arc<dyn Provider>;
        let mut engine = self
            .fixture
            .engine(provider)
            .with_move_by_copying_question(|_| true)
            .with_journal(Some(journal))
            .with_resume(resume);
        let source = self.from.join(self.item.name);
        let policy = ConflictPolicy::Replace;
        let request = if self.way == Way::Copy {
            Request::CopyInto(&self.into, policy)
        } else {
            Request::MoveInto(&self.into, policy)
        };
        self.fixture.run(&mut engine, &[&source], request)
    }

    /// The text of the file called `name` at the destination.
    fn there(&self, name: &str) -> Option<String> {
        let path = self.into.join(name);
        let stored = if self.remote.place == Place::Share {
            ignoring_case(&self.into, &path)
        } else {
            path
        };
        fs::read_to_string(stored).ok()
    }

    /// Every file of the engine's at the destination.
    fn engine_files(&self) -> Vec<PathBuf> {
        self.fixture
            .leftovers()
            .iter()
            .map(|name| self.fixture.destination_folder.join(name))
            .collect()
    }

    /// Checks what is there after the run that ended with `result`.
    fn check(&self, result: &TransferResult, case: &str) {
        let is_whole = !result.done.is_empty() && result.errors.is_empty();
        let told = result.errors.join("\n");
        let named: Vec<PathBuf> = told
            .split_whitespace()
            .filter(|word| word.starts_with("file://"))
            .map(|uri| local_path(uri.trim_end_matches(['.', ','])))
            .collect();
        let is_conditional = told.contains("If the file is missing there, look for it at")
            || told.contains("the prior file may remain at");
        for path in &named {
            // The staging that could not be removed is told as it was before.
            let is_cleanup = result
                .recovery
                .iter()
                .any(|told| told.starts_with("Incomplete staging") && told.contains(&file_uri(path)));
            assert!(
                path.exists() || is_conditional || is_cleanup,
                "names {}, which does not exist: {case}",
                path.display()
            );
        }
        for path in self.engine_files() {
            if is_backup_path(&path) {
                assert!(named.contains(&path), "{} is not named: {case}", path.display());
            }
        }
        for (name, _, was_there) in self.item.files {
            let (old, new) = (format!("old {name}"), format!("new {name}"));
            match self.there(name) {
                Some(text) if text == new => {}
                Some(text) => assert!(text == old && !is_whole, "{name} is {text:?}: {case}"),
                None if *was_there => {
                    let kept = named.iter().any(|path| holds_one_of(path, &[&old, &new]));
                    assert!(kept, "{name} is gone: {case}");
                }
                None => assert!(!is_whole, "{name} is not there: {case}"),
            }
            // Whatever happens, the new file is somewhere the user can see.
            let original = fs::read_to_string(self.from.join(name));
            let is_kept = original.is_ok_and(|text| text == new)
                || self.there(name) == Some(new.clone())
                || named.iter().any(|path| holds_one_of(path, &[&new]));
            assert!(is_kept, "the new {name} is lost: {case}");
        }
        assert!(
            !result.done.is_empty() || !told.is_empty(),
            "nothing told: {case}"
        );
    }
}

fn write_below(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write(path, text);
}

fn is_backup_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(is_own_backup_name)
}

/// Whether one of `texts` is in the file at `path` or below it.
fn holds_one_of(path: &Path, texts: &[&str]) -> bool {
    if path.is_dir() {
        let mut entries = fs::read_dir(path).unwrap().flatten();
        return entries.any(|entry| holds_one_of(&entry.path(), texts));
    }
    fs::read_to_string(path).is_ok_and(|text| texts.contains(&text.as_str()))
}

/// Without trouble nothing of the engine's stays, and the new files have
/// their own spelling. A read-only file on a share is refused, and all is
/// as before.
///
/// parity: XFER-009, XFER-010, XFER-026
#[test]
fn replace_leaves_only_the_new_files() {
    for place in PLACES {
        for way in WAYS {
            for item in items(place) {
                let scene = Scene::new(place, item, way, &[]);
                let result = scene.run().expect("no kill");
                let case = format!("{place:?} {way:?} {item:?}: {result:?}");
                scene.check(&result, &case);
                assert!(scene.engine_files().is_empty(), "{case}");
                let names = list(&scene.into);
                assert_eq!(names, [item.name], "{case}");
                if item.is_read_only {
                    assert!(
                        result.errors[0].contains("Nothing was replaced. Permission denied"),
                        "{case}"
                    );
                    assert_eq!(read(&scene.into.join(item.name)), "old plan.txt", "{case}");
                    assert_eq!(read(&scene.from.join(item.name)), "new plan.txt", "{case}");
                } else {
                    assert!(result.errors.is_empty(), "{case}");
                    assert_eq!(result.overwritten.len(), 1, "{case}");
                }
            }
        }
    }
}

/// How many changing calls the scene takes.
fn changes(place: Place, item: Item, way: Way) -> usize {
    let scene = Scene::new(place, item, way, &[]);
    let _ = scene.run();
    scene.remote.changes.load(Ordering::SeqCst)
}

/// Runs `check` with trouble at every changing call.
fn at_every_change(cuts: &[Cut], outages: &[usize], check: impl Fn(&Scene, &str)) -> usize {
    let mut runs = 0;
    for place in PLACES {
        for way in WAYS {
            for item in items(place) {
                for at in 0..changes(place, item, way) {
                    for (cut, outage) in cuts
                        .iter()
                        .flat_map(|cut| outages.iter().map(move |outage| (*cut, *outage)))
                    {
                        let trouble = Trouble { at, cut, outage };
                        let scene = Scene::new(place, item, way, &[trouble]);
                        check(&scene, &format!("{place:?} {way:?} {item:?} {trouble:?}"));
                        runs += 1;
                    }
                }
            }
        }
    }
    runs
}

/// The connection breaks at a changing call, for that call only, for some
/// more or for good.
///
/// parity: XFER-010, XFER-026
#[test]
fn a_broken_connection_loses_neither_file() {
    let outages = [0, 2, FOR_GOOD];
    let runs = at_every_change(&[Cut::Before, Cut::After], &outages, |scene, case| {
        let result = scene.run().expect("no kill");
        scene.check(&result, &format!("{case}: {result:?}"));
    });
    assert!(runs > 1000, "{runs}");
}

/// Where only one call fails, no name stays empty, and a file that was
/// replaced is not told as one whose Replace was interrupted.
///
/// parity: XFER-010, XFER-026
#[test]
fn a_connection_that_is_back_at_once_settles_the_replace() {
    at_every_change(&[Cut::Before, Cut::After], &[0], |scene, case| {
        let result = scene.run().expect("no kill");
        let told = result.errors.join("\n");
        for (name, _, _) in scene.item.files.iter().filter(|(_, _, was_there)| *was_there) {
            let text = scene.there(name);
            assert!(text.is_some(), "{name} is not there: {case}: {result:?}");
            let is_new = text == Some(format!("new {name}"));
            assert!(!is_new || !told.contains("was interrupted"), "{case}: {result:?}");
        }
    });
}

/// The new file got its name, but the answer was lost: it is kept.
///
/// parity: XFER-010
#[test]
fn an_installation_without_an_answer_counts() {
    // After the copy and the rename aside; a server's staging folder comes
    // first.
    for (place, at) in [(Place::Share, 2), (Place::Server, 3)] {
        let trouble = Trouble {
            at,
            cut: Cut::After,
            outage: 0,
        };
        let scene = Scene::new(place, FILE, Way::Copy, &[trouble]);
        let result = scene.run().expect("no kill");
        assert!(result.errors.is_empty(), "{place:?}: {result:?}");
        assert_eq!(read(&scene.into.join("plan.txt")), "new plan.txt", "{place:?}");
        assert!(scene.engine_files().is_empty(), "{place:?}: {result:?}");
    }
}

/// The new file got its name, but the answer was lost, and the connection
/// is back only while the old file could be put back: a share would delete
/// the new one for it, which a move has no other copy of.
///
/// parity: XFER-010, XFER-026
#[test]
fn a_share_that_comes_back_later_keeps_the_moved_file() {
    for item in items(Place::Share) {
        for at in 0..changes(Place::Share, item, Way::Move) {
            for outage in 1..=6 {
                let trouble = Trouble {
                    at,
                    cut: Cut::After,
                    outage,
                };
                let scene = Scene::new(Place::Share, item, Way::Move, &[trouble]);
                let result = scene.run().expect("no kill");
                scene.check(&result, &format!("{item:?} {trouble:?}: {result:?}"));
            }
        }
    }
}

/// The connection breaks at the first deletion of the old file, and the
/// answer to the second is lost: the share did not refuse it, and the new
/// file stays.
///
/// parity: XFER-010, XFER-026
#[test]
fn a_second_deletion_without_an_answer_keeps_the_new_file() {
    // After the rename aside and the installation; the copy comes first, or
    // the move's try that overwrites nothing.
    for way in [Way::Move, Way::Copy] {
        let trouble = |at, cut| Trouble { at, cut, outage: 0 };
        let troubles = [trouble(3, Cut::Before), trouble(4, Cut::After)];
        let scene = Scene::new(Place::Share, FILE, way, &troubles);
        let result = scene.run().expect("no kill");
        let case = format!("{way:?}: {result:?}");
        scene.check(&result, &case);
        assert!(result.errors.is_empty(), "{case}");
        assert_eq!(scene.there("plan.txt").as_deref(), Some("new plan.txt"), "{case}");
    }
}

/// The app is killed at a changing call. What is there is found from the
/// journal, and the resumed run finishes the Replace; the old file it had
/// renamed aside stays, and is named with the name it had.
///
/// parity: XFER-010, OPS-038
#[test]
fn a_killed_replace_is_found_and_resumed() {
    let killed = [Cut::KilledBefore, Cut::KilledAfter];
    at_every_change(&killed, &[0], |scene, case| {
        let left = match scene.run() {
            Ok(result) => panic!("not killed: {case}: {result:?}"),
            Err(left) => left,
        };
        let aside = left.moved_aside().cloned();
        let backups: Vec<PathBuf> = scene
            .engine_files()
            .into_iter()
            .filter(|path| is_backup_path(path))
            .collect();
        if let [backup] = backups.as_slice() {
            let aside = aside.as_ref().expect("the journal names the backup");
            assert_eq!(aside.backup, file_uri(backup), "{case}");
            let kept = scene.item.files.iter().any(|(name, _, _)| {
                file_uri(&scene.into.join(name)) == aside.original
                    && holds_one_of(backup, &[&format!("old {name}")])
            });
            assert!(kept, "{case}: {aside:?}");
        } else {
            assert!(backups.is_empty(), "{case}: {backups:?}");
        }
        for (name, _, _) in scene.item.files.iter().filter(|(_, _, was_there)| *was_there) {
            let known = [aside.as_ref().map(|aside| aside.backup.as_str()), left.staging()]
                .into_iter()
                .flatten()
                .any(|uri| {
                    holds_one_of(
                        &local_path(uri),
                        &[&format!("old {name}"), &format!("new {name}")],
                    )
                });
            assert!(
                scene.there(name).is_some()
                    || known
                    || (scene.way == Way::Move && scene.from.join(name).exists()),
                "{name} is gone: {case}"
            );
        }

        scene.remote.trouble.lock().unwrap().clear();
        let source = scene.from.join(scene.item.name);
        if !source.exists() {
            // It had arrived.
            for (name, _, _) in scene.item.files {
                assert_eq!(scene.there(name), Some(format!("new {name}")), "{case}");
            }
            return;
        }
        let point = left.resume_point();
        let run = left.resume(&[file_uri(&source)]);
        let result = scene.go(run.journal(), point);
        let case = format!("{case}: {result:?}");
        // A resumed move takes an entry it had copied before for another
        // one's, and so an old file that came back: both are still there.
        let is_refused = result
            .errors
            .iter()
            .any(|error| error.ends_with("Nothing was overwritten."));
        let may_refuse = scene.way == Way::MoveByCopying || scene.item.is_read_only;
        assert!(!is_refused || may_refuse, "{case}");
        for (name, _, _) in scene.item.files {
            let is_new = scene.there(name) == Some(format!("new {name}"));
            assert!(is_new || scene.item.is_read_only || is_refused, "{name}: {case}");
            assert!(is_new || scene.from.join(name).exists(), "{name}: {case}");
        }
        for backup in &backups {
            assert!(backup.exists(), "{case}");
        }
    });
}

fn local_path(uri: &str) -> PathBuf {
    gio::File::for_uri(uri).path().unwrap()
}

/// A file another program has open is not renamed: nothing changes.
///
/// parity: XFER-010
#[test]
fn a_file_in_use_stays_as_it_is() {
    for place in PLACES {
        for way in WAYS {
            let mut scene = Scene::new(place, FILE, way, &[]);
            let old = scene.into.join("plan.txt");
            Arc::get_mut(&mut scene.remote).unwrap().in_use = Some(old.clone());
            let result = scene.run().expect("no kill");
            let case = format!("{place:?} {way:?}: {result:?}");
            assert_eq!(result.errors, ["plan.txt: The file is in use"], "{case}");
            assert_eq!(read(&old), "old plan.txt", "{case}");
            assert_eq!(read(&scene.from.join("plan.txt")), "new plan.txt", "{case}");
            assert!(scene.engine_files().is_empty(), "{case}");
        }
    }
}

/// A file that cannot be moved from its disk is copied. The old one is not
/// touched before the copy is complete.
///
/// parity: XFER-010, XFER-013
#[test]
fn a_move_from_another_disk_touches_the_old_file_only_once_it_is_copied() {
    for place in PLACES {
        // The first changing call is the copy, or the folder it goes into.
        let first = Trouble {
            at: 0,
            cut: Cut::KilledBefore,
            outage: 0,
        };
        let scene = Scene::new(place, FILE, Way::MoveByCopying, &[first]);
        let left = scene.run().expect_err("killed");
        assert_eq!(left.moved_aside(), None, "{place:?}");
        assert_eq!(list(&scene.into), ["plan.txt"], "{place:?}");
    }
}

/// Cuts at several calls that a small generator picks, some with a kill.
///
/// parity: XFER-010, XFER-026
#[test]
fn several_broken_connections_lose_neither_file() {
    let runs = std::env::var("OX_REPLACE_RUNS")
        .ok()
        .and_then(|runs| runs.parse().ok())
        .unwrap_or(300);
    let first = std::env::var("OX_REPLACE_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(1u64);
    for seed in (first..).take(runs) {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut pick = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state >> 33).unwrap() % below
        };
        let place = PLACES[pick(PLACES.len())];
        let way = WAYS[pick(WAYS.len())];
        let items = items(place);
        let item = items[pick(items.len())];
        let troubles: Vec<Trouble> = (0..=pick(4))
            .map(|_| Trouble {
                at: pick(16),
                cut: [Cut::Before, Cut::After][pick(2)],
                outage: [0, 0, 1, 2, 3, 5, 8][pick(7)],
            })
            .collect();
        let scene = Scene::new(place, item, way, &troubles);
        let result = scene.run().expect("no kill");
        scene.check(
            &result,
            &format!("seed {seed}, {place:?} {way:?} {item:?} {troubles:?}: {result:?}"),
        );
    }
}
