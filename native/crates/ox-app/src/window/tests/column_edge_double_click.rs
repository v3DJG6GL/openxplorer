// SPDX-License-Identifier: AGPL-3.0-only
//! A real double-click on the divider at a column title's end fits the
//! column before it to its widest entry and its title, as Windows 11 File
//! Explorer does, and never sorts (VIEW-029). The divider is GTK's own
//! 8-pixel resize zone, centred on the title's end; a double-click further
//! into a title is two clicks on that title.
//!
//! The clicks come from a real pointer on check.py's private display, so
//! GTK's own gestures (the resize drag, its double-click that hands the
//! column back to its natural width, the titles' sort clicks) see them as
//! they see the user's.

use std::time::Duration;

use gtk::prelude::*;

use super::column_fitting::fitted;
use crate::folder_view::details::DetailsView;
use crate::folder_view::sorting::{SortColumn, SortDirection, SortOrder};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};

/// Longer than the double-click time, so the next press starts a new
/// click.
const APART: Duration = Duration::from_millis(700);

/// Where the pointer first looks for the window.
const PROBE: (i32, i32) = (8, 8);

/// Fictional names, one long enough to widen Name.
const NAMES: [&str; 4] = [
    "a.txt",
    "Budget 2026.ods",
    "Quarterly planning notes for the example garden project.txt",
    "zz.md",
];

/// A folder whose items were modified on days and times that write
/// wide dates, two-digit months, days and hours (November 2025), and
/// sizes that differ, so Size sorts them apart.
fn fixture() -> Fixture {
    let fixture = Fixture::empty();
    for (index, name) in NAMES.into_iter().enumerate() {
        let path = fixture.path(name);
        std::fs::write(&path, "Synthetic test data\n".repeat(index * 40 + 1)).expect("fixture file");
        // 2025-11-13 and the days after, late in the evening.
        let seconds = 1_763_071_000 + 86_400 * u64::try_from(index).unwrap_or_default();
        let time = std::time::UNIX_EPOCH + Duration::from_secs(seconds);
        let file = std::fs::File::open(&path).expect("open the fixture file");
        file.set_modified(time).expect("set its modified time");
    }
    fixture
}

/// The title of `column`.
pub(super) fn title(details: &DetailsView, column: SortColumn) -> gtk::Widget {
    details
        .titles_by_column()
        .title(column)
        .cloned()
        .expect("every column has a title")
}

