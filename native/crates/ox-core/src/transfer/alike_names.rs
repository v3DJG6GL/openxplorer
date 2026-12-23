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
//!   that is refused there is another's, and so is one when fewer folders
//!   are listed than were made.
//! - A phone is not asked. Android ignores case in its shared storage, but
//!   keeps listing the folder it refused, and deleting that one deletes the
//!   other. Names that are alike count as one there.
//!
//! Here are the names that arrive together. Those that were at the
//! destination before are in [`super::stored_names`].

use std::collections::HashSet;
use std::ffi::OsString;

use super::arrivals::Arrivals;
use super::cancellation::Cancellation;
use super::entry_names::key_of;
use super::error::TransferError;
use super::modes::{is_admin, path_for_unix_modes};
use super::names::{child_node, staging_name};
use super::node::{NameLookup, Node};
use super::staging::{leftover_report, StagingPlace};
use super::stored_names::StoredNames;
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
    if folder.name_lookup() == NameLookup::BySpellingOnDevice {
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
    let mut keys: HashSet<String> = names.iter().filter(is_refused).map(|name| key_of(name)).collect();
    // A server can also say yes to a folder it has. Then, or where it does
    // not say what it has, every name counts as taken.
    let is_each_there = |made: Vec<Box<dyn Node>>| made.len() >= names.len();
    if keys.is_empty() && !private.children(Some(cancel)).is_ok_and(is_each_there) {
        keys = names.iter().map(|name| key_of(name)).collect();
    }
    // Fails too where the connection broke, which refused no name.
    private.delete_staging(None).map_err(|problem| {
        if in_staging {
            return problem;
        }
        let report = leftover_report(private.as_ref(), StagingPlace::LocalOrNetwork, &problem);
        // Said also when the user cancelled meanwhile.
        if cancel.is_cancelled() {
            TransferError::RecoveryRequired(report)
        } else {
            TransferError::failed(report)
        }
    })?;
    cancel.check()?;
    Ok(keys)
}

/// Whether an item of this transfer would be replaced at `place` without a
/// word: one of `arrivals` has a name like that of `place`, and the folder
/// lists an item it takes for the same. The first item can be listed in
/// another spelling than it was given, that of a file it replaced or the
/// server's own, so the listing says what is there. One that is listed as
/// `place` is found by its name, and is a name conflict like any other.
///
/// The selected item on its way, as [`Arrivals::start_item`] was told, does
/// not stand in its own way.
///
/// # Errors
///
/// The folder cannot be listed, or as [`taken_for_one`].
pub(crate) fn is_arrival_unasked(
    place: &dyn Node,
    arrivals: &Arrivals,
    cancel: &Cancellation,
) -> Result<bool, TransferError> {
    let Some(folder) = place
        .parent()
        .filter(|folder| may_replace_unasked(folder.as_ref()) && arrivals.has_alike(place))
    else {
        return Ok(false);
    };
    let (name, key) = (place.name(), key_of(&place.name()));
    let listed = folder.children(Some(cancel))?;
    let mut names: Vec<OsString> = listed.iter().map(|item| item.name()).collect();
    names.retain(|other| *other != name && key_of(other) == key);
    if names.is_empty() {
        return Ok(false);
    }
    names.push(name);
    Ok(!taken_for_one(folder.as_ref(), &names, false, cancel)?.is_empty())
}

/// Whether the item `source` cannot go to `place`, as something is there,
/// which only `stored_names` may know, or [`is_arrival_unasked`].
///
/// # Errors
///
/// As [`StoredNames::is_taken`] and [`is_arrival_unasked`].
pub(crate) fn is_taken(
    source: &dyn Node,
    place: &dyn Node,
    arrivals: &mut Arrivals,
    stored_names: &StoredNames,
    cancel: &Cancellation,
) -> Result<bool, TransferError> {
    arrivals.start_item(&source.uri(), place);
    let is_there = match place.parent() {
        Some(folder) => stored_names.is_taken(folder.as_ref(), &place.name(), cancel)?,
        None => place.exists(Some(cancel)),
    };
    Ok(is_there || is_arrival_unasked(place, arrivals, cancel)?)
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
