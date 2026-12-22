// SPDX-License-Identifier: AGPL-3.0-only
//! The details pane's zoom (VIEW-078), [`crate::window::preview_zoom`]'s
//! [`Zoom`] over its previews: the Preview pane's text, pages and picture
//! and the Details pane's full preview, in the contents' stack wherever it
//! is (`contents.rs`), and the Details pane's own picture of an image
//! (`media.rs`). Quick preview's pane is one of these, and zooms alike.
//!
//! A text's letters grow through a tag over its whole text; a picture is
//! drawn larger and panned, then decoded again for its new size once the
//! zoom rests; a document's pages are laid out wider than the pane, which
//! scrolls across them too, and are drawn again for their new width as the
//! pane draws them for a wider pane. Each file starts unzoomed.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::content::{MediaPreview, PaneContent};
use super::preview_page::PreviewPage;
use super::DetailsPane;
use crate::window::preview_zoom::{self, Target, Zoom};

/// How long a scroll of the pages rests before the pages around the view
/// are drawn: steps that follow each other quickly draw nothing between
/// them (owner, 2026-12-21).
const READ_PAUSE: std::time::Duration = std::time::Duration::from_millis(90);

/// The widest a zoomed document's page is drawn, in device pixels: four
/// pages of a batch stay near the pane's pixel budget. A page shown wider
/// is scaled up from it.
const MOST_PAGE_PIXELS: i32 = 2560;

/// How wide a page is to its height until the document's first is read:
/// US Letter's, a little wider than A4's.
const USUAL_ASPECT: f64 = 8.5 / 11.0;

/// The longest side a zoomed picture is decoded at, in device pixels; the
/// limits for pictures shown hold too.
const MOST_PICTURE_PIXELS: i32 = 8192;

/// Where a zoom of the pages keeps the point under the pointer, along one
/// axis: its place as a share of the pages' length then, where it was in
/// the pane, and that length, so the place is set once they are laid out
/// at the new one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PagesAnchor {
    share: f64,
    at: f64,
    length: f64,
}

/// The pages of the document shown drawn sharp at a zoom, and the batch
/// a read was last asked for, so a scroll that rests on them reads none
/// again.
#[derive(Debug, Default)]
pub(in crate::window) struct ZoomedPages {
    /// The document and the zoom they were drawn at.
    key: Option<(String, u64)>,
    /// The width they were drawn at, in pixels.
    width: i32,
    /// Their indices, from 0.
    sharp: BTreeSet<usize>,
    /// The pages asked for from the first of a batch, from and up to,
    /// while the read asked for, by its generation, runs.
    asked: Option<(usize, usize, u64)>,
}

impl ZoomedPages {
    /// Starts over unless `key` is the document and zoom noted.
    fn follow(&mut self, key: Option<(String, u64)>) {
        if self.key != key {
            *self = Self {
                key,
                ..Self::default()
            };
        }
    }

    /// Whether the page `index` is drawn sharp or asked for, at `key`.
    fn holds(&self, key: Option<&(String, u64)>, index: usize) -> bool {
        self.key.as_ref() == key
            && (self.sharp.contains(&index)
                || self
                    .asked
                    .is_some_and(|(from, to, _)| (from..to).contains(&index)))
    }
}

/// The anchors along the pages' width and height.
pub(super) type PagesAnchors = Cell<(Option<PagesAnchor>, Option<PagesAnchor>)>;

