// SPDX-License-Identifier: AGPL-3.0-only
//! `README` and `readme` at a destination that replaces the first with the
//! second instead of refusing it: neither is lost, one that keeps both
//! names gets them unchanged, and other names cost nothing.

#[path = "stored_items.rs"]
mod stored_items;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use ox_core::transfer::{
    is_own_staging_name, Cancellation, ConflictPolicy, FailureAnswer, JournalFolder, JournalRun,
    TransferEngine, TransferError, TransferMode, TransferResult,
};

use crate::transfer_support::{
    local::Provider,
    overwriting::{Kind, Overwriting, Trouble},
    *,
};

const KINDS: [Kind; 3] = [Kind::Server, Kind::LinuxServer, Kind::Phone];
const ALL_KINDS: [Kind; 5] = [
    Kind::Server,
    Kind::LinuxServer,
    Kind::ShoutingServer,
    Kind::AgreeingServer,
    Kind::Phone,
];
const TWINS: [&str; 2] = ["README.txt", "readme.txt"];

/// What the ordinary files of [`Setup::notes`] hold.
const ORDINARY: &str = "ordinary";

/// No trouble.
fn none() -> Trouble {
    Box::new(|_, _| None)
}

/// One copy or move to a destination of `kind`.
#[derive(Debug, Clone, Copy)]
struct Case {
    kind: Kind,
    workers: usize,
    moves: bool,
    lower_first: bool,
}

/// Every combination of one file at a time or several, copy or move, and
/// either twin first.
fn cases(kind: Kind) -> Vec<Case> {
    let mut cases = Vec::new();
    for workers in [1, 4] {
        for moves in [false, true] {
            for lower_first in [false, true] {
                cases.push(Case {
                    kind,
                    workers,
                    moves,
                    lower_first,
                });
            }
        }
    }
    cases
}

/// The journals of a run, and what is left of them when the app is killed.
struct Journals {
    root: PathBuf,
    /// Held while the run lives.
    _run: JournalRun,
}

impl Journals {
    /// Records the runs of `setup` over `items` from now on.
    fn new(setup: &mut Setup, case: Case, items: &[PathBuf]) -> Self {
        let root = setup.fixture.source_folder.parent().unwrap().join("journals");
        let uris: Vec<String> = items.iter().map(|item| file_uri(item)).collect();
        let destination = file_uri(&setup.fixture.destination_folder);
        let run = JournalFolder::new(root.join("running")).start(case.mode(), &destination, &uris);
        let run = run.unwrap();
        setup.engine = case.engine(setup).with_journal(Some(run.journal()));
        Self { root, _run: run }
    }

    /// Kills the app, and gives `setup` the engine of the run that goes on
    /// with `items`, which lasts as long as what is returned.
    fn resume(self, setup: &mut Setup, case: Case, items: &[PathBuf]) -> JournalRun {
        let crashed = self.root.join("crashed");
        std::fs::create_dir(&crashed).unwrap();
        for file in std::fs::read_dir(self.root.join("running")).unwrap().flatten() {
            std::fs::copy(file.path(), crashed.join(file.file_name())).unwrap();
        }
        let left = JournalFolder::new(&crashed).collect().remove(0);
        let point = left.resume_point();
        let uris: Vec<String> = items.iter().map(|item| file_uri(item)).collect();
        let run = left.resume(&uris);
        setup.engine = case
            .engine(setup)
            .with_journal(Some(run.journal()))
            .with_resume(point);
        run
    }
}

/// A run and what it goes to.
struct Setup {
    fixture: Fixture,
    destination: Arc<Overwriting>,
    engine: TransferEngine,
}

impl Case {
    fn setup(self, trouble: Trouble) -> Setup {
        let fixture = Fixture::new();
        let root = &fixture.destination_folder;
        let destination = Arc::new(Overwriting::new(root, self.kind, self.lower_first, trouble));
        let engine = fixture.engine(Arc::clone(&destination) as Arc<dyn Provider>);
        let mut setup = Setup {
            fixture,
            destination,
            engine,
        };
        setup.engine = self.engine(&setup);
        setup
    }

    /// A new engine for `setup`.
    fn engine(self, setup: &Setup) -> TransferEngine {
        setup
            .fixture
            .engine(Arc::clone(&setup.destination) as Arc<dyn Provider>)
            .with_copy_workers(self.workers)
            .with_move_by_copying_question(|_| true)
    }

    fn mode(self) -> TransferMode {
        if self.moves {
            TransferMode::Move
        } else {
            TransferMode::Copy
        }
    }

