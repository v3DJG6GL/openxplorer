// SPDX-License-Identifier: AGPL-3.0-only
//! A CSV or TSV file in the quick preview: its first [`ROW_LIMIT`] rows
//! and [`COLUMN_LIMIT`] columns in a table whose columns are lettered A,
//! B, C… as a spreadsheet letters them, read off the main thread by the
//! `csv` crate within [`BYTE_LIMIT`]. The fields' separator is found in
//! the text ([`separator`]), as a spreadsheet's import finds it. Cells
//! are selected as in a spreadsheet and copied as text it pastes as cells
//! ([`copied`]). A column is as wide as its widest cell, the table then
//! scrolling sideways, or all of them share the room, cut short
//! ([`Widths`]).

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::announcement::announce;
use crate::window::details_pane::{graphene_point, scroll_toward};
use crate::window::file_drop::SCROLL_TICK;
use crate::window::menu_popover::MenuPopover;

/// The most rows shown.
pub(super) const ROW_LIMIT: usize = 500;
/// The most columns shown.
pub(super) const COLUMN_LIMIT: usize = 50;
/// The most bytes read: the first rows of a large table.
const BYTE_LIMIT: u64 = 4 * 1024 * 1024;
/// The most characters of a field shown.
const FIELD_LIMIT: usize = 256;
/// The most characters of a cut field its tooltip shows.
const TOOLTIP_LIMIT: usize = 4096;
/// A selected cell's class.
const SELECTED: &str = "quick-table-selected";
/// The table's actions: `quick-table.copy` and `quick-table.select-all`,
/// as the text menu names its choices, and `quick-table.fit-window`.
const ACTIONS: &str = "quick-table";
/// What a cell needs beside its text: 6 px at each side and the line before
/// it (GTK's cell; resources/skin/quick-preview.css for the letters).
const CELL_ROOM: i32 = 13;
/// How many of a column's cells, the widest as their characters add up, are
/// measured as they are drawn.
const MEASURED: usize = 4;

/// The separators a table's fields may have: comma, semicolon (Excel's
/// where a comma is the decimal mark), tab and bar.
const SEPARATORS: [u8; 4] = *b",;\t|";
/// The rows read to find the separator.
const SAMPLE_ROWS: usize = 20;

/// The rows read of a table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Table {
    /// Each row's fields, at most [`COLUMN_LIMIT`], whole.
    pub rows: Vec<Vec<String>>,
    /// The most fields of a row shown.
    pub columns: usize,
    /// More rows or columns than shown, or a file cut by the limit.
    pub truncated: bool,
}

/// The table at `path`, its fields separated as [`separator`] finds,
/// `own` (the file type's) when nothing tells; `None` when it is no plain
/// file, no text or the read was cancelled. UTF-8, and UTF-16 after a
/// byte-order mark, as the Preview pane reads text. Blocks.
pub(super) fn read_table(path: &Path, own: u8, cancellable: &gio::Cancellable) -> Option<Table> {
    let file = super::open_plain_file(path)?;
    let mut bytes = Vec::new();
    file.take(BYTE_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if cancellable.is_cancelled() {
        return None;
    }
    let cut = u64::try_from(bytes.len()).unwrap_or(u64::MAX) > BYTE_LIMIT;
    let text = crate::window::details_pane::decoded_text(&bytes, cut)?;
    let mut table = parse_text(&text, own);
    table.truncated |= cut;
    Some(table)
}

/// The rows of `text`, fields separated as [`separator`] finds, `own`
/// when nothing tells; Excel's first line `sep=;` names it, and is no row.
pub(super) fn parse_text(text: &str, own: u8) -> Table {
    if let Some((named, rest)) = named_separator(text) {
        return parse_table(rest.as_bytes(), named);
    }
    parse_table(text.as_bytes(), separator(text, own))
}

/// The separator Excel's first line `sep=X` names, and the text after
/// that line.
fn named_separator(text: &str) -> Option<(u8, &str)> {
    let (line, rest) = text.split_once('\n').unwrap_or((text, ""));
    let named = line.trim_end_matches('\r').strip_prefix("sep=")?;
    match named.as_bytes() {
        [byte] if byte.is_ascii() && !matches!(byte, b'"' | b'\r') => Some((*byte, rest)),
        _ => None,
    }
}

/// The separator of `text`'s fields: of [`SEPARATORS`], the one whose
/// first rows have more than one field most evenly, then whose fields
/// hold the fewest others, so that the decimal commas of "1,5;2,5" are no
/// separators; `own` on a tie, and for a table of one column.
fn separator(text: &str, own: u8) -> u8 {
    let mut best = (own, Fit::of(text, own));
    for candidate in SEPARATORS.into_iter().filter(|&candidate| candidate != own) {
        let fit = Fit::of(text, candidate);
        if fit > best.1 {
            best = (candidate, fit);
        }
    }
    best.0
}

/// How well a separator splits a table's first rows, better as greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fit {
    /// The rows have more than one field.
    splits: bool,
    /// Of every thousand rows, those with the most usual number of fields.
    evenness: usize,
    /// Of every thousand fields, those that hold no other separator but a
    /// decimal comma.
    cleanness: usize,
}

