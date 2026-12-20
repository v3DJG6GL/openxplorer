// SPDX-License-Identifier: AGPL-3.0-only
//! The desktop's Bluetooth sender (CMD-037, CMD-038), kept for every
//! window: whether the computer has an adapter and which sender program
//! it has ([`ox_core::integration::BluetoothSender::find`]).
//!
//! Finding it reads `/sys` and searches the program path, which the menus
//! and the share window must never wait for. It is looked for on a worker
//! thread when the first window opens, and again, on a worker thread, at
//! most every [`REFRESH`] when a menu or the share window asks, so an
//! adapter plugged in later is offered the next time. Asking returns the
//! last answer at once. Only the latest search's answer is kept, so a
//! slow search never brings back an older one, and a search whose worker
//! failed keeps the answer before it.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::glib;
use gtk::subclass::prelude::*;
use ox_core::integration::{BluetoothSender, ExecutableSearch, Sandbox};

use super::AppContext;

/// The least time between two searches for the sender.
const REFRESH: Duration = Duration::from_secs(10);

/// A sender and the path of its program.
pub(crate) type FoundSender = (BluetoothSender, PathBuf);

/// The sender as last found, and when the search for it last started.
#[derive(Debug, Default)]
pub(crate) struct BluetoothCache {
    state: Rc<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The sender as last found; `None` until found, and where there is
    /// none.
    sender: RefCell<Option<FoundSender>>,
    /// When the latest search started; `None` before the first.
    searched: Cell<Option<Instant>>,
    /// The number of the latest search: only its answer is kept, so a
    /// slow search that finishes after a later one never brings back an
    /// older answer.
    search: Cell<u64>,
    /// A test gave the sender: no search replaces it.
    #[cfg(test)]
    fixed: Cell<bool>,
}

impl State {
    /// Looks for the sender on a worker thread, unless a search started
    /// less than [`REFRESH`] ago.
    fn refresh(self: &Rc<Self>) {
        #[cfg(test)]
        if self.fixed.get() {
            return;
        }
        let now = Instant::now();
        if self
            .searched
            .get()
            .is_some_and(|searched| now.duration_since(searched) < REFRESH)
        {
            return;
        }
        self.searched.set(Some(now));
        let search = self.start_search();
        let state = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(find_sender).await;
            if let Some(state) = state.upgrade() {
                state.finish(search, found);
            }
        });
    }

    /// Numbers a new search, whose answer replaces those of the searches
    /// before it.
    fn start_search(&self) -> u64 {
        let search = self.search.get().wrapping_add(1);
        self.search.set(search);
        search
    }

    /// Keeps what search number `search` found; an error, as its worker
    /// panicked, keeps the sender found before. The answer of a search
    /// that a later one replaced is dropped.
    fn finish(&self, search: u64, found: Result<Option<FoundSender>, Box<dyn Any + Send>>) {
        #[cfg(test)]
        if self.fixed.get() {
            return;
        }
        if search != self.search.get() {
            return;
        }
        if let Ok(found) = found {
            self.sender.replace(found);
        }
    }
}

/// The desktop's Bluetooth sender, where the computer has an adapter.
/// Reads the disk: only on a worker thread.
#[cfg(not(test))]
fn find_sender() -> Option<FoundSender> {
    BluetoothSender::find(&ExecutableSearch::for_sandbox(Sandbox::detect()), Path::new("/"))
}

/// In tests, the computer's own adapter and sender are never looked at,
/// so no test depends on them; a test that needs a sender gives a fake
/// one ([`AppContext::use_bluetooth_sender`]). The search itself is
/// ox-core's, tested there against a temporary system root.
#[cfg(test)]
fn find_sender() -> Option<FoundSender> {
    let _ = (ExecutableSearch::for_sandbox(Sandbox::detect()), Path::new("/"));
    None
}

impl AppContext {
    /// The desktop's Bluetooth sender as last found, without waiting; a
    /// fresh search starts on a worker thread when the last one is old.
    pub(crate) fn bluetooth_sender(&self) -> Option<FoundSender> {
        let cache = &self.imp().bluetooth;
        cache.state.refresh();
        cache.state.sender.borrow().clone()
    }

    /// Starts looking for the Bluetooth sender, once the first window opens.
    pub(crate) fn follow_bluetooth_sender(&self) {
        self.imp().bluetooth.state.refresh();
    }

    /// Makes `sender` the Bluetooth sender, which no search replaces, for
    /// tests: a fake sender script, or none.
    #[cfg(test)]
    pub(crate) fn use_bluetooth_sender(&self, sender: Option<FoundSender>) {
        let state = &self.imp().bluetooth.state;
        state.fixed.set(true);
        state.sender.replace(sender);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gnome() -> FoundSender {
        (BluetoothSender::Gnome, PathBuf::from("/usr/bin/bluetooth-sendto"))
    }

    /// Two searches that overlap and finish out of order: the later
    /// search's answer stays, the older one's is dropped.
    ///
    /// parity: CMD-037, CMD-038
    #[test]
    fn only_the_latest_search_is_kept() {
        let state = State::default();
        let older = state.start_search();
        let latest = state.start_search();
        state.finish(latest, Ok(Some(gnome())));
        state.finish(older, Ok(None));
        assert_eq!(*state.sender.borrow(), Some(gnome()));

        let newest = state.start_search();
        state.finish(newest, Ok(None));
        assert_eq!(*state.sender.borrow(), None, "the latest search found none");
    }

    /// A search whose worker panicked keeps the sender found before.
    ///
    /// parity: CMD-037, CMD-038
    #[test]
    fn a_failed_search_keeps_the_sender_found_before() {
        let state = State::default();
        let first = state.start_search();
        state.finish(first, Ok(Some(gnome())));
        let failed = state.start_search();
        state.finish(failed, Err(Box::new("the worker panicked")));
        assert_eq!(*state.sender.borrow(), Some(gnome()));
    }
}
