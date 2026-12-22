// SPDX-License-Identifier: AGPL-3.0-only
//! The page of a formatted Markdown file: one read-only text view, so its
//! text selects, copies and zooms as a text file's does. Its looks are text
//! tags; the box around code, the bar along a quote, a line across the page
//! and check boxes are drawn under the text; a table and a picture are
//! widgets in it. All its measures are in the text's own size ("em"), times
//! the zoom, so they grow with the letters.

use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, pango};
use ox_core::markdown::{Block, BlockKind, Container, Marker, Style, Target, OBJECT};

use super::super::code::Run;
use super::super::table::{tooltip_text, Place};
use super::pictures::ShownPicture;
use super::table::MarkdownTable;
use super::Formatted;
use crate::announcement::announce;
use crate::icons::Icon;
use crate::window::widget_tree::toggle_class;

/// The widest the text is at its own size, in pixels.
const MOST_WIDTH: f64 = 800.0;
/// The room a list moves its items in, in em.
const LIST_STEP: f64 = 1.9;
/// The digits of a number that room is for, and the room each more takes.
const LIST_DIGITS: usize = 2;
const LIST_DIGIT: f64 = 0.6;
/// The room between a list's bullets, or its numbers, and its words, in em.
const BULLET_GAP: f64 = 0.75;
const NUMBER_GAP: f64 = 0.3;
/// A quote's bar, in pixels, and the room between it and the words, in em.
const QUOTE_BAR: f64 = 3.0;
const QUOTE_GAP: f64 = 1.0;
/// The room around code inside its box, in em, and the box's corners.
const CODE_ACROSS: f64 = 0.86;
const CODE_DOWN: f64 = 0.72;
const CODE_CORNER: f32 = 4.0;
/// How much of the text's colour is under code: in a box, and among words.
const CODE_BOX_SHADE: f32 = 0.05;
const CODE_SHADE: f32 = 0.1;
/// The size of code among words, of the words' own.
pub(super) const CODE_SCALE: f64 = 0.93;
/// A check box's icon, in pixels at the text's own size.
const CHECK_BOX: i32 = 20;
/// How far before the words it starts, in em.
const CHECK_BOX_ROOM: f64 = 1.75;
/// The colours the page takes from the skin, by the style class of the
/// child that has each.
const COLOURS: [&str; 5] = [
    "markdown-link",
    "markdown-muted",
    "markdown-line",
    "markdown-bar",
    "markdown-focus",
];

/// How a page sits in its place: a pane, or Quick preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) struct PageLook {
    /// The room above, below and beside the text, in pixels.
    pub(in crate::window) top: i32,
    pub(in crate::window) bottom: i32,
    pub(in crate::window) side: i32,
    /// The room between two lines, in pixels.
    pub(in crate::window) leading: i32,
    /// The width the page is about to have, in pixels.
    pub(in crate::window) width: i32,
    /// A pane's: headings are smaller.
    pub(in crate::window) in_pane: bool,
}

impl PageLook {
    /// The size of a heading of `level`, of the text's own.
    fn heading_scale(&self, level: u8) -> f64 {
        match (level, self.in_pane) {
            (1, false) => 2.0,
            (1, true) => 1.7,
            (2, false) => 1.43,
            (2, true) => 1.31,
            (3, _) => 1.14,
            _ => 1.0,
        }
    }
}

/// Shows what a link leads to.
type Follow = dyn Fn(&Target);
type StopTold = dyn Fn(Option<&str>);

/// Where a line of the text sits: lines alike share a tag.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a state of its own of a line"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Line {
    /// The room above and below it, in thousandths of an em.
    above: i32,
    below: i32,
    /// How far the lists it is in move it, and the innermost one, too; and
    /// the quotes it is in.
    lists: i32,
    step: i32,
    quotes: usize,
    /// It starts with a bullet, a number or a check box.
    has_marker: bool,
    is_bullet: bool,
    /// It reads from right to left, and it is moved in from the right.
    is_right_to_left: bool,
    is_from_right: bool,
    /// It is in a box of code.
    is_code: bool,
    /// It holds words, which stand [`PageLook::leading`] apart.
    has_words: bool,
}

/// What the page takes from the skin; when it changes, it is drawn anew.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Skin {
    text: gdk::RGBA,
    /// By [`COLOURS`].
    colours: [gdk::RGBA; COLOURS.len()],
    /// The size of the text, in pixels.
    em: f64,
}

impl Skin {
    fn link(&self) -> gdk::RGBA {
        self.colours[0]
    }

    fn muted(&self) -> gdk::RGBA {
        self.colours[1]
    }

    /// Whether the text is light, on a dark page.
    fn is_dark(&self) -> bool {
        is_light(&self.text)
    }

    fn shade(&self, alpha: f32) -> gdk::RGBA {
        self.text.with_alpha(alpha)
    }
}

/// A link the keyboard stops at: its place among the body's links, or a
/// table's, and its place among that cell's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Body(usize),
    Cell(usize, Place, usize),
}

