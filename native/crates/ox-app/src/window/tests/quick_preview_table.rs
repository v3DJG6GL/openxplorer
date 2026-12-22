// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview's table (#81, #82): its fields are split where the text
//! has them, and its cells are selected and copied with the private
//! display's real pointer and keyboard. Every file is written by the test
//! itself.

use std::fmt::Write as _;
use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::copied_text;
use super::icons::ContrastGuard;
use super::tooltip_hiding::shown_tooltip;
use crate::test_support::harness::{
    capture_dialog, capture_in_both_themes, capture_with_menus, descendants, wait_for, wait_for_frames,
    wait_until, Fixture, TestWindow,
};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::menu_popover::MenuPopover;
use crate::window::quick_preview::Shows;

/// The fields of the long note, past the 256 characters a cell shows.
fn long_note() -> String {
    "The keeper writes down every boat that ties up at the old dock. ".repeat(6)
}

/// A table of harbours with semicolons between its fields and decimal
/// commas in its numbers, as a spreadsheet saves one in German; ten
/// columns and forty rows.
fn harbours() -> String {
    let mut text = String::from("Town;Harbour;Boats;Length;Depth;Opened;Keeper;Lamps;Ropes;Notes\r\n");
    text.push_str("Lindenfeld;North pier;12;140,5;6,2;1911;A. Weber;8;31;Quiet\r\n");
    text.push_str("Brakwater;South pier;7;98,0;4,8;1923;M. Ross;5;17;\"Two lines\nhere\"\r\n");
    text.push_str("Ostmoor;Old dock;3;55,25;3,1;1898;T. Lund;2;9;");
    text.push_str(&long_note());
    text.push_str("\r\n");
    for row in 4..40 {
        writeln!(
            text,
            "Town {row};Pier {row};{row};{row},5;{},1;19{row:02};Keeper {row};{};{};Calm\r",
            row % 7,
            row % 5,
            row * 2
        )
        .expect("a row");
    }
    text
}

/// Puts a mark on the clipboard, which a copy replaces.
fn mark_clipboard(test: &TestWindow) {
    test.window.clipboard().set_text("before");
}

/// Ctrl+C on the real keyboard, and the text copied.
fn copied(test: &TestWindow, pointer: &mut Pointer) -> String {
    mark_clipboard(test);
    ctrl(pointer, gdk::Key::c);
    wait_for(Duration::from_millis(100));
    copied_text(test)
}

/// Presses Ctrl with `key`.
fn ctrl(pointer: &mut Pointer, key: gdk::Key) {
    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap_key(key);
    pointer.let_go_key(gdk::Key::Control_L);
}

/// The table Quick preview shows.
fn table(test: &TestWindow) -> gtk::ColumnView {
    let layer = test.window.quick_preview_layer().expect("the layer");
    descendants::<gtk::ColumnView>(&layer)
        .into_iter()
        .find(|view| view.has_css_class("quick-preview-table") && view.is_mapped())
        .expect("the table")
}

/// The cell that starts with `text`, its label.
fn cell(view: &gtk::ColumnView, text: &str) -> gtk::Label {
    descendants::<gtk::Label>(view)
        .into_iter()
        .find(|label| label.is_mapped() && label.text().starts_with(text))
        .unwrap_or_else(|| panic!("the cell {text}"))
}

/// The middle of the cell that starts with `text` on the screen.
fn on_screen(pointer: &mut Pointer, view: &gtk::ColumnView, text: &str) -> (i32, i32) {
    let label = cell(view, text);
    let middle = (f64::from(label.width()) / 2.0, f64::from(label.height()) / 2.0);
    screen_point(pointer, &label, middle, (700, 500))
}

/// The texts of the cells drawn selected.
fn selected(view: &gtk::ColumnView) -> Vec<String> {
    descendants::<gtk::Label>(view)
        .into_iter()
        .filter(|label| {
            label.is_mapped()
                && label
                    .parent()
                    .is_some_and(|cell| cell.has_css_class("quick-table-selected"))
        })
        .map(|label| label.text().to_string())
        .collect()
}

/// Clicks with the primary button at `at`, and lets the click settle so
/// that the next is not a double-click.
fn click(pointer: &mut Pointer, at: (i32, i32)) {
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Primary);
    wait_for(Duration::from_millis(450));
}

/// The menu named `name` open in the window.
fn open_menu(test: &TestWindow, name: &str) -> Option<MenuPopover> {
    descendants::<MenuPopover>(&test.window)
        .into_iter()
        .find(|menu| menu.widget_name() == name && menu.is_visible())
}

/// A window with Quick preview open on the harbours' table, its folder
/// holding a note to step to.
fn open_table(fixture: &Fixture, fill: bool) -> TestWindow {
    std::fs::write(fixture.path("Harbours.csv"), harbours()).expect("a table");
    std::fs::write(fixture.path("Ledger.txt"), "Synthetic note\n").expect("a note");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1100, 800);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Harbours.csv")));
    if fill {
        let (.., fill) = test.window.quick_preview_header().expect("the header");
        fill.set_active(true);
    }
    wait_until("the table", || {
        test.window.quick_preview_shows() == Some(Shows::Table)
    });
    wait_for_frames(&test.window, 4);
    test
}

