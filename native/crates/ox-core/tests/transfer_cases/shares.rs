// SPDX-License-Identifier: AGPL-3.0-only
//! Many items going to a pretend share, whose folder is listed once
//! instead of being asked about each name.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ox_core::transfer::{
    Cancellation, ConflictPolicy, FailedItem, FailureAnswer, FailureCause, FilesystemInfo, Node, NodeInfo,
    TransferEngine, TransferError,
};

use crate::transfer_support::local::{LocalNode, Provider};
use crate::transfer_support::*;

/// Enough items that the engine lists the folder.
const ITEMS: usize = 40;

/// The item before whose turn another program takes the name of `LATE`.
const BEFORE: &str = "5.txt";
const LATE: &str = "9.txt";

/// A share that counts the questions about names in the folder
/// `destination`: each is a round trip that waits for the one before.
struct Share {
    destination: PathBuf,
    questions: Arc<Mutex<Vec<String>>>,
    /// Whether the name [`LATE`] is taken after the folder was listed.
    takes_a_name: bool,
}

impl Share {
    fn count(&self, node: &LocalNode) {
        let path = node.local_path();
        if path.parent() == Some(self.destination.as_path()) {
            let name = node.name().to_string_lossy().into_owned();
            self.questions.lock().unwrap().push(name);
        }
    }

    /// Another program writes [`LATE`] when it is the turn of [`BEFORE`].
    fn may_take_the_name(&self, node: &LocalNode) {
        if self.takes_a_name && node.name() == BEFORE {
            fs::write(self.destination.join(LATE), "theirs").unwrap();
        }
    }
}

impl Provider for Share {
    fn is_on_share(&self) -> bool {
        true
    }

    /// Room enough, so what arrives is added up against it first.
    fn filesystem(&self, _node: &LocalNode) -> Option<FilesystemInfo> {
        Some(FilesystemInfo {
            kind: Some("cifs".into()),
            free: Some(1 << 30),
            id: None,
        })
    }

    fn exists(&self, node: &LocalNode, _cancel: Option<&Cancellation>) -> bool {
        self.count(node);
        node.local_exists()
    }

    fn info(&self, node: &LocalNode, cancel: Option<&Cancellation>) -> Result<NodeInfo, TransferError> {
        self.count(node);
        node.local_info(cancel)
    }

    fn copy_file(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: &Cancellation,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), TransferError> {
        self.may_take_the_name(node);
        node.local_copy_file(target, cancel, progress)
    }

    fn move_native(
        &self,
        node: &LocalNode,
        target: &dyn Node,
        cancel: Option<&Cancellation>,
    ) -> Result<(), TransferError> {
        self.may_take_the_name(node);
        node.local_move_native(target, cancel)
    }
}

/// A fixture with [`ITEMS`] files, "0.txt" and so on, their paths, and an
/// engine over a share that counts its questions.
fn many_files(takes_a_name: bool) -> (Fixture, Vec<PathBuf>, TransferEngine, Arc<Mutex<Vec<String>>>) {
    let fixture = Fixture::new();
    let files: Vec<PathBuf> = (0..ITEMS)
        .map(|number| fixture.source_folder.join(format!("{number}.txt")))
        .collect();
    for file in &files {
        write(file, "mine");
    }
    let questions = Arc::new(Mutex::new(Vec::new()));
    let engine = fixture.engine(Arc::new(Share {
        destination: fixture.destination_folder.clone(),
        questions: Arc::clone(&questions),
        takes_a_name,
    }));
    (fixture, files, engine, questions)
}

/// Copy and move, each with `policy`.
fn requests(policy: ConflictPolicy) -> [Request<'static>; 2] {
    [Request::Copy(policy), Request::Move(policy)]
}

/// Items checked to be free of a conflict go with Refuse, and like those
/// with Skip cost a share no question about their names: the one listing
/// of the folder answers for all.
///
/// parity: XFER-007
#[test]
fn free_items_ask_a_share_no_question_per_name() {
    for policy in [ConflictPolicy::Refuse, ConflictPolicy::Skip] {
        for request in requests(policy) {
            let (fixture, files, mut engine, questions) = many_files(false);
            let items: Vec<_> = files.iter().map(PathBuf::as_path).collect();

            let result = fixture.run(&mut engine, &items, request);

            assert_eq!(result.done.len(), ITEMS, "{result:?}");
            assert_eq!(*questions.lock().unwrap(), Vec::<String>::new(), "{policy:?}");
        }
    }
}

/// A name taken after the share's folder was listed is asked about like
/// any failed item, and never overwritten or skipped without a word.
///
/// parity: XFER-007, OPS-047
#[test]
fn a_name_taken_on_a_share_since_the_listing_is_asked_about() {
    for request in requests(ConflictPolicy::Refuse) {
        let (fixture, files, engine, _) = many_files(true);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let mut engine = engine.with_failure_question(move |item: &FailedItem| {
            let mut log = log.lock().unwrap();
            log.push((item.name.clone(), item.cause));
            match log.len() {
                1 => FailureAnswer::Retry,
                _ => FailureAnswer::Skip,
            }
        });
        let items: Vec<_> = files.iter().map(PathBuf::as_path).collect();

        let result = fixture.run(&mut engine, &items, request);

        let question = (LATE.to_owned(), FailureCause::Other);
        assert_eq!(*asked.lock().unwrap(), [question.clone(), question]);
        assert_eq!(read(&fixture.destination_folder.join(LATE)), "theirs");
        assert_eq!(read(&fixture.source_folder.join(LATE)), "mine");
        assert_eq!(result.done.len(), ITEMS - 1, "{result:?}");
        assert!(result.skipped.is_empty(), "{result:?}");
        assert_eq!(result.failures.len(), 1, "{result:?}");
        let failure = &result.failures[0];
        assert_eq!(failure.uri, file_uri(&fixture.source_folder.join(LATE)));
        assert_eq!(failure.reason, "An item with this name already exists.");
        assert!(!failure.arrived);
        fixture.assert_no_staging();
    }
}
