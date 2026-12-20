// SPDX-License-Identifier: AGPL-3.0-only
//! A Quick access pin's menus and keys, in the navigation pane and on
//! Home, as Windows 11's (owner's check of a local and an SMB pin,
//! 2026-12-20): the strip has Copy, and Paste only while there is
//! something to paste, never Cut, Rename or Delete, whose keys leave the
//! pinned folder (and the file list's selection) alone; the app's own
//! Edit… comes after Unpin from Quick access in the compact menu while
//! the menus list the app's own commands, and never in Pure Windows
//! mode. Every name below is fictional.

use std::fs;

use gtk::prelude::*;
use ox_core::settings::PreferencesUpdate;

use super::file_ops_support::{dialog_over, is_renaming_in_place};
use super::home_page::open_quick_access_on_home;
use super::recent_rows::copied_uris;
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Pointer};
use crate::window::home_page;
use crate::window::menu_popover::MenuPopover;

/// A window on the fixture with its folder `name` made and pinned.
fn with_pin(name: &str) -> (Fixture, TestWindow) {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path(name)).expect("fixture subfolder");
    let test = TestWindow::open(&fixture.uri());
    test.activate("pin-location", Some(&fixture.uri_of(name)));
    wait_until("the pin", || {
        test.window.sidebar().labels().contains(&name.to_owned())
    });
    (fixture, test)
}

/// The compact menu of the pin labelled `label`, once it shows.
fn pin_menu(test: &TestWindow, label: &str) -> MenuPopover {
    wait_until("the pin's menu", || {
        let menu = test.window.sidebar().right_click_row(label);
        let shown = menu.is_visible()
            && menu
                .row_labels()
                .first()
                .is_some_and(|first| first == "Open in new tab");
        if !shown {
            menu.popdown();
        }
        shown
    });
    let menu = test.window.sidebar().right_click_row(label);
    wait_for_frames(&test.window, 3);
    menu
}

/// The rows and the strip of the compact menu of the pin `label`.
fn pin_menu_labels(test: &TestWindow, label: &str) -> (Vec<String>, Vec<String>) {
    let menu = pin_menu(test, label);
    let shown = (menu.row_labels(), menu.strip_labels());
    menu.popdown();
    wait_until("the menu to close", || !menu.is_mapped());
    shown
}

/// Edit… follows Unpin from Quick access in a pin's compact menu while
/// the menus list the app's own commands, and is gone without them, as
/// in Pure Windows mode.
///
/// parity: SIDE-011, CMD-041
#[gtk::test]
fn edit_shows_in_a_pins_compact_menu_only_with_the_apps_own_commands() {
    let (_fixture, test) = with_pin("Plans");

    let (rows, _) = pin_menu_labels(&test, "Plans");
    let unpin = rows.iter().position(|row| row == "Unpin from Quick access");
    assert_eq!(
        unpin.and_then(|unpin| rows.get(unpin + 1)).map(String::as_str),
        Some("Edit…"),
        "{rows:?}"
    );

    test.change_preferences(&PreferencesUpdate {
        own_menu_commands: Some(false),
        ..PreferencesUpdate::default()
    });
    let (rows, _) = pin_menu_labels(&test, "Plans");
    assert!(!rows.contains(&"Edit…".to_owned()), "{rows:?}");
}

/// A pin's strip has Copy alone, and Paste beside it while something is
/// on the clipboard, never Cut, Rename or Delete.
///
/// parity: SIDE-014
#[gtk::test]
fn a_pins_strip_has_copy_and_paste_only_with_something_to_paste() {
    let (fixture, test) = with_pin("Plans");
    test.window.clipboard().set_text("Synthetic text");
    wait_for_frames(&test.window, 2);

    let (_, strip) = pin_menu_labels(&test, "Plans");
    assert_eq!(strip, ["Copy"]);

    test.activate("copy-folder", Some(&fixture.uri_of("Documents")));
    wait_until("the copied folder", || copied_uris(&test).is_some());
    let (_, strip) = pin_menu_labels(&test, "Plans");
    assert_eq!(strip, ["Copy", "Paste"]);
}

