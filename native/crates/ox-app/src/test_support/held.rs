// SPDX-License-Identifier: AGPL-3.0-only
//! Locations that answer only when a test lets them: a slow server
//! without a server. While a location is held, looking it up, listing it
//! and mounting it wait, on the main loop, as a slow share would keep
//! GIO's reply. Dropping the [`Hold`] lets them answer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use gtk::glib;

/// How often a held lookup, listing or mount checks whether it may go on.
const POLL: Duration = Duration::from_millis(5);

thread_local! {
    /// Each held location, with how many times something waited on it.
    static HELD: RefCell<HashMap<String, u32>> = RefCell::default();
    /// How many times something waited on each location, held or not
    /// any more.
    static WAITS: RefCell<HashMap<String, u32>> = RefCell::default();
}

/// Holds `uri` until dropped.
#[derive(Debug)]
#[must_use = "the location answers as soon as the hold is dropped"]
pub(crate) struct Hold(String);

impl Drop for Hold {
    fn drop(&mut self) {
        HELD.with(|held| held.borrow_mut().remove(&self.0));
    }
}

/// Holds every lookup, listing and mount of `uri` until the returned
/// [`Hold`] is dropped.
pub(crate) fn hold(uri: &str) -> Hold {
    HELD.with(|held| held.borrow_mut().insert(uri.to_owned(), 0));
    WAITS.with(|waits| waits.borrow_mut().remove(uri));
    Hold(uri.to_owned())
}

/// Holds every mount of the share that holds `uri`, and nothing else,
/// until the returned [`Hold`] is dropped: the share's listing finds it
/// unmounted at once, and the mount waits, as a slow server or a sign-in
/// keeps it.
pub(crate) fn hold_mount(uri: &str) -> Hold {
    hold(&mount_key(uri))
}

/// What a mount of `uri` waits on.
pub(crate) fn mount_key(uri: &str) -> String {
    format!("mount {uri}")
}

/// What a lookup of `uri` waits on besides `uri` itself: holding it
/// keeps the lookup alone, so the listing after it answers at once.
pub(crate) fn lookup_key(uri: &str) -> String {
    format!("lookup {uri}")
}

/// What a listing of `uri` waits on besides `uri` itself: holding it
/// keeps the listing alone.
pub(crate) fn listing_key(uri: &str) -> String {
    format!("listing {uri}")
}

/// What the files of a listing of `uri` wait on: while it is held the
/// listing hands its folders on as it reads them and keeps its files
/// until the hold drops, then hands them on just before it ends, as a
/// large folder's later batches come after the first.
pub(crate) fn files_key(uri: &str) -> String {
    format!("files {uri}")
}

/// The `rows` a listing of `uri` hands on now: all of them, or while
/// [`files_key`] of `uri` is held only its folders, the files kept in
/// `later`.
pub(crate) fn folders_first(
    uri: &str,
    rows: Vec<ox_core::entry::Entry>,
    later: &RefCell<Vec<ox_core::entry::Entry>>,
) -> Vec<ox_core::entry::Entry> {
    if !is_held(&files_key(uri)) {
        return rows;
    }
    let (folders, files): (Vec<_>, Vec<_>) = rows.into_iter().partition(|row| row.is_dir);
    later.borrow_mut().extend(files);
    folders
}

/// How many lookups, listings and mounts of `uri` have waited on its hold
/// since it was held.
pub(crate) fn waits(uri: &str) -> u32 {
    WAITS.with(|waits| waits.borrow().get(uri).copied().unwrap_or_default())
}

fn is_held(uri: &str) -> bool {
    HELD.with(|held| held.borrow().contains_key(uri))
}

/// Waits while `uri` is held; returns at once when it is not.
pub(crate) async fn wait_while_held(uri: &str) {
    if !is_held(uri) {
        return;
    }
    WAITS.with(|waits| *waits.borrow_mut().entry(uri.to_owned()).or_default() += 1);
    while is_held(uri) {
        glib::timeout_future(POLL).await;
    }
}
