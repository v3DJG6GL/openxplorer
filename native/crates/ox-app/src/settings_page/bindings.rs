// SPDX-License-Identifier: AGPL-3.0-only
//! Controls bound to a preference: they show its current value, follow
//! changes made elsewhere and save the user's changes.
//!
//! Ports the `onchange` handlers of the Python settings page
//! (`fire('preferences', {...})` in `v2.0.0:desktop/ui/app.js`). A control shows
//! the preference as last read or saved, and follows changes made in
//! another window or by the Python app. Only a change the user makes is
//! saved: while the page shows the current values, the handlers stand by,
//! so showing a value never writes the settings file.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::settings::{Preferences, PreferencesUpdate};

use super::choice_list::ChoiceButton;
use super::fitting_choice::FittingChoice;
use super::parts;
use super::radio_cards::RadioCards;
use super::row::{ControlName, SettingRow};
use super::search::RowText;
use super::{SettingsPage, SharedHandler, FINISHED, MESSAGE};

/// One option of a drop-down or of segments: the value it stands for and
/// its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Choice<T: 'static> {
    /// The value saved when it is chosen.
    pub value: T,
    /// What the option shows.
    pub label: &'static str,
}

/// How a control reads one preference and saves a new value.
#[derive(Debug, Clone, Copy)]
pub(super) struct PreferenceBinding<T> {
    /// The preference's current value.
    pub read: fn(&Preferences) -> T,
    /// The settings change that saves `value`.
    pub write: fn(T) -> PreferencesUpdate,
}

impl SettingsPage {
    /// Shows the rows the preferences and the skin as they are now, and
    /// again whenever another window or the Python app changes them.
    pub(super) fn follow_shared_state(&self) {
        let context = self.context();
        let show = glib::clone!(
            #[weak(rename_to = page)]
            self,
            move || page.show_preferences_once_saved()
        );
        let places = context.connect_places_changed(show.clone());
        let text_size = context.skin().connect_text_size_changed(show);
        let mut handlers = self.imp().handlers.borrow_mut();
        handlers.push(SharedHandler {
            object: context.clone().upcast(),
            id: places,
        });
        handlers.push(SharedHandler {
            object: context.skin().clone().upcast(),
            id: text_size,
        });
    }

    /// Shows `message` in the window's message line, such as the outcome
    /// of a change to the default apps.
    pub(super) fn report(&self, message: &str) {
        self.emit_by_name::<()>(MESSAGE, &[&message]);
    }

    /// Shows in the window's message line that an action finished, such
    /// as "Settings exported to settings.json.", unless Settings asks to
    /// say nothing on success.
    pub(super) fn report_finished(&self, message: &str) {
        self.emit_by_name::<()>(FINISHED, &[&message]);
    }

    /// Runs `hook` each time Settings opens.
    pub(super) fn when_opened(&self, hook: impl Fn() + 'static) {
        self.imp().opened_hooks.borrow_mut().push(Box::new(hook));
    }

    /// Settings opened: reads what may have changed while it was closed.
    pub(super) fn refresh(&self) {
        self.show_current_preferences();
        for hook in self.imp().opened_hooks.borrow().iter() {
            hook();
        }
    }

    /// Saves `update` to the shared settings file. A failure leaves the
    /// change in this window and says so in the window's message line, as
    /// the Python app's text-size toast does.
    pub(super) fn save_preferences(&self, update: PreferencesUpdate) {
        let reply = self.save_failure_reply();
        self.context().update_preferences(update, reply);
    }

    /// Saves the update `change` makes of the preferences as the changes
    /// before it leave them, as [`Self::save_preferences`] does.
    pub(super) fn change_preferences(
        &self,
        change: impl FnOnce(&Preferences) -> PreferencesUpdate + Send + 'static,
    ) {
        let reply = self.save_failure_reply();
        self.context().change_preferences(change, reply);
    }

    /// Turns Pure Windows mode on or off, saying so in the window's
    /// message line when it could not be saved.
    pub(super) fn save_windows_mode(&self, on: bool) {
        let reply = self.save_failure_reply();
        self.context().set_windows_mode(on, reply);
    }

