// SPDX-License-Identifier: AGPL-3.0-only
//! How tall the right-click menu's preview card is, open above the
//! settings in a narrow page (CMD-047), and how large it draws the menu.
//!
//! Opened, the card is as tall as its content, with the whole menu at its
//! own size, as the approved board draws it. Its lower edge is a handle
//! ([`crate::height_handle`]): dragging it up draws the menu smaller, in
//! proportion and live, so the whole menu still shows; the switcher, the
//! sample item, the row count and the notes keep their size. The menu is
//! never drawn larger than its own size, nor smaller than half of it. A
//! window too low for the card leaves the settings [`SETTINGS_KEPT`]
//! pixels: the menu is drawn smaller first, and only at half its size
//! does the card scroll inside. A double-click on the edge, or Home, draws
//! the menu at its own size again, or as large as the window allows. The
//! menu's height is kept as `menuPreviewHeight`, so a menu of another
//! length (another item, other settings) is drawn as tall, never larger
//! than its own size.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use ox_core::settings::PreferencesUpdate;

use super::SettingsPage;
use crate::height_handle::HeightTarget;
use crate::resizer_control::ResizerControl;
use crate::scaled_bin::{scaled, ScaledBin};

/// The settings' height that a low window still shows under the card.
pub(super) const SETTINGS_KEPT: i32 = 160;

/// How long after the last key the height is saved, so holding a key
/// saves once.
const SAVE_DELAY: Duration = Duration::from_millis(300);

/// The smallest the menu is drawn, as a part of its own size.
const LEAST_SCALE: f64 = 0.5;

/// The least height a menu `menu` pixels tall is drawn at.
fn least_height(menu: i32) -> i32 {
    scaled(menu, LEAST_SCALE)
}

/// The scale of a menu `menu` pixels tall and the card's height, when the
/// card's other parts take `rest` pixels, the user asked for a menu `own`
/// pixels tall (none: its own size) and the card may be `room` pixels tall
/// (none: as tall as it needs).
pub(super) fn fit_menu(menu: i32, rest: i32, own: Option<i32>, room: Option<i32>) -> (f64, i32) {
    if menu <= 0 {
        return (1.0, rest);
    }
    let least = least_height(menu);
    let mut shown = own.unwrap_or(menu).clamp(least, menu);
    let mut card = rest + shown;
    if let Some(room) = room {
        shown = shown.min(room - rest).max(least);
        card = (rest + shown).min(room.max(rest));
    }
    (f64::from(shown) / f64::from(menu), card)
}

/// The card's sizes as last laid out, and the height the user gave the
/// menu.
#[derive(Debug, Default)]
pub(super) struct CardSize {
    /// The menu's height the user chose, while it is not its own.
    own: Cell<Option<i32>>,
    /// The height of the card's other parts, last laid out.
    rest: Cell<i32>,
    /// The most the card may be, last laid out; none without a limit.
    room: Cell<Option<i32>>,
    /// The wait before a height the keys moved to is saved.
    save: RefCell<Option<glib::SourceId>>,
    /// The height this card last saved, until the settings answer: its
    /// own height, or `None` for the menu's own size.
    #[expect(
        clippy::option_option,
        reason = "nothing sent, or a height that may be the menu's own size"
    )]
    sent: Cell<Option<Option<i32>>>,
}

impl CardSize {
    /// Keeps the sizes the host laid the card out with: its other parts'
    /// height and the most it may be.
    pub(super) fn remember_layout(&self, rest: i32, room: Option<i32>) {
        self.rest.set(rest);
        self.room.set(room);
    }

    /// The menu's height the user chose, while it is not its own.
    pub(super) fn own(&self) -> Option<i32> {
        self.own.get()
    }

    /// Takes the menu height the settings keep, unless the user is
    /// changing it here.
    pub(super) fn follow(&self, saved: Option<u32>, handle: &ResizerControl) -> bool {
        let saved = saved.and_then(|height| i32::try_from(height).ok());
        if let Some(sent) = self.sent.get() {
            if sent != saved {
                return false;
            }
            self.sent.set(None);
        }
        if handle.is_dragging() || self.save.borrow().is_some() {
            return false;
        }
        self.own.replace(saved) != saved
    }
}

