// SPDX-License-Identifier: AGPL-3.0-only
//! A transfer resumed after a crash and what arrived before the crash:
//! Replace does not take it away, and an item that meets it gets a number
//! (OPS-038, XFER-002, XFER-009).

#[path = "ops_support/folders.rs"]
mod folders;
mod ops_support;
#[path = "ops_support/private_trash.rs"]
mod private_trash;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ox_core::ops::{
    items_to_resume, run_resolved_transfer, scan_name_conflicts, scan_resumed_conflicts, ConflictScan,
    FailureAsker, OperationContext, ReplacedFiles, Resolution, TransferOutcome,
};
use ox_core::transfer::{
    Cancellation, FailedItem, FailureAnswer, JournalFolder, JournalRun, TransferMode, UnfinishedTransfer,
};

use folders::Folders;
use ops_support::{block_on, file_uri};
use private_trash::require_private_trash;

const REFUSED: &str = "plan.txt: An item named “plan.txt” already exists. Nothing was overwritten.";

fn write(path: &Path, contents: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

/// Whether a file with `contents` is in the private Recycle Bin.
fn is_recycled(contents: &[u8]) -> bool {
    let data = std::env::var_os("XDG_DATA_HOME").expect("a private data folder");
    let files = fs::read_dir(Path::new(&data).join("Trash/files"))
        .into_iter()
        .flatten()
        .flatten();
    files
        .map(|file| fs::read(file.path()))
        .any(|read| read.is_ok_and(|read| read == contents))
}

/// Where the journals of a run, and what a crash left of them, are.
struct Journals {
    folder: tempfile::TempDir,
}

impl Journals {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self { folder }
    }

    fn running(&self) -> PathBuf {
        self.folder.path().join("running")
    }

    fn crashed(&self) -> PathBuf {
        self.folder.path().join("crashed")
    }

    fn start(&self, mode: TransferMode, uris: &[String], destination: &Path) -> JournalRun {
        let folder = JournalFolder::new(self.running());
        folder
            .start(mode, &file_uri(destination), uris)
            .expect("a journal")
    }

    /// What the disk holds once the app stops now: the journal's files as
    /// they are, without the lock of a run.
    fn crash(running: &Path, crashed: &Path) {
        fs::create_dir_all(crashed).unwrap();
        for file in fs::read_dir(running).unwrap().flatten() {
            fs::copy(file.path(), crashed.join(file.file_name())).unwrap();
        }
    }
}

/// Runs `uris` into `destination`, every conflict answered Replace.
fn replace_all(
    mode: TransferMode,
    uris: &[String],
    destination: &Path,
    context: &OperationContext,
) -> TransferOutcome {
    let scan = block_on(scan_name_conflicts(
        mode,
        uris,
        &file_uri(destination),
        &Cancellation::new(),
    ))
    .expect("a plan");
    let answers = vec![Resolution::Replace; scan.conflicts.len()];
    block_on(run_resolved_transfer(&scan, &answers, context, |_| {})).expect("a transfer")
}

/// Runs the items `names` of `folders`, which stops at the question about
/// the second one as the app is killed there; then resumes what is left,
/// after `meanwhile` changed the journal's files, and answers Replace again.
fn killed_and_resumed(
    folders: &Folders,
    mode: TransferMode,
    names: &[&str],
    replaced_files: ReplacedFiles,
    meanwhile: impl FnOnce(&Path),
) -> TransferOutcome {
    let (src, dst) = (folders.source(), folders.destination());
    let journals = Journals::new();
    let uris: Vec<String> = names.iter().map(|name| file_uri(&src.join(name))).collect();
    let run = journals.start(mode, &uris, &dst);
    let (running, crashed) = (journals.running(), journals.crashed());
    let context = OperationContext {
        replaced_files,
        journal: Some(run.journal()),
        item_failure: Some(FailureAsker::new(move |_: &FailedItem| {
            Journals::crash(&running, &crashed);
            FailureAnswer::Cancel
        })),
        ..OperationContext::default()
    };
    let stopped = replace_all(mode, &uris, &dst, &context);
    assert!(stopped.result.cancelled, "{:?}", stopped.result);
    meanwhile(&journals.crashed());

    let folder = JournalFolder::new(journals.crashed()).saving_every(Duration::ZERO);
    let transfer = folder.collect().pop().expect("the journal of the stopped run");
    let remaining = block_on(items_to_resume(transfer.mode(), transfer.remaining())).unwrap();
    let resume = transfer.resume_point();
    let run = transfer.resume(&remaining);
    let context = OperationContext {
        replaced_files,
        journal: Some(run.journal()),
        resume,
        ..OperationContext::default()
    };
    replace_all(mode, &remaining, &dst, &context)
}