/// Runs the navigation pane's shortcut that `accelerator` triggers while
/// the keyboard is on its pin `label`; false when none takes it.
fn press_on_pin(test: &TestWindow, label: &str, accelerator: &str) -> bool {
    super::sidebar::row_named(test, label).grab_focus();
    let list = test.window.sidebar().list();
    let (key, modifiers) = gtk::accelerator_parse(accelerator).expect("a valid accelerator");
    list.observe_controllers()
        .into_iter()
        .filter_map(|controller| controller.ok().and_downcast::<gtk::ShortcutController>())
        .flat_map(|shortcuts| {
            (0..shortcuts.n_items())
                .filter_map(move |index| shortcuts.item(index).and_downcast::<gtk::Shortcut>())
        })
        .find(|shortcut| {
            shortcut.trigger().is_some_and(|trigger| {
                trigger
                    .downcast_ref::<gtk::KeyvalTrigger>()
                    .is_some_and(|keys| keys.keyval() == key && keys.modifiers() == modifiers)
            })
        })
        .and_then(|shortcut| shortcut.action())
        .is_some_and(|action| action.activate(gtk::ShortcutActionFlags::empty(), list, None))
}

/// F2, Delete, Shift+Delete and Ctrl+X on a pin that has the keyboard do
/// nothing: the pinned folder stays as it is, and so does the file the
/// file list has selected behind it, which the window's own Rename and
/// Delete would have taken. The keys are taken by the pin, and the same
/// real keys change nothing either.
///
/// parity: SIDE-014, OPS-008
#[gtk::test]
fn folder_keys_on_a_focused_pin_leave_the_folder_and_the_selection_alone() {
    let (fixture, test) = with_pin("Plans");
    test.window.clipboard().set_text("Synthetic text");
    test.window
        .folder_model()
        .select_only(test.position_of("Notes 2.txt"));

    let labels = test.window.sidebar().labels();
    let others: Vec<&str> = ["Home", "Gallery", "This PC", "Network", "Recycle Bin", "Desktop"]
        .into_iter()
        .filter(|row| labels.iter().any(|shown| shown == row))
        .collect();
    assert!(others.len() >= 4, "{labels:?}");
    for accelerator in ["F2", "Delete", "<Shift>Delete", "<Control>x", "<Control>d"] {
        assert!(
            press_on_pin(&test, "Plans", accelerator),
            "the pin takes {accelerator}"
        );
        // Every other row of the pane takes them too, so the window's
        // Rename and Delete never act on the selection behind the pane.
        for row in &others {
            assert!(press_on_pin(&test, row, accelerator), "{row} takes {accelerator}");
        }
    }
    assert!(
        !press_on_pin(&test, "Home", "<Control>c"),
        "Copy's keys on a row that is no pin go on to the window"
    );

    let mut pointer = Pointer::connect();
    let row = super::sidebar::row_named(&test, "Plans");
    let middle = (f64::from(row.width()) / 2.0, f64::from(row.height()) / 2.0);
    let (x, y) = screen_point(&mut pointer, &row, middle, (8, 8));
    pointer.move_to(x, y);
    row.grab_focus();
    wait_for_frames(&test.window, 2);
    pointer.tap_key(gtk::gdk::Key::F2);
    pointer.tap_key(gtk::gdk::Key::Delete);
    pointer.hold_key(gtk::gdk::Key::Shift_L);
    pointer.tap_key(gtk::gdk::Key::Delete);
    pointer.let_go_key(gtk::gdk::Key::Shift_L);
    pointer.hold_key(gtk::gdk::Key::Control_L);
    pointer.tap_key(gtk::gdk::Key::x);
    pointer.let_go_key(gtk::gdk::Key::Control_L);
    // The same keys on This PC's row.
    super::sidebar::row_named(&test, "This PC").grab_focus();
    wait_for_frames(&test.window, 2);
    pointer.tap_key(gtk::gdk::Key::F2);
    pointer.tap_key(gtk::gdk::Key::Delete);
    wait_for(std::time::Duration::from_millis(800));

    assert!(dialog_over(&test).is_none(), "no dialog");
    assert!(!is_renaming_in_place(&test), "no name is edited");
    assert!(fixture.path("Plans").is_dir(), "the pinned folder stays");
    assert!(fixture.path("Notes 2.txt").is_file(), "the selected file stays");
    assert_eq!(copied_uris(&test), None, "nothing cut");
    assert!(test.window.sidebar().labels().contains(&"Plans".to_owned()));
}

