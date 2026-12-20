// SPDX-License-Identifier: AGPL-3.0-only
//! A middle-click on the empty space of the file view, as Settings › Files
//! & folders › "Middle-click on empty space" chooses: nothing, as in
//! Windows 11, or one of the double-click's actions, a custom command
//! among them. A middle-click on a folder still opens it in a tab. The
//! clicks come from a real pointer on check.py's private display, so the
//! views' own gestures take their part as they do for the user; the
//! terminal and the command are recorded, never started.

use std::ffi::OsString;
use std::fs;
use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use ox_core::location::{file_uri, same_location};
use ox_core::settings::{EmptySpaceAction, PreferencesUpdate};

use super::file_ops_support::{is_renaming_in_place, name_editor};
use super::right_drag::{blank_on_screen, item_on_screen, PROBE};
use super::selection::show_view;
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::folder_pane::PanePage;

/// Longer than the double-click time, so a click never joins the last.
const APART: Duration = Duration::from_millis(700);

/// The views tried: Details and an icon size that leaves blank space
/// below the standard folder's items.
const VIEWS: [&str; 2] = ["details", "medium"];

/// Saves `choice` for a middle-click on empty space.
fn choose(test: &TestWindow, choice: EmptySpaceAction) {
    test.change_preferences(&PreferencesUpdate {
        empty_space_middle_click: Some(choice),
        ..PreferencesUpdate::default()
    });
}

/// Middle-clicks at `at` on the screen, apart from any earlier click.
fn middle_click(pointer: &mut Pointer, at: (i32, i32)) {
    wait_for(APART);
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Middle);
}

/// Gives the window time to run whatever the click started.
fn settle() {
    wait_for(Duration::from_millis(300));
}

/// Whether the window shows the folder `uri`.
fn shows(test: &TestWindow, uri: &str) -> bool {
    test.window
        .current_uri()
        .is_some_and(|current| same_location(&current, uri))
}

/// With the default choice a middle-click on empty space does nothing:
/// the folder, the selection and the tabs stay, as in Windows 11.
///
/// parity: VIEW-077
#[gtk::test]
fn a_middle_click_on_empty_space_does_nothing_by_default() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    let preferences = test.window.context().settings_data().preferences;
    assert_eq!(preferences.empty_space_middle_click, EmptySpaceAction::Nothing);
    for view in VIEWS {
        show_view(&test, view);
        test.select_named("Notes 2.txt");
        let blank = blank_on_screen(&mut pointer, &test);
        middle_click(&mut pointer, blank);
        settle();
        assert!(shows(&test, &fixture.uri()), "{view}: the folder stays");
        assert_eq!(
            test.selected_names(),
            ["Notes 2.txt"],
            "{view}: the selection stays"
        );
        assert_eq!(test.window.tab_count(), 1, "{view}: no tab opens");
    }
}