    fn request(self, policy: ConflictPolicy) -> Request<'static> {
        if self.moves {
            Request::Move(policy)
        } else {
            Request::Copy(policy)
        }
    }

    /// `twins` in the order they are listed.
    fn in_order(self, twins: [&'static str; 2]) -> [&'static str; 2] {
        let [upper, lower] = twins;
        if self.lower_first {
            [lower, upper]
        } else {
            twins
        }
    }
}

impl Setup {
    /// The folder `notes` with a file for each of `paths`, holding its path,
    /// and 20 ordinary ones, enough to be copied side by side.
    fn notes(&self, paths: &[&str]) -> PathBuf {
        let folder = self.fixture.source_folder.join("notes");
        std::fs::create_dir(&folder).unwrap();
        for number in 0..20 {
            write(&folder.join(format!("{number}.txt")), ORDINARY);
        }
        for path in paths {
            create(&folder, path);
        }
        folder
    }

    /// The items at `paths` in the source folder, made by [`create`].
    fn selected(&self, paths: &[&str]) -> Vec<PathBuf> {
        for path in paths {
            create(&self.fixture.source_folder, path);
        }
        let names = paths.iter().map(|path| path.split('/').next().unwrap());
        names.map(|name| self.fixture.source_folder.join(name)).collect()
    }

    fn run(&mut self, items: &[PathBuf], request: Request<'_>) -> TransferResult {
        let items: Vec<&Path> = items.iter().map(PathBuf::as_path).collect();
        let result = self.fixture.run(&mut self.engine, &items, request);
        assert_eq!(self.fixture.leftovers(), [""; 0], "{result:?}");
        result
    }

    /// The files that arrived, by path, each with what it holds.
    fn arrived(&self) -> Vec<(String, String)> {
        files_in(&self.fixture.destination_folder)
    }
}

/// A file at `path` below `folder` that holds `path`.
fn create(folder: &Path, path: &str) {
    let file = folder.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    write(&file, path);
}

/// The files below `folder` but the ordinary ones, by path, each with what
/// it holds.
fn files_in(folder: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for name in list(folder) {
        let path = folder.join(&name);
        if path.is_dir() {
            let below = files_in(&path);
            files.extend(
                below
                    .into_iter()
                    .map(|(path, text)| (format!("{name}/{path}"), text)),
            );
        } else {
            files.push((name, read(&path)));
        }
    }
    files.sort();
    files.retain(|(_, text)| text != ORDINARY);
    files
}

/// `files` as [`files_in`] lists them.
fn expected(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut files: Vec<_> = files
        .iter()
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect();
    files.sort();
    files
}

/// `name` with the number 2, as Keep both gives it.
fn second(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem} (2).{extension}"),
        None => format!("{name} (2)"),
    }
}

/// parity: XFER-002, XFER-013
#[test]
fn both_twins_in_a_folder_arrive_and_the_later_one_gets_a_number() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let notes = setup.notes(&[TWINS[0], TWINS[1], "Docs/plan.txt", "docs/plan.txt", "x.txt"]);

            let result = setup.run(std::slice::from_ref(&notes), case.request(ConflictPolicy::Skip));

            let [first, later] = case.in_order(TWINS);
            let [first_folder, later_folder] = case.in_order(["Docs", "docs"]);
            assert_eq!(
                setup.arrived(),
                expected(&[
                    ("notes/x.txt", "x.txt"),
                    (&format!("notes/{first}"), first),
                    (&format!("notes/{}", second(later)), later),
                    (
                        &format!("notes/{first_folder}/plan.txt"),
                        &format!("{first_folder}/plan.txt")
                    ),
                    (
                        &format!("notes/{}/plan.txt", second(later_folder)),
                        &format!("{later_folder}/plan.txt")
                    ),
                ]),
                "{case:?}: {result:?}"
            );
            assert!(result.errors.is_empty(), "{case:?}: {result:?}");
            assert_eq!(result.numbered.len(), 2, "{case:?}: {result:?}");
            assert_eq!(notes.exists(), !case.moves, "{case:?}");
            assert!(setup.destination.ghosts().is_empty(), "{case:?}");
        }
    }
}

/// More than two, one of which has the number already, and a composed and a
/// decomposed name, which only a phone's storage may take for one.
///
/// parity: XFER-002
#[test]
fn every_twin_arrives_under_a_name_of_its_own() {
    let names = ["READ", "READ (2)", "Read", "read", "É", "é"];
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let notes = setup.notes(&names);

            let result = setup.run(&[notes], case.request(ConflictPolicy::Skip));

            let mut contents: Vec<String> = setup.arrived().into_iter().map(|(_, text)| text).collect();
            contents.sort();
            let mut all = names.map(String::from);
            all.sort();
            assert_eq!(contents, all, "{case:?}: {result:?}");
            assert!(
                setup
                    .arrived()
                    .contains(&("notes/READ (2)".into(), "READ (2)".into())),
                "{case:?}: {result:?}"
            );
        }
    }
}

