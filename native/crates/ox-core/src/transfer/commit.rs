// SPDX-License-Identifier: AGPL-3.0-only
//! Installing a completed item under its final name.
//!
//! Ports `_publish_staged`, `_commit_replace` and `_replace_via_backup` in
//! `v2.0.0:desktop/operations.py`.
//!
//! Rules enforced here:
//! - XFER-007: publishing ([`Node::publish`]) is a native rename that never
//!   overwrites. If another program took the name meanwhile, publishing
//!   fails and nothing is overwritten. On local disks the kernel checks the
//!   name and renames in one step; filesystems without that fall back to
//!   GIO's check-then-rename, which leaves a window of microseconds, as in
//!   the Python app (see `gio_node::move_item`).
//! - XFER-009: Replace (an explicit user choice) merges same-name folders,
//!   keeping destination-only items, and overwrites files only through the
//!   backend's explicit overwrite move. A file/folder type mismatch is left
//!   untouched rather than deleting a tree as a side effect of a batch
//!   choice. An item the same run put there is never replaced
//!   ([`Arrivals`]).
//! - XFER-010: where one-step overwrite is unsupported (MTP, and places
//!   whose backend deletes the old file first, such as shares), the old file
//!   is renamed aside to an unguessable backup name, the new one installed,
//!   and the old name restored if installing fails. These renames are not
//!   interruptible: a device can finish a rename after the client stopped
//!   waiting, and stopping midway would leave the public name empty.
//! - XFER-010: at every moment the old or the new file is there under a name
//!   that a message, or the journal of a run that was killed, tells. Where a
//!   server deleted the old file and did not put the new one there, the new
//!   one is installed; while that is not certain, it is kept.

use std::fs::File;

use super::arrivals::Arrivals;
use super::cancellation::Cancellation;
use super::error::TransferError;
use super::guard::{nesting_error, MAX_DEPTH};
use super::modes::{
    open_directory_nofollow, restore_directory_modes, set_admin_mode, set_mode, DirectoryModes, ModeTarget,
    PRIVATE_DIRECTORY_MODE,
};
use super::names::{backup_name, child_node};
use super::node::{Node, NodeKind, WriteGuard};
use super::staging::already_removed;

/// Attempts to find a free backup name before giving up.
const BACKUP_NAME_ATTEMPTS: usize = 100;

/// A staged local folder, opened before publishing, and its final mode.
struct StagedFolder {
    /// Opened without following links, so the mode lands on the folder the
    /// engine built even after it moved.
    directory: File,
    /// The source folder's permission bits, applied once it is published.
    mode: u32,
}

/// Moves a completed staged item to `destination` without overwriting
/// (XFER-007), then gives a staged local folder tree its final permissions
/// (XFER-005).
///
/// Linux requires owner write access when moving a directory between
/// parents, so the root keeps it just for the rename and gets its exact
/// mode afterwards through the already opened descriptor. Descendants get
/// their exact modes before the rename. Group and other access only appears
/// once the staging parent stops being the only way in (it is `0700`), so
/// private contents are never exposed.
///
/// # Errors
///
/// [`TransferError::Exists`] when the name was taken meanwhile, any other
/// failure to publish, or [`TransferError::RecoveryRequired`] when the
/// published folder could not get its final mode.
pub(crate) fn publish_staged(
    source: &dyn Node,
    destination: &dyn Node,
    modes: &mut DirectoryModes,
    cancel: &Cancellation,
) -> Result<(), TransferError> {
    // Only local staged folders have a recorded mode; everything else (files,
    // links, device and network items) is published by a plain rename.
    let Some(root) = modes.take(&source.uri()) else {
        return source.publish(destination, Some(cancel));
    };
    let path = match root.target {
        ModeTarget::Local(path) => path,
        ModeTarget::Admin(_) => return publish_admin_folder(source, destination, modes, root.mode, cancel),
    };
    let staged = StagedFolder {
        directory: open_directory_nofollow(&path)?,
        mode: root.mode,
    };
    let moved = move_with_owner_access(source, destination, modes, cancel, &staged);
    // Always leave the exact final mode, whether or not the rename worked.
    match set_mode(&staged.directory, staged.mode) {
        Ok(()) => moved,
        Err(error) if moved.is_ok() => Err(TransferError::RecoveryRequired(crate::i18n::format_message(
            "The copied folder exists at {uri}, but its final permissions could not be restored. {error}",
            &[("uri", &destination.uri()), ("error", &(error).to_string())],
        ))),
        // Like the Python engine, a failure to restore the mode after a
        // failed rename is what gets reported.
        Err(error) => Err(error.into()),
    }
}

