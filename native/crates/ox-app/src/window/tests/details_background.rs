// SPDX-License-Identifier: AGPL-3.0-only
//! The folder's own empty space in a Details view whose rows fill it,
//! reached by a real pointer on check.py's private display, so GTK's own
//! hit test decides which widget takes each press: the strip left of the
//! icons, where the table's inset is, and the empty part of an
//! unselected row, off the text of each of its cells. Both take a
//! right-click as one on the folder's background, as Windows 11 File
//! Explorer does (CMD-011; the owner checked the rows on Windows 11 on
//! 2026-12-20), so its menu is reached without scrolling to the end of
//! the list; they take a rubber band as blank space too (SEL-002,
//! SEL-012). A cell's text is the item, and so is a selected row across
//! its width. Level with the column titles, the strip is no blank space.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::settings::ContextMenu;

use super::context_menus::choose_menu_style;
use super::pointer_feedback::{points_on_row, row_cells, widen_text_columns, RowCell};
use super::right_drag::{HOLD, PROBE};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::menu_popover::MenuPopover;

/// A folder whose rows fill the details view.
const FULL_FOLDER: usize = 120;

/// How far into the folder pane the strip's point is, left of the
/// table's 12px inset.
const STRIP_X: f64 = 4.0;

/// A window on a folder whose rows fill the details view, with the
/// classic menus, whose rows these tests read.
fn open_full_folder() -> (Fixture, TestWindow) {
    let fixture = Fixture::with_files(FULL_FOLDER);
    let test = TestWindow::open(&fixture.uri());
    choose_menu_style(&test, ContextMenu::Win10);
    wait_for_frames(&test.window, 3);
    (fixture, test)
}

/// The screen point in the strip left of the icons, level with the
/// middle of the row at `position`. The point is found in the scroller
/// that holds the column view, `STRIP_X` from the pane's side, not in the
/// column view, so the test leaves GTK to say what is there.
fn strip_on_screen(pointer: &mut Pointer, test: &TestWindow, position: u32) -> (i32, i32) {
    let view = test.window.folder_pane().input_widget();
    let scroller = view.parent().expect("the column view is in its scroller");
    let cell = test
        .window
        .folder_pane()
        .owners()
        .file_cell_at(position, &view)
        .expect("the row is shown");
    let row = cell.compute_bounds(&scroller).expect("the row is laid out");
    assert!(
        f64::from(row.x()) > STRIP_X + 4.0,
        "the row starts right of the strip: {}",
        row.x()
    );
    let point = (STRIP_X, f64::from(row.y() + row.height() / 2.0));
    screen_point(pointer, &scroller, point, PROBE)
}

/// Right-clicks the screen point `at` with the real pointer and returns
/// the menu that opens.
fn right_click_at(pointer: &mut Pointer, test: &TestWindow, at: (i32, i32), place: &str) -> MenuPopover {
    pointer.move_to(at.0, at.1);
    pointer.press(Button::Secondary);
    pointer.release(Button::Secondary);
    let menu = test.window.context_menu();
    wait_until(&format!("a right-click {place} to open a menu"), || {
        menu.is_visible()
    });
    menu
}

/// Closes `menu` and waits until it is gone.
fn close(menu: &MenuPopover) {
    menu.popdown();
    wait_until("the menu to close", || !menu.is_visible());
}

/// Whether `menu` is the folder's own menu, not an item's: it offers
/// Refresh and no Delete.
fn is_folder_menu(menu: &MenuPopover) -> bool {
    let rows = menu.row_labels();
    rows.iter().any(|row| row == "Refresh") && !rows.iter().any(|row| row == "Delete")
}

/// Whether `menu` is an item's menu: it offers Delete and no Refresh.
fn is_item_menu(menu: &MenuPopover) -> bool {
    let rows = menu.row_labels();
    rows.iter().any(|row| row == "Delete") && !rows.iter().any(|row| row == "Refresh")
}

