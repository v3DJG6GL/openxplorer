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
use super::narrow_windows::resize;
use super::tooltip_hiding::shown_tooltip;
use crate::test_support::harness::{
    capture_dialog, capture_in_both_themes, capture_with_menus, descendants, wait_for, wait_for_frames,
    wait_until, Fixture, TestWindow,
};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::menu_popover::MenuPopover;
use crate::window::preview_controls::PreviewControls;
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

/// A window with Quick preview open on the harbours' table, its columns all
/// in the window, and its folder holding a note to step to.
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
    fit(&test).emit_clicked();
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

/// A table of ferry crossings, fifty columns wide: more than fit a window
/// with their contents whole. One note is longer than any window.
fn crossings() -> String {
    let heads = [
        "Crossing",
        "From",
        "To",
        "Departure",
        "Skipper",
        "Weather at the pier",
        "Tickets",
        "Remark",
    ];
    let field = |row: usize, column: usize| match column % 8 {
        0 => format!("Crossing {row}-{column}"),
        1 => ["Lindenfeld", "Brakwater", "Ostmoor"][(row + column) % 3].to_owned(),
        2 => ["North pier", "Old dock at the mill", "Sandhook"][(row * 2 + column) % 3].to_owned(),
        3 => format!("2026-06-{:02} {:02}:15", row % 28 + 1, 6 + column % 12),
        4 => ["A. Weber", "M. Ross", "T. Lund"][row % 3].to_owned(),
        5 => ["Light wind from the west", "Fog until noon", "Calm"][(row + column) % 3].to_owned(),
        6 => (row * column).to_string(),
        _ if (row, column) == (3, 7) => long_note(),
        _ => "On time".to_owned(),
    };
    let mut lines: Vec<String> = vec![(0..50).map(|at| heads[at % 8]).collect::<Vec<_>>().join(";")];
    lines.extend((1..60).map(|row| {
        (0..50)
            .map(|column| field(row, column))
            .collect::<Vec<_>>()
            .join(";")
    }));
    lines.join("\r\n")
}

/// A window with Quick preview open on the crossings, a small table and a
/// note beside it in the folder.
fn open_crossings(fixture: &Fixture) -> TestWindow {
    std::fs::write(fixture.path("Crossings.csv"), crossings()).expect("a table");
    std::fs::write(fixture.path("Ledger.txt"), "Synthetic note\n").expect("a note");
    std::fs::write(
        fixture.path("Moorings.csv"),
        "Pier;Boats\nNorth pier;12\nOld dock at the mill;3\n",
    )
    .expect("a small table");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1100, 800);
    wait_for_frames(&test.window, 3);
    show_table(&test, "Crossings.csv");
    test
}

/// Opens Quick preview on the table `name`.
fn show_table(test: &TestWindow, name: &str) {
    assert!(test.window.open_quick_preview(test.position_of(name)));
    wait_until("the table", || {
        test.window.quick_preview_shows() == Some(Shows::Table)
            && test.window.quick_preview_name().as_deref() == Some(name)
    });
    wait_for_frames(&test.window, 6);
}

/// What scrolls the table `view` sideways.
fn across(view: &gtk::ColumnView) -> gtk::Adjustment {
    view.hadjustment().expect("the table scrolls")
}

/// The width of the room `sideways` scrolls.
fn room_of(sideways: &gtk::Adjustment) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "a width on the screen")]
    let room = sideways.page_size() as i32;
    room
}

/// Where `label` starts and ends across `view`.
fn ends(view: &gtk::ColumnView, label: &impl IsA<gtk::Widget>) -> (f32, f32) {
    let bounds = label.compute_bounds(view).expect("laid out");
    (bounds.x(), bounds.x() + bounds.width())
}

/// The bar's Fit button.
fn fit(test: &TestWindow) -> gtk::Button {
    test.window
        .with_quick_preview_controls(PreviewControls::level_and_fit)
        .expect("the controls")
        .1
}

/// Clicks the Fit button with the pointer, and waits until its tooltip,
/// what it gives next, is `next`.
fn click_fit(test: &TestWindow, pointer: &mut Pointer, next: &str) {
    let button = fit(test);
    let middle = (f64::from(button.width()) / 2.0, f64::from(button.height()) / 2.0);
    let at = screen_point(pointer, &button, middle, (700, 500));
    click(pointer, at);
    wait_until(next, || button.tooltip_text().as_deref() == Some(next));
    wait_for_frames(&test.window, 6);
}

