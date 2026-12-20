// SPDX-License-Identifier: AGPL-3.0-only
//! The last column's divider in the details view's titles (VIEW-028,
//! VIEW-029): drawn at the column's end, as every other title draws its
//! own, wherever the pointer is; dragged with the real pointer, it
//! resizes the column; and its resize edge stays inside the list, apart
//! from the Details pane's own edge beside it, whether the columns fit
//! the list or run past it.
//!
//! The pointer is a real one on check.py's private display.

use std::time::Duration;

use gtk::prelude::*;

use super::column_edge_double_click::double_click_after;
use super::icons::{pixel_rows, Pixel};
use crate::folder_view::details::DetailsView;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};

/// Where the pointer first looks for the window.
const PROBE: (i32, i32) = (8, 8);

/// A window on a few files beside the Details pane, laid out.
fn window_with_pane(fixture: &Fixture) -> (TestWindow, DetailsView) {
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1200, 800);
    test.open_details_pane();
    let details = test.window.folder_pane().details().clone();
    settle(&test);
    (test, details)
}

/// Lets the window lay out and redraw, the titles' colour fades ended.
fn settle(test: &TestWindow) {
    wait_for(Duration::from_millis(400));
    wait_for_frames(&test.window, 3);
}

/// The title of `column`.
fn title(details: &DetailsView, column: SortColumn) -> gtk::Widget {
    details
        .titles_by_column()
        .title(column)
        .cloned()
        .expect("a title for every column")
}

/// The last shown column.
fn last_column(details: &DetailsView) -> SortColumn {
    details
        .column_order()
        .into_iter()
        .rfind(|column| details.column(*column).is_some_and(|shown| shown.is_visible()))
        .expect("a shown column")
}

/// Whether two pixels differ visibly.
fn differ(one: Pixel, other: Pixel) -> bool {
    one.iter()
        .zip(other)
        .any(|(channel, other)| channel.abs_diff(other) > 24)
}

/// Where in `title`, as the header draws it now, a divider is drawn in
/// its last 16 pixels: the rightmost column of pixels that differs from
/// the pixels 3 to its left down the title's middle half, counted from
/// the title's left; `None` when none does.
fn divider_in(title: &gtk::Widget) -> Option<usize> {
    let renderer = title
        .native()
        .and_then(|native| native.renderer())
        .expect("the title is on a drawn window");
    let header = title.parent().expect("a title is in the header");
    let place = title.compute_bounds(&header).expect("the title is laid out");
    let snapshot = gtk::Snapshot::new();
    header.snapshot_child(title, &snapshot);
    let node = snapshot.to_node().expect("the title draws something");
    let rows = pixel_rows(&renderer.render_texture(&node, Some(&place)));
    let width = rows.first().map_or(0, Vec::len);
    let middle = &rows[rows.len() / 4..rows.len() * 3 / 4];
    (width.saturating_sub(16)..width)
        .rev()
        .find(|x| *x >= 3 && middle.iter().all(|row| differ(row[*x], row[*x - 3])))
}

/// (`x`, `y`) in `widget` on the screen.
fn on_screen(pointer: &mut Pointer, widget: &impl IsA<gtk::Widget>, x: f64, y: f64) -> (i32, i32) {
    screen_point(pointer, widget, (x, y), PROBE)
}

/// Moves the real pointer to the middle of `widget` and lets the window
/// redraw.
fn hover(test: &TestWindow, pointer: &mut Pointer, widget: &gtk::Widget) {
    let at = on_screen(
        pointer,
        widget,
        f64::from(widget.width()) / 2.0,
        f64::from(widget.height()) / 2.0,
    );
    pointer.move_to(at.0, at.1);
    settle(test);
}

