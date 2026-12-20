// SPDX-License-Identifier: AGPL-3.0-only
//! The navigation pane's edge with a real pointer (SIDE-023): a
//! double-click on it fits the pane to its rows and saves the width,
//! wider for a long name and narrower for short ones; with Settings'
//! "Double-click a pane's edge to fit it to its contents" off it does
//! nothing, as in Windows 11. A press and drag still resizes the pane,
//! also right after a double-click; two clicks slower than the
//! double-click time, a click elsewhere between two on the edge, and a
//! click right after a drag out and back are no double-click; and a
//! double-click anywhere else leaves the width alone. Each test puts the
//! default widths and the setting back however it ends.
//!
//! The clicks come from a real pointer on check.py's private display, so
//! `GtkPaned`'s own drag, which claims every press on its handle, sees
//! them as it sees the user's: a click gesture on the paned never counted
//! past one press, so the double-click never reached the pane.

use std::time::Duration;

use gtk::prelude::*;
use ox_core::settings::PreferencesUpdate;

use super::right_drag::{HOLD, PROBE};
use crate::icons::Art;
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::sidebar::entries::{RowLevel, RowTarget, Section, SidebarEntry};

/// Longer than the double-click time, so the next press starts a new
/// click.
const APART: Duration = Duration::from_millis(700);

/// The width the user gave the pane before the double-click.
const DRAGGED: i32 = 300;

/// A fictional pinned folder's name, far wider than the default pane.
const LONG_NAME: &str = "Quarterly planning notes for the example garden project";

/// A window laid out with the navigation pane `DRAGGED` pixels wide, as
/// the settings keep it, with the double-click fit on whatever a test
/// before left.
fn window_with_wide_pane(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    if !test
        .context
        .settings_data()
        .preferences
        .pane_edge_double_click_fits
    {
        test.change_preferences(&PreferencesUpdate {
            pane_edge_double_click_fits: Some(true),
            ..PreferencesUpdate::default()
        });
    }
    test.window.set_default_size(1200, 800);
    test.window.present();
    wait_for_frames(&test.window, 3);
    assert!(
        test.window.sidebar_resizer().request_value(f64::from(DRAGGED)),
        "the pane takes a width of its own"
    );
    wait_until("the width to be saved", || saved(&test) == Some(DRAGGED));
    wait_for_frames(&test.window, 3);
    assert_eq!(test.window.workspace().position(), DRAGGED);
    test
}

/// The pane width the settings keep.
fn saved(test: &TestWindow) -> Option<i32> {
    test.context
        .settings_data()
        .preferences
        .sidebar_width
        .and_then(|width| i32::try_from(width).ok())
}

/// A pinned folder named `name`, opening the test's folder.
fn pin(name: &str, uri: &str) -> SidebarEntry {
    SidebarEntry {
        section: Section::QuickAccess,
        level: RowLevel::Place,
        label: name.into(),
        icon: Art::Folder,
        target: RowTarget::Location(uri.to_owned()),
        tooltip: name.into(),
        pinned: true,
        menu: None,
        eject: None,
        expander: None,
    }
}

/// Shows only the pins named `names` in the pane, laid out.
fn show_pins(test: &TestWindow, names: &[&str]) {
    let sidebar = test.window.sidebar();
    let uri = test.window.current_uri().expect("the window shows a folder");
    sidebar.set_entries(names.iter().map(|name| pin(name, &uri)).collect());
    wait_for_frames(&test.window, 3);
    assert_eq!(sidebar.labels(), names);
}

/// The names in the pane cut short with "…".
fn cut_names(test: &TestWindow) -> Vec<String> {
    descendants::<gtk::Label>(test.window.sidebar().list())
        .into_iter()
        .filter(|label| label.is_drawable() && label.layout().is_ellipsized())
        .map(|label| label.text().to_string())
        .collect()
}

/// The middle of the pane's edge on the screen.
fn handle_on_screen(pointer: &mut Pointer, test: &TestWindow) -> (i32, i32) {
    let handle = test.window.sidebar_handle();
    let bounds = handle.compute_bounds(&handle).expect("a shown handle has bounds");
    let middle = (f64::from(bounds.width() / 2.0), f64::from(bounds.height() / 2.0));
    screen_point(pointer, &handle, middle, PROBE)
}

/// Double-clicks the primary button at `at` on the screen, apart from any
/// earlier click, and gives GTK time to finish with both clicks.
fn double_click_at(pointer: &mut Pointer, at: (i32, i32)) {
    wait_for(APART);
    pointer.move_to(at.0, at.1);
    pointer.double_tap(Button::Primary);
    wait_for(Duration::from_millis(300));
}

