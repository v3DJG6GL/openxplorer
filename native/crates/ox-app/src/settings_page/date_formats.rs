// SPDX-License-Identifier: AGPL-3.0-only
//! Files & folders > Date and time formats: the short date, long date,
//! short time and long time, as Windows' Region > "Change formats" sets
//! them (LOOK-026).
//!
//! Each row's drop-down offers "Follow region", the default and Pure
//! Windows mode's choice, which writes dates as the desktop's regional
//! format (`LC_TIME`) does and shows today in it; variants of the region's
//! pattern; and "Custom…", which shows a field for a pattern in Windows'
//! syntax (`dd.MM.yyyy`, `dddd, d. MMMM yyyy`, `HH:mm`). Under a typed
//! pattern the row shows today written with it, or why it cannot be used,
//! and only a valid pattern is saved: shortly after typing stops, on
//! Enter, and when the page is left. Every window writes its dates again
//! at once.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use ox_core::format::FormatKind;
use ox_core::settings::{Preferences, PreferencesUpdate};

use super::choice_list::ChoiceButton;
use super::group::SettingsGroup;
use super::row::{ControlName, RowLayout, SettingRow};
use super::search::RowText;
use super::SettingsPage;

/// How long typing must pause before a valid pattern is saved.
const SAVE_AFTER: std::time::Duration = std::time::Duration::from_millis(600);

const SHORT_DATE: RowText = RowText {
    title: "Short date",
    description: "Dates in the file list, tooltips and dialogs. Follow region uses your desktop's \
                  region format, as Windows does.",
    keywords: "short date format pattern region regional locale lc_time day month year dd mm yyyy \
               date modified column custom",
};

const LONG_DATE: RowText = RowText {
    title: "Long date",
    description: "Dates with the weekday in Properties.",
    keywords: "long date format pattern region regional locale weekday month name properties custom",
};

const SHORT_TIME: RowText = RowText {
    title: "Short time",
    description: "Times in the file list, tooltips and dialogs.",
    keywords: "short time format pattern clock 24-hour 12-hour am pm hh mm region custom",
};

const LONG_TIME: RowText = RowText {
    title: "Long time",
    description: "Times with seconds in Properties.",
    keywords: "long time format pattern clock seconds 24-hour 12-hour am pm region custom",
};

/// The row text of each format.
const fn row_text(kind: FormatKind) -> RowText {
    match kind {
        FormatKind::ShortDate => SHORT_DATE,
        FormatKind::LongDate => LONG_DATE,
        FormatKind::ShortTime => SHORT_TIME,
        FormatKind::LongTime => LONG_TIME,
    }
}

/// The pattern of `kind` in `preferences`; empty follows the region.
fn stored(preferences: &Preferences, kind: FormatKind) -> &str {
    match kind {
        FormatKind::ShortDate => &preferences.short_date_format,
        FormatKind::LongDate => &preferences.long_date_format,
        FormatKind::ShortTime => &preferences.short_time_format,
        FormatKind::LongTime => &preferences.long_time_format,
    }
}

/// The change that saves `pattern` as the format of `kind`.
fn update_for(kind: FormatKind, pattern: &str) -> PreferencesUpdate {
    let pattern = Some(pattern.to_owned());
    match kind {
        FormatKind::ShortDate => PreferencesUpdate {
            short_date_format: pattern,
            ..PreferencesUpdate::default()
        },
        FormatKind::LongDate => PreferencesUpdate {
            long_date_format: pattern,
            ..PreferencesUpdate::default()
        },
        FormatKind::ShortTime => PreferencesUpdate {
            short_time_format: pattern,
            ..PreferencesUpdate::default()
        },
        FormatKind::LongTime => PreferencesUpdate {
            long_time_format: pattern,
            ..PreferencesUpdate::default()
        },
    }
}

/// What the drop-down of one format offers.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FormatChoice {
    /// The regional format.
    Region,
    /// A pattern, in Windows' syntax.
    Preset(String),
    /// A pattern the user types.
    Custom,
}

/// The "Date and time formats" group.
pub(super) fn date_formats_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::pgettext(
        "settings group",
        "Date and time formats",
    ));
    for kind in FormatKind::ALL {
        group.add_row(&format_row(page, kind));
    }
    group
}

/// The drop-down's options for `kind`, and their labels: "Follow region
/// (26.11.2026)", each preset with today in it, and "Custom…".
fn options_for(kind: FormatKind) -> (Vec<FormatChoice>, Vec<String>) {
    let mut options = vec![FormatChoice::Region];
    let mut labels = vec![ox_core::i18n::format_message(
        "Follow region ({sample})",
        &[("sample", &ox_core::format::region_sample(kind))],
    )];
    for preset in ox_core::format::format_presets(kind) {
        let Ok(sample) = ox_core::format::pattern_sample(&preset, kind) else {
            continue;
        };
        labels.push(ox_core::i18n::format_message(
            "{pattern} ({sample})",
            &[("pattern", &preset), ("sample", &sample)],
        ));
        options.push(FormatChoice::Preset(preset));
    }
    options.push(FormatChoice::Custom);
    labels.push(ox_core::i18n::gettext("Custom…"));
    (options, labels)
}