impl DetailsPane {
    /// Has the zoom read the gestures over the previews, show its level
    /// over them, and draw them again once it rests.
    pub(super) fn install_zoom(&self) {
        let imp = self.imp();
        let zoom = &imp.zoom;
        zoom.set_focus_targets(true);
        let contents = self.contents();
        zoom.attach(&contents.stack);
        zoom.attach(&*imp.preview_area);
        zoom.add_badge(&contents.badge_room);
        zoom.add_badge(&imp.preview_room);
        let pane = self.downgrade();
        zoom.connect_settled(move |_| {
            if let Some(pane) = pane.upgrade() {
                pane.read_page_again_if_wider();
                pane.read_picture_again();
            }
        });
        // The pages are as wide as the zoom says of the pane's width, which
        // the window can change.
        let across = contents.pdf_scroller.hadjustment();
        let pane = self.downgrade();
        let handler = across.connect_page_size_notify(move |_| {
            if let Some(pane) = pane.upgrade() {
                gtk::glib::idle_add_local_once(glib_clone_weak(&pane, |pane| {
                    if pane.zooms_pages() {
                        pane.size_zoomed_pages(pane.imp().zoom.level());
                    }
                }));
            }
        });
        imp.contents_handlers.borrow_mut().push((across, handler));
        // Fit page follows the room's height too (#43).
        let down = contents.pdf_scroller.vadjustment();
        let pane = self.downgrade();
        let handler = down.connect_page_size_notify(move |_| {
            if let Some(pane) = pane.upgrade() {
                gtk::glib::idle_add_local_once(glib_clone_weak(&pane, |pane| {
                    if pane.imp().page_layout.get().1 && pane.zooms_pages() {
                        pane.size_zoomed_pages(pane.imp().zoom.level());
                    }
                }));
            }
        });
        imp.contents_handlers.borrow_mut().push((down, handler));
        let pane = self.downgrade();
        let across = contents.pdf_scroller.hadjustment();
        let handler = across.connect_changed(move |across| {
            if let Some(pane) = pane.upgrade() {
                pane.keep_pages_anchored(across, true);
            }
        });
        imp.contents_handlers.borrow_mut().push((across, handler));
        // Zoomed pages scrolled to past those drawn sharp are drawn too,
        // once the scroll rests.
        let pane = self.downgrade();
        let down = contents.pdf_scroller.vadjustment();
        let handler = down.connect_value_changed(move |_| {
            if let Some(pane) = pane.upgrade() {
                pane.draw_pages_in_view_later();
            }
        });
        imp.contents_handlers.borrow_mut().push((down, handler));
    }

    /// The document shown and the zoom, which pages drawn sharp hold for.
    fn pages_key(&self) -> Option<(String, u64)> {
        let uri = match self.imp().shown_page.borrow().as_ref()? {
            PreviewPage::Pdf(file) | PreviewPage::Document(file, _) => file.uri.clone(),
            _ => return None,
        };
        Some((uri, self.imp().zoom.level().to_bits()))
    }

    /// Notes that `count` pages from `from` (from 0) were drawn `width`
    /// pixels wide; pages drawn at another width before are not sharp.
    pub(super) fn note_pages_drawn(&self, from: usize, count: usize, width: i32) {
        let mut drawn = self.imp().pages_drawn.borrow_mut();
        drawn.follow(self.pages_key());
        if drawn.width != width {
            drawn.width = width;
            drawn.sharp.clear();
        }
        drawn.sharp.extend(from..from.saturating_add(count));
    }

    /// Notes that the read `generation` was asked for `count` pages from
    /// `from`, so no rest on them reads them again while it runs.
    pub(super) fn note_pages_asked(&self, from: u32, count: u32, generation: u64) {
        let mut drawn = self.imp().pages_drawn.borrow_mut();
        drawn.follow(self.pages_key());
        let from = usize::try_from(from).unwrap_or(usize::MAX);
        let to = from.saturating_add(usize::try_from(count).unwrap_or(0));
        drawn.asked = Some((from, to, generation));
    }

    /// Notes that the read `generation` ended, drawn, failed or stopped:
    /// its pages drawn are noted sharp, and the rest are tried again on
    /// the next rest on them.
    pub(super) fn pages_read_ended(&self, generation: u64) {
        let mut drawn = self.imp().pages_drawn.borrow_mut();
        if drawn.asked.is_some_and(|(_, _, asked)| asked == generation) {
            drawn.asked = None;
        }
    }

