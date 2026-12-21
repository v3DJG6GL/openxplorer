// SPDX-License-Identifier: AGPL-3.0-only
//! The text of a PDF's pages, word by word with where each stands on its
//! page, so that a document's preview, whose pages are pictures, can be
//! selected and copied (VIEW-079).
//!
//! Poppler's `pdftotext`, which comes with the `pdftoppm` that draws the
//! pages, reads them in the same sandbox and within the same limits
//! ([`super::pdf_pages`]); its answer is refused past
//! [`TEXT_SIZE_LIMIT`]. It gives the words in reading order, in lines and
//! blocks. A spreadsheet's are put into rows instead ([`in_rows`]), as
//! poppler reads a table one column after the other.

use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, pango};

use super::{documents, read_output, run_poppler, Sandbox, Workspace, INSIDE, TIMEOUT};

/// The poppler program that reads a PDF's text.
const PROGRAM: &str = "pdftotext";

/// The name of the file it writes in its folder.
const OUTPUT: &str = "page.html";

/// The largest answer read, in bytes: about 80,000 words, far more than
/// the few pages asked for at a time hold.
const TEXT_SIZE_LIMIT: u64 = 8 * 1024 * 1024;

/// How wide the gap between two words is at least, as a share of the
/// line's height, for a space between them: poppler also splits a word
/// where its font changes.
const SPACE: f64 = 0.1;

/// How wide it is at least between two cells of a spreadsheet's row: a
/// space is about a quarter of the line's height.
const CELL_GAP: f64 = 0.5;

/// A part of a page, in points from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Area {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
}

impl Area {
    /// The smallest area around both.
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// How far (`x`, `y`) is from it, across and down; 0 inside.
    fn distance(self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            (self.left - x).max(x - self.right).max(0.0),
            (self.top - y).max(y - self.bottom).max(0.0),
        )
    }
}

/// Which way a line of text runs on the page as it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Direction {
    #[default]
    Right,
    Left,
    Down,
    Up,
}

impl Direction {
    /// Where a line whose first word is at `first` and last at `last` runs.
    fn between(first: Area, last: Area) -> Self {
        let (across, down) = (last.left - first.left, last.top - first.top);
        match (across.abs() >= down.abs(), across < 0.0, down < 0.0) {
            (true, false, _) => Self::Right,
            (true, true, _) => Self::Left,
            (false, _, false) => Self::Down,
            (false, _, true) => Self::Up,
        }
    }

    /// Whether the line runs up or down the page.
    fn is_vertical(self) -> bool {
        matches!(self, Self::Down | Self::Up)
    }

    /// Where `area` begins and ends along the line.
    fn along(self, area: Area) -> (f64, f64) {
        match self {
            Self::Right => (area.left, area.right),
            Self::Left => (-area.right, -area.left),
            Self::Down => (area.top, area.bottom),
            Self::Up => (-area.bottom, -area.top),
        }
    }

    /// How tall the letters of `area` are.
    fn height(self, area: Area) -> f64 {
        if self.is_vertical() {
            area.right - area.left
        } else {
            area.bottom - area.top
        }
    }
}

/// What stands before a word in the text copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Break {
    None,
    Space,
    /// The next cell of a spreadsheet's row.
    Tab,
    Line,
}

/// A word and where it stands.
#[derive(Debug, Clone, PartialEq)]
struct Word {
    text: String,
    area: Area,
    before: Break,
}

/// A line of a page: its words, and its direction.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    words: Range<usize>,
    area: Area,
    direction: Direction,
}

/// The words of a page, in reading order.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct PageText {
    /// The page's width and height in points, before it is turned.
    size: (f64, f64),
    words: Vec<Word>,
    lines: Vec<Line>,
    /// The lines of each block, a paragraph or a column's part, and where
    /// it stands.
    blocks: Vec<(Range<usize>, Area)>,
}

impl PageText {
    /// The page's width in points as it is shown in a picture `aspect`
    /// times as wide as tall: poppler gives the size of a page turned on
    /// its side as it was before, but its words where they are shown.
    pub(crate) fn shown_width(&self, aspect: f64) -> f64 {
        let (width, height) = self.size;
        let off = |shape: f64| (shape / aspect).ln().abs();
        if width > 0.0 && height > 0.0 && aspect > 0.0 && off(height / width) < off(width / height) {
            height
        } else {
            width
        }
    }

