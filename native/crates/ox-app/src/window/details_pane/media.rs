// SPDX-License-Identifier: AGPL-3.0-only
//! The content preview of the details pane (PROP-011), as Dolphin's
//! Information panel and Explorer's Preview pane show it: a scaled picture
//! of an image, the thumbnail of another document, and an inline player
//! for audio and video, which never starts on its own. A document's
//! thumbnail is the cached one, or else made as the views make theirs, as
//! Windows' Details pane asks the type's thumbnail handler, where the
//! views' preview settings allow it: never for a file a cloud client keeps
//! online only. An image's
//! dimensions and a recording's length join the Properties rows
//! (PROP-013).
//!
//! Everything is read off the main thread, once the selection has rested
//! for [`MEDIA_SETTLE`], so arrowing through a folder of photos decodes
//! only the one it stops on; a new selection stops the wait and cancels
//! the decoding for the one before, and a preview that still arrives
//! after the selection changed is dropped. Pictures are decoded through
//! [`picture_guard`]: one over its pixel limit, damaged, slow or
//! animated keeps the type icon (an animation shows its first frame), as
//! Explorer's Preview pane does, and a picture too large to preview
//! still lists its dimensions, read from its header.
//!
//! A picture shown stays while the next item's picture is decoded, so
//! moving between pictures never flashes the type icon between them; the
//! next item's art takes its place once [`preview_loading::HOLD`] has
//! passed without it since the picture first went out of date, or at
//! once when the next item has no picture, and a ring on a tile shows
//! over it while an image still loads after [`preview_loading::RING_AFTER`]
//! (#77). A player stops at once.

use std::path::PathBuf;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use ox_core::entry::{thumbnail_path, ThumbnailFlavor, THUMBNAIL_ATTRIBUTES};

use super::content::MediaPreview;
use super::DetailsPane;
use crate::folder_view::cells::CUSTOM_ICON;
use crate::picture_guard::{self, Limits, Refusal};
use crate::window::preview_loading;
use crate::window::preview_zoom::ZoomPaintable;

/// How long the selection rests before its content preview is read: as
/// long as the Preview pane's pages wait, short enough not to be seen.
const MEDIA_SETTLE: std::time::Duration = std::time::Duration::from_millis(90);

/// A picture the pane decodes for its preview area: the image at `path`,
/// else the cached thumbnail of the item at `uri`, else the picture at
/// `fallback`; an image's own size joins the rows with
/// `names_dimensions`, and `cancellation` stops the decoding once the
/// selection moved on.
struct PictureRequest {
    path: Option<PathBuf>,
    uri: Option<String>,
    fallback: Option<PathBuf>,
    names_dimensions: bool,
    cancellation: gio::Cancellable,
}

/// Images larger than this are not decoded for the pane.
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
/// The art above the desktop's controls of an audio file.
pub(super) const AUDIO_ART_SIZE: i32 = 64;
/// The largest picture or player the preview area holds: the width of
/// the widest pane inside its padding, and a height that leaves room for
/// the Details rows, as Windows' pane does, until the user moves the
/// divider under the preview ([`super::preview_divider`]).
pub(super) const PREVIEW_WIDTH: i32 = super::PANE_WIDTH - 1;
pub(super) const PREVIEW_HEIGHT: i32 = 180;

