// SPDX-License-Identifier: AGPL-3.0-only
//! "Press Enter to save" under a text field that saves on Enter only.
//!
//! What is typed into such a field is kept only once Enter saves it
//! (SET-023). The line under it says so while the text differs from the
//! saved one, and its room is kept while it says nothing, so nothing
//! under it moves. Escape shows the saved text again.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use ox_core::settings::Preferences;

use super::row::{ControlName, SettingRow};
use super::wrap_layout::UNDER_CONTROL;
use super::SettingsPage;
use crate::announcement::announce;

/// The line's words.
const PRESS_ENTER: &str = crate::i18n::message_id("Press Enter to save");

/// Puts `field`, which saves on Enter only, on `row`, named as `name`
/// says, with the line under it: "Press Enter to save" while the text
/// typed is not the `saved` one and could be saved, as `can_save` says of
/// it: the row itself tells what is wrong with it otherwise. Call it once
/// the field shows the preferences.
pub(super) fn add_field_saved_on_enter(
    page: &SettingsPage,
    row: &SettingRow,
    (field, name): (&gtk::Entry, ControlName),
    saved: impl Fn(&Preferences) -> String + Clone + 'static,
    can_save: impl Fn(&str) -> bool + Clone + 'static,
) {
    row.add_control(field, name);
    let hint = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["enter-hint", UNDER_CONTROL])
        .build();
    row.add_control(&hint, ControlName::OwnLabel);
    field
        .bind_property("visible", &hint, "visible")
        .sync_create()
        .build();

    let show = glib::clone!(
        #[weak]
        page,
        #[weak]
        field,
        #[weak]
        hint,
        #[strong]
        saved,
        #[strong]
        can_save,
        move || {
            let typed = field.text();
            let unsaved = typed != saved(&page.context().settings_data().preferences) && can_save(&typed);
            if unsaved != hint.text().is_empty() {
                return;
            }
            let text = if unsaved {
                ox_core::i18n::gettext(PRESS_ENTER)
            } else {
                String::new()
            };
            hint.set_text(&text);
            if unsaved {
                announce(&field, &text, gtk::AccessibleAnnouncementPriority::Medium);
            }
        }
    );
    field.connect_changed(glib::clone!(
        #[strong]
        show,
        move |_| show()
    ));
    // The saved text changes as Enter saves the text the field shows.
    page.follow_preferences(move |_| show());

    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        page,
        #[weak]
        field,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, modifiers| {
            let saved = saved(&page.context().settings_data().preferences);
            if key != gdk::Key::Escape || !modifiers.is_empty() || field.text() == saved {
                return glib::Propagation::Proceed;
            }
            field.set_text(&saved);
            field.set_position(-1);
            glib::Propagation::Stop
        }
    ));
    field.add_controller(keys);
}
