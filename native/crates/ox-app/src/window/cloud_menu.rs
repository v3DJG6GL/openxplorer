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
//! The classic menu ("Show more options", Shift+right-click, and
//! Shift+F10 where Settings asks for it) always has the row, as Windows'
//! classic menu lists programs' own commands; the Windows 11 menu has it
//! while Settings' "Show the sync client's menu in the context menu" is on,
//! which Pure Windows mode turns off.

use std::path::PathBuf;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::actions::{plain_action, text_action};
use super::context_menu::classic_look;
use super::context_menu::client_menu::{
    grayed_row, is_client_row, lists_pin_commands, offered_row, parse_command_target, place_row, Grayed,
    Place,
};
use super::menu_popover::{MenuEntry, MenuPopover, MenuStyle, Replacement};
use super::window_action::WindowAction;
use super::BrowserWindow;
use crate::cloud_sync::{self, ClientMenu};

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

/// The questions a window asks a sync client for a menu: for its context
/// menu's client row ([`ClientMenuState`]) or its share window's client
/// section ([`super::share_client::ShareClientState`]).
#[derive(Debug)]
pub(crate) struct ClientQuestions<S> {
    /// How many questions were asked, or menus drawn, which numbers them.
    numbers: u64,
    /// The one the menu shows or waits for.
    pub(super) shown: Option<S>,
}

impl<S> Default for ClientQuestions<S> {
    fn default() -> Self {
        Self {
            numbers: 0,
            shown: None,
        }
    }
}

impl<S> ClientQuestions<S> {
    /// A number no question asked or menu drawn had before.
    pub(super) fn next_number(&mut self) -> u64 {
        self.numbers = self.numbers.wrapping_add(1);
        self.numbers
    }
}

/// A question asked of a sync client and the menu that shows its answer.
#[derive(Debug)]
pub(super) struct AskedMenu {
    /// The number of the question.
    pub(super) id: u64,
    /// The menu it is in.
    pub(super) popover: glib::WeakRef<MenuPopover>,
    /// The menu waits for the answer before it shows.
    pub(super) popup_waits: bool,
}

impl AskedMenu {
    /// Question `id`, asked for `popover`, which waits for the answer
    /// before it shows if `popup_waits`.
    pub(super) fn new(id: u64, popover: &MenuPopover, popup_waits: bool) -> Self {
        Self {
            id,
            popover: popover.downgrade(),
            popup_waits,
        }
    }

    /// The menu that waited for question `id`'s answer, which waits no
    /// more; `None` if it does not wait for it.
    pub(super) fn take_waiting(&mut self, id: u64) -> Option<MenuPopover> {
        if self.id != id || !self.popup_waits {
            return None;
        }
        self.popup_waits = false;
        self.popover.upgrade()
    }
}

/// The client's menu of the window's context menu: the one the context
/// menu shows or waits for.
pub(crate) type ClientMenuState = ClientQuestions<ShownClientMenu>;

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
pub(crate) struct ShownClientMenu {
    /// Its question and the context menu it is in.
    asked: AskedMenu,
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
    /// The context menu lists DEV-017's "Always keep on this device" and
    /// "Free up space".
    pin_commands_listed: bool,
    /// The context menu is a classic one.
    classic: bool,
}