/// The point on the screen `dx` pixels after the end of `column`'s
/// title, halfway down it.
pub(super) fn divider_point(
    pointer: &mut Pointer,
    details: &DetailsView,
    column: SortColumn,
    dx: f64,
) -> (i32, i32) {
    let header = details.header().expect("column titles");
    let bounds = title(details, column)
        .compute_bounds(&header)
        .expect("a laid-out title");
    let at = (
        f64::from(bounds.x() + bounds.width()) + dx,
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    screen_point(pointer, &header, at, PROBE)
}

/// Double-clicks the primary button `dx` pixels after the end of
/// `column`'s title, halfway down it, apart from any earlier click.
pub(super) fn double_click_after(pointer: &mut Pointer, details: &DetailsView, column: SortColumn, dx: f64) {
    let on_screen = divider_point(pointer, details, column, dx);
    wait_for(APART);
    pointer.move_to(on_screen.0, on_screen.1);
    pointer.double_tap(Button::Primary);
    // Long enough for GTK to have finished with both clicks.
    wait_for(Duration::from_millis(300));
}

/// Presses the primary button at `at` on the screen, apart from any
/// earlier click, drags `dx` pixels to the right with the real pointer and
/// lets go.
pub(super) fn drag_from(pointer: &mut Pointer, at: (i32, i32), dx: i32) {
    wait_for(APART);
    pointer.move_to(at.0, at.1);
    wait_for(Duration::from_millis(300));
    pointer.press(Button::Primary);
    pointer.move_to(at.0 + dx / 2, at.1);
    pointer.move_to(at.0 + dx, at.1);
    pointer.release(Button::Primary);
}

/// Each shown date cell's text, with whether it is cut short: wider than
/// the room its cell gives it, in the cell's own font.
fn cut_dates(details: &DetailsView) -> Vec<(String, i32, i32)> {
    let dates = details.cell_texts(SortColumn::Modified, 100);
    let mut widgets = vec![details.column_view().clone().upcast::<gtk::Widget>()];
    let mut cut = Vec::new();
    let mut seen = 0;
    while let Some(widget) = widgets.pop() {
        if let Some(text) = widget.downcast_ref::<gtk::Inscription>() {
            let shown = text.text().map(|text| text.to_string()).unwrap_or_default();
            if text.is_mapped() && dates.contains(&shown) {
                seen += 1;
                let layout = text.create_pango_layout(Some(&shown));
                let attributes = gtk::pango::AttrList::new();
                attributes.insert(gtk::pango::AttrFontFeatures::new("tnum 1"));
                layout.set_attributes(Some(&attributes));
                let needed = layout.pixel_size().0;
                if needed > text.width() {
                    cut.push((shown, needed, text.width()));
                }
            }
        }
        widgets.extend(std::iter::successors(
            widget.first_child(),
            WidgetExt::next_sibling,
        ));
    }
    assert!(
        seen >= NAMES.len(),
        "every item's date is on screen ({seen} seen)"
    );
    cut
}

/// A window on the fixture, sorted by Size as the user's was, with Date
/// modified `wide` pixels wide.
fn open_wide(wide: i32) -> (Fixture, Pointer, TestWindow, DetailsView) {
    let fixture = fixture();
    let pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    test.activate("sort", Some("size"));
    let details = test.window.folder_pane().details().clone();
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    modified.set_fixed_width(wide);
    wait_for_frames(&test.window, 3);
    (fixture, pointer, test, details)
}

/// A Date modified far wider than its dates, whose divider is still on
/// screen in the test window.
const WIDE: i32 = 400;

/// The sort the user chose: Size, ascending.
const BY_SIZE: SortOrder = SortOrder {
    column: SortColumn::Size,
    direction: SortDirection::Ascending,
};

/// A double-click on Date modified's divider, on its line and 3 pixels
/// either side of it, fits Date modified, shows every date whole and
/// leaves the sort as it was, as in Windows 11.
///
/// parity: VIEW-029
#[gtk::test]
fn a_double_click_on_a_divider_fits_the_column_before_it_and_never_sorts() {
    let (_fixture, mut pointer, test, details) = open_wide(WIDE);
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    assert_eq!(details.sort_order(), BY_SIZE);
    let fit = fitted(&details, SortColumn::Modified);
    assert!(fit < WIDE, "the fit narrows Date modified");

    for dx in [0.0, -3.0, 3.0] {
        modified.set_fixed_width(WIDE);
        wait_for_frames(&test.window, 3);
        double_click_after(&mut pointer, &details, SortColumn::Modified, dx);
        wait_until("Date modified to fit", || modified.fixed_width() == fit);
        assert_eq!(details.sort_order(), BY_SIZE, "{dx}: the sort stays");
        wait_for_frames(&test.window, 3);
        assert_eq!(cut_dates(&details), [], "{dx}: every date shows whole");
    }
    pointer.move_to(720, 500);
}

/// Scrolled sideways, the double-click still fits the column whose
/// divider it is on.
///
/// parity: VIEW-029
#[gtk::test]
fn a_double_click_on_a_divider_fits_while_the_list_is_scrolled_sideways() {
    // Wider than the list, which then scrolls sideways.
    let (_fixture, mut pointer, test, details) = open_wide(900);
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let scrolled = details
        .column_view()
        .hadjustment()
        .expect("the list scrolls sideways");
    wait_until("the list to be wider than the window", || {
        scrolled.upper() > scrolled.page_size() + 100.0
    });
    scrolled.set_value(scrolled.upper() - scrolled.page_size());
    wait_for_frames(&test.window, 3);
    assert!(scrolled.value() > 50.0, "the list is scrolled sideways");
    let fit = fitted(&details, SortColumn::Modified);

    double_click_after(&mut pointer, &details, SortColumn::Modified, 1.0);

    wait_until("Date modified to fit", || modified.fixed_width() == fit);
    assert_eq!(details.sort_order(), BY_SIZE);
    pointer.move_to(720, 500);
}

/// After Date modified was moved behind Type, a double-click on Type's
/// divider fits Type and one on Date modified's fits Date modified.
///
/// parity: VIEW-029
#[gtk::test]
fn a_double_click_on_a_divider_fits_the_right_column_after_a_move() {
    let (_fixture, mut pointer, test, details) = open_wide(WIDE);
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let kind = details.column(SortColumn::Type).expect("a Type column");
    let place_of = |column| details.column_order().iter().position(|shown| *shown == column);
    let type_place = place_of(SortColumn::Type).expect("a Type column");
    details
        .column_view()
        .insert_column(u32::try_from(type_place).expect("a small place"), &modified);
    wait_until("Date modified to follow Type", || {
        place_of(SortColumn::Modified) > place_of(SortColumn::Type)
    });
    kind.set_fixed_width(250);
    wait_for_frames(&test.window, 3);
    let modified_before = modified.fixed_width();

    double_click_after(&mut pointer, &details, SortColumn::Type, 0.0);
    wait_until("Type to fit", || {
        kind.fixed_width() == fitted(&details, SortColumn::Type)
    });
    assert_eq!(modified.fixed_width(), modified_before, "Date modified stays");

    double_click_after(&mut pointer, &details, SortColumn::Modified, 0.0);
    wait_until("Date modified to fit", || {
        modified.fixed_width() == fitted(&details, SortColumn::Modified)
    });
    assert_eq!(details.sort_order(), BY_SIZE);
    pointer.move_to(720, 500);
}

/// A double-click 6 pixels into the title after the divider is two clicks
/// on that title, as in Windows 11: it sorts by that column, there and
/// back, and fits nothing.
///
/// parity: VIEW-029
#[gtk::test]
fn a_double_click_into_a_title_fits_nothing() {
    let (_fixture, mut pointer, test, details) = open_wide(WIDE);
    let widths = |details: &DetailsView| -> Vec<i32> {
        SortColumn::ALL
            .into_iter()
            .filter_map(|column| details.column(column))
            .map(|column| column.fixed_width())
            .collect()
    };
    let before = widths(&details);

    double_click_after(&mut pointer, &details, SortColumn::Modified, 6.0);
    wait_for_frames(&test.window, 3);

    assert_eq!(widths(&details), before, "no column was fitted");
    assert_eq!(
        details.sort_order(),
        SortOrder {
            column: SortColumn::Type,
            direction: SortDirection::Descending,
        },
        "two clicks on Type sort by it, then the other way"
    );
    pointer.move_to(720, 500);
}

/// A click on a row just under the titles and then a press on a divider
/// just above it are no double-click, as GTK's click on the titles never
/// sees the row's press: the press on the divider starts a resize, which
/// a drag finishes, and nothing is fitted or sorted.
///
/// parity: VIEW-029, VIEW-028
#[gtk::test]
fn a_click_on_a_row_then_a_press_on_a_divider_is_no_double_click() {
    let (_fixture, mut pointer, test, details) = open_wide(WIDE);
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let header = details.header().expect("column titles");
    let bounds = title(&details, SortColumn::Modified)
        .compute_bounds(&header)
        .expect("a laid-out title");
    let end = f64::from(bounds.x() + bounds.width());
    let bottom = f64::from(bounds.y() + bounds.height());
    let on_row = screen_point(&mut pointer, &header, (end, bottom + 2.0), PROBE);
    let on_divider = screen_point(&mut pointer, &header, (end, bottom - 2.0), PROBE);
    assert!(on_row.1 - on_divider.1 < 5, "within the double-click distance");

    wait_for(APART);
    pointer.move_to(on_row.0, on_row.1);
    pointer.tap(Button::Primary);
    pointer.move_to(on_divider.0, on_divider.1);
    pointer.press(Button::Primary);
    pointer.move_to(on_divider.0 + 30, on_divider.1);
    pointer.release(Button::Primary);

    wait_until("the drag to widen Date modified", || {
        (modified.fixed_width() - (WIDE + 30)).abs() <= 1
    });
    wait_for_frames(&test.window, 3);
    assert!(
        (modified.fixed_width() - (WIDE + 30)).abs() <= 1,
        "Date modified was dragged, not fitted: {}",
        modified.fixed_width()
    );
    assert_eq!(details.sort_order(), BY_SIZE);
    pointer.move_to(720, 500);
}

/// A drag of a divider out and back to where it began, let go, and a
/// click on it at once are no double-click: a press held and moved past
/// the drag threshold ends the series, as it ends GTK's. The column keeps
/// the width the drag left, and nothing sorts.
///
/// parity: VIEW-029, VIEW-028
#[gtk::test]
fn a_click_right_after_a_drag_out_and_back_is_no_double_click() {
    let (_fixture, mut pointer, test, details) = open_wide(WIDE);
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let header = details.header().expect("column titles");
    let bounds = title(&details, SortColumn::Modified)
        .compute_bounds(&header)
        .expect("a laid-out title");
    let at = (
        f64::from(bounds.x() + bounds.width()),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    let edge = screen_point(&mut pointer, &header, at, PROBE);
    assert_ne!(fitted(&details, SortColumn::Modified), WIDE, "a fit would show");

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
    wait_for(Duration::from_millis(300));
    wait_for_frames(&test.window, 3);

    assert!(
        (modified.fixed_width() - WIDE).abs() <= 1,
        "back where the drag began, not fitted: {}",
        modified.fixed_width()
    );
    assert_eq!(details.sort_order(), BY_SIZE, "nothing sorted");
    pointer.move_to(720, 500);
}
