// SPDX-License-Identifier: AGPL-3.0-only
//! A double-click or a middle-click on the empty space of the file view,
//! as KDE Dolphin offers the double-click: Settings › Files & folders ›
//! "Double-click on empty space" and "Middle-click on empty space" each
//! go up one folder (Alt+Up), select every item (Ctrl+A), open the
//! terminal in the folder shown (Shift+F4), paste into it (Ctrl+V), make
//! a new folder in it (Ctrl+Shift+N), refresh it (F5), go back (Alt+Left),
//! open it in a new tab, or run a command typed there with `{path}`
//! standing for it, as Dolphin's "Custom Command…". Each runs as its
//! command does, so a command that is off there (Paste with nothing to
//! paste, New folder in a read-only folder, Back with no history) does
//! nothing here either, and the terminal and the custom command do
//! nothing on a landing page. By default, and in Pure Windows mode,
//! both do nothing, as in Windows 11 File Explorer.
//!
//! GTK's own click gesture counts the presses, with the desktop's
//! double-click time and distance. Only two presses that are both on empty
//! space count: not on an item, the empty part of a details row (which
//! selects the row), a group's heading or the column titles, and neither a
//! double-click whose first press was on an item nor one held with Ctrl or
//! Shift, which change the selection instead. It runs the double-click
//! time after the second release, and not when a rubber band was drawn
//! from either press or another press, pane or location came since; a
//! single click on empty space still only clears the selection. Every view
//! of the file list (Details, List, the icon sizes, Tiles, Content and
//! Gallery) takes it, in folders and search results alike, and so does the
//! page of a search without results, beside its message.
//!
//! A middle-click acts on its release on the same empty space, where a
//! middle-click on a folder opens it in a tab; one held with Ctrl or
//! Shift does nothing there, as Shift chooses the tab's place for a
//! folder. While a name is edited in place, it only ends the edit and
//! keeps the typed name, as a primary click on empty space does.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use ox_core::settings::EmptySpaceAction;

use super::gestures::held_modifiers;
use super::window_action::WindowAction;
use super::BrowserWindow;

/// How many presses of the click GTK is counting, in a row from the
/// first, landed on empty space, given the press numbered `presses` and
/// whether it is `on_empty_space`: a run broken by a press elsewhere
/// counts none until a new click begins.
fn presses_on_empty_space(earlier: i32, presses: i32, on_empty_space: bool) -> i32 {
    if !on_empty_space {
        0
    } else if presses == 1 || earlier == presses - 1 {
        presses
    } else {
        0
    }
}