/// One format's row: the drop-down, and for Custom… the pattern's field
/// with today written in it or why it cannot be used.
fn format_row(page: &SettingsPage, kind: FormatKind) -> SettingRow {
    let row = SettingRow::new(row_text(kind));
    let (options, labels) = options_for(kind);
    let options = Rc::new(options);
    let drop_down = ChoiceButton::new(&labels);
    row.add_control(&drop_down.button, ControlName::RowTitle);
    let (field, sample) = pattern_widgets(kind);
    row.add_control(&field, ControlName::OwnLabel);
    row.add_control(&sample, ControlName::OwnLabel);
    row.set_roomy_layout(RowLayout::ControlsBelow);
    let editor = Rc::new(PatternEditor {
        kind,
        field: field.downgrade(),
        sample: sample.downgrade(),
        pending: RefCell::new(None),
        custom_chosen: Cell::new(false),
        seen: RefCell::new(String::new()),
    });
    let list = drop_down.choices;
    page.follow_preferences(glib::clone!(
        #[weak]
        list,
        #[strong]
        editor,
        #[strong]
        options,
        move |preferences| {
            let pattern = stored(preferences, kind);
            let chosen = editor.option_for(pattern, &options);
            let position = options
                .iter()
                .position(|option| *option == chosen)
                .unwrap_or_default();
            list.set_selected(u32::try_from(position).unwrap_or_default());
            editor.show(&chosen, pattern);
        }
    ));
    list.connect_selected_notify(glib::clone!(
        #[weak]
        page,
        #[strong]
        editor,
        #[strong]
        options,
        move |list| {
            if !page.is_user_change() {
                return;
            }
            let Some(chosen) = options.get(list.selected() as usize) else {
                return;
            };
            editor.cancel_pending();
            editor.custom_chosen.set(*chosen == FormatChoice::Custom);
            match chosen {
                FormatChoice::Region => page.save_preferences(update_for(kind, "")),
                FormatChoice::Preset(pattern) => page.save_preferences(update_for(kind, pattern)),
                FormatChoice::Custom => {
                    // The field starts at the pattern shown until now; the
                    // choice changes nothing until a pattern is typed.
                    let current = page.context().settings_data().preferences;
                    let pattern = match stored(&current, kind) {
                        "" => ox_core::format::region_pattern(kind),
                        own => own.to_owned(),
                    };
                    // Showing it is not the user typing it.
                    page.while_showing_preferences(|| editor.show(&FormatChoice::Custom, &pattern));
                    if let Some(field) = editor.field.upgrade() {
                        field.grab_focus();
                    }
                }
            }
        }
    ));
    connect_field(page, &field, &editor);
    row
}

/// The field for a custom pattern of `kind`, hidden until Custom… is
/// chosen, and the line under it.
fn pattern_widgets(kind: FormatKind) -> (gtk::Entry, gtk::Label) {
    let field = gtk::Entry::builder()
        .width_chars(14)
        .max_width_chars(28)
        .max_length(i32::try_from(ox_core::format::MAX_PATTERN_CHARS).unwrap_or(i32::MAX))
        .valign(gtk::Align::Center)
        .visible(false)
        .css_classes(["date-format-pattern"])
        .build();
    field.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::format_message(
        "{format} pattern",
        &[("format", &ox_core::i18n::gettext(row_text(kind).title))],
    ))]);
    let sample = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .css_classes(["date-format-sample"])
        .build();
    field.update_relation(&[gtk::accessible::Relation::DescribedBy(&[sample.upcast_ref()])]);
    (field, sample)
}

/// Saves what the user types in `field`: once typing pauses, on Enter, and
/// when the field goes away with a save still waiting.
fn connect_field(page: &SettingsPage, field: &gtk::Entry, editor: &Rc<PatternEditor>) {
    field.connect_changed(glib::clone!(
        #[weak]
        page,
        #[strong]
        editor,
        move |_| {
            if page.is_user_change() {
                editor.typed(&page);
            }
        }
    ));
    field.connect_activate(glib::clone!(
        #[weak]
        page,
        #[strong]
        editor,
        move |_| editor.save_now(&page)
    ));
    field.connect_unmap(glib::clone!(
        #[weak]
        page,
        #[strong]
        editor,
        move |_| {
            if editor.pending.borrow().is_some() {
                editor.save_now(&page);
            }
        }
    ));
}