/// Two items of one name, and two folders that hold one and merge: the
/// app is killed at the question about the second. The resumed run asks
/// about it again, and Replace refuses again, as the first item is what the
/// run itself put there. Both are kept.
///
/// parity: OPS-038, XFER-009
#[test]
fn a_resumed_transfer_never_replaces_what_arrived_before_the_crash() {
    require_private_trash();
    for mode in [TransferMode::Move, TransferMode::Copy] {
        for replaced_files in [ReplacedFiles::Overwrite, ReplacedFiles::RecycleBin] {
            for (names, file) in [
                (["one/plan.txt", "two/plan.txt"], "plan.txt"),
                (["one/Docs", "two/Docs"], "Docs/plan.txt"),
            ] {
                let folders = Folders::new();
                let (src, dst) = (folders.source(), folders.destination());
                write(&src.join("one").join(file), b"one");
                write(&src.join("two").join(file), b"two");
                write(&dst.join(file), b"old");

                let outcome = killed_and_resumed(&folders, mode, &names, replaced_files, |_| {});

                let case = format!("{mode:?} {replaced_files:?} {file}: {:?}", outcome.result);
                assert_eq!(outcome.result.errors, [REFUSED], "{case}");
                assert_eq!(fs::read(dst.join(file)).unwrap(), b"one", "{case}");
                assert_eq!(fs::read(src.join("two").join(file)).unwrap(), b"two", "{case}");
            }
        }
    }
}

/// A copy the crash cut short copies its item again: Replace then replaces
/// that item's own earlier copy, inside a merged folder too.
///
/// parity: OPS-038, XFER-009
#[test]
fn a_resumed_copy_replaces_its_own_earlier_copy() {
    require_private_trash();
    let folders = Folders::new();
    let (src, dst) = (folders.source(), folders.destination());
    for name in ["Docs/a.txt", "Docs/b.txt"] {
        write(&src.join(name), b"new");
        write(&dst.join(name), b"old");
    }
    // The second one cannot be replaced until the crash.
    let clash = dst.join("Docs/b.txt");
    fs::remove_file(&clash).unwrap();
    fs::create_dir(&clash).unwrap();

    let outcome = killed_and_resumed(
        &folders,
        TransferMode::Copy,
        &["Docs"],
        ReplacedFiles::Overwrite,
        |_| fs::remove_dir(&clash).unwrap(),
    );

    assert!(outcome.result.errors.is_empty(), "{:?}", outcome.result);
    assert_eq!(fs::read(dst.join("Docs/a.txt")).unwrap(), b"new");
    assert_eq!(fs::read(dst.join("Docs/b.txt")).unwrap(), b"new");
}

/// The record of what arrived may miss the last item, as when the app is
/// killed before it is written or the power is cut; another is damaged or
/// cannot be opened, and a journal of an earlier version has none. As some
/// of that goes unnoticed, any file that Replace takes away in a resumed
/// transfer goes to the Recycle Bin, whatever the setting says.
///
/// parity: OPS-038, XFER-009
#[test]
fn a_resumed_transfer_deletes_no_replaced_file_for_good() {
    require_private_trash();
    for left in [None, Some(""), Some("not a line\n"), Some("\0\0\0")] {
        let folders = Folders::new();
        let (src, dst) = (folders.source(), folders.destination());
        let first = format!("one, left {left:?}").into_bytes();
        write(&src.join("one/plan.txt"), &first);
        write(&src.join("two/plan.txt"), b"two");
        write(&dst.join("plan.txt"), b"old");

        let outcome = killed_and_resumed(
            &folders,
            TransferMode::Move,
            &["one/plan.txt", "two/plan.txt"],
            ReplacedFiles::Overwrite,
            |journals| {
                let record = record_in(journals);
                assert!(!fs::read(&record).unwrap().is_empty());
                if let Some(left) = left {
                    fs::write(record, left).unwrap();
                } else {
                    fs::remove_file(&record).unwrap();
                    fs::create_dir(&record).unwrap();
                }
            },
        );

        assert!(outcome.result.errors.is_empty(), "{:?}", outcome.result);
        assert_eq!(fs::read(dst.join("plan.txt")).unwrap(), b"two");
        assert!(is_recycled(&first), "left {left:?}");
    }
}