/// parity: XFER-002
#[test]
fn a_server_that_keeps_both_names_gets_them_unchanged() {
    for case in cases(Kind::LinuxServer) {
        let paths = [TWINS[0], TWINS[1], "Docs/a", "docs/a", "docs/A"];
        let mut setup = case.setup(none());
        let mut items = setup.selected(&TWINS);
        items.push(setup.notes(&paths));

        let result = setup.run(&items, case.request(ConflictPolicy::Skip));

        let below = paths.map(|path| (format!("notes/{path}"), path));
        let mut all: Vec<(&str, &str)> = below.iter().map(|(path, text)| (path.as_str(), *text)).collect();
        all.extend(TWINS.map(|name| (name, name)));
        assert_eq!(setup.arrived(), expected(&all), "{case:?}: {result:?}");
        assert!(
            result.numbered.is_empty() && result.errors.is_empty(),
            "{result:?}"
        );
    }
}

/// The requests of a folder without twins are those of its staging and its
/// folders; a phone is never asked for a folder it would refuse.
///
/// parity: XFER-002
#[test]
fn names_that_meet_no_other_cost_no_request() {
    for kind in KINDS {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let mut items = setup.selected(&["a", "b", "ab"]);
            items.push(setup.notes(&["a", "b", "sub/a", "sub/B"]));
            let staged = items.len();
            // Spelled alike, it is found by its name.
            items.push(setup.fixture.source_folder.join("other/a"));
            create(&setup.fixture.source_folder, "other/a");
            let result = setup.run(&items, case.request(ConflictPolicy::Skip));
            assert_eq!(result.skipped.len(), 1, "{case:?}: {result:?}");

            let folders = setup.destination.requests("create_directory");
            let private = folders.iter().filter(|path| {
                let name = path.file_name().unwrap().to_string_lossy();
                is_own_staging_name(&name)
            });
            // A phone builds the folder beside its name and has no other.
            let staged = if kind == Kind::Phone { 1 } else { staged };
            assert_eq!(private.count(), staged, "{case:?}: {folders:?}");
        }
    }
}

/// A twin that is left out leaves its name to the other.
///
/// parity: XFER-002, OPS-047
#[test]
fn a_twin_left_out_leaves_its_name_to_the_other() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let [first, later] = case.in_order(TWINS);
            for (failing, other) in [(first, later), (later, first)] {
                let refuses = move |request: &'static str, path: &Path| {
                    let name = path.file_name().unwrap();
                    let is_failing =
                        request == "copy_file" && (name == failing || name == second(failing).as_str());
                    is_failing.then(|| TransferError::NoSpace("No space left on device".into()))
                };
                let mut setup = case.setup(Box::new(refuses));
                setup.engine = setup.engine.with_failure_question(|_| FailureAnswer::Skip);
                let notes = setup.notes(&TWINS);

                let result = setup.run(std::slice::from_ref(&notes), case.request(ConflictPolicy::Skip));

                let arrived = [(format!("notes/{other}"), other.to_owned())];
                assert_eq!(setup.arrived(), arrived, "{case:?}: {result:?}");
                assert!(result.numbered.is_empty(), "{case:?}: {result:?}");
                assert_eq!(read(&notes.join(failing)), failing, "{case:?}");
            }
        }
    }
}

/// Replace numbers nothing: the folder is not copied, and stays.
///
/// parity: XFER-002, XFER-009
#[test]
fn a_replacing_folder_with_twins_changes_nothing() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let notes = setup.notes(&TWINS);
            create(&setup.fixture.destination_folder, "notes/old");

            let result = setup.run(
                std::slice::from_ref(&notes),
                case.request(ConflictPolicy::Replace),
            );

            assert_eq!(
                setup.arrived(),
                expected(&[("notes/old", "notes/old")]),
                "{case:?}"
            );
            assert_eq!(result.errors.len(), 1, "{case:?}: {result:?}");
            assert_eq!(files_in(&notes), expected(&TWINS.map(|name| (name, name))));
        }
    }
}

