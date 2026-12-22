// SPDX-License-Identifier: AGPL-3.0-only
//! Selecting and copying the text of a document's pages (VIEW-079), as
//! Edge's PDF viewer does on Windows: the pages are pictures, so
//! [`DocumentPages`], the grid that lays them out in both panes and Quick
//! preview, knows the words on them ([`page_text`]) and draws the
//! selection over them.
//!
//! * The pointer is a text cursor over words. A drag from one selects word
//!   by word in reading order, across pages, and scrolls at the edge; a
//!   double-click selects a word, a triple-click its line, Shift+click
//!   extends, and a click beside the text clears. A drag from there pans
//!   zoomed pages.
//! * Ctrl+C and Ctrl+Insert copy, Ctrl+A selects the pages shown, and a
//!   right-click on text offers both ([`DetailsPane::show_text_menu`]); a
//!   text or code preview offers them too ([`offer_text_menu`]).
//! * A page's text is read off the main thread, once the pointer is over
//!   the pages in view or the selection reaches it, never to show a page:
//!   [`PDF_BATCH`] pages a run, one run at a time. A page without text, as
//!   a scan, or one that cannot be read has nothing to select.
//!
//! Words are kept in points on their page and placed where it is drawn
//! now, so the selection holds at any zoom, width and scale, with two
//! pages side by side and on pages turned on their side.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene};

use super::contents::{allowed, PDF_BATCH};
use super::DetailsPane;
use crate::announcement::announce;
use crate::icons::Icon;
use crate::thumbnails::documents::{Converter, Version};
use crate::thumbnails::page_text::{self, Area, PageText};
use crate::window::file_drop::{scroll_step, SCROLL_EDGE, SCROLL_TICK};
use crate::window::menu_popover::{ItemAvailability, MenuEntry, MenuItem, MenuPopover};
use crate::window::window_action::WindowAction;

/// How close to the room's edge a drag scrolls the pages, in pixels: less
/// than a file drag does ([`scroll_step`]), as a selection may begin near
/// it.
const EDGE: f64 = 12.0;

/// The text menu's choices, the targets of [`WindowAction::PreviewText`].
const COPY: &str = "copy";

/// The most text copied at once, in bytes; a longer selection is copied
/// up to the page that would pass it, and says so.
const COPY_LIMIT: usize = 32 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    /// A test's limit in place of [`COPY_LIMIT`].
    static COPY_LIMIT_FOR_TESTS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The most text copied at once, in bytes ([`COPY_LIMIT`]).
fn copy_limit() -> usize {
    #[cfg(test)]
    if let Some(limit) = COPY_LIMIT_FOR_TESTS.get() {
        return limit;
    }
    COPY_LIMIT
}
const SELECT_ALL: &str = "select-all";

/// A place between words: the page's index, and the word's it is before.
type Place = (usize, usize);

/// The places a word, or more, is between.
type Span = (Place, Place);

/// Where the text of the pages shown is read from.
#[derive(Debug, Clone)]
pub(super) struct Source {
    /// The PDF shown, or the one an office document was converted to.
    pub(super) path: PathBuf,
    /// Network previews are off: a PDF on a network file system is not
    /// read.
    pub(super) local_only: bool,
    /// The office document it was made from, if one.
    pub(super) document: Option<Converted>,
    /// The PDF as it was when its pages were drawn; none for an office
    /// document's, a file of the app's own with a name of its own for each
    /// version of the document, whose time each use of it changes.
    pub(super) version: Option<Version>,
}

/// The office document a PDF was made from.
#[derive(Debug, Clone)]
pub(super) struct Converted {
    /// What made the PDF, in whose sandbox it is read.
    pub(super) converter: Arc<Converter>,
    /// A spreadsheet's text is read row by row.
    pub(super) is_spreadsheet: bool,
}

impl Source {
    /// The PDF at `path`, made from `document` if one, its version not
    /// known yet.
    pub(super) fn new(path: &Path, local_only: bool, document: Option<&Converted>) -> Self {
        Self {
            path: path.to_owned(),
            local_only,
            document: document.cloned(),
            version: None,
        }
    }

    /// The text of the pages `first` to `last`, from 1. Only a plain file
    /// that may be read ([`allowed`]), as its pages are, and only of the
    /// version they were drawn from. Blocks.
    fn read(&self, first: u32, last: u32, cancellation: &gio::Cancellable) -> Option<Vec<PageText>> {
        if cancellation.is_cancelled() {
            return None;
        }
        let version = Version::of(&self.path)?;
        let is_drawn = self.document.is_some() || self.version.as_ref() == Some(&version);
        if !(is_drawn && allowed(&self.path, self.local_only)) {
            return None;
        }
        let pages = match &self.document {
            Some(document) => document.converter.text(&self.path, first, last, cancellation),
            None => page_text::read(&self.path, first, last, cancellation),
        }?;
        if self.document.is_none() && Version::of(&self.path)? != version {
            return None;
        }
        let in_rows = self
            .document
            .as_ref()
            .is_some_and(|document| document.is_spreadsheet);
        Some(if in_rows {
            pages.iter().map(page_text::in_rows).collect()
        } else {
            pages
        })
    }
}