/// The run of the items `names` of `folders`, stopped as the app is killed
/// after the first `arrived` of them, every conflict answered Replace.
fn stopped_after(
    folders: &Folders,
    mode: TransferMode,
    names: &[&str],
    arrived: usize,
) -> UnfinishedTransfer {
    let (src, dst) = (folders.source(), folders.destination());
    let journals = Journals::new();
    let uris: Vec<String> = names.iter().map(|name| file_uri(&src.join(name))).collect();
    let run = journals.start(mode, &uris, &dst);
    let context = OperationContext {
        replaced_files: ReplacedFiles::Overwrite,
        journal: Some(run.journal()),
        ..OperationContext::default()
    };
    if arrived > 0 {
        let (into, cancel) = (file_uri(&dst), Cancellation::new());
        let scan = block_on(scan_name_conflicts(mode, &uris[..arrived], &into, &cancel));
        let scan = scan.expect("a plan");
        let answers = vec![Resolution::Replace; scan.conflicts.len()];
        let outcome = block_on(run_resolved_transfer(&scan, &answers, &context, |_| {}));
        assert!(outcome.expect("a transfer").result.errors.is_empty());
    }
    let crashed = src.join("crashed");
    Journals::crash(&journals.running(), &crashed);
    JournalFolder::new(crashed).collect().pop().expect("the journal")
}

/// Goes on with `transfer` and `items`: the plan, and what became of it
/// once every conflict got `answer`.
fn resume(
    transfer: UnfinishedTransfer,
    items: &[String],
    answer: Resolution,
) -> (ConflictScan, TransferOutcome) {
    let (mode, destination) = (transfer.mode(), transfer.destination().to_owned());
    let run = transfer.resume(items);
    let context = OperationContext {
        journal: Some(run.journal()),
        ..OperationContext::default()
    };
    let scan = block_on(scan_resumed_conflicts(
        mode,
        items,
        &destination,
        &run.journal(),
        &Cancellation::new(),
    ))
    .expect("a plan");
    let answers = vec![answer; scan.conflicts.len()];
    let outcome = block_on(run_resolved_transfer(&scan, &answers, &context, |_| {}));
    (scan, outcome.expect("a transfer"))
}

/// The items of one name go on as they would have without the crash: the
/// second gets a number, and is not asked about, and a second folder is not
/// merged into the first. Two folders that merge into one that was there
/// before number what they hold. A file that was there is still asked about.
///
/// parity: OPS-038, XFER-002, OPS-026
#[test]
fn a_resumed_transfer_numbers_what_meets_an_item_it_brought() {
    for mode in [TransferMode::Move, TransferMode::Copy] {
        for (names, file, before, numbered) in [
            (["one/plan.txt", "two/plan.txt"], "", None, "plan (2).txt"),
            (["one/Docs", "two/Docs"], "plan.txt", None, "Docs (2)/plan.txt"),
            (
                ["one/Docs", "two/Docs"],
                "plan.txt",
                Some("Docs/old.txt"),
                "Docs/plan (2).txt",
            ),
            (
                ["one/Docs", "two/Docs"],
                "sub/plan.txt",
                Some("Docs/old.txt"),
                "Docs/sub (2)/plan.txt",
            ),
        ] {
            let folders = Folders::new();
            let (src, dst) = (folders.source(), folders.destination());
            let [first, second] = names.map(|name| {
                let path = if file.is_empty() {
                    src.join(name)
                } else {
                    src.join(name).join(file)
                };
                write(&path, name.as_bytes());
                path
            });
            if let Some(before) = before {
                write(&dst.join(before), b"old");
            }
            write(&dst.join("notes.txt"), b"old");
            write(&src.join("notes.txt"), b"new");

            let items = [names[0], names[1], "notes.txt"];
            let transfer = stopped_after(&folders, mode, &items, 1);
            let remaining: Vec<String> = items[1..].iter().map(|name| file_uri(&src.join(name))).collect();
            assert_eq!(first.exists(), mode == TransferMode::Copy, "it arrived");
            let (scan, outcome) = resume(transfer, &remaining, Resolution::Skip);

            let case = format!("{mode:?} {numbered}: {:?}", outcome.result);
            let asked: Vec<&str> = scan.conflicts.iter().map(|it| it.incoming_uri.as_str()).collect();
            assert_eq!(asked, [&remaining[1]], "{case}");
            assert_eq!(outcome.result.numbered.len(), 1, "{case}");
            assert_eq!(
                fs::read(dst.join(numbered)).unwrap(),
                names[1].as_bytes(),
                "{case}"
            );
            let kept = dst.join(first.strip_prefix(src.join("one")).unwrap());
            assert_eq!(fs::read(kept).unwrap(), names[0].as_bytes(), "{case}");
            assert_eq!(second.exists(), mode == TransferMode::Copy, "{case}");
        }
    }
}

