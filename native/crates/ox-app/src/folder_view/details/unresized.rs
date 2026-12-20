// SPDX-License-Identifier: AGPL-3.0-only
//! The column widths of a folder nobody resized (VIEW-076): Settings ›
//! Files & folders › Folder views › "Column widths in folders you
//! haven't resized" gives its columns Windows' fixed defaults (Fixed, as
//! Windows 11 File Explorer does), the width most of their texts fit in
//! (Fit contents), or widths made to fit the pane, room for about half
//! of Name's names, then for the other columns' texts, and Name taking
//! the room left (Fit window, the default).
//!
//! A folder follows the setting until the user changes a width: a drag
//! on a divider, a double-click on one, Home or the arrows on a title, a
//! width in Choose Details, or "Size Column to Fit" or "Size All Columns
//! to Fit". That width change is saved for the folder, as before, and the
//! folder keeps its widths from then on; sorting, moving, showing and
//! hiding columns are no width changes. "Size All Columns to Fit Window"
//! makes the folder follow Fit window, whatever the setting, until the
//! user changes a width; it saves no pixel width for the folder, only
//! that it keeps fitting the window ([`ColumnWidths::fit_window`]).
//! Reset Folders makes every folder follow the setting again.
//!
//! The columns are measured ([`unresized_widths::typical_width`] and
//! [`unresized_widths::most_widths`] of the texts of the first
//! [`FIT_ITEM_LIMIT`](super::column_fit::FIT_ITEM_LIMIT) shown items, in
//! the cells' tabular figures, never narrower than the title, the sorted
//! one with its sort arrow) when the folder's listing completes after it
//! was opened or refreshed, when hidden items or file name extensions
//! are shown or hidden, when dates are written another way or relative
//! dates roll over at midnight, and when folders start or stop counting
//! their items, not when a change on disk lists it again; sorting
//! by another column measures again only the two titles the arrow moved
//! between, keeping a Size floor a wider size raised, and nothing with
//! Windows' titles, which draw it above the label; switching between
//! those and the app's titles measures the sorted title again. A pane that gets wider or narrower shares the measured widths
//! out again without measuring.
//! Widths laid out here are never saved, so the folder stays one nobody
//! resized.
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

/// The measured needs of the columns.
pub(super) type ColumnNeeds = Vec<ColumnNeed>;

