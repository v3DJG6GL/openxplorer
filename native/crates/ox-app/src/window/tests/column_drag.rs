// SPDX-License-Identifier: AGPL-3.0-only
//! Dragging a column title with the real pointer moves its column, Name's
//! too, as in Windows 11 File Explorer, and the folder keeps the new
//! order; a click on a title sorts by its column, and a drag never sorts
//! (VIEW-034).
//!
//! The presses come from a real pointer on check.py's private display, so
//! GTK's own gestures (the titles' row's drag, the titles' clicks) see
//! them as they see the user's: GTK's own click on a title used to take
//! every press before the row's drag could (`title_clicks.rs`).

use std::time::Duration;

use gtk::prelude::*;
use ox_core::settings::Settings;

use crate::folder_view::details::{chosen_from_keys, DetailsView};
use crate::folder_view::sorting::{SortColumn, SortDirection, SortOrder};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};

/// Where the pointer first looks for the window.
const PROBE: (i32, i32) = (720, 500);

/// Longer than the double-click time, so the next press starts a new
/// click.
const APART: Duration = Duration::from_millis(700);

/// A window on a folder with a few fictional files.
fn window_with_files() -> (Fixture, Pointer, TestWindow, DetailsView) {
    let fixture = Fixture::empty();
    for name in ["Garden plan.txt", "Recipe ideas.txt", "Trip notes.txt"] {
        fixture.write(name);
    }
    let pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    wait_for_frames(&test.window, 3);
    let details = test.window.folder_pane().details().clone();
    wait_until("the titles laid out", || {
        details.title_middle(SortColumn::Size).is_some()
    });
    (fixture, pointer, test, details)
}

/// The screen point at `x` across the titles' row, halfway down it.
fn on_titles(pointer: &mut Pointer, details: &DetailsView, x: f64) -> (i32, i32) {
    let header = details.header().expect("column titles");
    let y = f64::from(header.height()) / 2.0;
    screen_point(pointer, &header, (x, y), PROBE)
}

/// Drags the title of `column` with the real pointer to `to_x`, a
/// position across the titles' row, in even steps, and lets go there.
fn drag_title(pointer: &mut Pointer, details: &DetailsView, column: SortColumn, to_x: f64) {
    let from_x = details.title_middle(column).expect("a shown title");
    let from = on_titles(pointer, details, from_x);
    let to = on_titles(pointer, details, to_x);
    wait_for(APART);
    pointer.move_to(from.0, from.1);
    wait_for(Duration::from_millis(100));
    pointer.press(Button::Primary);
    wait_for(Duration::from_millis(150));
    // Past the drag threshold first, then the rest of the way, step by
    // step as a hand drags.
    let past = (from.0 + (to.0 - from.0).signum() * 12, from.1);
    pointer.glide(from, past, 4);
    pointer.glide(past, to, 20);
    wait_for(Duration::from_millis(100));
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(300));
}

/// Clicks the middle of `column`'s title with the real pointer, apart
/// from any earlier click.
fn click_title(pointer: &mut Pointer, details: &DetailsView, column: SortColumn) {
    let middle = details.title_middle(column).expect("a shown title");
    let at = on_titles(pointer, details, middle);
    wait_for(APART);
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Primary);
    wait_for(Duration::from_millis(300));
}

/// The left edge of `column`'s title, a position across the titles' row.
fn title_start(details: &DetailsView, column: SortColumn) -> f64 {
    let header = details.header().expect("column titles");
    let title = details
        .titles_by_column()
        .title(column)
        .cloned()
        .expect("every column has a title");
    let bounds = title.compute_bounds(&header).expect("a laid-out title");
    f64::from(bounds.x())
}

/// The shown columns, in order.
fn shown_order(details: &DetailsView) -> Vec<SortColumn> {
    details
        .column_order()
        .into_iter()
        .filter(|column| details.column(*column).is_some_and(|shown| shown.is_visible()))
        .collect()
}

/// The details columns saved for the folder at `uri`, as the view reads
/// them back.
fn saved_columns(test: &TestWindow, uri: &str) -> Option<Vec<SortColumn>> {
    let saved = Settings::open(test.settings_directory())
        .data()
        .preferences
        .view_for(uri)
        .details_columns?;
    Some(chosen_from_keys(saved))
}

