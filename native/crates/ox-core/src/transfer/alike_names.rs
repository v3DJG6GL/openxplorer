// SPDX-License-Identifier: AGPL-3.0-only
//! Names that differ only in case or Unicode form, such as `README` and
//! `readme`, at a destination that may take them for one and replace the
//! first item with the second instead of refusing it (XFER-002).
//!
//! `GVfs` looks a name up before it uploads. On a phone, and on an FTP
//! server without `SIZE`, that finds only the exact spelling, so where case
//! is ignored the upload writes over the other item. Local file systems and
//! SMB shares refuse in one step, so nothing is asked there, nor for a name
//! that is like no other.
//!
//! - A server is asked: a private folder is made, and folders with the
//!   names inside it. Making a folder never replaces anything, so a name
//!   that is refused there is another's.
//! - A phone is not asked. Android ignores case in its shared storage, but
//!   keeps listing the folder it refused, and deleting that one deletes the
//!   other. Names that are alike count as one there.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::sync::{Mutex, PoisonError};

use super::cancellation::Cancellation;
use super::error::TransferError;
use super::modes::{is_admin, path_for_unix_modes};
use super::names::{child_node, staging_name};
use super::node::Node;
use super::staging::{already_removed, leftover_report, StagingPlace};
use crate::location::share_key;

/// Whether an item written into `folder` may replace one whose name only
/// the destination takes for the same.
pub(crate) fn may_replace_unasked(folder: &dyn Node) -> bool {
    !folder.is_on_share() && path_for_unix_modes(folder).is_none() && !is_admin(folder)
}

/// The keys ([`share_key`]) of those of `names`, which are alike, that
/// `folder` takes for one. `in_staging` says that `folder` is part of a
/// staging folder, which is removed as a whole when this fails.
///
/// # Errors
///
/// The private folder cannot be made or removed again, or the user
/// cancelled.
pub(crate) fn taken_for_one(
    folder: &dyn Node,
    names: &[OsString],
    in_staging: bool,
    cancel: &Cancellation,
) -> Result<HashSet<String>, TransferError> {
    if folder.has_sibling_staging() {
        // No name but text reaches a phone.
        let keys = names.iter().filter_map(|name| name.to_str()).map(share_key);
        let mut seen = HashSet::new();
        return Ok(keys.filter(|key| !seen.insert(key.clone())).collect());
    }
    let private = child_node(folder, &staging_name()?)?;
    private.create_directory(Some(cancel))?;
    // Any refusal counts: servers word it as they like, and where it was
    // about something else, a number is the safe side.
    let is_refused = |name: &&OsString| {
        let item = child_node(private.as_ref(), name);
        item.and_then(|item| item.create_directory(Some(cancel))).is_err()
    };
    let refused = names.iter().filter(is_refused);
    let keys = refused.map(|name| share_key(&name.to_string_lossy())).collect();
    // Fails too where the connection broke, which refused no name.
    private.delete_staging(None).map_err(|problem| {
        if in_staging {
            return problem;
        }
        let place = StagingPlace::LocalOrNetwork;
        TransferError::failed(leftover_report(private.as_ref(), place, &problem))
    })?;
    cancel.check()?;
    Ok(keys)
}

/// The names a transfer gave the items it put into folders where a later
/// one may replace them ([`may_replace_unasked`]).
#[derive(Debug, Default)]
pub(crate) struct GivenNames(Mutex<HashMap<(String, String), Vec<OsString>>>);

impl GivenNames {
    /// Remembers that an item goes to `place`.
    pub(crate) fn add(&self, place: &dyn Node) {
        if let Some(folder) = place
            .parent()
            .filter(|folder| may_replace_unasked(folder.as_ref()))
        {
            let name = place.name();
            let mut given = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            given.entry(key(folder.as_ref(), &name)).or_default().push(name);
        }
    }

    /// Whether `folder` takes `name` for that of an item this transfer put
    /// there, spelled differently.
    ///
    /// # Errors
    ///
    /// As [`taken_for_one`].
    pub(crate) fn hold(
        &self,
        folder: &dyn Node,
        name: &OsStr,
        cancel: &Cancellation,
    ) -> Result<bool, TransferError> {
        if !may_replace_unasked(folder) {
            return Ok(false);
        }
        let given = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut names = given.get(&key(folder, name)).cloned().unwrap_or_default();
        drop(given);
        // One that failed is not there, but no answer does not say so.
        names.retain(|other| {
            let item = folder.child(other);
            let is_gone = |error| already_removed(item.as_ref(), &error);
            other != name && !item.info(Some(cancel)).is_err_and(is_gone)
        });
        if names.is_empty() {
            return Ok(false);
        }
        names.push(name.to_owned());
        Ok(!taken_for_one(folder, &names, false, cancel)?.is_empty())
    }
}

/// What the names alike to `name` in `folder` have in common.
fn key(folder: &dyn Node, name: &OsStr) -> (String, String) {
    (folder.uri(), share_key(&name.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gio_node::GioNode;

    /// parity: XFER-002
    #[test]
    fn only_remote_places_other_than_shares_may_replace_unasked() {
        for (uri, may_replace) in [
            ("file:///home/robin/Documents", false),
            ("admin:///srv/data", false),
            ("smb://nas/team", false),
            ("ftp://host.example/pub", true),
            ("sftp://host.example/srv", true),
            ("mtp://Phone_1/Internal%20storage", true),
        ] {
            assert_eq!(may_replace_unasked(&GioNode::new(uri)), may_replace, "{uri}");
        }
    }
}
