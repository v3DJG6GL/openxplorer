// SPDX-License-Identifier: AGPL-3.0-only
//! The column widths of a folder nobody resized (VIEW-076): Settings ›
//! Files & folders › Folder views › "Column widths in folders you
//! haven't resized" gives its columns Windows' fixed defaults (Fixed, as
//! Windows 11 File Explorer does), the width most of their texts fit in
//! (Fit contents), or widths made to fit the pane, room for Name's names
//! first and Name taking the room left (Fit window, the default).
//!
//! A folder follows the setting until the user changes a width: a drag
//! on a divider, a double-click on one, Home or the arrows on a title, a
//! width in Choose Details, or a "Size … to Fit" command. That width
//! change is saved for the folder, as before, and the folder keeps its
//! widths from then on; sorting, moving, showing and hiding columns are
//! no width changes. Reset Folders makes every folder follow again.
//!
//! The columns are measured ([`unresized_widths::typical_width`] and
//! [`unresized_widths::most_widths`] of the texts of the first
//! [`FIT_ITEM_LIMIT`](super::column_fit::FIT_ITEM_LIMIT) shown items, in
//! the cells' tabular figures, never narrower than the title and room
//! for its sort arrow) when the folder's listing completes after it was
//! opened or refreshed, not when a change on disk lists it again. A pane
//! that gets wider or narrower shares the measured widths out again
//! without measuring. Widths laid out here are never saved, so the folder
//! stays one nobody resized.
//!
//! Size is as wide as its widest size, never narrower: that is also the
//! narrowest it may be dragged to ([`DetailsView::size_floor`]), rather
//! than room for a 9.5 GB size, and a wider size it shows later widens
//! it, Name giving up the room ([`DetailsView::keep_size_text_whole`]).
//! Name is never narrower than GTK draws its title
//! ([`DetailsView::name_title_minimum`]), so the columns never take more
//! than the pane while it has room for their narrowest.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::settings::{ColumnWidths, UnresizedColumnWidths};

use super::DetailsView;
use crate::folder_view::column_widths;
use crate::folder_view::sorting::SortColumn;
use crate::folder_view::unresized_widths::{self, ColumnNeed};

/// The room the sort arrow takes after a title in the app's own column
/// header style: a 12-pixel chevron 6 pixels after the label
/// (`resources/skin/folder-views.css`). Windows' style draws it above the
/// title instead.
const SORT_ARROW_ROOM: i32 = 18;

/// The measured needs of the columns.
pub(super) type ColumnNeeds = Vec<ColumnNeed>;

/// `column`'s need among `needs`.
fn need_of(needs: &[ColumnNeed], column: SortColumn) -> Option<ColumnNeed> {
    needs.iter().find(|need| need.column == column).copied()
}

impl DetailsView {
    /// Gives the columns of folders nobody resized the widths `choice`
    /// says, in the folder shown now too while it follows them. A
    /// folder the user resized keeps its widths; only its Name, while it
    /// has no width of its own, starts at Windows' width with Fixed and
    /// fills the room otherwise.
    pub(crate) fn set_unresized_widths(&self, choice: UnresizedColumnWidths) {
        let old = self.imp().unresized.replace(choice);
        if old == choice {
            return;
        }
        if self.follows_unresized_widths() {
            self.lay_out_unresized();
        } else {
            self.follow_windows_name_width(
                old == UnresizedColumnWidths::Fixed,
                choice == UnresizedColumnWidths::Fixed,
            );
        }
    }

    /// What Settings say a folder nobody resized gets.
    pub(crate) fn unresized_widths(&self) -> UnresizedColumnWidths {
        self.imp().unresized.get()
    }

    /// Whether the folder shown has no widths the user gave it, so its
    /// columns follow [`Self::unresized_widths`].
    pub(crate) fn follows_unresized_widths(&self) -> bool {
        self.imp().following.get()
    }

