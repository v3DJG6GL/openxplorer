// SPDX-License-Identifier: AGPL-3.0-only
//! A Markdown file read for a preview: its words, in one text, with where
//! they are bold, a heading, code or a link, and its tables and pictures.
//! Nothing here makes, runs or loads anything: HTML in the file is reduced
//! to its words ([`html`]), and what a link or a picture may lead to is
//! decided when it is read ([`links`]).
//!
//! The file is not trusted. [`parse`] refuses one that is too large or too
//! deeply nested ([`TooLarge`]); the preview then shows it as written.
//! Offsets count characters, as `GtkTextBuffer` counts them.

mod html;
mod links;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::Range;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag};

use html::Words;
pub use links::PictureSource;
use links::Reference;

/// The most bytes of a file that is formatted.
pub const BYTE_LIMIT: usize = 1024 * 1024;
/// The most lines of a file that is formatted.
pub const LINE_LIMIT: usize = 20_000;
/// The deepest nesting of lists, quotes, tables and marks in each other.
const NESTING_LIMIT: usize = 32;
/// The most characters of one paragraph or one line of code: GTK lays out
/// a paragraph at once.
const PARAGRAPH_LIMIT: usize = 20_000;
/// The most characters of a table's cell: its words are laid out several
/// times.
const CELL_LIMIT: usize = 2_000;
/// The most spans and links of one paragraph or cell: the time and memory
/// GTK lays them out in grow with the square of their number.
const MARK_LIMIT: usize = 100;
/// The most letters of one paragraph times its spans and links: the time
/// and memory grow with both, 700,000 in about 0.4 s.
const MARKED_LIMIT: usize = 700_000;
/// The most letters of one word: GTK breaks it over lines in a time that
/// grows with their square, 6,000 in about 150 ms.
const WORD_LIMIT: usize = 6_000;
/// The most paragraphs, list items and other blocks.
const BLOCK_LIMIT: usize = 20_000;
/// The most tables: each layout of the page measures them all.
const TABLE_LIMIT: usize = 200;
/// The most work the marks and tables of a file may be to lay
/// out, which GTK does at once: about microseconds, as measured with a
/// build for tests.
const WORK_LIMIT: usize = 150_000;
/// The work of a table, and of each of its cells.
const TABLE_WORK: usize = 350;
const CELL_WORK: usize = 25;
/// The most rows of a table that are shown.
const ROW_LIMIT: usize = 500;
/// The most columns of a table that are shown.
const COLUMN_LIMIT: usize = 50;
/// The most pictures; the ones after them show as their description.
const PICTURE_LIMIT: usize = 50;
/// The most characters of a picture's description.
const DESCRIPTION_LIMIT: usize = 500;
/// Stands for a table or a picture in the text, as in a `GtkTextBuffer`.
pub const OBJECT: char = '\u{fffc}';
/// A line break inside a paragraph: a line feed would end the paragraph.
const LINE_BREAK: char = '\u{2028}';

/// Why a file is not formatted: it is larger or more deeply nested than a
/// preview reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("too large to format")]
pub struct TooLarge;

/// A Markdown file, read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// The text without Markdown signs; a table and a picture are one
    /// [`OBJECT`] each.
    pub body: Inline,
    /// The paragraphs and other blocks, in order.
    pub blocks: Vec<Block>,
    /// The quotes, each from its first to its last block.
    pub quotes: Vec<Quote>,
    /// The tables, in order.
    pub tables: Vec<Table>,
    /// The pictures, in order.
    pub pictures: Vec<Picture>,
}

/// A stretch of text and its looks: the document's, or a table cell's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inline {
    /// The words.
    pub text: String,
    /// Where they have a look of their own.
    pub spans: Vec<Span>,
    /// Where they are a link.
    pub links: Vec<Link>,
    /// The characters in `text`.
    length: usize,
}

/// A stretch of text with a look of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Its characters.
    pub range: Range<usize>,
    /// Its look.
    pub style: Style,
}

/// How a stretch of text looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Bold.
    Strong,
    /// Italic.
    Emphasis,
    /// Struck through.
    Strikethrough,
    /// Code among words.
    Code,
    /// The description of a picture that is not shown.
    Description,
}

