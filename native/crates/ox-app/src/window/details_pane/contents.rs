// SPDX-License-Identifier: AGPL-3.0-only
//! The Preview pane's file contents (VIEW-070), drawn in the pane's own
//! place as Windows 11 File Explorer's Preview pane draws them: the
//! beginning of a text file as read-only, selectable text in a fixed-width
//! font that wraps, a PDF's pages one under the other, a picture as large
//! as the pane allows and never stretched, or a message in the middle of
//! the pane. What it shows is [`super::preview_page`]'s choice.
//!
//! Nothing is read on the main thread. A selection after a pause is read
//! at once; one that follows another within 90 ms waits that long
//! before anything is read, so arrowing through a folder reads only the
//! file it stops on ([`wait_before_reading`]); it cancels the read of the
//! one before, and anything that arrives for an earlier selection is dropped.
//! The page before stays until the new one is read, for at most
//! [`crate::window::preview_loading::HOLD`] since it first went out of date, however
//! often the selection changed since; then the new file's loading view
//! takes its place ([`crate::window::preview_loading`], #77): its thumbnail where its
//! page will be, or its icon, a ring and words. A file with no preview
//! says the usual message, in the loading view's place once it showed.
//! A text file is read up to [`TEXT_LIMIT`]; a picture is decoded within
//! the app's limits for pictures ([`picture_guard`]); a PDF's pages are
//! drawn by `pdftoppm` in the thumbnailers' sandbox and limits a few at a
//! time: once `pdfinfo` gave their count, every page up to
//! [`PDF_SHAPE_LIMIT`] is laid out, and those in view and a screen
//! ahead and behind are drawn ([`DetailsPane::reading_window`]), again
//! after each scroll. A page drawn once keeps its picture while the document
//! is shown; past [`DetailsPane::pixel_budget`], those farthest outside that
//! window keep a small one ([`small_picture`]). Without a count, the first
//! [`PDF_PAGE_LIMIT`] within the budget. An office
//! document is converted to PDF by `LibreOffice` in the same sandbox
//! ([`documents`]), whose PDF is kept, so it is drawn as a PDF. The first
//! page of a PDF or a document stays in memory for a while
//! ([`super::kept_pages`]), so showing it again shows it in the same step,
//! the pages after it drawn on from there. A document's pages are as wide
//! as the pane and as tall as their shape needs at that width, so they
//! follow the pane's edge as it moves, drawn from the pictures they have
//! and kept where they were scrolled to; a pane wider by
//! [`worth_reading_again`] has them drawn again, in place, from the page in
//! view on, then the pages above it, nearest first, once its edge is let go
//! or its width has rested for [`REDRAW_DELAY`], as a picture is read again
//! then. A page that cannot be drawn again keeps its picture. Their text
//! can be selected and copied ([`super::document_text`]).
//! Without `LibreOffice` the pane says "No preview available." under the
//! document's icon. With network previews off, a file on a network file
//! system is not read.
//!
//! The Details pane shows the same contents in its preview's room, above
//! the name and the Details rows, while Settings' "Show a full preview in
//! the Details pane" is on: the contents' widgets move there
//! ([`DetailsPane::place_contents`]), as tall as the divider under the
//! preview says, and the same reading, keeping and dimming of the page
//! before hold. A file with nothing to show gives way to the item's art
//! there, not to "No preview available.".

use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene};

use crate::icons::{Art, ArtImage};
use crate::picture_guard::{self, Decoded, Limits, Refusal};
use crate::thumbnails::documents;
use crate::thumbnails::{pixbuf_of, texture_to_fit, PDF_PAGE_ASPECT_LIMIT, PDF_SHAPE_LIMIT};
use crate::window::preview_loading::{LoadingView, NextHold, Placement, Subject};

use super::super::quick_preview::{readable_path, wait_before_reading, Unread};
use super::document_text::{Converted, DocumentPages, Source};
use super::kept_pages::{forget_kept, forget_later, keep_pages, kept_pages, still_used};
use super::preview_page::{decode_text, shown_text, PreviewFile, PreviewPage, NO_PREVIEW, TEXT_LIMIT};
use super::rich_text::{is_rtf, rtf_text};
use super::{zooming, DetailsPane};
use crate::window::preview_zoom::{is_wide, ZoomPaintable};

/// A page kept at the top as the pages are laid out anew: its index and
/// the share of it above the top, the frame clock and its layout handler.
pub(super) type KeptPage = ((usize, f64), gdk::FrameClock, glib::SignalHandlerId);

/// The most pages of a PDF drawn when `pdfinfo` cannot say how many it
/// has.
const PDF_PAGE_LIMIT: u32 = 30;

/// The most pixels of PDF pages kept sharp in a small view, and drawn
/// without a count: 24 megapixels, three bytes each, about 72 MB.
const PDF_PIXEL_BUDGET: u64 = 24 * 1024 * 1024;

/// The most pixels of PDF pages kept sharp, in views' own pixels
/// ([`DetailsPane::pixel_budget`]): 20 views hold 30 pages two side by side,
/// as wide as the view, on any screen up to 16:9.
const PDF_VIEWS_KEPT: u64 = 20;

/// The most pixels of the small pictures of all of a document's pages
/// together, 64 MB, and the longest side of one: those of a document of
/// more than 163 pages are smaller.
const SMALL_PIXELS: u64 = 16 * 1024 * 1024;
const SMALL_EDGE: u64 = 320;

/// How long the pane's width rests before a page shown is drawn again
/// for a wider pane: resizing the window draws it once, not at each step.
const REDRAW_DELAY: Duration = Duration::from_millis(300);

/// How many pixels wider at least the pane must be than a page shown was
/// read for before it is read again ([`worth_reading_again`]).
const REDRAW_STEP: i32 = 32;

/// How many PDF pages each run of `pdftoppm` draws: the first show soon,
/// and a long document goes on in the background.
pub(super) const PDF_BATCH: u32 = 4;

/// The size of the icon above "No preview available." for a document
/// nothing converts, in pixels.
const MESSAGE_ICON_SIZE: i32 = 96;

/// The room around the contents, in pixels.
pub(super) const MARGIN: i32 = 12;

/// The room between a text preview's edges and its text, in pixels, as
/// Windows 11's text preview leaves it.
const TEXT_PADDING: i32 = 6;

/// Quick preview's text sits this much further in than its pages, and its
/// lines this much further apart, in pixels.
const TEXT_INSET: i32 = 4;
const TEXT_LEADING: i32 = 3;

/// The room kept around a text or a document's pages inside what scrolls,
/// so they run to the edges of the view: the panes', or Quick preview's,
/// which is wider and leaves room for Fill window's floating bars (#43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) struct PageRoom {
    pub(in crate::window) top: i32,
    pub(in crate::window) bottom: i32,
    /// Left and right of the pages.
    pub(in crate::window) side: i32,
    /// Between two pages.
    pub(in crate::window) gap: i32,
    /// How much of the view's top a bar covers, under which no page's top
    /// goes.
    pub(in crate::window) covered: i32,
}

impl Default for PageRoom {
    fn default() -> Self {
        Self {
            top: MARGIN,
            bottom: MARGIN,
            side: MARGIN,
            gap: MARGIN,
            covered: 0,
        }
    }
}

/// The pages of the Preview pane's stack.
const MESSAGE: &str = "message";
const TEXT: &str = "text";
const PICTURE: &str = "picture";
const PDF: &str = "pdf";
/// A file kept online only ([`super::online_only_page`]).
const ONLINE: &str = "online-only";
/// The next file's thumbnail or icon while it loads (#77).
const LOADING: &str = "loading";
/// The pages of [`DetailsPane`]'s own stack.
const DETAILS: &str = "details";
const PREVIEW: &str = "preview";
/// [`PREVIEW`], for the Expand button over it (`enlarge.rs`).
pub(super) const PREVIEW_PAGE: &str = PREVIEW;

/// The widgets of the Preview pane's contents.
#[derive(Debug)]
pub(super) struct Contents {
    pub(super) stack: gtk::Stack,
    /// The Preview pane's page [`PREVIEW`], which holds [`Self::stack`]
    /// unless the Details pane shows it.
    holder: gtk::Box,
    /// Lays the zoom's level over the Preview pane's page
    /// ([`super::zooming`]).
    pub(super) badge_room: gtk::Overlay,
    message: gtk::Label,
    /// Holds the document's icon above [`Self::message`] when nothing
    /// converts it, made for each message so that no hidden icon stays in
    /// the pane.
    message_icon_room: gtk::Box,
    pub(super) text: gtk::TextView,
    text_scroller: gtk::ScrolledWindow,
    /// Laid over all of [`Self::text`]'s text: its scale is the zoom's
    /// ([`super::zooming`]).
    pub(super) zoom_tag: gtk::TextTag,
    /// Laid over all of [`Self::text`]'s text: a long line wraps between
    /// characters without the hyphen Pango would put where it breaks a
    /// word, so a log's or a CSV file's text reads as it is (VIEW-070).
    no_hyphens: gtk::TextTag,
    /// Holds the picture shown, made for each picture so that no empty
    /// picture stays in the pane.
    picture_room: gtk::ScrolledWindow,
    /// The pages, one under the other, or two side by side (#43).
    pub(super) pdf_pages: DocumentPages,
    pub(super) pdf_scroller: gtk::ScrolledWindow,
    /// What shows while the next file loads.
    pub(super) loading: LoadingView,
}

impl Contents {
    /// A document's pages, one under the other or two side by side, and
    /// the scroller they are in.
    fn document_pages() -> (DocumentPages, gtk::ScrolledWindow) {
        let pdf_pages: DocumentPages = glib::Object::builder()
            .property("row-spacing", MARGIN)
            .property("column-spacing", MARGIN)
            .property("column-homogeneous", true)
            .property("margin-start", MARGIN)
            .property("margin-end", MARGIN)
            .property("margin-top", MARGIN)
            .property("margin-bottom", MARGIN)
            .property("css-classes", ["preview-pages"].as_slice())
            .build();
        // The pages are given their natural height for the width they
        // have, which is the height their shape needs at it: they follow
        // the pane's width as it changes, rather than keep a height fixed
        // when they were drawn.
        let pdf_view = gtk::Viewport::builder()
            .vscroll_policy(gtk::ScrollablePolicy::Natural)
            .child(&pdf_pages)
            // The scroller takes the keyboard to zoom the pages; it is
            // not scrolled back to their top.
            .scroll_to_focus(false)
            .build();
        let pdf_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&pdf_view)
            .vexpand(true)
            .build();
        (pdf_pages, pdf_scroller)
    }

    /// The contents' widgets, as a page of `pages` named [`PREVIEW`].
    fn new(pages: &gtk::Stack) -> Self {
        let stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .transition_type(gtk::StackTransitionType::None)
            .css_classes(["preview-contents"])
            .build();
        let message = gtk::Label::builder()
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .justify(gtk::Justification::Center)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .max_width_chars(28)
            .css_classes(["preview-message"])
            .build();
        let message_icon_room = gtk::Box::builder().halign(gtk::Align::Center).build();
        let message_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(MARGIN)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        message_box.append(&message_icon_room);
        message_box.append(&message);
        stack.add_named(&message_box, Some(MESSAGE));

        let no_hyphens = gtk::TextTag::builder().insert_hyphens(false).build();
        let zoom_tag = gtk::TextTag::builder().scale(1.0).build();
        let buffer = gtk::TextBuffer::new(None);
        buffer.tag_table().add(&no_hyphens);
        buffer.tag_table().add(&zoom_tag);
        let text = gtk::TextView::builder()
            .buffer(&buffer)
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .left_margin(TEXT_PADDING)
            .right_margin(TEXT_PADDING)
            .top_margin(TEXT_PADDING)
            .bottom_margin(TEXT_PADDING)
            .css_classes(["preview-text"])
            .build();
        // The text box stands off the pane's edges as a document's pages
        // do, rather than starting at its top-left corner.
        let text_scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&text)
            .vexpand(true)
            .margin_start(MARGIN)
            .margin_end(MARGIN)
            .margin_top(MARGIN)
            .margin_bottom(MARGIN)
            .build();
        stack.add_named(&text_scroller, Some(TEXT));

        // In a scroller that never scrolls, so the picture's own size
        // never widens the pane: it takes the room the pane has.
        let picture_room = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::External)
            .hexpand(true)
            .vexpand(true)
            .build();
        stack.add_named(&picture_room, Some(PICTURE));

        let (pdf_pages, pdf_scroller) = Self::document_pages();
        stack.add_named(&pdf_scroller, Some(PDF));
        let loading = LoadingView::default();
        loading.set_busy_target(&stack);
        stack.add_named(&loading, Some(LOADING));

        let label = ox_core::i18n::gettext("Preview");
        // The pages' scroller takes the keyboard while previews zoom.
        // The pages' scroller is named, not the pages in it: a screen
        // reader would say it twice.
        for widget in [text.upcast_ref::<gtk::Widget>(), pdf_scroller.upcast_ref()] {
            widget.update_property(&[gtk::accessible::Property::Label(&label)]);
        }
        stack.set_vexpand(true);
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.append(&stack);
        let badge_room = gtk::Overlay::builder().child(&holder).build();
        pages.add_named(&badge_room, Some(PREVIEW));
        Self {
            stack,
            holder,
            badge_room,
            message,
            message_icon_room,
            text,
            text_scroller,
            zoom_tag,
            no_hyphens,
            picture_room,
            pdf_pages,
            pdf_scroller,
            loading,
        }
    }

    /// Shows `words`, translated, in the middle of the pane.
    fn show_message(&self, words: &str) {
        self.remove_message_icon();
        self.message.set_text(&ox_core::i18n::gettext(words));
        self.stack.set_visible_child_name(MESSAGE);
    }

    /// Shows `words`, translated, under `art`, the item's icon, in the
    /// middle of the pane.
    fn show_message_with_icon(&self, words: &str, art: Art) {
        self.show_message(words);
        let icon = ArtImage::new(art, MESSAGE_ICON_SIZE);
        icon.add_css_class("preview-message-icon");
        self.message_icon_room.append(&icon);
    }

    /// Removes the icon above the message, if there is one.
    fn remove_message_icon(&self) {
        while let Some(icon) = self.message_icon_room.first_child() {
            self.message_icon_room.remove(&icon);
        }
    }

    /// Empties every page, so nothing of the item before shows.
    fn clear(&self) {
        self.message.set_text("");
        self.remove_message_icon();
        self.stack.set_visible_child_name(MESSAGE);
        self.text.buffer().set_text("");
        self.picture_room.set_child(gtk::Widget::NONE);
        self.pdf_pages.forget_text();
        while let Some(page) = self.pdf_pages.first_child() {
            self.pdf_pages.remove(&page);
        }
    }
}