/// The field of one format's custom pattern and what it shows. It holds
/// its widgets weakly, as their handlers hold it.
#[derive(Debug)]
struct PatternEditor {
    /// The format the row sets.
    kind: FormatKind,
    /// The pattern being typed.
    field: glib::WeakRef<gtk::Entry>,
    /// Today written with the pattern, or why it cannot be used.
    sample: glib::WeakRef<gtk::Label>,
    /// The save waiting for typing to pause.
    pending: RefCell<Option<glib::SourceId>>,
    /// Whether the user chose Custom…, which stays chosen while the saved
    /// pattern is the one it saw, also a preset's or none.
    custom_chosen: Cell<bool>,
    /// The saved pattern the row last showed or saved.
    seen: RefCell<String>,
}

impl PatternEditor {
    /// The option that shows `pattern`: Follow region for none, the preset
    /// that is it, else Custom…; Custom… also while the user chose it.
    fn option_for(&self, pattern: &str, options: &[FormatChoice]) -> FormatChoice {
        let unchanged = self.seen.replace(pattern.to_owned()) == pattern;
        if self.custom_chosen.get() && unchanged {
            return FormatChoice::Custom;
        }
        self.custom_chosen.set(false);
        if pattern.is_empty() {
            return FormatChoice::Region;
        }
        let preset = FormatChoice::Preset(pattern.to_owned());
        if options.contains(&preset) {
            preset
        } else {
            FormatChoice::Custom
        }
    }

    /// Shows the field for Custom… with `pattern` and today in it, and
    /// hides it for the other options.
    fn show(&self, chosen: &FormatChoice, pattern: &str) {
        let (Some(field), Some(sample)) = (self.field.upgrade(), self.sample.upgrade()) else {
            return;
        };
        let custom = *chosen == FormatChoice::Custom;
        field.set_visible(custom);
        sample.set_visible(custom);
        if !custom {
            return;
        }
        if field.text() != pattern && self.pending.borrow().is_none() {
            field.set_text(pattern);
        }
        self.show_sample();
    }

    /// Shows today written with the typed pattern, or why it cannot be
    /// used, marking the field as an error. Returns the valid pattern.
    fn show_sample(&self) -> Option<String> {
        let (field, sample) = (self.field.upgrade()?, self.sample.upgrade()?);
        let pattern = field.text().to_string();
        match ox_core::format::pattern_sample(&pattern, self.kind) {
            Ok(text) => {
                sample.set_text(&ox_core::i18n::format_message(
                    "Example: {sample}",
                    &[("sample", &text)],
                ));
                sample.remove_css_class("error");
                field.remove_css_class("error");
                Some(pattern)
            }
            Err(error) => {
                sample.set_text(&error.message());
                sample.add_css_class("error");
                field.add_css_class("error");
                None
            }
        }
    }

    /// The user typed: shows the example and saves a valid pattern once
    /// typing pauses.
    fn typed(self: &Rc<Self>, page: &SettingsPage) {
        self.cancel_pending();
        if self.show_sample().is_none() {
            return;
        }
        let editor = Rc::downgrade(self);
        let page = page.downgrade();
        let source = glib::timeout_add_local_once(SAVE_AFTER, move || {
            let (Some(editor), Some(page)) = (editor.upgrade(), page.upgrade()) else {
                return;
            };
            editor.pending.replace(None);
            editor.save(&page);
        });
        self.pending.replace(Some(source));
    }

    /// Saves a valid typed pattern at once.
    fn save_now(&self, page: &SettingsPage) {
        self.cancel_pending();
        self.save(page);
    }

    /// Saves the typed pattern if it is valid and differs from the saved
    /// one.
    fn save(&self, page: &SettingsPage) {
        let Some(pattern) = self.show_sample() else {
            return;
        };
        let preferences = page.context().settings_data().preferences;
        if stored(&preferences, self.kind) != pattern {
            self.custom_chosen.set(true);
            self.seen.replace(pattern.clone());
            page.save_preferences(update_for(self.kind, &pattern));
        }
    }

    /// Forgets a save waiting for typing to pause.
    fn cancel_pending(&self) {
        if let Some(source) = self.pending.take() {
            source.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each format saves its own key, and the region is an empty pattern.
    #[test]
    fn each_format_saves_its_own_key() {
        let mut preferences = Preferences::default();
        for (kind, pattern) in
            FormatKind::ALL
                .into_iter()
                .zip(["dd.MM.yy", "d. MMMM yyyy", "H:mm", "H:mm:ss"])
        {
            preferences.apply(&update_for(kind, pattern));
            assert_eq!(stored(&preferences, kind), pattern);
        }
        preferences.apply(&update_for(FormatKind::ShortDate, ""));
        assert_eq!(preferences.short_date_format, "");
        assert_eq!(preferences.long_date_format, "d. MMMM yyyy");
    }
}