/// OPS-047: publishes a folder built under `admin://`. Its descendants get
/// their final modes while it is still owner-only in its private staging
/// folder; once renamed into place it gets its own through `gvfsd-admin`,
/// by the path [`crate::admin_copy`] vouched for. Root needs no owner
/// write to rename it.
fn publish_admin_folder(
    source: &dyn Node,
    destination: &dyn Node,
    modes: &mut DirectoryModes,
    mode: u32,
    cancel: &Cancellation,
) -> Result<(), TransferError> {
    if !modes.is_empty() {
        restore_directory_modes(source, modes, cancel)?;
    }
    source.publish(destination, Some(cancel))?;
    set_admin_mode(&destination.uri(), mode).map_err(|error| {
        TransferError::RecoveryRequired(crate::i18n::format_message(
            "The copied folder exists at {uri}, but its final permissions could not be restored. {error}",
            &[("uri", &destination.uri()), ("error", &error.to_string())],
        ))
    })
}

/// Restores the descendants' final modes, gives the staged root owner write
/// access for the rename, then publishes it.
fn move_with_owner_access(
    source: &dyn Node,
    destination: &dyn Node,
    modes: &mut DirectoryModes,
    cancel: &Cancellation,
    staged: &StagedFolder,
) -> Result<(), TransferError> {
    if !modes.is_empty() {
        restore_directory_modes(source, modes, cancel)?;
    }
    set_mode(&staged.directory, staged.mode | PRIVATE_DIRECTORY_MODE)?;
    // Never overwrites: another program that took the name meanwhile keeps
    // it, and the staged copy stays private for cleanup.
    source.publish(destination, Some(cancel))
}

/// Commits completed items using Windows-like Replace semantics.
pub(crate) struct Replacement<'a> {
    pub(crate) cancel: &'a Cancellation,
    /// Asked about every destination before it changes (XFER-020).
    pub(crate) guard: Option<&'a WriteGuard>,
    /// Asked about every existing folder before a merge writes into it,
    /// when the item is written as administrator (OPS-047).
    pub(crate) merge_check: Option<&'a WriteGuard>,
    /// What the run put at its destination; receives the new items too.
    pub(crate) arrivals: &'a mut Arrivals,
    /// Set when the item is to be kept where it is, as the file it was to
    /// replace may be gone; the error names it.
    pub(crate) keeps_source: bool,
}

