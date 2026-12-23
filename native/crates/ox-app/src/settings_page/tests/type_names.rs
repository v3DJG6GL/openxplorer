// SPDX-License-Identifier: AGPL-3.0-only
//! "Type names" (VIEW-087): the row saves the choice to `settings.json`,
//! short names unstored as the default, and the search finds it.

use gtk::prelude::*;
use ox_core::settings::TypeNames;

use super::{choices_of, SettingsTest};
use crate::test_support::harness::wait_until;

/// parity: VIEW-087
#[gtk::test]
fn the_type_names_row_saves_the_choice() {
    let settings = SettingsTest::open();
    let stored = || {
        std::fs::read_to_string(settings.test.settings_directory().join("settings.json")).unwrap_or_default()
    };
    let row = settings.row("Type names");
    assert_eq!(settings.saved_preferences().type_names, TypeNames::Short);

    choices_of(&row).choose_labelled("Windows");
    wait_until("Windows' names to be saved", || {
        settings.saved_preferences().type_names == TypeNames::Windows
    });
    assert!(stored().contains("\"typeNames\": \"windows\""), "{}", stored());

    choices_of(&row).choose_labelled("Short");
    wait_until("short names to be saved", || {
        settings.saved_preferences().type_names == TypeNames::Short
    });
    assert!(!stored().contains("typeNames"), "the default is not stored");

    for words in ["type names", "group by type"] {
        settings.page.search(words);
        assert!(row.get_visible(), "{words} finds it");
    }
}