/// The tags whose looks follow the skin.
#[derive(Debug)]
struct Tags {
    link: gtk::TextTag,
    muted: gtk::TextTag,
    code: gtk::TextTag,
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gio, glib};

    use super::{
        Follow, Formatted, HashMap, Line, MarkdownTable, PageLook, Rc, ShownPicture, Skin, Stop, StopTold,
        Tags,
    };

    /// Private state of [`super::MarkdownView`].
    #[derive(Default)]
    pub(crate) struct MarkdownView {
        pub(super) read: OnceCell<Formatted>,
        pub(super) look: Cell<Option<PageLook>>,
        /// Laid over all of the text: its scale is the zoom's.
        pub(super) zoom_tag: OnceCell<gtk::TextTag>,
        pub(super) tags: OnceCell<Tags>,
        /// The tag of each kind of line.
        pub(super) lines: RefCell<HashMap<Line, gtk::TextTag>>,
        /// The tag of each look of coloured code.
        pub(super) code_looks: RefCell<Vec<gtk::TextTag>>,
        /// The room above each block, in thousandths of an em.
        pub(super) gaps: RefCell<Vec<i32>>,
        /// Whether each block is moved in from the right.
        pub(super) from_right: RefCell<Vec<bool>>,
        pub(super) tables: RefCell<Vec<MarkdownTable>>,
        /// The character each table is at.
        pub(super) table_places: RefCell<Vec<usize>>,
        pub(super) pictures: RefCell<Vec<ShownPicture>>,
        pub(super) swatches: RefCell<Vec<gtk::Widget>>,
        pub(super) skin: Cell<Option<Skin>>,
        /// The page's code is coloured for a dark page.
        pub(super) coloured_dark: Cell<bool>,
        /// The width the page is laid out for.
        pub(super) fitted: Cell<i32>,
        /// The page is about to be laid out again.
        pub(super) refit: RefCell<Option<glib::SourceId>>,
        /// The links the keyboard stops at, in order, and the one it is on.
        pub(super) stops: RefCell<Vec<Stop>>,
        pub(super) stop: Cell<Option<usize>>,
        pub(super) follow: RefCell<Option<Rc<Follow>>>,
        /// Told where the link the keyboard goes to leads.
        pub(super) stop_told: RefCell<Option<Rc<StopTold>>>,
        /// Ends the pictures' decoding as the page goes.
        pub(super) cancellation: gio::Cancellable,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MarkdownView {
        const NAME: &'static str = "OxMarkdownView";
        type Type = super::MarkdownView;
        type ParentType = gtk::TextView;
    }

    impl ObjectImpl for MarkdownView {
        fn dispose(&self) {
            self.cancellation.cancel();
            if let Some(refit) = self.refit.take() {
                refit.remove();
            }
            for swatch in self.swatches.take() {
                swatch.unparent();
            }
        }
    }

    impl WidgetImpl for MarkdownView {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            if width != self.fitted.get() {
                self.obj().fit_soon();
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            // The theme, the text size or "Text previews follow the theme"
            // changed: the tags take the new colours and size.
            if self.skin.get() != Some(self.obj().read_skin()) {
                self.obj().fit_soon();
            }
            self.parent_snapshot(snapshot);
        }
    }

    impl TextViewImpl for MarkdownView {
        fn copy_clipboard(&self) {
            self.obj().copy_selected();
        }

        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            match layer {
                gtk::TextViewLayer::BelowText => self.obj().draw_blocks(&snapshot),
                gtk::TextViewLayer::AboveText => self.obj().draw_stop(&snapshot),
                _ => {}
            }
        }
    }
}