impl Replacement<'_> {
    /// Commits the top-level item `source` over `destination`.
    ///
    /// `modes` is `Some` for staged copies (their folders get final modes
    /// when published) and `None` for moves of the user's own items.
    ///
    /// # Errors
    ///
    /// The guard's refusal, a file/folder type mismatch, a file that is one
    /// of the arrivals, the nesting limit, [`TransferError::Cancelled`]
    /// before the uninterruptible steps, or a failure to install;
    /// [`TransferError::RecoveryRequired`] names the backup that holds the
    /// old file when it could not be put back or removed, and the new file
    /// when it is kept.
    ///
    /// Returns whether an item of that name was there when the commit ran,
    /// and was overwritten or merged into; `false` when the name was free,
    /// as when another program removed the item after the conflict was
    /// found, and the item was published as for any copy.
    pub(crate) fn commit(
        &mut self,
        source: &dyn Node,
        destination: &dyn Node,
        modes: Option<&mut DirectoryModes>,
    ) -> Result<bool, TransferError> {
        self.replace(source, destination, modes, 0)
    }

    /// Commits `source` over `destination`, at nesting `depth`; true when
    /// `destination` was there and was overwritten or merged into.
    fn replace(
        &mut self,
        source: &dyn Node,
        destination: &dyn Node,
        modes: Option<&mut DirectoryModes>,
        depth: usize,
    ) -> Result<bool, TransferError> {
        self.cancel.check()?;
        if depth > MAX_DEPTH {
            return Err(nesting_error());
        }
        if let Some(guard) = self.guard {
            guard(&destination.uri())?;
        }
        // Asked once: what is there says that the name is taken too.
        let Ok(existing) = destination.info(Some(self.cancel)) else {
            // Only a local item says who it is, and asking it costs nothing.
            let identity = source
                .walks_by_path()
                .and_then(|_| source.info(Some(self.cancel)).ok()?.identity);
            // Recorded first: a server can move the item although its answer
            // never comes, or the app is killed meanwhile.
            self.arrivals.add(destination, identity);
            match modes {
                Some(modes) => publish_staged(source, destination, modes, self.cancel)?,
                None => source.move_native(destination, Some(self.cancel))?,
            }
            return Ok(false);
        };
        let incoming = source.info(Some(self.cancel))?;
        match (incoming.kind, existing.kind) {
            (NodeKind::Directory, NodeKind::Directory) => {
                self.merge(source, destination, modes, depth).map(|()| true)
            }
            // XFER-009: never delete a tree as a side effect of Replace.
            (NodeKind::Directory, _) | (_, NodeKind::Directory) => {
                Err(TransferError::failed(crate::i18n::gettext(
                    "A file and folder have the same name. Rename or remove one of them, then try again.",
                )))
            }
            (NodeKind::File | NodeKind::Symlink, NodeKind::File | NodeKind::Symlink) => {
                // Two names of one file (hard links): a rename between them
                // changes nothing and still reports success, which would
                // leave the source in place. The destination already holds
                // the file, so only the source name goes, as the move asked.
                let same_file = incoming.identity.is_some() && incoming.identity == existing.identity;
                let backup = if same_file {
                    source.delete()?;
                    None
                } else if self
                    .arrivals
                    .holds_known(destination, existing.identity, self.cancel)
                {
                    return Err(Arrivals::refusal(destination));
                } else {
                    let overwritten = self.overwrite(source, destination, modes.is_some());
                    // Any other error can hide that the new file is there.
                    if !matches!(overwritten, Ok(_) | Err(TransferError::NotSupported(_))) {
                        self.arrivals.add(destination, incoming.identity);
                    }
                    overwritten?
                };
                // The new file is there, also if the backup has to stay.
                self.arrivals.add(destination, incoming.identity);
                backup.map_or(Ok(true), |backup| {
                    discard_backup(source, destination, backup.as_ref()).map(|()| true)
                })
            }
            _ => Err(TransferError::failed(crate::i18n::gettext(
                "This item type cannot be replaced automatically.",
            ))),
        }
    }

    /// Merges the folder `source` into the existing folder `destination`:
    /// each child is committed, destination-only items stay, and the then
    /// empty incoming folder is removed (a plain delete cannot remove a
    /// folder that still has contents).
    fn merge(
        &mut self,
        source: &dyn Node,
        destination: &dyn Node,
        mut modes: Option<&mut DirectoryModes>,
        depth: usize,
    ) -> Result<(), TransferError> {
        // Written as administrator, an existing folder is written into
        // only when nobody but root can change it or its path.
        if let Some(check) = self.merge_check {
            check(&destination.uri())?;
        }
        for child in source.children(Some(self.cancel))? {
            let target = child_node(destination, child.name())?;
            self.replace(child.as_ref(), target.as_ref(), modes.as_deref_mut(), depth + 1)?;
        }
        source.delete()?;
        if let Some(modes) = modes {
            modes.take(&source.uri());
        }
        Ok(())
    }

    /// Overwrites one file or link through the backend's explicit overwrite
    /// move, or reversibly (XFER-010) where the backend cannot do it in one
    /// step; the old file's backup is then returned, for
    /// [`discard_backup`]. `is_staged` says that `source` is a finished
    /// copy, which is in the same place as `destination`.
    fn overwrite(
        &mut self,
        source: &dyn Node,
        destination: &dyn Node,
        is_staged: bool,
    ) -> Result<Option<Box<dyn Node>>, TransferError> {
        match source.replace_native(destination, Some(self.cancel)) {
            Err(TransferError::ReplaceUnsupported(_)) => {
                // An item from another disk or share cannot be moved here at
                // all, which a move that overwrites nothing tells before the
                // old file is touched.
                if !is_staged {
                    match source.move_native(destination, Some(self.cancel)) {
                        Err(TransferError::Exists(_)) => {}
                        moved => {
                            moved?;
                            return verify_installation(source, destination).map(|()| None);
                        }
                    }
                }
                self.replace_via_backup(source, destination, is_staged)
            }
            Err(error) if !matches!(error, TransferError::NotSupported(_)) => {
                self.settle_overwrite(source, destination, error).map(|()| None)
            }
            other => other.map(|()| None),
        }
    }

    /// Finds out what an overwriting move that failed with `error` did: a
    /// server can finish it without its answer arriving, and one that
    /// deletes the old file first can stop after that. The new file is then
    /// the only one, so it is installed now, or kept where it is.
    ///
    /// # Errors
    ///
    /// `error` while the old file is there;
    /// [`TransferError::RecoveryRequired`] when neither file is known to be.
    fn settle_overwrite(
        &mut self,
        source: &dyn Node,
        destination: &dyn Node,
        error: TransferError,
    ) -> Result<(), TransferError> {
        let is_gone = |item: &dyn Node| item.info(None).is_err_and(|query| query.is_not_found());
        match destination.info(None) {
            Ok(_) if !error.is_not_found() && is_gone(source) => return Ok(()),
            Ok(_) => return Err(error),
            Err(query) if query.is_not_found() => {
                if is_gone(source) {
                    return Err(error);
                }
                if source.move_native(destination, None).is_ok() {
                    return Ok(());
                }
            }
            Err(_) => {}
        }
        self.keeps_source = true;
        Err(interrupted(destination, source, &error))
    }

    /// XFER-010: replaces a file on backends such as MTP and shares using
    /// reversible renames.
    ///
    /// The old destination is kept under an unguessable sibling name until
    /// the completed incoming file is installed. If installing fails, the
    /// old name is restored. No copy/delete fallback is used. Returns the
    /// old file under its backup name, which the run's journal knows;
    /// `None` when it was gone.
    fn replace_via_backup(
        &mut self,
        source: &dyn Node,
        destination: &dyn Node,
        is_staged: bool,
    ) -> Result<Option<Box<dyn Node>>, TransferError> {
        let parent = destination.parent().ok_or_else(|| {
            TransferError::failed(crate::i18n::gettext("Filesystem roots cannot be replaced."))
        })?;
        let reserved = reserve_backup_name(parent.as_ref(), self.cancel)?;
        let backup = reserved.as_ref();
        // Last chance to stop: from here on, the renames run to completion.
        self.cancel.check()?;
        self.arrivals.moves_aside(destination, backup);
        if let Some(error) = move_aside(destination, backup)? {
            return self.settle_overwrite(source, destination, error).map(|()| None);
        }
        // Once the old file is aside, finish the tiny install step even if the
        // user cancels meanwhile: stopping here would leave the public name empty.
        if let Err(install_error) = rename(source, destination, is_staged) {
            // The new file may be there although the answer never came.
            if install_error.is_not_found() || verify_installation(source, destination).is_err() {
                // Only while the new file is known to be where it was: a
                // share can delete it for the old one (`SMBC_rename_ctx`).
                if install_error.is_not_found() || source.info(None).is_ok() {
                    restore_backup(backup, destination)?;
                    return Err(install_error);
                }
                if verify_installation(source, destination).is_err() {
                    return Err(interrupted(destination, backup, &install_error));
                }
            }
        }
        Ok(Some(reserved))
    }
}