/// A real right-click in the strip left of the icons, beside a row that
/// fills the view, opens the folder's menu and clears the selection, as a
/// right-click on the margin of Windows 11 File Explorer's Details view
/// does, also beside a selected row. GTK gave a press there to the
/// scroller while the inset was the column view's margin, and no menu
/// opened.
///
/// parity: CMD-011
#[gtk::test]
fn a_real_right_click_left_of_the_icons_opens_the_folder_menu() {
    let mut pointer = Pointer::connect();
    let (_fixture, test) = open_full_folder();
    let model = test.window.folder_model();

    for (selected, beside) in [(0, "an unselected row"), (3, "a selected row")] {
        model.select_only(selected);
        let at = strip_on_screen(&mut pointer, &test, 3);
        let menu = right_click_at(&mut pointer, &test, at, &format!("left of {beside}'s icon"));
        assert!(
            model.selected_positions().is_empty(),
            "a right-click left of {beside}'s icon clears the selection"
        );
        assert!(
            is_folder_menu(&menu),
            "left of {beside}'s icon, the folder's menu: {:?}",
            menu.row_labels()
        );
        close(&menu);
    }
}

/// The cells of the row at `position`, with a point on the text and one
/// on the empty part of each of Name, Date modified, Type and Size,
/// given room beside their texts first ([`widen_text_columns`]).
fn checked_cells(test: &TestWindow, view: &gtk::Widget, position: u32) -> Vec<RowCell> {
    widen_text_columns(test);
    let cells = row_cells(test, view, position);
    for column in ["Name", "Date modified", "Type", "Size"] {
        let cell = cells
            .iter()
            .find(|cell| cell.title == column)
            .unwrap_or_else(|| panic!("{column} is shown: {cells:?}"));
        assert!(
            cell.text.is_some() && cell.blank.is_some(),
            "{column} has text and room beside it: {cell:?}"
        );
    }
    cells
}

/// A real right-click on the text of any cell of an unselected row (its
/// name, its date, its type, its size) selects that row alone and opens
/// its menu; on the empty part of any of its cells, beside the text
/// (past the end of the name, after the date and the type, left of the
/// right-aligned size), it clears the selection and opens the folder's
/// menu. Once the row is selected, a right-click anywhere on it keeps the
/// selection and opens the item's menu. So the owner found Windows 11
/// File Explorer's Details view on 2026-12-20.
///
/// parity: CMD-011, SEL-003
#[gtk::test]
fn a_real_right_click_on_a_rows_text_opens_its_menu_and_beside_it_the_folders() {
    let mut pointer = Pointer::connect();
    let (_fixture, test) = open_full_folder();
    let model = test.window.folder_model();
    let view = test.window.folder_pane().input_widget();
    let cells = checked_cells(&test, &view, 3);

    for cell in &cells {
        let place = format!("beside the text of {}", cell.title);
        let point = cell.blank.expect("checked");
        model.select_only(0);
        let at = screen_point(&mut pointer, &view, point, PROBE);
        let menu = right_click_at(&mut pointer, &test, at, &place);
        assert!(
            model.selected_positions().is_empty(),
            "a right-click {place} of an unselected row clears the selection"
        );
        assert!(
            is_folder_menu(&menu),
            "{place} of an unselected row, the folder's menu: {:?}",
            menu.row_labels()
        );
        close(&menu);
    }

    for cell in &cells {
        let place = format!("on the text of {}", cell.title);
        let point = cell.text.expect("checked");
        model.select_only(0);
        let at = screen_point(&mut pointer, &view, point, PROBE);
        let menu = right_click_at(&mut pointer, &test, at, &place);
        assert_eq!(
            model.selected_positions(),
            [3],
            "a right-click {place} selects the row alone"
        );
        assert!(
            is_item_menu(&menu),
            "{place}, the item's menu: {:?}",
            menu.row_labels()
        );
        close(&menu);
    }

    for cell in &cells {
        let place = format!("beside the text of {} of a selected row", cell.title);
        let point = cell.blank.expect("checked");
        model.select_only(3);
        let at = screen_point(&mut pointer, &view, point, PROBE);
        let menu = right_click_at(&mut pointer, &test, at, &place);
        assert_eq!(
            model.selected_positions(),
            [3],
            "a right-click {place} keeps it selected"
        );
        assert!(
            is_item_menu(&menu),
            "{place}, the item's menu: {:?}",
            menu.row_labels()
        );
        close(&menu);
    }
}