/// The last title draws its divider at its end wherever the pointer is:
/// over the rows, over each title and over the last title itself, as
/// every other title draws its own. It was drawn 14 pixels before the
/// end only while the pointer was over the titles, and not over the last.
///
/// parity: VIEW-028
#[gtk::test]
fn the_last_titles_divider_shows_at_its_end_wherever_the_pointer_is() {
    let fixture = Fixture::standard();
    let (test, details) = window_with_pane(&fixture);
    let last = title(&details, last_column(&details));
    let header = details.header().expect("column titles");
    let place = last.compute_bounds(&header).expect("the title is laid out");
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a title's width"
    )]
    let end = place.width().round() as usize - 1;
    let mut pointer = Pointer::connect();
    let rows = std::iter::successors(details.column_view().first_child(), WidgetExt::next_sibling)
        .find(|child| child.css_name() == "listview")
        .expect("the rows");
    let mut places = vec![("the rows", rows)];
    for column in details.column_order() {
        if details.column(column).is_some_and(|shown| shown.is_visible()) {
            places.push((column.as_str(), title(&details, column)));
        }
    }
    let mut seen = Vec::new();
    for (name, place) in &places {
        hover(&test, &mut pointer, place);
        seen.push((*name, divider_in(&last)));
    }
    eprintln!("the last title's divider, by where the pointer is: {seen:?} (its end {end})");
    for (name, divider) in &seen {
        assert_eq!(
            *divider,
            Some(end),
            "with the pointer over {name} the last title's divider is at its end"
        );
    }
}

/// Presses the primary button at `at` on the screen, drags 40 pixels to
/// the right with the real pointer and lets go.
fn drag_right(test: &TestWindow, pointer: &mut Pointer, at: (i32, i32)) {
    pointer.move_to(at.0, at.1);
    wait_for(Duration::from_millis(300));
    pointer.press(Button::Primary);
    pointer.move_to(at.0 + 20, at.1);
    pointer.move_to(at.0 + 40, at.1);
    pointer.release(Button::Primary);
    settle(test);
}

/// A drag on the divider the last title draws, with the real pointer,
/// resizes the last column, and leaves the Details pane as wide as it
/// was.
///
/// parity: VIEW-028
#[gtk::test]
fn dragging_the_last_divider_resizes_the_last_column() {
    let fixture = Fixture::standard();
    let (test, details) = window_with_pane(&fixture);
    let column = last_column(&details);
    let last = title(&details, column);
    let mut pointer = Pointer::connect();
    // The divider as the titles draw it while the pointer is over them.
    let first = details.column_order().into_iter().next().expect("a column");
    hover(&test, &mut pointer, &title(&details, first));
    let divider = divider_in(&last).expect("the last title draws a divider");
    let view_column = details.column(column).expect("the last column");
    let pane = test.window.details_pane();
    let (before, pane_before) = (view_column.fixed_width(), pane.width());
    let header = details.header().expect("column titles");
    let place = last.compute_bounds(&header).expect("the title is laid out");
    #[expect(clippy::cast_precision_loss, reason = "a title's width")]
    let at = on_screen(
        &mut pointer,
        &header,
        f64::from(place.x()) + divider as f64 + 0.5,
        f64::from(place.y() + place.height() / 2.0),
    );
    drag_right(&test, &mut pointer, at);
    eprintln!(
        "{column:?} {before} -> {}, the pane {pane_before} -> {}, dragged from {divider} of {}",
        view_column.fixed_width(),
        pane.width(),
        place.width()
    );
    assert!(
        view_column.fixed_width() >= before.max(0) + 30,
        "the drag widened {column:?}: {before} to {}",
        view_column.fixed_width()
    );
    assert_eq!(pane.width(), pane_before, "the Details pane kept its width");
}

/// What the window's own pick finds at (`x`, `y`) in the window.
fn picked(test: &TestWindow, x: f64, y: f64) -> Option<gtk::Widget> {
    test.window.pick(x, y, gtk::PickFlags::DEFAULT)
}

/// Whether `widget` is `ancestor` or inside it.
fn within(widget: Option<&gtk::Widget>, ancestor: &impl IsA<gtk::Widget>) -> bool {
    widget.is_some_and(|widget| widget == ancestor.upcast_ref() || widget.is_ancestor(ancestor))
}

