// SPDX-License-Identifier: AGPL-3.0-only
//! A check of an archive that an extraction goes on from.
//!
//! The Extract dialog checks the archive while the user chooses a folder
//! ([`ZipExtractor::start_check`]). A TAR has no directory, so that takes
//! as long as unpacking it. An extraction that is given the check
//! ([`ZipExtractor::with_check`]) waits for the rest of it, reporting how
//! far it is, and goes on with the members it read instead of reading them
//! once more. Any other archive is opened again: its directory takes no
//! time to read, or it is a RAR, which is converted once more anyway.
//!
//! Only what the headers say is handed over. The extraction makes its own
//! plan of it, with every rule, and it goes on only from the file that was
//! checked, unchanged since before the check read its first byte
//! (`source::reopen_checked`). If that file changes afterwards, a member
//! whose header blocks are no longer those that were checked stops the
//! extraction (`TarArchive::open_member`), which then takes everything
//! back (ARC-013).

use std::future::Future;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::plan::{plan, ExtractionSummary, NameRules};
use super::ZipExtractor;
use crate::archive::source::{open_archive_to_check, CheckedTar};
use crate::archive::tar::TarRead;
use crate::archive::worker::on_worker;
use crate::archive::ArchiveError;
use crate::transfer::Cancellation;

/// How often an extraction waiting for the check looks how far it is, and
/// whether the user cancelled.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// A running or finished check of an archive. Dropping it stops the check.
#[derive(Debug)]
pub struct ArchiveCheck(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    cancel: Cancellation,
    state: Mutex<State>,
    ended: Condvar,
}

#[derive(Debug, Default)]
struct State {
    /// How far a TAR is read that an extraction can take over.
    read: Option<TarRead>,
    /// What the check found: `None` in it when there is nothing to take
    /// over.
    outcome: Option<Result<Option<CheckedTar>, ArchiveError>>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn end(&self, outcome: Result<Option<CheckedTar>, ArchiveError>) {
        self.state().outcome.get_or_insert(outcome);
        self.ended.notify_all();
    }
}

/// Ends the check as damaged should its reader panic, as [`on_worker`]
/// does, so no extraction waits for it forever.
struct EndsWhenDropped(Arc<Shared>);

impl Drop for EndsWhenDropped {
    fn drop(&mut self) {
        self.0.end(Err(ArchiveError::DamagedArchive));
    }
}

impl Drop for ArchiveCheck {
    fn drop(&mut self) {
        self.0.cancel.cancel();
    }
}

impl ArchiveCheck {
    /// Waits for the check to end, telling `report` how far it is, and
    /// returns the TAR it read. `None`, without waiting, when there is
    /// nothing to take over: no TAR, one whose file cannot be identified,
    /// or one the check has not begun to read.
    ///
    /// # Errors
    ///
    /// Why the check refused the archive, or [`ArchiveError::Cancelled`]
    /// once `cancel` is cancelled.
    pub(super) fn finish(
        self,
        report: &mut dyn FnMut(TarRead),
        cancel: &Cancellation,
    ) -> Result<Option<CheckedTar>, ArchiveError> {
        let mut state = self.0.state();
        loop {
            cancel.check()?;
            if let Some(outcome) = state.outcome.take() {
                return outcome;
            }
            let Some(read) = state.read else {
                return Ok(None);
            };
            drop(state);
            report(read);
            let waited = self.0.ended.wait_timeout(self.0.state(), LOOK_AGAIN);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl ZipExtractor {
    /// ARC-008: checks the whole archive at `archive_uri` with the
    /// extraction rules and summarises it. Nothing is written. Blocking;
    /// see [`Self::start_check`].
    ///
    /// The destination is not chosen yet, so nothing is renamed here:
    /// [`Self::extract`] finds the new names for the real one.
    ///
    /// # Errors
    ///
    /// The errors of reading the archive, the first refusal of the
    /// extraction rules, or [`ArchiveError::Cancelled`].
    pub fn inspect(
        &self,
        archive_uri: &str,
        cancel: &Cancellation,
    ) -> Result<ExtractionSummary, ArchiveError> {
        self.check_archive(archive_uri, &mut |_| {}, cancel)
            .map(|(summary, _)| summary)
    }

    /// [`Self::inspect`] on a GIO worker thread, for the main loop to
    /// await, and the check for an extraction to go on from
    /// ([`Self::with_check`]), before or after it ended.
    pub fn start_check(
        self,
        archive_uri: String,
    ) -> (
        ArchiveCheck,
        impl Future<Output = Result<ExtractionSummary, ArchiveError>>,
    ) {
        let shared = Arc::new(Shared::default());
        let check = ArchiveCheck(Arc::clone(&shared));
        let inspection = on_worker(move || {
            let ends = EndsWhenDropped(shared);
            let shared = &ends.0;
            let mut report = |read| shared.state().read = Some(read);
            match self.check_archive(&archive_uri, &mut report, &shared.cancel) {
                Ok((summary, checked)) => {
                    shared.end(Ok(checked));
                    Ok(summary)
                }
                Err(error) => {
                    shared.end(Err(error.clone()));
                    Err(error)
                }
            }
        });
        (check, inspection)
    }

    /// Lets the extraction go on from `check`, a check of the same archive,
    /// rather than read a TAR once more.
    #[must_use]
    pub fn with_check(mut self, check: ArchiveCheck) -> Self {
        self.check = Some(check);
        self
    }

    /// Checks the archive, telling `report` how far a TAR is read that an
    /// extraction can take over.
    fn check_archive(
        &self,
        archive_uri: &str,
        report: &mut dyn FnMut(TarRead),
        cancel: &Cancellation,
    ) -> Result<(ExtractionSummary, Option<CheckedTar>), ArchiveError> {
        let (archive, fingerprint) = open_archive_to_check(&self.opener, archive_uri, report, cancel)
            .map_err(|error| error.unless_cancelled(cancel))?;
        let plan = plan(&archive, NameRules::Linux, false, &self.limits, cancel)?;
        Ok((plan.summary, archive.into_checked(fingerprint)))
    }
}
