// SPDX-License-Identifier: AGPL-3.0-only
//! "Press Enter to save" under the text fields of Settings that save on
//! Enter only.

use gtk::gdk;
use gtk::prelude::*;
use ox_core::settings::EmptySpaceAction;

use super::{choices_of, wait_until, SettingRow, SettingsTest};
use crate::settings_page::pages::{Category, SettingsView};
use crate::test_support::harness::{capture, descendants, wait_for_frames, RegionFormats, ThemeGuard};
use crate::test_support::pointer::Pointer;

/// The text field of `row`.
fn field_of(row: &SettingRow) -> gtk::Entry {
    let fields = descendants::<gtk::Entry>(row);
    fields.into_iter().next().expect("the row has a text field")
}

/// The line under the field of `row`.
fn hint_of(row: &SettingRow) -> gtk::Label {
    let lines = descendants::<gtk::Label>(row);
    lines
        .into_iter()
        .find(|line| line.has_css_class("enter-hint"))
        .expect("the row has a line under its field")
}

/// Settings with a command for a middle-click and a pattern for the short
/// date chosen, whose fields show then.
fn with_custom_choices() -> SettingsTest {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Middle-click on empty space")).choose_labelled("Custom command…");
    choices_of(&settings.row("Short date")).choose_labelled("Custom…");
    // A setting saved shows every setting again, so also the fields.
    wait_until("the choice to be saved", || {
        settings.saved_preferences().empty_space_middle_click == EmptySpaceAction::CustomCommand
    });
    settings
}

/// While the text typed differs from the saved one the line under the
/// field says "Press Enter to save", and nothing on the page moves for it.
/// It goes as the saved text is typed again, on Escape, which shows the
/// saved text, and on Enter.
///
/// parity: SET-023
#[gtk::test]
fn the_line_shows_until_enter_escape_or_the_saved_text() {
    let _region = RegionFormats;
    let settings = with_custom_choices();
    let folder = settings.fixture.path("Documents");
    let folder = folder.to_str().expect("a UTF-8 path");
    let mut keys = Pointer::connect();
    for (category, title, typed) in [
        (
            Category::FilesAndFolders,
            "Middle-click on empty space",
            "code {path}",
        ),
        (Category::FilesAndFolders, "Short date", "yyyy.MM.dd"),
        (Category::General, "Open OpenXplorer to", folder),
    ] {
        settings.page.show_view(SettingsView::Category(category));
        let row = settings.row(title);
        let (field, hint) = (field_of(&row), hint_of(&row));
        wait_until("the field to show", || field.is_mapped());
        wait_for_frames(&settings.test.window, 3);
        let shows = || hint.text() == "Press Enter to save";
        let (saved, height) = (field.text(), row.height());
        assert!(field.grab_focus(), "{title}");
        assert_eq!(hint.text(), "", "{title}: nothing typed");

        field.set_text(&typed[..typed.len() - 1]);
        assert!(shows(), "{title}: from the first change on");
        field.set_text(typed);
        assert!(shows(), "{title}: while the text differs");
        wait_for_frames(&settings.test.window, 3);
        assert_eq!(row.height(), height, "{title}: its room was kept");
        let (above, below) = (field.compute_bounds(&row), hint.compute_bounds(&row));
        let (above, below) = above.zip(below).expect("laid out");
        assert!(
            below.y() >= above.y() + above.height(),
            "{title}: under the field"
        );
        assert!(
            below.y() < above.y() + above.height() + 8.0,
            "{title}: right under it"
        );
        assert!((below.x() - above.x()).abs() < 1.0, "{title}: at its start");

        field.set_text(&saved);
        assert_eq!(hint.text(), "", "{title}: the saved text again");

        field.set_text(typed);
        keys.tap_key(gdk::Key::Escape);
        wait_until("Escape to show the saved text", || field.text() == saved);
        assert_eq!(hint.text(), "", "{title}: Escape");

        field.set_text(typed);
        assert!(shows(), "{title}");
        keys.tap_key(gdk::Key::Return);
        wait_until("Enter to save", || {
            field.text() == typed && hint.text().is_empty()
        });
    }
    let saved = settings.saved_preferences();
    assert_eq!(saved.empty_space_middle_click_command, "code {path}");
    assert_eq!(saved.short_date_format, "yyyy.MM.dd");
    assert!(saved
        .startup_folder
        .is_some_and(|saved| saved.ends_with("/Documents")));
}

