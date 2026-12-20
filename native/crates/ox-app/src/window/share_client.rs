// SPDX-License-Identifier: AGPL-3.0-only
//! The sync client's section of the share window (CMD-037). Windows 11's
//! share window lists OneDrive's own Share options; whether it lists a
//! third-party client's is unverified.
//!
//! When every selected file is in a folder a connected sync client of the
//! ownCloud family syncs (DEV-017), on an `OpenVFS` mount or in a plain
//! folder, and the client answers menu questions (DEV-018), the share
//! window asks it for its menu, through the same socket and the same path
//! checks as the context menus ([`crate::cloud_sync::ask_menu`]), and
//! lists the share options in its answer
//! ([`super::share_window::CLIENT_SHARE_COMMANDS`]) under the client's
//! name. The client offers them for one item only: for several files the
//! window asks about the first, for the client's own texts, and grays the
//! rows with the reason.
//!
//! The window shows the client's recent answer at once; else it waits up
//! to [`super::cloud_menu::POPUP_WAIT`] for the answer before it shows,
//! as a context menu does; else the section is a grayed "<client>…" row
//! that the answer fills in where it is, as Windows' share window fills
//! in its sections as they come. A client that offers nothing, or does
//! not answer, has no section when it says so before the window shows,
//! and leaves its row grayed, saying why, when it says so after. Only a
//! row of the answer drawn runs, for the one file it was offered for
//! ([`crate::cloud_sync::send_offered`]).
//!
//! The section does not follow Settings' "Show the sync client's menu in
//! the context menu" (`syncClientMenu`), which keeps the client's submenu
//! out of the Windows 11 context menu because Windows' lacks one. The app
//! keeps the section in every mode, Pure Windows mode included, by the
//! owner's decision (2026-12-20).

use std::path::PathBuf;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::actions::text_action;
use super::cloud_menu::POPUP_WAIT;
use super::context_menu::client_menu::{is_client_row, parse_command_target, Grayed};
use super::menu_popover::{MenuItem, MenuPopover, Replacement};
use super::share_window::{
    centre_share_window, client_share_items, share_window_entries, ClientOffer, ClientShare, ShareFacts,
    CLIENT_SHARE_COMMANDS,
};
use super::window_action::WindowAction;
use super::BrowserWindow;
use crate::cloud_sync::{self, ClientMenu};

/// The sync client's section of the window's share window.
#[derive(Debug, Default)]
pub(crate) struct ShareClientState {
    /// How many questions were asked, or menus drawn, which numbers them.
    numbers: u64,
    /// The one the share window shows or waits for.
    shown: Option<ShownShareClient>,
}

impl ShareClientState {
    /// A number no question asked or menu drawn had before.
    fn next_number(&mut self) -> u64 {
        self.numbers = self.numbers.wrapping_add(1);
        self.numbers
    }
}

/// The sync client's section of an open share window.
#[derive(Debug)]
struct ShownShareClient {
    /// The number of its question.
    id: u64,
    /// The share window it is in.
    popover: glib::WeakRef<MenuPopover>,
    /// What the window lists, the client's section as drawn.
    facts: ShareFacts,
    /// The client's menu the rows show, and the number their targets
    /// carry: the only rows that run.
    drawn: Option<(u64, ClientMenu)>,
    /// The share window waits for the answer before it shows.
    popup_waits: bool,
}

impl BrowserWindow {
    /// Adds the action of the sync client's share options.
    pub(super) fn install_share_client_action(&self) {
        self.add_action_entries([text_action(
            WindowAction::ShareThroughClient,
            BrowserWindow::run_share_client_command,
        )]);
    }

    /// Adds the sync client's section to `facts`, what the share window
    /// `menu` is about to list, when a connected client syncs every file
    /// selected, and asks the client for its menu. Returns whether the
    /// window is to wait for the answer before it shows: it then shows
    /// itself once the answer is in, or after [`POPUP_WAIT`].
    pub(super) fn ask_share_client(&self, menu: &MenuPopover, facts: &mut ShareFacts) -> bool {
        self.imp().share_client.borrow_mut().shown = None;
        let Some((socket, first)) = self.share_client_path() else {
            return false;
        };
        let id = self.imp().share_client.borrow_mut().next_number();
        let window = self.downgrade();
        let Some(asked) = cloud_sync::ask_menu(&socket, std::slice::from_ref(&first), move |answer| {
            if let Some(window) = window.upgrade() {
                window.receive_share_client(id, answer);
            }
        }) else {
            return false;
        };
        let title = if asked.title.is_empty() {
            ox_core::i18n::gettext("Sync client")
        } else {
            asked.title
        };
        let number = self.imp().share_client.borrow_mut().next_number();
        let (offer, drawn) = match asked.recent {
            Some(recent) => (
                ClientOffer::Offered {
                    number,
                    items: recent.items.clone(),
                },
                Some((number, recent)),
            ),
            None => (ClientOffer::Waiting, None),
        };
        let client = ClientShare { title, offer };
        // A recent answer that offers nothing to share leaves the section
        // out, as a section with no row is.
        facts.client = (!client_share_items(&client, facts.files).is_empty()).then_some(client);
        let popup_waits = drawn.is_none() && !menu.is_visible();
        self.imp().share_client.borrow_mut().shown = Some(ShownShareClient {
            id,
            popover: menu.downgrade(),
            facts: facts.clone(),
            drawn,
            popup_waits,
        });
        if popup_waits {
            let window = self.downgrade();
            glib::timeout_add_local_once(POPUP_WAIT, move || {
                if let Some(window) = window.upgrade() {
                    window.popup_share_window(id);
                }
            });
        }
        popup_waits
    }