glib::wrapper! {
    /// The text view of a formatted Markdown file.
    pub(crate) struct MarkdownView(ObjectSubclass<imp::MarkdownView>)
        @extends gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

/// A formatted Markdown file in its scroller.
#[derive(Debug, Clone)]
pub(in crate::window) struct MarkdownPage {
    pub(in crate::window) scroller: gtk::ScrolledWindow,
    pub(in crate::window) view: MarkdownView,
}

impl MarkdownPage {
    /// The page of `read`, laid out as `look` says. `follow` is asked to
    /// show what a link that leaves the page leads to; a click in a table
    /// gives the keyboard to `take_keyboard`'s choice.
    pub(in crate::window) fn new(
        read: Formatted,
        look: PageLook,
        follow: Rc<Follow>,
        take_keyboard: &Rc<dyn Fn()>,
    ) -> Self {
        let view: MarkdownView = glib::Object::builder()
            .property("editable", false)
            .property("cursor-visible", false)
            .property("wrap-mode", gtk::WrapMode::WordChar)
            .property("css-classes", ["preview-text", "markdown-text"].as_slice())
            .property("has-tooltip", true)
            .build();
        let label = ox_core::i18n::gettext("Preview");
        view.update_property(&[gtk::accessible::Property::Label(&label)]);
        let imp = view.imp();
        imp.look.set(Some(look));
        imp.follow.replace(Some(follow));
        for class in COLOURS {
            let swatch = gtk::Box::builder().visible(false).css_classes([class]).build();
            swatch.set_parent(&view);
            imp.swatches.borrow_mut().push(swatch.upcast());
        }
        imp.coloured_dark.set(read.dark);
        imp.read.set(read).expect("set once");
        view.fill(take_keyboard);
        view.take_pointer();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .child(&view)
            .hexpand(true)
            .vexpand(true)
            .build();
        Self { scroller, view }
    }

    /// The tag whose scale is the zoom's.
    pub(in crate::window) fn zoom_tag(&self) -> gtk::TextTag {
        self.view.zoom_tag().clone()
    }

    /// Lays the page out as `look` says.
    pub(in crate::window) fn set_look(&self, look: PageLook) {
        self.view.imp().look.set(Some(look));
        self.view.fit(look.width);
    }

    /// Wraps the lines of its code, or lets them run on with a scroll bar
    /// across; its words always wrap.
    pub(in crate::window) fn set_wrapped(&self, wrapped: bool) {
        let mode = if wrapped {
            gtk::WrapMode::WordChar
        } else {
            gtk::WrapMode::None
        };
        for (line, tag) in self.view.imp().lines.borrow().iter() {
            if line.is_code {
                tag.set_wrap_mode(mode);
            }
        }
        self.scroller.set_hscrollbar_policy(if wrapped {
            gtk::PolicyType::External
        } else {
            gtk::PolicyType::Automatic
        });
    }
}

impl MarkdownView {
    fn read(&self) -> &Formatted {
        self.imp().read.get().expect("set in new")
    }

    pub(super) fn blocks(&self) -> &[Block] {
        &self.read().document.blocks
    }

    fn zoom_tag(&self) -> &gtk::TextTag {
        self.imp().zoom_tag.get().expect("set in new")
    }

    fn zoom(&self) -> f64 {
        self.zoom_tag().scale()
    }

    fn look(&self) -> PageLook {
        self.imp().look.get().expect("set in new")
    }

    fn read_skin(&self) -> Skin {
        let mut colours = [self.color(); COLOURS.len()];
        for (colour, swatch) in colours.iter_mut().zip(self.imp().swatches.borrow().iter()) {
            *colour = swatch.color();
        }
        let font = self.pango_context().font_description().unwrap_or_default();
        let size = f64::from(font.size()) / f64::from(pango::SCALE);
        // Points, which GTK draws at the desktop's text size.
        let dots = f64::from(self.settings().gtk_xft_dpi()) / 1024.0;
        let em = if font.is_size_absolute() {
            size
        } else {
            size * if dots > 0.0 { dots } else { 96.0 } / 72.0
        };
        Skin {
            text: self.color(),
            colours,
            em: if em > 0.0 { em } else { 14.0 },
        }
    }

    /// Writes the document into the buffer: its text, tags, tables and
    /// pictures.
    fn fill(&self, take_keyboard: &Rc<dyn Fn()>) {
        let imp = self.imp();
        let document = &self.read().document;
        let buffer = self.buffer();
        let mut anchors = Vec::new();
        let mut parts = document.body.text.split(OBJECT);
        buffer.set_text(parts.next().unwrap_or_default());
        for part in parts {
            let mut end = buffer.end_iter();
            anchors.push((end.offset(), buffer.create_child_anchor(&mut end)));
            buffer.insert(&mut buffer.end_iter(), part);
        }
        let zoom_tag = gtk::TextTag::builder().scale(1.0).insert_hyphens(false).build();
        buffer.tag_table().add(&zoom_tag);
        buffer.apply_tag(&zoom_tag, &buffer.start_iter(), &buffer.end_iter());
        self.tag_blocks();
        self.tag_words();
        self.add_code_colours(&self.read().colours);
        zoom_tag.connect_scale_notify(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.fit(view.imp().fitted.get())
        ));
        imp.zoom_tag.set(zoom_tag).expect("set once");
        let mut tables = document.tables.iter().enumerate();
        let mut pictures = document
            .pictures
            .iter()
            .zip(&self.read().pictures)
            .enumerate()
            .peekable();
        for (offset, anchor) in anchors {
            let is_picture = |(_, (picture, _)): &(usize, (&ox_core::markdown::Picture, _))| {
                i32::try_from(picture.offset) == Ok(offset)
            };
            if let Some((_, (picture, found))) = pictures.next_if(is_picture) {
                let link = self.link_over(picture.offset);
                let leads_to = link.and_then(|link| tooltip_of(&link.target));
                let shown = ShownPicture::new(picture, *found, leads_to.as_deref());
                self.add_child_at_anchor(shown.widget(), &anchor);
                imp.pictures.borrow_mut().push(shown);
            } else if let Some((index, table)) = tables.next() {
                imp.table_places
                    .borrow_mut()
                    .push(usize::try_from(offset).unwrap_or(0));
                let table = self.table(index, table, take_keyboard);
                self.add_child_at_anchor(table.widget(), &anchor);
                imp.tables.borrow_mut().push(table);
            }
        }
        self.find_stops();
        buffer.place_cursor(&buffer.start_iter());
        self.connect_select_all(|view, _| view.deselect_tables(None));
        buffer.connect_mark_set(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _| view.mark_selected_tables()
        ));
        self.fit(self.look().width);
        self.load_pictures();
    }

    fn table(
        &self,
        index: usize,
        table: &ox_core::markdown::Table,
        take_keyboard: &Rc<dyn Fn()>,
    ) -> MarkdownTable {
        let take_keyboard = Rc::clone(take_keyboard);
        let view = self.downgrade();
        let pressed = Rc::new(move || {
            if let Some(view) = view.upgrade() {
                // Only one selection shows: it is what Copy copies.
                let buffer = view.buffer();
                buffer.place_cursor(&buffer.iter_at_mark(&buffer.get_insert()));
                view.deselect_tables(Some(index));
            }
            take_keyboard();
        });
        let view = self.downgrade();
        let clicked = move |(row, column): Place, link: usize| {
            let Some(view) = view.upgrade() else { return };
            let tables = &view.read().document.tables;
            let cell = tables
                .get(index)
                .and_then(|table| table.rows.get(row)?.get(column));
            if let Some(link) = cell.and_then(|cell| cell.links.get(link)) {
                view.follow(&link.target);
            }
        };
        MarkdownTable::new(table, pressed, clicked)
    }

    /// Tags each block with where its lines sit, and its look.
    fn tag_blocks(&self) {
        let imp = self.imp();
        let blocks = &self.read().document.blocks;
        let buffer = self.buffer();
        let headings: Vec<gtk::TextTag> = (1..=6)
            .map(|level| {
                gtk::TextTag::builder()
                    .scale(self.look().heading_scale(level))
                    .weight(600)
                    .build()
            })
            .collect();
        let code = gtk::TextTag::builder().family("monospace").build();
        // The line across the page and the sign of a check box, over which
        // its icon is drawn: a letter that takes no room.
        let hidden = gtk::TextTag::builder().scale(0.05).build();
        let muted = gtk::TextTag::new(None);
        for tag in headings.iter().chain([&code, &hidden, &muted]) {
            buffer.tag_table().add(tag);
        }
        let place = |offset: usize| buffer.iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
        let mut before: Option<&Block> = None;
        let mut rest = self.read().document.body.text.as_str();
        let mut at = 0;
        // Code, a line and a table stand on the side of the words before.
        let mut is_from_right = false;
        for block in blocks {
            let words = super::split_at_character(rest, block.range.start - at).1;
            let (words, after) = super::split_at_character(words, block.range.len());
            (rest, at) = (after, block.range.end);
            let is_code = matches!(block.kind, BlockKind::Code(_));
            if !is_code {
                match pango::find_base_dir(words) {
                    pango::Direction::Rtl | pango::Direction::WeakRtl => is_from_right = true,
                    pango::Direction::Ltr | pango::Direction::WeakLtr => is_from_right = false,
                    _ => {}
                }
            }
            imp.from_right.borrow_mut().push(is_from_right);
            let gap = gap(before, block);
            before = Some(block);
            imp.gaps.borrow_mut().push(gap);
            // With the line feed after it, which an empty line consists of.
            let (start, end) = (place(block.range.start), place(block.range.end + 1));
            let steps: Vec<i32> = block.inside.iter().filter_map(list_step).collect();
            let mut line = Line {
                above: gap,
                below: 0,
                lists: steps.iter().sum(),
                step: steps.last().copied().unwrap_or(0),
                quotes: block
                    .inside
                    .iter()
                    .filter(|inside| **inside == Container::Quote)
                    .count(),
                has_marker: block.marker.is_some(),
                is_bullet: matches!(block.marker, Some(Marker::Bullet)),
                is_right_to_left: is_from_right && !is_code,
                is_from_right,
                is_code,
                has_words: true,
            };
            match &block.kind {
                BlockKind::Text => {}
                BlockKind::Heading(level) => {
                    if let Some(tag) = headings.get(usize::from(*level).saturating_sub(1)) {
                        buffer.apply_tag(tag, &start, &end);
                    }
                }
                BlockKind::Rule | BlockKind::Table(_) => line.has_words = false,
                BlockKind::Code(_) => {
                    buffer.apply_tag(&code, &start, &end);
                    self.tag_code_lines(line, start, &end);
                }
            }
            if block.kind == BlockKind::Rule {
                buffer.apply_tag(&hidden, &start, &end);
            }
            if let Some(Marker::Task(_)) = block.marker {
                let sign = block.range.start..block.range.start + block.marker_length;
                buffer.apply_tag(&hidden, &place(sign.start), &place(sign.end));
            }
            if line.quotes > 0 && !line.is_code {
                buffer.apply_tag(&muted, &start, &end);
            }
            if !line.is_code {
                buffer.apply_tag(&self.line_tag(line), &start, &end);
            }
        }
        let link = gtk::TextTag::builder()
            .underline(pango::Underline::Single)
            .build();
        let code = gtk::TextTag::builder()
            .family("monospace")
            .scale(CODE_SCALE)
            .build();
        buffer.tag_table().add(&code);
        buffer.tag_table().add(&link);
        imp.tags.set(Tags { link, muted, code }).expect("set once");
    }

    /// Tags the lines of a box of code from `start` to `end`: its first and
    /// last leave room inside the box.
    fn tag_code_lines(&self, line: Line, start: gtk::TextIter, end: &gtk::TextIter) {
        let buffer = self.buffer();
        let inside = thousandths(CODE_DOWN);
        let mut from = start;
        loop {
            let mut to = from;
            let is_last = !to.forward_line() || to >= *end;
            let tag = self.line_tag(Line {
                above: if from == start { line.above + inside } else { 0 },
                below: if is_last { inside } else { 0 },
                ..line
            });
            buffer.apply_tag(&tag, &from, &to);
            if is_last {
                break;
            }
            from = to;
        }
    }

    /// The tag of lines like `line`.
    fn line_tag(&self, line: Line) -> gtk::TextTag {
        let mut lines = self.imp().lines.borrow_mut();
        lines
            .entry(line)
            .or_insert_with(|| {
                let direction = if line.is_right_to_left {
                    gtk::TextDirection::Rtl
                } else {
                    gtk::TextDirection::Ltr
                };
                let tag = gtk::TextTag::builder()
                    .accumulative_margin(true)
                    .direction(direction)
                    .build();
                self.buffer().tag_table().add(&tag);
                tag
            })
            .clone()
    }

    /// Tags the words with a look of their own, and the links.
    fn tag_words(&self) {
        let buffer = self.buffer();
        let body = &self.read().document.body;
        let strong = gtk::TextTag::builder().weight(700).build();
        let emphasis = gtk::TextTag::builder().style(pango::Style::Italic).build();
        let strikethrough = gtk::TextTag::builder().strikethrough(true).build();
        for tag in [&strong, &emphasis, &strikethrough] {
            buffer.tag_table().add(tag);
        }
        let Some(tags) = self.imp().tags.get() else { return };
        let place = |offset: usize| buffer.iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
        // From the last to the first: GTK finds a place in a line slower with
        // every tag before it.
        for span in body.spans.iter().rev() {
            let tag = match span.style {
                Style::Strong => &strong,
                Style::Emphasis => &emphasis,
                Style::Strikethrough => &strikethrough,
                Style::Code => &tags.code,
                Style::Description => &tags.muted,
            };
            buffer.apply_tag(tag, &place(span.range.start), &place(span.range.end));
        }
        for link in body.links.iter().rev() {
            buffer.apply_tag(&tags.link, &place(link.range.start), &place(link.range.end));
        }
    }

    /// Colours the code by `runs`, in place of the colours it had.
    fn add_code_colours(&self, runs: &[Run]) {
        let table = self.buffer().tag_table();
        for tag in self.imp().code_looks.take() {
            table.remove(&tag);
        }
        let tags = super::super::tag_code(&self.buffer(), runs);
        self.imp().code_looks.replace(tags);
    }

    /// Finds the links the keyboard stops at, in the order of the text.
    fn find_stops(&self) {
        let document = &self.read().document;
        let mut stops: Vec<(usize, Stop)> = document
            .body
            .links
            .iter()
            .enumerate()
            .map(|(index, link)| (link.range.start, Stop::Body(index)))
            .collect();
        let places = self.imp().table_places.borrow();
        for (index, (table, at)) in document.tables.iter().zip(places.iter()).enumerate() {
            for (row, cells) in table.rows.iter().enumerate() {
                for (column, cell) in cells.iter().enumerate() {
                    let links = 0..cell.links.len();
                    stops.extend(links.map(|link| (*at, Stop::Cell(index, (row, column), link))));
                }
            }
        }
        // Keeps a table's own order: the sort is stable.
        stops.sort_by_key(|(offset, _)| *offset);
        self.imp()
            .stops
            .replace(stops.into_iter().map(|(_, stop)| stop).collect());
    }

    /// Lays the page out again soon, for the width and skin it then has:
    /// not while GTK lays it out or draws it.
    fn fit_soon(&self) {
        let refit = &self.imp().refit;
        if refit.borrow().is_some() {
            return;
        }
        let view = self.downgrade();
        let source = glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            if let Some(view) = view.upgrade() {
                view.imp().refit.replace(None);
                view.fit(view.width());
            }
            glib::ControlFlow::Break
        });
        refit.replace(Some(source));
    }

    /// Lays the page out for `width` pixels, the zoom and the skin.
    fn fit(&self, width: i32) {
        let imp = self.imp();
        let (Some(tags), Some(zoom_tag)) = (imp.tags.get(), imp.zoom_tag.get()) else {
            return;
        };
        imp.fitted.set(width);
        let zoom = zoom_tag.scale();
        let look = self.look();
        let skin = self.read_skin();
        let em = skin.em * zoom;
        let most = pixels(MOST_WIDTH * zoom);
        let text = (width - 2 * look.side).clamp(1, most.max(1));
        let side = ((width - text) / 2).max(look.side);
        self.set_left_margin(side);
        self.set_right_margin(side);
        self.set_top_margin(look.top);
        self.set_bottom_margin(look.bottom);
        let leading = pixels(f64::from(look.leading) * zoom);
        for (line, tag) in imp.lines.borrow().iter() {
            line.lay_out(tag, em, leading);
        }
        if imp.skin.replace(Some(skin)) != Some(skin) {
            tags.link.set_foreground_rgba(Some(&skin.link()));
            tags.muted.set_foreground_rgba(Some(&skin.muted()));
            tags.code.set_background_rgba(Some(&skin.shade(CODE_SHADE)));
            for (table, shown) in self.read().document.tables.iter().zip(imp.tables.borrow().iter()) {
                shown.write(table, &skin.shade(CODE_SHADE), &skin.muted());
            }
            self.colour_code_for(skin.is_dark());
        }
        for block in &self.read().document.blocks {
            let BlockKind::Table(index) = block.kind else {
                continue;
            };
            if let Some(table) = imp.tables.borrow().get(index) {
                table.fit(text - pixels(indent(&block.inside, em)), zoom);
            }
        }
        for index in 0..imp.pictures.borrow().len() {
            self.fit_picture(index);
        }
        self.queue_draw();
    }

    /// Gives the picture at `index` its size in the page as laid out now.
    fn fit_picture(&self, index: usize) {
        let document = &self.read().document;
        let pictures = self.imp().pictures.borrow();
        let (Some(picture), Some(shown)) = (document.pictures.get(index), pictures.get(index)) else {
            return;
        };
        let blocks = &document.blocks;
        let block = blocks.partition_point(|block| block.range.end < picture.offset);
        let em = self.read_skin().em * self.zoom();
        let inside = blocks.get(block).map_or(0.0, |block| indent(&block.inside, em));
        let text = self.imp().fitted.get() - self.left_margin() - self.right_margin();
        shown.fit(text - pixels(inside));
    }

    /// Colours the code again when it was for a page of the other kind.
    fn colour_code_for(&self, dark: bool) {
        if self.imp().coloured_dark.replace(dark) == dark {
            return;
        }
        let document = self.read().document.clone();
        let cancellation = self.imp().cancellation.clone();
        let view = self.downgrade();
        glib::spawn_future_local(async move {
            let runs = gio::spawn_blocking(move || super::colours(&document, dark, &cancellation)).await;
            let view = view
                .upgrade()
                .filter(|view| view.imp().coloured_dark.get() == dark);
            if let (Ok(runs), Some(view)) = (runs, view) {
                view.add_code_colours(&runs);
            }
        });
    }

    /// Decodes the pictures one after the other, the first ones first.
    fn load_pictures(&self) {
        let read = self.read();
        let wanted = super::pictures::wanted(&read.document.pictures, &read.pictures);
        let folder = read.folder.clone();
        let cancellation = self.imp().cancellation.clone();
        let view = self.downgrade();
        glib::spawn_future_local(async move {
            let mut room = super::pictures::PIXEL_LIMIT;
            for (index, path) in wanted {
                let decoding = super::pictures::decode(folder.clone(), path, room, cancellation.clone());
                let picture = decoding.await;
                // Gone, with its page.
                let Some(view) = view.upgrade() else { return };
                if let Some((texture, _)) = &picture {
                    room = room.saturating_sub(super::pictures::pixels_of(texture));
                }
                if let Some(shown) = view.imp().pictures.borrow().get(index) {
                    shown.show(picture);
                }
                view.fit_picture(index);
            }
        });
    }

    /// The link at (`x`, `y`) of the view.
    fn link_at(&self, x: f64, y: f64) -> Option<&ox_core::markdown::Link> {
        let (x, y) = self.window_to_buffer_coords(gtk::TextWindowType::Widget, pixels(x), pixels(y));
        self.link_over(usize::try_from(self.iter_at_location(x, y)?.offset()).ok()?)
    }

    /// The link the character at `offset` is in.
    fn link_over(&self, offset: usize) -> Option<&ox_core::markdown::Link> {
        let links = &self.read().document.body.links;
        let link = links.get(links.partition_point(|link| link.range.end <= offset))?;
        link.range.contains(&offset).then_some(link)
    }

    /// Follows a click on a link, shows a hand over one and says in its
    /// tooltip where it leads.
    fn take_pointer(&self) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _, _| {
                view.deselect_tables(None);
                view.go_to_stop(None);
            }
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, presses, x, y| {
                // The end of a drag that selects text follows nothing.
                if presses != 1 || view.buffer().has_selection() {
                    return;
                }
                if let Some(target) = view.link_at(x, y).map(|link| link.target.clone()) {
                    view.follow(&target);
                }
            }
        ));
        self.add_controller(click);
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, x, y| {
                let cursor = if view.link_at(x, y).is_some() {
                    "pointer"
                } else {
                    "text"
                };
                view.set_cursor_from_name(Some(cursor));
            }
        ));
        self.add_controller(motion);
        self.connect_query_tooltip(|view, x, y, by_keyboard, tooltip| {
            let link = view.link_at(f64::from(x), f64::from(y));
            let words = link.and_then(|link| tooltip_of(&link.target));
            let Some(words) = words.filter(|_| !by_keyboard) else {
                return false;
            };
            tooltip.set_text(Some(&words));
            true
        });
    }

    /// Goes where `target` leads: a heading scrolls to the top.
    fn follow(&self, target: &Target) {
        if let Target::Heading(offset) = target {
            super::place::show_letter(self.upcast_ref(), *offset);
            return;
        }
        let follow = self.imp().follow.borrow().clone();
        if let Some(follow) = follow {
            follow(target);
        }
    }

    /// Draws the tables in the text selected as selected.
    fn mark_selected_tables(&self) {
        let selected = self.buffer().selection_bounds();
        let tables = self.imp().tables.borrow();
        for (table, at) in tables.iter().zip(self.imp().table_places.borrow().iter()) {
            let at = i32::try_from(*at).unwrap_or(i32::MAX);
            let inside = selected
                .as_ref()
                .is_some_and(|(start, end)| (start.offset()..end.offset()).contains(&at));
            table.set_in_selection(inside);
        }
    }

    /// Selects no cell, but in the table `except`.
    fn deselect_tables(&self, except: Option<usize>) {
        for (index, table) in self.imp().tables.borrow().iter().enumerate() {
            if Some(index) != except {
                table.deselect();
            }
        }
    }

    /// Copies the cells selected in a table, or the text selected without
    /// its layout: a table in it as cells, a box in place of a picture as
    /// the description it shows. A picture that shows gives no words, nor
    /// does a box that shows only their beginning, as nobody saw them.
    fn copy_selected(&self) {
        let tables = self.imp().tables.borrow().clone();
        if let Some(table) = tables.iter().find(|table| table.has_selection()) {
            table.copy();
            return;
        }
        if let Some((start, end)) = self.buffer().selection_bounds() {
            let offset = |iter: &gtk::TextIter| usize::try_from(iter.offset()).unwrap_or(0);
            let pictures = self.imp().pictures.borrow();
            let shows_words = |index: usize| pictures.get(index).is_some_and(ShownPicture::shows_description);
            let document = &self.read().document;
            let copied = document.copied(offset(&start)..offset(&end), shows_words);
            self.clipboard().set_text(&copied);
        }
    }

    /// Moves the keyboard to the next link, or the one before; `false` past
    /// the last one, where it leaves the page.
    pub(in crate::window) fn move_to_link(&self, forward: bool) -> bool {
        let imp = self.imp();
        let count = imp.stops.borrow().len();
        let next = match (imp.stop.get(), forward) {
            (None, true) => Some(0),
            (None, false) => count.checked_sub(1),
            (Some(stop), true) => Some(stop + 1),
            (Some(stop), false) => stop.checked_sub(1),
        };
        let next = next.filter(|next| *next < count);
        self.go_to_stop(next);
        next.is_some()
    }

    /// Follows the link the keyboard is on, if it is on one.
    pub(in crate::window) fn follow_link(&self) -> bool {
        let link = self.stop_link().map(|(_, link)| link.target.clone());
        let Some(target) = link else { return false };
        self.follow(&target);
        true
    }

    /// Calls `told` with where the link the keyboard goes to leads, `None`
    /// for a heading and as it leaves the links.
    pub(in crate::window) fn connect_stop(&self, told: impl Fn(Option<&str>) + 'static) {
        self.imp().stop_told.replace(Some(Rc::new(told)));
    }

    /// The stop the keyboard is on, and its link.
    fn stop_link(&self) -> Option<(Stop, &ox_core::markdown::Link)> {
        let stop = *self.imp().stops.borrow().get(self.imp().stop.get()?)?;
        let document = &self.read().document;
        let link = match stop {
            Stop::Body(link) => document.body.links.get(link),
            Stop::Cell(table, (row, column), link) => document
                .tables
                .get(table)
                .and_then(|table| table.rows.get(row)?.get(column)?.links.get(link)),
        };
        Some((stop, link?))
    }

    /// Puts the keyboard on the link `stop`, or on none, scrolls to it and
    /// has screen readers say it.
    pub(in crate::window) fn go_to_stop(&self, stop: Option<usize>) {
        let imp = self.imp();
        if imp.stop.get() == stop {
            return;
        }
        self.mark_cell_stop(false);
        imp.stop.set(stop);
        self.mark_cell_stop(true);
        self.queue_draw();
        let address = self.stop_link().and_then(|(_, link)| tooltip_of(&link.target));
        if let Some(told) = imp.stop_told.borrow().as_ref() {
            told(address.as_deref());
        }
        let Some((stop, link)) = self.stop_link() else {
            return;
        };
        let document = &self.read().document;
        let words = match stop {
            Stop::Body(_) => {
                let start = i32::try_from(link.range.start).unwrap_or(i32::MAX);
                self.scroll_to_iter(&mut self.buffer().iter_at_offset(start), 0.1, false, 0.0, 0.0);
                // A picture is its description.
                document.copied(link.range.clone(), |_| true)
            }
            Stop::Cell(table, place, _) => {
                if let Some(table) = imp.tables.borrow().get(table) {
                    table.show_cell(place, self.upcast_ref());
                }
                let cell = &document.tables[table].rows[place.0][place.1];
                let letters = cell.text.chars().skip(link.range.start);
                letters.take(link.range.len()).collect()
            }
        };
        let said = match address {
            Some(address) => format!("{words}, {address}"),
            None => words,
        };
        announce(self, &said, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Draws the cell of the link the keyboard is on with an outline, or
    /// without.
    fn mark_cell_stop(&self, marked: bool) {
        if let Some((Stop::Cell(table, place, _), _)) = self.stop_link() {
            let tables = self.imp().tables.borrow();
            if let Some(cell) = tables.get(table).and_then(|table| table.cell(place)) {
                toggle_class(&cell, "keyboard-link", marked);
            }
        }
    }

    /// Draws a ring around the link the keyboard is on.
    fn draw_stop(&self, snapshot: &gtk::Snapshot) {
        let Some((Stop::Body(_), link)) = self.stop_link() else {
            return;
        };
        let Some(skin) = self.imp().skin.get() else { return };
        let place = |offset: usize| {
            self.buffer()
                .iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX))
        };
        // Of a link over several lines, the first.
        let start = place(link.range.start);
        let mut line_end = start;
        self.forward_display_line_end(&mut line_end);
        let mut end = place(link.range.end).min(line_end);
        let mut ring = self.letter_at(&start);
        // Its letters may be of several sizes, or a picture.
        while end > start && end.backward_char() {
            ring = ring.union(&self.letter_at(&end));
        }
        let ring = gsk::RoundedRect::from_rect(ring.inset_r(-2.0, -1.0), 3.0);
        snapshot.append_border(&ring, &[2.0; 4], &[skin.colours[4]; 4]);
    }

    /// Where the letter at `place` is, which reads either way.
    fn letter_at(&self, place: &gtk::TextIter) -> graphene::Rect {
        let letter = self.iter_location(place);
        let (from, to) = (letter.x(), letter.x() + letter.width());
        rectangle(from.min(to), letter.y(), (to - from).abs(), letter.height())
    }

    /// Draws what is under the text in view: the boxes of code, the bars of
    /// quotes, the lines across and the check boxes.
    fn draw_blocks(&self, snapshot: &gtk::Snapshot) {
        let imp = self.imp();
        let Some(skin) = imp.skin.get() else { return };
        let zoom = self.zoom();
        let em = skin.em * zoom;
        let document = &self.read().document;
        let buffer = self.buffer();
        let place = |offset: usize| buffer.iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
        let shown = self.visible_rect();
        let bottom_shown = shown.y() + shown.height();
        let offset_at = |y: i32| usize::try_from(self.line_at_y(y).0.offset()).unwrap_or(0);
        let (from, to) = (offset_at(shown.y()), offset_at(bottom_shown));
        let blocks = &document.blocks;
        let first = blocks.partition_point(|block| block.range.end < from);
        let gaps = imp.gaps.borrow();
        // From the block's first line, below the room above it, to its last.
        let extent = |start: usize, end: usize| {
            let block = blocks.partition_point(|block| block.range.end < start);
            let gap = gaps
                .get(block)
                .map_or(0, |gap| pixels(f64::from(*gap) / 1000.0 * em));
            let (top, _) = self.line_yrange(&place(start));
            let (last, height) = self.line_yrange(&place(end));
            (top + gap, last + height)
        };
        let fill = |colour: &gdk::RGBA, area: &graphene::Rect| {
            snapshot.append_color(colour, area);
        };
        let left = self.left_margin();
        let from_right = imp.from_right.borrow();
        // Code that runs on is wider than the page.
        let across = self.hadjustment().map_or(0.0, |across| across.upper());
        let right = self.width().max(pixels(across)) - self.right_margin();
        let is_from_right = |block: usize| from_right.get(block).copied().unwrap_or(false);
        for (index, block) in blocks
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, block)| block.range.start <= to)
        {
            let (top, bottom) = extent(block.range.start, block.range.end);
            let inside = pixels(indent(&block.inside, em));
            let start = if is_from_right(index) { left } else { left + inside };
            let across = right - left - inside;
            match block.kind {
                BlockKind::Code(_) => {
                    let shape = rectangle(start, top, across, bottom - top);
                    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(shape, CODE_CORNER));
                    fill(&skin.shade(CODE_BOX_SHADE), &shape);
                    snapshot.pop();
                }
                BlockKind::Rule => {
                    let line = rectangle(start, top.midpoint(bottom), across, 1);
                    fill(&skin.colours[2], &line);
                }
                _ => {}
            }
            if let Some(Marker::Task(checked)) = block.marker {
                let size = pixels(f64::from(CHECK_BOX) * zoom);
                // Before the words, at a list's step.
                let words = self.iter_location(&place(block.range.start + block.marker_length));
                let middle = words.y() + words.height() / 2;
                let room = inside - pixels(CHECK_BOX_ROOM * em);
                let x = if is_from_right(index) {
                    right - room - size
                } else {
                    left + room
                };
                let colour = if checked { skin.link() } else { skin.muted() };
                self.draw_check_box(snapshot, checked, (x, middle - size / 2, size), colour);
            }
        }
        let in_view = |range: &std::ops::Range<usize>| range.start <= to && range.end >= from;
        for quote in document.quotes.iter().filter(|quote| in_view(&quote.range)) {
            let (top, bottom) = extent(quote.range.start, quote.range.end);
            let inside = pixels(indent(&quote.inside, em));
            let block = blocks.partition_point(|block| block.range.end < quote.range.start);
            let start = if is_from_right(block) {
                right - inside - pixels(QUOTE_BAR)
            } else {
                left + inside
            };
            let bar = rectangle(start, top, pixels(QUOTE_BAR), bottom - top);
            fill(&skin.colours[3], &bar);
        }
    }

    /// Draws a check box's icon in `colour` at a place of a size.
    fn draw_check_box(
        &self,
        snapshot: &gtk::Snapshot,
        checked: bool,
        (x, y, size): (i32, i32, i32),
        colour: gdk::RGBA,
    ) {
        let icon = if checked {
            Icon::CheckboxChecked
        } else {
            Icon::CheckboxUnchecked
        };
        let icon = gtk::IconTheme::for_display(&self.display()).lookup_icon(
            icon.name(),
            &[],
            size,
            self.scale_factor(),
            self.direction(),
            gtk::IconLookupFlags::PRELOAD,
        );
        snapshot.save();
        snapshot.translate(&graphene::Point::new(float(x), float(y)));
        let size = f64::from(size);
        icon.snapshot_symbolic(snapshot, size, size, &[colour]);
        snapshot.restore();
    }
}

