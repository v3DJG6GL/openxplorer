// SPDX-License-Identifier: AGPL-3.0-only
//! A CSV or TSV file in the quick preview: its first [`ROW_LIMIT`] rows
//! and [`COLUMN_LIMIT`] columns in a table whose columns are lettered A,
//! B, C… as a spreadsheet letters them, read off the main thread by the
//! `csv` crate within [`BYTE_LIMIT`]. The fields' separator is found in
//! the text ([`separator`]), as a spreadsheet's import finds it.

use std::io::Read;
use std::path::Path;

use gtk::prelude::*;
use gtk::{gio, glib};

/// The most rows shown.
pub(super) const ROW_LIMIT: usize = 500;
/// The most columns shown.
pub(super) const COLUMN_LIMIT: usize = 50;
/// The most bytes read: the first rows of a large table.
const BYTE_LIMIT: u64 = 4 * 1024 * 1024;
/// The most characters of a field shown.
const FIELD_LIMIT: usize = 256;
/// The separators a table's fields may have: comma, semicolon (Excel's
/// where a comma is the decimal mark), tab and bar.
const SEPARATORS: [u8; 4] = *b",;\t|";
/// The rows read to find the separator.
const SAMPLE_ROWS: usize = 20;

/// The rows read of a table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Table {
    /// Each row's fields, at most [`COLUMN_LIMIT`].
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
            .map(|field| {
                let text = String::from_utf8_lossy(field);
                text.chars().take(FIELD_LIMIT).collect()
            })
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

/// A scrolling table of `table`'s rows.
pub(super) fn table_view(table: Table) -> gtk::Widget {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    for row in table.rows {
        store.append(&glib::BoxedAnyObject::new(row));
    }
    let view = gtk::ColumnView::builder()
        .model(&gtk::NoSelection::new(Some(store)))
        .show_column_separators(true)
        .show_row_separators(true)
        .reorderable(false)
        .css_classes(["quick-preview-table", "quick-preview-scrolled"])
        .build();
    for index in 0..table.columns {
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let label = gtk::Label::builder()
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(40)
                .build();
            item.downcast_ref::<gtk::ListItem>()
                .expect("a column view's items are list items")
                .set_child(Some(&label));
        });
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("a list item");
            let Some(label) = item.child().and_downcast::<gtk::Label>() else {
                return;
            };
            let text = item
                .item()
                .and_downcast::<glib::BoxedAnyObject>()
                .and_then(|row| row.borrow::<Vec<String>>().get(index).cloned())
                .unwrap_or_default();
            label.set_text(&text);
        });
        let column = gtk::ColumnViewColumn::builder()
            .title(column_title(index))
            .factory(&factory)
            .resizable(true)
            // The last column takes the room left, so the table fills the card.
            .expand(index + 1 == table.columns)
            .build();
        view.append_column(&column);
    }
    gtk::ScrolledWindow::builder()
        .child(&view)
        .hexpand(true)
        .vexpand(true)
        .build()
        .upcast()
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

    #[test]
    fn columns_are_lettered_as_a_spreadsheet_letters_them() {
        assert_eq!(column_title(0), "A");
        assert_eq!(column_title(25), "Z");
        assert_eq!(column_title(26), "AA");
        assert_eq!(column_title(49), "AX");
    }
}