/// What the button held over the pages does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// Selects text.
    Select,
    /// Nothing yet: the page pressed was still to be read.
    Wait,
    /// Pans zoomed pages, from where the pointer and the scrolling were.
    Pan((f64, f64), (f64, f64)),
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};

    use gtk::subclass::prelude::*;
    use gtk::{gdk, gio, glib};

    use super::{Drag, PageText, Source, Span};

    /// Private state of [`super::DocumentPages`].
    #[derive(Debug, Default)]
    pub(crate) struct DocumentPages {
        pub(super) source: RefCell<Option<Source>>,
        /// The text of the pages read, by their index.
        pub(super) texts: RefCell<BTreeMap<usize, PageText>>,
        /// The pages to read.
        pub(super) wanted: RefCell<BTreeSet<usize>>,
        /// Stops the read under way.
        pub(super) reading: RefCell<Option<gio::Cancellable>>,
        /// The word the selection began at, and the one it goes to: none
        /// until something is selected.
        pub(super) anchor: Cell<Option<Span>>,
        pub(super) focus: Cell<Option<Span>>,
        /// The selection is copied once the pages it covers are read,
        /// unless the clipboard, listened to here, changes before.
        pub(super) copies: RefCell<Option<(gdk::Clipboard, glib::SignalHandlerId)>>,
        /// Says "Copying…" once a copy has waited a second for its pages.
        pub(super) copy_timer: RefCell<Option<glib::SourceId>>,
        /// The copy under way: its text so far, and the next page (an
        /// index) to add to it.
        pub(super) copied: RefCell<Option<(String, usize)>>,
        pub(super) drag: Cell<Option<Drag>>,
        /// The pointer moved past the drag threshold since the press.
        pub(super) dragged: Cell<bool>,
        /// Where the pointer was last, in the room the pages scroll in.
        pub(super) pointer: Cell<(f64, f64)>,
        pub(super) scroll_timer: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DocumentPages {
        const NAME: &'static str = "OxDocumentPages";
        type Type = super::DocumentPages;
        type ParentType = gtk::Grid;
    }

    impl ObjectImpl for DocumentPages {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().read_pointer();
        }

        fn dispose(&self) {
            self.obj().forget_text();
        }
    }

    impl WidgetImpl for DocumentPages {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            use gtk::prelude::{ObjectExt as _, WidgetExt as _};
            // Only the pages in view, of up to 5,000 laid out, and what is
            // over them (#76).
            let obj = self.obj();
            let in_view = obj.in_view_range();
            let mut index = 0;
            let mut child = obj.first_child();
            while let Some(widget) = child {
                if widget.is::<gtk::Picture>() {
                    if in_view.contains(&index) {
                        obj.snapshot_child(&widget, snapshot);
                    }
                    index += 1;
                } else {
                    obj.snapshot_child(&widget, snapshot);
                }
                child = widget.next_sibling();
            }
            obj.draw_selection(snapshot);
        }
    }

    impl GridImpl for DocumentPages {}
}

glib::wrapper! {
    /// The pages of the document shown, one under the other or two side by
    /// side, whose text can be selected and copied.
    pub(crate) struct DocumentPages(ObjectSubclass<imp::DocumentPages>)
        @extends gtk::Grid, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

/// What a key does to a text that is selected and copied: the pages' and
/// Quick preview's text and Details strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum TextKey {
    /// Ctrl+C or Ctrl+Insert.
    Copy,
    /// Ctrl+A.
    SelectAll,
}

impl TextKey {
    /// The text key `key` with `modifiers` is: none with Shift, Alt or
    /// Super held too.
    pub(in crate::window) fn of(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<Self> {
        let held = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK;
        if modifiers & held != gdk::ModifierType::CONTROL_MASK {
            return None;
        }
        match key.to_lower() {
            gdk::Key::c | gdk::Key::Insert | gdk::Key::KP_Insert => Some(Self::Copy),
            gdk::Key::a => Some(Self::SelectAll),
            _ => None,
        }
    }
}

/// Where a page is drawn in the grid, and how large a point of it is.
#[derive(Debug, Clone, Copy)]
struct Drawn {
    area: Area,
    scale: f64,
}

impl Drawn {
    /// `point` of the grid, in points on the page.
    fn on_page(self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            (x - self.area.left) / self.scale,
            (y - self.area.top) / self.scale,
        )
    }

    /// `area` of the page, in the grid, as far as it is on the page.
    fn in_grid(self, area: Area) -> graphene::Rect {
        let place = |at: f64, start: f64, end: f64| (start + at * self.scale).clamp(start, end);
        let (left, right) = (self.area.left, self.area.right);
        let (top, bottom) = (self.area.top, self.area.bottom);
        let (x, y) = (place(area.left, left, right), place(area.top, top, bottom));
        let (width, height) = (
            place(area.right, left, right) - x,
            place(area.bottom, top, bottom) - y,
        );
        #[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
        graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
    }
}

impl DocumentPages {
    /// The pages shown, from the first.
    pub(super) fn pages(&self) -> impl Iterator<Item = gtk::Picture> {
        std::iter::successors(self.first_child(), WidgetExt::next_sibling)
            .filter_map(|page| page.downcast::<gtk::Picture>().ok())
    }

    /// Whether the pages shown were drawn from another version of the
    /// document than `source`, read now: another PDF converted from an
    /// office document, or a PDF changed or replaced since.
    pub(super) fn shows_other_than(&self, source: &Source) -> bool {
        self.imp().source.borrow().as_ref().is_some_and(|known| {
            known.path != source.path
                || matches!((&known.version, &source.version), (Some(known), Some(now)) if known != now)
        })
    }

    /// The document shown is `source`'s, unless it is known already.
    pub(super) fn set_source(&self, source: Source) {
        let known = self
            .imp()
            .source
            .borrow()
            .as_ref()
            .map(|known| known.path == source.path && known.version == source.version);
        if known == Some(false) {
            self.forget_text();
        }
        if known != Some(true) {
            self.imp().source.replace(Some(source));
        }
    }

    /// Forgets the document's text and its selection, as its pages go.
    pub(super) fn forget_text(&self) {
        let imp = self.imp();
        self.stop_drag();
        if let Some(reading) = imp.reading.take() {
            reading.cancel();
        }
        imp.source.replace(None);
        imp.texts.borrow_mut().clear();
        imp.wanted.borrow_mut().clear();
        self.stop_copy();
        self.deselect();
    }