/// An item that had arrived when the app was killed, but whose end the
/// journal missed, is no second one: it is asked about, and not brought a
/// second time under a number, nor is a folder merged into the first one. A
/// copy knows its twin, which has the number, and a move the original it
/// could not remove.
///
/// parity: OPS-038, XFER-002
#[test]
fn a_resumed_transfer_never_numbers_an_item_that_had_arrived() {
    let (plans, docs) = (["one/plan.txt", "two/plan.txt"], ["one/Docs", "two/Docs"]);
    for (mode, names, file, asked) in [
        (TransferMode::Copy, plans, "", plans),
        // The first one meets its own copy.
        (
            TransferMode::Copy,
            docs,
            "plan.txt",
            ["one/Docs/plan.txt", "two/Docs"],
        ),
        (TransferMode::Move, plans, "", plans),
        (TransferMode::Move, docs, "plan.txt", docs),
    ] {
        let folders = Folders::new();
        let (src, dst) = (folders.source(), folders.destination());
        let paths: Vec<PathBuf> = names
            .iter()
            .map(|name| src.join(name).join(file).components().collect())
            .collect();
        for path in &paths {
            write(path, b"new");
        }
        // Would go beside the other one's if the folders were merged.
        if !file.is_empty() {
            write(&src.join("two/Docs/more.txt"), b"new");
        }
        let transfer = stopped_after(&folders, mode, &names, names.len());
        for path in paths.iter().filter(|_| mode == TransferMode::Move) {
            write(path, b"new");
        }
        let files = || {
            let folder = dst.join("Docs");
            let entries = [dst.as_path(), &folder].map(|folder| fs::read_dir(folder).into_iter().flatten());
            let entries = entries.into_iter().flatten().flatten();
            let mut names: Vec<_> = entries.map(|entry| entry.path()).collect();
            names.sort();
            names
        };
        let arrived = files();

        let items: Vec<String> = names.iter().map(|name| file_uri(&src.join(name))).collect();
        let (scan, outcome) = resume(transfer, &items, Resolution::Skip);

        let case = format!("{mode:?} {names:?}: {:?}", outcome.result);
        let incoming: Vec<&str> = scan.conflicts.iter().map(|it| it.incoming_uri.as_str()).collect();
        assert_eq!(incoming, asked.map(|name| file_uri(&src.join(name))), "{case}");
        assert_eq!(files(), arrived, "{case}");
    }
}

/// How the app was killed while it moved an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KilledAt {
    /// Before the answer to the move, on a disk that says who an item is.
    Move,
    /// The same on a share, which does not say it.
    ShareMove,
    /// After the answer, on a share.
    ShareAnswer,
}

/// The file in `journals` that says what arrived.
fn record_in(journals: &Path) -> PathBuf {
    let files = fs::read_dir(journals).unwrap().flatten();
    let mut paths = files.map(|file| file.path());
    let record = paths.find(|path| path.extension().is_some_and(|suffix| suffix == "arrived"));
    record.expect("the record")
}