impl DetailsPane {
    /// Builds the Preview pane's contents beside the Details column.
    pub(super) fn build_contents(&self) {
        let imp = self.imp();
        let contents = Contents::new(&imp.pages);
        let mut handlers = Vec::new();
        // A wider pane (the window resized, or Quick Preview's card) has a
        // document's pages or a picture drawn again larger, once its width
        // rests.
        for scroller in [&contents.pdf_scroller, &contents.picture_room] {
            let width = scroller.hadjustment();
            let handler = width.connect_page_size_notify(glib::clone!(
                #[weak(rename_to = pane)]
                self,
                move |_| pane.read_page_again_soon()
            ));
            handlers.push((width, handler));
        }
        // The pages stay where they were scrolled to, as a share of their
        // height, as a new width makes them taller or shorter.
        let scrolling = contents.pdf_scroller.vadjustment();
        let scrolled = scrolling.connect_value_changed(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |scrolling| {
                // Only the pages in view are painted: others come into it.
                pane.contents().pdf_pages.queue_draw();
                pane.note_pages_scrolled(scrolling);
            }
        ));
        let laid_out = scrolling.connect_changed(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |scrolling| {
                pane.contents().pdf_pages.queue_draw();
                pane.keep_pages_scrolled(scrolling);
            }
        ));
        handlers.extend([(scrolling.clone(), scrolled), (scrolling, laid_out)]);
        imp.contents_handlers.replace(handlers);
        contents.loading.connect_shown(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move || pane.show_loading()
        ));
        contents.loading.connect_gave_up(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move || pane.give_up_loading()
        ));
        imp.contents.set(contents).expect("the contents are built once");
        self.install_zoom();
        self.install_document_text();
    }

    /// Lets go of the contents' scrolling, as the pane goes.
    pub(super) fn stop_contents(&self) {
        for (adjustment, handler) in self.imp().contents_handlers.take() {
            adjustment.disconnect(handler);
        }
        self.keep_no_page();
    }

    /// Notes where the user scrolled the pages to ([`Self::keep_pages_scrolled`]);
    /// a scrolling moved as the pages were laid out at a new height is
    /// not the user's.
    fn note_pages_scrolled(&self, scrolling: &gtk::Adjustment) {
        let imp = self.imp();
        let (_, upper, width) = imp.pages_scrolled.get();
        if (scrolling.upper() - upper).abs() < 0.5 {
            imp.pages_scrolled.set((scrolling.value(), upper, width));
        }
    }

    /// Keeps the pages where they were scrolled to, as a share of their
    /// height, once they are laid out at a new width; pages added under
    /// them move nothing.
    fn keep_pages_scrolled(&self, scrolling: &gtk::Adjustment) {
        let imp = self.imp();
        let width = self.contents().pdf_scroller.hadjustment().page_size();
        // Zoomed: where the zoom keeps the point under the pointer.
        if self.keep_pages_anchored(scrolling, false) {
            imp.pages_scrolled
                .set((scrolling.value(), scrolling.upper(), width));
            return;
        }
        let (value, upper, was) = imp.pages_scrolled.get();
        let now = scrolling.upper();
        if was > 0.0 && (width - was).abs() >= 0.5 && upper > 0.0 {
            let wanted = value / upper * now;
            imp.pages_scrolled.set((wanted, now, width));
            scrolling.set_value(wanted);
        } else {
            imp.pages_scrolled.set((scrolling.value(), now, width));
        }
    }

    pub(super) fn contents(&self) -> &Contents {
        self.imp().contents.get().expect("built in constructed")
    }

    /// Puts the contents where the pane shows them: in the Details pane's
    /// preview room while it shows a full preview, else in the Preview
    /// pane's own page. A page that serves both panes
    /// ([`Self::page_serves_both`]) shows in its new place at once; the
    /// widget of it that had the keyboard focus, which GTK hands to
    /// another as it is moved, is returned to take it back.
    #[must_use]
    pub(super) fn place_contents(&self) -> Option<gtk::Widget> {
        let imp = self.imp();
        let contents = self.contents();
        let in_details = imp.mode.get() == super::PaneMode::Details && self.shows_full_preview();
        let room: &gtk::Box = if in_details {
            &imp.contents_room
        } else {
            &contents.holder
        };
        if contents.stack.parent().as_ref() == Some(room.upcast_ref()) {
            return None;
        }
        let stack = contents.stack.upcast_ref::<gtk::Widget>();
        let focused = self
            .root()
            .and_then(|root| root.focus())
            .filter(|focused| focused == stack || focused.is_ancestor(stack));
        if let Some(before) = contents.stack.parent().and_downcast::<gtk::Box>() {
            before.remove(&contents.stack);
        }
        room.append(&contents.stack);
        let shown = self.page_serves_both() && self.shows_a_page();
        if in_details {
            imp.pages.set_visible_child_name(DETAILS);
            self.show_contents_in_column(shown);
        } else {
            self.show_contents_in_column(false);
            if shown {
                imp.pages.set_visible_child_name(PREVIEW);
            }
        }
        focused.filter(|_| shown)
    }

    /// Whether the page shown is one both panes show alike, which moves
    /// from one to the other as it is: a full preview's page, read or
    /// being read, not one that had nothing to show.
    pub(super) fn page_serves_both(&self) -> bool {
        let imp = self.imp();
        let fits_both = self.shows_full_preview()
            && !imp.hides_media.get()
            && imp
                .shown_page
                .borrow()
                .as_ref()
                .is_some_and(PreviewPage::fills_details_preview);
        fits_both && (imp.page_outdated.get() || self.shows_a_page())
    }

    /// Whether the contents show a page of the item, not a message or
    /// nothing.
    fn shows_a_page(&self) -> bool {
        self.contents().stack.visible_child_name().as_deref() != Some(MESSAGE)
    }

    /// Whether the contents are in the Details pane's preview room.
    fn contents_in_column(&self) -> bool {
        let imp = self.imp();
        self.contents().stack.parent().as_ref() == Some(imp.contents_room.upcast_ref())
    }

    /// Shows the full preview in the Details pane's preview room in place
    /// of the art, or the art again.
    fn show_contents_in_column(&self, shown: bool) {
        let imp = self.imp();
        imp.contents_room.set_visible(shown);
        imp.preview_area.set_visible(!shown);
    }

    /// Whether the contents are on the screen: the Preview pane's page,
    /// or the Details pane's full preview; for tests.
    #[cfg(test)]
    fn contents_on_screen(&self) -> bool {
        let imp = self.imp();
        if self.contents_in_column() {
            imp.contents_room.is_visible()
        } else {
            imp.pages.visible_child_name().as_deref() == Some(PREVIEW)
        }
    }

    /// Whether the pane shows `page` with its contents: the Preview pane
    /// every page but a recording's, whose player the column holds; the
    /// Details pane those it shows in place of its art
    /// ([`PreviewPage::fills_details_preview`]).
    fn takes_page(&self, page: &PreviewPage) -> bool {
        if self.contents_in_column() {
            page.fills_details_preview()
        } else {
            *page != PreviewPage::Media
        }
    }

    /// Says the file has no preview: "No preview available." in the
    /// Preview pane, under the item's icon `art` for a document; the
    /// item's art in the Details pane, in place of its full preview (and
    /// of its loading view). A loading view says it in the ring's place.
    fn show_no_preview(&self, art: Option<Art>) {
        if self.contents_in_column() {
            self.clear_contents();
            return;
        }
        if self.loading_failed(false) {
            return;
        }
        match art {
            Some(art) => self.fresh_contents().show_message_with_icon(NO_PREVIEW, art),
            None => self.fresh_contents().show_message(NO_PREVIEW),
        }
    }

    /// Shows `page` in the Preview pane, or the Details column for `None`
    /// and for [`PreviewPage::Media`], whose player the column holds; in
    /// the Details pane with a full preview, in its preview room in place
    /// of the art ([`Self::takes_page`]). The same page as before stays as
    /// it is; another one cancels whatever is being read for the one
    /// before. Nothing is read while the pane is hidden; it is read as
    /// soon as the pane is shown again.
    pub(super) fn show_page(&self, page: Option<&PreviewPage>) {
        let imp = self.imp();
        imp.wanted_page.replace(page.cloned());
        let page = page.filter(|_| self.is_visible());
        let uses_contents = page.is_some_and(|page| self.takes_page(page));
        let in_column = self.contents_in_column();
        imp.pages.set_visible_child_name(if uses_contents && !in_column {
            PREVIEW
        } else {
            DETAILS
        });
        // The Details pane's art gives way to a full preview once there is
        // something of it to show ([`Self::fresh_contents`]); one shown
        // stays while the next is read.
        if in_column && !uses_contents {
            self.show_contents_in_column(false);
        }
        if imp.shown_page.borrow().as_ref() == page {
            return;
        }
        imp.shown_page.replace(page.cloned());
        if matches!(page, Some(PreviewPage::Pdf(_) | PreviewPage::Document(..))) {
            still_used();
        } else {
            forget_later();
        }
        self.stop_reading();
        let generation = imp.page_generation.get().wrapping_add(1);
        imp.page_generation.set(generation);
        let Some(page) = page.filter(|_| uses_contents) else {
            self.clear_contents();
            return;
        };
        if let PreviewPage::Message(words) = page {
            self.clear_contents();
            self.contents().show_message(words);
            return;
        }
        if let PreviewPage::OnlineOnly(online) = page {
            self.clear_contents();
            self.show_online_only(generation, online);
            return;
        }
        // The first pages kept show at once, the rest read on from them;
        // else the page before, if any, stays until this one is read
        // ([`Self::fresh_contents`]).
        let read_on = self.show_kept_pages(page);
        if read_on.is_none() {
            imp.page_outdated.set(true);
            // The same page read again larger keeps its picture, with no
            // loading view.
            let again = imp.page_read_again.replace(false);
            if !again && self.loading_started(page) {
                return;
            }
        }
        let cancellation = gio::Cancellable::new();
        imp.page_cancellation.replace(Some(cancellation.clone()));
        let pane = self.downgrade();
        let page = page.clone();
        let wait = wait_before_reading(&imp.last_page_change, self.is_mapped());
        // Tests hold the pages' reads as long as Quick preview's.
        #[cfg(test)]
        let wait = wait + crate::window::quick_preview::READ_LATER.get();
        let timer = glib::timeout_add_local_once(wait, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            pane.imp().page_timer.replace(None);
            pane.read_page(generation, &page, cancellation, read_on);
        });
        imp.page_timer.replace(Some(timer));
    }

    /// Shows the first pages kept of `page`, a PDF's or an office
    /// document's, at the width it would be read at now
    /// ([`super::kept_pages`]), in place of the page before; the page to
    /// draw on from if it did, one of them if it is laid out much wider. Not for zoomed pages, nor before the pane
    /// is laid out, when that width is not known.
    fn show_kept_pages(&self, page: &PreviewPage) -> Option<u32> {
        let (PreviewPage::Pdf(file) | PreviewPage::Document(file, _)) = page else {
            return None;
        };
        if !self.is_mapped() || self.page_zoom(page) > 1.0 {
            return None;
        }
        let width = self.unshown_page_width();
        let (pages, source) = kept_pages(file, width)?;
        // The page before goes as the first one shows.
        self.imp().page_outdated.set(true);
        self.note_pages_drawn(0, pages.len(), width);
        for (index, kept) in pages.iter().enumerate() {
            crate::crash_guard::guarded("the Preview pane", || self.show_pdf_page(index, kept));
        }
        self.contents().pdf_pages.set_source(source);
        self.imp().first_page_alone.set(pages.len() == 1);
        self.pages_shown();
        self.note_page_shapes();
        let width = self.fitted_page_width();
        let sharp = pages
            .iter()
            .take_while(|page| !worth_reading_again(width, page.width()));
        u32::try_from(sharp.count()).ok()?.checked_add(1)
    }

    /// Starts the loading view of `page`, the file asked for now, held
    /// while the page of the file before shows ([`crate::window::preview_loading::Hold`]).
    /// True when `page` is that file's own, still shown: nothing changes.
    fn loading_started(&self, page: &PreviewPage) -> bool {
        let imp = self.imp();
        let loading = &self.contents().loading;
        let displayed = imp.displayed_page.borrow().clone();
        // Its page, or "No preview available.", still shows: content.
        if displayed.as_ref() == Some(page) && !loading.shows_loading() {
            self.cancel_loading();
            imp.page_outdated.set(false);
            return true;
        }
        // A file changed on disk is read again with no loading view: its
        // page before stays until the new one is there.
        if displayed
            .as_ref()
            .is_some_and(|shown| shown.is_page_of_same_file(page))
            && !loading.shows_loading()
        {
            self.cancel_loading();
            return false;
        }
        let until = match imp.held_elsewhere.take() {
            NextHold::Until(held) => held,
            NextHold::Own => imp.loading_hold.until(displayed.is_some()),
        };
        loading.begin(self.loading_subject(page), until);
        if let Some((file, placement)) = self.thumbnail_place(page) {
            loading.look_up_thumbnail(&file.uri, file.modified, placement);
        }
        false
    }

    /// What the loading view shows of `page`'s file at first: the item's
    /// icon, which its thumbnail replaces ([`LoadingView::look_up_thumbnail`]).
    fn loading_subject(&self, page: &PreviewPage) -> Subject {
        let imp = self.imp();
        let art = match page {
            PreviewPage::Document(_, art) => *art,
            _ => imp.loading_art.get().unwrap_or(Art::Folder),
        };
        Subject { art, thumbnail: None }
    }

    /// The file of a document's or a picture's `page` and where its
    /// thumbnail is drawn while it loads.
    fn thumbnail_place<'page>(&self, page: &'page PreviewPage) -> Option<(&'page PreviewFile, Placement)> {
        let imp = self.imp();
        let (two_pages, fit_page) = imp.page_layout.get();
        match page {
            PreviewPage::Pdf(file) | PreviewPage::Document(file, _) => Some((
                file,
                Placement::Page {
                    room: imp.page_room.get(),
                    two_pages,
                    fit_page,
                },
            )),
            PreviewPage::Picture(file) => Some((
                file,
                Placement::Picture {
                    margin: MARGIN,
                    own: None,
                },
            )),
            _ => None,
        }
    }

    /// The loading view takes the place of the page before, or of
    /// nothing: in the Details pane, the preview's room at its full height.
    fn show_loading(&self) {
        let imp = self.imp();
        imp.loading_hold.end();
        imp.displayed_page.replace(None);
        let contents = self.contents();
        self.stop_zooming_in(&contents.stack);
        contents.clear();
        contents.stack.set_visible_child_name(LOADING);
        if self.contents_in_column() {
            self.show_contents_in_column(true);
        }
    }

    /// Gives up loading the page shown: its read stops and the view says
    /// it took too long. Stepping away and back reads it again.
    fn give_up_loading(&self) {
        let imp = self.imp();
        self.stop_reading();
        imp.page_generation.set(imp.page_generation.get().wrapping_add(1));
        if self.contents_in_column() {
            self.clear_contents();
        } else {
            self.loading_failed(true);
        }
    }

    /// Says the file loading has no preview in the loading view's place,
    /// `timed_out` or not, if the view shows: true then.
    fn loading_failed(&self, timed_out: bool) -> bool {
        let imp = self.imp();
        if !self.contents().loading.fail(timed_out) {
            return false;
        }
        imp.page_outdated.set(false);
        imp.displayed_page.replace(imp.shown_page.borrow().clone());
        true
    }

    /// How long the loading view of the next file waits for the content
    /// of the file before: as `held` says, whatever the pane shows, while
    /// Quick preview shows that content in its room.
    pub(in crate::window) fn hold_next_loading_until(&self, held: NextHold) {
        self.imp().held_elsewhere.set(held);
    }

    /// Stops the loading view, if a file loads: the content shows
    /// elsewhere. "No preview available." in its place stays: it is the
    /// file's content.
    pub(in crate::window) fn cancel_loading(&self) {
        let loading = &self.contents().loading;
        if !loading.keep_failure() && loading.is_loading() {
            loading.cancel();
        }
        self.imp().loading_hold.end();
    }

    /// Stops the loading of the page asked for and its read, so the page
    /// asked for again is read anew: the step away from a file still
    /// loading, also to the same file again.
    pub(in crate::window) fn stop_loading(&self) {
        if self.is_loading() {
            self.forget_page();
        }
        self.cancel_loading();
    }

    /// Whether the loading view has taken the page's place.
    pub(in crate::window) fn loading_shows(&self) -> bool {
        self.contents().loading.is_shown()
    }

    /// Tells `shown` each time the loading view takes the page's place.
    pub(in crate::window) fn connect_loading_shown(&self, shown: impl Fn() + 'static) {
        self.contents().loading.connect_shown(shown);
    }

    /// Tells `finished` once the page loading is there, or the loading
    /// view says it has none.
    pub(in crate::window) fn connect_loading_finished(&self, finished: impl Fn() + 'static) {
        self.contents().loading.connect_finished(finished);
    }

    /// Whether the contents show a page of a file, read, or the loading
    /// view's "No preview available.": what the next file's loading view
    /// waits for a moment before it takes its place.
    pub(in crate::window) fn shows_content(&self) -> bool {
        self.imp().displayed_page.borrow().is_some()
    }

    /// Whether the next file is loading: its loading view shows, or will.
    pub(in crate::window) fn is_loading(&self) -> bool {
        self.contents().loading.is_loading() && !self.contents().loading.has_failed()
    }

    /// The loading view, for tests.
    #[cfg(test)]
    pub(in crate::window) fn loading_view(&self) -> LoadingView {
        self.contents().loading.clone()
    }

    /// The contents, emptied first while they still show the page before,
    /// for the page now read to be shown in.
    fn fresh_contents(&self) -> &Contents {
        let imp = self.imp();
        if imp.page_outdated.get() {
            self.contents().loading.done();
            self.clear_contents();
            imp.displayed_page.replace(imp.shown_page.borrow().clone());
        }
        if self.contents_in_column() {
            self.show_contents_in_column(true);
        }
        self.contents()
    }

    /// Empties the contents, so nothing of the item before shows, and
    /// takes away the outdated mark; the Details pane shows its art again
    /// until there is something new to show.
    pub(super) fn clear_contents(&self) {
        let imp = self.imp();
        if self.contents_in_column() {
            self.show_contents_in_column(false);
        }
        imp.page_outdated.set(false);
        imp.page_read_again.set(false);
        imp.first_page_alone.set(false);
        imp.page_count.set(None);
        imp.first_page_aspect.set(None);
        imp.shape_failed.set(false);
        imp.failed_pages.replace((0, std::collections::BTreeMap::new()));
        if let Some((_, tile)) = imp.ring_tile.take() {
            tile.unparent();
        }
        if let Some(timer) = imp.ring_timer.take() {
            timer.remove();
        }
        imp.loading_hold.end();
        imp.displayed_page.replace(None);
        let contents = self.contents();
        contents.loading.cancel();
        self.stop_zooming_in(&contents.stack);
        contents.clear();
    }

    /// Whether the new page is still being read, and whether the loading
    /// view shows in its place, for tests.
    #[cfg(test)]
    pub(in crate::window) fn page_outdated(&self) -> (bool, bool) {
        (
            self.imp().page_outdated.get(),
            self.contents().stack.visible_child_name().as_deref() == Some(LOADING),
        )
    }

    /// Stops the wait and the read for the page shown. The page before
    /// still gives way to the loading view in time ([`Self::loading_started`]).
    pub(super) fn stop_reading(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.page_timer.take() {
            timer.remove();
        }
        if let Some(cancellation) = imp.page_cancellation.take() {
            cancellation.cancel();
        }
    }

    /// Stops the wait and the read for the page shown and drops what
    /// arrives for it, keeping the page it was asked for
    /// ([`super::imp::DetailsPane::wanted_page`]) to read again later.
    pub(super) fn forget_page(&self) {
        let imp = self.imp();
        self.stop_reading();
        imp.page_generation.set(imp.page_generation.get().wrapping_add(1));
        imp.shown_page.replace(None);
    }

    /// Whether `generation` is still the page shown.
    fn is_current(&self, generation: u64) -> bool {
        self.imp().page_generation.get() == generation
    }

    /// Reads `page`, the selection of `generation`, off the main thread
    /// and shows it if the selection is still the same. With `redraw`, a
    /// document's pages shown are drawn again from that page on
    /// ([`Self::draw_pages_again`]): a page that cannot be drawn again
    /// keeps the one shown.
    fn read_page(
        &self,
        generation: u64,
        page: &PreviewPage,
        cancellation: gio::Cancellable,
        redraw: Option<u32>,
    ) {
        let file = match page {
            PreviewPage::Text(file)
            | PreviewPage::RichText(file)
            | PreviewPage::Picture(file)
            | PreviewPage::Pdf(file)
            | PreviewPage::Document(file, _) => file,
            PreviewPage::Message(_) | PreviewPage::Media | PreviewPage::OnlineOnly(_) => return,
        };
        let local_only = file.local_only;
        let uri = file.uri.clone();
        let pane = self.downgrade();
        let scale = self.scale_factor().max(1);
        let (width, height) = self.page_room(page);
        let zoom = self.page_zoom(page);
        self.imp()
            .page_read_size
            .set(page_read_size(page, width, height, zoom));
        let page_width = self.zoomed_page_width(zoom);
        let picture_edge = zooming::zoomed_picture_pixels(width.max(height) * scale, zoom);
        let page = page.clone();
        let ended = pane.clone();
        self.imp().reading.set(Some(generation));
        let reading = async move {
            // An SMB picture streams through GIO, without a FUSE export.
            if let PreviewPage::Picture(ref file) = page {
                if !local_only && ox_core::location::is_smb_location(&uri) {
                    picture_page(pane, generation, file.clone(), picture_edge, cancellation).await;
                    return;
                }
            }
            // The file's path: its own, or for an SMB file the path of a
            // kernel mount or GVfs's FUSE export, which reading the mount
            // table and the export can take a while to find.
            // Read only if the file is still here: a cloud client may have
            // freed up its space since it was listed, or its row may say
            // nothing of it (DEV-016).
            let path = match readable_path(uri.clone(), false).await {
                Ok(path) => path,
                Err(unread) => {
                    if let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) {
                        match (unread, page) {
                            (Unread::OnlineOnly, page) => {
                                pane.show_online_only(generation, &online_only_page(uri, page));
                            }
                            (Unread::Refused, _) if redraw.is_some() => {}
                            (Unread::Refused, PreviewPage::Document(_, art)) => {
                                pane.show_no_preview(Some(art));
                            }
                            (Unread::Refused, _) => pane.show_no_preview(None),
                        }
                    }
                    return;
                }
            };
            match page {
                PreviewPage::Text(_) | PreviewPage::RichText(_) => {
                    let rich = matches!(page, PreviewPage::RichText(_));
                    text_page(pane, generation, (path, local_only), rich, cancellation).await;
                }
                PreviewPage::Picture(ref file) => {
                    picture_page(pane, generation, file.clone(), picture_edge, cancellation).await;
                }
                PreviewPage::Pdf(ref file) => {
                    let pages = Pages {
                        file: file.clone(),
                        local_only,
                        width: page_width,
                        document: None,
                        first: redraw.unwrap_or(1),
                        redraw: redraw.is_some(),
                        zoomed: zoom > 1.0,
                    };
                    pdf_pages(pane, generation, path, pages, cancellation).await;
                }
                PreviewPage::Document(ref file, art) => {
                    let pages = Pages {
                        file: file.clone(),
                        local_only,
                        width: page_width,
                        document: None,
                        first: redraw.unwrap_or(1),
                        redraw: redraw.is_some(),
                        zoomed: zoom > 1.0,
                    };
                    document_pages(pane, generation, path, pages, art, cancellation).await;
                }
                PreviewPage::Message(_) | PreviewPage::Media | PreviewPage::OnlineOnly(_) => {}
            }
        };
        glib::spawn_future_local(async move {
            reading.await;
            // Pages it could not draw are tried again on the next rest.
            if let Some(pane) = ended.upgrade() {
                if pane.imp().reading.get() == Some(generation) {
                    pane.imp().reading.set(None);
                }
                pane.pages_read_ended(generation);
                if pane.is_current(generation) {
                    pane.note_page_shapes();
                }
            }
        });
    }

    /// Reads the page shown again when the pane has grown wider than it
    /// was read for, so it is not drawn from a smaller picture; called
    /// once the pane's edge is let go, another window's width is taken,
    /// or the pane's width has rested ([`Self::read_page_again_soon`]).
    /// A document's pages are drawn again in place, at the page it was
    /// scrolled to, each keeping its picture, scaled to the pane, until
    /// its larger one is drawn; a page still to be read is read for the
    /// room there is then.
    pub(super) fn read_page_again_if_wider(&self) {
        let imp = self.imp();
        let Some(page) = imp.shown_page.borrow().clone() else {
            return;
        };
        if imp.page_timer.borrow().is_some() {
            return;
        }
        let (width, height) = self.page_room(&page);
        let room = page_read_size(&page, width, height, self.page_zoom(&page));
        if !worth_reading_again(room, imp.page_read_size.get()) {
            return;
        }
        // The contents show this page, unless it is still being read with
        // the page before kept.
        let shows_this_page = !imp.page_outdated.get();
        if matches!(page, PreviewPage::Pdf(_) | PreviewPage::Document(..)) {
            // A document that showed no pages is not tried again, and one
            // still read with the page before kept is drawn at the width
            // it was asked for.
            if shows_this_page && self.contents().stack.visible_child_name().as_deref() == Some(PDF) {
                self.draw_pages_again(&page);
            }
            return;
        }
        let wanted = imp.wanted_page.borrow().clone();
        self.forget_page();
        imp.page_read_again.set(true);
        self.show_page(wanted.as_ref());
        // The same page, read larger: it is not outdated while it is. The
        // page of the item before stays outdated.
        imp.page_read_again
            .set(shows_this_page && imp.page_outdated.get());
    }

    /// Draws the pages of `page`, the document shown, again for the
    /// pane's width now, over the ones shown ([`Self::show_pdf_page`]),
    /// from the batch of [`PDF_BATCH`] pages that holds the first page in
    /// view, so the pages read are the first drawn and within
    /// [`PDF_PIXEL_BUDGET`]; then the batches above it, nearest first,
    /// as the budget allows, so pages scrolled back up to are sharp too.
    /// A new width, document or pane starts again or stops it
    /// ([`Self::is_current`]).
    pub(super) fn draw_pages_again(&self, page: &PreviewPage) {
        let imp = self.imp();
        self.stop_reading();
        let generation = imp.page_generation.get().wrapping_add(1);
        imp.page_generation.set(generation);
        let cancellation = gio::Cancellable::new();
        imp.page_cancellation.replace(Some(cancellation.clone()));
        let in_view = u32::try_from(self.first_page_in_view()).unwrap_or(0);
        let first = in_view - in_view % PDF_BATCH + 1;
        self.note_pages_asked(first - 1, PDF_BATCH, generation);
        self.read_page(generation, page, cancellation, Some(first));
    }

    /// The index (from 0) of the first PDF or document page in view.
    pub(super) fn first_page_in_view(&self) -> usize {
        self.pages_in_view(0.0).start
    }

    /// Reads the page shown again for a wider pane
    /// ([`Self::read_page_again_if_wider`]) once the pane's width has not
    /// changed for [`REDRAW_DELAY`], so resizing stays smooth; while the
    /// pane's edge is dragged, it is read once the edge is let go.
    pub(super) fn read_page_again_soon(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.page_redraw_timer.take() {
            timer.remove();
        }
        if imp.width_drag.get().is_some() || imp.shown_page.borrow().is_none() {
            return;
        }
        let pane = self.downgrade();
        let timer = glib::timeout_add_local_once(REDRAW_DELAY, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            pane.imp().page_redraw_timer.replace(None);
            if pane.imp().width_drag.get().is_none() {
                pane.read_page_again_if_wider();
            }
        });
        imp.page_redraw_timer.replace(Some(timer));
    }

    /// The room the contents have, in logical pixels, inside the margins.
    fn contents_size(&self) -> (i32, i32) {
        // As wide as the pane is laid out, or as it is about to be once
        // its edge was moved; a pane in Quick Preview is laid out wider
        // than it asks.
        let inside = self.width().max(self.picture_width() + 1);
        let side = self.imp().page_room.get().side;
        let width = (inside - 2 * side).max(super::PANE_WIDTH - 2 * MARGIN);
        let height = (self.height() - 2 * MARGIN).max(width);
        (width, height)
    }

    /// Reads the page shown again from its first page, its file changed
    /// since the pages shown were drawn: those stay until the new ones are
    /// read, with no loading view, as for a page read again larger.
    fn read_changed_page(&self) {
        let imp = self.imp();
        let wanted = imp.wanted_page.borrow().clone();
        self.forget_page();
        imp.page_read_again.set(true);
        self.show_page(wanted.as_ref());
    }

    /// How many pixels wide a document's pages are drawn unzoomed, as they
    /// are laid out ([`Self::fitted_page_room`]).
    fn fitted_page_width(&self) -> i32 {
        self.fitted_page_room(self.contents_size().0) * self.scale_factor().max(1)
    }

    /// The same for a document not shown yet ([`Self::unshown_page_room`]):
    /// what its pages are read ahead at, and those kept must be about.
    pub(in crate::window) fn unshown_page_width(&self) -> i32 {
        self.unshown_page_room(self.contents_size().0) * self.scale_factor().max(1)
    }

    /// The room `page` is read for, in logical pixels: the contents', or a
    /// document's page's as wide as it is laid out.
    fn page_room(&self, page: &PreviewPage) -> (i32, i32) {
        let (width, height) = self.contents_size();
        match page {
            PreviewPage::Pdf(_) | PreviewPage::Document(..) => (self.fitted_page_room(width), height),
            _ => (width, height),
        }
    }

    /// How many pixels wide a document's pages are drawn at `zoom`: as wide
    /// as the contents at least before the zoom's own limit holds.
    fn zoomed_page_width(&self, zoom: f64) -> i32 {
        let room = self.contents_size().0 * self.scale_factor().max(1);
        zooming::zoomed_page_pixels(self.fitted_page_width(), room, zoom)
    }

    /// Whether the page shown is waited for or being read.
    pub(in crate::window) fn is_reading(&self) -> bool {
        let imp = self.imp();
        imp.page_timer.borrow().is_some() || imp.reading.get().is_some()
    }

    /// Shows `page` alone in the middle of the pane, in place of the one
    /// shown there before: the page of a file kept online only.
    pub(super) fn show_online_page(&self, page: &gtk::Widget) {
        let contents = self.fresh_contents();
        if let Some(before) = contents.stack.child_by_name(ONLINE) {
            contents.stack.remove(&before);
        }
        contents.stack.add_named(page, Some(ONLINE));
        contents.stack.set_visible_child_name(ONLINE);
    }

    /// The page of a file kept online only, while it is shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn shown_online_page(&self) -> Option<gtk::Widget> {
        let contents = self.contents();
        (self.contents_on_screen() && contents.stack.visible_child_name().as_deref() == Some(ONLINE))
            .then(|| contents.stack.child_by_name(ONLINE))
            .flatten()
    }

    /// Shows `text` from its top, wrapped without inserted hyphens.
    fn show_text(&self, text: &str) {
        let contents = self.fresh_contents();
        let buffer = contents.text.buffer();
        buffer.set_text(text);
        buffer.apply_tag(&contents.no_hyphens, &buffer.start_iter(), &buffer.end_iter());
        buffer.apply_tag(&contents.zoom_tag, &buffer.start_iter(), &buffer.end_iter());
        buffer.place_cursor(&buffer.start_iter());
        contents.text_scroller.vadjustment().set_value(0.0);
        contents.stack.set_visible_child_name(TEXT);
        self.zoom_text();
    }

    /// Shows `texture`, as large as the pane allows and never larger than
    /// it is; the image is `own_width` pixels wide (§3.5's level).
    fn show_picture(&self, texture: &gdk::Texture, own_width: i32) {
        self.imp().own_width.set(own_width);
        let contents = self.fresh_contents();
        let picture = gtk::Picture::builder()
            .paintable(&ZoomPaintable::new(texture))
            .content_fit(gtk::ContentFit::ScaleDown)
            .can_shrink(true)
            .hexpand(true)
            .vexpand(true)
            .margin_start(MARGIN)
            .margin_end(MARGIN)
            .margin_top(MARGIN)
            .margin_bottom(MARGIN)
            .css_classes(["preview-picture"])
            .build();
        picture.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::gettext(
            "Preview",
        ))]);
        contents.picture_room.set_child(Some(&picture));
        contents.stack.set_visible_child_name(PICTURE);
        self.zoom_picture(&picture);
    }

    /// The picture of the image at `uri` the Preview pane shows now, as
    /// decoded for it; none while the page before is kept.
    pub(super) fn page_picture_of(&self, uri: &str) -> Option<gdk::Texture> {
        let imp = self.imp();
        let shows_it = matches!(
            imp.shown_page.borrow().as_ref(),
            Some(PreviewPage::Picture(file)) if file.uri == uri
        );
        let contents = self.contents();
        if !shows_it
            || imp.page_outdated.get()
            || contents.stack.visible_child_name().as_deref() != Some(PICTURE)
        {
            return None;
        }
        contents
            .picture_room
            .child()
            .and_then(|child| {
                // A scrolled window puts a viewport around a picture.
                child
                    .clone()
                    .downcast::<gtk::Picture>()
                    .ok()
                    .or_else(|| child.first_child().and_downcast::<gtk::Picture>())
            })
            .and_then(|picture| picture.paintable())
            .and_downcast::<ZoomPaintable>()
            .and_then(|paintable| paintable.texture())
    }

    /// The page of a document shown, from 1, and how many pages it has,
    /// while the contents show a PDF's or an office document's pages: the
    /// enlarged preview's "Page n of m" and the pill's "n/m". How many it
    /// has is `pdfinfo`'s count, or until it said, how many are laid out;
    /// none while they still show the document before, or only its first
    /// page, drawn alone to show it sooner ([`pdf_pages`]), with no count.
    /// Scrolled to the end, the last page laid out, which may never reach
    /// the top of a tall view; pages drawn there since may have made the
    /// view a few pixels longer, rounded to whole ones.
    pub(in crate::window) fn document_page(&self) -> Option<(usize, usize)> {
        let contents = self.contents();
        let imp = self.imp();
        if imp.page_outdated.get()
            || (imp.first_page_alone.get() && imp.page_count.get().is_none())
            || contents.stack.visible_child_name().as_deref() != Some(PDF)
        {
            return None;
        }
        let laid_out = self.shown_pages().count();
        let count = imp
            .page_count
            .get()
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or(laid_out)
            .max(laid_out);
        let scrolling = contents.pdf_scroller.vadjustment();
        let at_end = scrolling.value() > scrolling.lower() + 0.5
            && scrolling.value() >= scrolling.upper() - scrolling.page_size() - f64::from(MARGIN) / 2.0;
        let page = if at_end {
            laid_out
        } else {
            self.first_page_in_view() + 1
        };
        (laid_out > 0).then(|| (page.min(count), count))
    }

    /// Shows the page at `index` (from 0) at the top: Quick preview's
    /// page buttons, Page Up and Page Down and its page field (#43). A
    /// page read but not placed yet, as the document opens, is shown once
    /// GTK places it.
    pub(in crate::window) fn show_document_page(&self, index: usize) {
        self.show_page_from((index, 0.0));
    }

    /// Shows the page at `index` with the share `above` of it (0 to 1)
    /// scrolled above the view's top, once GTK has placed it.
    fn show_page_from(&self, (index, above): (usize, f64)) {
        if !self.page_placed(index) {
            if self.shown_pages().nth(index).is_some() {
                self.keep_page((index, above));
            }
            return;
        }
        let (Some(top), Some(page)) = (self.preview_page_top(index), self.shown_pages().nth(index)) else {
            return;
        };
        let scrolling = self.contents().pdf_scroller.vadjustment();
        // The pages' own margin is above the first.
        let room = self.imp().page_room.get();
        let value = top + above * f64::from(page.height()) + f64::from(room.top - room.covered);
        scrolling.set_value(value.clamp(
            scrolling.lower(),
            (scrolling.upper() - scrolling.page_size()).max(scrolling.lower()),
        ));
    }

    /// Shows the page at `index` (from 0) at the top once GTK has placed
    /// the pages: laid out anew ([`Self::set_page_layout`]) or just read
    /// ([`Self::show_document_page`]). It is done in the frame's layout,
    /// after GTK placed them and before they are drawn; the scroller
    /// learns their new height before it places them, so it cannot tell
    /// where the page went.
    fn keep_page(&self, page: (usize, f64)) {
        self.keep_no_page();
        let Some(clock) = self.contents().pdf_pages.frame_clock() else {
            return;
        };
        let pane = self.downgrade();
        let laid_out = clock.connect_layout(move |_| {
            if let Some(pane) = pane.upgrade() {
                pane.show_kept_page();
            }
        });
        self.imp().kept_page.replace(Some((page, clock, laid_out)));
    }

    /// Shows the page kept ([`Self::keep_page`]) once GTK has placed it.
    fn show_kept_page(&self) {
        let kept = self.imp().kept_page.borrow().as_ref().map(|(page, ..)| *page);
        if let Some(page) = kept.filter(|(index, _)| self.page_placed(*index)) {
            self.keep_no_page();
            self.show_page_from(page);
        }
    }

    /// Keeps the first page in view where it is in the view's top once
    /// the pages are laid out anew: a zoom by a button, a key or the menu
    /// (#79), which keeps the page being read.
    pub(super) fn keep_page_in_view(&self) {
        let index = self.first_page_in_view();
        let (Some(top), Some(page)) = (self.preview_page_top(index), self.shown_pages().nth(index)) else {
            return;
        };
        let room = self.imp().page_room.get();
        let view_top =
            self.contents().pdf_scroller.vadjustment().value() + f64::from(room.covered - room.top);
        let above = ((view_top - top) / f64::from(page.height().max(1))).clamp(0.0, 1.0);
        self.keep_page((index, above));
    }

    /// Whether GTK has placed the page at `index` (from 0): one just read
    /// has no height until the next frame lays it out.
    fn page_placed(&self, index: usize) -> bool {
        self.shown_pages()
            .nth(index)
            .is_some_and(|page| page.height() > 0)
    }

    /// Lets go of the page kept ([`Self::keep_page`]), if any.
    fn keep_no_page(&self) {
        if let Some((_, clock, laid_out)) = self.imp().kept_page.take() {
            clock.disconnect(laid_out);
        }
    }

    /// Lays the pages out two side by side (1-2, 3-4), or one under the
    /// other, and fits the page's (or the pair's) height rather than its
    /// width at the fitted zoom: Quick preview's Two pages and Fit page
    /// (#43). The panes keep one page, fitted to their width. The page
    /// being read stays in view, at the top.
    pub(in crate::window) fn set_page_layout(&self, two_pages: bool, fit_page: bool) {
        let imp = self.imp();
        let (were_two, was_fit) = imp.page_layout.get();
        if (were_two, was_fit) == (two_pages, fit_page) {
            return;
        }
        // The page "Page n of m" says, the first of a pair; scrolled to
        // the end, the last may not reach the top.
        if let Some((page, _)) = self.document_page() {
            let index = page - 1;
            self.keep_page((if were_two { index - index % 2 } else { index }, 0.0));
        }
        imp.page_layout.set((two_pages, fit_page));
        let contents = self.contents();
        let layout = contents.pdf_pages.layout_manager();
        // The ring goes over the page it was on, in its new place.
        let ring = imp.ring_tile.borrow().clone();
        let pages = self.shown_pages().map(Cast::upcast).enumerate();
        for (index, widget) in pages.chain(ring) {
            let Some(child) = layout
                .as_ref()
                .map(|layout| layout.layout_child(&widget))
                .and_downcast::<gtk::GridLayoutChild>()
            else {
                continue;
            };
            let (row, column) = page_place(index, two_pages);
            child.set_row(row);
            child.set_column(column);
        }
        self.place_ring_tile();
        if self.zooms_pages() {
            self.size_zoomed_pages(imp.zoom.level());
        }
    }

    /// Keeps `room` around the text and the pages inside what scrolls, in
    /// place of the panes' own: Quick preview's (#43).
    pub(in crate::window) fn set_page_room(&self, room: PageRoom) {
        let imp = self.imp();
        if imp.page_room.replace(room) == room {
            return;
        }
        let contents = self.contents();
        for set_margin in [
            WidgetExt::set_margin_start,
            WidgetExt::set_margin_end,
            WidgetExt::set_margin_top,
            WidgetExt::set_margin_bottom,
        ] {
            set_margin(&contents.text_scroller, 0);
        }
        lay_out_text(&contents.text, room);
        let pages = &contents.pdf_pages;
        pages.set_margin_top(room.top);
        pages.set_margin_bottom(room.bottom);
        pages.set_row_spacing(room.gap.unsigned_abs());
        pages.set_column_spacing(room.gap.unsigned_abs());
        self.size_zoomed_pages(imp.zoom.level());
    }

    /// Calls `shown` with the text page's text each time one shows.
    pub(in crate::window) fn connect_text_shown(&self, shown: impl Fn(&str) + 'static) {
        self.contents().text.buffer().connect_changed(move |buffer| {
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            // Emptied before each text, and for the item after.
            if !text.is_empty() {
                shown(&text);
            }
        });
    }

    /// Calls `changed` whenever the document's pages scroll, are laid out
    /// again or get one more, so "Page n of m" follows them.
    pub(in crate::window) fn connect_document_scrolled(&self, changed: impl Fn() + 'static) {
        let scrolling = self.contents().pdf_scroller.vadjustment();
        let changed = std::rc::Rc::new(changed);
        let again = std::rc::Rc::clone(&changed);
        scrolling.connect_value_changed(move |_| changed());
        scrolling.connect_changed(move |_| again());
    }

    /// Wraps the text page's long lines at the pane's edge, or lets them
    /// run on with a scroll bar across: the enlarged preview's "Wrap lines".
    pub(in crate::window) fn set_text_wrapped(&self, wrapped: bool) {
        let contents = self.contents();
        contents.text.set_wrap_mode(if wrapped {
            gtk::WrapMode::WordChar
        } else {
            gtk::WrapMode::None
        });
        contents.text_scroller.set_hscrollbar_policy(if wrapped {
            gtk::PolicyType::Never
        } else {
            gtk::PolicyType::Automatic
        });
    }

    /// Shows `page` as the PDF page `index` (from 0): in place of the
    /// picture of that page drawn for another width, or under the pages
    /// shown.
    fn show_pdf_page(&self, index: usize, page: &gdk::Texture) {
        self.place_pdf_page(index, page.upcast_ref());
    }

    /// Notes `shape`, how many pages the document shown has and their
    /// shapes, and lays out an empty page of its shape for each page up to
    /// [`PDF_SHAPE_LIMIT`] not shown yet, so the view has its length and
    /// its pages their places before they are drawn; without their sizes
    /// (a file on a network share), the first page's shape.
    fn show_page_shapes(&self, shape: &crate::thumbnails::PdfShape) {
        self.imp().page_count.set(Some(shape.count));
        // Cut as the page drawn is.
        let aspect = shape
            .sizes
            .first()
            .map(|(width, height)| (width / height).max(1.0 / f64::from(PDF_PAGE_ASPECT_LIMIT)));
        self.imp().first_page_aspect.set(aspect);
        let Some(first) = self.shown_pages().next().and_then(|page| page.paintable()) else {
            return;
        };
        let width = first.intrinsic_width().max(1);
        let first_shape = (f64::from(width), f64::from(first.intrinsic_height().max(1)));
        let laid_out = usize::try_from(shape.count.min(PDF_SHAPE_LIMIT)).unwrap_or_default();
        for index in self.shown_pages().count()..laid_out {
            let (page_width, page_height) = shape.sizes.get(index).copied().unwrap_or(first_shape);
            let height = (f64::from(width) * page_height / page_width).round();
            // Within i32: cut as the pages drawn are.
            #[expect(clippy::cast_possible_truncation, reason = "a page's height in pixels")]
            let height = height.clamp(1.0, f64::from(width) * f64::from(PDF_PAGE_ASPECT_LIMIT)) as i32;
            self.place_pdf_page(index, &gdk::Paintable::new_empty(width, height));
        }
        self.pages_shown();
    }

    /// The pages (from 1) to draw: those in view, and a screen ahead and
    /// behind, in Two pages too, and at any zoom; none before `pdfinfo`
    /// counted them. Before the pages are laid out, the first two batches.
    pub(in crate::window) fn reading_window(&self) -> Option<std::ops::RangeInclusive<u32>> {
        let count = self.imp().page_count.get()?.min(PDF_SHAPE_LIMIT);
        let contents = self.contents();
        let scrolling = contents.pdf_scroller.vadjustment();
        let screen = scrolling.page_size();
        let laid_out = self
            .shown_pages()
            .last()
            .and_then(|page| page.compute_bounds(&contents.pdf_pages))
            .is_some_and(|bounds| bounds.height() > 0.0);
        if screen <= 0.0 || !laid_out {
            return Some(1..=count.clamp(1, 2 * PDF_BATCH));
        }
        let pages = self.pages_in_view(1.0);
        // Pages counted but not laid out yet follow the last one laid out.
        let (first, last) = (pages.start, pages.end);
        let last = if last == self.shown_pages().count() {
            last + 2 * PDF_BATCH as usize
        } else {
            last
        };
        let first = u32::try_from(first).ok()?.saturating_add(1).min(count);
        let last = u32::try_from(last).unwrap_or(u32::MAX).clamp(first, count);
        Some(first..=last)
    }

    /// Whether every page of the window read around the view
    /// ([`Self::reading_window`]) is drawn, at whatever width.
    pub(in crate::window) fn reading_window_drawn(&self) -> bool {
        let Some(window) = self.reading_window() else {
            return true;
        };
        let from = usize::try_from(*window.start()).unwrap_or(1).saturating_sub(1);
        let count = usize::try_from(window.end() - window.start() + 1).unwrap_or(0);
        self.shown_pages()
            .enumerate()
            .skip(from)
            .take(count)
            .all(|(index, page)| self.page_done(index, &page))
    }

    /// Notes that the pages `first` to `last` (from 1) could not be drawn
    /// `width` pixels wide ([`imp::DetailsPane::failed_pages`]).
    fn note_pages_failed(&self, first: u32, last: u32, width: i32) {
        let mut failed = self.imp().failed_pages.borrow_mut();
        if failed.0 != width {
            *failed = (width, std::collections::BTreeMap::new());
        }
        let index = |page: u32| usize::try_from(page).unwrap_or(1).saturating_sub(1);
        for page in index(first)..=index(last) {
            let tries = failed.1.entry(page).or_default();
            *tries = tries.saturating_add(1);
        }
    }

    /// Whether every page from `first` to `last` (from 1) could not be
    /// drawn `width` pixels wide, tried again too.
    fn pages_failed(&self, first: u32, last: u32, width: i32) -> bool {
        let failed = self.imp().failed_pages.borrow();
        let index = |page: u32| usize::try_from(page).unwrap_or(1).saturating_sub(1);
        failed.0 == width
            && (index(first)..=index(last))
                .all(|page| failed.1.get(&page).is_some_and(|tries| *tries >= PAGE_TRIES))
    }

    /// Whether the page at `index` (from 0) could not be drawn at the width
    /// a read would draw it now, tried again too.
    pub(super) fn page_given_up(&self, index: usize) -> bool {
        let failed = self.imp().failed_pages.borrow();
        failed.1.get(&index).is_some_and(|tries| *tries >= PAGE_TRIES) && failed.0 == self.pages_read_width()
    }

    /// How wide a read of the document shown would draw its pages now,
    /// in pixels ([`Pages::width`]).
    fn pages_read_width(&self) -> i32 {
        let Some(page) = self.imp().shown_page.borrow().clone() else {
            return 0;
        };
        self.zoomed_page_width(self.page_zoom(&page))
    }

    /// Whether the page at `index` (from 0) shows its picture, or could
    /// not be drawn at the width last asked: nothing is waited for then.
    fn page_done(&self, index: usize, page: &gtk::Picture) -> bool {
        page.paintable().is_some_and(|drawn| drawn.is::<gdk::Texture>()) || self.page_given_up(index)
    }

    /// Which pages, in order, show their picture.
    fn pages_pictured(&self) -> Vec<bool> {
        self.shown_pages()
            .map(|page| page.paintable().is_some_and(|drawn| drawn.is::<gdk::Texture>()))
            .collect()
    }

    /// The most pixels of pages kept sharp: [`PDF_VIEWS_KEPT`] of the
    /// view's own on its screen, or [`PDF_PIXEL_BUDGET`] in a small view, or
    /// fewer in a test ([`Self::keep_page_pixels`]).
    fn pixel_budget(&self) -> u64 {
        #[cfg(test)]
        if let Some(budget) = PIXEL_BUDGET.get() {
            return budget;
        }
        let view = &self.contents().pdf_scroller;
        let side = |side: i32| u64::try_from(side * self.scale_factor()).unwrap_or_default();
        (side(view.width()) * side(view.height()) * PDF_VIEWS_KEPT).max(PDF_PIXEL_BUDGET)
    }

    /// Gives the pages farthest from `window`, the pages read around the
    /// view, a small picture in place of their own ([`small_picture`]), made off
    /// the main thread, while the pages drawn take more than
    /// [`Self::pixel_budget`]; those in it stay.
    async fn shrink_outside(&self, window: &std::ops::RangeInclusive<u32>) {
        let pages: Vec<gtk::Picture> = self.shown_pages().collect();
        let drawn = |page: &gtk::Picture| page.paintable().and_downcast::<gdk::Texture>();
        let budget = self.pixel_budget();
        let mut total: u64 = pages
            .iter()
            .filter_map(drawn)
            .map(|page| texture_pixels(&page))
            .sum();
        if total <= budget {
            return;
        }
        let from = usize::try_from(*window.start()).unwrap_or(1).saturating_sub(1);
        let to = usize::try_from(*window.end())
            .unwrap_or(usize::MAX)
            .saturating_sub(1);
        let away = |index: usize| {
            if index < from {
                from - index
            } else {
                index.saturating_sub(to)
            }
        };
        let mut outside: Vec<(usize, gdk::Texture)> = pages
            .iter()
            .enumerate()
            .filter(|(index, _)| away(*index) > 0)
            .filter_map(|(index, page)| Some((index, drawn(page)?)))
            .collect();
        outside.sort_unstable_by_key(|(index, _)| std::cmp::Reverse(away(*index)));
        outside.retain(|(_, texture)| {
            let over = total > budget;
            if over {
                total = total.saturating_sub(texture_pixels(texture));
            }
            over
        });
        let each = SMALL_PIXELS / u64::try_from(pages.len()).unwrap_or(1).max(1);
        let edge = i32::try_from(each.isqrt().min(SMALL_EDGE)).unwrap_or(1);
        let small = gio::spawn_blocking(move || {
            outside
                .into_iter()
                .map(|(index, page)| (index, texture_to_fit(&pixbuf_of(&page), edge), page))
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        for (index, small, texture) in small {
            // Not one drawn anew, or of another document, meanwhile.
            if drawn(&pages[index]).as_ref() == Some(&texture) {
                pages[index].set_paintable(Some(&small_picture(&small, &texture)));
                self.forget_page_drawn(index);
            }
        }
    }

    /// Puts the ring on its tile over the topmost page in view still to be
    /// drawn, at once if it shows over another, else once it has waited
    /// [`preview_loading::RING_AFTER`]; takes it away once none is.
    pub(super) fn note_missing_page(&self) {
        let imp = self.imp();
        let missing = self.missing_page_in_view();
        let shown = imp.ring_tile.borrow().as_ref().map(|(index, _)| *index);
        // Another page missing takes the tile as it is, faded in already.
        if missing.is_none() {
            if let Some((_, tile)) = imp.ring_tile.take() {
                tile.unparent();
            }
            if let Some(timer) = imp.ring_timer.take() {
                timer.remove();
            }
        }
        let Some(index) = missing else {
            return;
        };
        if shown.is_some() {
            self.put_ring_tile(index);
        } else if shown.is_none() && imp.ring_timer.borrow().is_none() {
            let pane = self.downgrade();
            let timer = glib::timeout_add_local_once(crate::window::preview_loading::RING_AFTER, move || {
                let Some(pane) = pane.upgrade() else {
                    return;
                };
                pane.imp().ring_timer.replace(None);
                if let Some(index) = pane.missing_page_in_view() {
                    pane.put_ring_tile(index);
                }
            });
            imp.ring_timer.replace(Some(timer));
        }
    }

    /// The index of the topmost page in view still to be drawn, if any.
    fn missing_page_in_view(&self) -> Option<usize> {
        self.imp().page_count.get()?;
        let in_view = self.pages_in_view(0.0);
        self.shown_pages()
            .enumerate()
            .skip(in_view.start)
            .take(in_view.len())
            .find(|(index, page)| !shows_small(page) && !self.page_done(*index, page))
            .map(|(index, _)| index)
    }

    /// The indices of the pages in view, under the bar that covers the
    /// view's top, and `screens` screens above and below.
    pub(super) fn pages_in_view(&self, screens: f64) -> std::ops::Range<usize> {
        let contents = self.contents();
        let scrolling = contents.pdf_scroller.vadjustment();
        let room = self.imp().page_room.get();
        let (screen, value) = (scrolling.page_size(), scrolling.value());
        // In the pages' own place, under their room's top.
        let top = value + f64::from(room.covered) - screens * screen - f64::from(room.top);
        let bottom = value + (1.0 + screens) * screen - f64::from(room.top);
        contents.pdf_pages.pages_between(&contents.pdf_pages, top, bottom)
    }

    /// Puts the ring tile over the page at `index`, in its place in the
    /// pages' grid.
    fn put_ring_tile(&self, index: usize) {
        let imp = self.imp();
        if imp
            .ring_tile
            .borrow()
            .as_ref()
            .is_some_and(|(at, _)| *at == index)
        {
            return;
        }
        let tile = match imp.ring_tile.take() {
            Some((_, tile)) => {
                tile.unparent();
                tile
            }
            None => {
                crate::window::preview_loading::ring_tile(crate::window::quick_preview::reduces_motion(self))
            }
        };
        let (row, column) = page_place(index, imp.page_layout.get().0);
        tile.set_valign(gtk::Align::Start);
        self.contents().pdf_pages.attach(&tile, column, row, 1, 1);
        imp.ring_tile.replace(Some((index, tile)));
        self.place_ring_tile();
    }

    /// Keeps the ring's tile in the middle of the part of its page in
    /// view, as the view scrolls.
    pub(super) fn place_ring_tile(&self) {
        let imp = self.imp();
        let ring = imp.ring_tile.borrow();
        let Some((index, tile)) = ring.as_ref() else {
            return;
        };
        let contents = self.contents();
        let Some(bounds) = self
            .shown_pages()
            .nth(*index)
            .and_then(|page| page.compute_bounds(&contents.pdf_pages))
        else {
            return;
        };
        let room = imp.page_room.get();
        let scrolling = contents.pdf_scroller.vadjustment();
        let top = f64::from(bounds.y()) + f64::from(room.top);
        let height = f64::from(bounds.height());
        let seen_top = top.max(scrolling.value() + f64::from(room.covered));
        let seen_bottom = (top + height).min(scrolling.value() + scrolling.page_size());
        let size = f64::from(tile.height_request());
        let middle = ((seen_top + seen_bottom - size) / 2.0 - top).clamp(0.0, (height - size).max(0.0));
        #[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
        tile.set_margin_top(middle.round() as i32);
    }

    /// Shows `page`, a page's picture or the empty page laid out in its
    /// place, as the PDF page `index` (from 0): in place of what shows of
    /// that page, or under the pages shown.
    fn place_pdf_page(&self, index: usize, page: &gdk::Paintable) {
        let contents = self.fresh_contents();
        if let Some(shown) = self.shown_pages().nth(index) {
            shown.set_paintable(Some(page));
            return;
        }
        // Across the pages' width and as tall as its shape needs at it
        // ([`Contents::new`]), whatever width it was drawn at: a page
        // drawn for a narrower pane is scaled up until it is drawn again.
        let picture = gtk::Picture::builder()
            .paintable(page)
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .hexpand(true)
            .css_classes(["preview-page"])
            .build();
        let (row, column) = page_place(index, self.imp().page_layout.get().0);
        contents.pdf_pages.attach(&picture, column, row, 1, 1);
        if contents.stack.visible_child_name().as_deref() != Some(PDF) {
            // Another document's pages, from their top.
            self.imp().pages_scrolled.set((0.0, 0.0, 0.0));
            self.keep_no_page();
            contents.pdf_scroller.vadjustment().set_value(0.0);
            contents.stack.set_visible_child_name(PDF);
            self.zoom_pages();
            // The place the zoom kept is one in the document before.
            self.imp().zoom_pages_anchor.take();
        }
    }

    /// Tells those that follow the pages ([`Self::connect_document_scrolled`])
    /// of the batch just shown: pages laid out just as those before them, a
    /// document's shown again, change nothing of the scrolling themselves.
    /// One batch tells whether a document has one, two or more pages, so
    /// how wide the first fits is known only now.
    fn pages_shown(&self) {
        if self.zooms_pages() {
            self.size_zoomed_pages(self.imp().zoom.level());
        }
        let scrolling = self.contents().pdf_scroller.vadjustment();
        scrolling.emit_by_name::<()>("changed", &[]);
    }

    /// Notes whether all pages of the document shown, now read, are wide.
    fn note_page_shapes(&self) {
        if self.imp().first_page_alone.get() {
            return;
        }
        let mut pages = self.shown_pages().filter_map(|page| page.paintable()).peekable();
        let all_wide = pages.peek().is_some() && pages.all(|page| is_wide(&page));
        self.imp().zoom.set_pages_wide(all_wide);
    }

    /// The PDF or document pages shown, from the first.
    pub(super) fn shown_pages(&self) -> impl Iterator<Item = gtk::Picture> {
        self.contents().pdf_pages.pages()
    }

    /// How many of the PDF or document pages `first` to `last` (from 1) from
    /// `first` on are drawn at least `width` pixels wide, so they are not
    /// drawn again for that width, and their pixels; or how many are not,
    /// and no pixels: none while `first` is not laid out.
    fn pages_drawn_at_least(&self, first: u32, last: u32, width: i32) -> (u32, Option<u64>) {
        let index = |page: u32| usize::try_from(page).unwrap_or(usize::MAX);
        let mut pages = self
            .shown_pages()
            .take(index(last))
            .skip(index(first).saturating_sub(1))
            .map(|page| {
                let drawn = page.paintable().and_downcast::<gdk::Texture>();
                drawn.filter(|drawn| drawn.width() >= width)
            })
            .peekable();
        let is_sharp = pages.peek().is_some_and(Option::is_some);
        let (mut count, mut pixels) = (0, 0);
        for page in pages.take_while(|page| page.is_some() == is_sharp) {
            count += 1;
            pixels += page.as_ref().map_or(0, texture_pixels);
        }
        (count, is_sharp.then_some(pixels))
    }

    /// Keeps the first pages shown of `file`, read from `source` and drawn
    /// `width` pixels wide, once the page `drawn` (from 1) is one of them:
    /// the first, and with Two pages the one beside it
    /// ([`super::kept_pages`]).
    fn keep_first_pages(&self, file: &PreviewFile, width: i32, drawn: u32, source: &Source) {
        let count = if self.imp().page_layout.get().0 { 2 } else { 1 };
        if drawn > count {
            return;
        }
        let pages: Vec<gdk::Texture> = self
            .shown_pages()
            .take(usize::try_from(count).unwrap_or(1))
            .map_while(|page| page.paintable().and_downcast::<gdk::Texture>())
            .take_while(|page| page.width() >= width)
            .collect();
        if !pages.is_empty() {
            keep_pages(file, width, &pages, source);
        }
    }

    /// Whether the contents show their page `name` for the page asked
    /// for, not the page before kept while it is read, for tests.
    #[cfg(test)]
    fn shows_current(&self, name: &str) -> bool {
        self.contents_on_screen()
            && self.contents().stack.visible_child_name().as_deref() == Some(name)
            && !self.imp().page_outdated.get()
    }

    /// The text page's text, also while it is the page before kept as
    /// the next one is read, for tests.
    #[cfg(test)]
    pub(in crate::window) fn visible_preview_text(&self) -> Option<String> {
        let contents = self.contents();
        (self.contents_on_screen() && contents.stack.visible_child_name().as_deref() == Some(TEXT)).then(
            || {
                let buffer = contents.text.buffer();
                buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), false)
                    .to_string()
            },
        )
    }

    /// The text page's text, for tests; none while the page before is
    /// kept.
    #[cfg(test)]
    pub(in crate::window) fn preview_text(&self) -> Option<String> {
        self.visible_preview_text()
            .filter(|_| !self.imp().page_outdated.get())
    }

    /// The message in the middle of the pane, for tests: on its own, or
    /// said by the loading view that failed in its place (#77).
    #[cfg(test)]
    pub(in crate::window) fn preview_message(&self) -> Option<String> {
        let contents = self.contents();
        if self.shows_current(LOADING) && contents.loading.has_failed() {
            return Some(contents.loading.shows().2);
        }
        self.shows_current(MESSAGE)
            .then(|| contents.message.text().to_string())
            .filter(|text| !text.is_empty())
    }

    /// The color in the middle of the first PDF or document page shown,
    /// for tests.
    #[cfg(test)]
    pub(in crate::window) fn first_page_color(&self) -> Option<(u8, u8, u8)> {
        let texture = self
            .shown_pages()
            .next()?
            .paintable()
            .and_downcast::<gdk::Texture>()?;
        let (width, height) = (
            usize::try_from(texture.width()).ok()?,
            usize::try_from(texture.height()).ok()?,
        );
        let mut pixels = vec![0_u8; width * height * 4];
        texture.download(&mut pixels, width * 4);
        let at = (height / 2 * width + width / 2) * 4;
        Some((pixels[at + 2], pixels[at + 1], pixels[at]))
    }

    /// The number of PDF or document pages shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_page_count(&self) -> usize {
        let contents = self.contents();
        if !self.shows_current(PDF) {
            return 0;
        }
        let mut count = 0;
        let mut page = contents.pdf_pages.first_child();
        while let Some(child) = page {
            // Drawn pages, not the empty ones laid out in their place.
            let drawn = child
                .downcast_ref::<gtk::Picture>()
                .and_then(gtk::Picture::paintable)
                .is_some_and(|paintable| paintable.is::<gdk::Texture>());
            count += usize::from(drawn);
            page = child.next_sibling();
        }
        count
    }

    /// The width of the page laid out at `index` (from 0), drawn or empty,
    /// over its height, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_page_aspect(&self, index: usize) -> Option<f64> {
        let page = self.shown_pages().nth(index)?.paintable()?;
        Some(f64::from(page.intrinsic_width()) / f64::from(page.intrinsic_height()))
    }

    /// How many pages are laid out, drawn or empty, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_pages_laid_out(&self) -> usize {
        if self.shows_current(PDF) {
            self.shown_pages().count()
        } else {
            0
        }
    }

    /// How wide and tall each PDF or document page shown is laid out,
    /// inside its border, and how many pixels wide and tall its picture
    /// was drawn, none for an empty page, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_page_sizes(&self) -> Vec<((i32, i32), (i32, i32))> {
        if !self.shows_current(PDF) {
            return Vec::new();
        }
        self.shown_pages()
            .map(|picture| {
                let drawn = picture
                    .paintable()
                    .and_downcast::<gdk::Texture>()
                    .map_or((0, 0), |drawn| (drawn.width(), drawn.height()));
                ((picture.width(), picture.height()), drawn)
            })
            .collect()
    }

    /// The icon shown above the message in the middle of the pane, for
    /// tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_message_icon(&self) -> Option<Art> {
        let contents = self.contents();
        self.preview_message()?;
        if self.shows_current(LOADING) {
            return contents.loading.icon_art();
        }
        contents
            .message_icon_room
            .first_child()
            .and_downcast::<ArtImage>()?
            .art()
    }

    /// The size of the picture shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_picture_size(&self) -> Option<(i32, i32)> {
        let contents = self.contents();
        let shown = self.shows_current(PICTURE);
        let picture = contents.picture_room.child().filter(|_| shown)?;
        let picture = picture
            .downcast::<gtk::Viewport>()
            .ok()?
            .child()
            .and_downcast::<gtk::Picture>()?;
        let paintable = picture.paintable()?;
        Some((paintable.intrinsic_width(), paintable.intrinsic_height()))
    }

    /// Whether the Details pane shows a full preview in place of its art,
    /// for tests.
    #[cfg(test)]
    pub(in crate::window) fn shows_full_preview_in_details(&self) -> bool {
        self.contents_in_column() && self.imp().contents_room.is_visible()
    }

    /// How tall the Details pane's full preview is laid out, for tests.
    #[cfg(test)]
    pub(in crate::window) fn full_preview_height(&self) -> i32 {
        self.imp().contents_room.height()
    }

    /// The scrolling of the text or the pages shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_scrolling(&self) -> Option<gtk::Adjustment> {
        let contents = self.contents();
        match contents.stack.visible_child_name().as_deref() {
            Some(TEXT) => Some(contents.text_scroller.vadjustment()),
            Some(PDF) => Some(contents.pdf_scroller.vadjustment()),
            _ => None,
        }
    }

    /// Where the page at `index` (from 0) begins down the shown pages:
    /// where Quick preview's page buttons scroll to (#43), and for tests.
    pub(in crate::window) fn preview_page_top(&self, index: usize) -> Option<f64> {
        let page = self.shown_pages().nth(index)?;
        let bounds = page.compute_bounds(&self.contents().pdf_pages)?;
        Some(f64::from(bounds.y()))
    }

    /// The text page's view, for tests.
    #[cfg(test)]
    pub(in crate::window) fn preview_text_view(&self) -> gtk::TextView {
        self.contents().text.clone()
    }

    /// Whether the Preview pane shows the Details column (the player of
    /// a recording), for tests.
    #[cfg(test)]
    pub(in crate::window) fn shows_details_column(&self) -> bool {
        self.imp().pages.visible_child_name().as_deref() == Some(DETAILS)
    }
}