impl Line {
    /// Gives `tag` this line's place, for letters of `em` pixels and lines
    /// `leading` pixels apart.
    fn lay_out(&self, tag: &gtk::TextTag, em: f64, leading: i32) {
        let room = |thousandths: i32| pixels(f64::from(thousandths) / 1000.0 * em);
        let leading = if self.has_words { leading } else { 0 };
        tag.set_pixels_above_lines(room(self.above) + leading / 2);
        tag.set_pixels_below_lines(room(self.below) + leading - leading / 2);
        tag.set_pixels_inside_wrap(leading);
        let step = f64::from(self.step) / 1000.0 * em;
        let mut near =
            f64::from(self.lists) / 1000.0 * em + count(self.quotes) * (QUOTE_BAR + QUOTE_GAP * em);
        let mut far = 0.0;
        if self.is_code {
            far = CODE_ACROSS * em;
            near += far;
        }
        if self.has_marker {
            // The marker ends a little before the words, which start where
            // the lines after them do.
            near -= step;
            tag.set_indent(-pixels(step));
            let mut tabs = pango::TabArray::new(2, true);
            let gap = if self.is_bullet { BULLET_GAP } else { NUMBER_GAP };
            tabs.set_tab(0, pango::TabAlign::Right, pixels(step - gap * em));
            tabs.set_tab(1, pango::TabAlign::Left, pixels(step));
            tag.set_tabs(Some(&tabs));
        }
        let (left, right) = if self.is_from_right {
            (far, near)
        } else {
            (near, far)
        };
        tag.set_left_margin(pixels(left));
        tag.set_right_margin(pixels(right));
    }
}