    /// Once a scroll of the pages rests, draws the pages around the view
    /// still to be drawn, or for zoomed pages those not drawn for the zoom
    /// ([`DetailsPane::reading_window`]): after [`READ_PAUSE`], or zoomed
    /// after the zoom's own rest.
    fn draw_pages_in_view_later(&self) {
        let imp = self.imp();
        if imp.shown_page.borrow().is_none() {
            return;
        }
        self.place_ring_tile();
        self.note_missing_page();
        if let Some(timer) = imp.pages_scroll_timer.take() {
            timer.remove();
        }
        let zoomed = self.zooms_pages() && imp.zoom.level() > 1.0;
        let pane = self.downgrade();
        let rest = if zoomed { preview_zoom::SETTLE } else { READ_PAUSE };
        let timer = gtk::glib::timeout_add_local_once(rest, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            pane.imp().pages_scroll_timer.replace(None);
            pane.draw_pages_in_view();
        });
        imp.pages_scroll_timer.replace(Some(timer));
    }

    /// Draws the pages from the one in view again, unless those around it
    /// are drawn (zoomed: those in view were drawn for the zoom) or the
    /// pages are being read for a wider pane or the pane's edge is held;
    /// the ring goes over the
    /// topmost page in view still to be drawn, and the text of the
    /// selection in view is read.
    pub(super) fn draw_pages_in_view(&self) {
        let imp = self.imp();
        self.contents().pdf_pages.read_selected_in_view();
        self.note_missing_page();
        // While the pane's edge is held, the pages are drawn once it is
        // let go, for the width it then has.
        if imp.page_timer.borrow().is_some() || imp.width_drag.get().is_some() {
            return;
        }
        let Some(page) = imp.shown_page.borrow().clone() else {
            return;
        };
        let drawn = if self.zooms_pages() && imp.zoom.level() > 1.0 {
            let key = self.pages_key();
            let drawn = imp.pages_drawn.borrow();
            self.pages_in_view(0.0)
                .all(|index| drawn.holds(key.as_ref(), index) || self.page_given_up(index))
        } else {
            self.reading_window_drawn()
        };
        if !drawn {
            self.draw_pages_again(&page);
        }
    }

    /// Forgets that the page `index` was drawn sharp: its picture went.
    pub(super) fn forget_page_drawn(&self, index: usize) {
        self.imp().pages_drawn.borrow_mut().sharp.remove(&index);
    }

    /// The zoom of the pane's previews.
    pub(in crate::window) fn zoom(&self) -> &Zoom {
        &self.imp().zoom
    }

    /// Turns zooming on or off, as Settings says.
    pub(in crate::window) fn set_zoom_enabled(&self, on: bool) {
        self.imp().zoom.set_enabled(on);
    }

    /// Starts `content`'s file unzoomed, unless it is the one shown.
    pub(super) fn follow_zoom_subject(&self, content: &PaneContent) {
        let subject = zoom_subject(&content.page, content.media.as_ref());
        self.imp().zoom.set_subject(subject.as_deref());
    }

    /// Zooms the text shown, with its tag.
    pub(super) fn zoom_text(&self) {
        let contents = self.contents();
        self.imp().zoom.show(
            Target::text(&contents.text, &contents.zoom_tag),
            preview_zoom::TEXT,
        );
    }

    /// Zooms `picture`, drawn through a [`preview_zoom::ZoomPaintable`].
    pub(super) fn zoom_picture(&self, picture: &gtk::Picture) {
        self.imp()
            .zoom
            .show(Target::picture(picture), preview_zoom::PICTURES);
    }

    /// Zooms the document's pages shown.
    pub(super) fn zoom_pages(&self) {
        let pane = self.downgrade();
        let apply = move |level: f64, at: Option<(f64, f64)>, zoomed: bool| {
            if let Some(pane) = pane.upgrade() {
                pane.lay_out_zoomed_pages(level, at, zoomed);
            }
        };
        let scroller = self
            .contents()
            .pdf_scroller
            .upcast_ref::<gtk::Widget>()
            .downgrade();
        self.imp().zoom.show(
            Target::Custom {
                widget: scroller,
                apply: Rc::new(apply),
            },
            preview_zoom::PAGES,
        );
    }

    /// Zooms nothing in `widget` any longer: what it showed is gone.
    pub(super) fn stop_zooming_in(&self, widget: &impl IsA<gtk::Widget>) {
        let zoom = &self.imp().zoom;
        if zoom.zooms_within(widget.as_ref()) {
            zoom.clear_target();
        }
    }

    /// Whether the pages are what is zoomed.
    pub(super) fn zooms_pages(&self) -> bool {
        self.imp()
            .zoom
            .zooms_within(self.contents().pdf_scroller.upcast_ref())
    }

    /// Lays the pages out `level` times the pane's width, keeping the point
    /// at `at` in the pages' scroller (the pointer's, else the middle) in
    /// place; `zoomed` without one, by a button, a key or the menu, the
    /// first page in view at the top instead (#79).
    fn lay_out_zoomed_pages(&self, level: f64, at: Option<(f64, f64)>, zoomed: bool) {
        let contents = self.contents();
        let across = contents.pdf_scroller.hadjustment();
        let down = contents.pdf_scroller.vadjustment();
        let from_top = zoomed && at.is_none();
        if from_top {
            self.keep_page_in_view();
        }
        let (x, y) = at.unwrap_or((across.page_size() / 2.0, down.page_size() / 2.0));
        let anchor = |scrolling: &gtk::Adjustment, at: f64| {
            (scrolling.upper() > 0.0).then(|| PagesAnchor {
                share: (scrolling.value() + at) / scrolling.upper(),
                at,
                length: scrolling.upper(),
            })
        };
        let down = if from_top { None } else { anchor(&down, y) };
        self.imp().zoom_pages_anchor.set((anchor(&across, x), down));
        self.size_zoomed_pages(level);
    }

    /// Makes the pages `level` times as wide as their fitted width,
    /// scrolling across them when wider than the pane's room: the room's
    /// width, or with Quick preview's Fit page the width at which the page
    /// (or two side by side) is as tall as the room, centred (#43), as are
    /// pages zoomed smaller than fitted (#79).
    pub(super) fn size_zoomed_pages(&self, level: f64) {
        let contents = self.contents();
        let margin = self.imp().page_room.get().side;
        let room = (contents.pdf_scroller.width() - 2 * margin).max(1);
        let fitted = self.fitted_pages_width(room);
        let width = scaled(fitted, level).max(1);
        // Narrower than the room, the pages are centred by their margins.
        let side = margin + (room - width).max(0) / 2;
        if contents.pdf_pages.margin_start() != side {
            contents.pdf_pages.set_margin_start(side);
            contents.pdf_pages.set_margin_end(side);
        }
        let wider = width > room;
        let request = if wider { width } else { -1 };
        if contents.pdf_pages.width_request() != request {
            contents.pdf_pages.set_size_request(request, -1);
        }
        contents.pdf_scroller.set_hscrollbar_policy(if wider {
            gtk::PolicyType::Automatic
        } else {
            gtk::PolicyType::Never
        });
        // Laid out wider than they were drawn for, they are drawn again.
        self.read_page_again_soon();
    }

    /// The pages' width at the fitted zoom in a room `room` wide: all of
    /// it, or with Fit page the width at which the first page, or two side
    /// by side, is as tall as the room, if narrower.
    fn fitted_pages_width(&self, room: i32) -> i32 {
        let aspect = self.first_page_aspect();
        // One page has none beside it, whatever Two pages says.
        let two = self.imp().page_layout.get().0 && self.shown_pages().nth(1).is_some();
        aspect.map_or(room, |aspect| self.pages_width_of(room, aspect, two))
    }

    /// How wide the first page shown is to its height: as the document says,
    /// else as its picture.
    fn first_page_aspect(&self) -> Option<f64> {
        let page = self.shown_pages().next()?.paintable()?;
        let aspect = self.imp().first_page_aspect.get();
        aspect
            .or_else(|| Some(page.intrinsic_aspect_ratio()))
            .filter(|aspect| *aspect > 0.0)
    }

    /// The width of pages `aspect` times as wide as tall, `two` side by
    /// side, at the fitted zoom in a room `room` wide.
    fn pages_width_of(&self, room: i32, aspect: f64, two: bool) -> i32 {
        let around = self.imp().page_room.get();
        // As tall as the pages' scroller, which fills the stack.
        let height = self.contents().stack.height();
        if !self.imp().page_layout.get().1 || height <= 0 {
            return room;
        }
        let height = f64::from((height - around.top - around.bottom).max(1));
        let columns = if two { 2.0 } else { 1.0 };
        #[expect(clippy::cast_possible_truncation, reason = "a width on the screen")]
        let width = (height * aspect * columns + (columns - 1.0) * f64::from(around.gap)).round() as i32;
        width.clamp(1, room)
    }

    /// The width a document's page is laid out at unzoomed in a room `room`
    /// wide: the first page's shown, or before it is, as
    /// [`Self::unshown_page_room`] says.
    pub(super) fn fitted_page_room(&self, room: i32) -> i32 {
        let imp = self.imp();
        let Some(aspect) = self.first_page_aspect().filter(|_| !imp.page_outdated.get()) else {
            return self.unshown_page_room(room);
        };
        // The first, shown before the others are counted, has one beside it.
        let counted = !imp.first_page_alone.get() || imp.page_count.get().is_some();
        let alone = counted && self.shown_pages().nth(1).is_none();
        self.page_room_of(room, aspect, imp.page_layout.get().0 && !alone)
    }

    /// The width a page of a document not shown yet is taken to be laid out
    /// at, whatever is shown: of the usual shape ([`USUAL_ASPECT`]), with
    /// another beside it in Two pages.
    pub(super) fn unshown_page_room(&self, room: i32) -> i32 {
        self.page_room_of(room, USUAL_ASPECT, self.imp().page_layout.get().0)
    }

    /// The width of one page `aspect` times as wide as tall, one of `two`
    /// side by side or alone ([`Self::pages_width_of`]).
    fn page_room_of(&self, room: i32, aspect: f64, two: bool) -> i32 {
        let width = self.pages_width_of(room, aspect, two);
        if two {
            (width - self.imp().page_room.get().gap + 1) / 2
        } else {
            width
        }
        .max(1)
    }

    /// Scrolls the pages along `scrolling` (across them with `across`) so
    /// the point a zoom kept is where it was, once they are laid out at
    /// their new size; true when it did.
    pub(super) fn keep_pages_anchored(&self, scrolling: &gtk::Adjustment, across: bool) -> bool {
        let anchors = &self.imp().zoom_pages_anchor;
        let (mut along, mut down) = anchors.get();
        let slot = if across { &mut along } else { &mut down };
        let Some(anchor) = *slot else {
            return false;
        };
        if (scrolling.upper() - anchor.length).abs() < 0.5 {
            return false;
        }
        *slot = None;
        anchors.set((along, down));
        scrolling.set_value(anchor.share * scrolling.upper() - anchor.at);
        true
    }

    /// The zoom a page is read at: a picture's or a document's, which
    /// draws it larger.
    pub(super) fn page_zoom(&self, page: &PreviewPage) -> f64 {
        match page {
            PreviewPage::Picture(_) | PreviewPage::Pdf(_) | PreviewPage::Document(..) => {
                self.imp().zoom.level()
            }
            _ => 1.0,
        }
    }

    /// The zoom the Details pane's picture is decoded at: an image's.
    pub(super) fn picture_zoom(&self) -> f64 {
        let image = matches!(*self.imp().shown_media.borrow(), Some(MediaPreview::Image { .. }));
        if image {
            self.imp().zoom.level()
        } else {
            1.0
        }
    }

    /// The zoom's badge text while it shows, for tests.
    #[cfg(test)]
    pub(in crate::window) fn zoom_badge(&self) -> Option<String> {
        self.imp().zoom.badge_text()
    }

    /// The text's letters' scale, for tests.
    #[cfg(test)]
    pub(in crate::window) fn text_zoom(&self) -> f64 {
        self.contents().zoom_tag.scale()
    }

    /// The widgets that read the zoom gestures: the contents' stack, and
    /// the Details pane's picture area, for tests.
    #[cfg(test)]
    pub(in crate::window) fn zoom_surfaces(&self) -> (gtk::Widget, gtk::Widget) {
        (
            self.contents().stack.clone().upcast(),
            self.imp().preview_area.get().upcast(),
        )
    }

    /// The pages' scroller and the pages in it, for tests.
    #[cfg(test)]
    pub(in crate::window) fn pages_widgets(&self) -> (gtk::Widget, gtk::Widget) {
        let contents = self.contents();
        (
            contents.pdf_scroller.clone().upcast(),
            contents.pdf_pages.clone().upcast(),
        )
    }

    /// Counts the reads of pages started, for tests.
    #[cfg(test)]
    pub(in crate::window) fn pages_reads(&self) -> u64 {
        self.imp().page_generation.get()
    }

    /// How wide the pages are laid out, for tests.
    #[cfg(test)]
    pub(in crate::window) fn pages_width(&self) -> i32 {
        self.contents().pdf_pages.width()
    }
}