/// True when `source` and `destination` are two names of one file: both
/// report the same device and inode. A backend that reports no identity
/// never counts as the same file.
///
/// # Errors
///
/// A failure to query either item.
pub(crate) fn is_same_file(
    source: &dyn Node,
    destination: &dyn Node,
    cancel: &Cancellation,
) -> Result<bool, TransferError> {
    let Some(source_identity) = source.info(Some(cancel))?.identity else {
        return Ok(false);
    };
    Ok(destination.info(Some(cancel))?.identity == Some(source_identity))
}

/// Renames `source` to `target`, which is free, and checks that it
/// happened. A share's word is enough, and asking again takes round trips.
/// `is_own` says that `source` is the engine's, or takes a name of the
/// engine's, so it has nothing but itself to carry along.
fn rename(source: &dyn Node, target: &dyn Node, is_own: bool) -> Result<(), TransferError> {
    if is_own {
        source.publish(target, None)?;
    } else {
        source.move_native(target, None)?;
    }
    if target.is_on_share() {
        return Ok(());
    }
    verify_installation(source, target)
}

/// Discards the old file `backup`, only now that the new one is installed,
/// as the user's Replace asked.
///
/// # Errors
///
/// The message says where the old file stays. A share renames a file that
/// is read-only, but does not delete it: it then takes its name back, and
/// `source` is there as before.
fn discard_backup(source: &dyn Node, destination: &dyn Node, backup: &dyn Node) -> Result<(), TransferError> {
    let Err(cleanup_error) = backup.delete() else {
        return Ok(());
    };
    let mut seen = backup.info(None);
    if seen.is_ok() && destination.is_on_share() {
        // A connection that broke may be there again.
        if backup.delete().is_ok() {
            return Ok(());
        }
        seen = backup.info(None);
    }
    match seen {
        // It went, but the answer never came.
        Err(query) if already_removed(backup, &query) => return Ok(()),
        Err(_) => {
            return Err(TransferError::RecoveryRequired(crate::i18n::format_message(
                "Replacement completed, but the prior file may remain at {uri}. {cleanup_error}",
                &[
                    ("uri", &backup.uri()),
                    ("cleanup_error", &cleanup_error.to_string()),
                ],
            )))
        }
        Ok(_) if !destination.is_on_share() => {}
        Ok(_) => {
            let is_back = move_back(destination, source).is_ok();
            if is_back && move_back(backup, destination).is_ok() {
                return Err(TransferError::failed(crate::i18n::format_message(
                    "The server does not let the existing file be deleted. It may be read-only. Nothing was replaced. {error}",
                    &[("error", &cleanup_error.to_string())],
                )));
            }
            // The old file may have its name although the answer never came:
            // the new one must not replace it then.
            let is_undone =
                is_back && (backup.info(None).is_err() || move_back(source, destination).is_err());
            if is_undone || destination.info(None).is_err() {
                return Err(interrupted(destination, backup, &cleanup_error));
            }
        }
    }
    Err(TransferError::RecoveryRequired(crate::i18n::format_message("Replacement completed, but the prior file remains at {uri}. Remove that backup after checking the new file. {cleanup_error}", &[("uri", &backup.uri()), ("cleanup_error", &(cleanup_error).to_string())])))
}