    /// Reads the pointer over the pages.
    fn read_pointer(&self) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = pages)]
            self,
            move |_, x, y| {
                pages.note_pointer((x, y));
                pages.want(pages.in_view());
                pages.show_cursor();
            }
        ));
        self.add_controller(motion);

        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = pages)]
            self,
            move |click, presses, x, y| pages.pressed(click, presses, (x, y))
        ));
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = pages)]
            self,
            move |drag, dx, dy| pages.dragged(drag, (dx, dy))
        ));
        drag.connect_end(glib::clone!(
            #[weak(rename_to = pages)]
            self,
            move |_, _| pages.stop_drag()
        ));
        drag.connect_cancel(glib::clone!(
            #[weak(rename_to = pages)]
            self,
            move |_, _| pages.stop_drag()
        ));
        self.add_controller(drag.clone());
        self.add_controller(click.clone());
        drag.group_with(&click);
    }

    /// A press at `point`: on a word it begins a selection there, or
    /// selects the word or its line; elsewhere it clears the selection.
    fn pressed(&self, click: &gtk::GestureClick, presses: i32, point: (f64, f64)) {
        let imp = self.imp();
        // A finger scrolls the pages.
        if click
            .device()
            .is_some_and(|device| device.source() == gdk::InputSource::Touchscreen)
        {
            return;
        }
        self.note_pointer(point);
        let extends = click
            .current_event_state()
            .contains(gdk::ModifierType::SHIFT_MASK)
            && imp.anchor.get().is_some();
        let word = self.word_under(point);
        if extends && (word.is_some() || self.has_selection()) {
            self.select(self.place_at(point));
        } else if let Some((page, word)) = word {
            let words = match presses {
                1 | 2 => word..word + 1,
                _ => imp
                    .texts
                    .borrow()
                    .get(&page)
                    .map_or(word..word, |text| text.line_of(word)),
            };
            let span = ((page, words.start), (page, words.end));
            imp.anchor.set(Some(span));
            self.select((presses > 1).then_some(span));
        } else {
            self.deselect();
            imp.drag.set(self.pan().or(Some(Drag::Wait)));
            return;
        }
        // Not a pan of the zoomed pages.
        click.set_state(gtk::EventSequenceState::Claimed);
        imp.drag.set(Some(Drag::Select));
        if let Some(pane) = self
            .ancestor(DetailsPane::static_type())
            .and_downcast::<DetailsPane>()
        {
            pane.take_text_keyboard();
        }
    }

    /// The pointer moved by `offset` with the button held.
    fn dragged(&self, gesture: &gtk::GestureDrag, offset: (f64, f64)) {
        let imp = self.imp();
        let Some((start, drag)) = gesture.start_point().zip(imp.drag.get()) else {
            return;
        };
        self.note_pointer((start.0 + offset.0, start.1 + offset.1));
        #[expect(clippy::cast_possible_truncation, reason = "a distance on the screen")]
        let (across, down) = (offset.0 as i32, offset.1 as i32);
        if !imp.dragged.get() && !self.drag_check_threshold(0, 0, across, down) {
            return;
        }
        imp.dragged.set(true);
        match drag {
            Drag::Select => {
                self.extend();
                self.scroll_while_dragged();
            }
            Drag::Wait => {
                if let Some((page, word)) = self.word_under(start) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                    imp.anchor.set(Some(((page, word), (page, word + 1))));
                    imp.drag.set(Some(Drag::Select));
                }
            }
            Drag::Pan(from, scrolled) => {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                self.set_cursor_from_name(Some("grabbing"));
                let to = imp.pointer.get();
                self.scroll_to((scrolled.0 + from.0 - to.0, scrolled.1 + from.1 - to.1));
            }
        }
    }

    /// A pan from here, if the pages are zoomed.
    fn pan(&self) -> Option<Drag> {
        let pane = self
            .ancestor(DetailsPane::static_type())
            .and_downcast::<DetailsPane>()?;
        let (across, down) = self.scrolling()?;
        (pane.zoom().level() > 1.0)
            .then(|| Drag::Pan(self.imp().pointer.get(), (across.value(), down.value())))
    }

    /// The button was let go.
    fn stop_drag(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.scroll_timer.take() {
            timer.remove();
        }
        imp.dragged.set(false);
        if let Some(drag) = imp.drag.take() {
            self.show_cursor();
            if drag == Drag::Select {
                self.announce_selection();
            }
        }
    }

    /// Says that text is selected, if any is.
    fn announce_selection(&self) {
        if self.has_selection() {
            self.say(&ox_core::i18n::gettext("Text selected"));
        }
    }

    /// Reads `message` to screen readers.
    fn say(&self, message: &str) {
        announce(self, message, gtk::AccessibleAnnouncementPriority::Medium);
    }

    /// Selects to the word the pointer is at now.
    fn extend(&self) {
        let imp = self.imp();
        if let Some(point) = self.grid_point(imp.pointer.get()) {
            self.select(self.place_at(point));
        }
    }

    /// Scrolls while the pointer is held at the room's edge, and follows
    /// the pages as they scroll under it, until the button is let go.
    fn scroll_while_dragged(&self) {
        let imp = self.imp();
        if imp.scroll_timer.borrow().is_some() {
            return;
        }
        let timer = glib::timeout_add_local(
            SCROLL_TICK,
            glib::clone!(
                #[weak(rename_to = pages)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    pages.extend();
                    if let Some((across, down)) = pages.scrolling() {
                        scroll_toward(pages.imp().pointer.get(), &across, &down);
                    }
                    glib::ControlFlow::Continue
                }
            ),
        );
        imp.scroll_timer.replace(Some(timer));
    }

    /// The scrolling across and down the pages.
    fn scrolling(&self) -> Option<(gtk::Adjustment, gtk::Adjustment)> {
        let room = self.parent().and_downcast::<gtk::Viewport>()?;
        room.hadjustment().zip(room.vadjustment())
    }

    /// Scrolls the pages to `across` and `down`, as far as they go.
    fn scroll_to(&self, (across, down): (f64, f64)) {
        if let Some((horizontal, vertical)) = self.scrolling() {
            horizontal.set_value(across);
            vertical.set_value(down);
        }
    }

    /// Notes that the pointer is at `point` of the grid.
    fn note_pointer(&self, point: (f64, f64)) {
        if let Some(at) = self
            .parent()
            .and_then(|room| self.compute_point(&room, &graphene_point(point)))
        {
            self.imp().pointer.set((f64::from(at.x()), f64::from(at.y())));
        }
    }

    /// `point` of the room the pages scroll in, in the grid.
    fn grid_point(&self, point: (f64, f64)) -> Option<(f64, f64)> {
        let at = self.parent()?.compute_point(self, &graphene_point(point))?;
        Some((f64::from(at.x()), f64::from(at.y())))
    }

    /// The text cursor over a word, else the pane's own.
    fn show_cursor(&self) {
        let imp = self.imp();
        if imp.drag.get().is_some() {
            return;
        }
        let over_text = self
            .grid_point(imp.pointer.get())
            .is_some_and(|point| self.word_under(point).is_some());
        let wanted = over_text.then_some("text");
        if self.cursor().and_then(|cursor| cursor.name()).as_deref() != wanted {
            self.set_cursor_from_name(wanted);
        }
    }

    /// Where `page`, whose text is `text`, is drawn.
    fn drawn(&self, page: &gtk::Picture, text: &PageText) -> Option<Drawn> {
        let shown = page.paintable()?;
        let corner = page.compute_point(self, &graphene::Point::zero())?;
        let (width, height) = (f64::from(page.width()), f64::from(page.height()));
        let aspect = shown.intrinsic_aspect_ratio();
        if aspect <= 0.0 || width <= 0.0 || height <= 0.0 {
            return None;
        }
        // As the picture fits it into its place (`ContentFit::Contain`).
        let across = width.min(height * aspect);
        let left = f64::from(corner.x()) + (width - across) / 2.0;
        let top = f64::from(corner.y()) + (height - across / aspect) / 2.0;
        let scale = across / text.shown_width(aspect);
        (scale.is_finite() && scale > 0.0).then_some(Drawn {
            area: Area {
                left,
                top,
                right: left + across,
                bottom: top + across / aspect,
            },
            scale,
        })
    }

    /// The indices of the pages in view.
    fn in_view(&self) -> Vec<usize> {
        self.in_view_range().collect()
    }

    /// The indices of the pages in view.
    fn in_view_range(&self) -> Range<usize> {
        let Some(room) = self.parent() else {
            return 0..0;
        };
        self.pages_between(&room, 0.0, f64::from(room.height()))
    }

    /// The indices of the pages any of which lies between `top` and
    /// `bottom`, in `within`'s coordinates, found by halving, as the pages
    /// go down in order (two side by side in Two pages). A page not laid
    /// out yet counts as within, after the ones laid out.
    pub(super) fn pages_between(
        &self,
        within: &impl IsA<gtk::Widget>,
        top: f64,
        bottom: f64,
    ) -> Range<usize> {
        let pages: Vec<gtk::Picture> = self.pages().collect();
        let place = |page: &gtk::Picture| {
            page.compute_bounds(within)
                .filter(|bounds| bounds.height() > 0.0)
                .map(|bounds| (f64::from(bounds.y()), f64::from(bounds.y() + bounds.height())))
        };
        let first = pages.partition_point(|page| place(page).is_some_and(|(_, end)| end <= top));
        let last = pages.partition_point(|page| place(page).is_none_or(|(start, _)| start < bottom));
        first..last.max(first)
    }

    /// The page nearest to `point`, and its index.
    fn page_at(&self, point: (f64, f64)) -> Option<(usize, gtk::Picture)> {
        let away = |page: &gtk::Picture| {
            page.compute_bounds(self).map_or(f64::INFINITY, |bounds| {
                let (start, end) = (bounds.top_left(), bounds.bottom_right());
                let (across, down) = Area {
                    left: start.x().into(),
                    top: start.y().into(),
                    right: end.x().into(),
                    bottom: end.y().into(),
                }
                .distance(point);
                across.hypot(down)
            })
        };
        self.pages()
            .enumerate()
            .min_by(|(_, one), (_, other)| away(one).total_cmp(&away(other)))
    }

    /// The page and the word under `point`, if a word is.
    fn word_under(&self, point: (f64, f64)) -> Option<Place> {
        let (index, page) = self.page_at(point)?;
        let texts = self.imp().texts.borrow();
        let text = texts.get(&index)?;
        let word = text.word_at(self.drawn(&page, text)?.on_page(point))?;
        Some((index, word))
    }

    /// What a selection dragged to `point` goes to; the start of a page
    /// not read yet, which is then read.
    fn place_at(&self, point: (f64, f64)) -> Option<Span> {
        let (index, page) = self.page_at(point)?;
        let texts = self.imp().texts.borrow();
        let words = texts
            .get(&index)
            .and_then(|text| Some(text.place_at(self.drawn(&page, text)?.on_page(point))))
            .unwrap_or(0..0);
        Some(((index, words.start), (index, words.end)))
    }

    /// Selects nothing.
    fn deselect(&self) {
        self.imp().anchor.set(None);
        self.select(None);
    }

    /// Selects from the word the selection began at to `focus`, or
    /// nothing; reads the pages it covers in view, the others as they come
    /// into view or are copied.
    fn select(&self, focus: Option<Span>) {
        let imp = self.imp();
        self.stop_copy();
        if imp.focus.replace(focus) != focus {
            self.queue_draw();
        }
        self.read_selected_in_view();
    }

    /// Reads the pages in view the selection covers, so it is drawn on
    /// them.
    pub(super) fn read_selected_in_view(&self) {
        if let Some((from, to)) = self.selection() {
            let covered = from.0..=to.0;
            self.want(self.in_view().into_iter().filter(|index| covered.contains(index)));
        }
    }

    /// Selects all the text of the pages shown (Ctrl+A), at once: the
    /// pages out of view are read only as they come into view, or are
    /// copied.
    pub(super) fn select_all(&self) {
        self.imp().anchor.set(Some(((0, 0), (0, 0))));
        let end = (usize::MAX, usize::MAX);
        self.select(Some((end, end)));
        self.announce_selection();
    }

    /// The places the selection is between, if there is one.
    fn selection(&self) -> Option<Span> {
        let (anchor, focus) = self.imp().anchor.get().zip(self.imp().focus.get())?;
        let span = (anchor.0.min(focus.0), anchor.1.max(focus.1));
        (span.0 < span.1).then_some(span)
    }

    /// The words of the page `index`, of `count`, that are selected.
    fn selected_on(&self, index: usize, count: usize) -> Range<usize> {
        let Some((from, to)) = self.selection() else {
            return 0..0;
        };
        let start = match index.cmp(&from.0) {
            std::cmp::Ordering::Less => count,
            std::cmp::Ordering::Equal => from.1.min(count),
            std::cmp::Ordering::Greater => 0,
        };
        let end = match index.cmp(&to.0) {
            std::cmp::Ordering::Less => count,
            std::cmp::Ordering::Equal => to.1.min(count),
            std::cmp::Ordering::Greater => 0,
        };
        start..end.max(start)
    }

    /// Whether any text is selected, or may be on a page still to be read.
    pub(super) fn has_selection(&self) -> bool {
        let texts = self.imp().texts.borrow();
        self.selection().is_some()
            && (0..self.pages().count()).any(|index| match texts.get(&index) {
                Some(text) => !self.selected_on(index, text.len()).is_empty(),
                None => !self.selected_on(index, usize::MAX).is_empty(),
            })
    }

    /// Copies the text selected, once the pages it covers are read; not if
    /// something else was copied by then. A copy that waits over a second
    /// says "Copying…".
    pub(super) fn copy(&self) {
        self.stop_copy();
        let Some(((from, _), _)) = self.selection() else {
            return;
        };
        self.imp().copied.replace(Some((String::new(), from)));
        self.copy_on();
    }

    /// Adds the pages of the selection read to the copy under way, in
    /// order, and lets go of the text of those far from the view; copies it once
    /// the last is added or it reaches [`COPY_LIMIT`]; else reads on.
    fn copy_on(&self) {
        let imp = self.imp();
        let Some(((_, _), (to, _))) = self.selection() else {
            return;
        };
        let last = to.min(self.pages().count().saturating_sub(1));
        // Near the view: a batch of pages either side.
        let in_view = self.in_view_range();
        let near = in_view.start.saturating_sub(PDF_BATCH as usize)..in_view.end + PDF_BATCH as usize;
        let mut cut = None;
        {
            let mut copied = imp.copied.borrow_mut();
            let Some((text, next)) = copied.as_mut() else {
                return;
            };
            let mut texts = imp.texts.borrow_mut();
            while *next <= last {
                let Some(page) = texts.get(next) else {
                    break;
                };
                let words = page.text(&self.selected_on(*next, page.len()));
                if text.len() + words.len() + 1 > copy_limit() {
                    cut = Some(*next);
                    break;
                }
                if !words.is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&words);
                }
                if !near.contains(next) {
                    texts.remove(next);
                }
                *next += 1;
            }
            if cut.is_none() && *next <= last {
                let wanted = *next..=last;
                drop((texts, copied));
                self.wait_for_copy();
                self.want(wanted);
                return;
            }
        }
        let Some((text, _)) = imp.copied.take() else {
            return;
        };
        self.stop_copy();
        // Cut short, it says so where the window says what was not done.
        let window = self.root().and_downcast::<crate::window::BrowserWindow>();
        let tell = |message: &str| match &window {
            Some(window) => window.show_message(message),
            None => self.say(message),
        };
        match cut {
            // Its first page alone is past the limit: nothing to copy.
            Some(_) if text.is_empty() => tell(&ox_core::i18n::gettext("Text not copied: it is too long")),
            // Copied up to the page before the one that would pass it
            // (its index, so its number from 1).
            Some(index) => {
                self.clipboard().set_text(&text);
                let page = ox_core::format::group_digits(u64::try_from(index).unwrap_or(u64::MAX));
                tell(
                    &ox_core::i18n::gettext("Text copied up to page {page}: the rest is too long")
                        .replace("{page}", &page),
                );
            }
            None if text.is_empty() => {}
            None => {
                self.clipboard().set_text(&text);
                self.say(&ox_core::i18n::gettext("Text copied"));
            }
        }
    }

    /// Has the copy under way wait for its pages: stopped if something
    /// else is copied, and "Copying…" after a second.
    fn wait_for_copy(&self) {
        let imp = self.imp();
        if imp.copies.borrow().is_none() {
            let clipboard = self.clipboard();
            let handler = clipboard.connect_changed(glib::clone!(
                #[weak(rename_to = pages)]
                self,
                move |_| pages.stop_copy()
            ));
            imp.copies.replace(Some((clipboard, handler)));
        }
        if imp.copy_timer.borrow().is_none() {
            let pages = self.downgrade();
            let timer = glib::timeout_add_local_once(std::time::Duration::from_secs(1), move || {
                let Some(pages) = pages.upgrade() else {
                    return;
                };
                pages.imp().copy_timer.replace(None);
                if pages.imp().copied.borrow().is_some() {
                    pages.say(&ox_core::i18n::gettext("Copying…"));
                }
            });
            imp.copy_timer.replace(Some(timer));
        }
    }

    /// Forgets the copy that waits for pages, if one does.
    fn stop_copy(&self) {
        let imp = self.imp();
        // The pages it still wanted are not read, but those in view.
        if let Some((_, next)) = imp.copied.take() {
            let in_view = self.in_view_range();
            imp.wanted
                .borrow_mut()
                .retain(|index| *index < next || in_view.contains(index));
        }
        if let Some((clipboard, handler)) = imp.copies.take() {
            clipboard.disconnect(handler);
        }
        if let Some(timer) = imp.copy_timer.take() {
            timer.remove();
        }
    }

    /// Ctrl+C or Ctrl+Insert copies what is selected, Ctrl+A selects all;
    /// whether `key` was one of them.
    pub(super) fn text_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        if !self.is_mapped() {
            return false;
        }
        match TextKey::of(key, modifiers) {
            Some(TextKey::Copy) if self.has_selection() => self.copy(),
            Some(TextKey::SelectAll) => self.select_all(),
            _ => return false,
        }
        true
    }

    /// Whether a word or the selection is at `point`.
    fn has_text_at(&self, point: (f64, f64)) -> bool {
        let at = graphene_point(point);
        self.word_under(point).is_some()
            || self
                .marks(self.in_view_range())
                .iter()
                .any(|area| area.contains_point(&at))
    }

    /// Reads the text of `pages`, those shown and not read yet.
    fn want(&self, pages: impl IntoIterator<Item = usize>) {
        let imp = self.imp();
        let shown = self.pages().count();
        {
            let texts = imp.texts.borrow();
            let wanted: BTreeSet<usize> = pages
                .into_iter()
                .take_while(|index| *index < shown)
                .filter(|index| !texts.contains_key(index))
                .collect();
            imp.wanted.borrow_mut().extend(wanted);
        }
        self.read_next();
    }

    /// Reads the next pages wanted, unless a read runs.
    fn read_next(&self) {
        let imp = self.imp();
        if imp.reading.borrow().is_some() {
            return;
        }
        let Some(source) = imp.source.borrow().clone() else {
            return;
        };
        let (Some(first), at_most) = (imp.wanted.borrow_mut().pop_first(), PDF_BATCH as usize) else {
            return;
        };
        let count = (1..at_most)
            .take_while(|by| imp.wanted.borrow_mut().remove(&(first + by)))
            .count()
            + 1;
        let cancellation = gio::Cancellable::new();
        imp.reading.replace(Some(cancellation.clone()));
        let pages = self.downgrade();
        glib::spawn_future_local(async move {
            let stop = cancellation.clone();
            let read = gio::spawn_blocking(move || {
                let page = |index: usize| u32::try_from(index).unwrap_or(u32::MAX);
                source.read(page(first + 1), page(first + count), &stop)
            })
            .await;
            let Some(pages) = pages.upgrade().filter(|_| !cancellation.is_cancelled()) else {
                return;
            };
            let mut read = read.ok().flatten().unwrap_or_default().into_iter();
            // A page that could not be read has no text to select.
            pages
                .imp()
                .texts
                .borrow_mut()
                .extend((first..first + count).map(|index| (index, read.next().unwrap_or_default())));
            pages.text_arrived();
        });
    }

    /// Pages were read: the selection that waited for them goes on.
    fn text_arrived(&self) {
        let imp = self.imp();
        imp.reading.replace(None);
        self.queue_draw();
        self.show_cursor();
        if imp.copied.borrow().is_some() {
            self.copy_on();
        }
        self.read_next();
    }

    /// Draws the selection over the pages in view, in the color the skin
    /// gives the grid (`.preview-pages`): as one, as the areas of lines
    /// set tightly overlap.
    fn draw_selection(&self, snapshot: &gtk::Snapshot) {
        let marks = self.marks(self.in_view_range());
        if marks.is_empty() {
            return;
        }
        let color = self.color();
        snapshot.push_opacity(color.alpha().into());
        for area in marks {
            snapshot.append_color(&color.with_alpha(1.0), &area);
        }
        snapshot.pop();
    }

    /// Where the selection is on the pages of `shown` (their indices), in
    /// the grid.
    fn marks(&self, shown: Range<usize>) -> Vec<graphene::Rect> {
        let mut marks = Vec::new();
        let texts = self.imp().texts.borrow();
        for (index, page) in self.pages().enumerate().skip(shown.start).take(shown.len()) {
            let Some(text) = texts.get(&index) else {
                continue;
            };
            let chosen = self.selected_on(index, text.len());
            if chosen.is_empty() {
                continue;
            }
            if let Some(drawn) = self.drawn(&page, text) {
                marks.extend(text.areas(&chosen).into_iter().map(|area| drawn.in_grid(area)));
            }
        }
        marks
    }
}

