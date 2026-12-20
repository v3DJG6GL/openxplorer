// SPDX-License-Identifier: AGPL-3.0-only
//! Who is told when the app made a thumbnail and it is in the shared
//! cache: the Details pane shows a document by the thumbnail the cache
//! holds, which a view may make only after the item was selected, as a
//! PDF's row in Details makes its page a moment after the folder opens.

use std::cell::RefCell;

/// A listener: told the URI of the item whose thumbnail was written, it
/// answers whether it still listens.
type Listener = Box<dyn Fn(&str) -> bool>;

thread_local! {
    static LISTENERS: RefCell<Vec<Listener>> = RefCell::new(Vec::new());
}

/// Calls `listener` with the URI of each item whose thumbnail the app
/// writes into the shared cache from now on, until it answers `false`
/// (its owner is gone). Main thread only.
pub(crate) fn connect(listener: impl Fn(&str) -> bool + 'static) {
    LISTENERS.with_borrow_mut(|listeners| listeners.push(Box::new(listener)));
}

/// Tells the listeners that the thumbnail of the item at `uri` is in the
/// shared cache now.
pub(super) fn announce(uri: &str) {
    // Taken out while they are called, so a listener may connect another.
    let mut listeners = LISTENERS.take();
    listeners.retain(|listener| listener(uri));
    LISTENERS.with_borrow_mut(|added| {
        listeners.append(added);
        *added = listeners;
    });
}