/// Select all, Go up one folder, Back, Open in new tab, New folder and
/// Paste each run as their commands do, in Details and the icon views; a
/// middle-click held with Ctrl or Shift does nothing.
///
/// parity: VIEW-077
#[gtk::test]
fn a_middle_click_on_empty_space_runs_the_chosen_action() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    let above = file_uri(fixture.root().parent().expect("the fixture has a parent"));
    let all_selected = || {
        let (names, selected) = (test.names(), test.selected_names());
        !names.is_empty() && selected.len() == names.len()
    };

    choose(&test, EmptySpaceAction::SelectAll);
    for view in VIEWS {
        show_view(&test, view);
        test.window.folder_model().select_only(0);
        let blank = blank_on_screen(&mut pointer, &test);
        for held in [gdk::Key::Control_L, gdk::Key::Shift_L] {
            pointer.hold_key(held);
            middle_click(&mut pointer, blank);
            pointer.let_go_key(held);
            settle();
            assert_eq!(
                test.selected_names().len(),
                1,
                "{view}: {held:?} held does nothing"
            );
        }
        middle_click(&mut pointer, blank);
        wait_until("every item to be selected", all_selected);
    }

    choose(&test, EmptySpaceAction::GoUp);
    for view in VIEWS {
        show_view(&test, view);
        let at = blank_on_screen(&mut pointer, &test);
        middle_click(&mut pointer, at);
        wait_until("the folder above", || shows(&test, &above));
        test.activate("back", None);
        wait_until("the folder again", || shows(&test, &fixture.uri()));
        test.wait_for_listing("the folder's items");
    }

    choose(&test, EmptySpaceAction::Back);
    test.activate("go-to", Some(&fixture.uri_of("Documents")));
    wait_until("Documents", || shows(&test, &fixture.uri_of("Documents")));
    test.wait_for_listing("Documents");
    wait_for_frames(&test.window, 3);
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    wait_until("the folder before Documents", || shows(&test, &fixture.uri()));
    test.wait_for_listing("the folder's items");

    choose(&test, EmptySpaceAction::NewTab);
    show_view(&test, "details");
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    wait_until("a second tab", || test.window.tab_count() == 2);
    assert!(shows(&test, &fixture.uri()), "the new tab shows the folder");
    test.activate("close-tab", None);
    wait_until("one tab again", || test.window.tab_count() == 1);
    test.wait_for_listing("the folder's items");

    choose(&test, EmptySpaceAction::NewFolder);
    show_view(&test, "details");
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    wait_until("a new folder", || fixture.path("New folder").is_dir());
    // Leave its name as it is.
    pointer.tap_key(gdk::Key::Escape);
    settle();

    choose(&test, EmptySpaceAction::Paste);
    test.select_named("Notes 2.txt");
    test.activate("copy", None);
    test.activate("go-to", Some(&fixture.uri_of("Documents")));
    wait_until("Documents", || shows(&test, &fixture.uri_of("Documents")));
    test.wait_for_listing("Documents");
    wait_for_frames(&test.window, 3);
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    wait_until("the pasted copy", || {
        fixture.path("Documents/Notes 2.txt").is_file()
    });
}

/// A middle-click on a folder still opens it in a background tab, one on
/// a file, or beside a file's name in Details, does nothing, whatever is
/// chosen for empty space.
///
/// parity: VIEW-077, TAB-020
#[gtk::test]
fn a_middle_click_on_an_item_is_not_on_empty_space() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    choose(&test, EmptySpaceAction::GoUp);
    show_view(&test, "details");
    wait_for_frames(&test.window, 3);

    let at = item_on_screen(&mut pointer, &test, "Notes 2.txt");

    middle_click(&mut pointer, at);
    settle();
    assert!(shows(&test, &fixture.uri()), "a file is no empty space");
    assert_eq!(test.window.tab_count(), 1);

    let pane = test.window.folder_pane();
    let view = pane.input_widget();
    let row = pane
        .owners()
        .file_cell_at(test.position_of("Notes 2.txt"), &view)
        .expect("the row is on screen")
        .compute_bounds(&view)
        .expect("the row is laid out");
    let beside = (
        f64::from(view.width()) - 60.0,
        f64::from(row.y() + row.height() / 2.0),
    );
    assert!(test.window.is_blank_space(&view, beside.0, beside.1));
    let at = screen_point(&mut pointer, &view, beside, PROBE);
    middle_click(&mut pointer, at);
    settle();
    assert!(shows(&test, &fixture.uri()), "beside a file's name is its row");

    let at = item_on_screen(&mut pointer, &test, "Documents");

    middle_click(&mut pointer, at);
    wait_until("a tab for Documents", || test.window.tab_count() == 2);
    assert!(shows(&test, &fixture.uri()), "the tab opens behind");
}