impl Fit {
    /// How `separator` splits the first [`SAMPLE_ROWS`] rows of `text`.
    fn of(text: &str, separator: u8) -> Self {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(separator)
            .from_reader(text.as_bytes());
        let mut counts = Vec::new();
        let (mut fields, mut clean) = (0_usize, 0_usize);
        let mut record = csv::ByteRecord::new();
        while counts.len() < SAMPLE_ROWS && matches!(reader.read_byte_record(&mut record), Ok(true)) {
            counts.push(record.len());
            fields += record.len();
            clean += record.iter().filter(|field| is_clean(field, separator)).count();
        }
        let usual = (1..=counts.iter().copied().max().unwrap_or(1))
            .max_by_key(|&count| (counts.iter().filter(|&&each| each == count).count(), count))
            .unwrap_or(1);
        let even = counts.iter().filter(|&&count| count == usual).count();
        Self {
            splits: usual > 1,
            evenness: even * 1000 / counts.len().max(1),
            cleanness: clean * 1000 / fields.max(1),
        }
    }
}

/// Whether `field` holds none of the [`SEPARATORS`] but `separator`, or
/// is a number with a decimal comma ("-1.250,5") where `separator` is no
/// comma.
fn is_clean(field: &[u8], separator: u8) -> bool {
    let others = SEPARATORS.iter().filter(|&&other| other != separator);
    if !others.clone().any(|other| field.contains(other)) {
        return true;
    }
    let number = field.trim_ascii();
    let number = number.strip_prefix(b"-").unwrap_or(number);
    let Some(comma) = number.iter().position(|&byte| byte == b',') else {
        return false;
    };
    let (whole, decimals) = (&number[..comma], &number[comma + 1..]);
    separator != b','
        && whole.first().is_some_and(u8::is_ascii_digit)
        && whole.iter().all(|&byte| byte.is_ascii_digit() || byte == b'.')
        && !decimals.is_empty()
        && decimals.iter().all(u8::is_ascii_digit)
}

/// The rows of `bytes`, UTF-8 text, fields separated by `delimiter`,
/// quotes as RFC 4180 has them; rows may have different numbers of
/// fields.
pub(super) fn parse_table(bytes: &[u8], delimiter: u8) -> Table {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(bytes);
    let mut table = Table::default();
    let mut record = csv::ByteRecord::new();
    while let Ok(true) = reader.read_byte_record(&mut record) {
        if table.rows.len() == ROW_LIMIT {
            table.truncated = true;
            break;
        }
        if record.len() > COLUMN_LIMIT {
            table.truncated = true;
        }
        let row: Vec<String> = record
            .iter()
            .take(COLUMN_LIMIT)
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect();
        table.columns = table.columns.max(row.len());
        table.rows.push(row);
    }
    table
}

/// The title of the column at `index`: A … Z, AA, AB …, as a spreadsheet
/// letters them.
pub(super) fn column_title(index: usize) -> String {
    let mut number = index + 1;
    let mut title = Vec::new();
    while number > 0 {
        let rest = (number - 1) % 26;
        title.push(b'A' + u8::try_from(rest).unwrap_or(0));
        number = (number - 1) / 26;
    }
    title.reverse();
    String::from_utf8(title).unwrap_or_default()
}

/// A cell: its row and its column.
pub(super) type Place = (usize, usize);

/// What the table shows, and which of its cells are selected: the
/// rectangle from the cell a selection began at to the one it goes to.
#[derive(Debug, Default)]
struct Cells {
    rows: Vec<Vec<String>>,
    columns: usize,
    anchor: Cell<Option<Place>>,
    focus: Cell<Option<Place>>,
    /// Every cell's widget made.
    widgets: RefCell<Vec<CellWidget>>,
}

/// What shows a cell.
#[derive(Debug, Clone)]
enum CellWidget {
    /// A list item, which shows one row after another, and its column.
    Item(glib::WeakRef<gtk::ListItem>, usize),
    /// A widget that always shows this cell.
    Fixed(glib::WeakRef<gtk::Widget>, Place),
}

impl CellWidget {
    /// The widget drawn selected, and the cell it shows now.
    fn shown(&self) -> Option<(gtk::Widget, Place)> {
        match self {
            Self::Item(item, column) => {
                let item = item.upgrade()?;
                Some((item.child()?.parent()?, Cells::place_of(&item, *column)?))
            }
            Self::Fixed(widget, place) => Some((widget.upgrade()?, *place)),
        }
    }
}

impl Cells {
    /// The top left and bottom right cells selected.
    fn selection(&self) -> Option<(Place, Place)> {
        let ((a_row, a_column), (f_row, f_column)) = self.anchor.get().zip(self.focus.get())?;
        Some((
            (a_row.min(f_row), a_column.min(f_column)),
            (a_row.max(f_row), a_column.max(f_column)),
        ))
    }

    /// The whole text of the cell at `place`; empty past a short row's end.
    fn field(&self, (row, column): Place) -> &str {
        self.rows
            .get(row)
            .and_then(|fields| fields.get(column))
            .map_or("", String::as_str)
    }

    /// The cell `item`, of `column`, shows.
    fn place_of(item: &gtk::ListItem, column: usize) -> Option<Place> {
        let row = item.position();
        (row != gtk::INVALID_LIST_POSITION).then(|| (usize::try_from(row).unwrap_or(usize::MAX), column))
    }