/// Scrolls `across` and `down` one tick of a drag held at `point` of the
/// room they scroll: toward the edge the pointer is near or past, faster
/// the nearer or further past it is.
pub(in crate::window) fn scroll_toward((x, y): (f64, f64), across: &gtk::Adjustment, down: &gtk::Adjustment) {
    let nearer = SCROLL_EDGE / EDGE;
    let step = |at: f64, room: f64| scroll_step(at * nearer, room * nearer);
    across.set_value(across.value() + step(x, across.page_size()));
    down.set_value(down.value() + step(y, down.page_size()));
}

/// `point` as a widget's coordinates are given.
pub(in crate::window) fn graphene_point((x, y): (f64, f64)) -> graphene::Point {
    #[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
    graphene::Point::new(x as f32, y as f32)
}

/// What puts the keyboard where a click on the document's text should
/// ([`DetailsPane::set_text_keyboard`]).
pub(super) struct TextKeyboard(Box<dyn Fn()>);

impl std::fmt::Debug for TextKeyboard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("TextKeyboard")
    }
}

impl DetailsPane {
    /// Has a click on the document's text call `take` to put the keyboard
    /// somewhere: Quick preview's content, which draws its border only
    /// after Tab (owner, 2026-12-21). Without it the pages' scroller takes
    /// the keyboard, so that the keys scroll it.
    pub(in crate::window) fn set_text_keyboard(&self, take: impl Fn() + 'static) {
        self.imp()
            .text_keyboard
            .replace(Some(TextKeyboard(Box::new(take))));
    }