/// The card's menu, as its lower edge resizes it.
#[derive(Clone)]
pub(super) struct CardEdge {
    pub(super) size: Rc<CardSize>,
    pub(super) scaled: glib::WeakRef<ScaledBin>,
    pub(super) card: glib::WeakRef<gtk::Box>,
    pub(super) handle: glib::WeakRef<ResizerControl>,
    pub(super) page: glib::WeakRef<SettingsPage>,
}

impl CardEdge {
    /// The menu's own height, at its own size.
    fn menu_height(&self) -> i32 {
        self.scaled
            .upgrade()
            .and_then(|scaled| scaled.first_child())
            .map_or(0, |menu| menu.measure(gtk::Orientation::Vertical, -1).1)
    }

    /// Draws the menu as the card's sizes allow and tells screen readers.
    fn refit(&self) {
        let menu = self.menu_height();
        let size = &self.size;
        let (scale, _) = fit_menu(menu, size.rest.get(), size.own.get(), size.room.get());
        if let Some(scaled) = self.scaled.upgrade() {
            scaled.set_scale(scale);
        }
        if let Some(card) = self.card.upgrade() {
            card.queue_resize();
        }
        self.announce();
    }

    /// Tells screen readers the menu's height and its limits.
    pub(super) fn announce(&self) {
        let Some(handle) = self.handle.upgrade() else {
            return;
        };
        let least = least_height(self.menu_height());
        handle.set_values(least, self.tallest_height().max(least), self.shown_height());
    }

    /// Saves the menu height chosen now for every window.
    fn save(&self) {
        if let Some(pending) = self.size.save.take() {
            pending.remove();
        }
        let own = self.size.own.get();
        self.size.sent.set(Some(own));
        if let Some(page) = self.page.upgrade() {
            page.save_preferences(PreferencesUpdate {
                menu_preview_height: Some(own.map(f64::from)),
                ..PreferencesUpdate::default()
            });
        }
    }
}

impl HeightTarget for CardEdge {
    fn shown_height(&self) -> i32 {
        let scale = self.scaled.upgrade().map_or(1.0, |scaled| scaled.scale());
        scaled(self.menu_height(), scale)
    }

    fn tallest_height(&self) -> i32 {
        let menu = self.menu_height();
        match self.size.room.get() {
            Some(room) => menu.min(room - self.size.rest.get()),
            None => menu,
        }
    }

    fn has_own_height(&self) -> bool {
        self.size.own.get().is_some()
    }

    fn choose_height(&self, height: i32) {
        let menu = self.menu_height();
        self.size
            .own
            .set(Some(height.clamp(least_height(menu), menu.max(1))));
        self.refit();
    }

    fn drag_ended(&self) {
        self.save();
    }

    fn key_moved(&self) {
        if let Some(pending) = self.size.save.take() {
            pending.remove();
        }
        let edge = self.clone();
        let source = glib::timeout_add_local_once(SAVE_DELAY, move || {
            edge.size.save.replace(None);
            edge.save();
        });
        self.size.save.replace(Some(source));
    }

    fn reset_height(&self) {
        self.size.own.set(None);
        self.refit();
        self.save();
    }

    fn focus_entered(&self) {
        self.announce();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole menu at its own size where the card has room, drawn
    /// smaller down to half of it, and the card scrolls only below that.
    ///
    /// parity: CMD-047
    #[test]
    fn the_card_draws_the_menu_smaller_before_it_scrolls() {
        // Room for all: the menu at its own size.
        assert_eq!(fit_menu(600, 200, None, Some(1000)), (1.0, 800));
        assert_eq!(fit_menu(600, 200, None, None), (1.0, 800));
        // Dragged to 450: three quarters.
        assert_eq!(fit_menu(600, 200, Some(450), None), (0.75, 650));
        // Never larger than its own size, never under half of it.
        assert_eq!(fit_menu(600, 200, Some(900), None), (1.0, 800));
        assert_eq!(fit_menu(600, 200, Some(100), None), (0.5, 500));
        // A low window draws it smaller first …
        assert_eq!(fit_menu(600, 200, None, Some(560)), (0.6, 560));
        // … and below half its size the card scrolls.
        assert_eq!(fit_menu(600, 200, None, Some(400)), (0.5, 400));
        // Nothing drawn yet.
        assert_eq!(fit_menu(0, 200, Some(300), Some(400)), (1.0, 200));
    }
}