/// A link that leads somewhere; any other is plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// Its characters.
    pub range: Range<usize>,
    /// Where it leads.
    pub target: Target,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// An `http:`, `https:` or `mailto:` address.
    Web(String),
    /// A heading of the same document, by its first character.
    Heading(usize),
    /// A file in the document's folder or below, by its path from there.
    /// Its folders may still be symbolic links that lead out of it.
    File(String),
}

/// A paragraph or another block of the document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Its characters, without the line feed after it.
    pub range: Range<usize>,
    /// What it is.
    pub kind: BlockKind,
    /// The bullet, number or check box it starts with.
    pub marker: Option<Marker>,
    /// The characters of `range` the marker takes, tabs around it.
    pub marker_length: usize,
    /// The lists and quotes it is in, the outermost first.
    pub inside: Vec<Container>,
    /// Stands right under the block before it: the next item of a list.
    pub joined: bool,
    /// The lines of the file it is written on, from 0.
    pub lines: Range<usize>,
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// A paragraph.
    Text,
    /// A heading, 1 the largest and 6 the smallest.
    Heading(u8),
    /// Lines of code, and the language they name.
    Code(String),
    /// A line across the page.
    Rule,
    /// The table at this place in [`Document::tables`].
    Table(usize),
}

/// What a list item starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    /// A dot, a ring or a square, by how deep the list is.
    Bullet,
    /// Its number.
    Number(u64),
    /// A check box, and whether it is checked.
    Task(bool),
}

/// What moves a block in from the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    /// A list, and the most digits its numbers have.
    List(usize),
    /// A quote.
    Quote,
}

/// A quote, which has a bar along its side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    /// Its characters.
    pub range: Range<usize>,
    /// The lists and quotes around it, the outermost first.
    pub inside: Vec<Container>,
}

/// A table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    /// Whether each column stands at the end of its cells, or in their
    /// middle.
    pub columns: Vec<Side>,
    /// The rows, the head first, each as long as `columns`.
    pub rows: Vec<Vec<Inline>>,
    /// It has more rows or columns than are shown.
    pub cut: bool,
}

/// Where a table column's words stand in their cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    /// At the start.
    #[default]
    Start,
    /// In the middle.
    Middle,
    /// At the end.
    End,
}

/// A picture, at one [`OBJECT`] of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Its character.
    pub offset: usize,
    /// Where it is.
    pub source: PictureSource,
    /// Its description, or its file name when the document gives none.
    pub description: String,
    /// Nothing else is in its paragraph.
    pub alone: bool,
}

/// Reads the Markdown `text`, or refuses it. Takes at most about a quarter
/// of a second, for files made to be slow too (measured with 60 kinds of
/// them at [`BYTE_LIMIT`]).
///
/// # Errors
///
/// [`TooLarge`] past the limits of its size, lines, nesting, blocks or work.
pub fn parse(text: &str) -> Result<Document, TooLarge> {
    if text.len() > BYTE_LIMIT || text.lines().count() > LINE_LIMIT {
        return Err(TooLarge);
    }
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut reader = Reader::default();
    let (mut line, mut counted) = (0, 0);
    let mut line_at = |byte: usize| {
        line += text.get(counted..byte).unwrap_or("").matches('\n').count();
        counted = counted.max(byte);
        line
    };
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        reader.lines.start = line_at(range.start);
        let is_start = matches!(event, Event::Start(_));
        reader.read(event)?;
        if !is_start {
            reader.lines.end = line_at(range.end) + 1;
        }
    }
    Ok(reader.finish())
}

