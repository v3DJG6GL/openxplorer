// SPDX-License-Identifier: AGPL-3.0-only
//! Files & folders > Date and time formats: the field of a custom pattern.

use gtk::prelude::*;

use super::{choices_of, wait_until, SettingRow, SettingsTest};
use crate::test_support::harness::RegionFormats;

/// The pattern field of a format's row, and the line under it.
fn pattern_controls(row: &SettingRow) -> (gtk::Entry, gtk::Label) {
    let controls = row.controls();
    let field = controls
        .iter()
        .find_map(|control| control.clone().downcast::<gtk::Entry>().ok());
    let sample = controls
        .iter()
        .filter(|control| control.has_css_class("date-format-sample"))
        .find_map(|control| control.clone().downcast::<gtk::Label>().ok());
    (
        field.expect("the row has a pattern field"),
        sample.expect("the row has an example"),
    )
}

/// A typed pattern shows today in it, or why it cannot be used, but only
/// Enter saves it, and only a valid one. What is typed without Enter is
/// not kept, as in the other text fields of Settings: the field shows the
/// saved pattern again, or the region's, once a setting changes.
///
/// parity: LOOK-026
#[gtk::test]
fn a_custom_pattern_is_saved_on_enter_only() {
    let _region = RegionFormats;
    let settings = SettingsTest::open();
    let row = settings.row("Short date");
    let (field, sample) = pattern_controls(&row);
    let saved = || settings.saved_preferences().short_date_format;
    // Another setting saved, which shows every setting again.
    let change_long_date = |position: u32| {
        let before = settings.saved_preferences().long_date_format;
        choices_of(&settings.row("Long date")).set_selected(position);
        wait_until("the long date to be saved", || {
            settings.saved_preferences().long_date_format != before
        });
    };
    assert!(!field.get_visible(), "no field while the region is followed");

    choices_of(&row).choose_labelled("Custom…");
    assert!(field.get_visible(), "the field shows for Custom…");
    let region = field.text();
    assert!(!region.is_empty(), "it starts at the region's pattern");

    // Typed and left without Enter.
    field.grab_focus();
    field.set_text("yyyy.MM.dd");
    assert!(sample.text().starts_with("Example: "), "{}", sample.text());
    change_long_date(1);
    assert_eq!(saved(), "", "typing alone saves nothing");
    wait_until("the field to show the region's pattern", || {
        field.text() == region
    });

    field.set_text("yyyy.MM.dd");
    field.emit_activate();
    wait_until("the pattern to be saved", || saved() == "yyyy.MM.dd");
    assert_eq!(field.text(), "yyyy.MM.dd");
    assert_eq!(choices_of(&row).chosen_label(), "Custom…");

    // A pattern that cannot be used stays, marked, with the reason.
    field.set_text("yyyy 'open");
    field.emit_activate();
    assert!(field.has_css_class("error") && sample.has_css_class("error"));
    assert_eq!(field.text(), "yyyy 'open");

    // The settings page left with it, then another setting changed.
    settings
        .page
        .emit_by_name::<()>(crate::settings_page::BACK_TO_FILES, &[]);
    change_long_date(0);
    assert_eq!(saved(), "yyyy.MM.dd", "the saved pattern is kept");
    wait_until("the field to show the saved pattern", || {
        field.text() == "yyyy.MM.dd"
    });
    assert!(!field.has_css_class("error") && !sample.has_css_class("error"));
}