/// Two selected twins: with Skip the second stays where it is, with Keep
/// both it arrives as a copy, and with Replace it fails.
///
/// parity: XFER-002, XFER-006, XFER-008, XFER-009
#[test]
fn a_selected_twin_never_replaces_the_one_before_it() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            for policy in [
                ConflictPolicy::Skip,
                ConflictPolicy::KeepBoth,
                ConflictPolicy::Replace,
            ] {
                for twins in [TWINS, ["Docs/a", "docs/a"]] {
                    let mut setup = case.setup(none());
                    let mut items = setup.selected(&twins);
                    // A third one, which meets the copy of the second.
                    let third = if twins == TWINS { "Readme.txt" } else { "DOCS/a" };
                    items.extend(setup.selected(&[third]));

                    let result = setup.run(&items, case.request(policy));

                    let mut contents: Vec<_> = setup.arrived().into_iter().map(|(_, text)| text).collect();
                    contents.sort();
                    let context = format!("{case:?}, {policy:?}: {result:?}");
                    if policy == ConflictPolicy::KeepBoth {
                        let mut all = [twins[0], twins[1], third].map(String::from);
                        all.sort();
                        assert_eq!(contents, all, "{context}");
                        assert_eq!(result.done.len(), 3, "{context}");
                        continue;
                    }
                    assert_eq!(contents, [twins[0]], "{context}");
                    let is_skip = policy == ConflictPolicy::Skip;
                    assert_eq!(result.skipped.len(), if is_skip { 2 } else { 0 }, "{context}");
                    assert_eq!(result.errors.len(), if is_skip { 0 } else { 2 }, "{context}");
                    assert!(items[1].exists() && items[2].exists(), "{context}");
                }
            }
        }
    }
}

/// A server can list the first item in another spelling than it was given:
/// that of the file it replaced, or in capitals. It is there all the same.
///
/// parity: XFER-002, XFER-006, XFER-009
#[test]
fn an_item_listed_in_another_spelling_is_not_replaced() {
    let servers = [Kind::Server, Kind::ShoutingServer, Kind::AgreeingServer];
    for kind in servers {
        for case in cases(kind) {
            for (paths, old, policy) in [
                (
                    ["a/README.txt", "b/readme.txt"],
                    Some("readme.txt"),
                    ConflictPolicy::Replace,
                ),
                (
                    ["a/README.txt", "b/README.txt"],
                    Some("readme.txt"),
                    ConflictPolicy::Replace,
                ),
                (["a/README.txt", "b/readme.txt"], None, ConflictPolicy::Replace),
                (["a/README.txt", "b/readme.txt"], None, ConflictPolicy::Skip),
                (["a/readme.txt", "b/readme.txt"], None, ConflictPolicy::Skip),
            ] {
                if kind == Kind::ShoutingServer && old.is_some() {
                    // Nothing is replaced where an upload is not found.
                    continue;
                }
                let mut setup = case.setup(none());
                if let Some(old) = old {
                    create(&setup.fixture.destination_folder, old);
                }
                let items = paths.map(|path| {
                    create(&setup.fixture.source_folder, path);
                    setup.fixture.source_folder.join(path)
                });

                let result = setup.run(&items, case.request(policy));

                let context = format!("{case:?}, {paths:?}, {old:?}, {policy:?}: {result:?}");
                let contents: Vec<_> = setup.arrived().into_iter().map(|(_, text)| text).collect();
                assert_eq!(contents, [paths[0]], "{context}");
                assert_eq!(read(&items[1]), paths[1], "{context}");
                let refused = (result.skipped.len(), result.errors.len());
                let is_skip = policy == ConflictPolicy::Skip;
                assert_eq!(refused, if is_skip { (1, 0) } else { (0, 1) }, "{context}");
            }
        }
    }
}

/// One found by exactly its name is a name conflict like any other, and is
/// not replaced either.
///
/// parity: XFER-009
#[test]
fn an_item_of_the_same_name_that_just_arrived_is_not_replaced() {
    for kind in ALL_KINDS {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let items = ["a/x", "b/x"].map(|path| {
                create(&setup.fixture.source_folder, path);
                setup.fixture.source_folder.join(path)
            });
            let result = setup.run(&items, case.request(ConflictPolicy::Replace));
            let contents: Vec<_> = setup.arrived().into_iter().map(|(_, text)| text).collect();
            assert_eq!(contents, ["a/x"], "{case:?}: {result:?}");
            assert_eq!(result.errors.len(), 1, "{case:?}: {result:?}");
            assert_eq!(read(&items[1]), "b/x", "{case:?}");
        }
    }
}

/// A folder that arrived is on record with everything in it: one merged
/// into it later replaces nothing there.
///
/// parity: XFER-002, XFER-009
#[test]
fn a_folder_merged_into_one_that_arrived_replaces_nothing_in_it() {
    for kind in ALL_KINDS {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let paths = [
                "a/notes/README",
                "a/notes/sub/P",
                "b/notes/readme",
                "b/notes/sub/p",
            ];
            for path in paths {
                create(&setup.fixture.source_folder, path);
            }
            let items = ["a/notes", "b/notes"].map(|folder| setup.fixture.source_folder.join(folder));

            let result = setup.run(&items, case.request(ConflictPolicy::Replace));

            let context = format!("{case:?}: {result:?}");
            let mut contents: Vec<_> = setup.arrived().into_iter().map(|(_, text)| text).collect();
            contents.sort();
            let both_kept = kind == Kind::LinuxServer;
            assert_eq!(
                contents,
                if both_kept { &paths[..] } else { &paths[..2] },
                "{context}"
            );
            assert_eq!(result.errors.len(), usize::from(!both_kept), "{context}");
            for path in &paths[2..] {
                let is_there = setup.fixture.source_folder.join(path).exists();
                assert_eq!(is_there, !both_kept || !case.moves, "{context}");
            }
        }
    }
}