/// Leaves the record in `journals` as if the app was killed at `killed_at`
/// of the last move.
fn kill_at(killed_at: KilledAt, journals: &Path) {
    let path = record_in(journals);
    let mut record = fs::read_to_string(&path).unwrap();
    let last = record.trim_end().rfind('\n').map_or(0, |end| end + 1);
    assert!(!record[last..].starts_with('?'), "an answer");
    if killed_at != KilledAt::ShareAnswer {
        record.truncate(last);
    }
    if killed_at != KilledAt::Move {
        let lines = record.lines().map(|line| line.rsplit_once(' ').unwrap().0);
        record = lines.fold(String::new(), |lines, line| lines + line + " -\n");
    }
    fs::write(path, record).unwrap();
}

/// The record may name an item that never arrived, as its move is written
/// down before it is asked for. An item that meets another program's file
/// or folder there is asked about, and gets a number only where the first
/// one is sure to have arrived.
///
/// parity: OPS-038, XFER-002, OPS-026
#[test]
fn a_resumed_move_asks_where_the_first_item_may_not_have_arrived() {
    for (killed_at, is_foreign, is_asked) in [
        (KilledAt::Move, false, false),
        (KilledAt::Move, true, true),
        (KilledAt::ShareMove, false, true),
        (KilledAt::ShareMove, true, true),
        (KilledAt::ShareAnswer, false, false),
    ] {
        // What is selected, the file in it, and what meets the other one:
        // the last two folders merge into one that was there.
        for (item, file, met) in [
            ("plan.txt", "plan.txt", "plan.txt"),
            ("Docs", "Docs/plan.txt", "Docs"),
            ("Docs", "Docs/plan.txt", "Docs/plan.txt"),
        ] {
            let folders = Folders::new();
            let (src, dst) = (folders.source(), folders.destination());
            let [one, two] = ["one", "two"].map(|name| src.join(name));
            write(&one.join(file), b"one");
            write(&two.join(file), b"two");
            if file != item && file == met {
                write(&dst.join("Docs/old.txt"), b"old");
            }
            let names = [format!("one/{item}"), format!("two/{item}")];
            let names = names.each_ref().map(String::as_str);
            let transfer = stopped_after(&folders, TransferMode::Move, &names, 1);
            kill_at(killed_at, &src.join("crashed"));
            let mut kept: &[u8] = b"one";
            if is_foreign {
                fs::rename(dst.join(met), src.join("not arrived")).unwrap();
                kept = b"foreign";
                write(&dst.join(file), kept);
            }

            let remaining = [file_uri(&two.join(item))];
            let (scan, outcome) = resume(transfer, &remaining, Resolution::Skip);

            let case = format!("{killed_at:?} {is_foreign} {met}: {:?}", outcome.result);
            let asked: Vec<&str> = scan.conflicts.iter().map(|it| it.incoming_uri.as_str()).collect();
            let expected = is_asked.then(|| file_uri(&two.join(met)));
            assert_eq!(asked, Vec::from_iter(expected.as_deref()), "{case}");
            assert_eq!(outcome.result.numbered.len(), usize::from(!is_asked), "{case}");
            assert_eq!(fs::read(dst.join(file)).unwrap(), kept, "{case}");
            assert_eq!(two.join(file).exists(), is_asked, "{case}");
        }
    }
}

/// The app is killed as the second item is on its way to its number: it
/// gets it once the run goes on, and is not asked about.
///
/// parity: OPS-038, XFER-002
#[test]
fn a_resumed_move_numbers_an_item_killed_on_its_way_to_its_number() {
    let folders = Folders::new();
    let (src, dst) = (folders.source(), folders.destination());
    let names = ["one/plan.txt", "two/plan.txt"];
    for name in names {
        write(&src.join(name), name.as_bytes());
    }
    let transfer = stopped_after(&folders, TransferMode::Move, &names, 2);
    kill_at(KilledAt::Move, &src.join("crashed"));
    fs::rename(dst.join("plan (2).txt"), src.join(names[1])).unwrap();

    let (scan, outcome) = resume(transfer, &[file_uri(&src.join(names[1]))], Resolution::Skip);

    assert!(scan.conflicts.is_empty(), "{:?}", scan.conflicts);
    assert!(outcome.result.errors.is_empty(), "{:?}", outcome.result);
    assert_eq!(fs::read(dst.join("plan.txt")).unwrap(), names[0].as_bytes());
    assert_eq!(fs::read(dst.join("plan (2).txt")).unwrap(), names[1].as_bytes());
}