    /// Draws `cell` selected or not.
    fn mark(&self, cell: &CellWidget) {
        if let Some((widget, place)) = cell.shown() {
            crate::window::widget_tree::toggle_class(&widget, SELECTED, self.is_selected(place));
        }
    }

    /// Whether the cell at `place` is selected.
    fn is_selected(&self, (row, column): Place) -> bool {
        self.selection().is_some_and(|((top, left), (bottom, right))| {
            (top..=bottom).contains(&row) && (left..=right).contains(&column)
        })
    }

    /// Draws every cell shown, selected or not.
    fn mark_all(&self) {
        let widgets = self.widgets.borrow().clone();
        for cell in &widgets {
            self.mark(cell);
        }
    }

    /// Selects from `anchor` to `focus`, or nothing.
    fn select(&self, anchor: Option<Place>, focus: Option<Place>) {
        self.anchor.set(anchor);
        self.focus.set(focus);
        self.mark_all();
    }

    /// The cell under `widget`, a cell's label or one of its ancestors.
    fn place_under(&self, widget: &gtk::Widget) -> Option<Place> {
        let widgets = self.widgets.borrow();
        let shown: Vec<_> = widgets.iter().filter_map(CellWidget::shown).collect();
        std::iter::successors(Some(widget.clone()), WidgetExt::parent)
            .find_map(|widget| shown.iter().find(|(cell, _)| *cell == widget))
            .map(|(_, place)| *place)
    }
}