/// What to tell when nobody can say whether the file `destination` is
/// there: `kept` is where one of the two files is if it is not.
fn interrupted(destination: &dyn Node, kept: &dyn Node, error: &TransferError) -> TransferError {
    TransferError::RecoveryRequired(crate::i18n::format_message(
        "Replacing {uri} was interrupted. If the file is missing there, look for it at {kept} before trying again. {error}",
        &[
            ("uri", &destination.uri()),
            ("kept", &kept.uri()),
            ("error", &error.to_string()),
        ],
    ))
}

/// Renames the old file to its backup name. The rename gets no
/// cancellation because a device can finish a rename after the client
/// stopped waiting for it; a failure is checked against what actually
/// happened, so the original never stays under the hidden backup name.
///
/// Returns that failure when the old file is under neither name.
fn move_aside(destination: &dyn Node, backup: &dyn Node) -> Result<Option<TransferError>, TransferError> {
    let Err(aside_error) = rename(destination, backup, true) else {
        return Ok(None);
    };
    match AsideOutcome::of(destination, backup) {
        // The device finished the rename after all: put the original back.
        AsideOutcome::Finished => restore_backup(backup, destination)?,
        AsideOutcome::NotMoved => {}
        AsideOutcome::Gone => return Ok(Some(aside_error)),
        // The backup name was taken meanwhile; the original was not moved.
        AsideOutcome::Unknown if matches!(aside_error, TransferError::Exists(_)) => {}
        AsideOutcome::Unknown => return Err(interrupted(destination, backup, &aside_error)),
    }
    Err(aside_error)
}