/// Lays `view`'s text out in Quick preview's `room`, its lines a little
/// apart (#43).
pub(in crate::window) fn lay_out_text(view: &gtk::TextView, room: PageRoom) {
    view.set_top_margin(room.top);
    view.set_bottom_margin(room.bottom);
    view.set_left_margin(room.side + TEXT_INSET);
    view.set_right_margin(room.side + TEXT_INSET);
    view.set_pixels_below_lines(TEXT_LEADING);
    view.set_pixels_inside_wrap(TEXT_LEADING);
}

/// The row and column of the page at `index` (from 0) in the pages'
/// grid: one under the other, or with `two_pages` side by side, 1-2, 3-4.
fn page_place(index: usize, two_pages: bool) -> (i32, i32) {
    let index = i32::try_from(index).unwrap_or(i32::MAX);
    if two_pages {
        (index / 2, index % 2)
    } else {
        (index, 0)
    }
}

/// How [`pdf_pages`] draws a PDF.
#[derive(Debug, Clone)]
struct Pages {
    /// The file shown, whose first pages are kept by it
    /// ([`super::kept_pages`]).
    file: PreviewFile,
    /// Network previews are off: a PDF on a network file system is not
    /// read.
    local_only: bool,
    /// The pages' width, in pixels.
    width: i32,
    /// The PDF is an office document's, made by this converter, which
    /// draws its pages, and the pane says "No preview available." under
    /// the document's icon, its `Art`, when none is drawn.
    document: Option<(Art, Converted)>,
    /// The first page drawn (from 1); for a redraw, the pages above it
    /// are drawn after the ones from it on.
    first: u32,
    /// The pages shown are drawn again, for a wider pane: one that
    /// cannot be drawn keeps the picture it has, and nothing is said.
    redraw: bool,
    /// The pages are zoomed ([`super::zooming`]): drawn larger than the
    /// pane, they are not kept in memory.
    zoomed: bool,
}