impl BrowserWindow {
    /// Gives `view` the double-click on its empty space that Settings
    /// chooses; `is_empty_space` says where that is.
    pub(super) fn attach_empty_space_double_click(
        &self,
        view: &gtk::Widget,
        is_empty_space: fn(&BrowserWindow, &gtk::Widget, f64, f64) -> bool,
    ) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        // The presses on empty space so far, and how many bands the window
        // had drawn at the first press. A band takes the press from the
        // gesture without GTK stopping its count, so a band between the
        // presses is told by the window's. The action runs the double-click
        // time after the second release, unless another press came since,
        // or another pane or location is shown by then: the views' other
        // gestures have finished with the presses. (The crash once seen
        // with Select all right after such a double-click came from
        // scrolling the icon grid before it was laid out, which the grid
        // now waits for; see `folder_view::grid::scroll_guard`, #582.)
        let on_empty_space = Rc::new(Cell::new(0_i32));
        let bands_at_first_press = Rc::new(Cell::new(0_u32));
        let presses_seen = Rc::new(Cell::new(0_u32));
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            view,
            #[strong]
            on_empty_space,
            #[strong]
            bands_at_first_press,
            #[strong]
            presses_seen,
            move |click, presses, x, y| {
                presses_seen.set(presses_seen.get().wrapping_add(1));
                if presses == 1 {
                    bands_at_first_press.set(window.imp().bands_drawn.get());
                }
                let plain = !held_modifiers(click)
                    .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
                let empty = plain && is_empty_space(&window, &view, x, y);
                on_empty_space.set(presses_on_empty_space(on_empty_space.get(), presses, empty));
            }
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            view,
            move |_, presses, x, y| {
                let both_on_empty_space = presses == 2 && on_empty_space.get() == 2;
                let no_band = window.imp().bands_drawn.get() == bands_at_first_press.get();
                if !(both_on_empty_space && no_band && is_empty_space(&window, &view, x, y)) {
                    return;
                }
                let press = presses_seen.get();
                let pane = window.folder_pane().clone();
                let location = window.current_uri();
                let wait = u64::try_from(view.settings().gtk_double_click_time()).unwrap_or(0);
                let (window, view) = (window.downgrade(), view.downgrade());
                let presses_seen = presses_seen.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(wait), move || {
                    let (Some(window), Some(view)) = (window.upgrade(), view.upgrade()) else {
                        return;
                    };
                    let unchanged = presses_seen.get() == press
                        && *window.folder_pane() == pane
                        && window.current_uri() == location;
                    if unchanged {
                        window.run_empty_space_action(EmptySpaceClick::Double, &view);
                    }
                });
            }
        ));
        view.add_controller(click);
    }

    /// Whether (`x`, `y`) in `view` is empty space a double-click or a
    /// middle-click there acts on: blank space, but not the empty part of
    /// a details row, whose double-click opens the row, and nothing while
    /// a dialog is in front or item clicks are paused after a drag.
    pub(super) fn is_empty_space_to_double_click(&self, view: &gtk::Widget, x: f64, y: f64) -> bool {
        !self.dialog_in_front()
            && !self.are_item_clicks_paused()
            && self.is_blank_space(view, x, y)
            && !self.is_beside_item(view, x, y)
    }

    /// Runs the middle-click on empty space that Settings chooses, for a
    /// release by `click` at (`x`, `y`) in `view`, when `is_empty_space`
    /// says that is empty space and neither Ctrl nor Shift is held.
    pub(super) fn middle_click_on_empty_space(
        &self,
        click: &gtk::GestureClick,
        view: &gtk::Widget,
        (x, y): (f64, f64),
        is_empty_space: fn(&BrowserWindow, &gtk::Widget, f64, f64) -> bool,
    ) {
        let plain = !held_modifiers(click)
            .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
        if !plain || !is_empty_space(self, view, x, y) {
            return;
        }
        // A name being edited keeps what was typed, as a click elsewhere
        // keeps it: the click ends the edit, as a primary click on empty
        // space does, and does nothing more, so the rename, which may ask
        // a question first, is not cut short by going elsewhere.
        if self.is_editing_a_name() {
            self.folder_pane().focus_view();
            return;
        }
        self.run_empty_space_action(EmptySpaceClick::Middle, view);
    }

    /// Runs what Settings chooses for `click` on empty space, as its
    /// command runs from `view`'s folder: nothing for a command that is
    /// off there.
    fn run_empty_space_action(&self, click: EmptySpaceClick, view: &gtk::Widget) {
        let preferences = self.context().settings_data().preferences;
        let (choice, command) = match click {
            EmptySpaceClick::Double => (
                preferences.empty_space_double_click,
                preferences.empty_space_double_click_command,
            ),
            EmptySpaceClick::Middle => (
                preferences.empty_space_middle_click,
                preferences.empty_space_middle_click_command,
            ),
        };
        let action = match choice {
            EmptySpaceAction::Nothing => return,
            EmptySpaceAction::GoUp => WindowAction::Up,
            EmptySpaceAction::SelectAll => WindowAction::SelectAll,
            EmptySpaceAction::OpenTerminal => WindowAction::OpenTerminal,
            EmptySpaceAction::Paste => WindowAction::Paste,
            EmptySpaceAction::NewFolder => WindowAction::NewFolder,
            EmptySpaceAction::Refresh => WindowAction::Refresh,
            EmptySpaceAction::Back => WindowAction::Back,
            EmptySpaceAction::NewTab => {
                if let Some(uri) = self.current_uri() {
                    WindowAction::OpenTab.activate_from(view, Some(&uri.to_variant()));
                }
                return;
            }
            EmptySpaceAction::CustomCommand => {
                self.run_command_in_folder(command);
                return;
            }
        };
        action.activate_from(view, None);
    }
}

/// The click on empty space an action is chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmptySpaceClick {
    /// "Double-click on empty space".
    Double,
    /// "Middle-click on empty space".
    Middle,
}