impl DetailsPane {
    /// Shows `media` in the preview area, or the item's art without one.
    /// The same media as before stays as it is, so a player keeps playing
    /// and a picture is not decoded again when the pane is redrawn for
    /// another reason; nothing is read while the pane is hidden.
    pub(super) fn show_media(&self, media: Option<&MediaPreview>) {
        let imp = self.imp();
        let media = media.filter(|_| self.is_visible());
        if imp.shown_media.borrow().as_ref() == media {
            // The rows it found stay with the Details rows.
            return;
        }
        imp.shown_media.replace(media.cloned());
        if !imp.media_rows.borrow().is_empty() {
            imp.media_rows.borrow_mut().clear();
            self.redraw_properties();
        }
        let generation = imp.media_generation.get().wrapping_add(1);
        imp.media_generation.set(generation);
        // The selection changed: the player of the last recording is
        // stopped and dropped before anything else is shown, and what was
        // being read for it stops.
        self.stop_media_reading();
        self.stop_player();
        if matches!(media, Some(MediaPreview::Image { .. })) {
            self.ring_over_art_later(generation);
        }
        // A picture stays until the next one is decoded, or for a moment
        // ([`Self::keep_picture`]); anything else gives way to the
        // item's art at once.
        let next_is_picture = media.is_some_and(|media| !matches!(media, MediaPreview::Recording { .. }));
        if !(next_is_picture && self.shows_picture()) {
            self.set_preview_widget(None);
        }
        let Some(media) = media.cloned() else {
            return;
        };
        if self.shows_picture() {
            self.keep_picture();
        }
        // Read only once the selection rests, as the Preview pane's pages
        // are: arrowing through a folder of large photos decodes only the
        // one it stops on, not each one passed on the way.
        let cancellation = gio::Cancellable::new();
        imp.media_cancellation.replace(Some(cancellation.clone()));
        let pane = self.downgrade();
        let timer = glib::timeout_add_local_once(MEDIA_SETTLE, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            pane.imp().media_timer.replace(None);
            if pane.imp().media_generation.get() == generation {
                pane.read_media(generation, &media, &cancellation);
            }
        });
        imp.media_timer.replace(Some(timer));
    }

    /// Reads `media`, the content preview of `generation`'s selection.
    fn read_media(&self, generation: u64, media: &MediaPreview, cancellation: &gio::Cancellable) {
        #[cfg(test)]
        self.imp().media_reads.set(self.imp().media_reads.get() + 1);
        let picture = |path, uri, fallback, names_dimensions| PictureRequest {
            path,
            uri,
            fallback,
            names_dimensions,
            cancellation: cancellation.clone(),
        };
        match media {
            MediaPreview::Image { path, size } if *size <= MAX_IMAGE_BYTES => {
                self.load_picture(generation, picture(Some(path.clone()), None, None, true));
            }
            // Too many bytes to decode for the pane: the thumbnail the
            // views made of it, when there is one, as for a document.
            MediaPreview::Image { path, .. } => {
                let uri = gio::File::for_path(path).uri().to_string();
                self.load_picture(generation, picture(None, Some(uri), None, false));
            }
            MediaPreview::Document {
                uri,
                chosen,
                thumbnail,
            } => {
                let chosen = chosen.as_deref().and_then(local_picture_path);
                let request = picture(None, Some(uri.clone()), chosen, false);
                match thumbnail {
                    Some(thumbnail) => self.load_or_make_thumbnail(generation, request, thumbnail.clone()),
                    None => self.load_picture(generation, request),
                }
            }
            MediaPreview::Folder { uri, chosen } => {
                self.load_folder_picture(generation, uri.clone(), chosen.clone(), cancellation.clone());
            }
            MediaPreview::Recording { uri, local_only, .. } => {
                self.load_player(generation, uri.clone(), *local_only);
            }
        }
    }

    /// Stops the wait for the selection to rest and the read of the
    /// content preview shown.
    pub(super) fn stop_media_reading(&self) {
        let imp = self.imp();
        self.take_art_ring_away();
        if let Some(timer) = imp.media_timer.take() {
            timer.remove();
        }
        // A thumbnail being made for it stops waiting for its turn.
        if let Some(making) = imp.thumbnail_making.take() {
            making.abort();
        }
        if let Some(cancellation) = imp.media_cancellation.take() {
            cancellation.cancel();
        }
    }

    /// Whether the pane shows the content preview of the item at `uri`,
    /// for tests.
    #[cfg(test)]
    pub(in crate::window) fn shows_media_of(&self, uri: &str) -> bool {
        self.imp()
            .shown_media
            .borrow()
            .as_ref()
            .is_some_and(|media| media.is_of(uri))
    }

    /// The size of the picture of the content shown under the preview,
    /// as decoded, for tests; none while the picture of the item before
    /// is kept.
    #[cfg(test)]
    pub(in crate::window) fn shown_picture_size(&self) -> Option<(i32, i32)> {
        let shown = self
            .imp()
            .preview_area
            .center_widget()
            .filter(|_| !self.picture_outdated())?;
        let paintable = shown.downcast::<gtk::Picture>().ok()?.paintable()?;
        Some((paintable.intrinsic_width(), paintable.intrinsic_height()))
    }

    /// How wide the picture of the content under the preview is drawn,
    /// for tests.
    #[cfg(test)]
    pub(in crate::window) fn shown_picture_width(&self) -> Option<i32> {
        let shown = self.imp().preview_area.center_widget()?;
        Some(shown.downcast::<gtk::Picture>().ok()?.width())
    }

    /// How many content previews the pane has read, for tests.
    #[cfg(test)]
    pub(in crate::window) fn media_reads(&self) -> u32 {
        self.imp().media_reads.get()
    }

    /// Whether the preview area shows a picture of the content.
    fn shows_picture(&self) -> bool {
        self.imp()
            .preview_area
            .center_widget()
            .is_some_and(|shown| shown.has_css_class("detail-picture"))
    }

    /// Keeps the picture shown, of the item before, while the picture of
    /// the next item is decoded: it gives way to the item's art if none
    /// is shown once [`preview_loading::HOLD`] has passed since it first
    /// went out of date, however often the selection changed since, or
    /// the decoding finds none ([`Self::drop_outdated_picture`]).
    fn keep_picture(&self) {
        let imp = self.imp();
        if imp.picture_outdated.replace(true) && imp.picture_outdated_timer.borrow().is_some() {
            return;
        }
        let pane = self.downgrade();
        let timer = glib::timeout_add_local_once(preview_loading::HOLD, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            pane.imp().picture_outdated_timer.replace(None);
            pane.drop_outdated_picture();
        });
        imp.picture_outdated_timer.replace(Some(timer));
    }

    /// Puts a ring on a tile over the art once the image of `generation`
    /// has loaded for [`preview_loading::RING_AFTER`] (#77).
    fn ring_over_art_later(&self, generation: u64) {
        let pane = self.downgrade();
        let timer = glib::timeout_add_local_once(preview_loading::RING_AFTER, move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            let imp = pane.imp();
            imp.art_ring_timer.replace(None);
            if imp.media_generation.get() != generation
                || (pane.shows_picture() && !imp.picture_outdated.get())
            {
                return;
            }
            let ring = preview_loading::ring_tile();
            imp.preview_room.add_overlay(&ring);
            imp.art_ring.replace(Some(ring));
        });
        self.imp().art_ring_timer.replace(Some(timer));
    }

    /// Takes the ring over the art away, and stops waiting to show it.
    fn take_art_ring_away(&self) {
        let imp = self.imp();
        if let Some(timer) = imp.art_ring_timer.take() {
            timer.remove();
        }
        if let Some(ring) = imp.art_ring.take() {
            imp.preview_room.remove_overlay(&ring);
        }
    }

    /// Shows the item's art in place of the picture of the item before,
    /// if that one still shows.
    fn drop_outdated_picture(&self) {
        if self.imp().picture_outdated.get() {
            self.set_preview_widget(None);
        }
    }

    /// Whether the preview area still shows the picture of the item
    /// before, for tests.
    #[cfg(test)]
    pub(in crate::window) fn picture_outdated(&self) -> bool {
        self.imp().picture_outdated.get()
    }

    /// Puts `widget` in the preview area in place of the art, or the art
    /// back for `None`.
    pub(super) fn set_preview_widget(&self, widget: Option<&gtk::Widget>) {
        let imp = self.imp();
        imp.picture_outdated.set(false);
        if let Some(timer) = imp.picture_outdated_timer.take() {
            timer.remove();
        }
        let art = imp.preview.upcast_ref::<gtk::Widget>();
        let widget = widget.unwrap_or(art);
        // A recording's compact bar goes with its player.
        let keeps_bar = imp
            .media_bar
            .borrow()
            .as_ref()
            .is_some_and(|bar| bar.widget().is_ancestor(widget));
        if !keeps_bar {
            imp.media_bar.replace(None);
        }
        // The picture zoomed, if any, is gone.
        self.stop_zooming_in(&*imp.preview_area);
        if imp.preview_area.center_widget().as_ref() != Some(widget) {
            imp.preview_area.set_center_widget(Some(widget));
        }
        // In the middle of the preview's box, as Windows 11 centers it.
        widget.set_valign(gtk::Align::Center);
        // A picture of the content takes the height its shape needs; the
        // art keeps the area's own height.
        let is_picture = widget.is::<gtk::Picture>();
        crate::window::widget_tree::toggle_class(&*imp.preview_area, "has-picture", is_picture);
        // A recording over its bar fills the box, as tall as it needs.
        let has_bar = imp.media_bar.borrow().is_some();
        crate::window::widget_tree::toggle_class(&*imp.preview_area, "has-player", has_bar);
        if has_bar {
            widget.set_valign(gtk::Align::Fill);
        }
    }

    /// Reads the picture of the folder at `uri` ([`folder_picture`]) and
    /// shows it, or else the picture `chosen` for folders in File icons
    /// (LOOK-029), if the selection is still `generation`'s; the folder
    /// keeps its art without either.
    fn load_folder_picture(
        &self,
        generation: u64,
        uri: String,
        chosen: Option<String>,
        cancellation: gio::Cancellable,
    ) {
        let pane = self.downgrade();
        glib::spawn_future_local(async move {
            let picture = folder_picture(&uri).await;
            let Some(pane) = pane.upgrade() else {
                return;
            };
            let path = picture
                .and_then(|picture| local_picture_path(&picture))
                .or_else(|| chosen.as_deref().and_then(local_picture_path));
            if pane.imp().media_generation.get() != generation {
                return;
            }
            if path.is_none() {
                pane.drop_outdated_picture();
                return;
            }
            pane.load_picture(
                generation,
                PictureRequest {
                    path,
                    uri: None,
                    fallback: None,
                    names_dimensions: false,
                    cancellation,
                },
            );
        });
    }

    /// Reads again the picture of the item at `uri`, if the pane shows
    /// it: its custom icon or folder picture changed. True when it did.
    /// Reads the picture of the folder the pane shows again, as after
    /// "Keep custom folder icons in the folder" changed what it is.
    pub(in crate::window) fn reread_shown_folder(&self) {
        let imp = self.imp();
        let is_folder = matches!(*imp.shown_media.borrow(), Some(MediaPreview::Folder { .. }));
        if is_folder {
            let shown = imp.shown_media.take();
            self.show_media(shown.as_ref());
        }
    }

    /// Reads again the thumbnail of the item at `uri` that the app just
    /// wrote into the shared cache, if the pane shows the item by its
    /// cached thumbnail (a document, or an image too large to decode): a
    /// PDF selected as its folder opens is shown before its row in
    /// Details has its page made, and would keep its icon until selected
    /// again.
    pub(super) fn show_new_thumbnail_of(&self, uri: &str) {
        let by_thumbnail = match &*self.imp().shown_media.borrow() {
            Some(MediaPreview::Document { uri: shown, .. }) => shown == uri && !self.makes_thumbnail(),
            Some(media @ MediaPreview::Image { size, .. }) => *size > MAX_IMAGE_BYTES && media.is_of(uri),
            _ => false,
        };
        if by_thumbnail {
            self.reread_picture_of(uri);
        }
    }

    pub(in crate::window) fn reread_picture_of(&self, uri: &str) -> bool {
        let imp = self.imp();
        let shown = imp.shown_media.borrow().clone();
        let Some(media) = shown.filter(|media| media.is_of(uri)) else {
            return false;
        };
        imp.shown_media.replace(None);
        self.show_media(Some(&media));
        true
    }

    /// Decodes `request`'s picture scaled to the preview area, and shows
    /// it if the selection is still `generation`'s; an image's own size,
    /// from its header, joins the rows when the request names it.
    fn load_picture(&self, generation: u64, request: PictureRequest) {
        let PictureRequest {
            path,
            uri,
            fallback,
            names_dimensions,
            cancellation,
        } = request;
        let pane = self.downgrade();
        let is_image = names_dimensions;
        let scale = self.scale_factor().max(1);
        // As tall as the preview's room now, so a picture is never drawn
        // larger than it was decoded.
        let room = self.picture_room();
        // And as wide as the pane now, so a wider pane is not drawn from
        // a smaller picture.
        let shown_width = self.picture_width();
        // An image zoomed is decoded larger, so it is drawn sharp
        // ([`super::zooming`]).
        let zoom = self.picture_zoom();
        let zoomed = move |pixels: i32| super::zooming::zoomed_picture_pixels(pixels, zoom);
        glib::spawn_future_local(async move {
            let decoded = gio::spawn_blocking(move || {
                // A file of the item's own (an image, a folder's picture)
                // may be as large as a picture shown in the app; one from
                // the thumbnail cache no larger than a thumbnail.
                // Never the item's own file while a cloud client keeps it
                // online only, which reading would download (DEV-016): its
                // thumbnail made before, if any, is drawn instead.
                let path = path.filter(|path| !crate::online_only::is_online_only_path(path));
                let (path, limits) = match path {
                    Some(path) => (path, Limits::DISPLAY),
                    None => match uri.as_deref().and_then(cached_thumbnail) {
                        Some(thumbnail) => (thumbnail, Limits::THUMBNAIL_FILE),
                        None => (fallback?, Limits::DISPLAY),
                    },
                };
                let preview = (zoomed(shown_width * scale), zoomed(room * scale));
                let file = gio::File::for_path(&path);
                match picture_guard::decode_to_fit(&file, preview.0, preview.1, limits, Some(&cancellation)) {
                    Ok(picture) => Some((
                        Some(gdk::Texture::for_pixbuf(&picture.pixbuf)),
                        (picture.width, picture.height),
                        picture.upright_width(),
                    )),
                    // Too large to decode: the thumbnail a desktop
                    // thumbnailer made of it for the views, when there is
                    // one, else the type icon; the header's size is still
                    // listed.
                    Err(Refusal::TooLarge { width, height }) if width > 0 && height > 0 => {
                        let thumbnail = cached_thumbnail(&file.uri()).and_then(|thumbnail| {
                            let file = gio::File::for_path(thumbnail);
                            picture_guard::decode_to_fit(
                                &file,
                                preview.0,
                                preview.1,
                                Limits::THUMBNAIL_FILE,
                                Some(&cancellation),
                            )
                            .ok()
                        });
                        // Drawn from a thumbnail, whose own size is not the
                        // picture's.
                        Some((
                            thumbnail.map(|thumbnail| gdk::Texture::for_pixbuf(&thumbnail.pixbuf)),
                            (width, height),
                            0,
                        ))
                    }
                    Err(_) => None,
                }
            })
            .await;
            let Some(pane) = pane.upgrade() else {
                return;
            };
            if pane.imp().media_generation.get() != generation {
                return;
            }
            pane.take_art_ring_away();
            let Ok(Some((texture, size, own_width))) = decoded else {
                pane.drop_outdated_picture();
                return;
            };
            if is_image {
                pane.add_media_property(
                    "Dimensions",
                    ox_core::i18n::format_message(
                        "{width} × {height} pixels",
                        &[("width", &size.0.to_string()), ("height", &size.1.to_string())],
                    ),
                );
            }
            let Some(texture) = texture else {
                pane.drop_outdated_picture();
                return;
            };
            pane.imp().decoded_zoom.set(zoom);
            pane.imp().own_width.set(if is_image { own_width } else { 0 });
            pane.show_content_picture(&texture, room, shown_width);
        });
    }

    /// Shows `texture`, a picture of the content decoded for a preview
    /// `room` pixels tall and `shown_width` wide, in the preview area.
    fn show_content_picture(&self, texture: &gdk::Texture, room: i32, shown_width: i32) {
        self.imp().decoded_room.set(room);
        self.imp().decoded_width.set(shown_width);
        let picture = gtk::Picture::for_paintable(&ZoomPaintable::new(texture));
        picture.set_can_shrink(true);
        picture.set_hexpand(true);
        self.fit_picture(&picture);
        picture.add_css_class("detail-picture");
        picture.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::gettext(
            "Preview",
        ))]);
        self.set_preview_widget(Some(picture.upcast_ref()));
        // An image zooms; a document's thumbnail or a folder's picture
        // does not.
        if matches!(*self.imp().shown_media.borrow(), Some(MediaPreview::Image { .. })) {
            self.zoom_picture(&picture);
        }
        // The divider or the pane's edge moved while it was decoded:
        // read it again for the room it has now.
        self.read_picture_again();
    }

    /// Shows the document of `request` by its cached thumbnail, as
    /// [`Self::load_picture`] does, or, when the cache has none, by the
    /// thumbnail `thumbnail` asks to be made at the preview's size, as
    /// the views make theirs ([`crate::thumbnails::preview`]), if the
    /// selection is still `generation`'s; else by the picture chosen for
    /// its kind, or its art.
    fn load_or_make_thumbnail(
        &self,
        generation: u64,
        request: PictureRequest,
        thumbnail: crate::thumbnails::PreviewRequest,
    ) {
        let pane = self.downgrade();
        let scale = self.scale_factor().max(1);
        let room = self.picture_room();
        let shown_width = self.picture_width();
        let uri = request.uri.clone().unwrap_or_default();
        let making = glib::spawn_future_local(async move {
            let cached = gio::spawn_blocking(move || cached_thumbnail(&uri).is_some())
                .await
                .unwrap_or(false);
            let current = |pane: &DetailsPane| pane.imp().media_generation.get() == generation;
            if cached {
                if let Some(pane) = pane.upgrade().filter(current) {
                    pane.imp().thumbnail_making.take();
                    pane.load_picture(generation, request);
                }
                return;
            }
            // A large thumbnail of the shared cache fills the usual pane; a
            // wider one draws it a little larger rather than make one four
            // times its size.
            let pixels = shown_width.max(room).min(ThumbnailFlavor::Large.pixels()) * scale;
            let made =
                crate::thumbnails::preview(crate::thumbnails::PreviewRequest { pixels, ..thumbnail }).await;
            let Some(pane) = pane.upgrade().filter(current) else {
                return;
            };
            pane.imp().thumbnail_making.take();
            match made {
                Some(texture) => {
                    pane.imp().own_width.set(0);
                    pane.show_content_picture(&texture, room, shown_width);
                }
                // None made: the picture chosen for its kind, if any.
                None if request.fallback.is_some() => {
                    pane.load_picture(generation, PictureRequest { uri: None, ..request });
                }
                None => pane.drop_outdated_picture(),
            }
        });
        self.imp().thumbnail_making.replace(Some(making));
    }

    /// Whether a thumbnail is being made for the document shown.
    fn makes_thumbnail(&self) -> bool {
        self.imp().thumbnail_making.borrow().is_some()
    }

    /// Sizes `picture`, a picture of the content, for the preview: edge to
    /// edge across the pane, as Windows 11 draws an image's preview, as
    /// tall as the pane's width (inside its border) needs for the
    /// picture's shape, so filling it crops nothing but a rounding pixel;
    /// at most [`Self::picture_room`] tall, inside Windows' bands.
    pub(super) fn fit_picture(&self, picture: &gtk::Picture) {
        let Some(paintable) = picture.paintable() else {
            return;
        };
        let width = self.picture_width();
        let room = self.picture_room();
        let height = preview_height_at(
            width,
            paintable.intrinsic_width(),
            paintable.intrinsic_height(),
            room,
        );
        // A picture taller than the preview's room is shown whole,
        // narrower, rather than cropped.
        let fits = height < room;
        picture.set_content_fit(if fits {
            gtk::ContentFit::Cover
        } else {
            gtk::ContentFit::Contain
        });
        // The pane's whole width, not the decoded picture's; in a pane the
        // user widened, by expanding across it, as a request would keep the
        // window from narrowing.
        let across = fits && self.chosen_width().is_none();
        picture.set_size_request(if across { width } else { -1 }, height);
        // With a height the user chose, the bands are the picture's own,
        // inside that height, rather than the preview's padding.
        let chosen = self.preview_height().is_some();
        picture.set_margin_top(if chosen {
            super::preview_divider::PICTURE_BAND_ABOVE
        } else {
            0
        });
        picture.set_margin_bottom(if chosen {
            super::preview_divider::PICTURE_BAND_BELOW
        } else {
            0
        });
    }

    /// How wide a picture of the content is drawn: across the pane inside
    /// its border, less the rounding pixel it always kept, at the width the
    /// window gives the pane or is about to, so a picture never holds the
    /// pane at its old width.
    pub(super) fn picture_width(&self) -> i32 {
        let inside = match self.target_width() {
            asked if asked > 0 => asked - super::PANE_BORDER,
            _ => self.width(),
        };
        match inside - 1 {
            shown if shown > 1 => shown,
            _ => PREVIEW_WIDTH,
        }
    }

    /// Decodes the picture shown again when the preview's room changed
    /// since it was decoded, or the pane grew wider than it was decoded
    /// for, so a larger preview is not drawn from a smaller picture, and
    /// the preview as tall as its content needs looks as it did. Not while
    /// the pane's edge is dragged: it is read once the edge is let go. The
    /// picture shown stays until the new one is read.
    pub(super) fn read_picture_again(&self) {
        let imp = self.imp();
        let shows_picture = self.shows_picture() && !imp.picture_outdated.get();
        let same_room = imp.decoded_room.get() == self.picture_room()
            && imp.decoded_width.get() >= self.picture_width()
            && imp.decoded_zoom.get().max(1.0) >= self.picture_zoom();
        if !shows_picture || same_room || imp.width_drag.get().is_some() {
            return;
        }
        let media = imp.shown_media.borrow().clone();
        let Some(media) = media.filter(|media| !matches!(media, MediaPreview::Recording { .. })) else {
            return;
        };
        self.stop_media_reading();
        let cancellation = gio::Cancellable::new();
        imp.media_cancellation.replace(Some(cancellation.clone()));
        self.read_media(imp.media_generation.get(), &media, &cancellation);
    }

    /// Finds the path of the recording at `uri` off the main thread, as
    /// the Preview pane's pages find theirs (a share's through its mount,
    /// and with `local_only` none on a network file system), and shows its
    /// player if the selection is still `generation`'s; the item keeps its
    /// art without one.
    fn load_player(&self, generation: u64, uri: String, local_only: bool) {
        let pane = self.downgrade();
        glib::spawn_future_local(async move {
            let source = uri.clone();
            let path = gio::spawn_blocking(move || {
                ox_core::network::local_path(&uri).filter(|path| super::contents::allowed(path, local_only))
            })
            .await
            .ok()
            .flatten();
            let Some(pane) = pane.upgrade() else {
                return;
            };
            if let Some(path) = path.filter(|_| pane.imp().media_generation.get() == generation) {
                pane.show_player(&path, source);
            }
        });
    }
}