/// The office document at `path`, converted to PDF by `LibreOffice` in its
/// sandbox (or found in the cache of PDFs made), drawn by [`pdf_pages`]
/// for `pane`'s selection `generation`; "No preview available." under the
/// document's icon `art` when nothing converts documents here, or it
/// could not be converted, unless its pages shown are drawn again. As
/// `how` says, but with its `document` the converter's.
async fn document_pages(
    pane: glib::WeakRef<DetailsPane>,
    generation: u64,
    path: std::path::PathBuf,
    how: Pages,
    art: Art,
    cancellation: gio::Cancellable,
) {
    let local_only = how.local_only;
    // A real conversion takes longer the first time: the loading view
    // says so (#77).
    let probe = path.clone();
    let converts = gio::spawn_blocking(move || {
        allowed(&probe, local_only)
            && documents::converter().is_some_and(|converter| !converter.has_converted(&probe))
    })
    .await
    .unwrap_or(false);
    if converts {
        if let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) {
            pane.contents().loading.converts();
        }
    }
    let converted = converted_pdf(
        path,
        local_only,
        documents::Priority::Preview,
        cancellation.clone(),
    )
    .await;
    let Some(shown) = pane.upgrade().filter(|pane| pane.is_current(generation)) else {
        return;
    };
    match converted {
        Ok((pdf, converted)) => {
            let pages = Pages {
                local_only: false,
                document: Some((art, converted)),
                ..how
            };
            pdf_pages(pane, generation, pdf, pages, cancellation).await;
        }
        Err(_) if how.redraw => {}
        Err(_) => {
            forget_kept(&how.file);
            shown.show_no_preview(Some(art));
        }
    }
}