/// A file with semicolons between its fields shows them in columns, its
/// decimal commas inside them.
///
/// parity: VIEW-080
#[gtk::test]
fn a_semicolon_table_shows_its_columns() {
    let fixture = Fixture::empty();
    let test = open_table(&fixture, false);
    let view = table(&test);
    assert_eq!(view.columns().n_items(), 10);
    assert_eq!(cell(&view, "140").text(), "140,5");
    assert_eq!(cell(&view, "Lindenfeld").text(), "Lindenfeld");
}

/// A click selects a cell, a drag and Shift+click a rectangle, Ctrl+A all
/// of them; Ctrl+C copies one cell's whole text, several as lines of
/// fields between tabs, quoted as a spreadsheet quotes them. The keyboard
/// stays with the content, with no border drawn, and the arrows and Space
/// keep their meaning.
///
/// parity: VIEW-080
#[gtk::test]
fn cells_are_selected_and_copied_with_the_pointer_and_keys() {
    let fixture = Fixture::empty();
    let test = open_table(&fixture, false);
    let view = table(&test);
    let mut pointer = Pointer::connect();

    let pier = on_screen(&mut pointer, &view, "North pier");
    click(&mut pointer, pier);
    assert_eq!(selected(&view), ["North pier"]);
    assert!(!test.window.quick_preview_ring(), "no border after a click");
    assert_eq!(copied(&test, &mut pointer), "North pier");

    let long = on_screen(&mut pointer, &view, "The keeper");
    click(&mut pointer, long);
    assert_eq!(copied(&test, &mut pointer), long_note(), "the whole field");

    // A drag from a cell selects the rectangle to the cell it ends on.
    let town = on_screen(&mut pointer, &view, "Lindenfeld");
    let depth = on_screen(&mut pointer, &view, "98,0");
    pointer.move_to(town.0, town.1);
    pointer.press(Button::Primary);
    pointer.glide(town, depth, 6);
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));
    assert_eq!(selected(&view).len(), 8);
    assert_eq!(
        copied(&test, &mut pointer),
        "Lindenfeld\tNorth pier\t12\t140,5\nBrakwater\tSouth pier\t7\t98,0"
    );

    // Shift+click goes on from where the selection began.
    let two_lines = on_screen(&mut pointer, &view, "Two lines");
    pointer.move_to(two_lines.0, two_lines.1);
    pointer.hold_key(gdk::Key::Shift_L);
    pointer.tap(Button::Primary);
    pointer.let_go_key(gdk::Key::Shift_L);
    wait_for(Duration::from_millis(450));
    assert_eq!(
        copied(&test, &mut pointer),
        "Lindenfeld\tNorth pier\t12\t140,5\t6,2\t1911\tA. Weber\t8\t31\tQuiet\n\
         Brakwater\tSouth pier\t7\t98,0\t4,8\t1923\tM. Ross\t5\t17\t\"Two lines\nhere\""
    );
    capture_in_both_themes(&test.window, "quick-preview-table-selected");
    {
        let _contrast = ContrastGuard::raise();
        wait_for(Duration::from_millis(600));
        capture_dialog(&test.window, "quick-preview-table-selected-contrast.png");
    }

    ctrl(&mut pointer, gdk::Key::a);
    let all = copied(&test, &mut pointer);
    assert_eq!(all.lines().count(), 41, "forty rows, one with two lines");
    assert!(all.starts_with("Town\tHarbour\t"));

    // On the selection the menu keeps it, with the keyboard on Copy; Enter
    // copies, and leaves the keyboard with the content, with no border
    // drawn.
    let quiet = on_screen(&mut pointer, &view, "Quiet");
    pointer.move_to(quiet.0, quiet.1);
    pointer.tap(Button::Secondary);
    wait_until("the menu", || open_menu(&test, "table-text-menu").is_some());
    wait_for(Duration::from_millis(300));
    mark_clipboard(&test);
    pointer.tap_key(gdk::Key::Return);
    wait_until("the menu closed", || {
        open_menu(&test, "table-text-menu").is_none()
    });
    wait_until("the cells copied", || copied_text(&test) == all);
    assert!(!test.window.quick_preview_ring(), "no border after the menu");

    // ↓ scrolls the table, → goes to the next file and ← back; Space
    // closes.
    click(&mut pointer, pier);
    let scroller = view
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
        .expect("the table scrolls");
    pointer.tap_key(gdk::Key::Down);
    wait_until("the table scrolled", || scroller.vadjustment().value() > 0.0);
    assert_eq!(test.window.quick_preview_shows(), Some(Shows::Table));
    pointer.tap_key(gdk::Key::Right);
    wait_until("the note", || {
        test.window.quick_preview_shows() == Some(Shows::Pane)
    });
    pointer.tap_key(gdk::Key::Left);
    wait_until("the table again", || {
        test.window.quick_preview_shows() == Some(Shows::Table)
    });
    pointer.tap_key(gdk::Key::space);
    wait_until("Quick preview closed", || !test.window.shows_quick_preview());
}