impl DetailsPane {
    /// Adds the row `name` that the media shown says, unless the reader
    /// gave it already, and keeps it for when the rows are drawn again.
    pub(in crate::window) fn add_media_property(&self, name: &'static str, value: String) {
        {
            let mut rows = self.imp().media_rows.borrow_mut();
            // A picture read again at another size names its size again.
            if rows.iter().any(|(shown, said)| *shown == name && *said == value) {
                return;
            }
            rows.retain(|(shown, _)| *shown != name);
            rows.push((name, value));
        }
        self.redraw_properties();
    }
}

/// The picture the pane shows for the local folder at `uri` in place of
/// its art, as Windows' Details pane shows a customized folder: its
/// custom icon (PROP-016, `metadata::custom-icon`, which the file list
/// draws too), read at low priority.
///
/// Shared hook (PROP-037): the Customize tab's folder picture, read by
/// `folder_view::cells::folder_picture_of` on the customize-tab branch,
/// comes first once both branches are merged:
/// `if let Some(picture) = folder_picture_of(uri).await { return Some(picture); }`.
/// Both are announced the same way: OK or Apply on the Customize tab
/// calls `BrowserWindow::refresh_item_icon` in every window, which has
/// the pane read its picture again ([`DetailsPane::reread_picture_of`]).
///
/// After it, with "Keep custom folder icons in the folder" on, the icon
/// the folder's `.directory` names, as the file list draws it.
async fn folder_picture(uri: &str) -> Option<String> {
    let own = gio::File::for_uri(uri)
        .query_info_future(CUSTOM_ICON, gio::FileQueryInfoFlags::NONE, glib::Priority::LOW)
        .await
        .ok()
        .and_then(|info| info.attribute_string(CUSTOM_ICON))
        .filter(|picture| !picture.is_empty())
        .map(|picture| picture.to_string());
    match own {
        Some(picture) => Some(picture),
        None => crate::folder_view::directory_icon::icon_uri(uri).await,
    }
}