/// Draws the pages `first` to `last` of the PDF at `path`, made from
/// `converted` if one, `width` pixels wide, off the main thread, with
/// the PDF's version, also when they are not drawn; with `check`, only a
/// plain file that may be read ([`allowed`]): pdftoppm would wait on a
/// pipe until its time limit ([`open_plain_file`]).
#[allow(clippy::too_many_arguments)]
async fn draw_pages(
    path: std::path::PathBuf,
    first: u32,
    last: u32,
    width: i32,
    check: bool,
    local_only: bool,
    converted: Option<Converted>,
    cancel: gio::Cancellable,
) -> (Option<Vec<gdk::Texture>>, Option<documents::Version>) {
    gio::spawn_blocking(move || {
        let version = check.then(|| may_draw(&path, local_only)).flatten();
        if check && version.is_none() {
            return (None, None);
        }
        let version = version.filter(|_| converted.is_none());
        #[cfg(test)]
        if width > FAILS_WIDER_THAN.load(std::sync::atomic::Ordering::Relaxed) {
            return (None, version);
        }
        #[cfg(test)]
        std::thread::sleep(std::time::Duration::from_millis(
            PAGES_LATER.load(std::sync::atomic::Ordering::Relaxed),
        ));
        let drawn = match &converted {
            Some(converted) => converted.converter.pages(&path, first, last, width, &cancel),
            None => crate::thumbnails::pdf_pages(&path, first, last, width, &cancel),
        };
        let pages = drawn.map(|drawn| drawn.iter().map(gdk::Texture::for_pixbuf).collect());
        (pages, version)
    })
    .await
    .unwrap_or_default()
}