/// The server moves the first item, but its answer gets lost, or the app is
/// killed before it comes: the second item does not replace it.
///
/// parity: XFER-002, XFER-009, OPS-038
#[test]
fn a_twin_never_replaces_one_whose_move_nobody_confirmed() {
    let policies = [
        ConflictPolicy::Skip,
        ConflictPolicy::KeepBoth,
        ConflictPolicy::Replace,
    ];
    for kind in [Kind::Server, Kind::AgreeingServer, Kind::Phone] {
        for case in cases(kind).into_iter().filter(|case| case.moves) {
            for (policy, is_killed) in policies
                .into_iter()
                .flat_map(|policy| [(policy, false), (policy, true)])
            {
                let is_first = AtomicBool::new(true);
                let mut setup = case.setup(Box::new(move |request, path| {
                    let is_it = request == "move_native" && is_first.swap(false, Ordering::SeqCst);
                    is_it.then(|| {
                        std::fs::rename(path.with_file_name("one").join("README"), path).unwrap();
                        assert!(!is_killed, "killed");
                        TransferError::failed("Connection reset by peer")
                    })
                }));
                // A move within the server is one rename.
                let there = setup.fixture.destination_folder.clone();
                let items = ["one/README", "two/readme"].map(|path| {
                    create(&there, path);
                    there.join(path)
                });
                let journals = Journals::new(&mut setup, case, &items);
                let run = |setup: &mut Setup, items: &[&Path]| {
                    setup.fixture.run(&mut setup.engine, items, case.request(policy))
                };

                let ran = catch_unwind(AssertUnwindSafe(|| run(&mut setup, &[&items[0], &items[1]])));
                assert_eq!(ran.is_err(), is_killed);
                let _resumed;
                let results = if let Ok(result) = ran {
                    vec![result]
                } else {
                    _resumed = journals.resume(&mut setup, case, &items[1..]);
                    vec![run(&mut setup, &[&items[1]])]
                };

                let context = format!("{case:?}, {policy:?}, killed {is_killed}: {results:?}");
                assert_eq!(read(&there.join("README")), "one/README", "{context}");
                let contents: Vec<_> = setup.arrived().into_iter().map(|(_, text)| text).collect();
                assert!(contents.contains(&"two/readme".into()), "{context}: {contents:?}");
            }
        }
    }
}

/// Many items of one name find it taken by its spelling: the folder is not
/// listed again for that, where the name is skipped or numbered.
///
/// parity: XFER-002
#[test]
fn many_items_of_one_name_list_the_folder_once() {
    for policy in [ConflictPolicy::Skip, ConflictPolicy::KeepBoth] {
        for case in cases(Kind::Server) {
            let mut setup = case.setup(none());
            let items: Vec<PathBuf> = (0..9)
                .map(|number| {
                    let path = format!("{number}/cover.jpg");
                    create(&setup.fixture.source_folder, &path);
                    setup.fixture.source_folder.join(path)
                })
                .collect();

            let result = setup.run(&items, case.request(policy));

            let skips = policy == ConflictPolicy::Skip;
            assert_eq!(setup.arrived().len(), if skips { 1 } else { 9 }, "{result:?}");
            let listed = setup.destination.requests("children");
            let folder = &setup.fixture.destination_folder;
            let count = listed.iter().filter(|path| *path == folder).count();
            assert_eq!(count, 1, "{case:?}, {policy:?}: {listed:?}");
        }
    }
}

