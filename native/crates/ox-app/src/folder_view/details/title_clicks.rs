// SPDX-License-Identifier: AGPL-3.0-only
//! Clicking a column title sorts by its column, and dragging it moves the
//! column, as in Windows 11 File Explorer (VIEW-034).
//!
//! GTK 4.24's own title click stops the drag: `GtkColumnView` moves a
//! column with a drag gesture on its titles' row in the capture phase,
//! which claims the press only once the pointer has moved past the drag
//! threshold (`header_drag_update` in `gtkcolumnview.c`), while each
//! `GtkColumnViewTitle` has a click gesture in the bubble phase that
//! claims every press at once to keep it from the widgets above
//! (`click_pressed_cb` in `gtkcolumnviewtitle.c`, GTK MR 5306). A claim in
//! the bubble phase denies the sequence to the gestures of every widget
//! above, those in the capture phase included (`gtkwidget.c`), so the
//! row's drag is denied at the press and a dragged title never moves. A
//! bare `GtkColumnView` does the same.
//!
//! So the view turns GTK's click gesture off on every title and sorts
//! with its own: a click gesture that claims nothing and sorts on the
//! release, as GTK's `activate_sort` does (the column sorted by turns its
//! order round, another sorts ascending). A drag past the threshold is
//! the row's: its claim cancels the click, which then never sorts. The
//! title still keeps the presses from the widgets above, as GTK's claim
//! did, with a controller after the click that stops them there.
//!
//! The view never removes a column, only hides it, and GTK keeps a
//! column's title for as long as the column is in the view, moved or
//! hidden (`gtk_column_view_insert_column`): the titles read once
//! ([`crate::folder_view::column_titles::ColumnTitles`]) are every title
//! the view will have, including those of columns shown later.

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::DetailsView;
use crate::folder_view::sorting::{SortColumn, SortDirection, SortOrder};

/// The name of the view's own click on a title, which tells it from
/// GTK's.
const SORT_CLICK: &str = "ox-title-sort-click";

/// The order a click on `column`'s title sorts by while the view sorts by
/// `current` (`None` while unsorted), as GTK's `activate_sort` does: the
/// column sorted by turns its order round, any other sorts ascending.
fn order_after_click(column: SortColumn, current: Option<SortOrder>) -> SortOrder {
    let direction = match current {
        Some(current) if current.column == column => match current.direction {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending => SortDirection::Ascending,
        },
        _ => SortDirection::Ascending,
    };
    SortOrder { column, direction }
}

/// Whether `event` is a press, a release or a touch, which GTK's click
/// gesture on a title claimed (for any button) and so kept from the
/// widgets above.
fn is_title_click_event(event: &gdk::Event) -> bool {
    matches!(
        event.event_type(),
        gdk::EventType::ButtonPress
            | gdk::EventType::ButtonRelease
            | gdk::EventType::TouchBegin
            | gdk::EventType::TouchUpdate
            | gdk::EventType::TouchEnd
            | gdk::EventType::TouchCancel
    )
}

/// Turns off GTK's own click gestures on `title`: any click gesture that
/// is not the view's.
fn disarm_gtk_title_click(title: &gtk::Widget) -> bool {
    let controllers = title.observe_controllers();
    let gtk_clicks: Vec<gtk::GestureClick> = (0..controllers.n_items())
        .filter_map(|position| controllers.item(position).and_downcast::<gtk::GestureClick>())
        .filter(|click| click.name().as_deref() != Some(SORT_CLICK))
        .collect();
    for click in &gtk_clicks {
        click.set_propagation_phase(gtk::PropagationPhase::None);
    }
    !gtk_clicks.is_empty()
}

impl DetailsView {
    /// Lets every title sort on a click and move its column on a drag.
    pub(super) fn install_title_clicks(&self) {
        let titles = self.titles();
        let mut disarmed = 0;
        for (column, title) in &titles {
            if disarm_gtk_title_click(title) {
                disarmed += 1;
            }
            self.add_sort_click(*column, title);
        }
        if disarmed != titles.len() {
            glib::g_warning!(
                ox_core::LOG_DOMAIN,
                "GTK's column titles no longer have their own click gesture"
            );
        }
    }

