// SPDX-License-Identifier: AGPL-3.0-only
//! Changes made right after each other, the next while the last is still
//! being saved, are all kept where a setting holds several choices: the
//! folder views' options and the custom keyboard shortcuts.

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use ox_core::settings::{CustomShortcuts, PreferencesUpdate};

use super::{switch_of, SettingsTest};
use crate::settings_page::pages::{SettingsView, Subpage};
use crate::test_support::harness::{descendants, wait_until};
use crate::window::Dialog;

/// Three previews turned off at once are all off.
///
/// parity: VIEW-058
#[gtk::test]
fn view_options_changed_in_quick_succession_are_all_kept() {
    let settings = SettingsTest::open();
    for title in ["Pictures", "Videos", "Documents and other files"] {
        switch_of(&settings.row(title)).set_active(false);
    }
    settings.wait_for_saves();
    let options = settings.saved_preferences().view_options;
    assert!(
        !options.preview_pictures && !options.preview_videos && !options.preview_documents,
        "{options:?}"
    );
}

/// The keys of three commands cleared at once are all cleared, and all
/// back after Reset on each at once.
///
/// parity: CMD-043
#[gtk::test]
fn shortcuts_changed_in_quick_succession_are_all_kept() {
    let settings = SettingsTest::open();
    settings
        .page
        .show_view(SettingsView::Subpage(Subpage::KeyboardShortcuts));
    let buttons = |label: &str| {
        let buttons = descendants::<gtk::Button>(&settings.page).into_iter();
        let shown = buttons.filter(|button| button.label().as_deref() == Some(label));
        shown
            .filter(|button| button.is_mapped() && button.is_sensitive())
            .collect::<Vec<_>>()
    };
    let saved = || settings.saved_preferences().custom_shortcuts;
    wait_until("the commands to show", || buttons("Change…").len() > 3);

    for change in buttons("Change…").into_iter().take(3) {
        change.emit_clicked();
        press_backspace(&settings);
    }
    settings.wait_for_saves();
    assert_eq!(saved().len(), 3, "{:?}", saved());
    assert!(saved().values().all(Vec::is_empty));

    wait_until("the changed commands to offer Reset", || {
        buttons("Reset").len() == 3
    });
    for reset in buttons("Reset") {
        reset.emit_clicked();
    }
    settings.wait_for_saves();
    assert_eq!(saved(), CustomShortcuts::new());
}

/// Presses Backspace in the dialog that asks for a new shortcut.
fn press_backspace(settings: &SettingsTest) {
    let dialog = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|window| window.downcast::<Dialog>().ok())
        .find(|dialog| dialog.transient_for().as_ref() == Some(settings.test.window.upcast_ref()))
        .expect("the dialog is open");
    let controllers = dialog.observe_controllers();
    let taken = (0..controllers.n_items())
        .filter_map(|index| controllers.item(index).and_downcast::<gtk::EventControllerKey>())
        .any(|keys| {
            let backspace = gtk::gdk::Key::BackSpace;
            let none = gtk::gdk::ModifierType::empty();
            keys.emit_by_name::<bool>("key-pressed", &[&backspace.into_glib(), &0_u32, &none])
        });
    assert!(taken, "the dialog takes the key");
}

impl SettingsTest {
    /// Waits until every change made so far is saved: changes are saved in
    /// the order they are made, so one more is saved last.
    fn wait_for_saves(&self) {
        let saved = std::rc::Rc::new(std::cell::Cell::new(false));
        let heard = std::rc::Rc::clone(&saved);
        self.test
            .context
            .update_preferences(PreferencesUpdate::default(), move |result| {
                result.expect("the settings file takes the changes");
                heard.set(true);
            });
        wait_until("the changes to be saved", || saved.get());
    }
}