/// The cells from `top_left` to `bottom_right` of `cells` as text: one
/// cell's own, several as lines of fields between tabs, which a
/// spreadsheet pastes as cells; a field with a tab, a line break or a
/// quote is quoted as a spreadsheet quotes it.
fn copied(cells: &Cells, (top, left): Place, (bottom, right): Place) -> String {
    if (top, left) == (bottom, right) {
        return cells.field((top, left)).to_owned();
    }
    let quoted = |field: &str| -> String {
        if field.contains(['\t', '\n', '\r', '"']) {
            format!("\"{}\"", field.replace('"', "\"\""))
        } else {
            field.to_owned()
        }
    };
    (top..=bottom)
        .map(|row| {
            (left..=right)
                .map(|column| quoted(cells.field((row, column))))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The text of `field` a cell shows: its first [`FIELD_LIMIT`]
/// characters.
fn shown(field: &str) -> &str {
    field
        .char_indices()
        .nth(FIELD_LIMIT)
        .map_or(field, |(end, _)| &field[..end])
}

/// `text` for a tooltip, cut after [`TOOLTIP_LIMIT`] characters.
pub(super) fn tooltip_text(text: &str) -> String {
    let mut shown: String = text.chars().take(TOOLTIP_LIMIT).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    shown
}

/// The widths of the table's columns.
#[derive(Debug, Default)]
struct Widths {
    /// The columns share the room, cut short, rather than each being as
    /// wide as its widest cell.
    fit_window: Cell<bool>,
    /// What each column's widest cell needs, measured once it matters.
    contents: OnceCell<Vec<i32>>,
    /// The widths set last: a column with another one was resized by the
    /// user, and keeps it until the other fit is chosen.
    set: RefCell<Vec<i32>>,
}

impl Widths {
    /// Gives the columns of `view`, which shows `cells`, their widths: as
    /// wide as their contents, but none wider than the room shown, or none
    /// of their own, so that GTK fits them all in it.
    fn apply(&self, view: &gtk::ColumnView, cells: &Cells) {
        let room = view
            .hadjustment()
            .map_or(0.0, |across| across.page_size())
            .max(0.0);
        #[expect(clippy::cast_possible_truncation, reason = "a width on the screen")]
        let widest = if room > 0.0 { room as i32 } else { i32::MAX };
        let contents =
            (!self.fit_window.get()).then(|| self.contents.get_or_init(|| contents_widths(view, cells)));
        let mut set = self.set.borrow_mut();
        set.resize(cells.columns, -1);
        let columns = view.columns();
        for (index, before) in (0_u32..).zip(set.iter_mut()) {
            let Some(column) = columns.item(index).and_downcast::<gtk::ColumnViewColumn>() else {
                continue;
            };
            if column.fixed_width() == *before {
                *before = contents
                    .and_then(|contents| contents.get(index as usize))
                    .map_or(-1, |&width| width.min(widest));
                column.set_fixed_width(*before);
            }
        }
    }

    /// Chooses how wide the columns of `view` are, also those the user
    /// resized.
    fn choose(&self, view: &gtk::ColumnView, cells: &Cells, fit_window: bool) {
        self.fit_window.set(fit_window);
        let columns = view.columns();
        self.set.replace(
            columns
                .iter::<gtk::ColumnViewColumn>()
                .filter_map(|column| Some(column.ok()?.fixed_width()))
                .collect(),
        );
        self.apply(view, cells);
    }
}

/// How wide each column of `cells` is with its widest cell, or its letter,
/// whole, in `view`'s font. Measuring each of up to 25,000 fields as it is
/// drawn takes over a second, so their characters' own widths are added up,
/// and only the [`MEASURED`] widest of a column are measured.
fn contents_widths(view: &gtk::ColumnView, cells: &Cells) -> Vec<i32> {
    let mut characters: HashMap<char, i32> = HashMap::new();
    let mut added_up = |text: &str| -> i32 {
        text.lines()
            .map(|line| {
                line.chars()
                    // Ideographs and what follows them are as wide as one.
                    .map(|character| character.min('\u{4e00}'))
                    .map(|character| {
                        *characters.entry(character).or_insert_with(|| {
                            let layout = view.create_pango_layout(Some(character.encode_utf8(&mut [0; 4])));
                            layout.size().0
                        })
                    })
                    .fold(0, i32::saturating_add)
            })
            .max()
            .unwrap_or(0)
    };
    (0..cells.columns)
        .map(|column| {
            let mut texts: Vec<(i32, &str)> = (0..cells.rows.len())
                .map(|row| shown(cells.field((row, column))))
                .map(|text| (added_up(text), text))
                .collect();
            texts.sort_unstable_by_key(|&(width, _)| std::cmp::Reverse(width));
            texts.truncate(MEASURED);
            let letter = column_title(column);
            texts
                .iter()
                .map(|&(_, text)| text)
                .chain([letter.as_str()])
                .map(|text| view.create_pango_layout(Some(text)).pixel_size().0)
                .max()
                .unwrap_or(0)
                + CELL_ROOM
        })
        .collect()
}

/// A scrolling table of `table`'s rows, its columns sharing the room when
/// `fit_window`, else as wide as their contents. A click selects a cell, a
/// drag or Shift+click a rectangle of them; `quick-table.copy` and
/// `quick-table.select-all` copy and select, as Ctrl+C, Ctrl+A and the
/// right-click menu ask. A press, and the menu as it closes, give the
/// keyboard to `take_keyboard`'s choice, so that no row of the table
/// takes it.
pub(super) fn table_view(table: Table, fit_window: bool, take_keyboard: impl Fn() + 'static) -> gtk::Widget {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    for row in 0..table.rows.len() {
        store.append(&glib::BoxedAnyObject::new(row));
    }
    let cells = Rc::new(Cells {
        rows: table.rows,
        columns: table.columns,
        ..Cells::default()
    });
    let view = gtk::ColumnView::builder()
        .model(&gtk::NoSelection::new(Some(store)))
        .show_column_separators(true)
        .show_row_separators(true)
        .reorderable(false)
        .can_focus(false)
        .build();
    // Added, not set: setting the classes would drop the `view` and
    // `column-separators` ones GTK gives the view, and with them the lines
    // between the columns and under the column letters.
    view.add_css_class("quick-preview-table");
    view.add_css_class("quick-preview-scrolled");
    for index in 0..cells.columns {
        let factory = gtk::SignalListItemFactory::new();
        let made = Rc::clone(&cells);
        factory.connect_setup(move |_, item| {
            let item = item
                .downcast_ref::<gtk::ListItem>()
                .expect("a column view's items are list items");
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(40)
                .has_tooltip(true)
                .build();
            let tooltips = Rc::downgrade(&made);
            label.connect_query_tooltip(move |label, _, _, _, tooltip| {
                let Some(cells) = tooltips.upgrade() else {
                    return false;
                };
                let Some(place) = cells.place_under(label.upcast_ref()) else {
                    return false;
                };
                let field = cells.field(place);
                let cut = label.layout().is_ellipsized() || shown(field).len() < field.len();
                if cut {
                    tooltip.set_text(Some(&tooltip_text(field)));
                }
                cut
            });
            item.set_child(Some(&label));
            made.widgets
                .borrow_mut()
                .push(CellWidget::Item(item.downgrade(), index));
        });
        let bound = Rc::downgrade(&cells);
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
            let (Some(cells), Some(label)) = (bound.upgrade(), item.child().and_downcast::<gtk::Label>())
            else {
                return;
            };
            if let Some(place) = Cells::place_of(item, index) {
                label.set_text(shown(cells.field(place)));
            }
            cells.mark(&CellWidget::Item(item.downgrade(), index));
        });
        let column = gtk::ColumnViewColumn::builder()
            .title(column_title(index))
            .factory(&factory)
            .resizable(true)
            // The last column takes the room left, so the table fills the card.
            .expand(index + 1 == cells.columns)
            .build();
        view.append_column(&column);
    }
    let take_keyboard: Rc<dyn Fn()> = Rc::new(take_keyboard);
    select_by_pointer(view.upcast_ref(), &cells, Rc::clone(&take_keyboard));
    offer_menu(view.upcast_ref(), &cells, take_keyboard);
    let actions = add_actions(view.upcast_ref(), &cells);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&view)
        .hexpand(true)
        .vexpand(true)
        .build();
    keep_widths(&view, &cells, fit_window, &scroller.hadjustment(), &actions);
    scroller.upcast()
}