    /// How many words it has.
    pub(crate) fn len(&self) -> usize {
        self.words.len()
    }

    /// The word at `point`, or in the space right beside it; `None` away
    /// from the text.
    pub(crate) fn word_at(&self, point: (f64, f64)) -> Option<usize> {
        self.lines.iter().find_map(|line| {
            let height = line.direction.height(line.area);
            let (across, down) = line.area.distance(point);
            let beside = if line.direction.is_vertical() {
                across
            } else {
                down
            };
            (beside <= height / 8.0)
                .then(|| self.nearest_in(line, point))
                .flatten()
                .filter(|(_, away)| *away <= height / 2.0)
                .map(|(word, _)| word)
        })
    }

    /// The word of `line` nearest to `point` along it, and how far away.
    fn nearest_in(&self, line: &Line, point: (f64, f64)) -> Option<(usize, f64)> {
        line.words
            .clone()
            .map(|word| {
                let (across, down) = self.words[word].area.distance(point);
                (
                    word,
                    if line.direction.is_vertical() {
                        down
                    } else {
                        across
                    },
                )
            })
            .min_by(|one, other| one.1.total_cmp(&other.1))
    }

    /// The words from one to before another that a selection dragged to
    /// `point` ends at: the nearest word, or no word but the place before
    /// or after it when the point is past its line's end there.
    pub(crate) fn place_at(&self, point: (f64, f64)) -> Range<usize> {
        let away = |area: Area| {
            let (across, down) = area.distance(point);
            across.hypot(down)
        };
        let block = self
            .blocks
            .iter()
            .min_by(|one, other| away(one.1).total_cmp(&away(other.1)));
        let line = block.and_then(|(lines, _)| {
            self.lines[lines.clone()].iter().min_by(|one, other| {
                // The line beside the point, however far along it.
                let beside = |line: &Line| {
                    let (across, down) = line.area.distance(point);
                    if line.direction.is_vertical() {
                        (across, down)
                    } else {
                        (down, across)
                    }
                };
                let (one, other) = (beside(one), beside(other));
                one.0.total_cmp(&other.0).then(one.1.total_cmp(&other.1))
            })
        });
        let Some((line, (word, _))) = line.and_then(|line| Some((line, self.nearest_in(line, point)?)))
        else {
            return 0..0;
        };
        let (start, end) = line.direction.along(self.words[word].area);
        let (at, _) = line.direction.along(Area {
            left: point.0,
            top: point.1,
            right: point.0,
            bottom: point.1,
        });
        if at < start {
            word..word
        } else if at > end {
            word + 1..word + 1
        } else {
            word..word + 1
        }
    }

    /// The words of the line that has `word`.
    pub(crate) fn line_of(&self, word: usize) -> Range<usize> {
        self.lines
            .iter()
            .map(|line| line.words.clone())
            .find(|words| words.contains(&word))
            .unwrap_or(word..word)
    }

    /// Where the words `chosen` stand, one area for each line.
    pub(crate) fn areas(&self, chosen: &Range<usize>) -> Vec<Area> {
        self.lines
            .iter()
            .filter_map(|line| {
                let words = line.words.start.max(chosen.start)..line.words.end.min(chosen.end);
                self.words
                    .get(words)?
                    .iter()
                    .map(|word| word.area)
                    .reduce(Area::union)
            })
            .collect()
    }