/// Open in Terminal opens the terminal in the folder shown, and a custom
/// command runs there with `{path}` as the folder's path inside one
/// argument, whatever the folder's name holds; an empty command says
/// where to type one. Both are recorded, never started.
///
/// parity: VIEW-077
#[gtk::test]
fn the_terminal_and_a_custom_command_run_in_the_folder_shown() {
    let fixture = Fixture::standard();
    let name = "it's \"odd\" $(here)";
    fs::create_dir(fixture.path(name)).expect("a fixture folder");
    fs::write(fixture.path(&format!("{name}/inside.txt")), b"x").expect("a fixture file");
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri_of(name));
    test.context.record_runs();
    test.wait_for_listing("the folder");
    wait_for_frames(&test.window, 3);

    choose(&test, EmptySpaceAction::OpenTerminal);
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    wait_until("the terminal", || !test.context.recorded_runs().is_empty());
    let terminal = test.context.recorded_runs().remove(0);
    let opened = terminal.strip_prefix("terminal: ").expect("a terminal");
    assert!(same_location(opened, &fixture.uri_of(name)), "{terminal}");

    test.change_preferences(&PreferencesUpdate {
        empty_space_middle_click: Some(EmptySpaceAction::CustomCommand),
        empty_space_middle_click_command: Some(
            "'/opt/example/my tool' --dir {path} \"two words\" {path}".to_owned(),
        ),
        ..PreferencesUpdate::default()
    });
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    wait_until("the command", || test.context.recorded_runs().len() == 2);
    let folder = fs::canonicalize(fixture.path(name)).expect("the folder");
    let arguments = [
        OsString::from("/opt/example/my tool"),
        OsString::from("--dir"),
        folder.clone().into_os_string(),
        OsString::from("two words"),
        folder.clone().into_os_string(),
    ];
    assert_eq!(
        test.context.recorded_runs()[1],
        format!("{}: {:?}", folder.display(), arguments.as_slice())
    );

    // Refused before anything runs: {path} inside a shell's code, a
    // program given relative to the folder, and no command at all.
    for (command, message) in [
        ("sh -c \"cd {path} && make\"", "as a word of its own"),
        ("sh -c {path}", "cannot be the code"),
        ("./build.sh {path}", "a relative path"),
        ("", "Type the command to run"),
    ] {
        test.change_preferences(&PreferencesUpdate {
            empty_space_middle_click_command: Some(command.to_owned()),
            ..PreferencesUpdate::default()
        });
        test.window.show_message("");
        let at = blank_on_screen(&mut pointer, &test);
        middle_click(&mut pointer, at);
        wait_until(message, || test.window.shown_message().contains(message));
    }
    assert_eq!(test.context.recorded_runs().len(), 2, "nothing more ran");
}

/// The page of a search without matches takes the middle-click too,
/// beside its message.
///
/// parity: VIEW-077
#[gtk::test]
fn a_middle_click_goes_up_from_a_search_without_matches() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    choose(&test, EmptySpaceAction::GoUp);
    test.wait_for_listing("the folder");
    test.window.search_box().entry().set_text("zzz-no-such-item");
    wait_until("the no-matches page", || {
        !test.window.is_loading() && test.window.folder_pane().page() == Some(PanePage::Empty)
    });
    wait_for_frames(&test.window, 3);
    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    let above = file_uri(fixture.root().parent().expect("the fixture has a parent"));
    wait_until("the folder above the search", || shows(&test, &above));
}

/// While a name is edited in place, a middle-click on empty space keeps
/// the typed name, as a click elsewhere does in Windows: it ends the edit
/// and does nothing more, so "Go up" does not leave the rename behind.
///
/// parity: VIEW-077
#[gtk::test]
fn a_middle_click_while_renaming_keeps_the_typed_name() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    choose(&test, EmptySpaceAction::GoUp);
    show_view(&test, "details");
    test.wait_for_listing("the folder");
    test.select_named("Notes 2.txt");
    test.activate("rename", None);
    // The editor leaves out the extension, which Windows hides.
    name_editor(&test).set_text("Renamed by a click");
    wait_for_frames(&test.window, 3);

    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);

    wait_until("the typed name", || {
        fixture.path("Renamed by a click.txt").is_file()
    });
    wait_until("the edit to end", || !is_renaming_in_place(&test));
    settle();
    assert!(!fixture.path("Notes 2.txt").exists());
    assert!(shows(&test, &fixture.uri()), "the folder stays");

    let at = blank_on_screen(&mut pointer, &test);
    middle_click(&mut pointer, at);
    let above = file_uri(fixture.root().parent().expect("the fixture has a parent"));
    wait_until("the folder above", || shows(&test, &above));
}