/// What a move aside that reported an error actually did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AsideOutcome {
    /// The old file is under the backup name only.
    Finished,
    /// The old file is still under its own name only.
    NotMoved,
    /// The old file is under neither name.
    Gone,
    /// The two names do not answer definitely.
    Unknown,
}

impl AsideOutcome {
    /// Judges the move from both names. Only a definite "not found" counts
    /// as absence: a query that fails otherwise proves nothing.
    fn of(destination: &dyn Node, backup: &dyn Node) -> Self {
        match (backup.info(None), destination.info(None)) {
            (Ok(_), Err(error)) if error.is_not_found() => AsideOutcome::Finished,
            (Err(error), Ok(_)) if error.is_not_found() => AsideOutcome::NotMoved,
            (Err(error), Err(query))
                if already_removed(backup, &error) && already_removed(destination, &query) =>
            {
                AsideOutcome::Gone
            }
            _ => AsideOutcome::Unknown,
        }
    }
}

/// Gives `item` the free name `name` again. The answer may get lost although
/// it was done.
fn move_back(item: &dyn Node, name: &dyn Node) -> Result<(), TransferError> {
    rename(item, name, true).or_else(|error| verify_installation(item, name).map_err(|_| error))
}

/// Rollback uses the same non-overwriting move and explicit verification as
/// installation. Never claim restoration solely from a backend success code.
/// It is tried twice, as the connection may only just be back.
fn restore_backup(backup: &dyn Node, destination: &dyn Node) -> Result<(), TransferError> {
    let Err(error) = move_back(backup, destination).or_else(|_| move_back(backup, destination)) else {
        return Ok(());
    };
    if backup.info(None).is_err() {
        return Err(interrupted(destination, backup, &error));
    }
    Err(TransferError::RecoveryRequired(crate::i18n::format_message("Replacement failed and restoration could not be verified. Check the original at {uri} and restore it manually before retrying. {error}", &[("uri", &backup.uri()), ("error", &(error).to_string())])))
}

/// Checks that a move really happened: `destination` exists and `source`
/// is definitely gone. A device may report success without moving the
/// requested item, so the old file is retained until both names have been
/// checked after rebuilding caches.
///
/// # Errors
///
/// `destination` cannot be found, `source` still exists, or either cannot
/// be queried.
pub(crate) fn verify_installation(source: &dyn Node, destination: &dyn Node) -> Result<(), TransferError> {
    refresh_parent_listings(source, destination)?;
    destination.info(None)?;
    match source.info(None) {
        Err(error) if error.is_not_found() => Ok(()),
        Err(error) => Err(error),
        Ok(_) => Err(TransferError::failed(crate::i18n::gettext(
            "The backend reported success, but the incoming item was not moved. \
             The prior file was retained.",
        ))),
    }
}

/// Relists the folders of `source` and `destination`, each once, so a
/// device's stale path cache cannot answer for either name.
fn refresh_parent_listings(source: &dyn Node, destination: &dyn Node) -> Result<(), TransferError> {
    let source_parent = source.parent();
    if let Some(parent) = &source_parent {
        parent.refresh_listing(None)?;
    }
    let Some(destination_parent) = destination.parent() else {
        return Ok(());
    };
    let already_refreshed = source_parent
        .as_ref()
        .is_some_and(|parent| parent.uri() == destination_parent.uri());
    if already_refreshed {
        return Ok(());
    }
    destination_parent.refresh_listing(None)
}

/// Finds a free `.winspace-replaced-<32 hex>.backup` name in `parent`.
fn reserve_backup_name(parent: &dyn Node, cancel: &Cancellation) -> Result<Box<dyn Node>, TransferError> {
    for _ in 0..BACKUP_NAME_ATTEMPTS {
        let candidate = child_node(parent, backup_name()?)?;
        // A share refuses a taken name when the file is renamed.
        if parent.is_on_share() || !candidate.exists(Some(cancel)) {
            return Ok(candidate);
        }
    }
    Err(TransferError::failed(crate::i18n::gettext(
        "Could not reserve a temporary replacement name.",
    )))
}