    /// The text of the words `chosen`: a space between words, a tab
    /// between a spreadsheet's cells, and a line break after each line.
    pub(crate) fn text(&self, chosen: &Range<usize>) -> String {
        let mut text = String::new();
        for (index, word) in self
            .words
            .get(chosen.clone())
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if index > 0 {
                text.push_str(match word.before {
                    Break::None => "",
                    Break::Space => " ",
                    Break::Tab => "\t",
                    Break::Line => "\n",
                });
            }
            text.push_str(&word.text);
        }
        text
    }

    /// Adds a line of `words`, each its text and place, to the block
    /// being read; `cells` puts a tab where the gap is a cell's.
    fn push_line(&mut self, mut words: Vec<(String, Area)>, cells: bool) {
        // Poppler gives a line of Hebrew or Arabic from left to right.
        if words.iter().filter(|(text, _)| is_right_to_left(text)).count() * 2 > words.len() {
            words.reverse();
        }
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            return;
        };
        let direction = if words.len() == 1 && is_right_to_left(&first.0) {
            Direction::Left
        } else {
            Direction::between(first.1, last.1)
        };
        let start = self.words.len();
        let mut area = first.1;
        let mut end = None;
        for (text, place) in words {
            let (from, to) = direction.along(place);
            let height = direction.height(place);
            let before = match end.map(|end| from - end) {
                None => Break::Line,
                Some(gap) if cells && gap > CELL_GAP * height => Break::Tab,
                Some(gap) if gap > SPACE * height => Break::Space,
                Some(_) => Break::None,
            };
            end = Some(to);
            area = area.union(place);
            self.words.push(Word {
                text,
                area: place,
                before,
            });
        }
        let line = self.lines.len();
        self.lines.push(Line {
            words: start..self.words.len(),
            area,
            direction,
        });
        if let Some((lines, block)) = self.blocks.last_mut() {
            *block = if Range::is_empty(lines) {
                area
            } else {
                block.union(area)
            };
            *lines = lines.start..line + 1;
        }
    }

    /// Starts a block of lines.
    fn push_block(&mut self) {
        if self
            .blocks
            .last()
            .is_none_or(|(lines, _)| !Range::is_empty(lines))
        {
            let next = self.lines.len();
            self.blocks.push((next..next, Area::default()));
        }
    }
}

/// Whether `text` is written from right to left.
fn is_right_to_left(text: &str) -> bool {
    text.chars()
        .find_map(|letter| match pango::unichar_direction(letter) {
            pango::Direction::Rtl => Some(true),
            pango::Direction::Ltr => Some(false),
            _ => None,
        })
        .unwrap_or(false)
}

/// The text of the pages `first` to `last` of the local PDF at `path`,
/// read in the sandbox its pages are drawn in; `None` when nothing reads
/// PDFs here, it took too long or said too much, or `cancellation` was
/// cancelled. A page without text, as a scan, has no words. Blocks: run it
/// off the main thread.
pub(crate) fn read(
    path: &Path,
    first: u32,
    last: u32,
    cancellation: &gio::Cancellable,
) -> Option<Vec<PageText>> {
    let sandbox = documents::pdf_thumbnail_sandbox()?;
    read_in(&sandbox, path, first, last, TIMEOUT, cancellation)
}

/// [`read`] in `sandbox`, stopped after `timeout`.
pub(super) fn read_in(
    sandbox: &Sandbox,
    path: &Path,
    first: u32,
    last: u32,
    timeout: Duration,
    cancellation: &gio::Cancellable,
) -> Option<Vec<PageText>> {
    let workspace = Workspace::new()?;
    let output = format!("{INSIDE}/{OUTPUT}");
    let (first, last) = (first.to_string(), last.to_string());
    let words = [
        PROGRAM,
        "-bbox-layout",
        "-enc",
        "UTF-8",
        "-f",
        &first,
        "-l",
        &last,
        "%i",
        &output,
    ];
    run_poppler(sandbox, &words, path, &workspace, timeout, cancellation)?;
    let answer = read_output(&workspace.path().join(OUTPUT), TEXT_SIZE_LIMIT)?;
    (!cancellation.is_cancelled()).then(|| parse(&String::from_utf8_lossy(&answer)))
}