/// Gives `view`'s columns their widths once its font is known, and again as
/// the room `across` scrolls gets another width; `quick-table.fit-window`
/// chooses them.
fn keep_widths(
    view: &gtk::ColumnView,
    cells: &Rc<Cells>,
    fit_window: bool,
    across: &gtk::Adjustment,
    actions: &gio::SimpleActionGroup,
) {
    let widths = Rc::new(Widths::default());
    widths.fit_window.set(fit_window);
    let (mapped, shown) = (Rc::clone(&widths), Rc::clone(cells));
    view.connect_map(move |view| mapped.apply(view, &shown));
    let (follows, shown) = (Rc::clone(&widths), Rc::clone(cells));
    across.connect_page_size_notify(glib::clone!(
        #[weak]
        view,
        move |_| {
            // Not while GTK lays the table out.
            let (follows, shown) = (Rc::clone(&follows), Rc::clone(&shown));
            glib::idle_add_local_once(glib::clone!(
                #[weak]
                view,
                move || {
                    if view.is_mapped() {
                        follows.apply(&view, &shown);
                    }
                }
            ));
        }
    ));
    // Columns made narrower with the table scrolled to its end: GTK moves the
    // scroll bar back only once it placed them, which leaves them out of
    // view until they are placed again.
    across.connect_upper_notify(glib::clone!(
        #[weak]
        view,
        move |_| {
            glib::idle_add_local_once(glib::clone!(
                #[weak]
                view,
                move || view.queue_allocate()
            ));
        }
    ));
    let fit = gio::SimpleAction::new("fit-window", Some(glib::VariantTy::BOOLEAN));
    let chosen = Rc::downgrade(cells);
    fit.connect_activate(glib::clone!(
        #[weak]
        view,
        move |_, fit_window| {
            if let (Some(cells), Some(fit_window)) =
                (chosen.upgrade(), fit_window.and_then(glib::Variant::get::<bool>))
            {
                widths.choose(&view, &cells, fit_window);
            }
        }
    ));
    actions.add_action(&fit);
}

/// The cell at `point` of `view`, if one is there.
fn place_at(view: &gtk::Widget, cells: &Cells, (x, y): (f64, f64)) -> Option<Place> {
    let picked = view.pick(x, y, gtk::PickFlags::DEFAULT)?;
    cells.place_under(&picked)
}

/// Whether `point` of `view` is in its header, the columns' titles.
fn is_in_header(view: &gtk::Widget, (x, y): (f64, f64)) -> bool {
    view.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|picked| {
        std::iter::successors(Some(picked), WidgetExt::parent).any(|widget| widget.css_name() == "header")
    })
}

/// The rows of `view`: a column view's part that scrolls down, else all of
/// it.
fn rows_of(view: &gtk::Widget) -> gtk::Widget {
    std::iter::successors(view.first_child(), WidgetExt::next_sibling)
        .find(|child| child.css_name() == "listview")
        .unwrap_or_else(|| view.clone())
}

/// The scroller `view` is in.
fn scroller_of(view: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    view.ancestor(gtk::ScrolledWindow::static_type()).and_downcast()
}

/// Selects to the cell at `point` of `view`, or, past the rows shown, to
/// the nearest one shown.
fn select_to(view: &gtk::Widget, cells: &Cells, (x, y): (f64, f64)) {
    let shown = rows_of(view)
        .compute_bounds(view)
        // Scrolled sideways, the rows run on past the view.
        .and_then(|rows| rows.intersection(&view.compute_bounds(view)?));
    let point = shown.map_or((x, y), |shown| {
        let (left, top) = (f64::from(shown.x()), f64::from(shown.y()));
        let (right, bottom) = (left + f64::from(shown.width()), top + f64::from(shown.height()));
        (
            x.clamp(left + 1.0, (right - 2.0).max(left + 1.0)),
            y.clamp(top + 1.0, (bottom - 2.0).max(top + 1.0)),
        )
    });
    if let Some(place) = place_at(view, cells, point) {
        if cells.focus.get() != Some(place) {
            cells.select(cells.anchor.get(), Some(place));
        }
    }
}

/// Where a drag over the cells holds the pointer, in the table's
/// coordinates, and what scrolls the table while it is held near or past
/// the rows' edge, as the document pages scroll.
#[derive(Default)]
struct Held {
    pointer: Cell<(f64, f64)>,
    timer: RefCell<Option<glib::SourceId>>,
}

impl Held {
    /// Scrolls `view` toward the pointer and selects to the cell under
    /// it, every tick until [`Held::stop`].
    fn scroll(self: &Rc<Self>, view: &gtk::Widget, cells: &Rc<Cells>) {
        if self.timer.borrow().is_some() {
            return;
        }
        let held = Rc::downgrade(self);
        let cells = Rc::downgrade(cells);
        let timer = glib::timeout_add_local(
            SCROLL_TICK,
            glib::clone!(
                #[weak]
                view,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let (Some(held), Some(cells)) = (held.upgrade(), cells.upgrade()) else {
                        return glib::ControlFlow::Break;
                    };
                    let pointer = held.pointer.get();
                    let at = |inside: &gtk::Widget| view.compute_point(inside, &graphene_point(pointer));
                    let scroller = scroller_of(&view);
                    if let Some((scroller, across, down)) = scroller.and_then(|scroller| {
                        let across = at(scroller.upcast_ref())?;
                        Some((scroller, across, at(&rows_of(&view))?))
                    }) {
                        // The rows scroll down, the view with its letters
                        // sideways.
                        let at = (f64::from(across.x()), f64::from(down.y()));
                        scroll_toward(at, &scroller.hadjustment(), &scroller.vadjustment());
                    }
                    select_to(&view, &cells, pointer);
                    glib::ControlFlow::Continue
                }
            ),
        );
        self.timer.replace(Some(timer));
    }

    /// Stops scrolling.
    fn stop(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }
}

