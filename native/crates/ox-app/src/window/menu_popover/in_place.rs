// SPDX-License-Identifier: AGPL-3.0-only
//! One row of an open menu changed in place, as when a sync client's
//! answer fills in its row (DEV-018): no row comes or goes, so nothing
//! moves under the pointer or the keyboard, and every other row, the
//! keyboard on it and every access key stay as they are. The share
//! window's sync client section (CMD-037) may put several rows in one's
//! place ([`MenuPopover::replace_item_with_items`]), the rows above
//! staying and the keyboard staying on its row.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::{
    columns, describe_unavailable_row, item_row, items_of, with_more_options_key, MenuEntry, MenuItem,
    MenuPopover, RowLook, AFTER_DIVIDER, SHIFT_F10_TEXT, STARTS_SECTION,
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
    /// on it, and so does the heading of the section it starts: `item`'s,
    /// or else the row's own. Nothing changes while a submenu is open
    /// beside a row, or when no item is picked.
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
        let mut item = item.clone();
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
                // A row that starts a section keeps its heading.
                if item.section.is_none() {
                    item.section.clone_from(&old.section);
                }
                *old = item.clone();
            }
        }
        let item = &item;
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
        if let (Some(heading), Ok(at)) = (&item.section, i32::try_from(index)) {
            // The list asks for the row's heading as the row joins it.
            let mut headings = self.imp().section_headings.borrow_mut();
            headings.retain(|(row, _)| *row != at);
            headings.push((at, heading.clone()));
            row.add_css_class(STARTS_SECTION);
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

    /// Puts `items` in place of the first item `replaces` picks: one item
    /// as [`Self::replace_item`] does; several drawing every row again,
    /// the rows above them staying where they are and those below moving
    /// down, the keyboard staying on the row it was on, as when the share
    /// window's sync client fills in its section (CMD-037). Nothing
    /// changes while a submenu is open beside a row, or when no item is
    /// picked, or for no `items`.
    pub(in crate::window) fn replace_item_with_items(
        &self,
        replaces: impl Fn(&MenuItem) -> bool,
        items: &[MenuItem],
    ) -> Replacement {
        let [first, more @ ..] = items else {
            return Replacement::NoSuchItem;
        };
        if more.is_empty() {
            return self.replace_item(replaces, first);
        }
        let (position, index) = {
            let entries = self.imp().entries.borrow();
            let Some(index) = items_of(&entries).position(&replaces) else {
                return Replacement::NoSuchItem;
            };
            let Some(position) = entries
                .iter()
                .position(|entry| matches!(entry, MenuEntry::Item(item) if replaces(item)))
            else {
                return Replacement::NoSuchItem;
            };
            if self.open_submenu_menu().is_some() {
                return Replacement::SubmenuOpen;
            }
            (position, index)
        };
        // The row the keyboard is on, by its place among the rows.
        let focus = self.root().and_then(|root| root.focus());
        let had_keyboard = self.is_mapped() && focus.as_ref().is_some_and(|focus| focus.is_ancestor(self));
        let focused = focus
            .and_then(|focus| focus.ancestor(gtk::ListBoxRow::static_type()))
            .and_downcast::<gtk::ListBoxRow>()
            .filter(|row| row.parent().as_ref() == Some(self.list().upcast_ref()))
            .and_then(|row| usize::try_from(row.index()).ok());
        self.imp()
            .entries
            .borrow_mut()
            .splice(position..=position, items.iter().cloned().map(MenuEntry::Item));
        self.redraw();
        if had_keyboard {
            // A row below the ones put in moved down by as many as came.
            let moved = focused.map(|at| if at > index { at + more.len() } else { at });
            let row = moved
                .and_then(|at| self.row_at(at))
                .filter(WidgetExt::is_sensitive);
            match row {
                Some(row) => {
                    row.grab_focus();
                }
                None => self.focus_first_item(),
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::Icon;
    use crate::test_support::harness::{settle, skin, wait_until};
    use crate::window::window_action::WindowAction;

    /// An item called `label`.
    fn item(label: &str) -> MenuItem {
        MenuItem::new(label, Icon::Copy, WindowAction::CopyAddress)
    }

    /// The grayed item that stands for rows to come.
    fn waiting() -> MenuItem {
        MenuItem::new("Waiting…", Icon::Cloud, WindowAction::SyncClientMenu)
            .disabled_because(true, "Waiting")
            .starting_section("Client")
    }

    /// Whether `item` is the one [`waiting`] made.
    fn is_waiting(item: &MenuItem) -> bool {
        item.action == WindowAction::SyncClientMenu.into()
    }

    /// The rows of `menu`, each section's heading in brackets before its
    /// first row, as the list draws them.
    fn drawn(menu: &MenuPopover) -> Vec<String> {
        let mut rows = Vec::new();
        for row in menu.rows() {
            if let Some(heading) = row
                .header()
                .filter(|header| header.has_css_class("menu-section"))
                .and_then(|header| {
                    crate::test_support::harness::descendants::<gtk::Label>(&header)
                        .into_iter()
                        .find(|label| label.has_css_class("menu-section-title"))
                })
            {
                rows.push(format!("[{}]", heading.label()));
            }
            rows.push(super::super::row_label(&row).unwrap_or_default());
        }
        rows
    }

    /// A menu with a section whose only row stands for rows to come, and a
    /// row after it, open in a shown window.
    fn open_menu() -> (gtk::Window, MenuPopover) {
        let _ = skin();
        let button = gtk::Button::with_label("Open");
        let window = gtk::Window::builder()
            .default_width(400)
            .default_height(500)
            .child(&button)
            .build();
        window.present();
        let menu = MenuPopover::new(vec![
            item("Above").starting_section("Apps").into(),
            waiting().into(),
            MenuEntry::Divider,
            item("Below").into(),
        ]);
        menu.set_parent(&button);
        menu.popup();
        wait_until("the menu to open", || menu.is_mapped() && menu.has_every_row());
        settle();
        (window, menu)
    }

    fn close(window: &gtk::Window, menu: &MenuPopover) {
        menu.popdown();
        menu.unparent();
        window.destroy();
    }

    /// Several rows in one's place keep the section's heading on the
    /// first and leave the rows above where they are (the keyboard staying
    /// on its row is tested in a window, `tests/share_sync_client.rs`);
    /// one row in its place keeps
    /// the heading too, given or not; no rows, or no such row, change
    /// nothing.
    ///
    /// parity: CMD-037, DEV-018
    #[gtk::test]
    fn rows_put_in_ones_place_keep_its_heading() {
        let (window, menu) = open_menu();
        assert_eq!(drawn(&menu), ["[Apps]", "Above", "[Client]", "Waiting…", "Below"]);
        let several = [
            item("First").starting_section("Client"),
            item("Second"),
            item("Third"),
        ];
        assert_eq!(
            menu.replace_item_with_items(is_waiting, &several),
            Replacement::Replaced
        );
        settle();
        assert_eq!(
            drawn(&menu),
            ["[Apps]", "Above", "[Client]", "First", "Second", "Third", "Below"]
        );
        assert_eq!(
            menu.replace_item_with_items(is_waiting, &several),
            Replacement::NoSuchItem
        );
        assert_eq!(
            menu.replace_item_with_items(|item| item.label == "First", &[]),
            Replacement::NoSuchItem
        );
        close(&window, &menu);

        // One row, with the section's heading or without it.
        for heading in [true, false] {
            let (window, menu) = open_menu();
            let one = if heading {
                item("Only").starting_section("Client")
            } else {
                item("Only")
            };
            assert_eq!(
                menu.replace_item_with_items(is_waiting, &[one]),
                Replacement::Replaced
            );
            settle();
            assert_eq!(
                drawn(&menu),
                ["[Apps]", "Above", "[Client]", "Only", "Below"],
                "heading given: {heading}"
            );
            close(&window, &menu);
        }
    }
}
