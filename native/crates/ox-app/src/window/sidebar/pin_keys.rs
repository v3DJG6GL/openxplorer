// SPDX-License-Identifier: AGPL-3.0-only
//! The file keys on a navigation pane row that has the keyboard, and on a
//! Home Quick access tile (SIDE-014).
//!
//! A pin's menus have no Cut, Rename or Delete, as Windows 11's have none
//! (owner's check, 2026-12-20): a pin reads as the pin, and the folder is
//! renamed or deleted in the file list. Its keys follow: Ctrl+X, F2,
//! Delete and Shift+Delete, or the keys the user gave those commands, do
//! nothing on a focused pin, as in Windows 11, where F2 and Delete do
//! nothing on a selected pin in the navigation pane (the owner's check,
//! 2026-12-20; Shift+Delete and Ctrl+X follow them). Ctrl+C copies the
//! pinned folder and Ctrl+V pastes into it, as the pin's Copy and Paste
//! do. On every other row of the navigation pane (This PC, Home, Network,
//! Gallery, a drive, the Recycle Bin, a share) the four keys do nothing
//! either: none of them reaches the window, whose Cut, Rename and Delete
//! would act on the file list's selection behind the pane.
//! [`PIN_KEYS`] is the one table that decides what each key does on a
//! pin, in the navigation pane and on Home's tiles alike.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::entries::RowTarget;
use super::Sidebar;
use crate::window::shortcut_registry::{add_live_shortcuts, command_keys};
use crate::window::window_action::WindowAction;
use crate::window::BrowserWindow;

/// A command, by its detailed name, and its default keys.
pub(in crate::window) type FolderKeys = (&'static str, &'static [&'static str]);

/// What the keys of `command`, one of [`PIN_KEYS`]' commands, run on the
/// file a Home Favorites or Recent row stands for (HOME-036): Copy, Cut,
/// Rename, Delete and Delete permanently; `None` for Paste, which a row
/// leaves to the window.
pub(in crate::window) fn file_row_action(command: &str) -> Option<WindowAction> {
    match command {
        "win.copy" => Some(WindowAction::CopyFolder),
        "win.cut" => Some(WindowAction::CutFolder),
        "win.rename" => Some(WindowAction::RenameFolder),
        "win.trash" => Some(WindowAction::TrashFolder),
        "win.delete-permanently" => Some(WindowAction::DeleteFolder),
        _ => None,
    }
}

/// The keys on a focused Quick access pin, by the command whose keys they
/// are, with what each runs on the pinned folder: `None` is nothing, as
/// Windows 11 does nothing on F2 and Delete there (the owner's check,
/// 2026-12-20). `Some(WindowAction::RenameFolder)` beside F2 would have F2
/// rename the pinned folder. Copy runs only where the pin's menu has Copy
/// (not on a share's root) and Paste only where it has Paste (something
/// to paste, a folder that takes it); otherwise the key does nothing.
pub(in crate::window) const PIN_KEYS: [(FolderKeys, Option<WindowAction>); 6] = [
    (("win.cut", &["<Control>x"]), None),
    (("win.rename", &["F2"]), None),
    // Ctrl+D is Explorer's other Delete key (CMD-036).
    (("win.trash", &["Delete", "KP_Delete", "<Control>d"]), None),
    (
        ("win.delete-permanently", &["<Shift>Delete", "<Shift>KP_Delete"]),
        None,
    ),
    (
        ("win.copy", &["<Control>c", "<Control>Insert"]),
        Some(WindowAction::CopyFolder),
    ),
    (
        ("win.paste", &["<Control>v", "<Shift>Insert"]),
        Some(WindowAction::PasteIntoFolder),
    ),
];

/// What the keys of `command` run on the pinned folder `uri` now
/// ([`PIN_KEYS`]), in the navigation pane and on a Home tile alike: `None`
/// is nothing.
pub(in crate::window) fn pin_key_action(
    command: &str,
    uri: &str,
    window: Option<&BrowserWindow>,
) -> Option<WindowAction> {
    PIN_KEYS
        .iter()
        .find(|((name, _), _)| *name == command)
        .and_then(|(_, action)| *action)
        .filter(|action| pin_allows(*action, uri, window))
}

/// Whether `action`, one of [`PIN_KEYS`]' commands, can run on the
/// pinned folder `uri` now, as the pin's menu offers it.
fn pin_allows(action: WindowAction, uri: &str, window: Option<&BrowserWindow>) -> bool {
    match action {
        WindowAction::CopyFolder => !ox_core::location::is_smb_share_root(uri),
        WindowAction::PasteIntoFolder => window.is_some_and(|window| window.can_paste_into(uri)),
        _ => true,
    }
}

/// What a focused row of the navigation pane is, for its keys.
enum FocusedRow {
    /// A Quick access pin, by its folder's location.
    Pin(String),
    /// Any other row.
    Other,
}

impl Sidebar {
    /// Has the file keys on a row of `list` that has the keyboard do what
    /// [`PIN_KEYS`] says on a pin, and Cut, Rename and Delete's keys do
    /// nothing on any other row, and go no further, so the window's own
    /// commands never act on the file list's selection from there. Copy
    /// and Paste's keys go on to the window from a row that is no pin.
    pub(super) fn keep_folder_keys_off_pins(&self, list: &gtk::ListBox) {
        let shortcuts = gtk::ShortcutController::new();
        for ((command, own), action) in PIN_KEYS {
            let run = gtk::CallbackAction::new(glib::clone!(
                #[weak(rename_to = sidebar)]
                self,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, _| {
                    let uri = match sidebar.focused_row() {
                        None => return glib::Propagation::Proceed,
                        Some(FocusedRow::Pin(uri)) => uri,
                        // Cut, Rename and Delete stop here; Copy and
                        // Paste act as they did.
                        Some(FocusedRow::Other) if action.is_some() => return glib::Propagation::Proceed,
                        Some(FocusedRow::Other) => return glib::Propagation::Stop,
                    };
                    let window = sidebar.root().and_downcast::<BrowserWindow>();
                    if let Some(action) = pin_key_action(command, &uri, window.as_ref()) {
                        action.activate_from(&sidebar, Some(&uri.to_variant()));
                    }
                    glib::Propagation::Stop
                }
            ));
            add_live_shortcuts(&shortcuts, move || command_keys(command, own), &run);
        }
        list.add_controller(shortcuts);
    }

    /// The row of the navigation pane that has the keyboard, if one has.
    fn focused_row(&self) -> Option<FocusedRow> {
        let row = self.list().focus_child().and_downcast::<gtk::ListBoxRow>()?;
        let index = usize::try_from(row.index()).ok()?;
        let entries = self.imp().entries.borrow();
        let entry = entries.get(index)?;
        Some(match &entry.target {
            RowTarget::Location(uri) if entry.pinned => FocusedRow::Pin(uri.clone()),
            _ => FocusedRow::Other,
        })
    }
}