/// A press on a cell selects it, or with Shift the rectangle from the
/// cell selected before; a drag selects the rectangle to the cell the
/// pointer is over, and held near or past the rows' edge scrolls them.
/// A press beside the cells selects none; one on the columns' titles is
/// theirs, to resize them.
fn select_by_pointer(view: &gtk::Widget, cells: &Rc<Cells>, take_keyboard: Rc<dyn Fn()>) -> gtk::GestureDrag {
    let drag = gtk::GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    let held = Rc::new(Held::default());
    let pressed = Rc::downgrade(cells);
    drag.connect_drag_begin(glib::clone!(
        #[weak]
        view,
        move |drag, x, y| {
            let Some(cells) = pressed.upgrade() else { return };
            if is_in_header(&view, (x, y)) {
                drag.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            take_keyboard();
            let Some(place) = place_at(&view, &cells, (x, y)) else {
                cells.select(None, None);
                drag.set_state(gtk::EventSequenceState::Denied);
                return;
            };
            drag.set_state(gtk::EventSequenceState::Claimed);
            let extends = drag.current_event_state().contains(gdk::ModifierType::SHIFT_MASK)
                && cells.anchor.get().is_some();
            let anchor = if extends { cells.anchor.get() } else { Some(place) };
            cells.select(anchor, Some(place));
        }
    ));
    let moved = Rc::downgrade(cells);
    let moves = Rc::clone(&held);
    drag.connect_drag_update(glib::clone!(
        #[weak]
        view,
        move |drag, across, down| {
            let (Some(cells), Some((x, y))) = (moved.upgrade(), drag.start_point()) else {
                return;
            };
            moves.pointer.set((x + across, y + down));
            // Only once it moves: a click on a cell at the edge stays there.
            moves.scroll(&view, &cells);
            select_to(&view, &cells, (x + across, y + down));
        }
    ));
    let ended = Rc::downgrade(cells);
    drag.connect_drag_end(glib::clone!(
        #[weak]
        view,
        move |_, _, _| {
            held.stop();
            if ended.upgrade().is_some_and(|cells| cells.selection().is_some()) {
                announce(
                    &view,
                    &ox_core::i18n::gettext("Text selected"),
                    gtk::AccessibleAnnouncementPriority::Medium,
                );
            }
        }
    ));
    view.add_controller(drag.clone());
    drag
}

/// A right-click on a cell selects it, unless it is selected already, and
/// opens the text menu: Copy and Select all.
fn offer_menu(view: &gtk::Widget, cells: &Rc<Cells>, take_keyboard: Rc<dyn Fn()>) {
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let clicked = Rc::downgrade(cells);
    click.connect_pressed(glib::clone!(
        #[weak]
        view,
        move |click, _, x, y| {
            let Some(cells) = clicked.upgrade() else { return };
            let Some((row, column)) = place_at(&view, &cells, (x, y)) else {
                return;
            };
            // The table takes no keyboard, so neither would a menu of its
            // own: its scroller keeps the menu.
            #[expect(clippy::cast_possible_truncation, reason = "a pointer position fits in f32")]
            let point = gtk::graphene::Point::new(x as f32, y as f32);
            let Some((owner, at)) = scroller_of(&view)
                .and_then(|owner| Some((owner.clone(), view.compute_point(&owner, &point)?)))
            else {
                return;
            };
            click.set_state(gtk::EventSequenceState::Claimed);
            if !cells.is_selected((row, column)) {
                cells.select(Some((row, column)), Some((row, column)));
            }
            let menu = MenuPopover::kept_by(&owner, "table-text-menu");
            let after = Rc::clone(&take_keyboard);
            menu.after_close(move |_| after());
            menu.set_entries(crate::window::details_pane::text_menu(true));
            #[expect(clippy::cast_possible_truncation, reason = "a pointer position fits in i32")]
            menu.set_pointing_to(Some(&gdk::Rectangle::new(at.x() as i32, at.y() as i32, 1, 1)));
            menu.popup();
        }
    ));
    view.add_controller(click);
}

/// `quick-table.copy` copies the cells selected and `quick-table.select-all`
/// selects them all, each saying so to screen readers as the document's
/// pages do.
fn add_actions(view: &gtk::Widget, cells: &Rc<Cells>) -> gio::SimpleActionGroup {
    let say = |view: &gtk::Widget, message: &str| {
        announce(view, message, gtk::AccessibleAnnouncementPriority::Medium);
    };
    let copy = gio::SimpleAction::new("copy", None);
    let copying = Rc::downgrade(cells);
    copy.connect_activate(glib::clone!(
        #[weak]
        view,
        move |_, _| {
            let Some(cells) = copying.upgrade() else { return };
            if let Some((top_left, bottom_right)) = cells.selection() {
                view.clipboard().set_text(&copied(&cells, top_left, bottom_right));
                say(&view, &ox_core::i18n::gettext("Text copied"));
            }
        }
    ));
    let select_all = gio::SimpleAction::new("select-all", None);
    let selecting = Rc::downgrade(cells);
    select_all.connect_activate(glib::clone!(
        #[weak]
        view,
        move |_, _| {
            let Some(cells) = selecting.upgrade() else { return };
            if let (Some(last_row), Some(last_column)) =
                (cells.rows.len().checked_sub(1), cells.columns.checked_sub(1))
            {
                cells.select(Some((0, 0)), Some((last_row, last_column)));
                say(&view, &ox_core::i18n::gettext("Text selected"));
            }
        }
    ));
    let actions = gio::SimpleActionGroup::new();
    actions.add_action(&copy);
    actions.add_action(&select_all);
    view.insert_action_group(ACTIONS, Some(&actions));
    actions
}

/// The selection of a table that shows each cell with a widget of its own,
/// as a formatted Markdown file's does (`markdown/table.rs`).
#[derive(Debug, Clone)]
pub(super) struct FixedCells(Rc<Cells>);

impl FixedCells {
    /// Selects the cells of `view` as [`table_view`]'s are: each of `rows`
    /// has a field for every one of the `columns`, and `widgets` show them.
    /// A press gives the keyboard to `take_keyboard`'s choice; one that
    /// moves nowhere is a click, which `clicked` is told of.
    pub(super) fn select_in(
        view: &gtk::Widget,
        (rows, columns): (Vec<Vec<String>>, usize),
        widgets: &[(gtk::Widget, Place)],
        take_keyboard: Rc<dyn Fn()>,
        clicked: impl Fn(f64, f64) + 'static,
    ) -> Self {
        let fixed = |(widget, place): &(gtk::Widget, Place)| CellWidget::Fixed(widget.downgrade(), *place);
        let cells = Rc::new(Cells {
            rows,
            columns,
            widgets: RefCell::new(widgets.iter().map(fixed).collect()),
            ..Cells::default()
        });
        select_by_pointer(view, &cells, Rc::clone(&take_keyboard)).connect_drag_end(glib::clone!(
            #[weak]
            view,
            move |drag, across, down| {
                #[expect(clippy::cast_possible_truncation, reason = "a pointer position fits in i32")]
                let moved = view.drag_check_threshold(0, 0, across as i32, down as i32);
                if let Some((x, y)) = drag.start_point().filter(|_| !moved) {
                    clicked(x, y);
                }
            }
        ));
        offer_menu(view, &cells, take_keyboard);
        add_actions(view, &cells);
        Self(cells)
    }

    /// Whether cells are selected.
    pub(super) fn has_selection(&self) -> bool {
        self.0.selection().is_some()
    }

    /// Selects no cell.
    pub(super) fn deselect(&self) {
        if self.has_selection() {
            self.0.select(None, None);
        }
    }
}

/// Runs the text menu's choice `name`, `copy` or `select-all`, on the
/// table `view` shows; whether it is a table.
pub(super) fn run_choice(view: &impl IsA<gtk::Widget>, name: &str) -> bool {
    view.activate_action(&format!("{ACTIONS}.{name}"), None).is_ok()
}

/// Has the columns of the table `view` shows share the room, cut short, or
/// each be as wide as its contents.
pub(super) fn fit_columns(view: &gtk::ColumnView, fit_window: bool) {
    // Another list, such as an archive's, has no such action.
    let _ = view.activate_action(&format!("{ACTIONS}.fit-window"), Some(&fit_window.to_variant()));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quoted fields keep their separators and line breaks; rows may be
    /// ragged; a table longer or wider than shown says so.
    #[test]
    fn tables_are_read_as_their_rows_and_columns() {
        let table = parse_table(b"Name,Amount\n\"Rent, May\",900\n\"Two\nlines\",5,extra\n", b',');
        assert_eq!(
            table.rows,
            vec![
                vec!["Name".to_owned(), "Amount".to_owned()],
                vec!["Rent, May".to_owned(), "900".to_owned()],
                vec!["Two\nlines".to_owned(), "5".to_owned(), "extra".to_owned()],
            ]
        );
        assert_eq!(table.columns, 3);
        assert!(!table.truncated);

        let tabs = parse_table(b"a\tb\n1\t2\n", b'\t');
        assert_eq!(tabs.rows[1], vec!["1".to_owned(), "2".to_owned()]);

        let long = "x\n".repeat(ROW_LIMIT + 1);
        let table = parse_table(long.as_bytes(), b',');
        assert_eq!(table.rows.len(), ROW_LIMIT);
        assert!(table.truncated);
        let wide = vec!["v"; COLUMN_LIMIT + 5].join(",");
        let table = parse_table(wide.as_bytes(), b',');
        assert_eq!(table.columns, COLUMN_LIMIT);
        assert!(table.truncated);
    }

    /// The fields' separator is found in the text: a semicolon file named
    /// .csv, decimal commas in it, a bar, a tab; Excel's "sep=" line names
    /// it and is left out; a table of one column stays one, also with a
    /// comma in a field; on a tie the file type's own wins.
    ///
    /// parity: VIEW-080
    #[test]
    fn the_separator_is_found_in_the_text() {
        let columns = |text: &str, own: u8| parse_text(text, own).rows;
        let semicolons = columns("Name;Amount;Price\nRent;1,5;2,5\nFood;3;4\n", b',');
        assert_eq!(semicolons[1], ["Rent", "1,5", "2,5"]);
        let decimals = columns("1,5;2,5\n3,5;4,25\n-1.250,5;7\n", b',');
        assert_eq!(decimals[0], ["1,5", "2,5"]);
        assert_eq!(decimals[2], ["-1.250,5", "7"]);
        let commas = columns("Name,Note\nA,\"x;y\"\nB,z\n", b',');
        assert_eq!(commas[1], ["A", "x;y"]);
        assert_eq!(columns("a|b|c\n1|2|3\n", b',')[1], ["1", "2", "3"]);
        assert_eq!(columns("a\tb\n1\t2\n", b',')[1], ["1", "2"]);
        assert_eq!(columns("a,b\n1,2\n", b'\t')[1], ["1", "2"], "a .tsv with commas");
        let named = columns("sep=;\r\na;b,c\r\n1;2\r\n", b',');
        assert_eq!(named, [vec!["a", "b,c"], vec!["1", "2"]]);
        let single = columns("Names\nAnna\n\"Berg, Tom\"\n", b',');
        assert_eq!(single, [vec!["Names"], vec!["Anna"], vec!["Berg, Tom"]]);
        // Two columns either way: the type's own.
        assert_eq!(columns("a,b;c\nd,e;f\n", b',')[0], ["a", "b;c"]);
        assert_eq!(columns("a,b;c\nd,e;f\n", b';')[0], ["a,b", "c"]);
    }

    /// UTF-16 with its byte-order mark, which Excel's "Unicode Text"
    /// writes, reads as UTF-8 does.
    ///
    /// parity: VIEW-080
    #[test]
    fn utf16_tables_are_read() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("Sales.csv");
        let mut bytes = vec![0xff, 0xfe];
        for unit in "Stadt;Umsatz\nKöln;1,5\n".encode_utf16() {
            bytes.extend(unit.to_le_bytes());
        }
        std::fs::write(&path, bytes).expect("written");
        let table = read_table(&path, b',', &gio::Cancellable::new()).expect("a table");
        assert_eq!(table.rows[1], ["Köln", "1,5"]);
    }

    /// The columns of the largest table read are as wide as their widest
    /// cell drawn, whichever characters make it so, found without drawing
    /// each of its 25,000 fields.
    ///
    /// parity: VIEW-080
    #[gtk::test]
    fn the_widest_cell_is_found_in_the_largest_table() {
        let mut state = 7_usize;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            state / 65_536 % below
        };
        let letters: Vec<char> = "ilW mñ.,0Ä字é".chars().collect();
        let rows: Vec<Vec<String>> = (0..ROW_LIMIT)
            .map(|_| {
                (0..COLUMN_LIMIT)
                    .map(|column| {
                        let long = if column == 0 {
                            FIELD_LIMIT + 9
                        } else {
                            1 + next(160)
                        };
                        (0..long).map(|_| letters[next(letters.len())]).collect()
                    })
                    .collect()
            })
            .collect();
        let cells = Cells {
            rows,
            columns: COLUMN_LIMIT,
            ..Cells::default()
        };
        let view = gtk::ColumnView::new(None::<gtk::NoSelection>);
        let start = std::time::Instant::now();
        let found = contents_widths(&view, &cells);
        let quick = start.elapsed();
        let start = std::time::Instant::now();
        let drawn = |column: usize| {
            (0..ROW_LIMIT)
                .map(|row| {
                    let text = shown(cells.field((row, column)));
                    view.create_pango_layout(Some(text)).pixel_size().0
                })
                .max()
                .expect("rows")
        };
        let whole: Vec<i32> = (0..COLUMN_LIMIT)
            .map(|column| drawn(column) + CELL_ROOM)
            .collect();
        println!("25,000 fields: {quick:?}, each drawn {:?}", start.elapsed());
        assert_eq!(found, whole);
    }

    /// One cell is copied as it is; several as lines of fields between
    /// tabs, a field with a tab, a line break or a quote quoted, a short
    /// row's missing fields empty.
    ///
    /// parity: VIEW-080
    #[test]
    fn cells_are_copied_as_a_spreadsheet_pastes_them() {
        let cells = Cells {
            rows: vec![
                vec![
                    "Pier".to_owned(),
                    "Two\nlines".to_owned(),
                    "say \"hi\"".to_owned(),
                ],
                vec!["a\tb".to_owned()],
            ],
            columns: 3,
            ..Cells::default()
        };
        assert_eq!(copied(&cells, (0, 1), (0, 1)), "Two\nlines");
        assert_eq!(
            copied(&cells, (0, 0), (1, 2)),
            "Pier\t\"Two\nlines\"\t\"say \"\"hi\"\"\"\n\"a\tb\"\t\t"
        );
        let long = "x".repeat(FIELD_LIMIT + 10);
        assert_eq!(shown(&long).chars().count(), FIELD_LIMIT);
        assert_eq!(shown("Pier"), "Pier");
    }

    #[test]
    fn columns_are_lettered_as_a_spreadsheet_letters_them() {
        assert_eq!(column_title(0), "A");
        assert_eq!(column_title(25), "Z");
        assert_eq!(column_title(26), "AA");
        assert_eq!(column_title(49), "AX");
    }
}
