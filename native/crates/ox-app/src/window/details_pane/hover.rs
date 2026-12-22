// SPDX-License-Identifier: AGPL-3.0-only
//! The Details and Preview panes following the pointer (PROP-010), as
//! Dolphin's Information panel does with "Show item on hover": the pane
//! describes the item under the pointer once the pointer has rested on
//! it for the delay Settings chose ([`PaneHoverDelay`]), and the
//! selection again once the pointer has rested off the items as long.
//!
//! One timer waits for the pointer to rest, started again at each change
//! of the item under it, so moving across the items changes nothing;
//! coming back to the item the pane shows stops the wait. Only a change
//! of the item under the pointer is followed, as Dolphin follows an item
//! the pointer enters: a new selection drops the item the pane described
//! at once ([`DetailsPane::forget_hover`]), and the pointer resting where
//! it was, or the view scrolling to the selection under it, brings it
//! back no more. Windows 11's panes follow only the selection: Pure
//! Windows mode chooses [`PaneHoverDelay::Off`].

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::settings::PaneHoverDelay;

use super::DetailsPane;
use crate::folder_view::item::FileItem;

impl DetailsPane {
    /// How long the pointer rests on an item before the pane describes
    /// it, or [`PaneHoverDelay::Off`].
    pub(in crate::window) fn hover_delay(&self) -> PaneHoverDelay {
        self.imp().hover_delay.get()
    }

    /// The delay the pane's menu turns back on: the last one Settings
    /// chose other than Off, else the default.
    pub(super) fn hover_delay_when_on(&self) -> PaneHoverDelay {
        self.imp().hover_delay_when_on.get()
    }

    /// Takes the delay Settings chose; true when the pane described the
    /// item under the pointer, which it no longer does with
    /// [`PaneHoverDelay::Off`], so it is drawn again.
    pub(in crate::window) fn set_hover_delay(&self, delay: PaneHoverDelay) -> bool {
        let imp = self.imp();
        imp.hover_delay.set(delay);
        if delay == PaneHoverDelay::Off {
            return self.forget_hover();
        }
        imp.hover_delay_when_on.set(delay);
        false
    }

    /// The pointer is `at` a point of the folder view, or left it, over
    /// `item` or none of the items; it is followed unless `follow` is
    /// false, as while a button is held. Only a change of the item under
    /// it is followed ([`Self::point_at`]); one the items brought under
    /// the resting pointer after a new selection is not.
    pub(in crate::window) fn pointer_over(
        &self,
        item: Option<FileItem>,
        at: Option<(f64, f64)>,
        follow: bool,
    ) {
        let imp = self.imp();
        let moved = imp.pointer_at.replace(at) != at;
        if moved {
            imp.hover_dismissed.set(false);
        }
        let changed = *imp.under_pointer.borrow() != item;
        imp.under_pointer.replace(item.clone());
        if !follow {
            self.cancel_hover_switch();
            return;
        }
        if changed && (moved || !imp.hover_dismissed.get()) {
            self.point_at(item);
        }
    }

    /// The pointer came to `item`, or to none of the items: once it
    /// rests there for the delay, the pane describes `item`, or the
    /// selection again for `None`. Each change of the item starts the
    /// wait again; coming back to the item the pane shows stops it.
    fn point_at(&self, item: Option<FileItem>) {
        let Some(delay) = self.hover_delay().duration() else {
            return;
        };
        let imp = self.imp();
        if *imp.hovered.borrow() == item {
            self.cancel_hover_switch();
            return;
        }
        if imp.hover_timer.borrow().is_some() && *imp.hover_target.borrow() == item {
            return;
        }
        self.cancel_hover_switch();
        imp.hover_target.replace(item);
        let pane = self.downgrade();
        let timer = glib::timeout_add_local_once(delay, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            let imp = pane.imp();
            imp.hover_timer.replace(None);
            let target = imp.hover_target.take();
            if pane.is_visible() && pane.set_hovered(target) {
                if let Some(window) = pane.root().and_downcast::<super::super::BrowserWindow>() {
                    window.update_details_pane();
                }
            }
        });
        imp.hover_timer.replace(Some(timer));
    }

    /// Stops waiting for the pointer to rest; the pane keeps what it
    /// shows.
    pub(in crate::window) fn cancel_hover_switch(&self) {
        let imp = self.imp();
        imp.hover_target.replace(None);
        if let Some(timer) = imp.hover_timer.take() {
            timer.remove();
        }
    }

    /// Stops waiting for the pointer to rest and lets go of the item
    /// under it, as a new selection does; true when the pane described
    /// that item rather than the selection. The pointer resting where it
    /// is brings it back no more: only moving to another item does.
    pub(in crate::window) fn forget_hover(&self) -> bool {
        self.cancel_hover_switch();
        let imp = self.imp();
        imp.hover_dismissed.set(true);
        imp.hovered.take().is_some()
    }

    /// Whether auto-play left the recording shown waiting because it is
    /// the item under the pointer, for tests.
    #[cfg(test)]
    pub(in crate::window) fn auto_play_waits(&self) -> bool {
        self.imp().auto_play_withheld.get()
    }

    /// Whether the pane is waiting for the pointer to rest, for tests.
    #[cfg(test)]
    pub(in crate::window) fn waits_for_hover(&self) -> bool {
        self.imp().hover_timer.borrow().is_some()
    }

    /// Remembers whether the content shown is the item under the pointer
    /// rather than the selection: its recording never starts by itself,
    /// whatever the auto-play option says.
    pub(in crate::window) fn set_shows_hovered(&self, hovered: bool) {
        self.imp().shows_hovered.set(hovered);
    }

    /// Starts the recording shown that auto-play left waiting because it
    /// was the item under the pointer, now that the pane shows it as the
    /// selection: clicking it plays it, as selecting it would have.
    pub(in crate::window) fn play_withheld_recording(&self) {
        let imp = self.imp();
        if imp.shows_hovered.get() || !imp.auto_play_withheld.replace(false) {
            return;
        }
        let player = imp.player.borrow().clone();
        if let Some(stream) = player.filter(|stream| stream.error().is_none() && !stream.is_playing()) {
            stream.play();
        }
    }
}