/// Presses on the edge, drags it `by` pixels and lets go.
fn drag_edge(pointer: &mut Pointer, test: &TestWindow, by: i32) {
    let from = handle_on_screen(pointer, test);
    wait_for(APART);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, (from.0 + by, from.1), 10);
    wait_for(HOLD);
    pointer.release(Button::Primary);
}

/// A double-click on the edge fits the pane to its rows and saves the
/// width: wider than the default for a long pinned name, which then shows
/// whole, and narrower for short names, never under 140. A shake of the
/// hand after the second press moves nothing.
///
/// parity: SIDE-023
#[gtk::test]
fn a_double_click_on_the_edge_fits_the_pane_to_its_rows() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();
    show_pins(&test, &["Desktop", LONG_NAME]);
    assert_eq!(cut_names(&test), [LONG_NAME], "cut short at 300 pixels");

    let edge = handle_on_screen(&mut pointer, &test);
    double_click_at(&mut pointer, edge);
    let fitted = workspace.position();
    assert!(fitted > DRAGGED, "the pane widens for the long name: {fitted}");
    assert!(fitted <= 560, "within the widest saved width");
    wait_until("the fitted width to be saved", || saved(&test) == Some(fitted));
    // The saved settings show the window's own places again: the test's
    // go back before they are looked at.
    show_pins(&test, &["Desktop", LONG_NAME]);
    // Larger text can make the name wider than the widest pane.
    let widest = test.window.sidebar_limit().unwrap_or(560).min(560);
    assert!(
        cut_names(&test).is_empty() || fitted == widest,
        "every name shows whole at {fitted}: {:?}",
        cut_names(&test)
    );
    // A shake of the hand after the second press: the paned never began
    // a drag with it.
    pointer.glide(edge, (edge.0 + 40, edge.1), 8);
    wait_for(HOLD);
    assert_eq!(workspace.position(), fitted);

    show_pins(&test, &["Desktop", "Music"]);
    let edge = handle_on_screen(&mut pointer, &test);
    double_click_at(&mut pointer, edge);
    let narrow = workspace.position();
    assert!(
        (140..210).contains(&narrow),
        "short names: narrower than the default, never under 140: {narrow}"
    );
    wait_until("the narrow width to be saved", || saved(&test) == Some(narrow));
    show_pins(&test, &["Desktop", "Music"]);
    assert!(
        cut_names(&test).is_empty(),
        "every name still shows whole at {narrow}: {:?}",
        cut_names(&test)
    );
}

/// With the setting off a double-click on the edge does nothing, as in
/// Windows 11, and a drag still resizes the pane.
///
/// parity: SIDE-023
#[gtk::test]
fn with_the_setting_off_a_double_click_does_nothing() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();
    test.change_preferences(&PreferencesUpdate {
        pane_edge_double_click_fits: Some(false),
        ..PreferencesUpdate::default()
    });
    wait_until("the window to read the setting", || {
        !test
            .context
            .settings_data()
            .preferences
            .pane_edge_double_click_fits
    });
    show_pins(&test, &["Desktop", LONG_NAME]);

    let edge = handle_on_screen(&mut pointer, &test);
    double_click_at(&mut pointer, edge);
    assert_eq!(workspace.position(), DRAGGED, "the width stays");
    assert_eq!(saved(&test), Some(DRAGGED));

    drag_edge(&mut pointer, &test, 50);
    let dragged = workspace.position();
    assert!(dragged > DRAGGED + 30, "a drag still moves the edge: {dragged}");
    wait_until("the dragged width to be saved", || saved(&test) == Some(dragged));
}

/// A press and drag of the edge still resizes the pane and saves the new
/// width, also right after a double-click fitted it.
///
/// parity: SIDE-023
#[gtk::test]
fn a_drag_of_the_edge_still_resizes_the_pane() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();

    drag_edge(&mut pointer, &test, 50);
    let wider = workspace.position();
    assert!(
        wider > DRAGGED + 30,
        "the edge follows the pointer: {DRAGGED} to {wider}"
    );
    wait_until("the dragged width to be saved", || saved(&test) == Some(wider));

    show_pins(&test, &["Desktop", "Music"]);
    let edge = handle_on_screen(&mut pointer, &test);
    double_click_at(&mut pointer, edge);
    let fitted = workspace.position();
    assert!(fitted < 210, "fitted to the short names: {fitted}");
    wait_until("the fitted width to be saved", || saved(&test) == Some(fitted));

    drag_edge(&mut pointer, &test, 50);
    let dragged = workspace.position();
    assert!(
        dragged > fitted + 30,
        "a drag after the fit moves the edge: {fitted} to {dragged}"
    );
    wait_until("the dragged width to be saved", || saved(&test) == Some(dragged));
}