pub(super) fn is_light(colour: &gdk::RGBA) -> bool {
    colour.red() + colour.green() + colour.blue() > 1.5
}

/// The room above `block`, below the block `before` it, in thousandths of
/// an em: the larger of what each asks for.
fn gap(before: Option<&Block>, block: &Block) -> i32 {
    // Only words stand right under each other.
    let is_joined = |before: &&Block| block.joined && before.kind == BlockKind::Text;
    let Some(before) = before.filter(|before| !is_joined(before)) else {
        return 0;
    };
    let below = match before.kind {
        BlockKind::Heading(2) => 0.52,
        BlockKind::Heading(3) => 0.82,
        BlockKind::Rule => 1.3,
        _ => 0.72,
    };
    let above = match block.kind {
        BlockKind::Heading(2) => 1.5,
        BlockKind::Heading(3) => 1.14,
        BlockKind::Rule => 1.3,
        _ => 0.0,
    };
    thousandths(f64::max(below, above))
}

/// How far the lists and quotes a block is `inside` of move it in.
fn indent(inside: &[Container], em: f64) -> f64 {
    inside
        .iter()
        .map(|container| match container {
            Container::Quote => QUOTE_BAR + QUOTE_GAP * em,
            list @ Container::List(_) => f64::from(list_step(list).unwrap_or(0)) / 1000.0 * em,
        })
        .sum()
}