/// The file a pane's `page` and `media` show, whose zoom is kept while it
/// is shown.
fn zoom_subject(page: &PreviewPage, media: Option<&MediaPreview>) -> Option<String> {
    match page {
        PreviewPage::Text(file)
        | PreviewPage::RichText(file)
        | PreviewPage::Picture(file)
        | PreviewPage::Pdf(file)
        | PreviewPage::Document(file, _) => Some(file.uri.clone()),
        PreviewPage::OnlineOnly(online) => Some(online.uri.clone()),
        PreviewPage::Message(_) | PreviewPage::Media => match media? {
            MediaPreview::Image { path, .. } => Some(path.to_string_lossy().into_owned()),
            MediaPreview::Recording { uri, .. }
            | MediaPreview::Document { uri, .. }
            | MediaPreview::Folder { uri, .. } => Some(uri.clone()),
        },
    }
}

/// `pixels` times `level`, at most `most` unless `pixels` is more; never
/// fewer than `pixels`, so what is zoomed smaller than fitted keeps the
/// sharp picture it has.
pub(super) fn zoomed_pixels(pixels: i32, level: f64, most: i32) -> i32 {
    if level <= 1.0 {
        return pixels;
    }
    scaled(pixels, level).min(most.max(pixels))
}

/// The width in device pixels at `level` of a page `pixels` wide unzoomed in
/// a room of `room`: as wide as the room at least before the limit holds.
pub(super) fn zoomed_page_pixels(pixels: i32, room: i32, level: f64) -> i32 {
    zoomed_pixels(pixels, level, MOST_PAGE_PIXELS.max(room))
}