impl ShownClientMenu {
    /// `row` in the look of the menu it is in.
    fn styled(&self, row: MenuEntry) -> MenuEntry {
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

    /// Adds the sync client's row to `entries`, the menu about to open on
    /// `popover` in `style`, when a connected client syncs what it is for,
    /// and asks the client for its menu. Returns whether the menu is to
    /// wait for the answer before it shows: it then shows itself once the
    /// answer is in, or after [`POPUP_WAIT`].
    pub(super) fn add_client_menu(
        &self,
        entries: &mut Vec<MenuEntry>,
        popover: &MenuPopover,
        style: MenuStyle,
    ) -> bool {
        self.imp().client_menu.borrow_mut().shown = None;
        let wanted =
            style == MenuStyle::Classic || self.context().settings_data().preferences.sync_client_menu;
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
        let title = client_title(asked.title);
        let pin_commands_listed = lists_pin_commands(entries);
        let drawn_number = self.imp().client_menu.borrow_mut().next_number();
        let recent = asked.recent.and_then(|menu| {
            let row = offered_row(&title, &menu.items, drawn_number, !pin_commands_listed)?;
            Some((row, (drawn_number, menu)))
        });
        let popup_waits = recent.is_none() && !popover.is_visible();
        let (row, drawn, grayed) = match recent {
            Some((row, drawn)) => (row, Some(drawn), None),
            None => (grayed_row(&title, Grayed::Waiting), None, Some(Grayed::Waiting)),
        };
        // The menu gives the row its look with the rest of its rows.
        place_row(entries, row, place);
        self.imp().client_menu.borrow_mut().shown = Some(ShownClientMenu {
            asked: AskedMenu::new(id, popover, popup_waits),
            title,
            answer: Answer::Waiting,
            drawn,
            grayed,
            pin_commands_listed,
            classic: style == MenuStyle::Classic,
        });
        if popup_waits {
            self.popup_after_wait(id, Self::popup_client_menu);
        }
        popup_waits
    }

    /// Runs `popup` for question `id` after [`POPUP_WAIT`], to show the
    /// menu that waits for its answer if it still waits.
    pub(super) fn popup_after_wait(&self, id: u64, popup: fn(&Self, u64)) {
        let window = self.downgrade();
        glib::timeout_add_local_once(POPUP_WAIT, move || {
            if let Some(window) = window.upgrade() {
                popup(&window, id);
            }
        });
    }

    /// The socket of the client the menu opening now is for, the real
    /// paths it is for and where its client's row goes: the selected
    /// items, or the folder shown without a selection, in a cloud folder
    /// of the active tab whose client is connected, on an `OpenVFS` mount
    /// or a classic one ([`super::cloud_status::CloudKind`]); `None` in
    /// the Recycle Bin, inside an archive, on a page or in Gallery, or for
    /// an item of Recent.
    pub(super) fn client_menu_paths(&self) -> Option<(PathBuf, Vec<PathBuf>, Place)> {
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

    /// Keeps the client's answer `menu` to question `id`, if the context
    /// menu still shows it, draws it, and shows the menu if it waited.
    fn receive_client_menu(&self, id: u64, menu: Option<ClientMenu>) {
        {
            let mut state = self.imp().client_menu.borrow_mut();
            let Some(shown) = state.shown.as_mut().filter(|shown| shown.asked.id == id) else {
                return;
            };
            shown.answer = menu.map_or(Answer::None, Answer::Menu);
        }
        self.draw_client_row(id);
        self.popup_client_menu(id);
    }

    /// Shows the context menu that waited for question `id`'s answer, if
    /// it still waits.
    fn popup_client_menu(&self, id: u64) {
        let popover = self
            .imp()
            .client_menu
            .borrow_mut()
            .shown
            .as_mut()
            .and_then(|shown| shown.asked.take_waiting(id));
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
            let Some(shown) = state.shown.as_ref().filter(|shown| shown.asked.id == id) else {
                return;
            };
            let Some(popover) = shown.asked.popover.upgrade() else {
                return;
            };
            if !popover.is_visible() && !shown.asked.popup_waits {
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
        match popover.replace_item(is_client_row, &item) {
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
                self.forget_client_menu();
                return;
            }
        }
        let mut state = self.imp().client_menu.borrow_mut();
        if let Some(shown) = state.shown.as_mut().filter(|shown| shown.asked.id == id) {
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

/// The name to show for a client that calls itself `title`: "Sync client"
/// for one that gives no name.
pub(super) fn client_title(title: String) -> String {
    if title.is_empty() {
        ox_core::i18n::gettext("Sync client")
    } else {
        title
    }
}
