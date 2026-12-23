// SPDX-License-Identifier: AGPL-3.0-only
//! The file organizer in the window: "…" offers Organize folder… in a local
//! folder, a rule that asks suggests a run when its folder opens, and
//! neither shows once Settings' "File organizer rules" is off, as Pure
//! Windows mode sets it.

use std::time::{Duration, SystemTime};

use gtk::prelude::*;
use ox_core::ops::organizer::{
    ConflictChoice, OrganizePreview, OrganizerRule, PlannedAction, RuleAction, RuleCondition,
};
use ox_core::settings::PreferencesUpdate;

use super::command_bar::menu_of;
use crate::test_support::harness::{wait_for_frames, wait_until, Fixture, TestWindow};

const ORGANIZE: &str = "Organize folder…";

/// Writes `name` into the fixture, last modified a day ago.
fn write_old(fixture: &Fixture, name: &str) {
    let path = fixture.path(name);
    std::fs::write(&path, name).expect("written");
    let file = std::fs::File::options().write(true).open(&path).expect("opened");
    file.set_modified(SystemTime::now() - Duration::from_hours(24))
        .expect("dated");
}

/// parity: ORG-001
#[gtk::test]
fn the_organizer_is_offered_and_suggested_only_where_asked_and_never_in_pure_windows_mode() {
    let fixture = Fixture::empty();
    std::fs::create_dir(fixture.path("Documents")).expect("made");
    write_old(&fixture, "report.pdf");
    write_old(&fixture, "draft.pdf.crdownload");
    let rule = OrganizerRule {
        id: "documents".into(),
        name: "Documents".into(),
        enabled: true,
        source_folder: fixture.uri(),
        match_all: true,
        conditions: vec![RuleCondition::Extension {
            extensions: "pdf, crdownload".into(),
        }],
        action: RuleAction::MoveTo {
            folder: fixture.uri_of("Documents"),
        },
        conflict: ConflictChoice::Skip,
        suggest_on_open: true,
    };
    let test = TestWindow::open_prepared(&fixture.uri(), |context| {
        context.save_organizer_rules(vec![rule]).expect("saved");
    });
    wait_for_frames(&test.window, 3);
    let offers = || {
        menu_of(&test, "See more")
            .row_labels()
            .iter()
            .any(|row| row == ORGANIZE)
    };
    let bar = test.window.organizer_bar().bar.clone();

    assert!(offers(), "{:?}", menu_of(&test, "See more").row_labels());
    wait_until("the suggestion", || bar.is_visible());
    assert_eq!(
        test.window.organizer_bar().text.text(),
        "1 file matches your organizer rules",
        "the unfinished download is not counted"
    );

    test.change_preferences(&PreferencesUpdate {
        file_organizer: Some(false),
        ..PreferencesUpdate::default()
    });

    wait_until("the suggestion to go", || !bar.is_visible());
    assert!(!offers(), "{:?}", menu_of(&test, "See more").row_labels());
    assert!(fixture.path("report.pdf").exists(), "nothing moved by itself");

    // On again, the menu offers it; Dismiss hides the bar for the folder.
    test.change_preferences(&PreferencesUpdate {
        file_organizer: Some(true),
        ..PreferencesUpdate::default()
    });
    wait_until("the suggestion again", || bar.is_visible());
    assert!(offers());
    test.activate("dismiss-organizer-suggestion", None);
    assert!(!bar.is_visible());
    crate::test_support::harness::wait_for(Duration::from_millis(300));
    assert!(!bar.is_visible(), "dismissed for this folder");
    assert!(fixture.path("report.pdf").exists());
}

/// A run that numbered a file, as its name met that of another, lists it.
///
/// parity: ORG-001, XFER-002
#[gtk::test]
fn the_organizer_lists_what_got_a_number() {
    let fixture = Fixture::empty();
    let action = |folder: &str| {
        std::fs::create_dir(fixture.path(folder)).expect("made");
        let name = format!("{folder}/plan.pdf");
        write_old(&fixture, &name);
        let facts = std::fs::metadata(fixture.path(&name)).expect("read");
        let modified = facts.modified().expect("dated");
        let modified = modified.duration_since(SystemTime::UNIX_EPOCH).expect("a date");
        PlannedAction {
            source_uri: fixture.uri_of(&name),
            name: "plan.pdf".into(),
            rule_id: "documents".into(),
            rule_name: "Documents".into(),
            moves: true,
            destination_folder: fixture.uri_of("Documents"),
            new_folders: Vec::new(),
            conflict: false,
            conflict_choice: ConflictChoice::Skip,
            size: facts.len(),
            modified: i64::try_from(modified.as_secs()).ok(),
        }
    };
    let preview = OrganizePreview {
        folder: fixture.uri(),
        actions: vec![action("Downloads"), action("Scans")],
        ..OrganizePreview::default()
    };
    std::fs::create_dir(fixture.path("Documents")).expect("made");
    let test = TestWindow::open(&fixture.uri());

    let window = test.window.clone();
    glib::spawn_future_local(async move { window.run_organizer_preview(&preview).await });

    let dialog = test.wait_for_dialog("the list");
    assert_eq!(dialog.title(), "Some items were renamed");
    assert!(fixture.path("Documents/plan (2).pdf").exists());
}