/// The local file a picture's location names: a `file:` URI or a path.
fn local_picture_path(picture: &str) -> Option<PathBuf> {
    if picture.starts_with('/') {
        return Some(PathBuf::from(picture));
    }
    gio::File::for_uri(picture)
        .path()
        .filter(|_| picture.starts_with("file:"))
}

/// The valid cached thumbnail of the item at `uri`.
fn cached_thumbnail(uri: &str) -> Option<PathBuf> {
    let info = gio::File::for_uri(uri)
        .query_info(
            THUMBNAIL_ATTRIBUTES,
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()?;
    thumbnail_path(&info)
}

/// The height of a picture `width` by `height` pixels shown as wide as
/// the preview allows, at most [`PREVIEW_HEIGHT`]: a wide photo takes no
/// more room than it needs, as in Windows' pane.
#[cfg(test)]
fn preview_height(width: i32, height: i32) -> i32 {
    preview_height_at(PREVIEW_WIDTH, width, height, PREVIEW_HEIGHT)
}

/// The height of a picture `width` by `height` pixels shown `shown`
/// pixels wide, at most `room`.
pub(super) fn preview_height_at(shown: i32, width: i32, height: i32, room: i32) -> i32 {
    if width <= 0 || height <= 0 {
        return room;
    }
    let scaled = i64::from(shown) * i64::from(height) / i64::from(width);
    i32::try_from(scaled.clamp(1, i64::from(room))).unwrap_or(room)
}

/// A length in microseconds as `1:02:03` or `2:03`.
pub(super) fn length_text(micros: i64) -> String {
    let seconds = micros / 1_000_000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_as_tall_as_its_shape_needs() {
        assert_eq!(preview_height(4000, 3000), PREVIEW_HEIGHT);
        assert_eq!(preview_height(320, 200), 163);
        assert_eq!(
            preview_height(1000, 3000),
            PREVIEW_HEIGHT,
            "a tall picture is held"
        );
        assert_eq!(preview_height(0, 0), PREVIEW_HEIGHT);
    }

    #[test]
    fn a_length_reads_as_a_clock() {
        assert_eq!(length_text(125_000_000), "2:05");
        assert_eq!(length_text(3_723_000_000), "1:02:03");
    }
}