/// Two clicks on the edge further apart than the double-click time, and a
/// double-click on a row of the pane, leave the width as it was.
///
/// parity: SIDE-023
#[gtk::test]
fn slow_clicks_and_a_double_click_elsewhere_keep_the_width() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();
    show_pins(&test, &["Desktop", LONG_NAME]);

    let edge = handle_on_screen(&mut pointer, &test);
    wait_for(APART);
    pointer.move_to(edge.0, edge.1);
    pointer.tap(Button::Primary);
    wait_for(APART);
    pointer.tap(Button::Primary);
    wait_for(HOLD);
    assert_eq!(workspace.position(), DRAGGED, "two slow clicks");

    let on_row = first_row_on_screen(&mut pointer, &test);
    double_click_at(&mut pointer, on_row);
    assert_eq!(workspace.position(), DRAGGED, "a double-click on a row");
    assert_eq!(saved(&test), Some(DRAGGED));
}

/// The middle of the pane's first row on the screen.
fn first_row_on_screen(pointer: &mut Pointer, test: &TestWindow) -> (i32, i32) {
    let list = test.window.sidebar().list();
    let row = list.row_at_index(0).expect("the pane has rows");
    let bounds = row.compute_bounds(list).expect("a shown row has bounds");
    let middle = (
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    screen_point(pointer, list, middle, PROBE)
}

/// A click on the edge, one on a row and one on the edge again, all
/// within the double-click time, are three clicks: a press anywhere but
/// on the edge ends the series.
///
/// parity: SIDE-023
#[gtk::test]
fn a_click_between_two_on_the_edge_is_no_double_click() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();
    show_pins(&test, &["Desktop", LONG_NAME]);
    let edge = handle_on_screen(&mut pointer, &test);
    let on_row = first_row_on_screen(&mut pointer, &test);

    wait_for(APART);
    pointer.move_to(edge.0, edge.1);
    pointer.tap(Button::Primary);
    pointer.move_to(on_row.0, on_row.1);
    pointer.tap(Button::Primary);
    pointer.move_to(edge.0, edge.1);
    pointer.tap(Button::Primary);
    wait_for(HOLD);
    assert_eq!(workspace.position(), DRAGGED, "edge, row, edge");
}

/// A drag of the edge out and back to where it began, let go, and a
/// click at once are no double-click: a press held and moved past the
/// drag threshold ends the series, as it ends GTK's.
///
/// parity: SIDE-023
#[gtk::test]
fn a_click_right_after_a_drag_out_and_back_is_no_double_click() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();
    show_pins(&test, &["Desktop", LONG_NAME]);
    let edge = handle_on_screen(&mut pointer, &test);

    wait_for(APART);
    pointer.move_to(edge.0, edge.1);
    // Step by step, as a hand drags: a flick's moves reach the window
    // together, and GDK keeps only the last, back where the drag began.
    pointer.press(Button::Primary);
    for x in [edge.0 + 30, edge.0 + 60, edge.0 + 30, edge.0] {
        pointer.move_to(x, edge.1);
    }
    pointer.release(Button::Primary);
    pointer.tap(Button::Primary);
    wait_for(HOLD);
    let position = workspace.position();
    assert!(
        (DRAGGED - 2..=DRAGGED + 2).contains(&position),
        "back where the drag began, not fitted to the long name: {position}"
    );
}

/// A press and drag at once after a double-click fitted the pane moves
/// the edge: the double-click is over, so the press starts the paned's
/// drag.
///
/// parity: SIDE-023
#[gtk::test]
fn a_drag_right_after_a_double_click_moves_the_edge() {
    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_wide_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let workspace = test.window.workspace();
    show_pins(&test, &["Desktop", "Music"]);
    let edge = handle_on_screen(&mut pointer, &test);

    wait_for(APART);
    pointer.move_to(edge.0, edge.1);
    pointer.double_tap(Button::Primary);
    let fitted = workspace.position();
    assert!(fitted < 210, "fitted to the short names: {fitted}");
    wait_for_frames(&test.window, 2);
    let edge = handle_on_screen(&mut pointer, &test);
    pointer.move_to(edge.0, edge.1);
    pointer.press_and_flick(
        Button::Primary,
        &[
            (edge.0 + 20, edge.1),
            (edge.0 + 40, edge.1),
            (edge.0 + 60, edge.1),
        ],
    );
    wait_for(HOLD);
    pointer.release(Button::Primary);
    let dragged = workspace.position();
    assert!(
        dragged > fitted + 30,
        "a drag right after a double-click: {fitted} to {dragged}"
    );
}