impl Document {
    /// The words of the characters in `range`, as they are copied: a list
    /// item with its bullet or number, a table as rows of cells parted by
    /// tabs, and a picture as its description if `is_described` says so of
    /// its place in [`Self::pictures`].
    pub fn copied(&self, range: Range<usize>, is_described: impl Fn(usize) -> bool) -> String {
        let mut copied = String::new();
        let mut blocks = self.blocks.iter().peekable();
        let mut pictures = self.pictures.iter().enumerate().peekable();
        let characters = self.body.text.chars().enumerate();
        for (offset, character) in characters.skip(range.start).take(range.len()) {
            while blocks.next_if(|block| block.range.end < offset).is_some() {}
            while pictures.next_if(|(_, picture)| picture.offset < offset).is_some() {}
            let block = blocks.peek().filter(|block| block.range.contains(&offset));
            let in_marker = block.is_some_and(|block| offset < block.range.start + block.marker_length);
            match (character, block.map(|block| &block.kind)) {
                ('\t', _) if in_marker => {
                    if block.is_some_and(|block| offset > block.range.start) {
                        copied.push(' ');
                    }
                }
                (OBJECT, Some(BlockKind::Table(index))) => {
                    let rows = self.tables.get(*index).map(Table::copied);
                    copied.push_str(&rows.unwrap_or_default());
                }
                (OBJECT, _) => {
                    let here = |(index, picture): &&(usize, &Picture)| {
                        picture.offset == offset && is_described(*index)
                    };
                    let picture = pictures.peek().filter(here);
                    copied.push_str(picture.map_or("", |(_, picture)| &picture.description));
                }
                (LINE_BREAK, _) => copied.push('\n'),
                (character, _) => copied.push(character),
            }
        }
        copied
    }
}

impl Table {
    /// Every row's cells, parted by tabs.
    fn copied(&self) -> String {
        let cells = |row: &Vec<Inline>| {
            let words: Vec<_> = row.iter().map(Inline::words).collect();
            words.join("\t")
        };
        self.rows.iter().map(cells).collect::<Vec<_>>().join("\n")
    }
}

impl Inline {
    /// The words with its line breaks as line feeds.
    pub fn words(&self) -> String {
        self.text.replace(LINE_BREAK, "\n")
    }

    /// The characters.
    pub fn len(&self) -> usize {
        self.length
    }

    /// Whether there are no words.
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    fn push(&mut self, character: char) {
        self.text.push(character);
        self.length += 1;
    }
}

/// A mark that is open: its look, or its link, from this character on.
#[derive(Debug)]
enum Mark {
    Style(Style, usize),
    /// A link; `None` leads nowhere.
    Link(Option<Reference>, usize),
}

/// A picture whose description is being read.
#[derive(Debug)]
struct OpenPicture {
    source: PictureSource,
    description: String,
    /// The marks open inside the description.
    depth: usize,
}

/// A list being read.
#[derive(Debug)]
struct List {
    /// The next item's number; `None` has bullets.
    next: Option<u64>,
    /// No item was read yet.
    is_new: bool,
    /// The place of its first block, and of its first quote.
    first: (usize, usize),
}

/// Builds the [`Document`] from the parser's events.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a state of its own of the text being read"
)]
#[derive(Debug, Default)]
struct Reader {
    document: Document,
    /// What is open around the current event, of any kind.
    depth: usize,
    /// The [`WORK_LIMIT`] spent so far.
    work: usize,
    /// The spans and links of the paragraph or cell read so far.
    marked: usize,
    /// The line of the file the event starts on, and the one after the
    /// words before it.
    lines: Range<usize>,
    /// The characters since the last line feed, and since the last space.
    line: usize,
    word: usize,
    /// A block is being written.
    is_open: bool,
    /// The byte of the body its words start at, after the marker.
    words_start: usize,
    /// What the next words begin, when not a paragraph.
    next_kind: Option<BlockKind>,
    /// What the next block starts with.
    next_marker: Option<Marker>,
    /// The next block stands right under the one before it.
    next_joined: bool,
    inside: Vec<Container>,
    lists: Vec<List>,
    /// The quotes that are open: the place in `document.quotes` of each
    /// one that has words.
    quotes: Vec<Option<usize>>,
    marks: Vec<Mark>,
    picture: Option<OpenPicture>,
    /// The table being read is the document's last; its cell too.
    in_cell: bool,
    /// The cell is past the columns or rows that are shown.
    skips_cell: bool,
    html_block: Option<String>,
    /// The words of an element that shows none, until its end tag.
    hidden: Option<&'static str>,
    /// The headings' names in links, and their first characters.
    headings: HashMap<String, usize>,
    /// How often each heading's name was given, for the numbers after it.
    names: HashMap<String, usize>,
    /// Links to headings, which may come later: the link's place and the
    /// heading's name. `None` is the body, `Some` a table's cell.
    heading_links: Vec<HeadingLink>,
}