    /// Sorts by `column` when its `title` is clicked with the primary
    /// button, and keeps the title's presses from the widgets above.
    fn add_sort_click(&self, column: SortColumn, title: &gtk::Widget) {
        let click = gtk::GestureClick::new();
        click.set_name(Some(SORT_CLICK));
        click.set_button(gdk::BUTTON_PRIMARY);
        // Where the press was, cleared once the pointer moves past the
        // drag threshold or GTK's drag claims the press. Not on "stopped":
        // GTK stops a click when the double-click time runs out too, and a
        // click held that long must still sort, as GTK's own did.
        let pressed: std::rc::Rc<std::cell::Cell<Option<(f64, f64)>>> = std::rc::Rc::default();
        click.connect_pressed(glib::clone!(
            #[strong]
            pressed,
            move |_, _, x, y| pressed.set(Some((x, y)))
        ));
        click.connect_update(glib::clone!(
            #[strong]
            pressed,
            move |click, sequence| {
                let (Some((x0, y0)), Some((x, y))) = (pressed.get(), click.point(sequence)) else {
                    return;
                };
                let threshold = click
                    .widget()
                    .map_or(8, |widget| widget.settings().gtk_dnd_drag_threshold());
                let threshold = f64::from(threshold);
                if (x - x0).abs() >= threshold || (y - y0).abs() >= threshold {
                    pressed.set(None);
                }
            }
        ));
        click.connect_cancel(glib::clone!(
            #[strong]
            pressed,
            move |_, _| pressed.set(None)
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _, _| {
                if pressed.take().is_some() {
                    view.sort_from_title(column);
                }
            }
        ));
        // GTK runs a widget's newest controller first: the click, added
        // after the controller that keeps the presses on the title, still
        // sees every press.
        let keep = gtk::EventControllerLegacy::new();
        keep.connect_event(|_, event| {
            if is_title_click_event(event) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        title.add_controller(keep);
        title.add_controller(click);
    }

    /// Sorts as a click on `column`'s title, or Enter or Space on it, does
    /// ([`order_after_click`]), unless the column does not sort.
    pub(crate) fn sort_from_title(&self, column: SortColumn) {
        if self.column(column).and_then(|shown| shown.sorter()).is_none() {
            return;
        }
        self.sort_by(order_after_click(column, self.primary_sort()));
    }
}

/// Whether `title` still has a click gesture of GTK's that takes presses.
#[cfg(test)]
fn has_armed_gtk_click(title: &gtk::Widget) -> bool {
    let controllers = title.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|position| controllers.item(position).and_downcast::<gtk::GestureClick>())
        .any(|click| {
            click.name().as_deref() != Some(SORT_CLICK)
                && click.propagation_phase() != gtk::PropagationPhase::None
        })
}

#[cfg(test)]
impl DetailsView {
    /// How many titles in the header still have a click gesture of GTK's
    /// that takes presses, which would stop a drag of the title.
    pub(crate) fn titles_with_gtk_clicks(&self) -> usize {
        let header_titles = crate::folder_view::column_titles::title_buttons(self.column_view());
        header_titles
            .iter()
            .filter(|title| has_armed_gtk_click(title))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click, or Enter or Space, on a title sorts as GTK's own title
    /// click did, the view sorted by a column or not.
    ///
    /// parity: VIEW-034
    #[test]
    fn a_click_sorts_as_gtk_s_title_click_did() {
        use SortColumn::{Name, Size};
        use SortDirection::{Ascending, Descending};
        let by = |column, direction| SortOrder { column, direction };
        assert_eq!(order_after_click(Size, None), by(Size, Ascending), "unsorted");
        assert_eq!(
            order_after_click(Name, None),
            by(Name, Ascending),
            "unsorted, Name"
        );
        assert_eq!(
            order_after_click(Size, Some(by(Name, Descending))),
            by(Size, Ascending)
        );
        assert_eq!(
            order_after_click(Size, Some(by(Size, Ascending))),
            by(Size, Descending)
        );
        assert_eq!(
            order_after_click(Size, Some(by(Size, Descending))),
            by(Size, Ascending)
        );
    }
}
