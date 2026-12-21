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
//!   pages wider than the room.
//! * Ctrl+C and Ctrl+Insert copy, Ctrl+A selects the pages shown, and a
//!   right-click offers both ([`DetailsPane::show_text_menu`]).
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
use std::path::PathBuf;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene};

use super::contents::{allowed, PDF_BATCH};
use super::DetailsPane;
use crate::icons::Icon;
use crate::thumbnails::documents::Converter;
use crate::thumbnails::page_text::{self, Area, PageText};
use crate::window::file_drop::{scroll_step, SCROLL_TICK};
use crate::window::menu_popover::{ItemAvailability, MenuItem, MenuPopover};
use crate::window::window_action::WindowAction;

/// How close to the room's edge a drag scrolls the pages, in pixels: less
/// than a file drag does, as a selection may begin near it.
const EDGE: f64 = 12.0;

/// How close a file drag scrolls ([`scroll_step`]).
const FILE_DRAG_EDGE: f64 = 40.0;

/// The text menu's choices, the targets of [`WindowAction::PreviewText`].
const COPY: &str = "copy";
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
    /// It is a spreadsheet's, read row by row.
    pub(super) is_spreadsheet: bool,
    /// What converted it, in whose sandbox it is read.
    pub(super) converter: Option<Arc<Converter>>,
}