    /// Puts the keyboard where a click on the document's text should.
    pub(super) fn take_text_keyboard(&self) {
        match self.imp().text_keyboard.borrow().as_ref() {
            Some(take) => (take.0)(),
            None => {
                self.contents().pdf_scroller.grab_focus();
            }
        }
    }

    /// The keys and the menu of the document's text.
    pub(super) fn install_document_text(&self) {
        let contents = self.contents();
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                if pane.document_text_key(key, modifiers) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        contents.pdf_scroller.add_controller(keys);
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |click, _, x, y| {
                // Elsewhere the click is the pane's menu's.
                if pane.contents().pdf_pages.has_text_at((x, y)) {
                    click.set_state(gtk::EventSequenceState::Claimed);
                    pane.show_text_menu((x, y));
                }
            }
        ));
        contents.pdf_pages.add_controller(click);
    }

    /// Selects none of the document's text, as other text is selected.
    pub(in crate::window) fn deselect_document(&self) {
        self.contents().pdf_pages.deselect();
    }

    /// A key pressed with the document's pages shown: whether it copied
    /// their text or selected it all ([`DocumentPages::text_key`]).
    pub(in crate::window) fn document_text_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        self.contents().pdf_pages.text_key(key, modifiers)
    }

    /// Selects all the document's text if its pages have the keyboard,
    /// or all the text the pane shows if it has; whether they had.
    pub(in crate::window) fn select_focused_document(&self) -> bool {
        let contents = self.contents();
        let text = self.text_view();
        if text.has_focus() {
            run_text_view_choice(&text, SELECT_ALL);
            return true;
        }
        let focused = contents.pdf_scroller.has_focus();
        if focused {
            contents.pdf_pages.select_all();
        }
        focused
    }

    /// Opens the text's menu at (`x`, `y`) of the pages: Copy and Select
    /// all.
    fn show_text_menu(&self, point: (f64, f64)) {
        let contents = self.contents();
        let Some(at) = contents.pdf_pages.compute_point(self, &graphene_point(point)) else {
            return;
        };
        contents.pdf_scroller.grab_focus();
        let menu = MenuPopover::kept_by(self, "document-text-menu");
        menu.set_entries(text_menu(contents.pdf_pages.has_selection()));
        #[expect(clippy::cast_possible_truncation, reason = "a pointer position fits in i32")]
        menu.set_pointing_to(Some(&gdk::Rectangle::new(at.x() as i32, at.y() as i32, 1, 1)));
        menu.popup();
    }

    /// Runs the text menu's choice `name` on the text or the pages the
    /// pane shows, as `win.preview-text` asks.
    pub(in crate::window) fn run_text_choice(&self, name: &str) {
        let contents = self.contents();
        let text = self.text_view();
        if text.is_mapped() {
            run_text_view_choice(&text, name);
            return;
        }
        let pages = &contents.pdf_pages;
        match name {
            COPY => pages.copy(),
            SELECT_ALL => pages.select_all(),
            _ => {}
        }
    }
}