/// Whether the PDF `file` at `path`, whose first pages kept show, is still
/// a plain file that may be read (an office document's was checked as it
/// was converted): one made a pipe or a folder with its listing unchanged
/// loses its kept pages, and `pane`'s selection `generation` has no
/// preview.
async fn kept_may_show(
    pane: &glib::WeakRef<DetailsPane>,
    generation: u64,
    file: &PreviewFile,
    path: &Path,
    local_only: bool,
) -> bool {
    let probe = path.to_owned();
    let readable = gio::spawn_blocking(move || may_draw(&probe, local_only).is_some())
        .await
        .unwrap_or(false);
    if !readable {
        forget_kept(file);
        if let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) {
            pane.show_no_preview(None);
        }
    }
    readable
}

/// The version of the PDF, or picture, at `path` if it is a plain file
/// that may be read ([`allowed`]). Blocks: run it off the main thread.
pub(in crate::window) fn may_draw(path: &Path, local_only: bool) -> Option<documents::Version> {
    documents::Version::of(path).filter(|_| allowed(path, local_only))
}

/// The PDF the office document at `path` is converted to, off the main
/// thread, in its turn for `priority`: only a file that may be read
/// ([`allowed`]).
async fn converted_pdf(
    path: std::path::PathBuf,
    local_only: bool,
    priority: documents::Priority,
    cancellation: gio::Cancellable,
) -> Result<(std::path::PathBuf, Converted), documents::Failure> {
    let is_spreadsheet = path
        .file_name()
        .is_some_and(|name| documents::is_spreadsheet(&name.to_string_lossy()));
    gio::spawn_blocking(move || {
        if !allowed(&path, local_only) {
            return Err(documents::Failure::Refused);
        }
        let converter = documents::converter().ok_or(documents::Failure::Unavailable)?;
        let pdf = converter.pdf(&path, priority, &cancellation)?;
        Ok((
            pdf,
            Converted {
                converter,
                is_spreadsheet,
            },
        ))
    })
    .await
    .unwrap_or(Err(documents::Failure::Failed))
}

/// What [`preload_pages`] did.
#[derive(Debug, Default)]
pub(in crate::window) struct Preloaded {
    /// The first pages are kept now.
    pub(in crate::window) drawn: bool,
    /// Its size or place kept it from being read ahead.
    pub(in crate::window) refused: bool,
    /// The PDF this preload converted an office document to, which was
    /// not in the cache before.
    pub(in crate::window) converted: Option<std::path::PathBuf>,
}

/// Draws the first `count` pages of `page`, a PDF's or an office
/// document's, `width` pixels wide, into the pages kept, unless they are
/// kept already, so a step to it shows them at once (#78). Read as the
/// pane reads it, the file found again and checked right before
/// ([`readable_path`], [`allowed`]), and only if `allows` its size, from
/// the file opened, and whether it is on a network file system
/// ([`crate::thumbnails::is_on_network_filesystem`]): NFS, sshfs or a
/// `GVfs` mount the listing does not tell. An office document is converted
/// after the Preview pane's and before the views' thumbnails
/// ([`documents::Priority::Preload`]).
pub(in crate::window) async fn preload_pages(
    page: PreviewPage,
    width: i32,
    count: u32,
    allows: impl Fn(u64, bool) -> bool + Send + 'static,
    cancellation: gio::Cancellable,
) -> Preloaded {
    let mut preloaded = Preloaded::default();
    let (PreviewPage::Pdf(file) | PreviewPage::Document(file, _)) = &page else {
        return preloaded;
    };
    if kept_pages(file, width).is_some() {
        preloaded.drawn = true;
        return preloaded;
    }
    let Ok(path) = readable_path(file.uri.clone(), false).await else {
        return preloaded;
    };
    let document = matches!(page, PreviewPage::Document(..));
    let probe = path.clone();
    let (fits, had) = gio::spawn_blocking(move || {
        let size = open_plain_file(&probe)
            .and_then(|file| file.metadata().ok())?
            .len();
        let fits = allows(size, crate::thumbnails::is_on_network_filesystem(&probe));
        let had = document && documents::converter().is_some_and(|converter| converter.has_converted(&probe));
        Some((fits, had))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default();
    if !fits {
        preloaded.refused = true;
        return preloaded;
    }
    let local_only = file.local_only;
    let (path, local_only, converted) = if document {
        let converted = converted_pdf(
            path,
            local_only,
            documents::Priority::Preload,
            cancellation.clone(),
        )
        .await;
        let Ok((pdf, converted)) = converted else {
            return preloaded;
        };
        preloaded.converted = (!had).then(|| pdf.clone());
        (pdf, false, Some(converted))
    } else {
        (path, local_only, None)
    };
    let mut source = Source::new(&path, local_only, converted.as_ref());
    let (drawn, version) = draw_pages(
        path,
        1,
        count.max(1),
        width,
        true,
        local_only,
        converted,
        cancellation,
    )
    .await;
    let Some(pages) = drawn else {
        return preloaded;
    };
    source.version = version;
    keep_pages(file, width, &pages, &source);
    preloaded.drawn = true;
    preloaded
}

/// Reads the text at `path`, rich text with `rich`, for `pane`'s
/// selection `generation` and shows it if that is still the selection;
/// only a plain file, and with `local_only` not on a network file system.
async fn text_page(
    pane: glib::WeakRef<DetailsPane>,
    generation: u64,
    (path, local_only): (std::path::PathBuf, bool),
    rich: bool,
    cancellation: gio::Cancellable,
) {
    let read = gio::spawn_blocking(move || {
        allowed(&path, local_only)
            .then(|| read_text(&path, rich, &cancellation))
            .flatten()
    })
    .await;
    let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) else {
        return;
    };
    match read {
        Ok(Some(text)) => {
            crate::crash_guard::guarded("the Preview pane", || pane.show_text(&text));
        }
        _ => pane.show_no_preview(None),
    }
}

/// Decodes the picture at `path` to fit `edge` device pixels for
/// `pane`'s selection `generation` and shows it if that is still the
/// selection; only a plain file, and with `local_only` not on a network
/// file system.
async fn picture_page(
    pane: glib::WeakRef<DetailsPane>,
    generation: u64,
    file: super::preview_page::PreviewFile,
    edge: i32,
    cancellation: gio::Cancellable,
) {
    let decoded = gio::spawn_blocking(move || {
        decode_picture(&file, edge, edge, &cancellation)
            .ok()
            .map(|picture| (gdk::Texture::for_pixbuf(&picture.pixbuf), picture.upright_width()))
    })
    .await;
    let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) else {
        return;
    };
    match decoded {
        Ok(Some((texture, own_width))) => {
            crate::crash_guard::guarded("the Preview pane", || {
                pane.show_picture(&texture, own_width);
            });
        }
        _ => pane.show_no_preview(None),
    }
}