/// A picture's longest side in device pixels at `level`.
pub(super) fn zoomed_picture_pixels(pixels: i32, level: f64) -> i32 {
    zoomed_pixels(pixels, level, MOST_PICTURE_PIXELS)
}

/// `length` times `level`, rounded.
fn scaled(length: i32, level: f64) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "a length on the screen")]
    let scaled = (f64::from(length) * level).round() as i32;
    scaled
}

/// A callback that runs `run` with `pane` while it is still there.
fn glib_clone_weak(pane: &DetailsPane, run: impl Fn(&DetailsPane) + 'static) -> impl FnOnce() + 'static {
    let pane = pane.downgrade();
    move || {
        if let Some(pane) = pane.upgrade() {
            run(&pane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zoomed page or picture is drawn with more pixels, up to a limit
    /// that never makes it fewer than unzoomed.
    ///
    /// parity: VIEW-078
    #[test]
    fn zoomed_pages_and_pictures_are_drawn_larger_within_a_limit() {
        assert_eq!(zoomed_page_pixels(500, 500, 1.0), 500);
        assert_eq!(
            zoomed_page_pixels(500, 500, 0.25),
            500,
            "smaller, as sharp as fitted"
        );
        assert_eq!(zoomed_page_pixels(500, 500, 2.0), 1000);
        assert_eq!(
            zoomed_page_pixels(1000, 1000, 4.0),
            2560,
            "at most 2560 pixels wide"
        );
        assert_eq!(
            zoomed_page_pixels(3000, 3000, 2.0),
            3000,
            "never fewer than unzoomed"
        );
        assert_eq!(
            zoomed_page_pixels(1700, 3800, 4.0),
            3800,
            "a page narrower than its room, as wide as it"
        );
        assert_eq!(zoomed_picture_pixels(1000, 8.0), 8000);
        assert_eq!(zoomed_picture_pixels(2000, 8.0), 8192);
    }
}