    /// Hears the outcome of a save, counted as pending until then, and
    /// shows a failure in the window's message line. A failed save sends
    /// no `places-changed`, so the last one to answer draws a redraw that
    /// waited for it.
    fn save_failure_reply(&self) -> impl FnOnce(Result<(), ox_core::settings::SettingsError>) + 'static {
        let pending = &self.imp().pending_saves;
        pending.set(pending.get() + 1);
        let page = self.downgrade();
        move |result| {
            let Some(page) = page.upgrade() else {
                return;
            };
            let pending = &page.imp().pending_saves;
            pending.set(pending.get().saturating_sub(1));
            let Err(error) = result else {
                return;
            };
            if pending.get() == 0 && page.imp().redraw_owed.get() {
                page.show_preferences_once_saved();
            }
            let message = ox_core::i18n::format_message(
                "Changed for this window, but could not be saved: {error}",
                &[("error", &error.to_string())],
            );
            page.emit_by_name::<()>(MESSAGE, &[&message]);
        }
    }

    /// Calls `follower` with the current preferences now and whenever they
    /// change, so its control shows them.
    pub(super) fn follow_preferences(&self, follower: impl Fn(&Preferences) + 'static) {
        let preferences = self.context().settings_data().preferences;
        self.while_showing_preferences(|| follower(&preferences));
        self.imp().followers.borrow_mut().push(Box::new(follower));
    }

    /// Shows the current preferences in every bound control once the
    /// page's saves are answered: a save's reply comes before the next
    /// one's, so redrawing at each would flip a control back through the
    /// choices the user made quickly, such as a held arrow key's.
    fn show_preferences_once_saved(&self) {
        let imp = self.imp();
        let waits = imp.pending_saves.get() > 0;
        imp.redraw_owed.set(waits);
        if !waits {
            self.show_current_preferences();
        }
    }

    /// Shows the current preferences in every bound control.
    pub(super) fn show_current_preferences(&self) {
        let preferences = self.context().settings_data().preferences;
        self.while_showing_preferences(|| {
            for follower in self.imp().followers.borrow().iter() {
                follower(&preferences);
            }
        });
    }

    /// Runs `show`, during which control changes are not the user's.
    pub(super) fn while_showing_preferences(&self, show: impl FnOnce()) {
        let showing = &self.imp().showing_preferences;
        let was_showing = showing.replace(true);
        show();
        showing.set(was_showing);
    }

    /// Whether a control changed because the user changed it, not because
    /// the page showed a value.
    pub(super) fn is_user_change(&self) -> bool {
        !self.imp().showing_preferences.get()
    }

    /// A switch showing the preference `binding` reads, which saves the
    /// user's changes.
    pub(super) fn preference_switch(&self, binding: PreferenceBinding<bool>) -> gtk::Switch {
        self.bound_switch(binding.read, move |_, on| (binding.write)(on))
    }

    /// A switch showing what `read` finds in the preferences, which saves
    /// the change `write` makes of the current preferences when the user
    /// turns it: for a value a [`PreferenceBinding`] cannot name alone,
    /// such as one entry of a list.
    pub(super) fn bound_switch(
        &self,
        read: impl Fn(&Preferences) -> bool + 'static,
        write: impl Fn(&Preferences, bool) -> PreferencesUpdate + Clone + Send + 'static,
    ) -> gtk::Switch {
        let switch = parts::switch();
        self.follow_preferences(glib::clone!(
            #[weak]
            switch,
            move |preferences| {
                let on = read(preferences);
                // Setting the value it has would end the slide of a switch
                // just clicked, which turns once it has slid.
                if switch.is_active() != on {
                    switch.set_active(on);
                }
            }
        ));
        switch.connect_active_notify(glib::clone!(
            #[weak(rename_to = page)]
            self,
            move |switch| {
                if page.is_user_change() {
                    let (write, on) = (write.clone(), switch.is_active());
                    page.change_preferences(move |preferences| write(preferences, on));
                }
            }
        ));
        switch
    }

    /// A row of `text` with a switch for the preference `binding` reads
    /// and saves: all a page needs for one more on/off setting, as
    /// `group.add_row(&page.switch_row(TEXT, binding))`.
    pub(super) fn switch_row(&self, text: RowText, binding: PreferenceBinding<bool>) -> SettingRow {
        let row = SettingRow::new(text);
        row.add_control(&self.preference_switch(binding), ControlName::RowTitle);
        row
    }

    /// A drop-down of `choices` showing the preference `binding` reads,
    /// which saves the option the user chooses.
    pub(super) fn preference_choice<T: Copy + PartialEq + Send + 'static>(
        &self,
        choices: &'static [Choice<T>],
        binding: PreferenceBinding<T>,
    ) -> gtk::MenuButton {
        self.bound_choice(choices, binding.read, move |_, value| (binding.write)(value))
    }

    /// A drop-down of `choices` showing what `read` finds in the
    /// preferences, which saves the change `write` makes of the current
    /// preferences for the option the user chooses: for a value a
    /// [`PreferenceBinding`] cannot name alone, such as one entry of a map.
    pub(super) fn bound_choice<T: Copy + PartialEq + Send + 'static>(
        &self,
        choices: &'static [Choice<T>],
        read: impl Fn(&Preferences) -> T + 'static,
        write: impl Fn(&Preferences, T) -> PreferencesUpdate + Clone + Send + 'static,
    ) -> gtk::MenuButton {
        let drop_down = ChoiceButton::new(&choice_labels(choices));
        self.bind_choices(&drop_down.choices, choices, read, write);
        drop_down.button
    }

    /// Segments of `choices`, for two to four short ones, showing the
    /// preference `binding` reads, which save the option the user chooses
    /// as the drop-down would.
    pub(super) fn preference_segments<T: Copy + PartialEq + Send + 'static>(
        &self,
        choices: &'static [Choice<T>],
        binding: PreferenceBinding<T>,
    ) -> RadioCards {
        let segments = RadioCards::segments(&choice_labels(choices));
        self.bind_choices(&segments, choices, binding.read, move |_, value| {
            (binding.write)(value)
        });
        segments
    }

    /// Segments of `choices`, or a drop-down of them where the row has no
    /// room for segments, reading and saving as [`Self::bound_choice`]
    /// does.
    pub(super) fn fitting_choice<T: Copy + PartialEq + Send + 'static>(
        &self,
        choices: &'static [Choice<T>],
        read: impl Fn(&Preferences) -> T + Clone + 'static,
        write: impl Fn(&Preferences, T) -> PreferencesUpdate + Clone + Send + 'static,
    ) -> FittingChoice {
        let segments = RadioCards::segments(&choice_labels(choices));
        self.bind_choices(&segments, choices, read.clone(), write.clone());
        FittingChoice::new(segments, self.bound_choice(choices, read, write))
    }

    /// Shows what `read` finds in the preferences in `control`, a
    /// drop-down's list, segments or cards, whose `selected` property is
    /// the position of the chosen option of `choices`, and saves the change
    /// `write` makes of the current preferences for the option the user
    /// chooses.
    pub(super) fn bind_choices<T: Copy + PartialEq + Send + 'static>(
        &self,
        control: &impl IsA<glib::Object>,
        choices: &'static [Choice<T>],
        read: impl Fn(&Preferences) -> T + 'static,
        write: impl Fn(&Preferences, T) -> PreferencesUpdate + Clone + Send + 'static,
    ) {
        let control = control.upcast_ref::<glib::Object>();
        self.follow_preferences(glib::clone!(
            #[weak]
            control,
            move |preferences| {
                let current = read(preferences);
                let position = choices.iter().position(|choice| choice.value == current);
                control.set_property(SELECTED, position_u32(position.unwrap_or_default()));
            }
        ));
        control.connect_notify_local(
            Some(SELECTED),
            glib::clone!(
                #[weak(rename_to = page)]
                self,
                move |control, _| {
                    if !page.is_user_change() {
                        return;
                    }
                    let selected = control.property::<u32>(SELECTED);
                    if let Some(chosen) = choices.get(selected as usize) {
                        let (write, value) = (write.clone(), chosen.value);
                        page.change_preferences(move |preferences| write(preferences, value));
                    }
                }
            ),
        );
    }
}

/// The property of a drop-down's list and of segments that holds the
/// position of the chosen option.
const SELECTED: &str = "selected";

/// What `choices` show, in the interface's language.
pub(super) fn choice_labels<T>(choices: &[Choice<T>]) -> Vec<String> {
    choices
        .iter()
        .map(|choice| ox_core::i18n::gettext(choice.label))
        .collect()
}

/// `position` in a list of a few options, as GTK counts them.
pub(super) fn position_u32(position: usize) -> u32 {
    u32::try_from(position).expect("a drop-down has a few options")
}
