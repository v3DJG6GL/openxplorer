// SPDX-License-Identifier: AGPL-3.0-only
//! A pinned folder renamed in the app stays pinned under its new name, in
//! its place in Quick access, as Windows 11 keeps a renamed pinned folder
//! pinned; a pin inside it follows too and keeps the label the user gave
//! it. Every name below is fictional.

use std::fs;

use gtk::prelude::*;

use ox_core::location::same_location;
use ox_core::settings::{BookmarkAction, BookmarkKind, BookmarkRequest, Settings};

use super::file_ops_support::{name_editor, open_dialog, select_names, text_field, wait_for_no_dialog};
use crate::test_support::harness::{wait_until, Fixture, TestWindow};

/// The Quick access rows the sidebar shows among `labels`, in its order.
fn shown_of(test: &TestWindow, labels: &[&str]) -> Vec<String> {
    test.window
        .sidebar()
        .labels()
        .into_iter()
        .filter(|shown| labels.contains(&shown.as_str()))
        .collect()
}

/// Rename… of a pinned folder moves its pin, and the pin of a folder in
/// it, to the new name in place; an unrelated pin stays.
///
/// parity: SIDE-005, OPS-008
#[gtk::test]
fn a_renamed_pinned_folder_stays_pinned_in_its_place() {
    let fixture = Fixture::standard();
    fs::create_dir_all(fixture.path("Plans/2026")).expect("fixture folders");
    let test = TestWindow::open(&fixture.uri());
    let plans = fixture.uri_of("Plans");
    let this_year = fixture.uri_of("Plans/2026");
    let documents = fixture.uri_of("Documents");
    let mut settings = Settings::open(test.settings_directory());
    for (uri, label) in [(&plans, ""), (&documents, "Docs"), (&this_year, "This year")] {
        settings
            .bookmark(
                BookmarkAction::Add,
                BookmarkKind::Pin,
                &BookmarkRequest::new(uri.as_str(), label),
            )
            .expect("the settings file takes a pin");
    }
    test.context.reload_settings();
    let labels = ["Plans", "Plans 2027", "Docs", "This year"];
    wait_until("the pins", || {
        shown_of(&test, &labels) == ["Plans", "Docs", "This year"]
    });

    test.activate("rename-folder", Some(&plans));
    let dialog = open_dialog(&test);
    assert_eq!(dialog.title_text(), "Rename");
    text_field(&dialog).set_text("Plans 2027");
    dialog.press("Save");
    wait_for_no_dialog(&test);

    wait_until("the folder to be renamed", || {
        fixture.path("Plans 2027/2026").is_dir()
    });
    wait_until("the pin to follow", || {
        shown_of(&test, &labels) == ["Plans 2027", "Docs", "This year"]
    });
    let pins = test.context.settings_data().pins;
    let uris: Vec<&str> = pins.iter().map(|pin| pin.uri.as_str()).collect();
    assert_eq!(pins.len(), 3, "{uris:?}");
    assert!(
        same_location(&pins[0].uri, &fixture.uri_of("Plans 2027")),
        "{uris:?}"
    );
    assert_eq!(pins[0].label, "Plans 2027");
    assert!(same_location(&pins[1].uri, &documents), "{uris:?}");
    assert!(
        same_location(&pins[2].uri, &fixture.uri_of("Plans 2027/2026")),
        "{uris:?}"
    );
    assert_eq!(pins[2].label, "This year");
}

/// A pinned folder whose name has brackets, which GIO and the settings
/// file escape differently, follows its rename too; Undo renames it back
/// and the pin goes back with it, and Redo forward again.
///
/// parity: SIDE-005, OPS-008
#[gtk::test]
fn a_pin_follows_a_bracketed_name_and_undo_and_redo() {
    let fixture = Fixture::standard();
    fs::create_dir_all(fixture.path("Plans (old)")).expect("fixture folder");
    let test = TestWindow::open(&fixture.uri());
    let old = fixture.uri_of("Plans (old)");
    Settings::open(test.settings_directory())
        .bookmark(
            BookmarkAction::Add,
            BookmarkKind::Pin,
            &BookmarkRequest::new(old.as_str(), ""),
        )
        .expect("the settings file takes a pin");
    test.context.reload_settings();
    let labels = ["Plans (old)", "Plans (new)"];
    wait_until("the pin", || shown_of(&test, &labels) == ["Plans (old)"]);

    test.activate("rename-folder", Some(&old));
    let dialog = open_dialog(&test);
    text_field(&dialog).set_text("Plans (new)");
    dialog.press("Save");
    wait_for_no_dialog(&test);
    wait_until("the folder to be renamed", || {
        fixture.path("Plans (new)").is_dir()
    });
    wait_until("the pin to follow", || {
        shown_of(&test, &labels) == ["Plans (new)"]
    });
    let pinned = || test.context.settings_data().pins[0].uri.clone();
    assert!(
        same_location(&pinned(), &fixture.uri_of("Plans (new)")),
        "{}",
        pinned()
    );

    test.activate("undo", None);
    wait_until("the folder to be named back", || {
        fixture.path("Plans (old)").is_dir()
    });
    wait_until("the pin to go back", || {
        shown_of(&test, &labels) == ["Plans (old)"]
    });
    assert!(same_location(&pinned(), &old), "{}", pinned());

    test.activate("redo", None);
    wait_until("the folder renamed again", || {
        fixture.path("Plans (new)").is_dir()
    });
    wait_until("the pin to follow again", || {
        shown_of(&test, &labels) == ["Plans (new)"]
    });
    assert_eq!(test.context.settings_data().pins.len(), 1);
}

/// Renaming several selected folders at once (F2, one name numbered for
/// each) moves each one's pin too, through the batch rename's record.
///
/// parity: SIDE-005, OPS-050
#[gtk::test]
fn pins_follow_several_folders_renamed_at_once() {
    let fixture = Fixture::standard();
    for name in ["Drawings", "Plans"] {
        fs::create_dir_all(fixture.path(name)).expect("fixture folder");
    }
    let test = TestWindow::open(&fixture.uri());
    let mut settings = Settings::open(test.settings_directory());
    for name in ["Drawings", "Plans"] {
        settings
            .bookmark(
                BookmarkAction::Add,
                BookmarkKind::Pin,
                &BookmarkRequest::new(fixture.uri_of(name).as_str(), ""),
            )
            .expect("the settings file takes a pin");
    }
    test.context.reload_settings();
    let labels = ["Drawings", "Plans", "Archive (1)", "Archive (2)"];
    wait_until("the pins", || shown_of(&test, &labels) == ["Drawings", "Plans"]);

    select_names(&test, &["Drawings", "Plans"]);
    test.activate("rename", None);
    let field = name_editor(&test);
    field.set_text("Archive");
    field.emit_activate();
    wait_until("the folders to be renamed", || {
        fixture.path("Archive (1)").is_dir() && fixture.path("Archive (2)").is_dir()
    });
    wait_until("the pins to follow", || {
        shown_of(&test, &labels) == ["Archive (1)", "Archive (2)"]
    });
    let pins = test.context.settings_data().pins;
    assert!(
        same_location(&pins[0].uri, &fixture.uri_of("Archive (1)")),
        "{pins:?}"
    );
    assert!(
        same_location(&pins[1].uri, &fixture.uri_of("Archive (2)")),
        "{pins:?}"
    );
}
