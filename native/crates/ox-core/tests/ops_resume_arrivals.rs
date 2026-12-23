// SPDX-License-Identifier: AGPL-3.0-only
//! Replace in a transfer resumed after a crash: what arrived before the
//! crash is not replaced either (OPS-038, XFER-009).

#[path = "ops_support/folders.rs"]
mod folders;
mod ops_support;
#[path = "ops_support/private_trash.rs"]
mod private_trash;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ox_core::ops::{
    items_to_resume, run_resolved_transfer, scan_name_conflicts, FailureAsker, OperationContext,
    ReplacedFiles, Resolution, TransferOutcome,
};
use ox_core::transfer::{Cancellation, FailedItem, FailureAnswer, JournalFolder, JournalRun, TransferMode};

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
                let files = fs::read_dir(journals).unwrap().flatten();
                let mut records = files
                    .map(|file| file.path())
                    .filter(|path| path.extension().is_some_and(|suffix| suffix == "arrived"));
                let record = records.next().expect("the record");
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