    /// The user gave a column a width at once, by a command rather than a
    /// drag: the folder keeps its widths from now on, and they are saved
    /// with the folder's view at once.
    pub(super) fn stop_following(&self) {
        self.imp().following.set(false);
    }

    /// Whether `saved`, the widths kept for the folder shown, are widths
    /// the user gave it.
    pub(super) fn are_users_widths(&self, saved: Option<&ColumnWidths>) -> bool {
        let scale = self.text_scale();
        saved
            .is_some_and(|saved| unresized_widths::has_widths_of_the_users(saved, scale, self.size_minimum()))
    }

    /// The folder's listing completed after it was opened or refreshed:
    /// its columns are measured again, when it follows a fitted choice.
    /// A listing again after a change on disk does not call this.
    pub(crate) fn measure_listed_columns(&self) {
        self.imp().needs.borrow_mut().clear();
        self.reset_size_floor();
        if self.follows_unresized_widths() && self.unresized_widths() != UnresizedColumnWidths::Fixed {
            self.lay_out_unresized();
        }
        self.fit_restored_size_to_its_sizes();
    }

    /// Forgets the measured widths: what they measured has changed (the
    /// items shown, the font, the text size).
    pub(crate) fn forget_measured_widths(&self) {
        self.imp().needs.borrow_mut().clear();
    }

    /// How many times the columns were measured, for tests.
    #[cfg(test)]
    pub(crate) fn measure_passes(&self) -> u32 {
        self.imp().measure_passes.get()
    }

    /// Lays the columns out again on the next idle, while the folder
    /// follows a fitted choice: the room or the columns shown changed,
    /// which must not change widths during a layout.
    pub(crate) fn lay_out_unresized_soon(&self) {
        let imp = self.imp();
        if !imp.following.get()
            || imp.unresized.get() == UnresizedColumnWidths::Fixed
            || imp.layout_soon.get()
        {
            return;
        }
        imp.layout_soon.set(true);
        let view = self.downgrade();
        glib::idle_add_local_once(move || {
            let Some(view) = view.upgrade() else { return };
            view.imp().layout_soon.set(false);
            if view.follows_unresized_widths() {
                view.lay_out_unresized();
            }
        });
    }

    /// The pane is `width` pixels wide now: in Fit window, the measured
    /// widths are shared out again once it changed.
    pub(super) fn follow_pane_width(&self, width: i32) {
        let imp = self.imp();
        if imp.allocated_width.replace(width) == width {
            return;
        }
        if imp.unresized.get() == UnresizedColumnWidths::FitWindow {
            self.lay_out_unresized_soon();
        }
    }

    /// Gives the columns the widths of a folder nobody resized. Not a
    /// width change of the user's, so nothing is saved. While a width
    /// the user is changing waits to be saved, the user's widths stay:
    /// the folder stops following once it is saved.
    pub(super) fn lay_out_unresized(&self) {
        if self.imp().resize_timer.borrow().is_some() {
            return;
        }
        match self.unresized_widths() {
            UnresizedColumnWidths::Fixed => self.set_default_widths(true),
            UnresizedColumnWidths::FitContents => match self.column_needs() {
                Some(needs) => {
                    for (column, view_column) in self.shown_view_columns() {
                        if let Some(need) = need_of(&needs, column) {
                            view_column.set_expand(false);
                            view_column.set_fixed_width(need.wanted);
                        }
                    }
                }
                None => self.set_default_widths(false),
            },
            UnresizedColumnWidths::FitWindow => match self.column_needs().zip(self.room_for_columns()) {
                Some((needs, room)) => self.share_out(&needs, room),
                None => self.set_default_widths(false),
            },
        }
        self.cancel_resize_report();
    }