/// Checks the pixels about the list's right end in the titles' row: the
/// last column's resize edge, 4 pixels before the end of its title, is
/// the title's; the list keeps the pixels just before its own end,
/// neither a title's nor the pane's; and the pixel past the list is the
/// Details pane's edge.
fn assert_apart(test: &TestWindow, details: &DetailsView, what: &str) {
    let header = details.header().expect("column titles");
    let list = details
        .compute_bounds(&test.window)
        .expect("the list is laid out");
    let header_place = header
        .compute_bounds(&test.window)
        .expect("the titles are laid out");
    let y = f64::from(header_place.y() + header_place.height() / 2.0);
    let list_end = f64::from(list.x() + list.width());
    let edge = test.window.details_pane().width_edge();
    assert!(edge.is_visible(), "{what}: the pane's edge is offered");
    let inside = picked(test, list_end - 1.0, y);
    eprintln!(
        "{what}: the list ends at {list_end}, the titles at {}; inside the list's end {:?}, past it {:?}",
        header_place.x() + header_place.width(),
        inside.as_ref().map(gtk::Widget::css_name),
        picked(test, list_end + 1.0, y)
            .as_ref()
            .map(gtk::Widget::css_name)
    );
    assert!(
        !within(inside.as_ref(), &header),
        "{what}: the list's last pixel is no title's, where a column's resize edge would touch the pane's"
    );
    assert!(
        !within(inside.as_ref(), &edge),
        "{what}: the list's last pixel is not the pane's edge"
    );
    assert!(
        within(picked(test, list_end + 1.0, y).as_ref(), &edge),
        "{what}: the pixel past the list is the pane's edge"
    );
    // The end of the table's content box, where its columns end, so a
    // margin and a padding at its end are both left out.
    let view = details.column_view();
    #[expect(clippy::cast_precision_loss, reason = "a widget's width")]
    let content_end = gtk::graphene::Point::new(view.width() as f32, 0.0);
    let table_end = f64::from(
        view.compute_point(&test.window, &content_end)
            .expect("the table is laid out")
            .x(),
    );
    assert!(
        table_end + 4.0 <= list_end,
        "{what}: the table ends at {table_end}, 4 pixels or more before the list's end {list_end}"
    );
    let last = title(details, last_column(details));
    let last_place = last
        .compute_bounds(&test.window)
        .expect("the last title is laid out");
    let last_end = f64::from(last_place.x() + last_place.width());
    if last_end <= table_end {
        assert!(
            within(picked(test, last_end - 2.0, y).as_ref(), &last),
            "{what}: the last column's resize edge is its title's"
        );
    }
}

/// The last column's resize edge and the Details pane's edge keep pixels
/// of their own, with the list's last pixels between them, both while
/// the columns fit the list and while they run past it and it scrolls
/// sideways.
///
/// parity: VIEW-028, PROP-041
#[gtk::test]
fn the_last_columns_edge_and_the_panes_edge_keep_their_own_pixels() {
    let fixture = Fixture::standard();
    let (test, details) = window_with_pane(&fixture);
    assert_apart(&test, &details, "the columns fitting the list");

    let column = last_column(&details);
    let view_column = details.column(column).expect("the last column");
    view_column.set_fixed_width(600);
    settle(&test);
    let adjustment = details
        .column_view()
        .hadjustment()
        .expect("the list scrolls sideways");
    assert!(
        adjustment.upper() > adjustment.page_size() + 0.5,
        "the columns run past the list"
    );
    assert_apart(&test, &details, "the columns running past the list");
    adjustment.set_value(adjustment.upper() - adjustment.page_size());
    settle(&test);
    assert_apart(&test, &details, "the list scrolled to its end");
}