/// A real click on a date's text selects its row, as on its name, and a
/// drag from the empty part of the Type cell of an unselected row draws a
/// rubber band, as from the empty end of its Name cell: the rule that
/// decides a right-click decides the band too.
///
/// parity: SEL-002, SEL-012
#[gtk::test]
fn a_real_click_on_a_date_selects_its_row_and_a_band_starts_beside_a_type() {
    let mut pointer = Pointer::connect();
    let (_fixture, test) = open_full_folder();
    let model = test.window.folder_model();
    let pane = test.window.folder_pane();
    let view = pane.input_widget();
    let cells = checked_cells(&test, &view, 3);
    let cell = |title: &str| {
        cells
            .iter()
            .find(|cell| cell.title == title)
            .cloned()
            .expect("checked")
    };

    model.select_only(0);
    let date = cell("Date modified").text.expect("checked");
    let at = screen_point(&mut pointer, &view, date, PROBE);
    pointer.move_to(at.0, at.1);
    pointer.press(Button::Primary);
    pointer.release(Button::Primary);
    wait_until("a click on a date to select its row", || {
        model.selected_positions() == [3]
    });
    wait_for(HOLD);
    assert_eq!(
        model.selected_positions(),
        [3],
        "a click on a date selects its row alone"
    );
    assert!(!pane.rubber_band_shown(), "a click draws no band");

    model.select_only(0);
    let from = screen_point(&mut pointer, &view, cell("Type").blank.expect("checked"), PROBE);
    let to_cells = row_cells(&test, &view, 6);
    let to = to_cells
        .iter()
        .find(|cell| cell.title == "Type")
        .and_then(|cell| cell.blank)
        .expect("row 6 has room beside its type");
    let to = screen_point(&mut pointer, &view, to, PROBE);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, (to.0 - 20, to.1), 12);
    wait_until("the band to select the rows", || {
        model.selected_positions() == [3, 4, 5, 6]
    });
    let band_shown = pane.rubber_band_shown();
    let dragged = test.window.imp().outgoing_drag.borrow().is_some();
    pointer.release(Button::Primary);
    wait_until("the band to end", || !pane.rubber_band_shown());
    wait_for(HOLD);

    assert!(band_shown, "the band is drawn");
    assert!(!dragged, "no row is dragged");
    assert_eq!(
        model.selected_positions(),
        [3, 4, 5, 6],
        "the release leaves the band's rows selected"
    );
}

/// A real right-button drag from the empty part of an unselected row
/// drags nothing, as from any blank space: its press cleared the
/// selection, and the row is not selected and dragged after all.
///
/// parity: CMD-011, DND-027
#[gtk::test]
fn a_real_right_drag_beside_a_rows_text_drags_nothing() {
    let mut pointer = Pointer::connect();
    let (_fixture, test) = open_full_folder();
    let model = test.window.folder_model();
    let view = test.window.folder_pane().input_widget();
    let cells = checked_cells(&test, &view, 3);
    let blank = cells
        .iter()
        .find(|cell| cell.title == "Type")
        .and_then(|cell| cell.blank)
        .expect("checked");
    let selected_row = std::rc::Rc::new(std::cell::Cell::new(false));
    let watch = model.selection().connect_selection_changed(glib::clone!(
        #[strong]
        selected_row,
        move |selection, _, _| {
            if selection.is_selected(3) {
                selected_row.set(true);
            }
        }
    ));

    model.select_only(0);
    let from = screen_point(&mut pointer, &view, blank, PROBE);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Secondary);
    pointer.glide(from, (from.0 + 12, from.1 + 12), 4);
    pointer.glide((from.0 + 12, from.1 + 12), (from.0 + 40, from.1 + 80), 12);
    wait_for(HOLD);
    let dragged = test.window.imp().outgoing_drag.borrow().is_some();
    pointer.release(Button::Secondary);
    wait_for(HOLD);
    model.selection().disconnect(watch);
    let menu = test.window.context_menu();
    if menu.is_visible() {
        close(&menu);
    }

    assert!(!dragged, "no row is dragged");
    assert!(!selected_row.get(), "the row is never selected");
    assert!(
        model.selected_positions().is_empty(),
        "the press cleared the selection"
    );
}

