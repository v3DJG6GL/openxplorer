// SPDX-License-Identifier: AGPL-3.0-only
//! One row of an open menu changed in place, as when a sync client's
//! answer fills in its row (DEV-018): no row comes or goes, so nothing
//! moves under the pointer or the keyboard, and every other row, the
//! keyboard on it and every access key stay as they are.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::{
    describe_unavailable_row, item_row, items_of, shows_a_glyph, with_more_options_key, GlyphColumn,
    ItemCheck, MarkColumn, MenuEntry, MenuItem, MenuPopover, RowLook, AFTER_DIVIDER, SHIFT_F10_TEXT,
};

/// The byte offset in `label` of the access key `key`: at the start of a
/// word if one starts with it, else its first place.
fn key_in(label: &str, key: char) -> Option<usize> {
    let is_key = |letter: char| letter.to_lowercase().next() == Some(key);
    label
        .char_indices()
        .find(|(at, letter)| (*at == 0 || label[..*at].ends_with(' ')) && is_key(*letter))
        .or_else(|| label.char_indices().find(|(_, letter)| is_key(*letter)))
        .map(|(at, _)| at)
}

/// What [`MenuPopover::replace_item`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Replacement {
    /// The item is in place.
    Replaced,
    /// Nothing yet: a submenu is open beside a row, which a change under it
    /// would close. It can be done once the submenu closes
    /// ([`MenuPopover::after_submenu_closes`]).
    SubmenuOpen,
    /// Nothing: the menu has no such item, as when its rows were replaced
    /// by others.
    NoSuchItem,
}

impl MenuPopover {
    /// Puts `item` in place of the first item `replaces` picks, redrawing
    /// its row alone. The row keeps its access key where its new label has
    /// it, and none otherwise; the keyboard, if it was on the row, stays
    /// on it. Nothing changes while a submenu is open beside a row, or when
    /// no item is picked.
    pub(in crate::window) fn replace_item(
        &self,
        replaces: impl Fn(&MenuItem) -> bool,
        item: &MenuItem,
    ) -> Replacement {
        let (index, columns_before) = {
            let entries = self.imp().entries.borrow();
            let Some(index) = items_of(&entries).position(replaces) else {
                return Replacement::NoSuchItem;
            };
            if self.open_submenu_menu().is_some() {
                return Replacement::SubmenuOpen;
            }
            (index, columns(&entries))
        };
        {
            let mut entries = self.imp().entries.borrow_mut();
            if let Some(old) = entries
                .iter_mut()
                .filter_map(|entry| match entry {
                    MenuEntry::Item(old) => Some(old),
                    MenuEntry::Divider => None,
                })
                .nth(index)
            {
                *old = item.clone();
            }
        }
        let (marks, glyphs) = columns(&self.imp().entries.borrow());
        let row = self.row_at(index);
        // A row not built yet, or one that changes the columns every row
        // keeps, takes drawing them all again.
        let Some(old_row) = row.filter(|_| (marks, glyphs) == columns_before) else {
            self.redraw_keeping_the_keyboard();
            return Replacement::Replaced;
        };
        let legacy = self.imp().legacy.get();
        let key = if legacy {
            self.imp().access_keys.borrow().get(index).copied().flatten()
        } else {
            None
        };
        let at = key.and_then(|key| key_in(&item.label, key));
        if let Some(keys) = self.imp().access_keys.borrow_mut().get_mut(index) {
            *keys = at.and(key);
        }
        let look = RowLook {
            legacy,
            submenu: self.imp().is_submenu.get(),
            access_key: at.filter(|_| self.imp().keyboard_cues.get()),
        };
        let more_options_key = self.shift_f10_opens_classic_menu().then_some(SHIFT_F10_TEXT);
        let can_choose = self.can_choose(item);
        let row = item_row(
            &with_more_options_key(item, more_options_key),
            self.check_mark(item),
            marks,
            glyphs,
            look,
        );
        row.set_sensitive(can_choose);
        describe_unavailable_row(self, &row, item, can_choose);
        if old_row.has_css_class(AFTER_DIVIDER) {
            row.add_css_class(AFTER_DIVIDER);
        }
        let had_keyboard = self.root().and_then(|root| root.focus()).is_some_and(|focus| {
            focus.is_ancestor(&old_row) || focus == *old_row.upcast_ref::<gtk::Widget>()
        });
        let list = self.list();
        list.remove(&old_row);
        list.insert(&row, i32::try_from(index).unwrap_or(-1));
        if had_keyboard && can_choose {
            row.grab_focus();
        }
        self.refit_if_shown();
        Replacement::Replaced
    }

    /// Runs `after` once the submenu open beside a row closes, when the
    /// menu is done closing it; at once (when idle) if none is open. An
    /// earlier `after` not run yet is dropped.
    pub(in crate::window) fn after_submenu_closes(&self, after: impl FnOnce(&MenuPopover) + 'static) {
        self.imp()
            .after_submenu_closes
            .replace(super::imp::AfterClose(Some(Box::new(after))));
        if self.open_submenu_menu().is_none() {
            self.run_after_submenu_closes();
        }
    }

    /// Runs, when idle, what waits for the submenu to close
    /// ([`Self::after_submenu_closes`]).
    pub(super) fn run_after_submenu_closes(&self) {
        let Some(after) = self.imp().after_submenu_closes.take().0 else {
            return;
        };
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = menu)]
            self,
            move || after(&menu)
        ));
    }
}

/// The columns every row of `entries` keeps: for marks, and for glyphs.
fn columns(entries: &[MenuEntry]) -> (MarkColumn, GlyphColumn) {
    let marks = if items_of(entries).any(|item| item.check != ItemCheck::Plain) {
        MarkColumn::Shown
    } else {
        MarkColumn::None
    };
    let glyphs = if items_of(entries).any(shows_a_glyph) {
        GlyphColumn::Shown
    } else {
        GlyphColumn::None
    };
    (marks, glyphs)
}