/// Whatever was there, however many come, and whether the app is killed after
/// one of them or while a server is asked: every selected item is at the
/// destination or still where it was, and what was there goes only when it
/// is to be replaced.
///
/// parity: XFER-002, XFER-009, OPS-038
#[test]
fn no_selected_item_is_ever_lost() {
    let selections: [&[&str]; 6] = [
        &["one/README", "two/readme"],
        &["one/readme", "two/README"],
        &["one/readme", "two/Readme"],
        &["one/readme", "two/readme"],
        &["one/Readme", "two/readme", "three/README"],
        &["one/notes/readme", "two/notes/Readme"],
    ];
    let policies = [
        ConflictPolicy::Skip,
        ConflictPolicy::KeepBoth,
        ConflictPolicy::Replace,
    ];
    let kills = [None, Some(Kill::AfterTheFirst), Some(Kill::WhileAsked)];
    let killed = Arc::new(AtomicUsize::new(0));
    let cases = ALL_KINDS.into_iter().flat_map(cases);
    for case in cases.filter(|case| case.workers == 1) {
        for paths in selections {
            for (old, policy, kill) in policies.into_iter().flat_map(|policy| {
                let killed = kills.map(|kill| ("README", policy, kill));
                killed.into_iter().chain([("readme", policy, None)])
            }) {
                let is_armed = AtomicBool::new(kill == Some(Kill::WhileAsked));
                let count = Arc::clone(&killed);
                let mut setup = case.setup(Box::new(move |request, path| {
                    if request == "children" && is_private(path) && is_armed.swap(false, Ordering::SeqCst) {
                        count.fetch_add(1, Ordering::SeqCst);
                        panic!("killed");
                    }
                    None
                }));
                let is_folder = paths[0].matches('/').count() == 2;
                let old = if is_folder { "notes/README" } else { old };
                create(&setup.fixture.destination_folder, old);
                let items: Vec<PathBuf> = paths
                    .iter()
                    .map(|path| {
                        create(&setup.fixture.source_folder, path);
                        let item = setup.fixture.source_folder.join(path);
                        if is_folder {
                            item.parent().unwrap().to_path_buf()
                        } else {
                            item
                        }
                    })
                    .collect();
                let journals = Journals::new(&mut setup, case, &items);
                let uris: Vec<&Path> = items.iter().map(PathBuf::as_path).collect();
                let request = case.request(policy);
                let mut results = Vec::new();
                let first = if kill == Some(Kill::AfterTheFirst) {
                    1
                } else {
                    uris.len()
                };
                let mut done = 0;
                let _resumed;
                let ran = catch_unwind(AssertUnwindSafe(|| {
                    setup.fixture.run(&mut setup.engine, &uris[..first], request)
                }));
                if let Ok(result) = ran {
                    results.push(result);
                    done = first;
                }
                if done < uris.len() {
                    let left: Vec<PathBuf> = items[done..]
                        .iter()
                        .filter(|item| item.exists())
                        .cloned()
                        .collect();
                    _resumed = journals.resume(&mut setup, case, &left);
                    let left: Vec<&Path> = left.iter().map(PathBuf::as_path).collect();
                    results.push(setup.fixture.run(&mut setup.engine, &left, request));
                }

                let arrived = setup.arrived();
                let is_old_there = arrived.iter().any(|(_, text)| text == old);
                assert!(
                    is_old_there || policy == ConflictPolicy::Replace,
                    "{old} is lost to {paths:?}: {case:?}, {policy:?}, {kill:?}: {arrived:?}, {results:?}"
                );
                for path in paths {
                    let is_there = arrived.iter().any(|(_, text)| text == path);
                    assert!(
                        is_there || setup.fixture.source_folder.join(path).exists(),
                        "{path} of {paths:?} is lost: {case:?}, {policy:?}, {kill:?}: {arrived:?}, {results:?}"
                    );
                }
            }
        }
    }
    assert!(killed.load(Ordering::SeqCst) > 100, "{killed:?}");
}

/// When the app is killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kill {
    AfterTheFirst,
    /// As the private folder is listed that a server is asked with.
    WhileAsked,
}

/// Whether `path` is a private folder of this app.
fn is_private(path: &Path) -> bool {
    is_own_staging_name(&path.file_name().unwrap_or_default().to_string_lossy())
}

/// Neither a server that stores capitals nor one that says yes to every
/// folder keeps both names, so both items get their own.
///
/// parity: XFER-002, XFER-008
#[test]
fn both_twins_arrive_at_a_server_with_answers_of_its_own() {
    for kind in [Kind::ShoutingServer, Kind::AgreeingServer] {
        for case in cases(kind) {
            let mut setup = case.setup(none());
            let mut items = setup.selected(&TWINS);
            items.push(setup.notes(&["Docs/a", "docs/a", "Plan", "plan"]));

            let result = setup.run(&items, case.request(ConflictPolicy::KeepBoth));

            let mut contents: Vec<_> = setup.arrived().into_iter().map(|(_, text)| text).collect();
            contents.sort();
            let mut all = [TWINS[0], TWINS[1], "Docs/a", "docs/a", "Plan", "plan"];
            all.sort_unstable();
            assert_eq!(contents, all, "{case:?}: {result:?}");
            assert!(result.errors.is_empty(), "{case:?}: {result:?}");
        }
    }
}