/// Draws the PDF at `path` page by page for `pane`'s selection
/// `generation`, as `how` says, until it ends, [`PDF_PAGE_LIMIT`]
/// pages or [`PDF_PIXEL_BUDGET`] pixels are shown, or the selection
/// changes; only a plain file, and with `local_only` not on a network
/// file system. A redraw then draws the batches above its first page,
/// nearest first, skips pages drawn at least as wide already, and ends
/// at a batch that fails from its first page up, keeping the pictures
/// shown.
#[expect(
    clippy::too_many_lines,
    reason = "one loop of batches: kept, drawn again or read on"
)]
async fn pdf_pages(
    pane: glib::WeakRef<DetailsPane>,
    generation: u64,
    path: std::path::PathBuf,
    how: Pages,
    cancellation: gio::Cancellable,
) {
    let Pages {
        file,
        local_only,
        width,
        document,
        first: start,
        redraw,
        zoomed,
    } = how;
    let mut pixels = 0_u64;
    let budget = pane
        .upgrade()
        .map_or(PDF_PIXEL_BUDGET, |pane| pane.pixel_budget());
    // The batches from `start` on until the document ends; then, as the
    // pages shown are drawn again, the ones above it, nearest first.
    let mut earlier = (1..start).rev().filter(|page| (page - 1) % PDF_BATCH == 0);
    let mut next = Some(start);
    // Whether a batch was read, the file found plain and allowed: until
    // then, each batch read checks it.
    let mut checked = false;
    let converted = document.as_ref().map(|(_, converted)| converted);
    let mut source = Source::new(&path, local_only, converted);
    // How many pages it has, and their shapes, are asked once the first
    // pages show, by any read while it is not known, a redraw's too
    // ([`ask_page_shapes`]).
    let mut shape_asked = false;
    let shape_path = path.clone();
    let weak = pane.clone();
    // Whether the pages laid out are this document's, as a redraw's are
    // once counted, so the window read around the view is its own: the
    // file before's stay until its first page shows.
    let mut own_shape = redraw
        && pane
            .upgrade()
            .is_some_and(|pane| pane.imp().page_count.get().is_some());
    // The pages around the view, once they are laid out; until then, the
    // first ones within the budget. Found again only after a wait, as the
    // view may have moved meanwhile, not for each batch passed.
    let reading_window = |own_shape: bool| {
        pane.upgrade()
            .filter(|_| own_shape)
            .and_then(|pane| pane.reading_window())
    };
    let mut window = reading_window(own_shape);
    let mut waited = false;
    // A redraw for another width draws again every page that shows a
    // picture, as the budget allows, the window first: which do, from 0.
    let pictured = pane
        .upgrade()
        .filter(|_| redraw)
        .map(|pane| pane.pages_pictured())
        .unwrap_or_default();
    let pictured_end = u32::try_from(
        pictured
            .iter()
            .rposition(|shows| *shows)
            .map_or(0, |index| index + 1),
    )
    .unwrap_or(u32::MAX);
    let has_pictures = |first: u32, last: u32| {
        let index = |page: u32| usize::try_from(page).unwrap_or(1).saturating_sub(1);
        pictured
            .get(index(first)..pictured.len().min(index(last) + 1))
            .is_some_and(|pages| pages.contains(&true))
    };
    // Above the window, the next batch with a picture (from 1), for a
    // redraw; nothing for any other read.
    let next_pictured_above = |first: u32| {
        let below = usize::try_from(first)
            .unwrap_or(1)
            .saturating_sub(1)
            .min(pictured.len());
        let index = pictured[..below].iter().rposition(|shows| *shows)?;
        let page = u32::try_from(index).ok()? + 1;
        Some((page - 1) / PDF_BATCH * PDF_BATCH + 1)
    };
    while let Some(first) = next.take() {
        // Stopped, as the pane goes: nothing after it is read.
        if cancellation.is_cancelled() {
            return;
        }
        #[cfg(test)]
        BATCHES_VISITED.with(|visited| visited.set(visited.get() + 1));
        if std::mem::take(&mut waited) {
            window = reading_window(own_shape);
        }
        let end = window
            .as_ref()
            .map_or(PDF_PAGE_LIMIT, |window| (*window.end()).max(pictured_end));
        if window.is_none() && pixels >= PDF_PIXEL_BUDGET {
            break;
        }
        // A read's first page is drawn alone, to show as soon as it can;
        // the batches after it end where whole batches from the first page
        // do, as a redraw draws them.
        let last = if first == start && !redraw {
            first
        } else {
            (first - 1) / PDF_BATCH * PDF_BATCH + PDF_BATCH
        }
        .min(end);
        // Past the end: the batches above. Outside the window, only
        // pictures drawn again, then the batches on either side.
        if first > end {
            next = (first >= start).then(|| earlier.next()).flatten();
            continue;
        }
        let outside = window
            .as_ref()
            .is_some_and(|window| last < *window.start() || first > *window.end());
        let drawn_again = || redraw && pixels < budget && has_pictures(first, last);
        let failed = || {
            pane.upgrade()
                .is_some_and(|pane| pane.pages_failed(first, last, width))
        };
        if (outside && !drawn_again()) || failed() {
            next = if first >= start {
                Some(last + 1)
            } else if outside {
                // Above the window: only a redraw goes on, to the next
                // batch with a picture.
                next_pictured_above(first)
                    .filter(|_| pixels < budget)
                    .and_then(|batch| earlier.find(|page| *page == batch))
            } else {
                earlier.next()
            };
            continue;
        }
        // On to the page after `last`: above the page a redraw began at,
        // only to the end of its batch.
        let onwards = |last: u32| {
            (last < end && (first >= start || !last.is_multiple_of(PDF_BATCH)))
                .then_some(last.saturating_add(1))
        };
        let mut last = last;
        if redraw {
            let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) else {
                return;
            };
            // Pages drawn for this width already are not drawn again: the
            // batch goes on after them, and ends before the next of them.
            let (count, sharp) = pane.pages_drawn_at_least(first, last, width);
            let asked = last;
            if count > 0 {
                last = first + count - 1;
            }
            if let Some(sharp) = sharp {
                pixels += sharp;
                pane.note_pages_drawn(
                    usize::try_from(first - 1).unwrap_or(usize::MAX),
                    usize::try_from(count).unwrap_or(0),
                    width,
                );
                // The document ends at a batch shown in part.
                let laid_out = u32::try_from(pane.shown_pages().count()).unwrap_or(u32::MAX);
                next = onwards(last)
                    .filter(|_| last == asked || last < laid_out)
                    .or_else(|| earlier.next());
                continue;
            }
            // The others of its batch are drawn, these cannot be.
            if pane.pages_failed(first, last, width) {
                next = onwards(last).or_else(|| earlier.next());
                continue;
            }
        }
        // The first pages, drawn at the pane's own width, are kept and
        // shown from memory; zoomed ones, larger, are neither.
        let keeps = first == 1 && !redraw && !zoomed;
        let kept = keeps.then(|| kept_pages(&file, width)).flatten();
        let check = !checked;
        let (path, cancel) = (path.clone(), cancellation.clone());
        let drawn = if let Some((kept, kept_source)) = kept {
            if source.document.is_none() && !kept_may_show(&pane, generation, &file, &path, local_only).await
            {
                return;
            }
            source = kept_source;
            Some(kept)
        } else {
            let converted = source.document.clone();
            #[cfg(test)]
            ASKED_BATCHES.with_borrow_mut(|batches| batches.push(first));
            let (drawn, version) =
                draw_pages(path, first, last, width, check, local_only, converted, cancel).await;
            checked |= drawn.is_some();
            source.version = version.or(source.version.take());
            if let (true, Some(pages)) = (keeps, &drawn) {
                keep_pages(&file, width, pages, &source);
            }
            drawn
        };
        waited = true;
        let Some(pane) = pane.upgrade().filter(|pane| pane.is_current(generation)) else {
            return;
        };
        // Pages drawn again, or read on after the first ones shown (kept
        // ones too), of a file that changed since those were drawn
        // (replaced with its time and size kept): it is read again from
        // its first page.
        if (redraw || first > 1) && pane.contents().pdf_pages.shows_other_than(&source) {
            forget_kept(&file);
            pane.read_changed_page();
            return;
        }
        let Some(pages) = drawn else {
            if first > 1 || redraw {
                pane.note_pages_failed(first, last, width);
            }
            // Pages drawn again that cannot be keep the pictures they have.
            if first == 1 && !redraw {
                pane.show_no_preview(document.as_ref().map(|(art, _)| *art));
            }
            // None after the first: the document has one page.
            if first > 1 && pane.imp().first_page_alone.replace(false) {
                pane.pages_shown();
                pane.note_page_shapes();
            }
            pane.note_missing_page();
            // Past the document's end, the pages above the one in view
            // are next; a batch that fails from there up ends the redraw.
            next = (first > start).then(|| earlier.next()).flatten();
            continue;
        };
        let shown = usize::try_from(first - 1).unwrap_or(usize::MAX);
        pane.note_pages_drawn(shown, pages.len(), width);
        for (index, page) in pages.iter().enumerate() {
            crate::crash_guard::guarded("the Preview pane", || {
                pane.show_pdf_page(shown.saturating_add(index), page);
            });
            pixels += texture_pixels(page);
        }
        pane.contents().pdf_pages.set_source(source.clone());
        if !zoomed {
            pane.keep_first_pages(&file, width, first, &source);
        }
        pane.imp().first_page_alone.set(first == 1 && last == 1);
        pane.pages_shown();
        #[cfg(test)]
        if redraw {
            REDRAWN_BATCHES.with_borrow_mut(|batches| batches.push(first));
        }
        // The pane may have grown wider while these were drawn.
        if first == start {
            pane.read_page_again_soon();
        }
        // Fewer pages than asked for: the document's end, unless it has more
        // as counted. Pages so large that a batch of them is more than one
        // run gives back are asked for in the next one.
        let drawn_to = first + u32::try_from(pages.len()).unwrap_or(0) - 1;
        let more = pane.imp().page_count.get().is_some_and(|count| count > drawn_to);
        let whole = drawn_to >= last || more;
        // At the document's end all its pages show: their shape is known,
        // before any drawn again for another width.
        if !whole {
            pane.note_page_shapes();
        }
        if let Some(window) = &window {
            pane.shrink_outside(window).await;
        }
        pane.note_missing_page();
        next = onwards(drawn_to).filter(|_| whole).or_else(|| earlier.next());
        drop(pane);
        if !shape_asked {
            shape_asked = true;
            let Some(laid_out) = ask_page_shapes(&weak, generation, &shape_path, &cancellation).await else {
                return;
            };
            own_shape |= laid_out;
        }
    }
    // A read that drew nothing (its pages drawn already) asks too; the
    // pages around the view are then drawn by a read of their own.
    if !shape_asked && ask_page_shapes(&weak, generation, &shape_path, &cancellation).await == Some(true) {
        if let Some(pane) = weak.upgrade() {
            pane.draw_pages_in_view();
        }
    }
}

/// Asks `pdfinfo` how many pages the PDF at `path` has, and on this
/// computer their shapes ([`crate::thumbnails::pdf_shape`]), unless the
/// pane knows already or it could not say for this document, and lays
/// them out ([`DetailsPane::show_page_shapes`]). Whether it laid them
/// out; `None` once the pane shows something else.
async fn ask_page_shapes(
    pane: &glib::WeakRef<DetailsPane>,
    generation: u64,
    path: &Path,
    cancellation: &gio::Cancellable,
) -> Option<bool> {
    let asks = pane.upgrade().is_some_and(|pane| {
        let imp = pane.imp();
        imp.page_count.get().is_none() && !imp.shape_failed.get()
    });
    if !asks {
        return Some(false);
    }
    let (probe, cancel) = (path.to_owned(), cancellation.clone());
    let shape = gio::spawn_blocking(move || {
        #[cfg(test)]
        std::thread::sleep(std::time::Duration::from_millis(
            SHAPE_LATER.load(std::sync::atomic::Ordering::Relaxed),
        ));
        // Pages' sizes are read from a file on this computer only: on a
        // share, the first page's shape stands for them all.
        let sizes = !crate::thumbnails::is_on_network_filesystem(&probe);
        let shape = crate::thumbnails::pdf_shape(&probe, sizes, &cancel);
        #[cfg(test)]
        let shape = shape.filter(|_| !SHAPE_FAILS.load(std::sync::atomic::Ordering::Relaxed));
        #[cfg(test)]
        std::thread::sleep(std::time::Duration::from_millis(
            ANSWER_LATER.load(std::sync::atomic::Ordering::Relaxed),
        ));
        shape
    })
    .await
    .ok()
    .flatten();
    let pane = pane.upgrade().filter(|pane| pane.is_current(generation))?;
    if let Some(shape) = shape {
        pane.show_page_shapes(&shape);
        return Some(true);
    }
    // Cut short by a redraw, it is asked again by that one.
    if !cancellation.is_cancelled() {
        pane.imp().shape_failed.set(true);
    }
    Some(false)
}

/// How often a page that cannot be drawn at a width is read: once, and
/// again on the next rest on it.
const PAGE_TRIES: u8 = 2;

/// `pdfinfo` fails in a test.
#[cfg(test)]
static SHAPE_FAILS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long `pdfinfo` is held back before it starts in a test, in
/// milliseconds: a cancel then stops it.
#[cfg(test)]
static SHAPE_LATER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How long `pdfinfo`'s answer is held back once it has it in a test, in
/// milliseconds: a cancel then comes too late to stop it.
#[cfg(test)]
static ANSWER_LATER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How long pages are held back before they are drawn in a test, in
/// milliseconds.
#[cfg(test)]
static PAGES_LATER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many pixels `texture` has, as [`PDF_PIXEL_BUDGET`] counts them.
fn texture_pixels(texture: &gdk::Texture) -> u64 {
    let size = |side: i32| u64::try_from(side).unwrap_or_default();
    size(texture.width()) * size(texture.height())
}

/// `small` in the place of `page`, the picture it was made of, at that
/// one's size, so the page keeps its shape; no texture itself, so the page
/// is drawn again once it is near the view.
fn small_picture(small: &gdk::Texture, page: &gdk::Texture) -> gdk::Paintable {
    #[expect(clippy::cast_precision_loss, reason = "a page has few pixels")]
    let size = graphene::Size::new(page.width() as f32, page.height() as f32);
    let snapshot = gtk::Snapshot::new();
    snapshot.append_texture(small, &graphene::Rect::new(0.0, 0.0, size.width(), size.height()));
    snapshot
        .to_paintable(Some(&size))
        .unwrap_or_else(|| gdk::Paintable::new_empty(page.width(), page.height()))
}

