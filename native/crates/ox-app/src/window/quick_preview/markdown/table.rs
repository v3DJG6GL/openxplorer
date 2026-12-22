// SPDX-License-Identifier: AGPL-3.0-only
//! A table of a formatted Markdown file: a grid of labels in a scroller of
//! its own, across, whose cells are selected and copied as those of Quick
//! preview's tables ([`FixedCells`]).

use std::fmt::Write as _;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use ox_core::markdown::{Inline, Side, Style, Table};

use super::super::table::{run_choice, FixedCells, Place};
use super::view::{pixels, tooltip_of, CODE_SCALE};
use super::TABLE;
use crate::window::widget_tree::toggle_class;

/// The most letters a cell is wide before its words wrap.
const CELL_CHARS: i32 = 80;
/// The room a scroll bar across takes under a table, in pixels.
const SCROLL_BAR: i32 = 12;

/// A table in the text.
#[derive(Debug, Clone)]
pub(super) struct MarkdownTable {
    /// The scroller, and under it the note of a table that is cut.
    column: gtk::Box,
    scroller: gtk::ScrolledWindow,
    grid: gtk::Grid,
    /// By row, then by column.
    cells: Rc<[Vec<gtk::Label>]>,
    selection: FixedCells,
}

impl MarkdownTable {
    /// Shows `table`; `pressed` is told of a press on it, and `clicked` of
    /// a click on a link: its cell, and its place among the cell's links.
    pub(super) fn new(
        table: &Table,
        pressed: Rc<dyn Fn()>,
        clicked: impl Fn(Place, usize) + 'static,
    ) -> Self {
        let grid = gtk::Grid::builder().halign(gtk::Align::Start).build();
        let mut cells = Vec::with_capacity(table.rows.len());
        let mut places = Vec::new();
        for (row, fields) in table.rows.iter().enumerate() {
            let mut labels = Vec::with_capacity(fields.len());
            for (column, field) in fields.iter().enumerate() {
                let label = cell(field, table.columns.get(column).copied().unwrap_or_default());
                toggle_class(&label, "head", row == 0);
                toggle_class(&label, "first", column == 0);
                grid.attach(
                    &label,
                    i32::try_from(column).unwrap_or(i32::MAX),
                    i32::try_from(row).unwrap_or(i32::MAX),
                    1,
                    1,
                );
                places.push((label.clone().upcast(), (row, column)));
                labels.push(label);
            }
            cells.push(labels);
        }
        let scroller = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            // Always shown while the table is wider than its room.
            .overlay_scrolling(false)
            .child(&grid)
            .build();
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .halign(gtk::Align::Start)
            .css_classes([TABLE])
            .build();
        column.append(&scroller);
        if table.cut {
            let words = ox_core::i18n::gettext("Only the first rows and columns are shown.");
            let note = gtk::Label::builder()
                .label(words)
                .xalign(0.0)
                .wrap(true)
                .css_classes(["note"])
                .build();
            column.append(&note);
        }
        let words = |fields: &Vec<Inline>| fields.iter().map(Inline::words).collect();
        let rows = (table.rows.iter().map(words).collect(), table.columns.len());
        let cells: Rc<[Vec<gtk::Label>]> = cells.into();
        let links: Vec<Vec<_>> = table
            .rows
            .iter()
            .map(|fields| fields.iter().map(|field| field.links.clone()).collect())
            .collect();
        let grid_seen = grid.downgrade();
        let click = move |x: f64, y: f64| {
            let picked = grid_seen
                .upgrade()
                .and_then(|grid| Some((grid.pick(x, y, gtk::PickFlags::DEFAULT)?, grid)));
            let Some((label, grid)) = picked.and_then(|(cell, grid)| {
                let label = cell.downcast::<gtk::Label>().ok()?;
                Some((label, grid))
            }) else {
                return;
            };
            let (column, row, ..) = grid.query_child(&label);
            let (Ok(row), Ok(column)) = (usize::try_from(row), usize::try_from(column)) else {
                return;
            };
            let place = grid.compute_point(&label, &gtk::graphene::Point::new(pixels_at(x), pixels_at(y)));
            let links = links.get(row).and_then(|row| row.get(column));
            let link = links.zip(place).and_then(|(links, place)| {
                let at = (f64::from(place.x()), f64::from(place.y()));
                link_at(&label, links, at)
            });
            if let Some(link) = link {
                clicked((row, column), link);
            }
        };
        let selection = FixedCells::select_in(grid.upcast_ref(), rows, &places, pressed, click);
        Self {
            column,
            scroller,
            grid,
            cells,
            selection,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Widget {
        self.column.upcast_ref()
    }

    /// The label of the cell at `place`.
    pub(super) fn cell(&self, (row, column): Place) -> Option<gtk::Label> {
        self.cells.get(row)?.get(column).cloned()
    }

    /// Writes the words of `table`, code among them on `shade` and the
    /// descriptions of pictures in `muted`.
    pub(super) fn write(&self, table: &Table, shade: &gdk::RGBA, muted: &gdk::RGBA) {
        for (fields, labels) in table.rows.iter().zip(self.cells.iter()) {
            for (field, label) in fields.iter().zip(labels) {
                if field.spans.is_empty() && field.links.is_empty() {
                    continue;
                }
                label.set_markup(&markup(field, shade, muted));
                // The page has the keyboard and goes from link to link.
                label.set_focusable(false);
            }
        }
    }

    /// Makes the table as wide as it is with letters `zoom` times their
    /// size, at most `room` pixels, where it scrolls.
    pub(super) fn fit(&self, room: i32, zoom: f64) {
        let class = format!("zoom-{}", pixels(zoom * 100.0));
        if !self.column.has_css_class(&class) {
            for class in self.column.css_classes() {
                if class.starts_with("zoom-") {
                    self.column.remove_css_class(&class);
                }
            }
            self.column.add_css_class(&class);
        }
        let (_, width, ..) = self.grid.measure(gtk::Orientation::Horizontal, -1);
        let (_, height, ..) = self.grid.measure(gtk::Orientation::Vertical, width);
        let scrolls = width > room;
        self.scroller.set_hscrollbar_policy(if scrolls {
            gtk::PolicyType::Automatic
        } else {
            gtk::PolicyType::Never
        });
        self.scroller.set_size_request(
            width.min(room.max(1)),
            height + if scrolls { SCROLL_BAR } else { 0 },
        );
    }

    /// Whether cells are selected.
    pub(super) fn has_selection(&self) -> bool {
        self.selection.has_selection()
    }

    /// Selects no cell.
    pub(super) fn deselect(&self) {
        self.selection.deselect();
    }

    /// Copies the cells selected.
    pub(super) fn copy(&self) {
        run_choice(&self.grid, "copy");
    }

    /// Draws all of the table selected, with the text around it.
    pub(super) fn set_in_selection(&self, selected: bool) {
        toggle_class(&self.column, "in-selection", selected);
    }

    /// Scrolls the cell at `place` into view, in the table and in `view`,
    /// the text the table is in.
    pub(super) fn show_cell(&self, place: Place, view: &gtk::TextView) {
        let Some(cell) = self.cell(place) else { return };
        let show = |inside: &gtk::Widget, across: Option<gtk::Adjustment>, down: Option<gtk::Adjustment>| {
            let Some(bounds) = cell.compute_bounds(inside) else {
                return;
            };
            let scroll = |along: Option<gtk::Adjustment>, start: f32, length: f32| {
                let Some(along) = along else { return };
                let (start, end) = (f64::from(start), f64::from(start + length));
                let by = if start < 0.0 {
                    start
                } else {
                    (end - along.page_size()).clamp(0.0, start)
                };
                along.set_value(along.value() + by);
            };
            scroll(across, bounds.x(), bounds.width());
            scroll(down, bounds.y(), bounds.height());
        };
        show(
            self.scroller.upcast_ref(),
            Some(self.scroller.hadjustment()),
            None,
        );
        show(view.upcast_ref(), None, view.vadjustment());
    }
}

/// The label of a cell with the words of `field`, at the `side` of its
/// column.
fn cell(field: &Inline, side: Side) -> gtk::Label {
    let (xalign, justify) = match side {
        Side::Start => (0.0, gtk::Justification::Left),
        Side::Middle => (0.5, gtk::Justification::Center),
        Side::End => (1.0, gtk::Justification::Right),
    };
    let label = gtk::Label::builder()
        .label(&field.text)
        .xalign(xalign)
        .justify(justify)
        .valign(gtk::Align::Fill)
        .yalign(0.0)
        .css_classes(["cell"])
        .build();
    // Never narrower than it shows: a cell that may wrap further is measured
    // at its narrowest, and then the table is as high as that needs.
    let longest = field.text.lines().map(|line| line.chars().count()).max();
    if longest > usize::try_from(CELL_CHARS).ok() {
        label.set_wrap(true);
        label.set_wrap_mode(pango::WrapMode::WordChar);
        label.set_width_chars(CELL_CHARS);
        label.set_max_width_chars(CELL_CHARS);
    }
    if field.links.is_empty() {
        return label;
    }
    // GTK must not open anything itself.
    label.connect_activate_link(|_, _| glib::Propagation::Stop);
    label.set_has_tooltip(true);
    let links = field.links.clone();
    label.connect_query_tooltip(move |label, x, y, by_keyboard, tooltip| {
        let link = link_at(label, &links, (f64::from(x), f64::from(y)));
        let link = link.and_then(|link| links.get(link)).filter(|_| !by_keyboard);
        let words = link.and_then(|link| tooltip_of(&link.target));
        if let Some(words) = &words {
            tooltip.set_text(Some(words));
        }
        words.is_some()
    });
    label
}

/// Which of a cell's `links` is at `point` of its `label`.
fn link_at(label: &gtk::Label, links: &[ox_core::markdown::Link], (x, y): (f64, f64)) -> Option<usize> {
    let layout = label.layout();
    let (left, top) = label.layout_offsets();
    let units = |pixels: f64| pango::units_from_double(pixels);
    let (inside, byte, _) = layout.xy_to_index(units(x - f64::from(left)), units(y - f64::from(top)));
    if !inside {
        return None;
    }
    let text = layout.text();
    let at = text.get(..usize::try_from(byte).ok()?)?.chars().count();
    links.iter().position(|link| link.range.contains(&at))
}

/// The words of `field` as Pango markup; the address of a link is its
/// place among the field's links, so GTK is told no real one.
fn markup(field: &Inline, shade: &gdk::RGBA, muted: &gdk::RGBA) -> String {
    /// The looks, by their place in the counts below.
    const LOOKS: [Style; 5] = [
        Style::Strong,
        Style::Emphasis,
        Style::Strikethrough,
        Style::Code,
        Style::Description,
    ];
    // Where a look begins or ends: +1 or -1 of it.
    let mut changes: Vec<(usize, usize, i32)> = Vec::new();
    for span in &field.spans {
        let look = LOOKS.iter().position(|look| *look == span.style).unwrap_or(0);
        changes.push((span.range.start, look, 1));
        changes.push((span.range.end, look, -1));
    }
    changes.sort_unstable();
    let mut changes = changes.into_iter().peekable();
    let mut links = field.links.iter().enumerate().peekable();
    let mut counts = [0; LOOKS.len()];
    let mut markup = String::with_capacity(field.text.len() * 2);
    let mut open_link: Option<usize> = None;
    let mut words = String::new();
    let flush = |words: &mut String, counts: &[i32; LOOKS.len()], markup: &mut String| {
        if words.is_empty() {
            return;
        }
        let mut span = String::from("<span");
        for (count, look) in counts.iter().zip(LOOKS) {
            if *count <= 0 {
                continue;
            }
            let _ = match look {
                Style::Strong => write!(span, " weight=\"bold\""),
                Style::Emphasis => write!(span, " style=\"italic\""),
                Style::Strikethrough => write!(span, " strikethrough=\"true\""),
                Style::Code => write!(
                    span,
                    " face=\"monospace\" size=\"{}%\" background=\"{}\" bgalpha=\"{}%\"",
                    pixels(CODE_SCALE * 100.0),
                    hex(shade),
                    percent(shade.alpha()),
                ),
                Style::Description => write!(span, " foreground=\"{}\"", hex(muted)),
            };
        }
        let _ = write!(markup, "{span}>{}</span>", glib::markup_escape_text(words));
        words.clear();
    };
    for (at, letter) in field.text.chars().enumerate() {
        if open_link.is_some_and(|end| end <= at) {
            flush(&mut words, &counts, &mut markup);
            markup.push_str("</a>");
            open_link = None;
        }
        while let Some((_, look, change)) = changes.next_if(|(place, ..)| *place <= at) {
            flush(&mut words, &counts, &mut markup);
            counts[look] += change;
        }
        while let Some((index, link)) = links.next_if(|(_, link)| link.range.start <= at) {
            if open_link.is_none() && link.range.end > at {
                flush(&mut words, &counts, &mut markup);
                let _ = write!(markup, "<a href=\"{index}\">");
                open_link = Some(link.range.end);
            }
        }
        words.push(letter);
    }
    flush(&mut words, &counts, &mut markup);
    if open_link.is_some() {
        markup.push_str("</a>");
    }
    markup
}

/// `colour` without its opacity, as markup names it.
fn hex(colour: &gdk::RGBA) -> String {
    let part = |value: f32| pixels(f64::from(value) * 255.0);
    format!(
        "#{:02x}{:02x}{:02x}",
        part(colour.red()),
        part(colour.green()),
        part(colour.blue())
    )
}

/// `share` of one in percent, at least 1, as markup wants it.
fn percent(share: f32) -> i32 {
    pixels(f64::from(share) * 100.0).max(1)
}

#[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
fn pixels_at(place: f64) -> f32 {
    place as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use ox_core::markdown::parse;

    /// A cell's words keep their looks; signs of markup in them are words,
    /// and a link's address is not in the markup.
    ///
    /// parity: PROP-046
    #[test]
    fn a_cell_is_marked_up_without_its_addresses() {
        let text = "| Name |\n|---|\n| **Pier <b>** [*all* & more](https://example.com/\"x) `a<b` |\n";
        let document = parse(text).expect("formatted");
        let field = &document.tables[0].rows[1][0];
        let markup = markup(field, &gdk::RGBA::new(0.0, 0.0, 0.0, 0.1), &gdk::RGBA::BLACK);
        assert!(!markup.contains("example"), "{markup}");
        assert!(markup.contains("<a href=\"0\">"), "{markup}");
        let (_, words, _) = pango::parse_markup(
            &markup
                .replace("<a href=\"0\">", "<span>")
                .replace("</a>", "</span>"),
            '\0',
        )
        .expect("valid markup");
        assert_eq!(words, field.text);
    }
}