/// An item that failed takes no name from itself when it is tried again.
///
/// parity: XFER-002, OPS-047
#[test]
fn an_item_tried_again_meets_no_name_of_its_own() {
    for kind in [Kind::Server, Kind::ShoutingServer, Kind::Phone] {
        for case in cases(kind) {
            let calls = AtomicUsize::new(0);
            let mut is_first = true;
            let mut setup = case.setup(Box::new(move |request, _| {
                let is_first = request == "copy_file" && calls.fetch_add(1, Ordering::SeqCst) == 0;
                is_first.then(|| TransferError::failed("Connection timed out"))
            }));
            setup.engine = setup.engine.with_failure_question(move |_| {
                if std::mem::replace(&mut is_first, false) {
                    FailureAnswer::Retry
                } else {
                    FailureAnswer::Skip
                }
            });
            if kind != Kind::ShoutingServer {
                create(&setup.fixture.destination_folder, "readme.txt");
            }
            let items = setup.selected(&["README.txt"]);

            let result = setup.run(&items, case.request(ConflictPolicy::Replace));

            assert!(result.errors.is_empty(), "{case:?}: {result:?}");
            assert_eq!(result.done.len(), 1, "{case:?}: {result:?}");
        }
    }
}

/// The items of an earlier run count too, also of one that was killed. One
/// that failed does not.
///
/// parity: XFER-002, XFER-009, OPS-038
#[test]
fn an_item_of_an_earlier_run_is_not_replaced_and_a_failed_one_not_missed() {
    for kind in [Kind::Server, Kind::Phone] {
        for case in cases(kind) {
            for is_killed in [false, true] {
                let mut setup = case.setup(none());
                let items = setup.selected(&TWINS);
                let journals = is_killed.then(|| Journals::new(&mut setup, case, &items));
                setup.run(&items[..1], case.request(ConflictPolicy::Skip));
                let _resumed = journals.map(|journals| journals.resume(&mut setup, case, &items[1..]));
                let result = setup.run(&items[1..], case.request(ConflictPolicy::Replace));
                assert_eq!(setup.arrived(), expected(&[(TWINS[0], TWINS[0])]), "{case:?}");
                assert_eq!(result.errors.len(), 1, "{case:?}: {result:?}");
                assert_eq!(read(&items[1]), TWINS[1], "{case:?}");
            }

            let refuses = |request: &'static str, path: &Path| {
                (request == "copy_file" && !path.ends_with(TWINS[1])).then_some(())?;
                Some(TransferError::NoSpace("No space left on device".into()))
            };
            let calls = AtomicUsize::new(0);
            let mut setup = case.setup(Box::new(move |request, path| {
                let is_first = request == "copy_file" && calls.fetch_add(1, Ordering::SeqCst) == 0;
                refuses(request, path).filter(|_| is_first)
            }));
            let items = setup.selected(&TWINS);
            let result = setup.run(&items, case.request(ConflictPolicy::Skip));
            assert_eq!(setup.arrived(), expected(&[(TWINS[1], TWINS[1])]), "{result:?}");
        }
    }
}

/// A connection that drops when the first twin is looked up, or the folder
/// is listed, does not make its name free.
///
/// parity: XFER-002, XFER-022
#[test]
fn no_answer_about_the_first_twin_does_not_free_its_name() {
    for kind in [Kind::Server, Kind::Phone] {
        for (case, asks) in cases(kind)
            .into_iter()
            .flat_map(|case| [(case, false), (case, true)])
        {
            let is_down = Arc::new(AtomicBool::new(false));
            let drops = Arc::clone(&is_down);
            let mut setup = case.setup(Box::new(move |request, path| {
                let is_it = if asks {
                    matches!(request, "info" | "exists") && path.ends_with("destination/README.txt")
                } else {
                    request == "children" && path.ends_with("destination")
                };
                (is_it && drops.load(Ordering::SeqCst)).then(|| TransferError::failed("Connection timed out"))
            }));
            let items = setup.selected(&TWINS);
            setup.run(&items[..1], case.request(ConflictPolicy::Skip));
            is_down.store(true, Ordering::SeqCst);

            let result = setup.run(&items[1..], case.request(ConflictPolicy::Skip));

            assert_eq!(
                setup.arrived(),
                expected(&[(TWINS[0], TWINS[0])]),
                "{case:?}: {result:?}"
            );
            assert_eq!(read(&items[1]), TWINS[1], "{case:?}");
        }
    }
}