/// Drags `column`'s divider, 2 pixels inside its title's end, where the
/// last column's is, 40 pixels to the right.
fn drag_divider(test: &TestWindow, pointer: &mut Pointer, details: &DetailsView, column: SortColumn) {
    let header = details.header().expect("column titles");
    let bounds = title(details, column)
        .compute_bounds(&header)
        .expect("the title is laid out");
    let at = on_screen(
        pointer,
        &header,
        f64::from(bounds.x() + bounds.width()) - 2.0,
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    drag_right(test, pointer, at);
}

/// The width a fit gives `column` now, as Home on its title fits it;
/// the column keeps the width it had.
fn fitted(details: &DetailsView, column: SortColumn) -> i32 {
    let view_column = details.column(column).expect("a shown column");
    let before = view_column.fixed_width();
    details.fit_column(column);
    let fit = view_column.fixed_width();
    view_column.set_fixed_width(before);
    fit
}

/// Checks that the last shown column, `column`, widens under a drag of
/// its divider, and that a double-click on the divider then fits it and
/// leaves the sort as it was.
fn assert_last_divider_resizes_and_fits(test: &TestWindow, details: &DetailsView, column: SortColumn) {
    assert_eq!(
        last_column(details),
        column,
        "{column:?} is the last column shown"
    );
    let view_column = details.column(column).expect("the last column");
    let mut pointer = Pointer::connect();
    let before = view_column.fixed_width();
    drag_divider(test, &mut pointer, details, column);
    eprintln!("{column:?} dragged: {before} -> {}", view_column.fixed_width());
    assert!(
        view_column.fixed_width() >= before.max(0) + 30,
        "the drag widened {column:?}: {before} to {}",
        view_column.fixed_width()
    );

    let fit = fitted(details, column);
    view_column.set_fixed_width(fit + 120);
    settle(test);
    let sorted = details.sort_order();
    double_click_after(&mut pointer, details, column, -2.0);
    wait_until("the last column to fit", || view_column.fixed_width() == fit);
    assert_eq!(details.sort_order(), sorted, "the double-click never sorts");
    pointer.move_to(720, 500);
}

/// A double-click on the last column's divider, Size's in a new
/// window's columns, fits Size to its sizes and never sorts, as on any
/// other divider (VIEW-029).
///
/// parity: VIEW-028, VIEW-029
#[gtk::test]
fn a_double_click_on_the_last_divider_fits_the_last_column_and_never_sorts() {
    let fixture = Fixture::standard();
    let (test, details) = window_with_pane(&fixture);
    assert_last_divider_resizes_and_fits(&test, &details, SortColumn::Size);
}

/// Turns colour tags back to what they were when dropped.
struct ColourTagsWere(bool);

impl Drop for ColourTagsWere {
    fn drop(&mut self) {
        ox_core::tags::set_enabled(self.0);
    }
}

/// With colour tags on and the Tags column chosen, a folder of a Git
/// repository shows Git status after every other column, as the last of
/// all the view's columns, hidden or not. Its divider resizes and fits it
/// all the same: GTK gives the view's last column no resize edge, so the
/// view keeps a hidden column of its own after every real one.
///
/// parity: VIEW-028, VIEW-029
#[gtk::test]
fn the_last_divider_resizes_and_fits_git_status_after_tags() {
    let Some(fixture) = super::git_status::repository() else {
        return;
    };
    let _tags = ColourTagsWere(ox_core::tags::enabled());
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1200, 800);
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        colour_tags: Some(true),
        ..Default::default()
    });
    let details = test.window.folder_pane().details().clone();
    details.show_chosen_columns(vec![
        SortColumn::Modified,
        SortColumn::Type,
        SortColumn::Size,
        SortColumn::Tags,
    ]);
    wait_until("the Git status column", || details.shows_git_status_column());
    settle(&test);
    let shown: Vec<SortColumn> = details
        .column_order()
        .into_iter()
        .filter(|column| details.column(*column).is_some_and(|shown| shown.is_visible()))
        .collect();
    eprintln!("shown: {shown:?}");
    assert!(shown.contains(&SortColumn::Tags), "Tags is shown: {shown:?}");
    assert_last_divider_resizes_and_fits(&test, &details, SortColumn::GitStatus);
}
