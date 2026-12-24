// SPDX-License-Identifier: AGPL-3.0-only
//! Items already in a destination folder that a new one would replace
//! because only the spelling of their names differs, as `Photo.JPG` and
//! `photo.jpg` on a phone (XFER-002, OPS-026).
//!
//! Most places find `Photo.JPG` when they are asked for `photo.jpg`, or
//! keep both. On phones and FTP servers `GVfs` finds only the exact
//! spelling ([`Node::name_lookup`]), so only a listing of the folder shows
//! such an item. One operation lists each folder it writes into at most
//! once, and only there: its check for name conflicts, its runs of the
//! transfer engine and its single steps share one [`StoredNames`].
//!
//! The listing is older than the step it answers for. An item it holds is
//! asked about again, so one that is gone takes no name; one that another
//! program adds later is not seen. A folder that cannot be listed is an
//! error, never a free name.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::alike_names::taken_for_one;
use super::cancellation::Cancellation;
use super::entry_names::key_of;
use super::error::TransferError;
use super::node::{NameLookup, Node};
use super::staging::already_removed;

/// The names in the folders one operation writes into.
#[derive(Debug, Clone, Default)]
pub struct StoredNames(Arc<Mutex<HashMap<String, Listing>>>);

/// The names in one folder.
#[derive(Debug, Default)]
struct Listing {
    /// By what alike names have in common ([`key_of`]).
    names: HashMap<String, Vec<OsString>>,
    /// Whether the folder takes a stored name and another for one, as far
    /// as it was tried. Under two empty names is the answer for all that
    /// differ in the case of ASCII letters only.
    tried: HashMap<(OsString, OsString), bool>,
}

impl Listing {
    fn add(&mut self, name: OsString) {
        let alike = self.names.entry(key_of(&name)).or_default();
        if !alike.contains(&name) {
            alike.push(name);
        }
    }
}

/// What an operation knows about names is no part of what it is.
impl PartialEq for StoredNames {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for StoredNames {}

impl StoredNames {
    /// Whether [`Self::alike`] would have to list `folder` first.
    pub(crate) fn needs_listing(&self, folder: &dyn Node) -> bool {
        folder.name_lookup() != NameLookup::AsStored && !self.lock().contains_key(&folder.uri())
    }

    /// Lists `folder` if it has to be ([`Self::needs_listing`]).
    ///
    /// # Errors
    ///
    /// The backend's error, or the user's cancellation; the next call then
    /// tries again.
    pub(crate) fn list(&self, folder: &dyn Node, cancel: &Cancellation) -> Result<(), TransferError> {
        if self.needs_listing(folder) {
            let mut listing = Listing::default();
            for child in folder.children(Some(cancel))? {
                listing.add(child.name());
            }
            cancel.check()?;
            self.lock().insert(folder.uri(), listing);
        }
        Ok(())
    }

    /// The names in `folder`: those listed once, or as they are now where
    /// no listing is kept.
    ///
    /// # Errors
    ///
    /// As [`Self::list`].
    pub(crate) fn names_in(
        &self,
        folder: &dyn Node,
        cancel: &Cancellation,
    ) -> Result<Vec<OsString>, TransferError> {
        self.list(folder, cancel)?;
        if let Some(listing) = self.lock().get(&folder.uri()) {
            return Ok(listing.names.values().flatten().cloned().collect());
        }
        let children = folder.children(Some(cancel))?;
        Ok(children.iter().map(|child| child.name()).collect())
    }

    /// Whether `folder` has an item it takes for `name`, found by that name
    /// or not.
    ///
    /// # Errors
    ///
    /// As [`Self::alike`].
    pub(crate) fn is_taken(
        &self,
        folder: &dyn Node,
        name: &OsStr,
        cancel: &Cancellation,
    ) -> Result<bool, TransferError> {
        Ok(folder.child(name).exists(Some(cancel)) || self.alike(folder, name, cancel)?.is_some())
    }

    /// The item in `folder` that `folder` takes for `name` although it is
    /// spelled differently and is not found by that name. `None` where
    /// `folder` itself tells, and where an item is called exactly `name`.
    ///
    /// # Errors
    ///
    /// As [`Self::list`] and [`taken_for_one`], or an item with such a name
    /// that does not answer.
    pub(crate) fn alike(
        &self,
        folder: &dyn Node,
        name: &OsStr,
        cancel: &Cancellation,
    ) -> Result<Option<Box<dyn Node>>, TransferError> {
        self.alike_except(folder, name, None, cancel)
    }

    /// [`Self::alike`] for the item called `own` in `folder`, which does
    /// not take a name from itself.
    ///
    /// # Errors
    ///
    /// As [`Self::alike`].
    pub(crate) fn alike_except(
        &self,
        folder: &dyn Node,
        name: &OsStr,
        own: Option<&OsStr>,
        cancel: &Cancellation,
    ) -> Result<Option<Box<dyn Node>>, TransferError> {
        self.list(folder, cancel)?;
        let listed = self.lock();
        let alike = listed.get(&folder.uri()).map(|listing| &listing.names);
        let alike = alike.and_then(|names| names.get(&key_of(name))).cloned();
        drop(listed);
        let alike = alike.unwrap_or_default();
        // The one called exactly `name` first: it is found by its name.
        if alike.iter().any(|stored| stored == name) && folder.child(name).exists(Some(cancel)) {
            return Ok(None);
        }
        let is_other = |stored: &&OsString| *stored != name && Some(stored.as_os_str()) != own;
        for stored in alike.iter().filter(is_other) {
            let item = folder.child(stored);
            match item.info(Some(cancel)) {
                Ok(_) if self.takes_for_one(folder, stored, name, cancel)? => return Ok(Some(item)),
                Err(error) if !already_removed(item.as_ref(), &error) => return Err(error),
                _ => {}
            }
        }
        Ok(None)
    }

    /// Whether `folder`, which holds `stored`, takes `name` for it.
    fn takes_for_one(
        &self,
        folder: &dyn Node,
        stored: &OsStr,
        name: &OsStr,
        cancel: &Cancellation,
    ) -> Result<bool, TransferError> {
        let pair = if stored.eq_ignore_ascii_case(name) {
            Default::default()
        } else {
            (stored.to_owned(), name.to_owned())
        };
        let tried = |listing: &Listing| listing.tried.get(&pair).copied();
        if let Some(takes) = self.lock().get(&folder.uri()).and_then(tried) {
            return Ok(takes);
        }
        // A server with `SIZE` finds the item by the other name too, which
        // saves the trial.
        let takes = folder.child(name).exists(Some(cancel))
            || !taken_for_one(folder, &[stored.to_owned(), name.to_owned()], false, cancel)?.is_empty();
        if let Some(listing) = self.lock().get_mut(&folder.uri()) {
            listing.tried.insert(pair, takes);
        }
        Ok(takes)
    }

    /// Adds `item`, which this operation made, to the names of its folder.
    pub(crate) fn add(&self, item: &dyn Node) {
        if let Some(folder) = item.parent() {
            if let Some(listing) = self.lock().get_mut(&folder.uri()) {
                listing.add(item.name());
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Listing>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