/// Whatever goes wrong while a server is asked, and whether the user
/// cancels then, the originals stay, and nothing is left behind.
///
/// parity: XFER-002, XFER-003, OPS-047
#[test]
fn trouble_while_a_server_is_asked_loses_nothing() {
    /// Whether `path` is of a private folder inside staging.
    fn is_question(path: &Path) -> bool {
        let is_private = |part: &&Path| {
            let name = part.file_name().unwrap_or_default().to_string_lossy();
            is_own_staging_name(&name)
        };
        path.ancestors().filter(is_private).count() == 2
    }
    let servers = [Kind::Server, Kind::AgreeingServer];
    for case in servers.into_iter().flat_map(cases) {
        for (request, at) in [
            ("create_directory", 0),
            ("create_directory", 1),
            ("create_directory", 2),
            ("children", 0),
            ("delete", 0),
            ("delete", 1),
        ] {
            for answer in [FailureAnswer::Skip, FailureAnswer::Retry, FailureAnswer::Cancel] {
                let seen = AtomicUsize::new(0);
                let cancel = Cancellation::new();
                let from = cancel.clone();
                let mut setup = case.setup(Box::new(move |asked, path| {
                    let is_it =
                        asked == request && is_question(path) && seen.fetch_add(1, Ordering::SeqCst) == at;
                    if is_it && answer == FailureAnswer::Cancel {
                        from.cancel();
                        return Some(TransferError::Cancelled);
                    }
                    is_it.then(|| TransferError::failed("Connection timed out"))
                }));
                setup.fixture.cancel = cancel;
                setup.engine = setup.engine.with_failure_question(move |_| answer);
                let notes = setup.notes(&TWINS);

                let result = setup.run(std::slice::from_ref(&notes), case.request(ConflictPolicy::Skip));

                let context = format!("{case:?}, {request} {at}, {answer:?}: {result:?}");
                // The private folder went with the staging it was in.
                assert!(!result.errors.concat().contains(".winspace"), "{context}");
                let arrived = setup.arrived();
                let arrived_whole = arrived.len() == 2 && arrived.iter().any(|(_, text)| text == TWINS[0]);
                assert!(arrived.is_empty() || arrived_whole, "{context}: {arrived:?}");
                if answer == FailureAnswer::Retry {
                    assert!(arrived_whole, "{context}");
                } else if answer == FailureAnswer::Cancel {
                    assert!(arrived.is_empty() && result.cancelled, "{context}");
                }
                if arrived.is_empty() || !case.moves {
                    assert_eq!(
                        files_in(&notes),
                        expected(&TWINS.map(|name| (name, name))),
                        "{context}"
                    );
                }
            }
        }
    }
}

/// parity: XFER-002, XFER-013
#[test]
fn a_cancellation_while_a_selected_twin_is_asked_about_is_no_answer() {
    for case in cases(Kind::LinuxServer) {
        let cancel = Cancellation::new();
        let from = cancel.clone();
        let mut setup = case.setup(Box::new(move |request, path| {
            let is_it = request == "create_directory" && path.ends_with(TWINS[1]);
            is_it.then(|| {
                from.cancel();
                TransferError::Cancelled
            })
        }));
        setup.fixture.cancel = cancel;
        let items = setup.selected(&TWINS);

        let result = setup.run(&items, case.request(ConflictPolicy::Skip));

        assert!(
            result.cancelled && result.skipped.is_empty(),
            "{case:?}: {result:?}"
        );
        assert_eq!(setup.arrived(), expected(&[(TWINS[0], TWINS[0])]), "{case:?}");
        assert_eq!(read(&items[1]), TWINS[1], "{case:?}");
    }
}

/// A private folder left in the user's own folder is named (XFER-003), also
/// when the user cancels meanwhile, and the item stays where it is.
///
/// parity: XFER-002, XFER-003
#[test]
fn a_question_that_leaves_its_folder_behind_says_where() {
    let case = Case {
        kind: Kind::LinuxServer,
        workers: 1,
        moves: true,
        lower_first: false,
    };
    for cancels in [false, true] {
        let cancel = Cancellation::new();
        let from = cancel.clone();
        let mut setup = case.setup(Box::new(move |request, path| {
            let is_it = request == "delete" && path.ends_with(TWINS[1]);
            is_it.then(|| {
                if cancels {
                    from.cancel();
                }
                TransferError::PermissionDenied("Permission denied".into())
            })
        }));
        setup.fixture.cancel = cancel;
        let items = setup.selected(&TWINS);
        let paths: Vec<&Path> = items.iter().map(PathBuf::as_path).collect();
        let result = setup
            .fixture
            .run(&mut setup.engine, &paths, Request::Move(ConflictPolicy::Skip));

        let left = setup.fixture.leftovers();
        assert_eq!(left.len(), 1, "{result:?}");
        assert!(
            result.errors[0].contains(&left[0]) && result.errors[0].contains("Inspect it"),
            "{result:?}"
        );
        assert_eq!(result.cancelled, cancels, "{result:?}");
        assert_eq!(read(&items[1]), TWINS[1]);
    }
}