/// The widths a column's texts take, as GTK fixed widths, with the room
/// its cells keep beside them: the width that shows most of its rows
/// whole, the width most of them take, and its widest.
#[derive(Debug, Clone, Copy)]
pub(super) struct TextWidths {
    column: SortColumn,
    typical: i32,
    most: i32,
    widest: i32,
}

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

    /// The widths the folder shown gets while it follows: Fit window in a
    /// folder that keeps fitting the window, unless that is set aside
    /// ([`Self::set_aside_fit_window`]), else [`Self::unresized_widths`].
    pub(super) fn layout_choice(&self) -> UnresizedColumnWidths {
        if self.keeps_fitting_window() && !self.imp().fit_window_set_aside.get() {
            UnresizedColumnWidths::FitWindow
        } else {
            self.unresized_widths()
        }
    }

    /// Sets aside, or brings back, what "Size All Columns to Fit Window"
    /// keeps (`aside` while Settings leave out "Show more items in the Sort
    /// and column menus", as Pure Windows mode does, which has no such
    /// command): a folder that keeps fitting the window gets the widths
    /// Settings give a folder nobody resized, as in Windows, and fits the
    /// window again once it is no longer set aside. The flag stays saved;
    /// a width the user changes meanwhile still clears it.
    pub(crate) fn set_aside_fit_window(&self, aside: bool) {
        if self.imp().fit_window_set_aside.replace(aside) == aside {
            return;
        }
        if self.keeps_fitting_window() && self.follows_unresized_widths() {
            self.lay_out_unresized();
        }
    }

    /// Whether the folder shown keeps the widths Fit window gives, laid
    /// out again whenever the pane changes width, since "Size All Columns
    /// to Fit Window", until the user changes a width; saved with the
    /// folder's widths ([`ColumnWidths::fit_window`]).
    pub(crate) fn keeps_fitting_window(&self) -> bool {
        self.imp().fits_window.get()
    }

    /// Whether the folder shown has no widths the user gave it, so its
    /// columns follow [`Self::unresized_widths`].
    pub(crate) fn follows_unresized_widths(&self) -> bool {
        self.imp().following.get()
    }

    /// The user gave a column a width: the folder keeps its widths from
    /// now on, and no longer fits the window. A command saves them with
    /// the folder's view at once, a drag once it settled.
    pub(super) fn stop_following(&self) {
        self.imp().following.set(false);
        self.imp().fits_window.set(false);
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
        self.forget_measured_widths();
        self.reset_size_floor();
        if self.follows_unresized_widths() && self.layout_choice() != UnresizedColumnWidths::Fixed {
            self.lay_out_unresized();
        }
        self.fit_restored_size_to_its_sizes();
    }

    /// Forgets the measured widths: what they measured has changed (the
    /// items shown, the font, the text size).
    pub(crate) fn forget_measured_widths(&self) {
        self.imp().needs.borrow_mut().clear();
        self.imp().text_widths.borrow_mut().clear();
    }

    /// Forgets the needs of `columns`, whose titles changed, keeping the
    /// widths their texts take: they are measured again from the titles.
    pub(super) fn forget_titles(&self, columns: &[SortColumn]) {
        self.imp()
            .needs
            .borrow_mut()
            .retain(|need| !columns.contains(&need.column));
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
            || self.layout_choice() == UnresizedColumnWidths::Fixed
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

    /// The pane is `width` pixels wide now: in Fit window, or in a folder
    /// that keeps fitting the window, the measured widths are shared out
    /// again once it changed.
    pub(super) fn follow_pane_width(&self, width: i32) {
        let imp = self.imp();
        if imp.allocated_width.replace(width) == width {
            return;
        }
        if self.layout_choice() == UnresizedColumnWidths::FitWindow {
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
        match self.layout_choice() {
            UnresizedColumnWidths::Fixed => self.set_default_widths(true),
            UnresizedColumnWidths::FitContents => match self.column_needs() {
                Some(needs) => {
                    self.restore_size_floor(&needs);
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
                Some((needs, room)) => {
                    self.restore_size_floor(&needs);
                    self.share_out(&needs, room);
                }
                None => self.set_default_widths(false),
            },
        }
        self.cancel_resize_report();
    }

    /// Gives Size back the floor its measured sizes set, which Fixed's
    /// defaults dropped ([`Self::set_default_widths`]), so a folder laid
    /// out with Fixed in between and with a fitted choice again keeps
    /// Size as narrow as its sizes rather than room for a 9.5 GB size.
    fn restore_size_floor(&self, needs: &[ColumnNeed]) {
        if self.imp().size_floor.get().is_some() {
            return;
        }
        if let Some(size) = need_of(needs, SortColumn::Size) {
            self.set_size_floor(size.narrowest);
        }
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

    /// "Size All Columns to Fit Window": the folder keeps the widths Fit
    /// window gives, whatever Settings say, measured again now and shared
    /// out again whenever the pane changes width, until the user changes
    /// a width. Saved for the folder as its widths are: no pixel width,
    /// only that it keeps fitting the window ([`ColumnWidths::fit_window`]),
    /// so it still does once opened again. `false` before the view has
    /// room or is shown, when it is laid out once it is.
    pub(crate) fn fit_columns_to_window(&self) -> bool {
        // A drag still waiting to be saved gives way to the command.
        self.cancel_resize_report();
        let imp = self.imp();
        imp.fits_window.set(true);
        imp.following.set(true);
        self.forget_measured_widths();
        self.reset_size_floor();
        let laid_out = self.is_mapped() && self.room_for_columns().is_some();
        self.lay_out_unresized();
        // Saved even when no width changed.
        self.emit_by_name::<()>(super::COLUMNS_RESIZED, &[]);
        laid_out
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
        self.forget_size_moved_from_last();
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

    /// Forgets Size's measured widths once it became the last column
    /// shown, or stopped being it: its cell then pads 8 pixels less, or
    /// more, at its end ([`Self::size_width_for`]), so it is measured
    /// again, its floor with it.
    fn forget_size_moved_from_last(&self) {
        let imp = self.imp();
        let last = self.note_size_place();
        if imp.size_measured_last.replace(Some(last)) == Some(last) {
            return;
        }
        imp.needs
            .borrow_mut()
            .retain(|need| need.column != SortColumn::Size);
        imp.text_widths
            .borrow_mut()
            .retain(|widths| widths.column != SortColumn::Size);
    }

    /// How wide `column` wants to be and may get, as GTK fixed widths:
    /// the width that shows most of its rows whole and the width most of
    /// its contents take among the first
    /// [`FIT_ITEM_LIMIT`](super::column_fit::FIT_ITEM_LIMIT) shown items,
    /// and the width its widest takes, with the room its cells keep beside
    /// them, never narrower than its title, the sorted one with its sort
    /// arrow, and its lower limit; Name never narrower than GTK draws its title,
    /// and Size never narrower than its widest size, which becomes the
    /// narrowest Size may get ([`DetailsView::size_floor`]).
    fn measure(&self, column: SortColumn) -> ColumnNeed {
        // Only the title changed since the texts were measured (a sort by
        // another column): a floor a wider size shown since raised
        // ([`DetailsView::keep_size_text_whole`]) stays.
        let title_only = self
            .imp()
            .text_widths
            .borrow()
            .iter()
            .any(|widths| widths.column == column);
        let TextWidths {
            typical,
            most,
            mut widest,
            ..
        } = self.text_widths(column);
        // The sorted title's width holds its sort arrow; another title
        // gets none, and is measured again once it is sorted by.
        let title = column_widths::clamped_fixed_width(column, self.title_width(column));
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
                if title_only {
                    widest = widest.max(self.imp().size_floor.get().unwrap_or(0));
                }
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

    /// The widths `column`'s texts take, measured once for the items
    /// shown ([`Self::forget_measured_widths`]).
    fn text_widths(&self, column: SortColumn) -> TextWidths {
        let kept = self
            .imp()
            .text_widths
            .borrow()
            .iter()
            .find(|widths| widths.column == column)
            .copied();
        if let Some(kept) = kept {
            return kept;
        }
        let texts = self.content_widths(column);
        let fitted = |text: i32| {
            if column == SortColumn::Size {
                self.size_width_for(text)
            } else {
                column_widths::fitted_fixed_width(column, f64::from(text))
            }
        };
        let measured = TextWidths {
            column,
            widest: fitted(texts.iter().copied().max().unwrap_or(0)),
            typical: fitted(unresized_widths::typical_width(texts.clone())),
            most: fitted(unresized_widths::most_widths(texts)),
        };
        self.imp().text_widths.borrow_mut().push(measured);
        measured
    }

    /// The view is sorted by another column: the titles that gain and
    /// lose the sort arrow are measured again once laid out, as only the
    /// sorted title keeps room for its arrow; the texts' widths stay.
    /// Sorting the other way keeps the column, and its arrow's room.
    /// Windows' titles draw the arrow above the label, in no room of its
    /// own, so they need nothing measured.
    pub(super) fn measure_again_for_sort(&self) {
        let sorted = self.primary_sort().map(|order| order.column);
        let unsorted = self.imp().sorted_column.replace(sorted);
        if unsorted == sorted || self.has_windows_titles() {
            return;
        }
        self.imp()
            .retitle_after_layout
            .borrow_mut()
            .extend(unsorted.into_iter().chain(sorted));
        self.queue_allocate();
    }

    /// The column titles changed style, Windows' or the app's own: the
    /// sorted title is measured again once laid out, as it gains or loses
    /// the room for its sort arrow.
    pub(crate) fn measure_sorted_title_again(&self) {
        if let Some(sorted) = self.imp().sorted_column.get() {
            self.imp().retitle_after_layout.borrow_mut().push(sorted);
            self.queue_allocate();
        }
    }

    /// Whether the titles follow Windows' style, the sort arrow above the
    /// label ([`crate::window::WINDOWS_COLUMN_HEADERS_CLASS`]).
    fn has_windows_titles(&self) -> bool {
        self.root()
            .is_some_and(|root| root.has_css_class(crate::window::WINDOWS_COLUMN_HEADERS_CLASS))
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

    /// Measures the columns again when what they show changed at once:
    /// hidden items or file name extensions shown or hidden, items
    /// starting or stopping to show check boxes, which widen Name's cells
    /// and its title, dates written another way or from a new day, or
    /// folders starting or stopping to count their items. Measured once laid out again, when the rows are
    /// bound to what they show now, so Size reads no size of an item gone.
    /// Only a folder that follows a fitted choice lays its columns out
    /// again; widths the user gave it stay, as Windows keeps them.
    pub(crate) fn measure_again(&self) {
        self.forget_measured_widths();
        self.imp().measure_after_layout.set(true);
        self.queue_allocate();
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
