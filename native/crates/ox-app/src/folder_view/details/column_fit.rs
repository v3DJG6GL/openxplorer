// SPDX-License-Identifier: AGPL-3.0-only
//! Fitting and nudging the details columns: a double-click on the divider
//! at a title's end, or Home on a focused title, fits the column to the
//! widest text among the first 2,000 shown items; Left and Right on a focused
//! title make it 10 pixels narrower or wider. Dragged widths stay within
//! the column's limits, and Name stops filling the spare width once it
//! has a width of its own; wider columns then scroll sideways.
//!
//! A fitted column is never narrower than its title, as in Windows File
//! Explorer, and [`DetailsView::fit_all_columns`] fits every shown column
//! at once: Windows' "Size all columns to fit" and Ctrl+plus on the
//! number pad (VIEW-072).
//!
//! Ports `fitColumn`, `setColumnWidth` and the `.column-resizer` handlers
//! of `renderColumns` in `v2.0.0:desktop/ui/app.js` (VIEW-028, VIEW-029,
//! VIEW-030). GTK draws the resize edge itself and has no widget for it,
//! so the title stands in for the web app's focusable separator. Every
//! change goes through the column's fixed width, so it is saved like a
//! drag once it settles.
//!
//! The divider is GTK's resize zone: 8 pixels centred on a title's end.
//! GTK's header has its own capture-phase drag there, which takes a first
//! press at once (so it never sorts), and its own double-click there,
//! which hands the column back to its natural width: a date cell's
//! natural width is three characters, so Date modified shrank to its
//! title and cut its dates short. The view counts the presses itself,
//! above the header, and takes a second press on a divider before GTK
//! sees it: neither GTK's double-click nor a title's sort click gets it.

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::{shown_cell_text, DetailsView};
use crate::folder_view::column_widths;
use crate::folder_view::item::FileItem;
use crate::folder_view::shown_name::{shown_name, shows_whole, Extensions};
use crate::folder_view::sorting::SortColumn;

/// The most items a column is measured against (`fitColumn`): by a fit,
/// and for the widths of a folder nobody resized.
pub(super) const FIT_ITEM_LIMIT: u32 = 2_000;

/// How far either side of a title's end a press is on its divider: half
/// of GTK's 8-pixel resize zone (`DRAG_WIDTH` in `gtkcolumnview.c`), so a
/// first press there is GTK's resize, which never sorts.
const RESIZE_EDGE: f64 = 4.0;

/// The latest press of a series in the titles' row, as GTK's click gesture
/// on the row counts a double-click (`gtk_gesture_click_begin`): when it
/// came, from which device and whether that is a mouse, and where on the
/// surface the series started. A button held down and moved past the
/// drag threshold ends the series (`gtk_gesture_click_update`).
///
/// The same as `HandlePress` of the navigation pane's edge
/// (`window/sidebar_resizer.rs` on the pane-edge branch), kept apart only
/// while the two changes land separately: once both have, they should
/// become one shared helper.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TitlePress {
    time: u32,
    /// The device, by its address: a press from another one starts a new
    /// series.
    device: usize,
    /// Only a mouse's presses must stay within the double-click distance.
    mouse: bool,
    x: f64,
    y: f64,
}

impl TitlePress {
    /// Whether `press` continues the series this press belongs to: from
    /// the same device, within `interval` milliseconds of it and, for a
    /// mouse, less than `distance` pixels from where the series started.
    /// GTK checks the distance only for a mouse, so a finger or pen
    /// double-tap may land further apart.
    fn continued_by(&self, press: &Self, interval: u32, distance: f64) -> bool {
        let near = || (press.x - self.x).abs() < distance && (press.y - self.y).abs() < distance;
        self.device == press.device
            && press.time.wrapping_sub(self.time) <= interval
            && (!press.mouse || near())
    }

    /// Whether the pointer or finger at (`x`, `y`) on the surface, held
    /// down since a press of this series, has moved `threshold` pixels or
    /// more from where the series started: GTK then stops counting, for
    /// any device (`gtk-dnd-drag-threshold`).
    fn moved_past(&self, x: f64, y: f64, threshold: f64) -> bool {
        (x - self.x).abs() >= threshold || (y - self.y).abs() >= threshold
    }
}

/// How many pixels Left and Right change a focused title's column.
const NUDGE_STEP: i32 = 10;