/// Type dragged onto Date modified goes before it; Size dragged to the
/// far left goes before Name; Name dragged to the far right goes last,
/// as in Windows 11. Each new order shows, is saved for the folder, and
/// leaves the sort as it was.
///
/// parity: VIEW-034
#[gtk::test]
fn dragging_titles_moves_their_columns_and_saves_the_order() {
    use SortColumn::{Modified, Name, Size, Type};
    let (fixture, mut pointer, test, details) = window_with_files();
    assert_eq!(shown_order(&details), [Name, Modified, Type, Size]);
    let sorted = details.sort_order();

    let modified = details.title_middle(Modified).expect("Date modified");
    drag_title(&mut pointer, &details, Type, modified);
    wait_until("Type to move before Date modified", || {
        shown_order(&details) == [Name, Type, Modified, Size]
    });
    wait_until("the order to be saved", || {
        saved_columns(&test, &fixture.uri()).as_deref() == Some(&[Type, Modified, Size][..])
    });
    assert_eq!(details.sort_order(), sorted, "a drag does not sort");

    drag_title(&mut pointer, &details, Size, title_start(&details, Name) + 10.0);
    wait_until("Size to move before Name", || {
        shown_order(&details) == [Size, Name, Type, Modified]
    });
    wait_until("the order to be saved", || {
        saved_columns(&test, &fixture.uri()).as_deref() == Some(&[Size, Name, Type, Modified][..])
    });
    assert_eq!(details.sort_order(), sorted, "a drag does not sort");

    let last = details.title_middle(Modified).expect("Date modified");
    drag_title(&mut pointer, &details, Name, last);
    wait_until("Name to move last", || {
        shown_order(&details) == [Size, Type, Modified, Name]
    });
    wait_until("the order to be saved", || {
        saved_columns(&test, &fixture.uri()).as_deref() == Some(&[Size, Type, Modified, Name][..])
    });
    assert_eq!(details.sort_order(), sorted, "a drag does not sort");
    pointer.move_to(PROBE.0, PROBE.1);
}

/// A column shown later, as the titles' menu or Choose Details shows it,
/// has its title dragged like the others.
///
/// parity: VIEW-034
#[gtk::test]
fn a_column_shown_later_is_dragged_like_the_others() {
    use SortColumn::{Created, Modified, Name, Size, Type};
    let (fixture, mut pointer, test, details) = window_with_files();
    details.show_chosen_columns(vec![Modified, Type, Size, Created]);
    wait_for_frames(&test.window, 3);
    wait_until("Date created to show", || {
        shown_order(&details) == [Name, Modified, Type, Size, Created]
    });

    let kind = details.title_middle(Type).expect("Type");
    drag_title(&mut pointer, &details, Created, kind);
    wait_until("Date created to move before Type", || {
        shown_order(&details) == [Name, Modified, Created, Type, Size]
    });
    wait_until("the order to be saved", || {
        saved_columns(&test, &fixture.uri()).as_deref() == Some(&[Modified, Created, Type, Size][..])
    });
    assert_eq!(
        details.titles_with_gtk_clicks(),
        0,
        "no title, shown later or not, has GTK's click on"
    );
    pointer.move_to(PROBE.0, PROBE.1);
}

/// A click on a title sorts by its column, ascending, and a second click
/// turns the order round, as in Windows 11; another title sorts by its
/// own column, ascending. A drag just past the threshold and back, let
/// go on the title it started on, sorts nothing.
///
/// parity: VIEW-034
#[gtk::test]
fn a_click_on_a_title_sorts_and_a_drag_does_not() {
    let (_fixture, mut pointer, _test, details) = window_with_files();
    let by = |column, direction| SortOrder { column, direction };

    click_title(&mut pointer, &details, SortColumn::Size);
    wait_until("Size to sort", || details.sort_order().column == SortColumn::Size);
    assert_eq!(
        details.sort_order(),
        by(SortColumn::Size, SortDirection::Ascending)
    );

    click_title(&mut pointer, &details, SortColumn::Size);
    wait_until("Size to sort the other way", || {
        details.sort_order() == by(SortColumn::Size, SortDirection::Descending)
    });

    click_title(&mut pointer, &details, SortColumn::Type);
    wait_until("Type to sort", || {
        details.sort_order() == by(SortColumn::Type, SortDirection::Ascending)
    });

    // Out past the drag threshold and back to the title's middle.
    let middle = details.title_middle(SortColumn::Name).expect("Name");
    let from = on_titles(&mut pointer, &details, middle);
    wait_for(APART);
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    for dx in [10, 20, 30, 20, 10, 0] {
        pointer.move_to(from.0 + dx, from.1);
        wait_for(Duration::from_millis(30));
    }
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(300));
    assert_eq!(
        details.sort_order(),
        by(SortColumn::Type, SortDirection::Ascending),
        "the drag sorted nothing"
    );
    assert_eq!(details.column_order()[0], SortColumn::Name, "Name stays first");
    pointer.move_to(PROBE.0, PROBE.1);
}

/// A click held longer than the double-click time still sorts, as GTK's
/// own title click and Windows 11 do: GTK stops counting the click then,
/// but the press is still a click on the title.
///
/// parity: VIEW-034
#[gtk::test]
fn a_click_held_past_the_double_click_time_sorts() {
    let (_fixture, mut pointer, _test, details) = window_with_files();
    let middle = details.title_middle(SortColumn::Size).expect("Size");
    let at = on_titles(&mut pointer, &details, middle);
    let held = u64::try_from(details.settings().gtk_double_click_time()).unwrap_or(400) + 300;
    wait_for(APART);
    pointer.move_to(at.0, at.1);
    pointer.press(Button::Primary);
    wait_for(Duration::from_millis(held));
    pointer.release(Button::Primary);
    wait_until("Size to sort", || {
        details.sort_order()
            == SortOrder {
                column: SortColumn::Size,
                direction: SortDirection::Ascending,
            }
    });
    pointer.move_to(PROBE.0, PROBE.1);
}