/// Whether `page` shows a small picture of itself ([`small_picture`]),
/// neither its own nor the empty page laid out in its place.
fn shows_small(page: &gtk::Picture) -> bool {
    page.paintable().is_some_and(|shown| {
        !shown.is::<gdk::Texture>() && shown.type_() != gdk::Paintable::new_empty(1, 1).type_()
    })
}

#[cfg(test)]
thread_local! {
    /// The pixels of pages kept in a test, if fewer.
    static PIXEL_BUDGET: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Pages asked to be drawn wider than this many pixels are not, for tests
/// ([`DetailsPane::fail_pages_wider_than`]).
#[cfg(test)]
static FAILS_WIDER_THAN: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MAX);

#[cfg(test)]
thread_local! {
    /// The first page of each batch of pages drawn again, in turn, for
    /// tests ([`DetailsPane::take_redrawn_batches`]).
    static REDRAWN_BATCHES: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    /// How many batches the reads of pages have looked at, drawn or not,
    /// for tests ([`DetailsPane::take_batches_visited`]).
    static BATCHES_VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The first page of each batch asked of `pdftoppm`, in turn, for
    /// tests ([`DetailsPane::take_asked_batches`]).
    static ASKED_BATCHES: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
impl DetailsPane {
    /// The first page of each batch of pages drawn again for a wider
    /// pane since it was last asked, in the order they were drawn, for
    /// tests.
    pub(in crate::window) fn take_redrawn_batches() -> Vec<u32> {
        REDRAWN_BATCHES.take()
    }

    /// How many batches the reads of pages looked at since last asked,
    /// drawn or not, for tests.
    pub(in crate::window) fn take_batches_visited() -> usize {
        BATCHES_VISITED.take()
    }

    /// The first page of each batch of pages asked to be drawn since
    /// last asked, in turn, for tests.
    pub(in crate::window) fn take_asked_batches() -> Vec<u32> {
        ASKED_BATCHES.take()
    }

    /// Has `pdfinfo` fail, or answer again, for tests.
    pub(in crate::window) fn fail_page_shapes(fails: bool) {
        SHAPE_FAILS.store(fails, std::sync::atomic::Ordering::Relaxed);
    }

    /// Forgets the width the page shown was read for, so the next width
    /// let go of draws it again, even narrower, for tests.
    pub(in crate::window) fn forget_page_read_size(&self) {
        self.imp().page_read_size.set(0);
    }

    /// Has PDF and document pages asked to be drawn wider than `width`
    /// pixels fail, as a page over the drawing limits does, or none with
    /// `None`, for tests.
    pub(in crate::window) fn fail_pages_wider_than(width: Option<i32>) {
        FAILS_WIDER_THAN.store(width.unwrap_or(i32::MAX), std::sync::atomic::Ordering::Relaxed);
    }

    /// Holds every PDF page read back for `wait` before it is drawn, for
    /// tests.
    pub(in crate::window) fn draw_pages_later(wait: std::time::Duration) {
        let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        PAGES_LATER.store(wait, std::sync::atomic::Ordering::Relaxed);
    }

    /// Holds `pdfinfo` back for `wait` before it starts, and its answer
    /// for `answer` once it has it, for tests.
    pub(in crate::window) fn hold_page_shapes(wait: std::time::Duration, answer: std::time::Duration) {
        let millis = |wait: std::time::Duration| u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        SHAPE_LATER.store(millis(wait), std::sync::atomic::Ordering::Relaxed);
        ANSWER_LATER.store(millis(answer), std::sync::atomic::Ordering::Relaxed);
    }

    /// The indices of the pages in view, for tests.
    pub(in crate::window) fn preview_pages_in_view(&self) -> std::ops::Range<usize> {
        self.pages_in_view(0.0)
    }

    /// Keeps at most `pixels` of pages drawn around the view, or the
    /// app's own budget with `None`, for tests.
    pub(in crate::window) fn keep_page_pixels(pixels: Option<u64>) {
        PIXEL_BUDGET.set(pixels);
    }

    /// Whether the page at `index` (from 0) shows its picture, not the
    /// empty page laid out in its place, for tests.
    pub(in crate::window) fn preview_page_drawn(&self, index: usize) -> bool {
        self.shown_pages()
            .nth(index)
            .and_then(|page| page.paintable())
            .is_some_and(|page| page.is::<gdk::Texture>())
    }

    /// Whether the page at `index` (from 0) shows its own picture or a small
    /// one of it, for tests.
    pub(in crate::window) fn preview_page_shows(&self, index: usize) -> bool {
        self.preview_page_drawn(index)
            || self
                .shown_pages()
                .nth(index)
                .is_some_and(|page| shows_small(&page))
    }

    /// The most pixels of pages kept sharp now, for tests.
    pub(in crate::window) fn page_pixels_kept(&self) -> u64 {
        self.pixel_budget()
    }

    /// The ring's tile, shown or waiting, for tests.
    pub(in crate::window) fn ring_tile_widget(&self) -> Option<gtk::Widget> {
        self.imp()
            .ring_tile
            .borrow()
            .as_ref()
            .map(|(_, tile)| tile.clone())
    }

    /// The page the ring's tile is over, once it shows, for tests.
    pub(in crate::window) fn ring_tile_page(&self) -> Option<usize> {
        self.imp()
            .ring_tile
            .borrow()
            .as_ref()
            .filter(|(_, tile)| tile.is_mapped())
            .map(|(index, _)| *index)
    }
}

/// The page of `page`'s file at `uri`, found kept online only as it was
/// to be read: its icon by its name, or the document's own.
fn online_only_page(uri: String, page: PreviewPage) -> super::preview_page::OnlineOnly {
    let art = if let PreviewPage::Document(_, art) = &page {
        *art
    } else {
        let name = gio::File::for_uri(&uri)
            .basename()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        Art::for_file_name(&name)
    };
    super::preview_page::OnlineOnly {
        uri,
        art,
        page: Box::new(page),
    }
}

/// Whether the file at `path` may be read: with `local_only` (network
/// previews off), only when the file system it is on, after its links,
/// is no network one, as its thumbnail ([`crate::thumbnails`]); and
/// never when a cloud client keeps it online only. Blocks.
pub(super) fn allowed(path: &Path, local_only: bool) -> bool {
    // Never a file a cloud client keeps online only, which reading would
    // download, whatever the row said of it (DEV-016).
    (!local_only || !crate::thumbnails::is_on_network_filesystem(path))
        && !crate::online_only::is_online_only_path(path)
}

/// The plain file at `path`, opened for reading: a link is followed, but
/// a pipe or a device is never opened (opening some devices does
/// something, as a tape rewinds), nor waited on when one is swapped in
/// after that check (the open does not block), and it is refused by the
/// opened descriptor's own type, so nothing swapped in is read. Blocks.
fn open_plain_file(path: &Path) -> Option<fs::File> {
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits().cast_signed())
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// The text the Preview pane shows of the file at `path`: its first
/// [`TEXT_LIMIT`] bytes, decoded by [`decode_text`]; `None` for a binary
/// file, one that is not a plain file ([`open_plain_file`]), or a
/// cancelled read. With `rich`, an RTF document's text without its
/// markup ([`rtf_text`]); one that is not RTF after all is read as text.
/// Blocks.
fn read_text(path: &Path, rich: bool, cancellation: &gio::Cancellable) -> Option<String> {
    let file = open_plain_file(path)?;
    let mut bytes = Vec::with_capacity(64 * 1024);
    let mut chunk = vec![0; 64 * 1024];
    let mut reader = file.take(u64::try_from(TEXT_LIMIT).unwrap_or(u64::MAX) + 1);
    loop {
        if cancellation.is_cancelled() {
            return None;
        }
        let read = reader.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
    }
    let truncated = bytes.len() > TEXT_LIMIT;
    bytes.truncate(TEXT_LIMIT);
    if rich && is_rtf(&bytes) {
        return Some(shown_text(&rtf_text(&bytes)));
    }
    decode_text(&bytes, truncated)
}

/// The room `page` is read for in contents `width` by `height` logical
/// pixels, zoomed to `zoom` ([`super::zooming`]): a picture's longest
/// side, as it is decoded to fit that square; a document's width, which
/// its pages are drawn at; nothing for a page that is not read again for a
/// wider pane.
fn page_read_size(page: &PreviewPage, width: i32, height: i32, zoom: f64) -> i32 {
    let room = match page {
        PreviewPage::Picture(_) => width.max(height),
        PreviewPage::Pdf(_) | PreviewPage::Document(..) => width,
        _ => 0,
    };
    zooming::zoomed_pixels(room, zoom, i32::MAX)
}

/// Whether a page read for `read` pixels of room is read again for
/// `room`: once the room is at least [`REDRAW_STEP`] pixels and a tenth
/// larger, so a pane widened by a key's few pixels is not read again
/// each time.
pub(super) fn worth_reading_again(room: i32, read: i32) -> bool {
    room >= read
        .saturating_add(REDRAW_STEP)
        .max(read.saturating_add(read / 10))
}

/// Both panes stream SMB pictures through GIO, without requiring a
/// FUSE export. Local paths keep the plain-file and network checks.
pub(super) fn decode_picture(
    file: &super::preview_page::PreviewFile,
    width: i32,
    height: i32,
    cancellation: &gio::Cancellable,
) -> Result<Decoded, Refusal> {
    if !file.local_only && ox_core::location::is_smb_location(&file.uri) {
        let source = gio::File::for_uri(&file.uri);
        return picture_guard::decode_to_fit(&source, width, height, Limits::DISPLAY, Some(cancellation));
    }
    let path = ox_core::network::local_path(&file.uri)
        .filter(|path| allowed(path, file.local_only))
        .ok_or(Refusal::Unreadable)?;
    let source = open_plain_file(&path).ok_or(Refusal::Unreadable)?;
    picture_guard::decode_file_to_fit(source, width, height, Limits::DISPLAY, Some(cancellation))
}

#[cfg(test)]
mod tests {
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::super::content::{pane_content, PaneFacts};
    use super::super::preview_page::PreviewRules;
    use super::super::{DetailsPane, PaneMode};
    use crate::folder_view::item::FileItem;
    use crate::test_support::harness::{wait_until, Fixture};
    use ox_core::location::LocationContext;

    /// A Preview pane hidden while it reads (closed, or a narrow window)
    /// stops reading, and reads again once it is shown.
    ///
    /// parity: VIEW-070
    #[gtk::test]
    fn a_pane_hidden_while_it_reads_stops_and_reads_again_when_shown() {
        let fixture = Fixture::standard();
        let (window, pane) = preview_pane_with(&fixture, "Notes 2.txt");
        pane.set_visible(true);
        assert!(pane.imp().page_timer.borrow().is_some(), "about to read");

        pane.set_visible(false);

        assert!(pane.imp().page_timer.borrow().is_none(), "the wait is stopped");
        crate::test_support::harness::wait_for(std::time::Duration::from_millis(400));
        assert_eq!(pane.preview_text(), None, "nothing was read for a hidden pane");
        pane.set_visible(true);
        wait_until("the text", || {
            pane.preview_text().as_deref() == Some("Synthetic test data\n")
        });
        window.destroy();
    }

    /// A Preview pane, hidden, in a window of its own, given the content
    /// of the fixture's file `name`.
    fn preview_pane_with(fixture: &Fixture, name: &str) -> (gtk::Window, DetailsPane) {
        let pane: DetailsPane = gtk::glib::Object::new();
        let window = gtk::Window::builder().child(&pane).build();
        window.present();
        pane.set_mode(PaneMode::Preview);
        pane.set_visible(false);
        let mut entry = crate::test_support::file_entry(name);
        entry.uri = fixture.uri_of(name);
        entry.content_type = Some("text/plain".to_owned());
        let selection = [FileItem::new(entry)];
        let locations = LocationContext::default();
        let content = pane_content(&PaneFacts {
            selection: &selection,
            folder_uri: &fixture.uri(),
            folder_item_count: 1,
            locations: &locations,
            network: &[],
            known_folders: &[],
            condensed_dates: false,
            preview_rules: PreviewRules {
                remote: false,
                remote_previews: false,
            },
            previews: crate::thumbnails::PreviewPolicy::default(),
        });
        pane.set_content(&content);
        (window, pane)
    }

    /// A page is read again for a pane at least 32 pixels and a tenth
    /// wider than it was read for, not for an arrow key's few pixels.
    ///
    /// parity: PROP-041
    #[test]
    fn a_page_is_read_again_for_a_clearly_wider_pane() {
        use super::worth_reading_again;
        assert!(!worth_reading_again(248, 238), "an arrow key's 10 pixels");
        assert!(!worth_reading_again(269, 238));
        assert!(worth_reading_again(270, 238));
        assert!(!worth_reading_again(1050, 1000), "32 pixels, not a tenth");
        assert!(worth_reading_again(1100, 1000));
        assert!(worth_reading_again(700, 0), "a page not read yet");
    }

    /// A Preview pane given its content while hidden reads it once it is
    /// shown, without waiting for the window to ask again.
    ///
    /// parity: VIEW-070
    #[gtk::test]
    fn a_pane_shown_again_reads_the_page_it_was_given_while_hidden() {
        let fixture = Fixture::standard();
        let pane: DetailsPane = gtk::glib::Object::new();
        let window = gtk::Window::builder().child(&pane).build();
        window.present();
        pane.set_mode(PaneMode::Preview);
        pane.set_visible(false);
        let mut entry = crate::test_support::file_entry("Notes 2.txt");
        entry.uri = fixture.uri_of("Notes 2.txt");
        entry.content_type = Some("text/plain".to_owned());
        let selection = [FileItem::new(entry)];
        let locations = LocationContext::default();
        let content = pane_content(&PaneFacts {
            selection: &selection,
            folder_uri: &fixture.uri(),
            folder_item_count: 1,
            locations: &locations,
            network: &[],
            known_folders: &[],
            condensed_dates: false,
            preview_rules: PreviewRules {
                remote: false,
                remote_previews: false,
            },
            previews: crate::thumbnails::PreviewPolicy::default(),
        });
        pane.set_content(&content);

        pane.set_visible(true);

        wait_until("the text", || {
            pane.preview_text().as_deref() == Some("Synthetic test data\n")
        });
        window.destroy();
    }

    /// A PDF whose first pages are kept is drawn on, and its kept pages
    /// shown, only while it is a plain file: never once a pipe or a folder
    /// took its place.
    ///
    /// parity: VIEW-086
    #[test]
    fn only_a_plain_file_is_drawn_on_from_its_kept_pages() {
        let folder = tempfile::tempdir().expect("a folder");
        let pdf = folder.path().join("Lease agreement.pdf");
        std::fs::write(&pdf, b"%PDF-1.4\n%%EOF\n").expect("the PDF");
        assert!(super::may_draw(&pdf, true).is_some(), "a plain file");
        let pipe = folder.path().join("Pipe.pdf");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        if made.is_ok_and(|status| status.success()) {
            assert!(super::may_draw(&pipe, true).is_none(), "a pipe");
        }
        let inner = folder.path().join("Folder.pdf");
        std::fs::create_dir(&inner).expect("the folder");
        assert!(super::may_draw(&inner, true).is_none(), "a folder");
        assert!(
            super::may_draw(&folder.path().join("Gone.pdf"), true).is_none(),
            "gone"
        );
    }
}