    /// Fit window with `needs` in `room` ([`unresized_widths::fit_window`]):
    /// Name fills the room the others leave.
    fn share_out(&self, needs: &ColumnNeeds, room: i32) {
        let shown = self.shown_view_columns();
        let others: Vec<ColumnNeed> = shown
            .iter()
            .filter(|(column, _)| *column != SortColumn::Name)
            .filter_map(|(column, _)| need_of(needs, *column))
            .collect();
        let name = need_of(needs, SortColumn::Name).unwrap_or(ColumnNeed {
            column: SortColumn::Name,
            typical: 0,
            wanted: 0,
            widest: 0,
            narrowest: 0,
        });
        let mut taken = 0;
        for (column, width) in unresized_widths::fit_window(&others, &name, room) {
            taken += width;
            if let Some(view_column) = self.column(column) {
                view_column.set_expand(false);
                view_column.set_fixed_width(width);
            }
        }
        // Name fills the room left; when every other column is at its
        // narrowest and that leaves Name less than its own, Name keeps
        // its narrowest and the list scrolls sideways.
        if let Some(view_column) = self.column(SortColumn::Name) {
            if room - taken < name.narrowest {
                view_column.set_expand(false);
                view_column.set_fixed_width(name.narrowest);
            } else {
                view_column.set_fixed_width(column_widths::fixed_width(SortColumn::Name, None));
                view_column.set_expand(true);
            }
        }
    }

    /// "Size All Columns to Fit Window": measures the shown columns and
    /// shares the pane out as Fit window does, now, whatever the folder
    /// follows. A width change of the user's, so the widths are saved for
    /// the folder (Name, filling the room, has none of its own); `false`
    /// before the view has room or is shown.
    pub(crate) fn fit_columns_to_window(&self) -> bool {
        self.forget_measured_widths();
        let Some((needs, room)) = self.column_needs().zip(self.room_for_columns()) else {
            return false;
        };
        self.share_out(&needs, room);
        // Name has no width of its own (VIEW-076): it fills the room, also
        // where a narrow pane left it only its narrowest, so the widths
        // saved leave it out and a wider window gives it the room.
        if let Some(name) = self.column(SortColumn::Name) {
            name.set_fixed_width(column_widths::fixed_width(SortColumn::Name, None));
            name.set_expand(true);
        }
        self.stop_following();
        // Saved even when no width changed.
        self.restart_resize_timer();
        true
    }

    /// The width the columns may take without the list scrolling
    /// sideways, or `None` before the view is laid out.
    fn room_for_columns(&self) -> Option<i32> {
        Some(self.column_view().width()).filter(|width| *width > 0)
    }

    /// The shown columns with the column view's columns.
    fn shown_view_columns(&self) -> Vec<(SortColumn, gtk::ColumnViewColumn)> {
        self.view_columns()
            .filter(|(_, view_column)| view_column.is_visible())
            .collect()
    }

    /// The measured needs of the shown columns, measuring the ones not
    /// measured yet; `None` while the view is not shown, whose titles
    /// have no size: it measures once mapped.
    fn column_needs(&self) -> Option<ColumnNeeds> {
        if !self.is_mapped() {
            return None;
        }
        let missing: Vec<SortColumn> = {
            let needs = self.imp().needs.borrow();
            self.shown_view_columns()
                .into_iter()
                .map(|(column, _)| column)
                .filter(|column| need_of(&needs, *column).is_none())
                .collect()
        };
        if !missing.is_empty() {
            let imp = self.imp();
            imp.measure_passes.set(imp.measure_passes.get() + 1);
            let measured: Vec<ColumnNeed> = missing.into_iter().map(|column| self.measure(column)).collect();
            imp.needs.borrow_mut().extend(measured);
        }
        Some(self.imp().needs.borrow().clone())
    }