/// The pages in `pdftotext -bbox-layout`'s answer, which has one element a
/// line. It comes from an untrusted file: anything else is passed over.
fn parse(answer: &str) -> Vec<PageText> {
    let mut pages: Vec<PageText> = Vec::new();
    let mut line: Vec<(String, Area)> = Vec::new();
    for element in answer.lines().map(str::trim) {
        if element.starts_with("<page ") {
            pages.push(PageText {
                size: (
                    number(element, "width").unwrap_or(0.0),
                    number(element, "height").unwrap_or(0.0),
                ),
                ..PageText::default()
            });
            line.clear();
            continue;
        }
        let Some(page) = pages.last_mut() else {
            continue;
        };
        if element.starts_with("<block ") {
            page.push_block();
        } else if element == "</line>" {
            page.push_line(std::mem::take(&mut line), false);
        } else if element.starts_with("<word ") {
            line.extend(word(element, page.size));
        }
    }
    pages
}

/// The text and the place of the word `element`, if it has letters and
/// stands on a page of `size`, turned or not.
fn word(element: &str, size: (f64, f64)) -> Option<(String, Area)> {
    let (attributes, rest) = element.split_once('>')?;
    let mut text: String = rest
        .strip_suffix("</word>")?
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    // Poppler gives the letters of Hebrew and Arabic from left to right.
    if is_right_to_left(&text) {
        text = text.chars().rev().collect();
    }
    let area = Area {
        left: number(attributes, "xMin")?,
        top: number(attributes, "yMin")?,
        right: number(attributes, "xMax")?,
        bottom: number(attributes, "yMax")?,
    };
    let edge = size.0.max(size.1);
    let on_page = area.left <= area.right
        && area.top <= area.bottom
        && area.right > 0.0
        && area.bottom > 0.0
        && area.left < edge
        && area.top < edge;
    (on_page && !text.is_empty()).then_some((text, area))
}

/// The number the attribute `name` of `element` gives, if it is one.
fn number(element: &str, name: &str) -> Option<f64> {
    let (_, rest) = element.split_once(&format!(" {name}=\""))?;
    let (value, _) = rest.split_once('"')?;
    value.parse().ok().filter(|value: &f64| value.is_finite())
}