/// A real click in the strip left of the icons clears the selection and
/// moves the keyboard into the list, and a drag from there draws a rubber
/// band over the rows it crosses, as from any blank space of the view,
/// drawn from the press, left of the table.
///
/// parity: SEL-002, SEL-012
#[gtk::test]
fn a_real_click_and_band_left_of_the_icons_are_on_blank_space() {
    let mut pointer = Pointer::connect();
    let (_fixture, test) = open_full_folder();
    let model = test.window.folder_model();
    let pane = test.window.folder_pane();

    model.select_only(3);
    test.activate("location", None);
    wait_until("the keyboard to leave the list", || !pane.view_has_focus());
    let at = strip_on_screen(&mut pointer, &test, 3);
    pointer.move_to(at.0, at.1);
    pointer.press(Button::Primary);
    pointer.release(Button::Primary);
    wait_until("a click left of the icons to clear the selection", || {
        model.selected_positions().is_empty()
    });
    wait_for(HOLD);
    assert!(
        model.selected_positions().is_empty(),
        "a click left of the icons selects nothing"
    );
    assert!(
        pane.view_has_focus(),
        "a click left of the icons moves the keyboard into the list"
    );

    let view = pane.input_widget();
    let from = strip_on_screen(&mut pointer, &test, 2);
    let (_, size) = points_on_row(&test, &view, 5)
        .pop()
        .expect("the row's last column");
    let to = screen_point(&mut pointer, &view, size, PROBE);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, to, 12);
    wait_until("the band to select the rows", || {
        model.selected_positions() == [2, 3, 4, 5]
    });
    // Drawn from the press in the strip, not cut off at the table's
    // edge: the band is clipped to the view's box, its padding too.
    let across = to.0 - from.0;
    wait_until("the band to reach the pointer", || {
        (pane.rubber_band_size().0 - across).abs() <= 2
    });
    let band_shown = pane.rubber_band_shown();
    pointer.release(Button::Primary);
    wait_until("the band to end", || !pane.rubber_band_shown());
    wait_for(HOLD);

    assert!(band_shown, "the band is drawn");
    assert_eq!(
        model.selected_positions(),
        [2, 3, 4, 5],
        "the release leaves the band's rows selected"
    );
}

/// Level with the column titles, the strip left of them is no blank
/// space, as Windows 11 takes no click on its titles' row: a real click
/// there keeps the selection, a drag from there draws no band, and a
/// double-click there is no double-click on the folder's empty space.
///
/// parity: SEL-002, SEL-012
#[gtk::test]
fn a_real_click_left_of_the_titles_does_nothing() {
    let mut pointer = Pointer::connect();
    let (_fixture, test) = open_full_folder();
    let model = test.window.folder_model();
    let pane = test.window.folder_pane();
    let view = pane.input_widget();
    let scroller = view.parent().expect("the column view is in its scroller");
    let header = std::iter::successors(view.first_child(), WidgetExt::next_sibling)
        .find(|child| child.css_name() == "header")
        .expect("the details view has its titles");
    let titles = header.compute_bounds(&view).expect("the titles are laid out");
    let level = f64::from(titles.y() + titles.height() / 2.0);
    let in_strip = view
        .compute_point(
            &scroller,
            &gtk::graphene::Point::new(0.0, titles.y() + titles.height() / 2.0),
        )
        .expect("the view is in its scroller");
    assert!(
        f64::from(in_strip.x()) > STRIP_X + 4.0,
        "the titles start right of the strip: {}",
        in_strip.x()
    );
    let in_view = STRIP_X - f64::from(in_strip.x());
    assert!(
        !test.window.is_blank_space(&view, in_view, level),
        "left of the titles is no blank space"
    );

    model.select_only(3);
    let at = screen_point(&mut pointer, &scroller, (STRIP_X, f64::from(in_strip.y())), PROBE);
    pointer.move_to(at.0, at.1);
    pointer.press(Button::Primary);
    pointer.release(Button::Primary);
    wait_for(HOLD);
    assert_eq!(
        model.selected_positions(),
        [3],
        "a click left of the titles keeps the selection"
    );

    pointer.move_to(at.0, at.1);
    pointer.press(Button::Primary);
    pointer.glide(at, (at.0 + 120, at.1 + 160), 12);
    wait_for(HOLD);
    let band_shown = pane.rubber_band_shown();
    pointer.release(Button::Primary);
    wait_for(HOLD);
    assert!(!band_shown, "a drag from left of the titles draws no band");
    assert_eq!(
        model.selected_positions(),
        [3],
        "a drag from left of the titles keeps the selection"
    );
}