    /// How wide `column` wants to be and may get, as GTK fixed widths:
    /// the width that shows most of its rows whole and the width most of
    /// its contents take among the first
    /// [`FIT_ITEM_LIMIT`](super::column_fit::FIT_ITEM_LIMIT) shown items,
    /// and the width its widest takes, with the room its cells keep beside
    /// them, never narrower than its title with room for the sort arrow
    /// and its lower limit; Name never narrower than GTK draws its title,
    /// and Size never narrower than its widest size, which becomes the
    /// narrowest Size may get ([`DetailsView::size_floor`]).
    fn measure(&self, column: SortColumn) -> ColumnNeed {
        let texts = self.content_widths(column);
        let fitted = |text: i32| column_widths::fitted_fixed_width(column, f64::from(text));
        let mut widest = fitted(texts.iter().copied().max().unwrap_or(0));
        let typical = fitted(unresized_widths::typical_width(texts.clone()));
        let most = fitted(unresized_widths::most_widths(texts));
        let title = column_widths::clamped_fixed_width(
            column,
            self.title_width(column) + self.sort_arrow_room(column),
        );
        let lowest = *column_widths::width_limits(column).start();
        let lowest = if column == SortColumn::Name {
            column_widths::scaled_width(lowest, self.text_scale().max(1.0))
        } else {
            lowest
        };
        let mut narrowest = column_widths::fixed_width(column, Some(lowest)).max(title);
        match column {
            SortColumn::Name => narrowest = narrowest.max(self.name_title_minimum()),
            SortColumn::Size => {
                // Every size shows whole, a row's shown further down too;
                // none is cut to leave room for the others.
                widest = widest.max(self.bound_sizes_width());
                self.set_size_floor(widest);
                narrowest = narrowest.max(widest);
            }
            _ => {}
        }
        let wanted = most.max(narrowest);
        ColumnNeed {
            column,
            typical: typical.clamp(narrowest, wanted),
            wanted,
            widest: widest.max(wanted),
            narrowest,
        }
    }

    /// The room the sort arrow needs after `column`'s title while another
    /// column is sorted: the sorted title's own width holds its arrow.
    fn sort_arrow_room(&self, column: SortColumn) -> i32 {
        let windows_style = self
            .root()
            .is_some_and(|root| root.has_css_class(crate::window::WINDOWS_COLUMN_HEADERS_CLASS));
        let sorted = self.primary_sort().is_some_and(|order| order.column == column);
        if windows_style || sorted {
            0
        } else {
            SORT_ARROW_ROOM
        }
    }

    /// A Size cell showed a size wider than Size, which now may get no
    /// narrower than `floor`: the measured Size grows to it, so the
    /// columns laid out again give it the room, the others and Name
    /// sharing out what is left.
    pub(super) fn widen_measured_size(&self, floor: i32) {
        let mut needs = self.imp().needs.borrow_mut();
        if let Some(size) = needs.iter_mut().find(|need| need.column == SortColumn::Size) {
            size.narrowest = size.narrowest.max(floor);
            size.typical = size.typical.max(floor);
            size.wanted = size.wanted.max(floor);
            size.widest = size.widest.max(floor);
        }
    }

    /// Measures the columns again once folders start or stop showing
    /// arrows, or items their check boxes: both widen Name's cells and
    /// its title.
    pub(super) fn measure_again_for_name_extras(&self) {
        self.forget_measured_widths();
        self.lay_out_unresized_soon();
    }

    /// Measures the columns again when folders start or stop showing
    /// arrows (`.has-folder-arrows` on the column view).
    pub(super) fn watch_folder_arrows(&self) {
        let column_view = self.column_view();
        let arrows = column_view.has_css_class(crate::folder_view::tree::ARROWS_CLASS);
        self.imp().arrows_shown.set(arrows);
        column_view.connect_css_classes_notify(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |column_view| {
                let arrows = column_view.has_css_class(crate::folder_view::tree::ARROWS_CLASS);
                if view.imp().arrows_shown.replace(arrows) != arrows {
                    // Name's title pads for the arrows once laid out again.
                    view.forget_measured_widths();
                    view.imp().measure_after_layout.set(true);
                    view.queue_allocate();
                }
            }
        ));
    }
}

#[cfg(test)]
impl DetailsView {
    /// The measured widths of `column`, while they hold.
    pub(crate) fn measured_need(&self, column: SortColumn) -> Option<ColumnNeed> {
        need_of(&self.imp().needs.borrow(), column)
    }
}
