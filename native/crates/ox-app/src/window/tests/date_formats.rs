// SPDX-License-Identifier: AGPL-3.0-only
//! Date and time formats (LOOK-026): patterns chosen in Settings show at
//! once in the Date modified column and in Properties, and Pure Windows
//! mode puts the regional formats back.
//!
//! The tests run under `LC_ALL=C.UTF-8`, so "the region" is the C locale;
//! the regional formats themselves are tested in ox-core
//! (`format/date_formats.rs`).

use gtk::glib;
use gtk::prelude::*;
use ox_core::format::{set_date_formats, DateFormats};
use ox_core::settings::PreferencesUpdate;

use super::item_dialogs::{general, value_after};
use super::view_styles::change_preferences;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{wait_until, Fixture, TestWindow};

/// Puts the regional formats back when a test ends, also when it fails,
/// as the formats are the process's.
struct RegionFormats;

impl Drop for RegionFormats {
    fn drop(&mut self) {
        set_date_formats(&DateFormats::default());
    }
}

/// Today written with the `strftime` `pattern`.
fn today(pattern: &str) -> String {
    glib::DateTime::now_local()
        .and_then(|now| now.format(pattern))
        .expect("today")
        .to_string()
}

/// A custom short date shows in the Date modified column of an open
/// window at once, the column widening for a long one; a custom long date
/// and time show in Properties; Pure Windows mode puts the regional
/// formats back.
///
/// parity: LOOK-026
#[gtk::test]
fn custom_formats_show_at_once_and_pure_windows_mode_restores_the_region() {
    let _region = RegionFormats;
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details();
    let dates = || details.cell_texts(SortColumn::Modified, 4);
    let region_date = today("%m/%d/%Y");
    assert!(
        dates().iter().all(|date| date.starts_with(&region_date)),
        "the C locale's short date: {:?}",
        dates()
    );
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let default_width = modified.fixed_width();

    change_preferences(
        &test,
        &PreferencesUpdate {
            short_date_format: Some("dddd, d. MMMM yyyy '(SD)'".to_owned()),
            long_date_format: Some("'LD' yyyy-MM-dd".to_owned()),
            long_time_format: Some("HH'h'mm".to_owned()),
            ..PreferencesUpdate::default()
        },
    );
    let custom_date = today("%A, %-d. %B %Y (SD)");
    wait_until("the custom short date in the column", || {
        dates().iter().all(|date| date.starts_with(&custom_date))
    });
    assert!(
        modified.fixed_width() > default_width,
        "a long pattern widens the column at its default: {} > {default_width}",
        modified.fixed_width()
    );

    super::file_ops_support::select_names(&test, &["Notes 2.txt"]);
    test.activate("properties", None);
    let window = test.wait_for_properties("Notes 2 Properties");
    let general = general(&window);
    let modified_text = value_after(&general, "Modified:").expect("a Modified row");
    assert!(
        modified_text.starts_with(&format!("LD {}, ", today("%Y-%m-%d"))),
        "{modified_text}"
    );
    assert!(
        modified_text.contains('h'),
        "the custom long time: {modified_text}"
    );
    window.close();

    test.context.set_windows_mode(true, |result| {
        result.expect("Pure Windows mode is saved");
    });
    wait_until("the regional formats again", || {
        dates().iter().all(|date| date.starts_with(&region_date))
    });
    let preferences = test.context.settings_data().preferences;
    assert_eq!(preferences.date_formats(), DateFormats::default());
    assert_eq!(modified.fixed_width(), default_width, "back to the default width");
}
