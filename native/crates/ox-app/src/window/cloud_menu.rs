// SPDX-License-Identifier: AGPL-3.0-only
//! The sync client's own menu in the folder views' context menus
//! (DEV-018), as Dolphin and GNOME Files show the Nextcloud client's
//! "Nextcloud" submenu.
//!
//! When a context menu opens on items a connected client syncs, on an
//! `OpenVFS` mount or in a plain folder it syncs without virtual files
//! (a classic folder, where it offers no pin commands), or on the blank
//! space of such a folder, the client is asked for its menu for their
//! real paths, each named as the client registered its folder
//! ([`crate::cloud_sync::ask_menu`]). The client's row
//! is in the menu from the moment it shows, and no row comes or goes
//! while it is open: the row shows the client's recent answer for the
//! same paths at once; otherwise the menu waits up to [`POPUP_WAIT`] for
//! the answer before it shows, and if the answer is not in by then, the
//! row is a grayed "<client>…" that the answer fills in where it is
//! ([`super::menu_popover::MenuPopover::replace_item`]), keeping the
//! keyboard and every access key. A client that offers nothing, or does
//! not answer, leaves the row grayed for the menu's life, saying so to
//! screen readers. An answer that comes while a submenu is open is drawn
//! once it closes, so a submenu never changes under the pointer.
//!
//! A chosen item runs only if it is one of the menu drawn
//! ([`ShownClientMenu::drawn`]), never one of an answer that came after:
//! the client may order its items otherwise from one answer to the next.
//! It goes back to the client that offered it, for the paths it was
//! offered for ([`crate::cloud_sync::send_offered`]).
//!
//! Settings places the row with the client's other commands (CMD-048):
//! "Cloud storage" puts it in the menu, where its commands become rows of
//! the menu once the client answered, in its submenu, or hides it, from
//! the classic menu too; "Where each source goes" puts the client's
//! commands together in its submenu, in a section or among Windows'.

use std::path::PathBuf;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::actions::{plain_action, text_action};
use super::context_menu::classic_look;
use super::context_menu::client_menu::{
    add_client_row, extras_of, grayed_row, is_client_row, lists_pin_commands, offered_row,
    parse_command_target, with_extras, Grayed, Place,
};
use super::context_menu::{MenuCommand, RightClickLayout};
use super::menu_popover::{MenuEntry, MenuItem, MenuPopover, MenuStyle, Replacement};
use super::window_action::WindowAction;
use super::BrowserWindow;
use crate::cloud_sync::{self, ClientMenu};
use crate::icons::Icon;

#[cfg(test)]
thread_local! {
    /// How many times a client row was drawn, or tried to be, for tests.
    static DRAWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times a client row was drawn, or tried to be, for tests.
#[cfg(test)]
pub(super) fn client_row_draws() -> usize {
    DRAWS.get()
}

/// How long a menu without the client's recent answer waits for it before
/// it shows: what a client on this computer answers in when it is not
/// busy, and short enough not to be felt.
pub(super) const POPUP_WAIT: Duration = Duration::from_millis(50);

/// The client's menu of the window's context menu.
#[derive(Debug, Default)]
pub(crate) struct ClientMenuState {
    /// How many menus were asked for, or drawn, which numbers them.
    numbers: u64,
    /// The one the context menu shows or waits for.
    shown: Option<ShownClientMenu>,
}

impl ClientMenuState {
    /// A number no menu asked for or drawn had before.
    fn next_number(&mut self) -> u64 {
        self.numbers = self.numbers.wrapping_add(1);
        self.numbers
    }
}

/// What the client answered so far.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    /// Nothing yet.
    Waiting,
    /// Its menu.
    Menu(ClientMenu),
    /// That it has none: it did not answer in time, does not know the
    /// question, or went.
    None,
}

/// A row to draw, and what it shows: the menu drawn and its number, or
/// why it is grayed.
type Drawing = (MenuEntry, Result<(u64, ClientMenu), Grayed>);

/// The client's menu of an open context menu.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of the context menu the row is in"
)]
struct ShownClientMenu {
    /// The number of its question.
    id: u64,
    /// The context menu it is in.
    popover: glib::WeakRef<MenuPopover>,
    /// The client's name, kept for the menu's life, so the row's label,
    /// and its access key, stay.
    title: String,
    /// The client's latest answer.
    answer: Answer,
    /// The menu the row shows, and the number its items' targets carry:
    /// the only items that run.
    drawn: Option<(u64, ClientMenu)>,
    /// Why the row is grayed, while it is.
    grayed: Option<Grayed>,
    /// The context menu waits for the answer before it shows.
    popup_waits: bool,
    /// The context menu lists DEV-017's "Always keep on this device" and
    /// "Free up space".
    pin_commands_listed: bool,
    /// The context menu is a classic one.
    classic: bool,
    /// The commands of the client's source the row holds besides the
    /// client's own (CMD-048), such as "Free up space".
    extras: Vec<MenuEntry>,
    /// The client's commands are rows of the menu itself, not its
    /// submenu (CMD-048): drawn so once its answer is in before the menu
    /// shows; an answer that comes later fills in its submenu.
    flat: bool,
    /// The menu's rows while it waits to show with the client's commands
    /// as rows of its own.
    waiting_rows: Option<Vec<MenuEntry>>,
}