impl DetailsView {
    /// Lets the titles fit and nudge their columns, and keeps dragged
    /// widths within the columns' limits.
    pub(super) fn install_column_fit(&self) {
        for (column, title) in self.titles() {
            title.set_focusable(true);
            // Windows 11 File Explorer shows no tooltip on its column
            // titles (checked on Windows 11 on 2026-11-14), so neither do
            // these, unlike app.js's `handle.title`.
            describe_resizing(&title, column);
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(glib::clone!(
                #[weak(rename_to = view)]
                self,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, key, _, _| view.title_key(column, key)
            ));
            title.add_controller(keys);
        }
        // GTK's resize drag and double-click are on the header, so the
        // presses are counted on the view, which sees them first. A plain
        // controller, not a click gesture: GTK's drag claims a first press
        // on a divider, which would cancel a gesture's count.
        let presses = gtk::EventControllerLegacy::new();
        presses.set_propagation_phase(gtk::PropagationPhase::Capture);
        let last_press = std::cell::Cell::new(None);
        presses.connect_event(glib::clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, event| view.title_press(event, &last_press)
        ));
        self.add_controller(presses);
        // The list's font is known once it is shown, and Size follows it.
        self.column_view().connect_map(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.fit_size_to_its_font()
        ));
        let titles = self.titles_by_column();
        let with_titles = self
            .view_columns()
            .filter_map(|(column, view_column)| Some((column, view_column, titles.title(column)?.clone())));
        for (column, view_column, title) in with_titles {
            // The title holds its column, so the column holds it weakly.
            if let Some(start) = column_widths::saved_width(column, view_column.fixed_width()) {
                title.update_property(&[gtk::accessible::Property::ValueNow(start)]);
            }
            let title = title.downgrade();
            let view = self.downgrade();
            view_column.connect_fixed_width_notify(move |view_column| {
                let width = view_column.fixed_width();
                let saved = column_widths::saved_width(column, width);
                if let (Some(saved), Some(title)) = (saved, title.upgrade()) {
                    title.update_property(&[gtk::accessible::Property::ValueNow(saved)]);
                }
                // -1 is no width of its own. GTK sets 0 when a title's end
                // is dragged past the column's start, which the limits
                // turn into the narrowest width, as for any other drag.
                if width >= 0 {
                    // A column with a width of its own stops filling the
                    // space: after a resize, every width is exact.
                    view_column.set_expand(false);
                    let mut clamped = column_widths::clamped_fixed_width(column, width);
                    // Size never gets narrower than its sizes in the list's
                    // font, whatever drags or keys ask.
                    if column == SortColumn::Size {
                        if let Some(view) = view.upgrade() {
                            clamped = clamped.max(view.size_floor());
                        }
                    }
                    if clamped != width {
                        view_column.set_fixed_width(clamped);
                    }
                }
            });
        }
    }

    /// The column view's row of titles.
    pub(crate) fn header(&self) -> Option<gtk::Widget> {
        self.column_view()
            .first_child()
            .filter(|child| child.css_name() == "header")
    }

    /// Each column with its title, in column order. A title is found by
    /// its column, never by its place among the header's children, which
    /// stop following the columns' order once a column moved
    /// ([`super::column_titles::ColumnTitles`]).
    pub(super) fn titles(&self) -> Vec<(SortColumn, gtk::Widget)> {
        let titles = self.titles_by_column();
        self.column_order()
            .into_iter()
            .filter_map(|column| Some((column, titles.title(column)?.clone())))
            .collect()
    }

    /// The shown column whose divider, at its title's end, is at (`x`,
    /// `y`), a position in `header`: the column before the divider. The
    /// divider is where GTK resizes a column (`gtk_column_view_in_resize_rect`):
    /// [`RESIZE_EDGE`] either side of the title's end, over the title's
    /// height, for every column but the column view's last; where two
    /// overlap, the later column's, as GTK picks.
    fn column_at_edge(&self, header: &gtk::Widget, x: f64, y: f64) -> Option<SortColumn> {
        let mut titles = self.titles();
        // GTK gives the column view's last column, shown or not, no
        // divider of its own.
        titles.pop();
        let right_to_left = self.direction() == gtk::TextDirection::Rtl;
        titles
            .iter()
            .rev()
            .filter(|(column, title)| {
                title.is_visible() && self.column(*column).is_some_and(|shown| shown.is_visible())
            })
            .filter_map(|(column, title)| Some((*column, title.compute_bounds(header)?)))
            .find(|(_, bounds)| {
                let end = if right_to_left {
                    bounds.x()
                } else {
                    bounds.x() + bounds.width()
                };
                let top = f64::from(bounds.y());
                (f64::from(end) - x).abs() <= RESIZE_EDGE
                    && (top..=top + f64::from(bounds.height())).contains(&y)
            })
            .map(|(column, _)| column)
    }

    /// Fits the column whose divider is at (`x`, `y`), a position in
    /// `header`, as a double-click on it does; `false` when there is no
    /// divider there.
    fn fit_column_at_edge(&self, header: &gtk::Widget, x: f64, y: f64) -> bool {
        let Some(column) = self.column_at_edge(header, x, y) else {
            return false;
        };
        self.fit_column(column);
        true
    }

    /// A press in the view, seen before the column view's own gestures.
    /// Presses in the titles' row are counted as GTK's click gesture on
    /// the row counts them; a press anywhere else in the view ends the
    /// series, and a press held and moved past the drag threshold ends
    /// it, as it ends GTK's. A second press of a double-click on a divider
    /// fits the column before it and goes no further: GTK's own
    /// double-click there would give the column its natural width, and
    /// the title under it would sort; a press right after it starts a new
    /// series. Any other press goes on, so a first press on a divider
    /// starts GTK's resize, and presses further into a title are its
    /// clicks.
    fn title_press(
        &self,
        event: &gdk::Event,
        last_press: &std::cell::Cell<Option<TitlePress>>,
    ) -> glib::Propagation {
        let held_and_moved = match event.event_type() {
            gdk::EventType::MotionNotify => event.modifier_state().contains(gdk::ModifierType::BUTTON1_MASK),
            gdk::EventType::TouchUpdate => true,
            _ => false,
        };
        if held_and_moved {
            self.forget_dragged_series(event, last_press);
            return glib::Propagation::Proceed;
        }
        // GTK's gesture on the row takes the primary button and touches
        // only, and lets other buttons pass without counting them.
        let is_press = match event.event_type() {
            gdk::EventType::ButtonPress => event
                .downcast_ref::<gdk::ButtonEvent>()
                .is_some_and(|press| press.button() == gdk::BUTTON_PRIMARY),
            gdk::EventType::TouchBegin => true,
            _ => false,
        };
        let Some(header) = self.header().filter(|_| is_press) else {
            return glib::Propagation::Proceed;
        };
        let Some((x, y)) = self
            .point_in(event, &header)
            .filter(|(x, y)| header.contains(*x, *y))
        else {
            last_press.set(None);
            return glib::Propagation::Proceed;
        };
        let Some((surface_x, surface_y)) = event.position() else {
            return glib::Propagation::Proceed;
        };
        let device = event.device();
        let press = TitlePress {
            time: event.time(),
            device: device.as_ref().map_or(0, |device| device.as_ptr() as usize),
            mouse: device.is_some_and(|device| device.source() == gdk::InputSource::Mouse),
            x: surface_x,
            y: surface_y,
        };
        let settings = self.settings();
        let interval = u32::try_from(settings.gtk_double_click_time()).unwrap_or_default();
        let distance = f64::from(settings.gtk_double_click_distance());
        let earlier = last_press
            .take()
            .filter(|earlier| earlier.continued_by(&press, interval, distance));
        // The series keeps the place it started at, as GTK's does.
        last_press.set(Some(earlier.map_or(press, |earlier| TitlePress {
            x: earlier.x,
            y: earlier.y,
            ..press
        })));
        if earlier.is_some() && self.fit_column_at_edge(&header, x, y) {
            last_press.set(None);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    }

    /// Ends the series of presses in `last_press` once `event`, a move of
    /// a button or finger held down, is on the view's own surface past
    /// the drag threshold from where the series started.
    fn forget_dragged_series(&self, event: &gdk::Event, last_press: &std::cell::Cell<Option<TitlePress>>) {
        let Some(series) = last_press.get() else {
            return;
        };
        let on_window = self
            .native()
            .is_some_and(|native| event.surface() == native.surface());
        let Some((x, y)) = event.position().filter(|_| on_window) else {
            return;
        };
        let threshold = f64::from(self.settings().gtk_dnd_drag_threshold());
        if series.moved_past(x, y, threshold) {
            last_press.set(None);
        }
    }

    /// Where `event` happened, as a position in `widget`; `None` for an
    /// event on another surface, such as a menu's popover parented to the
    /// view, whose positions are not the window's.
    fn point_in(&self, event: &gdk::Event, widget: &gtk::Widget) -> Option<(f64, f64)> {
        let native = self.native()?;
        if event.surface() != native.surface() {
            return None;
        }
        let (x, y) = event.position()?;
        // Events come in the surface's coordinates; the native widget
        // starts inside the surface, past any shadow.
        let (shadow_x, shadow_y) = native.surface_transform();
        #[expect(clippy::cast_possible_truncation, reason = "pointer positions are small")]
        let in_native = gtk::graphene::Point::new((x - shadow_x) as f32, (y - shadow_y) as f32);
        let point = native.compute_point(widget, &in_native)?;
        Some((f64::from(point.x()), f64::from(point.y())))
    }

    /// Left, Right and Home on `column`'s focused title.
    fn title_key(&self, column: SortColumn, key: gdk::Key) -> glib::Propagation {
        match key {
            gdk::Key::Left | gdk::Key::KP_Left => self.nudge_column(column, -NUDGE_STEP),
            gdk::Key::Right | gdk::Key::KP_Right => self.nudge_column(column, NUDGE_STEP),
            gdk::Key::Home | gdk::Key::KP_Home => self.fit_column(column),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }

    /// Makes `column` `step` pixels wider (narrower when negative), from
    /// the width it has on screen, within its limits.
    pub(crate) fn nudge_column(&self, column: SortColumn, step: i32) {
        let Some(view_column) = self.column(column) else {
            return;
        };
        let fixed = view_column.fixed_width();
        let current = if fixed > 0 {
            fixed
        } else {
            self.titles_by_column()
                .title(column)
                .map(WidgetExt::width)
                .unwrap_or_default()
        };
        view_column.set_expand(false);
        view_column.set_fixed_width(column_widths::clamped_fixed_width(column, current + step));
    }

    /// The width `column` has, in the pixels settings save and Choose
    /// Details shows: its own width, or for Name filling the spare width,
    /// the width of its title on screen.
    pub(crate) fn width_on_screen(&self, column: SortColumn) -> u32 {
        let fixed = self
            .column(column)
            .map_or(-1, |view_column| view_column.fixed_width());
        let on_screen = || {
            let title = self.titles_by_column().title(column)?;
            let bounds = title.compute_bounds(title)?;
            #[expect(clippy::cast_possible_truncation, reason = "a title's width fits in i32")]
            let width = bounds.width().round() as i32;
            Some(width)
        };
        let width = if fixed > 0 { Some(fixed) } else { on_screen() };
        let saved = width.and_then(|width| column_widths::saved_width(column, width));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a saved width is a positive number of pixels"
        )]
        let pixels = saved.map(|saved| saved.round() as u32);
        pixels
            .or_else(|| column_widths::start_width(column, None))
            .unwrap_or(*column_widths::width_limits(column).start())
    }

    /// Gives `column` a width of its own, `width` pixels as settings save
    /// it, as Choose Details does; Name then stops filling the spare
    /// width. The width is saved as a drag's is.
    pub(crate) fn set_column_width(&self, column: SortColumn, width: u32) {
        let Some(view_column) = self.column(column) else {
            return;
        };
        self.stop_following();
        view_column.set_expand(false);
        view_column.set_fixed_width(column_widths::fixed_width(column, Some(width)));
    }

    /// Fits `column` to its widest content among the first
    /// [`FIT_ITEM_LIMIT`] shown items (`fitColumn`), with only the room its
    /// cells keep beside it ([`column_widths::fitted_fixed_width`]), and
    /// never narrower than its title, as Windows File Explorer fits a
    /// column. Size fits its widest size, which becomes the narrowest it
    /// may be dragged to ([`Self::size_floor`]), not a 9.5 GB size.
    pub(crate) fn fit_column(&self, column: SortColumn) {
        let Some(view_column) = self.column(column) else {
            return;
        };
        let fitted = if column == SortColumn::Size {
            self.note_size_place();
            // A size shown further down than the items measured too.
            let fitted = self.measured_size_floor();
            self.set_size_floor(fitted);
            fitted
        } else {
            column_widths::fitted_fixed_width(column, self.widest_content(column))
        };
        let title = self.title_width(column);
        let fixed = if title > fitted {
            column_widths::clamped_fixed_width(column, title)
        } else {
            fitted
        };
        self.stop_following();
        view_column.set_expand(false);
        view_column.set_fixed_width(fixed);
    }

    /// Fits every shown column, as [`Self::fit_column`] fits one: Windows
    /// File Explorer's "Size all columns to fit" and Ctrl+plus on the
    /// number pad (VIEW-072).
    pub(crate) fn fit_all_columns(&self) {
        let shown: Vec<SortColumn> = self
            .view_columns()
            .filter(|(_, view_column)| view_column.is_visible())
            .map(|(column, _)| column)
            .collect();
        for column in shown {
            self.fit_column(column);
        }
    }

    /// The width `column`'s title needs to show its whole label: what its
    /// label and sort indicator need, and the title's padding and border
    /// around them. The title itself cannot say: GTK gives a title its
    /// column's fixed width whatever it holds.
    pub(crate) fn title_width(&self, column: SortColumn) -> i32 {
        let Some(title) = self.titles_by_column().title(column) else {
            return 0;
        };
        let Some(content) = title.first_child() else {
            return 0;
        };
        let needed = content.measure(gtk::Orientation::Horizontal, -1).1;
        needed + title_padding(title)
    }

    /// The narrowest Name's title is drawn, as GTK measures it while Name
    /// fills the room: the least its content needs, never less than the
    /// width folder-views.css asks of it
    /// ([`column_widths::NAME_TITLE_MIN_WIDTH`]), with its padding and
    /// border, which folder arrows widen by 10, and never less than the
    /// width larger text asks of it (`keep_room_for_names`). Its own
    /// measure cannot say once Name has a width of its own, as GTK then
    /// measures the title at that width. Name given less room than this
    /// makes the list scroll sideways, by as much as it lacks.
    pub(crate) fn name_title_minimum(&self) -> i32 {
        let Some(title) = self.titles_by_column().title(SortColumn::Name) else {
            return 0;
        };
        let content = title
            .first_child()
            .map_or(0, |content| content.measure(gtk::Orientation::Horizontal, -1).0);
        let drawn = content.max(column_widths::NAME_TITLE_MIN_WIDTH) + title_padding(title);
        drawn.max(title.width_request())
    }

    /// The middle of `column`'s shown title, a position in the titles'
    /// row.
    pub(crate) fn title_middle(&self, column: SortColumn) -> Option<f64> {
        let header = self.header()?;
        let title = self.titles_by_column().title(column)?;
        if !title.is_visible() {
            return None;
        }
        let bounds = title.compute_bounds(&header)?;
        Some(f64::from(bounds.x() + bounds.width() / 2.0))
    }

    /// The shown column whose title is under `x`, a position in the
    /// titles' row, as the titles' menu fits the column it was opened on.
    pub(crate) fn column_at(&self, x: f64) -> Option<SortColumn> {
        let header = self.header()?;
        let titles = self.titles();
        let shown = titles.iter().filter(|(_, title)| title.is_visible());
        shown
            .filter_map(|(column, title)| Some((*column, title.compute_bounds(&header)?)))
            .find(|(_, bounds)| {
                let start = f64::from(bounds.x());
                (start..start + f64::from(bounds.width())).contains(&x)
            })
            .map(|(column, _)| column)
    }

    /// The width in pixels of the widest content `column` shows for the
    /// first [`FIT_ITEM_LIMIT`] items ([`Self::content_widths`]).
    pub(crate) fn widest_content(&self, column: SortColumn) -> f64 {
        f64::from(self.content_widths(column).into_iter().max().unwrap_or_default())
    }

    /// How wide `column`'s content is for each of the first
    /// [`FIT_ITEM_LIMIT`] shown items, without the room its cells keep
    /// beside it ([`column_widths::fitted_fixed_width`] adds that). Every
    /// fit and the widths of a folder nobody resized measure through here
    /// ([`super::unresized`]); a column whose cells draw something else
    /// than their text measures it in [`Self::content_width`].
    pub(crate) fn content_widths(&self, column: SortColumn) -> Vec<i32> {
        let Some(model) = self.column_view().model() else {
            return Vec::new();
        };
        let shown = model.n_items().min(FIT_ITEM_LIMIT);
        let measure = CellMeasure {
            // The cells draw equal-width figures, which the column view's
            // own font may not.
            layout: self.cell_text_layout(None),
            dates: self.date_style(),
            counts_items: self.counts_items(),
            extensions: self.extensions(),
            #[expect(clippy::cast_possible_truncation, reason = "a few dozen pixels")]
            name_extras: self.name_cell_extras().ceil() as i32,
        };
        (0..shown)
            .filter_map(|position| model.item(position).and_downcast::<FileItem>())
            .map(|item| Self::content_width(column, &item, &measure))
            .collect()
    }

    /// How wide `column`'s content is for `item`: its text as the cells
    /// draw it, in Name the name shown, without the extension of a known
    /// type while extensions are hidden, and the item check box and the
    /// folder arrows' room before the icon.
    fn content_width(column: SortColumn, item: &FileItem, measure: &CellMeasure) -> i32 {
        let text = if column == SortColumn::Name {
            let entry = item.entry();
            shown_name(&entry.name, shows_whole(entry), measure.extensions).to_owned()
        } else {
            shown_cell_text(column, item, measure.dates, measure.counts_items)
        };
        measure.layout.set_text(&text);
        let text = measure.layout.pixel_size().0;
        match column {
            SortColumn::Name => text + measure.name_extras,
            _ => text,
        }
    }
}