/// `page`, a spreadsheet's, with its words in rows: the ones beside each
/// other from left to right, a tab between two cells.
pub(crate) fn in_rows(page: &PageText) -> PageText {
    let middle = |area: Area| f64::midpoint(area.top, area.bottom);
    let mut words: Vec<&Word> = page.words.iter().collect();
    words.sort_by(|one, other| middle(one.area).total_cmp(&middle(other.area)));
    let mut rows = PageText {
        size: page.size,
        ..PageText::default()
    };
    rows.push_block();
    let mut words = words.into_iter().peekable();
    while let Some(first) = words.next() {
        let mut row = vec![first];
        while let Some(word) = words.next_if(|word| middle(word.area) < first.area.bottom) {
            row.push(word);
        }
        row.sort_by(|one, other| one.area.left.total_cmp(&other.area.left));
        let row = row
            .into_iter()
            .map(|word| (word.text.clone(), word.area))
            .collect();
        rows.push_line(row, true);
    }
    rows
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::test_support::pdfs;

    /// A page as poppler writes it, with the elements `inside`.
    fn page_with(inside: &str) -> PageText {
        let mut pages = parse(&format!(
            "<doc>\n  <page width=\"200.000000\" height=\"300.000000\">\n{inside}\n  </page>\n</doc>"
        ));
        assert_eq!(pages.len(), 1);
        pages.remove(0)
    }

    /// The element of `text` at `left` to `right`, on a line 10 high at
    /// `top`.
    fn element(text: &str, left: f64, right: f64, top: f64) -> String {
        format!(
            "<word xMin=\"{left}\" yMin=\"{top}\" xMax=\"{right}\" yMax=\"{}\">{text}</word>",
            top + 10.0
        )
    }

    /// The elements `words` in a block and a line of their own.
    fn line(words: &[String]) -> String {
        format!(
            "<block xMin=\"0\">\n<line xMin=\"0\">\n{}\n</line>\n</block>",
            words.join("\n")
        )
    }

    fn whole(page: &PageText) -> String {
        page.text(&(0..page.len()))
    }

    /// A space is written where one is drawn, not where only the font
    /// changes; a line ends with a line break; XML's characters are
    /// themselves again.
    ///
    /// parity: VIEW-079
    #[test]
    fn words_are_joined_as_they_are_drawn() {
        let page = page_with(
            &[
                line(&[
                    element("Lamps", 10.0, 40.0, 20.0),
                    element(",", 40.1, 42.0, 20.0),
                    element("R&amp;D", 45.0, 60.0, 20.0),
                ]),
                line(&[element("&lt;rope&gt;", 10.0, 40.0, 40.0)]),
            ]
            .join("\n"),
        );
        assert_eq!(whole(&page), "Lamps, R&D\n<rope>");
        assert_eq!(page.text(&(1..3)), ", R&D");
        assert_eq!(page.line_of(1), 0..3);
        assert_eq!(page.areas(&(1..4)).len(), 2, "one area a line");
    }

    /// Hebrew, which poppler writes as it is drawn from the left, reads
    /// from the right again.
    ///
    /// parity: VIEW-079
    #[test]
    fn right_to_left_text_is_in_reading_order() {
        let page = page_with(&line(&[
            element("\u{5dd}\u{5dc}\u{5d5}\u{5e2}", 10.0, 30.0, 20.0),
            element("\u{5dd}\u{5d5}\u{5dc}\u{5e9}", 33.0, 60.0, 20.0),
        ]));
        assert_eq!(
            whole(&page),
            "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}"
        );
        assert_eq!(
            page.place_at((5.0, 25.0)),
            2..2,
            "past the line's end at the left"
        );
    }

    /// A spreadsheet's words, which poppler gives a column at a time, are
    /// in rows, with a tab between two cells.
    ///
    /// parity: VIEW-079
    #[test]
    fn a_spreadsheets_cells_are_in_rows_with_tabs() {
        let page = page_with(
            &[
                line(&[element("Item", 10.0, 30.0, 20.0)]),
                line(&[element("Lamp", 10.0, 30.0, 32.0), element("7", 32.5, 36.0, 32.0)]),
                line(&[
                    element("Price", 80.0, 100.0, 20.0),
                    element("Note", 110.0, 130.0, 20.0),
                ]),
                line(&[element("12.50", 82.0, 100.0, 32.0)]),
            ]
            .join("\n"),
        );
        assert_eq!(whole(&in_rows(&page)), "Item\tPrice\tNote\nLamp 7\t12.50");
    }

    /// An answer that is no page's text, or whose numbers are none, gives
    /// no words, and never fails.
    ///
    /// parity: VIEW-079
    #[test]
    fn a_strange_answer_has_no_words() {
        assert_eq!(parse(""), []);
        assert_eq!(
            parse("<word xMin=\"1\" yMin=\"1\" xMax=\"2\" yMax=\"2\">stray</word>"),
            []
        );
        let page = page_with(
            &[
                "<line>".to_owned(),
                element("nan", f64::NAN, 20.0, 1.0),
                element("endless", 1.0, f64::INFINITY, 1.0),
                element("turned over", 20.0, 10.0, 1.0),
                element("off the page", 9000.0, 9010.0, 1.0),
                element("\u{7}", 1.0, 10.0, 1.0),
                "<word xMin=\"1\">cut".to_owned(),
                "<word xMin=\"1\"".to_owned(),
                "</line>".to_owned(),
                "</line>".to_owned(),
            ]
            .join("\n"),
        );
        assert_eq!(page.len(), 0);
        assert_eq!(page.place_at((1.0, 1.0)), 0..0);
        assert_eq!(page.word_at((1.0, 1.0)), None);
        assert_eq!(whole(&in_rows(&page)), "");
        // A line outside any block is still text, though no drag reaches it.
        let mut page = PageText::default();
        page.push_line(vec![("alone".to_owned(), Area::default())], false);
        assert_eq!(whole(&page), "alone");
    }

    /// The words of a page written at known places are read there, on a
    /// page turned on its side too, whose size poppler gives as it was
    /// before; a drag's end is before, on or after a word; a blank page,
    /// as a scan, has none.
    ///
    /// parity: VIEW-079
    #[test]
    fn a_pages_words_are_where_they_are_drawn() {
        let Some(sandbox) = documents::test_pdf_sandbox() else {
            return;
        };
        let folder = tempfile::tempdir().expect("a temporary folder");
        let item = folder.path().join("Harbour.pdf");
        let read = |turned| {
            pdfs::write_text(
                &item,
                turned,
                &[
                    vec![(20, 250, "Hello harbour"), (20, 230, "Second line")],
                    Vec::new(),
                ],
            );
            read_in(&sandbox, &item, 1, 4, TIMEOUT, &gio::Cancellable::new()).expect("the pages")
        };
        let pages = read(0);
        assert_eq!(pages.len(), 2, "the document has two pages");
        assert_eq!(pages[1].len(), 0, "a blank page has no words");
        let page = &pages[0];
        assert_eq!(whole(page), "Hello harbour\nSecond line");
        assert!((page.shown_width(200.0 / 300.0) - 200.0).abs() < 0.01);
        // Helvetica at 12 points: 27.3 and 41.4 points wide, its baseline
        // 50 points under the page's top.
        assert_eq!(page.word_at((30.0, 48.0)), Some(0));
        assert_eq!(page.word_at((70.0, 48.0)), Some(1));
        assert!(page.word_at((49.0, 48.0)).is_some(), "the space between");
        assert_eq!(page.word_at((150.0, 48.0)), None, "right of the line");
        assert_eq!(page.word_at((30.0, 150.0)), None, "under the text");
        assert_eq!(page.place_at((30.0, 48.0)), 0..1);
        assert_eq!(page.place_at((5.0, 48.0)), 0..0);
        assert_eq!(page.place_at((190.0, 48.0)), 2..2);
        assert_eq!(page.place_at((190.0, 290.0)), 4..4, "under the last line");

        let page = &read(90)[0];
        assert_eq!(whole(page), "Hello harbour\nSecond line");
        assert!((page.shown_width(300.0 / 200.0) - 300.0).abs() < 0.01);
        assert_eq!(
            page.word_at((252.0, 30.0)),
            Some(0),
            "the first line is at the right"
        );
        assert_eq!(page.word_at((232.0, 70.0)), Some(3));
        assert_eq!(page.place_at((252.0, 190.0)), 2..2);
    }

    /// A damaged or locked PDF gives nothing; one that takes too long is
    /// stopped at the time limit, and at once when it is not wanted any
    /// longer; an answer past the size limit is refused.
    ///
    /// parity: VIEW-079
    #[test]
    fn a_hostile_pdf_is_stopped_by_the_limits() {
        let Some(sandbox) = documents::test_pdf_sandbox() else {
            return;
        };
        let folder = tempfile::tempdir().expect("a temporary folder");
        let item = folder.path().join("Survey.pdf");
        let none =
            |pages: Option<Vec<PageText>>| pages.is_none_or(|pages| pages.iter().all(|page| page.len() == 0));
        let read = |limit| read_in(&sandbox, &item, 1, 1, limit, &gio::Cancellable::new());
        pdfs::write_damaged(&item);
        assert!(none(read(TIMEOUT)));
        pdfs::write_locked(&item);
        assert!(none(read(TIMEOUT)));

        pdfs::write_slow(&item);
        let limit = Duration::from_millis(500);
        let before = Instant::now();
        assert_eq!(read(limit), None);
        let took = before.elapsed();
        assert!(took >= limit && took < limit + Duration::from_secs(2), "{took:?}");
        let cancellation = gio::Cancellable::new();
        let cancel = cancellation.clone();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            cancel.cancel();
        });
        let before = Instant::now();
        assert_eq!(read_in(&sandbox, &item, 1, 1, TIMEOUT, &cancellation), None);
        assert!(
            before.elapsed() < Duration::from_secs(3),
            "{:?}",
            before.elapsed()
        );
        stopper.join().expect("the stopper");

        pdfs::write_crowded(&item, 4);
        let read = |last| read_in(&sandbox, &item, 1, last, TIMEOUT, &gio::Cancellable::new());
        let before = Instant::now();
        assert!(read(1).is_some_and(|pages| pages[0].len() > 20_000));
        assert_eq!(read(4), None, "too large an answer");
        assert!(
            before.elapsed() < TIMEOUT,
            "not for its time: {:?}",
            before.elapsed()
        );
    }
}