/// How far a list moves its items in, in thousandths of an em: further when
/// its numbers are long.
fn list_step(container: &Container) -> Option<i32> {
    match container {
        Container::List(digits) => Some(thousandths(
            LIST_STEP + count(digits.saturating_sub(LIST_DIGITS)) * LIST_DIGIT,
        )),
        Container::Quote => None,
    }
}

/// What the tooltip of a link to `target` says; a heading is on the page.
pub(in crate::window) fn tooltip_of(target: &Target) -> Option<String> {
    match target {
        Target::Web(address) | Target::File(address) => Some(tooltip_text(address)),
        Target::Heading(_) => None,
    }
}

fn rectangle(x: i32, y: i32, width: i32, height: i32) -> graphene::Rect {
    graphene::Rect::new(float(x), float(y), float(width.max(0)), float(height.max(0)))
}

#[expect(clippy::cast_possible_truncation, reason = "a small number")]
fn thousandths(em: f64) -> i32 {
    (em * 1000.0).round() as i32
}

#[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
pub(super) fn pixels(length: f64) -> i32 {
    length.round() as i32
}

#[expect(clippy::cast_precision_loss, reason = "a place on the screen")]
fn float(pixels: i32) -> f32 {
    pixels as f32
}

/// The small `number`, to multiply with.
fn count(number: usize) -> f64 {
    f64::from(u8::try_from(number).unwrap_or(u8::MAX))
}