impl Source {
    /// The text of the pages `first` to `last`, from 1. Only a plain file
    /// that may be read ([`allowed`]), as its pages are. Blocks.
    fn read(&self, first: u32, last: u32, cancellation: &gio::Cancellable) -> Option<Vec<PageText>> {
        let plain = std::fs::metadata(&self.path).is_ok_and(|metadata| metadata.is_file());
        if !(plain && allowed(&self.path, self.local_only)) {
            return None;
        }
        let pages = match &self.converter {
            Some(converter) => converter.text(&self.path, first, last, cancellation),
            None => page_text::read(&self.path, first, last, cancellation),
        }?;
        Some(if self.is_spreadsheet {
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
    /// Pans pages wider than the room, from where the pointer and the
    /// scrolling were.
    Pan((f64, f64), (f64, f64)),
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};

    use gtk::subclass::prelude::*;
    use gtk::{gio, glib};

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
        /// The selection is copied once the pages it covers are read.
        pub(super) copies: Cell<bool>,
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
            self.parent_snapshot(snapshot);
            self.obj().draw_selection(snapshot);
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

    /// The document shown is `source`'s, unless it is known already.
    pub(super) fn set_source(&self, source: Source) {
        let mut known = self.imp().source.borrow_mut();
        if known.as_ref().is_none_or(|known| known.path != source.path) {
            *known = Some(source);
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
        imp.anchor.set(None);
        self.select(None);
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
            if imp.focus.get().is_some() {
                click.set_state(gtk::EventSequenceState::Claimed);
            }
            imp.anchor.set(None);
            self.select(None);
            imp.drag.set(self.pan().or(Some(Drag::Wait)));
            return;
        }
        // Not a click that enlarges the pane's preview.
        click.set_state(gtk::EventSequenceState::Claimed);
        imp.drag.set(Some(Drag::Select));
        if let Some(scroller) = self.ancestor(gtk::ScrolledWindow::static_type()) {
            scroller.grab_focus();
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

    /// A pan from here, if the pages are wider than the room.
    fn pan(&self) -> Option<Drag> {
        let (across, down) = self.scrolling()?;
        (across.upper() > across.page_size() + 1.0)
            .then(|| Drag::Pan(self.imp().pointer.get(), (across.value(), down.value())))
    }

    /// The button was let go.
    fn stop_drag(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.scroll_timer.take() {
            timer.remove();
        }
        imp.dragged.set(false);
        if imp.drag.take().is_some() {
            self.show_cursor();
        }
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
                        let (x, y) = pages.imp().pointer.get();
                        let nearer = FILE_DRAG_EDGE / EDGE;
                        let step = |at: f64, room: f64| scroll_step(at * nearer, room * nearer);
                        pages.scroll_to((
                            across.value() + step(x, across.page_size()),
                            down.value() + step(y, down.page_size()),
                        ));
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

    /// Whether any of `page` is in the room the pages scroll in.
    fn is_in_view(&self, page: &gtk::Picture) -> bool {
        self.parent().is_some_and(|room| {
            page.compute_bounds(&room).is_some_and(|bounds| {
                #[expect(clippy::cast_precision_loss, reason = "a size on the screen")]
                let (width, height) = (room.width() as f32, room.height() as f32);
                bounds
                    .intersection(&graphene::Rect::new(0.0, 0.0, width, height))
                    .is_some()
            })
        })
    }

    /// The indices of the pages in view.
    fn in_view(&self) -> Vec<usize> {
        self.pages()
            .enumerate()
            .filter(|(_, page)| self.is_in_view(page))
            .map(|(index, _)| index)
            .collect()
    }

    /// The page nearest to `point`, and its index.
    fn page_at(&self, (x, y): (f64, f64)) -> Option<(usize, gtk::Picture)> {
        let away = |page: &gtk::Picture| {
            page.compute_bounds(self).map_or(f64::INFINITY, |bounds| {
                let off = |at: f64, start: f32, length: f32| {
                    let (start, end) = (f64::from(start), f64::from(start + length));
                    (start - at).max(at - end).max(0.0)
                };
                off(x, bounds.x(), bounds.width()).hypot(off(y, bounds.y(), bounds.height()))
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

    /// Selects from the word the selection began at to `focus`, or
    /// nothing; reads the pages it covers.
    fn select(&self, focus: Option<Span>) {
        let imp = self.imp();
        imp.copies.set(false);
        if imp.focus.replace(focus) != focus {
            self.queue_draw();
        }
        if let Some((from, to)) = self.selection() {
            self.want(from.0..=to.0);
        }
    }

    /// Selects all the text of the pages shown (Ctrl+A).
    pub(super) fn select_all(&self) {
        self.imp().anchor.set(Some(((0, 0), (0, 0))));
        let end = (usize::MAX, usize::MAX);
        self.select(Some((end, end)));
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

    /// Copies the text selected, once the pages it covers are read.
    pub(super) fn copy(&self) {
        let imp = self.imp();
        let Some((from, to)) = self.selection() else {
            return;
        };
        let covered = from.0..=to.0.min(self.pages().count().saturating_sub(1));
        let copied = {
            let texts = imp.texts.borrow();
            covered
                .clone()
                .map(|index| {
                    texts
                        .get(&index)
                        .map(|text| text.text(&self.selected_on(index, text.len())))
                })
                .collect::<Option<Vec<_>>>()
        };
        imp.copies.set(copied.is_none());
        match copied {
            None => self.want(covered),
            Some(pages) => {
                let pages: Vec<String> = pages.into_iter().filter(|text| !text.is_empty()).collect();
                if !pages.is_empty() {
                    self.clipboard().set_text(&pages.join("\n"));
                }
            }
        }
    }

    /// Ctrl+C or Ctrl+Insert copies what is selected, Ctrl+A selects all;
    /// whether `key` was one of them.
    pub(super) fn text_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let held = gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK;
        if modifiers & held != gdk::ModifierType::CONTROL_MASK || !self.is_mapped() {
            return false;
        }
        match key.to_lower() {
            gdk::Key::c | gdk::Key::Insert | gdk::Key::KP_Insert if self.has_selection() => self.copy(),
            gdk::Key::a => self.select_all(),
            _ => return false,
        }
        true
    }

    /// Whether the page at `point` is known to have text.
    fn has_text_at(&self, point: (f64, f64)) -> bool {
        let page = self.page_at(point);
        let texts = self.imp().texts.borrow();
        page.and_then(|(index, _)| texts.get(&index))
            .is_some_and(|text| text.len() > 0)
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
        if imp.copies.get() {
            self.copy();
        }
        self.read_next();
    }

    /// Draws the selection over the pages in view, in the color the skin
    /// gives the grid (`.preview-pages`).
    fn draw_selection(&self, snapshot: &gtk::Snapshot) {
        let Some((from, to)) = self.selection() else {
            return;
        };
        let color = self.color();
        let texts = self.imp().texts.borrow();
        for (index, page) in self.pages().enumerate() {
            let Some(text) = texts
                .get(&index)
                .filter(|_| (from.0..=to.0).contains(&index) && self.is_in_view(&page))
            else {
                continue;
            };
            if let Some(drawn) = self.drawn(&page, text) {
                for area in text.areas(&self.selected_on(index, text.len())) {
                    snapshot.append_color(&color, &drawn.in_grid(area));
                }
            }
        }
    }
}

/// `point` as a widget's coordinates are given.
fn graphene_point((x, y): (f64, f64)) -> graphene::Point {
    #[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
    graphene::Point::new(x as f32, y as f32)
}

impl DetailsPane {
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
                // A page without text leaves the click to the pane's menu.
                if pane.contents().pdf_pages.has_text_at((x, y)) {
                    click.set_state(gtk::EventSequenceState::Claimed);
                    pane.show_text_menu((x, y));
                }
            }
        ));
        contents.pdf_pages.add_controller(click);
    }

    /// A key pressed with the document's pages shown: whether it copied
    /// their text or selected it all ([`DocumentPages::text_key`]).
    pub(in crate::window) fn document_text_key(&self, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        self.contents().pdf_pages.text_key(key, modifiers)
    }

    /// Selects all the document's text if its pages have the keyboard;
    /// whether they had.
    pub(in crate::window) fn select_focused_document(&self) -> bool {
        let contents = self.contents();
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
        let item = |label: &str, glyph: Icon, name: &str, keys: &'static str| {
            MenuItem::with_text_target(label, glyph, WindowAction::PreviewText, name).with_shortcut(keys)
        };
        let mut copy = item(&ox_core::i18n::gettext("Copy"), Icon::Copy, COPY, "Ctrl+C");
        if !contents.pdf_pages.has_selection() {
            copy.availability = ItemAvailability::Disabled;
        }
        let select_all = item(
            &ox_core::i18n::gettext("Select all"),
            Icon::SelectAll24,
            SELECT_ALL,
            "Ctrl+A",
        );
        let menu = MenuPopover::kept_by(self, "document-text-menu");
        menu.set_entries(vec![copy.into(), select_all.into()]);
        #[expect(clippy::cast_possible_truncation, reason = "a pointer position fits in i32")]
        menu.set_pointing_to(Some(&gdk::Rectangle::new(at.x() as i32, at.y() as i32, 1, 1)));
        menu.popup();
    }

    /// Runs the text menu's choice `name`, as `win.preview-text` asks.
    pub(in crate::window) fn run_text_choice(&self, name: &str) {
        let pages = &self.contents().pdf_pages;
        match name {
            COPY => pages.copy(),
            SELECT_ALL => pages.select_all(),
            _ => {}
        }
    }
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
        let pages = &self.contents().pdf_pages;
        let texts = pages.imp().texts.borrow();
        pages
            .pages()
            .enumerate()
            .filter_map(|(index, page)| Some((index, texts.get(&index)?, page)))
            .filter_map(|(index, text, page)| Some((index, text, pages.drawn(&page, text)?)))
            .flat_map(|(index, text, drawn)| {
                let chosen = pages.selected_on(index, text.len());
                text.areas(&chosen)
                    .into_iter()
                    .map(move |area| drawn.in_grid(area))
            })
            .collect()
    }

    /// How many pages of the document were read for their text, for tests.
    pub(in crate::window) fn document_pages_read(&self) -> usize {
        self.contents().pdf_pages.imp().texts.borrow().len()
    }
}