/// Only the table's start inset is the view's padding: the view pads
/// nothing at its end. GTK lets scrolled columns run under the view's
/// padding to its edge, so an end inset there would let the titles reach
/// the pane's edge and take the pointer from the Details pane's edge
/// beside the list; an inset at the end must be a margin.
///
/// parity: CMD-011
#[gtk::test]
fn the_view_pads_only_its_start() {
    let (_fixture, test) = open_full_folder();
    let view = test.window.folder_pane().details().column_view();
    let border = view.compute_bounds(view).expect("the view is laid out");
    #[expect(clippy::cast_precision_loss, reason = "a widget's width")]
    let content_end = view.width() as f32;
    let end_padding = border.x() + border.width() - content_end;
    assert!(
        end_padding.abs() < 0.5,
        "the view pads {end_padding} pixels at its end"
    );
    assert!(
        border.x() <= -2.0,
        "the view pads its start: its content starts {} pixels in",
        -border.x()
    );
}

/// The dots of a file's colour tags after its name are the item, as the
/// name is: a real right-click on them selects the file alone and opens
/// its menu, not the folder's. Skipped where the test folder keeps no
/// colour tags.
///
/// parity: CMD-011, SEL-003
#[gtk::test]
fn a_real_right_click_on_a_files_tag_dots_opens_its_menu() {
    let fixture = Fixture::with_files(FULL_FOLDER);
    let tagged = fixture.path("file 0003.txt");
    if let Err(error) = ox_core::tags::set_colour(&tagged, ox_core::tags::TagColour::Blue, true) {
        eprintln!("skipped: the test folder keeps no colour tags ({error})");
        return;
    }
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    choose_menu_style(&test, ContextMenu::Win10);
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        colour_tags: Some(true),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    let model = test.window.folder_model();
    let view = test.window.folder_pane().input_widget();
    let dots = || {
        test.window
            .folder_pane()
            .owners()
            .file_cell_at(3, &view)
            .and_then(|cell| {
                crate::test_support::harness::descendants::<gtk::Box>(&cell)
                    .into_iter()
                    .find(|dots| dots.has_css_class(crate::folder_view::TAG_DOTS_CLASS))
            })
            .filter(|dots| dots.is_visible() && dots.width() > 0)
    };
    wait_until("the file's dots to show", || dots().is_some());
    wait_for_frames(&test.window, 3);
    let dots = dots().expect("the dots show");
    let bounds = dots.compute_bounds(&view).expect("the dots are laid out");
    let middle = (
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );

    model.select_only(0);
    let at = screen_point(&mut pointer, &view, middle, PROBE);
    let menu = right_click_at(&mut pointer, &test, at, "on the file's tag dots");
    assert_eq!(
        model.selected_positions(),
        [3],
        "a right-click on the dots selects the file alone"
    );
    assert!(
        is_item_menu(&menu),
        "on the dots, the file's menu: {:?}",
        menu.row_labels()
    );
    close(&menu);
}