/// A link to a heading by its name.
#[derive(Debug)]
struct HeadingLink {
    range: Range<usize>,
    name: String,
    /// The table, row and column of the cell it is in.
    cell: Option<(usize, usize, usize)>,
}

impl Reader {
    fn read(&mut self, event: Event<'_>) -> Result<(), TooLarge> {
        match event {
            Event::Start(tag) => {
                self.depth += 1;
                if self.depth > NESTING_LIMIT {
                    return Err(TooLarge);
                }
                self.start(tag)
            }
            Event::End(tag) => {
                self.depth = self.depth.saturating_sub(1);
                self.end(tag)
            }
            Event::Text(text) => self.words(&text),
            Event::Code(text) => {
                self.start_mark(Mark::Style(Style::Code, 0))?;
                self.words(&text)?;
                self.end_mark()
            }
            Event::Html(html) => {
                if let Some(block) = &mut self.html_block {
                    block.push_str(&html);
                }
                Ok(())
            }
            Event::InlineHtml(html) => self.inline_html(&html),
            Event::SoftBreak => self.words(" "),
            Event::HardBreak => self.line_break(),
            Event::Rule => {
                self.open(BlockKind::Rule)?;
                self.close();
                Ok(())
            }
            Event::TaskListMarker(checked) => {
                self.next_marker = Some(Marker::Task(checked));
                self.ensure_open()
            }
            // Not enabled.
            Event::FootnoteReference(_) | Event::InlineMath(_) | Event::DisplayMath(_) => Ok(()),
        }
    }