/// A pattern that cannot be used says why beside its field, and not that
/// Enter saves it.
///
/// parity: SET-023
#[gtk::test]
fn a_wrong_pattern_says_what_is_wrong_instead() {
    let _region = RegionFormats;
    let settings = with_custom_choices();
    let row = settings.row("Short date");
    let (field, hint) = (field_of(&row), hint_of(&row));
    let reason = || {
        let lines = descendants::<gtk::Label>(&row);
        lines.into_iter().any(|line| line.has_css_class("error"))
    };
    field.set_text("yyyy.MM.dd");
    assert!(!hint.text().is_empty() && !reason());

    field.set_text("yyyy 'open");
    assert!(hint.text().is_empty() && reason());
    field.set_text("yyyy.MM");
    assert!(!hint.text().is_empty() && !reason());
}

/// Between a narrow and a wide window the command's field is on a second
/// line, and the row is high enough for it.
///
/// parity: SET-023
#[gtk::test]
fn a_row_is_high_enough_for_its_second_line() {
    let settings = with_custom_choices();
    settings
        .page
        .show_view(SettingsView::Category(Category::FilesAndFolders));
    let row = settings.row("Middle-click on empty space");
    for width in [900, 1000, 1100, 1300] {
        resize(&settings, width);
        let slot = field_of(&row).parent().expect("the row's controls");
        let (needed, ..) = slot.measure(gtk::Orientation::Vertical, slot.width());
        assert!(slot.height() >= needed, "{width}: {} of {needed}", slot.height());
    }
}

/// Resizes the window to `width` pixels and waits until it is laid out.
fn resize(settings: &SettingsTest, width: i32) {
    let window = &settings.test.window;
    window.set_default_size(width, 720);
    wait_until("the new width", || (window.width() - width).abs() <= 8);
    wait_for_frames(window, 3);
}

/// Scrolls the page so that `row` is in the middle of what shows.
fn scroll_to_middle(row: &SettingRow) {
    let page = row
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
        .expect("a page scrolls");
    let place = row.compute_bounds(&page).expect("the row is laid out");
    let past = f64::from(place.y() + place.height() / 2.0) - f64::from(page.height()) / 2.0;
    let adjustment = page.vadjustment();
    adjustment.set_value(adjustment.value() + past);
}

/// Pictures of the fields for review, saved when
/// `$OX_NATIVE_CAPTURE_DIR` is set.
#[gtk::test]
fn pictures_of_the_enter_hint() {
    if std::env::var_os("OX_NATIVE_CAPTURE_DIR").is_none() {
        return;
    }
    let _region = RegionFormats;
    let _theme = ThemeGuard::keep();
    let settings = with_custom_choices();
    let window = &settings.test.window;
    let command = field_of(&settings.row("Middle-click on empty space"));
    command.set_text("code {path}");
    command.emit_activate();
    let cases = [
        (
            "command",
            Category::FilesAndFolders,
            "Middle-click on empty space",
            "code --new-window {path}",
            None,
        ),
        (
            "date",
            Category::FilesAndFolders,
            "Short date",
            "yyyy.MM.dd",
            Some("yyyy 'open"),
        ),
        (
            "folder",
            Category::General,
            "Open OpenXplorer to",
            "/home/you/Projects",
            None,
        ),
    ];
    for theme in ["light", "dark"] {
        settings.test.activate("theme", Some(theme));
        for width in [1400, 1000, 670, 480] {
            // The window's own minimum is 670 pixels.
            window.set_size_request(width.min(670), -1);
            resize(&settings, width);
            for (name, category, title, typed, wrong) in cases {
                settings.page.show_view(SettingsView::Category(category));
                let row = settings.row(title);
                let field = field_of(&row);
                let saved = field.text();
                let states = [
                    ("unchanged", Some(saved.as_str())),
                    ("changed", Some(typed)),
                    ("wrong", wrong),
                ];
                for (state, text) in states {
                    let Some(text) = text else { continue };
                    field.set_text(text);
                    field.grab_focus();
                    field.set_position(-1);
                    wait_for_frames(window, 20);
                    scroll_to_middle(&row);
                    wait_for_frames(window, 3);
                    capture(window, &format!("{name}-{state}-{width}-{theme}.png"));
                }
                field.set_text(&saved);
            }
        }
    }
}