/// Gives `view`, a preview's text or code, the text menu on a
/// right-click, in place of GTK's own menu or the pane's: Copy and Select
/// all, as the pages' text has, which `win.preview-text` runs on the text
/// shown ([`run_text_view_choice`]). The click, and the menu as it closes,
/// give the keyboard to `take_keyboard`'s choice.
pub(in crate::window) fn offer_text_menu(view: &gtk::TextView, take_keyboard: impl Fn() + 'static) {
    let take_keyboard: Rc<dyn Fn()> = Rc::new(take_keyboard);
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    click.connect_pressed(move |click, _, x, y| {
        let Some(view) = click.widget().and_downcast::<gtk::TextView>() else {
            return;
        };
        // A table in the text has its own menu.
        let on_table = view.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|picked| {
            let around = std::iter::successors(Some(picked), WidgetExt::parent);
            around
                .take_while(|widget| *widget != *view.upcast_ref::<gtk::Widget>())
                .any(|widget| widget.has_css_class(crate::window::quick_preview::markdown::TABLE))
        });
        if on_table {
            return;
        }
        // GTK's text view takes no child of another kind: its scroller
        // keeps the menu.
        let Some(owner) = view.parent() else {
            return;
        };
        let Some(at) = view.compute_point(&owner, &graphene_point((x, y))) else {
            return;
        };
        click.set_state(gtk::EventSequenceState::Claimed);
        take_keyboard();
        let menu = MenuPopover::kept_by(&owner, "text-view-menu");
        // Else GTK gives the keyboard back to the menu's owner.
        let after = Rc::clone(&take_keyboard);
        menu.after_close(move |_| after());
        menu.set_entries(text_menu(view.buffer().has_selection()));
        #[expect(clippy::cast_possible_truncation, reason = "a pointer position fits in i32")]
        menu.set_pointing_to(Some(&gdk::Rectangle::new(at.x() as i32, at.y() as i32, 1, 1)));
        menu.popup();
    });
    view.add_controller(click);
}