/// Two folders whose names differ only in case, on a drive that keeps both:
/// one merged into a folder that was there, the other new. The app is
/// killed before the second one is on record. What it holds is not taken
/// for what the first one brought, and does not arrive a second time.
///
/// parity: OPS-038, XFER-002
#[test]
fn a_resumed_copy_tells_folders_apart_that_differ_in_case() {
    let folders = Folders::new();
    let (src, dst) = (folders.source(), folders.destination());
    let names = ["one/Docs", "two/docs"];
    for name in names {
        write(&src.join(name).join("sub/plan.txt"), name.as_bytes());
    }
    write(&dst.join("Docs/sub/old.txt"), b"old");
    let transfer = stopped_after(&folders, TransferMode::Copy, &names, 2);
    let record = record_in(&src.join("crashed"));
    let lines = fs::read_to_string(&record).unwrap();
    let first = lines.split_inclusive('\n').next().unwrap();
    assert_eq!(lines.lines().count(), 2);
    fs::write(record, first).unwrap();

    let second = [file_uri(&src.join(names[1]))];
    let (scan, outcome) = resume(transfer, &second, Resolution::Skip);

    assert_eq!(scan.conflicts.len(), 1, "{:?}", outcome.result);
    assert!(outcome.result.numbered.is_empty(), "{:?}", outcome.result);
    let there = fs::read_dir(dst.join("docs/sub")).unwrap().count();
    assert_eq!(there, 1);
}

/// The app is killed as an item replaces the one that was there, before or
/// after that happened. After Resume, Replace does it where it is still to
/// do, and never takes that item away for the next one of its name, also
/// where the first one was another name of the old file (a hard link).
///
/// parity: OPS-038, XFER-009
#[test]
fn a_resumed_move_replaces_an_old_file_only_once() {
    require_private_trash();
    for is_link in [false, true] {
        for (killed_at, is_replaced) in [
            (KilledAt::Move, false),
            (KilledAt::Move, true),
            (KilledAt::ShareMove, false),
            (KilledAt::ShareMove, true),
            (KilledAt::ShareAnswer, true),
        ] {
            let folders = Folders::new();
            let (src, dst) = (folders.source(), folders.destination());
            let names = ["one/plan.txt", "two/plan.txt"];
            let [one, two] = names.map(|name| src.join(name));
            let there = dst.join("plan.txt");
            let write_old = || {
                if is_link {
                    fs::hard_link(&one, &there).unwrap();
                } else {
                    write(&there, b"old");
                }
            };
            write(&one, b"one");
            write(&two, b"two");
            write_old();
            let transfer = stopped_after(&folders, TransferMode::Move, &names, 1);
            assert_eq!(fs::read(&there).unwrap(), b"one");
            kill_at(killed_at, &src.join("crashed"));
            let mut remaining = vec![file_uri(&two)];
            if !is_replaced {
                fs::rename(&there, &one).unwrap();
                write_old();
                remaining.insert(0, file_uri(&one));
            }

            let (scan, outcome) = resume(transfer, &remaining, Resolution::Replace);

            let case = format!("{killed_at:?} {is_replaced} {is_link}: {:?}", outcome.result);
            // Only where the item there is sure to be the first one: with two
            // names of one file it always was.
            let is_numbered = match killed_at {
                KilledAt::Move => is_replaced || is_link,
                KilledAt::ShareMove => false,
                KilledAt::ShareAnswer => true,
            };
            let asked = remaining.len() - usize::from(is_numbered);
            assert_eq!(scan.conflicts.len(), asked, "{case}");
            assert_eq!(fs::read(&there).unwrap(), b"one", "{case}");
            assert!(!one.exists(), "{case}");
            let kept = if is_numbered {
                dst.join("plan (2).txt")
            } else {
                two
            };
            assert_eq!(fs::read(kept).unwrap(), b"two", "{case}");
            assert_eq!(outcome.result.errors.is_empty(), is_numbered, "{case}");
        }
    }
}