/// The letters and cells of `view` cut short.
fn cut_short(view: &gtk::ColumnView) -> Vec<String> {
    descendants::<gtk::Label>(view)
        .into_iter()
        .filter(|label| label.is_mapped() && label.layout().is_ellipsized())
        .map(|label| label.text().to_string())
        .collect()
}

/// The fixed widths of `view`'s columns.
fn widths(view: &gtk::ColumnView) -> Vec<i32> {
    view.columns()
        .iter::<gtk::ColumnViewColumn>()
        .map(|column| column.expect("a column").fixed_width())
        .collect()
}

/// A table opens with every column as wide as its widest cell, none wider
/// than the room shown, and scrolls sideways with Shift and the wheel, the
/// letters along with it; the bar's button and Ctrl+0 have the columns
/// share the room, cut short, and widen them again.
///
/// parity: VIEW-080
#[gtk::test]
fn a_wide_table_shows_its_contents_or_fits_the_window() {
    let fixture = Fixture::empty();
    let test = open_crossings(&fixture);
    let view = table(&test);
    let mut pointer = Pointer::connect();
    let sideways = across(&view);
    let button = fit(&test);
    assert!(button.is_mapped() && button.is_sensitive());
    assert_eq!(button.tooltip_text().as_deref(), Some("Fit window (Ctrl+0)"));
    assert_eq!(cut_short(&view), [&long_note()[..256]], "only the long note");
    let room = room_of(&sideways);
    let own = widths(&view);
    assert_eq!(own[7], room, "as wide as the room, no wider");
    assert!(
        own.iter().all(|width| (1..=room).contains(width)),
        "{own:?} in {room}"
    );
    assert!(own[6] < 100, "numbers take little room: {own:?}");
    assert!(sideways.upper() > sideways.page_size() * 3.0);
    capture_in_both_themes(&test.window, "wide-contents");

    // Shift and the wheel, the pointer over the cells.
    let over = on_screen(&mut pointer, &view, "Crossing 5-0");
    pointer.move_to(over.0, over.1);
    pointer.hold_key(gdk::Key::Shift_L);
    for _ in 0..4 {
        pointer.tap(Button::WheelDown);
    }
    pointer.let_go_key(gdk::Key::Shift_L);
    wait_until("the table scrolled sideways", || sideways.value() > 100.0);
    wait_for(Duration::from_millis(400));
    assert!(view.vadjustment().expect("scrolls").value() < 1.0, "not down");
    let letter = |name: &str| {
        descendants::<gtk::Label>(&view)
            .into_iter()
            .find(|label| label.text() == name)
            .expect("the letter")
    };
    let below = cell(&view, "2026-06-02 09:15");
    assert!(
        (ends(&view, &letter("D")).0 - ends(&view, &below).0).abs() < 1.5,
        "the letter over its cells"
    );
    sideways.set_value(2.0 * f64::from(room) + 300.0);
    capture_in_both_themes(&test.window, "wide-contents-scrolled");

    // The button: every column in the room, cut short.
    click_fit(&test, &mut pointer, "Fit contents (Ctrl+0)");
    // Fifty columns, each with room for "…", are a little wider than this.
    assert!(
        sideways.upper() < sideways.page_size() * 1.5,
        "as narrow as they go: {} in {}",
        sideways.upper(),
        sideways.page_size()
    );
    assert!(cut_short(&view).len() > 100);
    let last_is_in_view = |context: &str| {
        let last = letter("AX");
        wait_until(context, || {
            let (start, end) = ends(&view, &last);
            start > 0.0 && f64::from(end) < sideways.page_size()
        });
    };
    last_is_in_view("the columns in view, scrolled back to their new end");
    assert_eq!(widths(&view), [-1; 50]);
    capture_in_both_themes(&test.window, "wide-window");
    assert_eq!(test.window.quick_preview_shows(), Some(Shows::Table));

    for (turn, wanted) in [("widens", &own), ("fits", &vec![-1; 50]), ("widens again", &own)] {
        ctrl(&mut pointer, gdk::Key::_0);
        wait_until(turn, || widths(&view) == *wanted);
    }

    // A window of another width: the longest column follows, and one the
    // user made another width keeps it.
    view.columns()
        .item(0)
        .and_downcast::<gtk::ColumnViewColumn>()
        .expect("a column")
        .set_fixed_width(own[0] + 40);
    sideways.set_value(sideways.upper());
    resize(&test, 900);
    wait_until("the long column follows the room", || {
        let narrower = room_of(&sideways);
        narrower < room && widths(&view)[7] == narrower
    });
    assert_eq!(widths(&view)[0], own[0] + 40);
    last_is_in_view("the columns in view, the window narrower");
}