/// [`offer_text_menu`] for the pane's text, which takes the keyboard
/// itself.
pub(super) fn offer_pane_text_menu(text: &gtk::TextView) {
    offer_text_menu(
        text,
        glib::clone!(
            #[weak]
            text,
            move || {
                text.grab_focus();
            }
        ),
    );
}

/// Runs the text menu's choice `name` on `view`, as `win.preview-text`
/// asks.
pub(in crate::window) fn run_text_view_choice(view: &gtk::TextView, name: &str) {
    match name {
        COPY => view.emit_copy_clipboard(),
        SELECT_ALL => view.emit_select_all(true),
        _ => {}
    }
}

/// The entries of a text's menu, Copy and Select all, which run
/// [`WindowAction::PreviewText`]; Copy is disabled without `selected`
/// text. Quick preview's table offers them too.
pub(in crate::window) fn text_menu(selected: bool) -> Vec<MenuEntry> {
    let item = |label: &str, glyph: Icon, name: &str, keys: &'static str| {
        MenuItem::with_text_target(label, glyph, WindowAction::PreviewText, name).with_shortcut(keys)
    };
    let mut copy = item(&ox_core::i18n::gettext("Copy"), Icon::Copy, COPY, "Ctrl+C");
    if !selected {
        copy.availability = ItemAvailability::Disabled;
    }
    let select_all = item(
        &ox_core::i18n::gettext("Select all"),
        Icon::SelectAll24,
        SELECT_ALL,
        "Ctrl+A",
    );
    vec![copy.into(), select_all.into()]
}