/// Ctrl+C on a pin that has the keyboard copies the pinned folder, as its
/// Copy does, not the file list's selection, and Ctrl+V pastes into it
/// while there is something to paste, as its Paste does. Real keys.
///
/// parity: SIDE-014, CLIP-001
#[gtk::test]
fn copy_and_paste_keys_on_a_focused_pin_act_on_its_folder() {
    let (fixture, test) = with_pin("Plans");
    test.window.clipboard().set_text("Synthetic text");
    test.window
        .folder_model()
        .select_only(test.position_of("Notes 2.txt"));
    let mut pointer = Pointer::connect();
    let row = super::sidebar::row_named(&test, "Plans");
    let middle = (f64::from(row.width()) / 2.0, f64::from(row.height()) / 2.0);
    let (x, y) = screen_point(&mut pointer, &row, middle, (8, 8));
    pointer.move_to(x, y);
    let press = |pointer: &mut Pointer, key: gtk::gdk::Key| {
        super::sidebar::row_named(&test, "Plans").grab_focus();
        wait_for_frames(&test.window, 2);
        pointer.hold_key(gtk::gdk::Key::Control_L);
        pointer.tap_key(key);
        pointer.let_go_key(gtk::gdk::Key::Control_L);
    };

    // Nothing to paste: Ctrl+V does nothing.
    press(&mut pointer, gtk::gdk::Key::v);
    wait_for(std::time::Duration::from_millis(600));
    assert!(dialog_over(&test).is_none(), "no dialog");

    press(&mut pointer, gtk::gdk::Key::c);
    let plans = fixture.uri_of("Plans");
    wait_until("the pinned folder copied", || {
        copied_uris(&test).is_some_and(|copied| copied.lines().eq([plans.as_str()]))
    });

    test.activate("copy-folder", Some(&fixture.uri_of("Notes 2.txt")));
    wait_until("the file copied", || {
        copied_uris(&test).is_some_and(|copied| copied.ends_with("Notes%202.txt"))
    });
    press(&mut pointer, gtk::gdk::Key::v);
    wait_until("the file pasted into the pinned folder", || {
        fixture.path("Plans/Notes 2.txt").is_file()
    });
    assert!(fixture.path("Notes 2.txt").is_file(), "the copied file stays");
}

/// F2, Delete, Ctrl+D, Shift+Delete and Ctrl+X on a selected Quick access
/// tile on Home do nothing either, as on the navigation pane's pin, and
/// Ctrl+V pastes into its folder only while there is something to paste.
///
/// parity: SIDE-014, HOME-013
#[gtk::test]
fn folder_keys_on_a_quick_access_tile_leave_its_folder_alone() {
    let (fixture, test) = with_pin("Plans");
    open_quick_access_on_home(&test, true);
    test.activate("home", None);
    let body = || test.window.folder_pane().landing();
    wait_until("the Plans tile", || {
        home_page::tile_names(body()).contains(&"Plans".to_owned())
    });
    test.window.clipboard().set_text("Synthetic text");

    for accelerator in [
        "F2",
        "Delete",
        "<Control>d",
        "<Shift>Delete",
        "<Control>x",
        "<Control>v",
    ] {
        assert!(
            home_page::press_on_item(body(), "Plans", accelerator),
            "the tile takes {accelerator}"
        );
    }
    wait_for(std::time::Duration::from_millis(600));

    assert!(dialog_over(&test).is_none(), "no dialog");
    assert!(fixture.path("Plans").is_dir(), "the pinned folder stays");
    assert_eq!(copied_uris(&test), None, "nothing cut");

    test.activate("copy-folder", Some(&fixture.uri_of("Notes 2.txt")));
    wait_until("the file copied", || {
        copied_uris(&test).is_some_and(|copied| copied.ends_with("Notes%202.txt"))
    });
    assert!(home_page::press_on_item(body(), "Plans", "<Shift>Insert"));
    wait_until("the file pasted into the pinned folder", || {
        fixture.path("Plans/Notes 2.txt").is_file()
    });
}