impl ShownClientMenu {
    /// `row` in the look of the menu it is in, with the extras of the
    /// client's source.
    fn styled(&self, row: MenuEntry) -> MenuEntry {
        let row = match row {
            MenuEntry::Item(item) => with_extras(item, &self.title, self.extras.clone()).into(),
            divider @ MenuEntry::Divider => divider,
        };
        if self.classic {
            classic_look(vec![row]).remove(0)
        } else {
            row
        }
    }

    /// The row the latest answer asks for, drawn as number `number` if it
    /// is a new menu, and what it shows then: its menu, or why it is
    /// grayed. `None` when the row stays as it is: the answer is drawn
    /// already, or there is none yet, or none came but a recent one shows.
    fn row_to_draw(&self, number: u64) -> Option<Drawing> {
        let grayed = |why: Grayed| {
            (self.grayed != Some(why)).then(|| (self.styled(grayed_row(&self.title, why)), Err(why)))
        };
        match &self.answer {
            Answer::Menu(menu) => {
                if self.drawn.as_ref().is_some_and(|(_, drawn)| drawn == menu) {
                    return None;
                }
                match offered_row(&self.title, &menu.items, number, !self.pin_commands_listed) {
                    Some(row) => Some((self.styled(row), Ok((number, menu.clone())))),
                    None => grayed(Grayed::OffersNothing),
                }
            }
            Answer::Waiting => None,
            Answer::None if self.drawn.is_some() => None,
            Answer::None => grayed(Grayed::NoAnswer),
        }
    }
}

impl BrowserWindow {
    /// Adds the client's submenu's actions: its row's, which only opens it,
    /// and its items'.
    pub(super) fn install_client_menu_actions(&self) {
        self.add_action_entries([
            plain_action(WindowAction::SyncClientMenu, |_| {}),
            text_action(WindowAction::SyncClientCommand, BrowserWindow::run_client_command),
        ]);
    }

    /// The name of the sync client of the menu opening now, such as
    /// "Nextcloud", which its commands are placed by (CMD-048); empty when
    /// no client syncs what it is for.
    pub(super) fn menu_client_title(&self) -> String {
        self.active_cloud_client()
            .and_then(|(_, socket)| cloud_sync::client_title(&socket))
            .unwrap_or_default()
    }

    /// Adds the sync client's row to `entries`, the menu about to open on
    /// `popover` in `style` and laid out as `layout`, when a connected
    /// client syncs what it is for and its commands are not hidden
    /// (CMD-048), and asks the client for its menu. Returns whether the
    /// menu is to wait for the answer before it shows: it then shows
    /// itself once the answer is in, or after [`POPUP_WAIT`].
    pub(super) fn add_client_menu(
        &self,
        entries: &mut Vec<MenuEntry>,
        popover: &MenuPopover,
        style: MenuStyle,
        layout: &RightClickLayout,
    ) -> bool {
        self.imp().client_menu.borrow_mut().shown = None;
        let placement = layout.placement(MenuCommand::SyncClient, true);
        let wanted = placement != ox_core::settings::Placement::Hidden;
        let Some((socket, paths, place)) = wanted.then(|| self.client_menu_paths()).flatten() else {
            return false;
        };
        let id = self.imp().client_menu.borrow_mut().next_number();
        let window = self.downgrade();
        let Some(asked) = cloud_sync::ask_menu(&socket, &paths, move |menu| {
            if let Some(window) = window.upgrade() {
                window.receive_client_menu(id, menu);
            }
        }) else {
            return false;
        };
        let title = if asked.title.is_empty() {
            ox_core::i18n::gettext("Sync client")
        } else {
            asked.title
        };
        let pin_commands_listed = lists_pin_commands(entries);
        let drawn_number = self.imp().client_menu.borrow_mut().next_number();
        let recent = asked.recent;
        // The menu gives the row its look with the rest of its rows.
        let is_drawn = add_client_row(
            entries,
            &title,
            recent.as_ref().map(|menu| menu.items.as_slice()),
            drawn_number,
            place,
        );
        let drawn = recent.filter(|_| is_drawn).map(|menu| (drawn_number, menu));
        let grayed = drawn.is_none().then_some(Grayed::Waiting);
        let popup_waits = drawn.is_none() && !popover.is_visible();
        self.imp().client_menu.borrow_mut().shown = Some(ShownClientMenu {
            id,
            popover: popover.downgrade(),
            title,
            answer: Answer::Waiting,
            drawn,
            grayed,
            popup_waits,
            pin_commands_listed,
            classic: style == MenuStyle::Classic,
            extras: Vec::new(),
            flat: placement == ox_core::settings::Placement::Menu && style != MenuStyle::Classic,
            waiting_rows: None,
        });
        if popup_waits {
            let window = self.downgrade();
            glib::timeout_add_local_once(POPUP_WAIT, move || {
                if let Some(window) = window.upgrade() {
                    window.popup_client_menu(id);
                }
            });
        }
        popup_waits
    }