#[cfg(test)]
impl DetailsPane {
    /// The text of the page `index` of the document shown, once read, for
    /// tests.
    pub(in crate::window) fn document_text(&self, index: usize) -> Option<String> {
        let texts = self.contents().pdf_pages.imp().texts.borrow();
        texts.get(&index).map(|text| text.text(&(0..text.len())))
    }

    /// The grid of the document's pages, and where in it the middle of the
    /// first word `word` of the page `index` is drawn, for tests.
    pub(in crate::window) fn document_word(&self, index: usize, word: &str) -> (DocumentPages, (f64, f64)) {
        let pages = self.contents().pdf_pages.clone();
        let texts = pages.imp().texts.borrow();
        let text = texts.get(&index).expect("the page's text is read");
        let position = (0..text.len())
            .find(|position| text.text(&(*position..position + 1)) == word)
            .unwrap_or_else(|| panic!("{word} is on page {index}"));
        let page = pages.pages().nth(index).expect("the page");
        let drawn = pages.drawn(&page, text).expect("it is laid out");
        let area = drawn.in_grid(text.areas(&(position..position + 1))[0]);
        drop(texts);
        let middle = area.center();
        (pages, (f64::from(middle.x()), f64::from(middle.y())))
    }

    /// Where the selection is drawn on the pages, for tests.
    pub(in crate::window) fn document_selection(&self) -> Vec<graphene::Rect> {
        self.contents().pdf_pages.marks(0..usize::MAX)
    }

    /// Copies at most `bytes` of text, or [`COPY_LIMIT`], for tests.
    pub(in crate::window) fn copy_at_most(bytes: Option<usize>) {
        COPY_LIMIT_FOR_TESTS.set(bytes);
    }

    /// How many pages of the document were read for their text, for tests.
    pub(in crate::window) fn document_pages_read(&self) -> usize {
        self.contents().pdf_pages.imp().texts.borrow().len()
    }

    /// Whether a page's text is being read, and whether a copy waits for
    /// it, for tests.
    pub(in crate::window) fn document_reads_and_copies(&self) -> (bool, bool) {
        let pages = self.contents().pdf_pages.imp();
        (pages.reading.borrow().is_some(), pages.copies.borrow().is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::office_documents::{self, Kind};
    use crate::test_support::pdfs;
    use crate::thumbnails::documents::{self, UsedPdfSandbox};

    /// The text of a PDF that is no longer the one its pages were drawn
    /// from is not read, nor any once it is not wanted.
    ///
    /// parity: VIEW-079
    #[test]
    fn only_the_version_drawn_is_read() {
        let Some(_pdfs) = UsedPdfSandbox::new() else {
            return;
        };
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("Harbour.pdf");
        pdfs::write_text(&path, 0, &[vec![(20, 250, "Harbour")]]);
        let source = Source {
            version: Version::of(&path),
            ..Source::new(&path, false, None)
        };
        let wanted = gio::Cancellable::new();
        assert!(source
            .read(1, 1, &wanted)
            .is_some_and(|pages| pages[0].len() == 1));
        pdfs::write_text(&path, 0, &[vec![(20, 250, "Another harbour")]]);
        assert_eq!(source.read(1, 1, &wanted), None);
        let source = Source {
            version: Version::of(&path),
            ..source
        };
        assert!(source.read(1, 1, &wanted).is_some());
        wanted.cancel();
        assert_eq!(source.read(1, 1, &wanted), None);
    }

    /// An office document's text is read also while its PDF is asked for
    /// again, by a zoom, another pane or a thumbnail, which notes its use
    /// in the file's time.
    ///
    /// parity: VIEW-079
    #[test]
    fn a_document_used_again_during_a_read_keeps_its_text() {
        let cache = tempfile::tempdir().expect("a cache");
        let Some(converter) = documents::test_office(cache.path()) else {
            return;
        };
        let folder = tempfile::tempdir().expect("a temporary folder");
        let item = folder.path().join("Minutes.docx");
        let paragraphs: Vec<String> = (0..1200)
            .map(|index| format!("Paragraph {index} of the harbour minutes"))
            .collect();
        office_documents::write_paragraphs(&item, Kind::Docx, &paragraphs);
        let wanted = gio::Cancellable::new();
        let ask = || converter.pdf(&item, documents::Priority::Preview, &wanted);
        let pdf = ask().expect("converted");
        let converted = Converted {
            converter: Arc::clone(&converter),
            is_spreadsheet: false,
        };
        let source = Source::new(&pdf, false, Some(&converted));
        let before = Version::of(&pdf);
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| source.read(1, 4, &wanted));
            while !reader.is_finished() {
                assert_eq!(ask().as_ref(), Ok(&pdf));
            }
            let pages = reader.join().expect("the read ends").expect("its text");
            assert!(pages.len() == 4 && pages.iter().all(|page| page.len() > 0));
        });
        assert_ne!(Version::of(&pdf), before, "its use was noted during the read");
    }
}