/// A right-click on a cell selects it and offers Copy and Select all, as
/// the pages' text does; a cut cell shows its whole text as a tooltip.
///
/// parity: VIEW-080
#[gtk::test]
fn the_menu_copies_and_a_cut_cell_has_its_text_as_a_tooltip() {
    let fixture = Fixture::empty();
    let test = open_table(&fixture, true);
    let view = table(&test);
    let mut pointer = Pointer::connect();

    let pier = on_screen(&mut pointer, &view, "North pier");
    let keeper = on_screen(&mut pointer, &view, "M. Ross");
    pointer.move_to(pier.0, pier.1);
    pointer.press(Button::Primary);
    pointer.glide(pier, keeper, 6);
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));
    capture_in_both_themes(&test.window, "quick-preview-table-fill");

    // On the selection the menu keeps it; elsewhere it selects the cell.
    pointer.move_to(keeper.0, keeper.1);
    pointer.tap(Button::Secondary);
    wait_until("the menu", || open_menu(&test, "table-text-menu").is_some());
    let menu = open_menu(&test, "table-text-menu").expect("the menu");
    let labels: Vec<String> = menu.items().into_iter().map(|item| item.label).collect();
    assert_eq!(labels, ["Copy", "Select all"]);
    capture_with_menus(&test.window, "quick-preview-table-menu.png");
    assert_eq!(selected(&view).len(), 2 * 6, "the selection is kept");
    mark_clipboard(&test);
    test.activate("preview-text", Some("copy"));
    assert!(copied_text(&test).starts_with("North pier\t12\t"));
    menu.popdown();
    wait_for(Duration::from_millis(300));

    let quiet = on_screen(&mut pointer, &view, "Quiet");
    pointer.move_to(quiet.0, quiet.1);
    pointer.tap(Button::Secondary);
    wait_until("the menu", || open_menu(&test, "table-text-menu").is_some());
    assert_eq!(selected(&view), ["Quiet"]);
    test.activate("preview-text", Some("select-all"));
    open_menu(&test, "table-text-menu").expect("the menu").popdown();
    assert_eq!(
        selected(&view).len(),
        descendants::<gtk::Label>(&view)
            .iter()
            .filter(|label| label.is_mapped() && label.parent().is_some_and(|cell| cell.css_name() == "cell"))
            .count()
    );
    wait_for(Duration::from_millis(300));

    // The long note is cut; its tooltip holds all of it.
    let note = cell(&view, "The keeper");
    let long = on_screen(&mut pointer, &view, "The keeper");
    // A pressed key or button hides tooltips until the pointer moves.
    pointer.move_to(long.0 - 10, long.1);
    pointer.move_to(long.0, long.1);
    wait_until("tooltips allowed", || test.window.tooltips_may_show());
    // GTK waits a while before it shows a tooltip, and starts again with
    // each query; a busy display can drop the motion that starts it.
    'asked: for _ in 0..6 {
        note.trigger_tooltip_query();
        for _ in 0..20 {
            if shown_tooltip(&test).is_some() {
                break 'asked;
            }
            wait_for(Duration::from_millis(100));
        }
    }
    assert_eq!(shown_tooltip(&test).expect("a tooltip"), long_note());
}

/// A drag held past the table's edge scrolls it, and the selection goes
/// on to the rows that come into view, as on the document pages.
///
/// parity: VIEW-080
#[gtk::test]
fn a_drag_past_the_tables_edge_scrolls_it() {
    let fixture = Fixture::empty();
    let test = open_table(&fixture, false);
    let view = table(&test);
    let scroller = view
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast::<gtk::ScrolledWindow>()
        .expect("the table scrolls");
    let mut pointer = Pointer::connect();

    let start = on_screen(&mut pointer, &view, "Ostmoor");
    let below = screen_point(
        &mut pointer,
        &scroller,
        (
            f64::from(scroller.width()) / 2.0,
            f64::from(scroller.height()) + 20.0,
        ),
        (700, 500),
    );
    pointer.move_to(start.0, start.1);
    pointer.press(Button::Primary);
    pointer.glide(start, below, 6);
    wait_until("the table scrolled down", || scroller.vadjustment().value() > 0.0);
    wait_until("rows below selected", || {
        selected(&view).iter().any(|text| text == "Town 30")
    });
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));
    let copied = copied(&test, &mut pointer);
    assert!(copied.starts_with("Ostmoor\t"), "{copied:?}");
    assert!(copied.lines().count() > 20, "{copied:?}");
}