    /// The socket of the client the menu opening now is for, the real
    /// paths it is for and where its client's row goes: the selected
    /// items, or the folder shown without a selection, in a cloud folder
    /// of the active tab whose client is connected, on an `OpenVFS` mount
    /// or a classic one ([`super::cloud_status::CloudKind`]); `None` in
    /// the Recycle Bin, inside an archive, on a page or in Gallery, or for
    /// an item of Recent.
    fn client_menu_paths(&self) -> Option<(PathBuf, Vec<PathBuf>, Place)> {
        let folder_facts = self.command_facts().folder;
        if folder_facts.is_recycle_bin || folder_facts.is_zip || self.shows_gallery() {
            return None;
        }
        let (folder, socket) = self.active_cloud_client()?;
        let items = self.folder_pane().model().selected_items();
        if items.is_empty() {
            return Some((socket, vec![folder.real.clone()], Place::Background));
        }
        let paths = items
            .iter()
            .map(|item| {
                (!super::context_menu::is_recent_row(item.entry()))
                    .then(|| folder.item_real_path(item))
                    .flatten()
            })
            .collect::<Option<Vec<PathBuf>>>()?;
        Some((socket, paths, Place::Item))
    }

    /// Notes how the menu laid out the client's row, `entries` being the
    /// menu's rows as it shows them: the commands of its source the row
    /// holds, and, for a menu that waits to show the client's commands as
    /// rows of its own, the rows to put them in (CMD-048).
    pub(super) fn note_client_row(&self, entries: &[MenuEntry]) {
        let mut state = self.imp().client_menu.borrow_mut();
        let Some(shown) = state.shown.as_mut() else {
            return;
        };
        let row = entries.iter().find_map(|entry| match entry {
            MenuEntry::Item(item) if is_client_row(item) => Some(item),
            _ => None,
        });
        shown.extras = row.map(extras_of).unwrap_or_default();
        shown.waiting_rows = (shown.flat && shown.popup_waits && row.is_some()).then(|| entries.to_vec());
    }

    /// Keeps the client's answer `menu` to question `id`, if the context
    /// menu still shows it, draws it, and shows the menu if it waited.
    fn receive_client_menu(&self, id: u64, menu: Option<ClientMenu>) {
        {
            let mut state = self.imp().client_menu.borrow_mut();
            let Some(shown) = state.shown.as_mut().filter(|shown| shown.id == id) else {
                return;
            };
            shown.answer = menu.map_or(Answer::None, Answer::Menu);
        }
        if !self.draw_client_rows(id) {
            self.draw_client_row(id);
        }
        self.popup_client_menu(id);
    }

    /// Draws the client's answer to question `id` as rows of the menu
    /// itself, in place of its row, while the menu waits to show so
    /// (CMD-048). Returns whether it did.
    fn draw_client_rows(&self, id: u64) -> bool {
        let (popover, rows) = {
            let mut state = self.imp().client_menu.borrow_mut();
            let number = state.next_number();
            let Some(shown) = state
                .shown
                .as_mut()
                .filter(|shown| shown.id == id && shown.popup_waits)
            else {
                return false;
            };
            let (Answer::Menu(menu), Some(mut rows)) = (&shown.answer, shown.waiting_rows.take()) else {
                return false;
            };
            let Some(MenuEntry::Item(offered)) =
                offered_row(&shown.title, &menu.items, number, !shown.pin_commands_listed)
            else {
                return false;
            };
            let Some(at) = rows
                .iter()
                .position(|entry| matches!(entry, MenuEntry::Item(item) if is_client_row(item)))
            else {
                return false;
            };
            let mut own: Vec<MenuEntry> = offered
                .submenu
                .into_iter()
                .filter(|entry| matches!(entry, MenuEntry::Item(_)))
                .collect();
            // The commands of its source put in a submenu keep one,
            // named as the client names it.
            if !shown.extras.is_empty() {
                let submenu = MenuItem::submenu(
                    &shown.title,
                    Icon::Cloud,
                    WindowAction::SyncClientMenu,
                    Vec::new(),
                );
                own.push(with_extras(submenu, &shown.title, shown.extras.clone()).into());
            }
            rows.splice(at..=at, own);
            shown.drawn = Some((number, menu.clone()));
            shown.grayed = None;
            let Some(popover) = shown.popover.upgrade() else {
                return false;
            };
            (popover, rows)
        };
        popover.set_entries(rows);
        true
    }