    fn start(&mut self, tag: Tag<'_>) -> Result<(), TooLarge> {
        if let Some(picture) = &mut self.picture {
            picture.depth += 1;
            return Ok(());
        }
        match tag {
            Tag::Paragraph => self.close(),
            Tag::Heading { level, .. } => {
                self.close();
                self.next_kind = Some(BlockKind::Heading(level as u8));
            }
            Tag::BlockQuote(_) => {
                self.close();
                self.flush_marker()?;
                self.inside.push(Container::Quote);
                self.quotes.push(None);
            }
            Tag::CodeBlock(kind) => {
                let language = match &kind {
                    CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next().unwrap_or(""),
                    CodeBlockKind::Indented => "",
                };
                self.open(BlockKind::Code(language.to_owned()))?;
            }
            Tag::MetadataBlock(_) => self.open(BlockKind::Code("yaml".to_owned()))?,
            Tag::HtmlBlock => {
                self.close();
                self.html_block = Some(String::new());
            }
            Tag::List(first) => {
                self.close();
                self.flush_marker()?;
                self.inside.push(Container::List(0));
                self.lists.push(List {
                    next: first,
                    is_new: true,
                    first: (self.document.blocks.len(), self.document.quotes.len()),
                });
            }
            Tag::Item => self.start_item()?,
            Tag::Table(alignments) => self.start_table(&alignments)?,
            Tag::TableHead | Tag::TableRow => self.start_row(),
            Tag::TableCell => self.start_cell()?,
            Tag::Emphasis => self.start_mark(Mark::Style(Style::Emphasis, 0))?,
            Tag::Strong => self.start_mark(Mark::Style(Style::Strong, 0))?,
            Tag::Strikethrough => self.start_mark(Mark::Style(Style::Strikethrough, 0))?,
            Tag::Link {
                link_type, dest_url, ..
            } => self.start_mark(Mark::Link(links::reference(link_type, &dest_url), 0))?,
            Tag::Image { dest_url, .. } => {
                self.picture = Some(OpenPicture {
                    source: links::picture_source(&dest_url),
                    description: String::new(),
                    depth: 0,
                });
            }
            // Not enabled.
            Tag::FootnoteDefinition(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => {}
        }
        Ok(())
    }

    fn end(&mut self, tag: pulldown_cmark::TagEnd) -> Result<(), TooLarge> {
        use pulldown_cmark::TagEnd;
        if let Some(picture) = &mut self.picture {
            if picture.depth > 0 {
                picture.depth -= 1;
                return Ok(());
            }
            return self.end_picture();
        }
        match tag {
            TagEnd::Paragraph | TagEnd::Table => self.close(),
            TagEnd::Heading(_) => self.end_heading(),
            TagEnd::BlockQuote(_) => {
                self.close();
                self.inside.pop();
                self.quotes.pop();
            }
            TagEnd::CodeBlock | TagEnd::MetadataBlock(_) => {
                self.drop_last_line_feed();
                self.close();
            }
            TagEnd::HtmlBlock => self.end_html_block()?,
            TagEnd::List(_) => {
                self.close();
                self.end_list();
                self.next_joined = false;
            }
            TagEnd::Item => {
                self.close();
                self.flush_marker()?;
            }
            TagEnd::TableHead | TagEnd::TableRow => self.end_row(),
            TagEnd::TableCell => {
                self.marks.clear();
                self.hidden = None;
                self.in_cell = false;
                self.skips_cell = false;
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => self.end_mark()?,
            TagEnd::Image
            | TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript => {}
        }
        Ok(())
    }

    /// The document, its links to headings leading there; a link to a
    /// heading it lacks is plain text.
    fn finish(mut self) -> Document {
        self.close();
        for link in std::mem::take(&mut self.heading_links) {
            let Some(&heading) = self.headings.get(&link.name) else {
                continue;
            };
            let document = &mut self.document;
            let inline = match link.cell {
                None => Some(&mut document.body),
                Some((table, row, column)) => document
                    .tables
                    .get_mut(table)
                    .and_then(|table| table.rows.get_mut(row)?.get_mut(column)),
            };
            if let Some(inline) = inline {
                inline.links.push(Link {
                    range: link.range,
                    target: Target::Heading(heading),
                });
            }
        }
        let document = &mut self.document;
        let cells = document
            .tables
            .iter_mut()
            .flat_map(|table| &mut table.rows)
            .flatten();
        for inline in cells.chain([&mut document.body]) {
            inline.links.sort_by_key(|link| link.range.start);
        }
        self.document
    }

    /// Where words go now: the cell being read, or the document.
    fn inline(&mut self) -> &mut Inline {
        let document = &mut self.document;
        if self.in_cell {
            if let Some(cell) = document
                .tables
                .last_mut()
                .and_then(|table| table.rows.last_mut()?.last_mut())
            {
                return cell;
            }
        }
        &mut document.body
    }

    fn push(&mut self, character: char) -> Result<(), TooLarge> {
        if self.skips_cell {
            return Ok(());
        }
        self.line = if character == '\n' { 0 } else { self.line + 1 };
        if self.line > if self.in_cell { CELL_LIMIT } else { PARAGRAPH_LIMIT } {
            return Err(TooLarge);
        }
        self.word = if character.is_whitespace() {
            0
        } else {
            self.word + 1
        };
        if self.word > WORD_LIMIT || self.line * self.marked > MARKED_LIMIT {
            return Err(TooLarge);
        }
        if self.in_cell {
            self.spend(usize::from(!self.line.is_multiple_of(3)) + self.word / 500)?;
        }
        self.inline().push(character);
        Ok(())
    }

    fn words(&mut self, text: &str) -> Result<(), TooLarge> {
        if self.hidden.is_some() {
            return Ok(());
        }
        if let Some(picture) = &mut self.picture {
            let room = DESCRIPTION_LIMIT.saturating_sub(picture.description.chars().count());
            let shown = text.chars().map(|character| shown(character, false));
            picture.description.extend(shown.take(room));
            return Ok(());
        }
        self.ensure_open()?;
        let in_code = !self.in_cell
            && matches!(
                self.document.blocks.last(),
                Some(Block {
                    kind: BlockKind::Code(_),
                    ..
                })
            );
        for character in text.chars() {
            self.push(shown(character, in_code))?;
        }
        Ok(())
    }

    fn line_break(&mut self) -> Result<(), TooLarge> {
        if self.hidden.is_some() || self.picture.is_some() {
            return Ok(());
        }
        self.ensure_open()?;
        self.push(LINE_BREAK)
    }

    /// Begins the block the next words are in, unless one is open.
    fn ensure_open(&mut self) -> Result<(), TooLarge> {
        if self.is_open || self.in_cell {
            return Ok(());
        }
        let kind = self.next_kind.take().unwrap_or(BlockKind::Text);
        self.open(kind)
    }

    /// Begins a block of `kind` after the last one.
    fn open(&mut self, kind: BlockKind) -> Result<(), TooLarge> {
        self.close();
        if self.document.blocks.len() >= BLOCK_LIMIT {
            return Err(TooLarge);
        }
        let takes_marker = matches!(kind, BlockKind::Text | BlockKind::Heading(_));
        if !takes_marker {
            self.flush_marker()?;
        }
        if !self.document.blocks.is_empty() {
            self.push('\n')?;
        }
        self.marked = 0;
        let start = self.document.body.len();
        let marker = self.next_marker.take();
        if let Some(marker) = marker {
            let sign = match marker {
                Marker::Bullet => ["•", "◦", "▪"][self.lists.len().clamp(1, 3) - 1].to_owned(),
                Marker::Number(number) => format!("{number}."),
                Marker::Task(checked) => if checked { "☑" } else { "☐" }.to_owned(),
            };
            for character in format!("\t{sign}\t").chars() {
                self.push(character)?;
            }
        }
        let end = self.document.body.len();
        self.document.blocks.push(Block {
            range: start..end,
            kind,
            marker,
            marker_length: end - start,
            inside: self.inside.clone(),
            joined: std::mem::take(&mut self.next_joined),
            lines: self.lines.start..self.lines.start + 1,
        });
        self.is_open = true;
        self.words_start = self.document.body.text.len();
        Ok(())
    }

    /// Ends the block that is open.
    fn close(&mut self) {
        self.next_kind = None;
        self.marks.clear();
        self.hidden = None;
        if !std::mem::take(&mut self.is_open) {
            return;
        }
        let end = self.document.body.len();
        let Some(block) = self.document.blocks.last_mut() else {
            return;
        };
        block.range.end = end;
        block.lines.end = block.lines.end.max(self.lines.end);
        let words = block.range.start + block.marker_length..end;
        let start = block.range.start;
        // A picture is alone when its paragraph has nothing beside it.
        if let Some(picture) = self.document.pictures.last_mut() {
            picture.alone |= words == (picture.offset..picture.offset + 1);
        }
        let quotes = &mut self.document.quotes;
        for (level, quote) in self.quotes.iter_mut().enumerate() {
            if let Some(quote) = quote.and_then(|index| quotes.get_mut(index)) {
                quote.range.end = end;
                continue;
            }
            // Around the quote is what is before its own place in `inside`.
            let own = self
                .inside
                .iter()
                .enumerate()
                .filter(|(_, container)| **container == Container::Quote)
                .nth(level)
                .map_or(0, |(index, _)| index);
            *quote = Some(quotes.len());
            quotes.push(Quote {
                range: start..end,
                inside: self.inside[..own].to_vec(),
            });
        }
    }

    /// Writes the bullet or number whose item does not start with words,
    /// on a line of its own.
    fn flush_marker(&mut self) -> Result<(), TooLarge> {
        if self.next_marker.is_some() {
            self.open(BlockKind::Text)?;
            self.close();
        }
        Ok(())
    }

    fn start_item(&mut self) -> Result<(), TooLarge> {
        self.close();
        self.flush_marker()?;
        let is_nested = self.lists.len() > 1;
        let Some(list) = self.lists.last_mut() else {
            return Ok(());
        };
        let is_first = std::mem::replace(&mut list.is_new, false);
        self.next_marker = Some(match &mut list.next {
            None => Marker::Bullet,
            Some(next) => {
                let number = *next;
                *next = next.saturating_add(1);
                Marker::Number(number)
            }
        });
        self.next_joined = !is_first || is_nested;
        Ok(())
    }

    /// Ends a list, and tells the blocks in it how wide its numbers are.
    fn end_list(&mut self) {
        self.inside.pop();
        let Some(List {
            next: Some(next),
            first: (block, quote),
            ..
        }) = self.lists.pop()
        else {
            return;
        };
        let digits = next.saturating_sub(1).to_string().len();
        let level = self.inside.len();
        let document = &mut self.document;
        let blocks = document
            .blocks
            .iter_mut()
            .skip(block)
            .map(|block| &mut block.inside);
        let quotes = document
            .quotes
            .iter_mut()
            .skip(quote)
            .map(|quote| &mut quote.inside);
        for inside in blocks.chain(quotes) {
            if let Some(list) = inside.get_mut(level) {
                *list = Container::List(digits);
            }
        }
    }

    /// Ends a heading and gives it the name links use, as GitHub does.
    fn end_heading(&mut self) {
        let is_open = self.is_open;
        self.close();
        let Some(block) = self.document.blocks.last().filter(|_| is_open) else {
            return;
        };
        let start = block.range.start;
        let words = self.document.body.text.get(self.words_start..);
        let name = links::heading_name(words.unwrap_or_default());
        let count = self.names.entry(name.clone()).or_default();
        let name = if *count == 0 {
            name
        } else {
            format!("{name}-{count}")
        };
        *count += 1;
        self.headings.entry(name).or_insert(start);
    }

    /// Leaves out the line feed a code block's text ends with.
    fn drop_last_line_feed(&mut self) {
        let Some(block) = self.document.blocks.last() else {
            return;
        };
        let body = &mut self.document.body;
        if self.is_open && body.len() > block.range.start && body.text.ends_with('\n') {
            body.text.pop();
            body.length -= 1;
        }
    }

    fn start_table(&mut self, alignments: &[Alignment]) -> Result<(), TooLarge> {
        if self.document.tables.len() >= TABLE_LIMIT {
            return Err(TooLarge);
        }
        self.spend(TABLE_WORK)?;
        self.open(BlockKind::Table(self.document.tables.len()))?;
        self.push(OBJECT)?;
        let side = |alignment: &Alignment| match alignment {
            Alignment::None | Alignment::Left => Side::Start,
            Alignment::Center => Side::Middle,
            Alignment::Right => Side::End,
        };
        self.document.tables.push(Table {
            columns: alignments.iter().take(COLUMN_LIMIT).map(side).collect(),
            rows: Vec::new(),
            cut: alignments.len() > COLUMN_LIMIT,
        });
        Ok(())
    }

    fn start_row(&mut self) {
        if let Some(table) = self.document.tables.last_mut() {
            if table.rows.len() < ROW_LIMIT {
                table.rows.push(Vec::new());
                self.skips_cell = false;
            } else {
                table.cut = true;
                self.skips_cell = true;
            }
        }
    }

    fn start_cell(&mut self) -> Result<(), TooLarge> {
        self.in_cell = true;
        (self.line, self.word) = (0, 0);
        self.marked = 0;
        let Some(table) = self.document.tables.last_mut() else {
            return Ok(());
        };
        let columns = table.columns.len();
        // Past the last row that is shown, the last row is full.
        let Some(row) = table.rows.last_mut().filter(|row| row.len() < columns) else {
            self.skips_cell = true;
            return Ok(());
        };
        row.push(Inline::default());
        self.skips_cell = false;
        self.spend(CELL_WORK)
    }

    /// Fills up a row the document gives fewer cells than its table has.
    fn end_row(&mut self) {
        self.skips_cell = false;
        if let Some(table) = self.document.tables.last_mut() {
            let columns = table.columns.len();
            if let Some(row) = table.rows.last_mut() {
                row.resize_with(columns, Inline::default);
            }
        }
    }

    fn start_mark(&mut self, mark: Mark) -> Result<(), TooLarge> {
        if self.picture.is_some() {
            return Ok(());
        }
        self.ensure_open()?;
        let start = self.inline().len();
        self.marks.push(match mark {
            Mark::Style(style, _) => Mark::Style(style, start),
            Mark::Link(reference, _) => Mark::Link(reference, start),
        });
        Ok(())
    }

    fn end_mark(&mut self) -> Result<(), TooLarge> {
        if self.picture.is_some() {
            return Ok(());
        }
        let Some(mark) = self.marks.pop() else {
            return Ok(());
        };
        let end = self.inline().len();
        let (Mark::Style(_, start) | Mark::Link(_, start)) = mark;
        if self.skips_cell || start >= end {
            return Ok(());
        }
        self.marked += 1;
        if self.marked > MARK_LIMIT || self.line * self.marked > MARKED_LIMIT {
            return Err(TooLarge);
        }
        self.spend(3 + self.marked.pow(2) / 250)?;
        let range = start..end;
        match mark {
            Mark::Style(style, _) => self.inline().spans.push(Span { range, style }),
            Mark::Link(None, _) => {}
            Mark::Link(Some(Reference::Web(address)), _) => self.inline().links.push(Link {
                range,
                target: Target::Web(address),
            }),
            Mark::Link(Some(Reference::File(path)), _) => self.inline().links.push(Link {
                range,
                target: Target::File(path),
            }),
            Mark::Link(Some(Reference::Heading(name)), _) => {
                let cell = self.in_cell.then(|| {
                    let table = self.document.tables.len().saturating_sub(1);
                    let rows = self.document.tables.last().map_or(0, |table| table.rows.len());
                    let columns = self
                        .document
                        .tables
                        .last()
                        .and_then(|table| table.rows.last())
                        .map_or(0, Vec::len);
                    (table, rows.saturating_sub(1), columns.saturating_sub(1))
                });
                self.heading_links.push(HeadingLink { range, name, cell });
            }
        }
        Ok(())
    }

    /// Counts `work` toward [`WORK_LIMIT`].
    fn spend(&mut self, work: usize) -> Result<(), TooLarge> {
        self.work += work;
        if self.work > WORK_LIMIT {
            return Err(TooLarge);
        }
        Ok(())
    }

    /// Puts the picture whose description ended into the text; in a cell,
    /// or past the most pictures shown, only its description.
    fn end_picture(&mut self) -> Result<(), TooLarge> {
        let Some(picture) = self.picture.take() else {
            return Ok(());
        };
        if self.hidden.is_some() {
            return Ok(());
        }
        let described = picture.description.trim();
        let description = if described.is_empty() {
            picture.source.name().to_owned()
        } else {
            described.to_owned()
        };
        self.ensure_open()?;
        if self.in_cell || self.document.pictures.len() >= PICTURE_LIMIT {
            self.start_mark(Mark::Style(Style::Description, 0))?;
            self.words(&description)?;
            return self.end_mark();
        }
        self.document.pictures.push(Picture {
            offset: self.document.body.len(),
            source: picture.source,
            description,
            alone: false,
        });
        self.push(OBJECT)
    }

    fn inline_html(&mut self, html: &str) -> Result<(), TooLarge> {
        let (name, is_end) = html::tag(html);
        if let Some(hidden) = self.hidden {
            if is_end && name.eq_ignore_ascii_case(hidden) {
                self.hidden = None;
            }
            return Ok(());
        }
        if name.eq_ignore_ascii_case("br") {
            return self.line_break();
        }
        if !is_end {
            self.hidden = html::without_words(name);
        }
        Ok(())
    }

    /// Writes the words of a block of HTML.
    fn end_html_block(&mut self) -> Result<(), TooLarge> {
        for words in html::words(&self.html_block.take().unwrap_or_default()) {
            match words {
                Words::Text(text) => self.words(&text)?,
                Words::LineBreak if self.is_open => self.line_break()?,
                Words::LineBreak => {}
                Words::Paragraph => self.close(),
            }
        }
        self.close();
        Ok(())
    }
}

/// `character` as the preview writes it. A character that would end the
/// paragraph or stand for an object is replaced; a tab stays only in code,
/// as tabs place the bullets.
fn shown(character: char, in_code: bool) -> char {
    match character {
        '\n' | '\t' if in_code => character,
        '\n' | '\t' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | LINE_BREAK | '\u{2029}' => ' ',
        OBJECT => char::REPLACEMENT_CHARACTER,
        character if character.is_control() => char::REPLACEMENT_CHARACTER,
        character => character,
    }
}