    /// The socket of the client that syncs every file selected, and the
    /// real path of the first, which it is asked about: only in a cloud
    /// folder of the active tab whose client is connected, never in the
    /// Recycle Bin, inside an archive, in Gallery, for a Recent row or for
    /// a file selected on Home.
    fn share_client_path(&self) -> Option<(PathBuf, PathBuf)> {
        if self.selected_home_file().is_some() {
            return None;
        }
        let folder_facts = self.command_facts().folder;
        if folder_facts.is_recycle_bin || folder_facts.is_zip || self.shows_gallery() {
            return None;
        }
        let (folder, socket) = self.active_cloud_client()?;
        let items = self.folder_pane().model().selected_items();
        let paths = items
            .iter()
            .map(|item| {
                (!super::context_menu::is_recent_row(item.entry()))
                    .then(|| folder.item_real_path(item))
                    .flatten()
            })
            .collect::<Option<Vec<PathBuf>>>()?;
        let first = paths.first()?.clone();
        cloud_sync::named_all(&socket, &paths).is_some().then_some((socket, first))
    }

    /// Keeps the client's answer `answer` to question `id`, if the share
    /// window still shows or waits for it, and draws it: before the
    /// window shows, by listing it, or leaving the section out when it
    /// offers nothing; after, in place of its grayed row.
    fn receive_share_client(&self, id: u64, answer: Option<ClientMenu>) {
        let (popover, waits, facts) = {
            let mut state = self.imp().share_client.borrow_mut();
            let number = state.next_number();
            let Some(shown) = state.shown.as_mut().filter(|shown| shown.id == id) else {
                return;
            };
            let Some(popover) = shown.popover.upgrade() else {
                return;
            };
            if shown.drawn.is_some() || (!shown.popup_waits && !popover.is_visible()) {
                return;
            }
            let files = shown.facts.files;
            let Some(client) = shown
                .facts
                .client
                .as_mut()
                .filter(|client| client.offer == ClientOffer::Waiting)
            else {
                return;
            };
            client.offer = match &answer {
                Some(menu) => ClientOffer::Offered {
                    number,
                    items: menu.items.clone(),
                },
                None => ClientOffer::Grayed(Grayed::NoAnswer),
            };
            if client_share_items(client, files).is_empty() {
                client.offer = ClientOffer::Grayed(Grayed::OffersNothing);
            }
            if let (ClientOffer::Offered { .. }, Some(menu)) = (&client.offer, answer) {
                shown.drawn = Some((number, menu));
            }
            if shown.popup_waits && matches!(client.offer, ClientOffer::Grayed(_)) {
                // Not shown yet: a section with nothing in it is left out.
                shown.facts.client = None;
            }
            (popover, shown.popup_waits, shown.facts.clone())
        };
        if waits {
            popover.set_entries(share_window_entries(&facts));
            centre_share_window(&popover);
            self.popup_share_window(id);
            return;
        }
        let Some(client) = &facts.client else {
            return;
        };
        let mut rows = client_share_items(client, facts.files).into_iter();
        let Some(first) = rows.next() else {
            return;
        };
        let rows: Vec<MenuItem> = std::iter::once(first.starting_section(&client.title))
            .chain(rows)
            .collect();
        match popover.replace_item_with_items(is_client_row, &rows) {
            Replacement::Replaced => centre_share_window(&popover),
            // The share window opens no submenu, so this is a window whose
            // rows are others now: the answer drawn nowhere runs nothing.
            Replacement::SubmenuOpen | Replacement::NoSuchItem => {
                self.imp().share_client.borrow_mut().shown = None;
            }
        }
    }

    /// Forgets the share window's sync client section once the window has
    /// closed and its chosen row, if any, has run (a menu closes before
    /// its item runs): a row of it, which is gone, then runs nothing, as
    /// through the action from elsewhere. A window opened again meanwhile
    /// keeps its own.
    pub(super) fn forget_share_client_when_idle(&self) {
        let Some(id) = self
            .imp()
            .share_client
            .borrow()
            .shown
            .as_ref()
            .map(|shown| shown.id)
        else {
            return;
        };
        let window = self.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(window) = window.upgrade() {
                let mut state = window.imp().share_client.borrow_mut();
                if state.shown.as_ref().is_some_and(|shown| shown.id == id) {
                    state.shown = None;
                }
            }
        });
    }

    /// Shows the share window that waited for question `id`'s answer, if
    /// it still waits.
    fn popup_share_window(&self, id: u64) {
        let popover = {
            let mut state = self.imp().share_client.borrow_mut();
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

    /// Runs a sync client's share option, named by `target`
    /// ([`super::context_menu::client_menu::command_target`]): sends its
    /// command to the client that offered it, for the one file it was
    /// offered for, if it is a share option of the menu the share window
    /// shows now, one file is shared and that file is still the one
    /// selected; anything else is refused.
    fn run_share_client_command(&self, target: &str) {
        let Some((number, index)) = parse_command_target(target) else {
            return;
        };
        let menu = {
            let state = self.imp().share_client.borrow();
            state
                .shown
                .as_ref()
                .filter(|shown| shown.facts.files == 1)
                .and_then(|shown| shown.drawn.as_ref())
                .filter(|(drawn, _)| *drawn == number)
                .map(|(_, menu)| menu.clone())
        };
        let Some(menu) = menu else {
            return;
        };
        let selected = self.share_client_path().map(|(_, first)| first);
        if self.folder_pane().model().selected_items().len() != 1
            || selected.as_deref() != menu.paths().first().map(PathBuf::as_path)
        {
            return;
        }
        let shares = menu
            .items
            .get(index)
            .is_some_and(|item| CLIENT_SHARE_COMMANDS.contains(&item.command.as_str()));
        if shares {
            cloud_sync::send_offered(&menu, index);
        }
    }
}