/// What measuring a column's content needs once, whichever item it
/// measures.
struct CellMeasure {
    /// A layout in the cells' font and figures.
    layout: gtk::pango::Layout,
    /// How dates are written.
    dates: ox_core::format::DateStyle,
    /// Whether folders' Size says how many items they hold.
    counts_items: bool,
    /// Whether Name shows the extensions of known types.
    extensions: Extensions,
    /// The room Name's cells keep before the icon.
    name_extras: i32,
}

/// The padding and border of `title`: `width()` leaves them out, its
/// bounds, its border box, include them.
fn title_padding(title: &gtk::Widget) -> i32 {
    let outer = title.compute_bounds(title).map_or(0.0, |bounds| bounds.width());
    #[expect(clippy::cast_possible_truncation, reason = "a title's width fits in i32")]
    let padding = ((f64::from(outer) - f64::from(title.width())).ceil() as i32).max(0);
    padding
}

/// Tells screen readers that `title` resizes `column` from the keyboard,
/// and within which widths, as the web app's focusable separator did
/// (`aria-label`, `aria-valuemin`, `aria-valuemax`). The title keeps its
/// column's name as its label, so the resize text is its description;
/// [`DetailsView::install_column_fit`] keeps its current width.
fn describe_resizing(title: &gtk::Widget, column: SortColumn) {
    let limits = column_widths::width_limits(column);
    let description = ox_core::i18n::format_message(
        "Resize {label} column: Left and Right change its width, Home fits it",
        &[("label", column.label())],
    );
    title.update_property(&[
        gtk::accessible::Property::Description(&description),
        gtk::accessible::Property::ValueMin(f64::from(*limits.start())),
        gtk::accessible::Property::ValueMax(f64::from(*limits.end())),
    ]);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gtk::gio;
    use ox_core::settings::{Column, ColumnWidth};

    use super::*;
    use crate::folder_view::cells::CellOwners;
    use crate::folder_view::model::FolderModel;
    use crate::test_support::file_entry;
    use crate::test_support::harness::{wait_for, wait_until};
    use crate::test_support::{window_font, WINDOW_FONT_STACK};

    /// A details view showing files named `names`.
    fn view_of(names: &[&str]) -> (DetailsView, FolderModel) {
        let model = FolderModel::new();
        let store = gio::ListStore::new::<FileItem>();
        for name in names {
            store.append(&FileItem::new(file_entry(name)));
        }
        model.set_store(Some(&store));
        let view = DetailsView::new(&model, &CellOwners::new());
        view.column_view().set_model(Some(model.selection()));
        (view, model)
    }

    /// Fitting measures only the first 2,000 shown items: a longer name
    /// sorted after them does not widen the column (`fitColumn`).
    ///
    /// parity: PERF-005
    #[gtk::test]
    fn fitting_measures_at_most_the_first_2000_items() {
        let names: Vec<String> = (0..FIT_ITEM_LIMIT)
            .map(|number| format!("item {number:04}.txt"))
            .collect();
        let mut with_long_name: Vec<&str> = names.iter().map(String::as_str).collect();
        let (bounded, _model) = view_of(&with_long_name);
        with_long_name.push("zz a far longer name than every item before it in this folder.txt");
        let (with_more, model) = view_of(&with_long_name);

        assert_eq!(model.n_items(), FIT_ITEM_LIMIT + 1);
        assert!(
            (with_more.widest_content(SortColumn::Name) - bounded.widest_content(SortColumn::Name)).abs()
                < 0.5,
            "the 2,001st item is not measured"
        );
    }

    /// Home fits a column to its widest name; Left and Right step it by
    /// 10 pixels, never past its limits. The titles are focusable and
    /// describe their keys to screen readers.
    ///
    /// parity: VIEW-029, VIEW-030
    #[gtk::test]
    fn titles_fit_and_nudge_their_columns() {
        let long_name = "A rather long file name that needs a wide column.txt";
        let (view, _model) = view_of(&["a.txt", long_name]);
        let titles = view.titles();
        assert!(titles.iter().all(|(_, title)| title.is_focusable()));
        let name = view.column(SortColumn::Name).expect("a Name column");
        assert_eq!(
            view.title_key(SortColumn::Name, gdk::Key::Home),
            glib::Propagation::Stop
        );
        let widest = view.widest_content(SortColumn::Name);
        assert!(widest > 100.0, "the long name was measured");
        let fitted = column_widths::fitted_width(SortColumn::Name, widest);
        assert_eq!(
            name.fixed_width(),
            column_widths::fixed_width(SortColumn::Name, Some(fitted))
        );
        assert!(!name.expands(), "a fitted Name no longer fills the space");

        let size = view.column(SortColumn::Size).expect("a Size column");
        let before = size.fixed_width();
        view.title_key(SortColumn::Size, gdk::Key::Right);
        assert_eq!(size.fixed_width(), before + NUDGE_STEP);
        for _ in 0..20 {
            view.title_key(SortColumn::Size, gdk::Key::Left);
        }
        let narrowest = view.size_narrowest();
        assert_eq!(
            size.fixed_width(),
            narrowest,
            "Size stops where its text still fits"
        );
    }

    /// Windows 11 File Explorer shows no tooltip on its column titles;
    /// neither do these, nor anything inside them but the item check
    /// box's own "Select all".
    ///
    /// parity: VIEW-029
    #[gtk::test]
    fn column_titles_show_no_tooltip() {
        let (view, _model) = view_of(&["a.txt"]);
        let titles = view.titles();
        let mut widgets: Vec<gtk::Widget> = titles.iter().map(|(_, title)| title.clone()).collect();
        let mut tooltips = Vec::new();
        while let Some(widget) = widgets.pop() {
            // The item check box's "Select all" is no column title's.
            if widget.has_css_class("select-all") {
                continue;
            }
            if let Some(tooltip) = widget.tooltip_text() {
                tooltips.push(tooltip.to_string());
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                child = next.next_sibling();
                widgets.push(next);
            }
        }
        assert_eq!(tooltips, Vec::<String>::new());
        assert!(!titles.is_empty(), "the titles are there");
    }

    /// A double-click on a title's end edge fits that column, and the
    /// fitted width is reported to be saved once it settles.
    ///
    /// parity: VIEW-029, VIEW-032
    #[gtk::test]
    fn a_double_click_on_a_resize_edge_fits_and_saves_the_column() {
        let (view, _model) = view_of(&["a.txt", "A rather long file name that needs a wide column.txt"]);
        let window = gtk::Window::builder()
            .default_width(900)
            .default_height(300)
            .child(&view)
            .build();
        window.present();
        let header = view.header().expect("column titles");
        let titles = view.titles();
        let name_title = &titles[0].1;
        wait_until("the titles to be laid out", || name_title.width() > 0);
        let reported = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&reported);
        view.connect_columns_resized(move |widths| {
            sink.replace(Some(widths));
        });
        let bounds = name_title.compute_bounds(&header).expect("a laid-out title");
        let edge = f64::from(bounds.x() + bounds.width()) - 2.0;
        let middle = f64::from(bounds.y() + bounds.height() / 2.0);

        assert!(!view.fit_column_at_edge(&header, f64::from(bounds.x()) + 20.0, middle));
        assert!(
            !view.fit_column_at_edge(&header, edge + 8.0, middle),
            "6 pixels past the end is the next title, not the divider"
        );
        assert!(view.fit_column_at_edge(&header, edge, middle));

        let name = view.column(SortColumn::Name).expect("a Name column");
        let widest = view.widest_content(SortColumn::Name);
        let fitted = column_widths::fitted_width(SortColumn::Name, widest);
        assert_eq!(
            name.fixed_width(),
            column_widths::fixed_width(SortColumn::Name, Some(fitted))
        );
        wait_until("the fit to be reported", || reported.borrow().is_some());
        let widths: Vec<ColumnWidth> = reported.take().expect("reported widths");
        let saved = widths.iter().find(|width| width.column == Column::Name);
        assert_eq!(saved.map(|width| width.pixels), Some(f64::from(fitted)));
        window.destroy();
    }

    /// Presses continue a double-click as GTK's click gesture counts them:
    /// from the same device, within the double-click time of the press
    /// before, and for a mouse within the double-click distance of the
    /// first press; a finger or pen double-tap may land further apart, as
    /// GTK then still counts it as a double-click on the divider. A press
    /// held and moved past the drag threshold ends the series.
    ///
    /// parity: VIEW-029
    #[test]
    fn presses_continue_a_double_click_as_gtk_counts_them() {
        let first = TitlePress {
            time: 1_000,
            device: 1,
            mouse: true,
            x: 100.0,
            y: 10.0,
        };
        let at = |time, x: f64, device, mouse| TitlePress {
            time,
            device,
            mouse,
            x,
            y: 10.0,
        };
        assert!(first.continued_by(&at(1_200, 103.0, 1, true), 400, 5.0));
        assert!(
            !first.continued_by(&at(1_200, 107.0, 1, true), 400, 5.0),
            "a mouse 7 px away"
        );
        assert!(
            !first.continued_by(&at(1_500, 100.0, 1, true), 400, 5.0),
            "too late"
        );
        assert!(
            !first.continued_by(&at(1_200, 100.0, 2, true), 400, 5.0),
            "another device"
        );
        let tap = TitlePress {
            mouse: false,
            ..first
        };
        assert!(
            tap.continued_by(&at(1_200, 107.0, 1, false), 400, 5.0),
            "a finger 7 px away still double-taps, as GTK counts it"
        );
        assert!(
            !tap.continued_by(&at(1_500, 107.0, 1, false), 400, 5.0),
            "but not late"
        );
        // Held and moved: within the drag threshold the series goes on,
        // past it in either direction it ends.
        assert!(!first.moved_past(107.0, 16.0, 8.0));
        assert!(first.moved_past(108.0, 10.0, 8.0));
        assert!(first.moved_past(100.0, 2.0, 8.0));
    }

    /// "Size all columns to fit" fits every shown column to its widest
    /// text, and a column whose title is wider than its values to the
    /// title, Size too, not to a 9.5 GB size; hidden columns keep their
    /// widths (VIEW-072).
    ///
    /// parity: VIEW-072
    #[gtk::test]
    fn sizing_all_columns_fits_each_shown_one_and_keeps_its_title_whole() {
        let (view, _model) = view_of(&["a.txt", "A rather long file name that needs a wide column.txt"]);
        let window = gtk::Window::builder()
            .default_width(900)
            .default_height(300)
            .child(&view)
            .build();
        window.present();
        wait_until("the titles to be laid out", || {
            view.titles()
                .iter()
                .all(|(_, title)| !title.is_visible() || title.width() > 0)
        });
        let hidden: Vec<(SortColumn, i32)> = view
            .view_columns()
            .filter(|(_, column)| !column.is_visible())
            .map(|(column, view_column)| (column, view_column.fixed_width()))
            .collect();
        assert!(!hidden.is_empty(), "some columns are hidden by default");

        view.fit_all_columns();

        for (column, view_column) in view.view_columns().filter(|(_, column)| column.is_visible()) {
            let text = column_widths::fitted_fixed_width(column, view.widest_content(column));
            let title = view.title_width(column);
            assert!(title > 0, "{column:?} has a title");
            let expected = text.max(column_widths::clamped_fixed_width(column, title));
            assert_eq!(view_column.fixed_width(), expected, "{column:?}");
            assert!(!view_column.expands(), "{column:?}");
        }
        for (column, width) in hidden {
            let view_column = view.column(column).expect("the column");
            assert_eq!(view_column.fixed_width(), width, "{column:?} stays as it was");
        }
        window.destroy();
    }

    /// Dragging a title's edge sets its column's fixed width; the column
    /// holds it within its limits.
    ///
    /// parity: VIEW-028
    #[gtk::test]
    fn a_dragged_width_stays_within_the_column_limits() {
        let (view, _model) = view_of(&["a.txt"]);
        let name = view.column(SortColumn::Name).expect("a Name column");
        name.set_fixed_width(40);
        assert_eq!(
            name.fixed_width(),
            column_widths::clamped_fixed_width(SortColumn::Name, 40)
        );
        assert!(name.fixed_width() > 140, "Name keeps its 140-pixel minimum");
        name.set_fixed_width(0);
        assert_eq!(
            name.fixed_width(),
            column_widths::clamped_fixed_width(SortColumn::Name, 0),
            "a drag past the column's start leaves the narrowest Name, not none"
        );
        name.set_fixed_width(5_000);
        assert_eq!(
            name.fixed_width(),
            column_widths::clamped_fixed_width(SortColumn::Name, 5_000)
        );
    }

    /// Date modified starts wide enough for a late date and time at 125%
    /// text size (13-pixel text grows to 16.25 pixels) in the window's font
    /// stack (`base.css`), when one of its fonts is installed.
    ///
    /// parity: VIEW-028
    #[gtk::test]
    fn the_default_date_width_fits_a_date_and_time_at_125_percent() {
        let (view, _model) = view_of(&["a.txt"]);
        if let Err(fallback) = window_font(view.column_view()) {
            eprintln!(
                "none of the window's fonts is installed ({fallback} draws instead); nothing to measure"
            );
            return;
        }
        let layout = view
            .column_view()
            .create_pango_layout(Some("12/31/2026 11:59 PM"));
        let mut font = gtk::pango::FontDescription::from_string(WINDOW_FONT_STACK);
        font.set_absolute_size(16.25 * f64::from(gtk::pango::SCALE));
        layout.set_font_description(Some(&font));
        let text = layout.pixel_size().0;
        let column = view.column(SortColumn::Modified).expect("a Date modified column");
        let cell_padding = 12;
        assert!(
            text + cell_padding <= column.fixed_width(),
            "{text} pixels of text in a {}-pixel column",
            column.fixed_width()
        );
    }

    /// The pixels "9,999,999 KB", a Size of 9.5 GB, takes as the cells
    /// draw it: in the list's own font, which a larger desktop font or
    /// text size widens, with equal-width figures (`"tnum" 1` in
    /// folder-views.css).
    fn size_text_width(view: &DetailsView) -> i32 {
        let text = ox_core::format::column_size_text(Some(9_999_999 * 1024));
        let figures = gtk::pango::AttrList::new();
        figures.insert(gtk::pango::AttrFontFeatures::new("tnum 1"));
        let layout = view.column_view().create_pango_layout(Some(&text));
        layout.set_attributes(Some(&figures));
        layout.pixel_size().0
    }

    /// The room a Size cell's text has in a Size column `fixed` pixels
    /// wide: its padding (folder-views.css) is 12 pixels at the start and
    /// 12 at the end, only 4 as the last column, the list's own 14 drawn
    /// within it.
    fn size_text_room(fixed: i32) -> i32 {
        fixed - 12 - 12
    }

    /// Size's default and narrowest width follow the list's font: with a
    /// font as large as the desktop's at 125% text size, "9,999,999 KB"
    /// still fits a Size column nobody resized and one dragged as narrow
    /// as it goes while its sizes are not measured. A saved width the
    /// user's fit gave it, narrower than that, is kept, and a drag stops
    /// there; a Size cell showing a wider size does not widen the user's
    /// Size, as Windows cuts it short. A wider width the user chose is
    /// kept.
    ///
    /// parity: VIEW-028, VIEW-076
    #[gtk::test]
    fn size_fits_nine_digits_of_kilobytes_in_the_lists_own_font() {
        let (view, _model) = view_of(&["a.txt"]);
        let large = gtk::CssProvider::new();
        large.load_from_string("columnview { font-family: \"Noto Sans\", sans-serif; font-size: 18.3px; }");
        let display = gdk::Display::default().expect("a display");
        gtk::style_context_add_provider_for_display(&display, &large, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let window = gtk::Window::new();
        window.set_child(Some(&view));
        window.present();
        wait_until("the list to be shown", || view.column_view().is_mapped());
        let size = view.column(SortColumn::Size).expect("a Size column");
        let text = size_text_width(&view);
        let fits = |what: &str| {
            assert!(
                text <= size_text_room(size.fixed_width()),
                "{what}: {text} pixels of text in a {}-pixel column",
                size.fixed_width()
            );
        };
        let reported = Rc::new(RefCell::new(false));
        let sink = Rc::clone(&reported);
        view.connect_columns_resized(move |_| {
            sink.replace(true);
        });

        // Fixed's widths, as Windows', which measure no sizes.
        view.set_unresized_widths(ox_core::settings::UnresizedColumnWidths::Fixed);
        view.apply_column_widths(None);
        fits("the default width");
        size.set_fixed_width(0);
        fits("a drag past the column's start");

        // Date modified's 300 pixels make the widths the user's.
        let narrow = ox_core::settings::ColumnWidths {
            modified: Some(300),
            size: Some(80),
            ..Default::default()
        };
        view.apply_column_widths(Some(&narrow));
        assert_eq!(
            size.fixed_width(),
            column_widths::fixed_width(SortColumn::Size, Some(80)),
            "a narrower saved width is kept"
        );
        let saved = size.fixed_width();
        let nine_digits = ox_core::format::column_size_text(Some(column_widths::SIZE_THAT_FITS));
        view.keep_size_text_whole(&nine_digits);
        wait_for(std::time::Duration::from_millis(700));
        assert_eq!(
            size.fixed_width(),
            saved,
            "the user's Size does not widen by itself"
        );
        assert!(!*reported.borrow(), "nothing to save");
        size.set_fixed_width(0);
        assert_eq!(size.fixed_width(), saved, "a drag stops at the saved width");
        let wide = size.fixed_width() + 60;
        size.set_fixed_width(wide);
        assert_eq!(size.fixed_width(), wide, "a wider width the user chose is kept");

        gtk::style_context_remove_provider_for_display(&display, &large);
        window.destroy();
    }

    /// In Adwaita Sans, GNOME's font, the cells' equal-width figures are
    /// wider than the font's own: Size's narrowest, while its sizes are
    /// not measured, still holds a 9.5 GB size drawn with them and a
    /// cell's padding at both ends, as Size pads where it is not the last
    /// column.
    ///
    /// parity: VIEW-028, VIEW-076
    #[gtk::test]
    fn size_holds_a_large_size_in_equal_width_figures_when_not_last() {
        let (view, _model) = view_of(&["a.txt"]);
        let has_adwaita = view
            .column_view()
            .pango_context()
            .list_families()
            .iter()
            .any(|family| family.name() == "Adwaita Sans");
        if !has_adwaita {
            eprintln!("skipped: the font Adwaita Sans is not installed");
            return;
        }
        let adwaita = gtk::CssProvider::new();
        adwaita.load_from_string("columnview { font-family: \"Adwaita Sans\"; font-size: 18.3px; }");
        let display = gdk::Display::default().expect("a display");
        gtk::style_context_add_provider_for_display(&display, &adwaita, gtk::STYLE_PROVIDER_PRIORITY_USER);
        view.show_chosen_columns(vec![SortColumn::Modified, SortColumn::Size, SortColumn::Type]);
        // Fixed's widths, as Windows', which measure no sizes: Size's
        // narrowest holds a 9.5 GB size.
        view.set_unresized_widths(ox_core::settings::UnresizedColumnWidths::Fixed);
        let window = gtk::Window::new();
        window.set_child(Some(&view));
        window.present();
        wait_until("the list to be shown", || view.column_view().is_mapped());
        let order = view.column_order();
        let shown: Vec<_> = order
            .iter()
            .filter(|column| view.column(**column).is_some_and(|column| column.is_visible()))
            .collect();
        assert_ne!(
            shown.last(),
            Some(&&SortColumn::Size),
            "Size is not the last column: {shown:?}"
        );
        let text = ox_core::format::column_size_text(Some(9_999_999 * 1024));
        let plain = view.column_view().create_pango_layout(Some(&text)).pixel_size().0;
        let figures = size_text_width(&view);
        eprintln!("Adwaita Sans: {plain} pixels in its own figures, {figures} in equal-width ones");

        let size = view.column(SortColumn::Size).expect("a Size column");
        size.set_fixed_width(0);
        assert!(
            figures <= size_text_room(size.fixed_width()),
            "{figures} pixels of text in a {}-pixel column at its narrowest",
            size.fixed_width()
        );

        gtk::style_context_remove_provider_for_display(&display, &adwaita);
        window.destroy();
    }

    /// Name fills the spare width until it is resized; then its width is
    /// exact.
    ///
    /// parity: VIEW-031
    #[gtk::test]
    fn name_fills_the_width_until_it_is_resized() {
        let (view, _model) = view_of(&["a.txt"]);
        let name = view.column(SortColumn::Name).expect("a Name column");
        assert!(name.expands());
        name.set_fixed_width(320);
        assert!(!name.expands());
        assert_eq!(name.fixed_width(), 320);
    }
}