    /// Shows the context menu that waited for question `id`'s answer, if
    /// it still waits.
    fn popup_client_menu(&self, id: u64) {
        let popover = {
            let mut state = self.imp().client_menu.borrow_mut();
            let Some(shown) = state
                .shown
                .as_mut()
                .filter(|shown| shown.id == id && shown.popup_waits)
            else {
                return;
            };
            shown.popup_waits = false;
            shown.popover.upgrade()
        };
        if let Some(popover) = popover {
            popover.popup();
        }
    }

    /// Forgets the client's menu of the context menu, whose rows are
    /// replaced by others, as by the folder menu's "View" shown in its
    /// place: a late answer then draws nothing.
    pub(super) fn forget_client_menu(&self) {
        self.imp().client_menu.borrow_mut().shown = None;
    }

    /// Draws the client's latest answer to question `id` in its row, in
    /// place: once the open submenu closes, if one is. A menu whose rows
    /// were replaced, so that it has no client row, is left alone.
    fn draw_client_row(&self, id: u64) {
        #[cfg(test)]
        DRAWS.set(DRAWS.get() + 1);
        let (popover, row, outcome) = {
            let mut state = self.imp().client_menu.borrow_mut();
            let number = state.next_number();
            let Some(shown) = state.shown.as_ref().filter(|shown| shown.id == id) else {
                return;
            };
            let Some(popover) = shown.popover.upgrade() else {
                return;
            };
            if !popover.is_visible() && !shown.popup_waits {
                return;
            }
            // The client's commands drawn as rows of the menu stay.
            if shown.flat && shown.drawn.is_some() {
                return;
            }
            let Some((row, outcome)) = shown.row_to_draw(number) else {
                return;
            };
            (popover, row, outcome)
        };
        let MenuEntry::Item(item) = row else {
            return;
        };
        let replaced = match popover.replace_item(is_client_row, &item) {
            Replacement::NoSuchItem => replace_nested_client_row(&popover, &item),
            other => other,
        };
        match replaced {
            Replacement::Replaced => {}
            Replacement::SubmenuOpen => {
                let window = self.downgrade();
                popover.after_submenu_closes(move |_| {
                    if let Some(window) = window.upgrade() {
                        window.draw_client_row(id);
                    }
                });
                return;
            }
            Replacement::NoSuchItem => {
                // A menu that waited still shows.
                self.popup_client_menu(id);
                self.forget_client_menu();
                return;
            }
        }
        let mut state = self.imp().client_menu.borrow_mut();
        if let Some(shown) = state.shown.as_mut().filter(|shown| shown.id == id) {
            match outcome {
                Ok(drawn) => {
                    shown.drawn = Some(drawn);
                    shown.grayed = None;
                }
                Err(why) => {
                    shown.drawn = None;
                    shown.grayed = Some(why);
                }
            }
        }
    }

    /// Runs an item of the client's submenu, named by `target`
    /// ([`super::context_menu::client_menu::command_target`]): sends its
    /// command to the client that offered it, for the paths it was
    /// offered for, if it is an item of the menu drawn now; an item of a
    /// menu drawn before is refused.
    fn run_client_command(&self, target: &str) {
        let Some((number, index)) = parse_command_target(target) else {
            return;
        };
        let menu = {
            let state = self.imp().client_menu.borrow();
            state
                .shown
                .as_ref()
                .and_then(|shown| shown.drawn.as_ref())
                .filter(|(drawn, _)| *drawn == number)
                .map(|(_, menu)| menu.clone())
        };
        if let Some(menu) = menu {
            cloud_sync::send_offered(&menu, index);
        }
    }
}

/// Draws `row` in place of the client's row where a submenu row of
/// `popover`'s holds it, such as App extensions › in Compact actions
/// (CMD-048).
fn replace_nested_client_row(popover: &MenuPopover, row: &MenuItem) -> Replacement {
    let holds_client_row = |item: &MenuItem| {
        item.submenu
            .iter()
            .any(|entry| matches!(entry, MenuEntry::Item(child) if is_client_row(child)))
    };
    let parent = popover.entries().into_iter().find_map(|entry| match entry {
        MenuEntry::Item(item) if holds_client_row(&item) => Some(item),
        _ => None,
    });
    let Some(mut parent) = parent else {
        return Replacement::NoSuchItem;
    };
    for entry in &mut parent.submenu {
        if matches!(entry, MenuEntry::Item(child) if is_client_row(child)) {
            *entry = row.clone().into();
        }
    }
    popover.replace_item(holds_client_row, &parent)
}