/// Cells are selected, copied and offered their menu where the pointer is
/// while the table is scrolled sideways, in both fits; a drag held past the
/// right edge scrolls on to the last column; a column is made wider by its
/// letter's edge; and → and ← still go to the next file and back.
///
/// parity: VIEW-080
#[gtk::test]
fn cells_are_selected_while_scrolled_sideways() {
    let fixture = Fixture::empty();
    let test = open_crossings(&fixture);
    let view = table(&test);
    let mut pointer = Pointer::connect();
    let sideways = across(&view);

    let before: i32 = widths(&view)[..32].iter().sum();
    sideways.set_value(f64::from(before - 20));
    wait_for_frames(&test.window, 6);
    let from = on_screen(&mut pointer, &view, "Crossing 2-32");
    click(&mut pointer, from);
    assert_eq!(selected(&view), ["Crossing 2-32"]);
    assert_eq!(copied(&test, &mut pointer), "Crossing 2-32");

    // A drag to the next column and row.
    let below = on_screen(&mut pointer, &view, "Crossing 3-32");
    let to = (from.0 + widths(&view)[32], below.1);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, to, 6);
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));
    assert_eq!(
        copied(&test, &mut pointer),
        "Crossing 2-32\tOstmoor\nCrossing 3-32\tLindenfeld"
    );

    // A click on a cell cut off at the edge, where a drag would scroll.
    let cut = f64::from(before + 70);
    sideways.set_value(cut);
    wait_for_frames(&test.window, 6);
    let at_edge = screen_point(
        &mut pointer,
        &cell(&view, "Crossing 2-32"),
        (68.0, 8.0),
        (700, 500),
    );
    pointer.move_to(at_edge.0, at_edge.1);
    pointer.press(Button::Primary);
    wait_for(Duration::from_millis(200));
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));
    assert_eq!(selected(&view), ["Crossing 2-32"]);
    assert!((sideways.value() - cut).abs() < 0.5, "it stays there");

    // Held past the right edge it scrolls on, the selection with it, to
    // the last column.
    let scroller = view.parent().expect("the scroller");
    let past = screen_point(
        &mut pointer,
        &scroller,
        (f64::from(scroller.width()) + 20.0, 80.0),
        (700, 500),
    );
    sideways.set_value(0.0);
    wait_for_frames(&test.window, 6);
    let first = on_screen(&mut pointer, &view, "Crossing 2-0");
    pointer.move_to(first.0, first.1);
    pointer.press(Button::Primary);
    pointer.glide(first, (past.0, first.1), 8);
    wait_until("on past the columns shown first", || {
        sideways.value() > sideways.page_size() + 200.0
    });
    assert!(
        selected(&view).iter().any(|text| text == "Crossing 2-8"),
        "selected as it scrolls: {:?}",
        selected(&view)
    );
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));

    sideways.set_value(f64::from(before - 20));
    wait_for_frames(&test.window, 6);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, (past.0, from.1), 8);
    wait_until("the last column", || {
        sideways.value() > sideways.upper() - sideways.page_size() - 1.0
    });
    wait_for(Duration::from_millis(200));
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(450));
    let to_the_end = copied(&test, &mut pointer);
    assert_eq!(to_the_end.split('\t').count(), 50 - 32, "{to_the_end:?}");
    assert!(to_the_end.starts_with("Crossing 2-32\t"));

    // The menu keeps the selection.
    let last = on_screen(&mut pointer, &view, "Crossing 2-48");
    pointer.move_to(last.0, last.1);
    pointer.tap(Button::Secondary);
    wait_until("the menu", || open_menu(&test, "table-text-menu").is_some());
    open_menu(&test, "table-text-menu").expect("the menu").popdown();
    wait_for(Duration::from_millis(300));
    assert_eq!(copied(&test, &mut pointer), to_the_end);

    // The edge between two letters widens the column before it.
    let before = widths(&view)[48];
    let edge = screen_point(
        &mut pointer,
        &view,
        (
            f64::from(ends(&view, &cell(&view, "Crossing 2-48")).1) + 6.0,
            10.0,
        ),
        (700, 500),
    );
    pointer.move_to(edge.0, edge.1);
    pointer.press(Button::Primary);
    pointer.glide(edge, (edge.0 + 40, edge.1), 6);
    pointer.release(Button::Primary);
    wait_until("the column is wider", || widths(&view)[48] > before + 20);

    pointer.tap_key(gdk::Key::Right);
    wait_until("the note", || {
        test.window.quick_preview_shows() == Some(Shows::Pane)
    });
    pointer.tap_key(gdk::Key::Left);
    wait_until("the table again", || {
        test.window.quick_preview_shows() == Some(Shows::Table)
    });

    // Fit window: the same cells by the pointer.
    click_fit(&test, &mut pointer, "Fit contents (Ctrl+0)");
    let view = table(&test);
    let from = on_screen(&mut pointer, &view, "Crossing 2-32");
    click(&mut pointer, from);
    assert_eq!(copied(&test, &mut pointer), "Crossing 2-32");
}