#[cfg(test)]
impl MarkdownView {
    /// The words of the link the keyboard is on.
    pub(in crate::window) fn stop_words(&self) -> Option<String> {
        let (stop, link) = self.stop_link()?;
        let document = &self.read().document;
        let inline = match stop {
            Stop::Body(_) => &document.body,
            Stop::Cell(table, (row, column), _) => &document.tables[table].rows[row][column],
        };
        let letters = inline.text.chars().skip(link.range.start);
        Some(letters.take(link.range.len()).collect())
    }

    /// Where the middle of the first `words` is in the view.
    pub(in crate::window) fn words_at(&self, words: &str) -> (f64, f64) {
        let text = &self.read().document.body.text;
        let byte = text.find(words).expect("the words are in the text");
        let start = text[..byte].chars().count() + words.chars().count() / 2;
        let start = i32::try_from(start).expect("a place");
        let place = self.iter_location(&self.buffer().iter_at_offset(start));
        let (x, y) = self.buffer_to_window_coords(gtk::TextWindowType::Widget, place.x(), place.y());
        (
            f64::from(x + place.width() / 2),
            f64::from(y + place.height() / 2),
        )
    }

    /// What the box in place of each picture says, if it is a box, and the
    /// size each picture is drawn at.
    pub(in crate::window) fn pictures_of_test(&self) -> Vec<(Option<String>, (i32, i32))> {
        let pictures = self.imp().pictures.borrow();
        let picture = |shown: &ShownPicture| {
            let shows = shown.widget().first_child();
            (
                shown.said(),
                shows.map_or((0, 0), |shows| (shows.width(), shows.height())),
            )
        };
        pictures.iter().map(picture).collect()
    }

    /// The label of the cell at `place` of the table `index`.
    pub(in crate::window) fn cell_of_test(&self, index: usize, place: Place) -> gtk::Label {
        self.imp().tables.borrow()[index].cell(place).expect("the cell")
    }
}