/// The fit chosen is kept for the next table, for another window and after
/// a restart; a small table fills the card either way, its cells whole.
///
/// parity: VIEW-080
#[gtk::test]
fn the_tables_fit_is_kept_and_a_small_table_fills_the_card() {
    let fixture = Fixture::empty();
    let test = open_crossings(&fixture);
    let mut pointer = Pointer::connect();
    let assert_fills = || {
        let view = table(&test);
        assert_eq!(view.columns().n_items(), 2);
        assert!(cut_short(&view).is_empty());
        let last = cell(&view, "12").parent().expect("the cell");
        #[expect(clippy::cast_precision_loss, reason = "a width on the screen")]
        let room = view.width() as f32;
        assert!(
            (ends(&view, &last).1 - room).abs() < 1.5,
            "the last column to the edge"
        );
    };
    show_table(&test, "Moorings.csv");
    assert_fills();
    capture_in_both_themes(&test.window, "small-contents");
    click_fit(&test, &mut pointer, "Fit contents (Ctrl+0)");
    assert_fills();
    capture_in_both_themes(&test.window, "small-window");

    show_table(&test, "Crossings.csv");
    assert_eq!(widths(&table(&test)), [-1; 50], "kept for the next table");
    let saved = || {
        ox_core::settings::Settings::open(test.settings_directory())
            .data()
            .preferences
            .quick_preview_options
            .table_fits_window
    };
    wait_until("saved", saved);
    let beside = test.open_beside(&fixture.uri());
    show_table(&beside, "Crossings.csv");
    assert_eq!(widths(&table(&beside)), [-1; 50], "in another window too");

    // Changed in one window, the table shown in the other follows.
    fit(&beside).emit_clicked();
    wait_until("the other window follows", || {
        widths(&table(&test)).iter().all(|&width| width > 0)
    });
    wait_until("saved again", || !saved());
}

/// In Fill window the table scrolls sideways too, to the end of its last
/// column.
///
/// parity: VIEW-080
#[gtk::test]
fn fill_window_shows_a_wide_table_too() {
    let fixture = Fixture::empty();
    let test = open_crossings(&fixture);
    let (.., fill) = test.window.quick_preview_header().expect("the header");
    fill.set_active(true);
    wait_until("the card fills the window", || {
        test.window
            .quick_preview_layer()
            .is_some_and(|layer| !layer.glides())
    });
    let view = table(&test);
    let sideways = across(&view);
    wait_until("the long column follows the room", || {
        widths(&view)[7] == room_of(&sideways)
    });
    assert!(fit(&test).is_mapped());
    capture_in_both_themes(&test.window, "fill-contents");
    sideways.set_value(sideways.upper());
    wait_for_frames(&test.window, 6);
    #[expect(clippy::cast_precision_loss, reason = "a width on the screen")]
    let room = view.width() as f32;
    assert!(ends(&view, &cell(&view, "Crossing 2-48")).1 < room);
    capture_in_both_themes(&test.window, "fill-contents-end");
}
