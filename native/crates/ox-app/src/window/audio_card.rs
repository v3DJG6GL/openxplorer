// SPDX-License-Identifier: AGPL-3.0-only
//! What a song shows over its controls (#40, #43): its cover, or its
//! type's icon without one, with its title, artists and album, under each
//! other in Quick preview and side by side in the panes. The title is the
//! file's name until the metadata reader ([`crate::media_details`]) names
//! another. The cover is the file's thumbnail, made in its sandbox and
//! kept in the shared cache as the folder views' are, where their preview
//! settings allow it ([`crate::thumbnails`]).

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use crate::icons::{Art, ArtImage};
use crate::thumbnails::PreviewRequest;

/// The cover's side in Quick preview, and in the panes.
const LARGE_COVER: i32 = 160;
const COMPACT_COVER: i32 = 72;

/// A song's cover and texts.
#[derive(Debug, Clone)]
pub(super) struct AudioCard {
    widget: gtk::Box,
    side: i32,
    title: gtk::Label,
    artists: gtk::Label,
    album: gtk::Label,
}

impl AudioCard {
    /// The song named `name`, a file's, under each other.
    pub(super) fn large(art: Art, name: &str) -> Self {
        let card = Self::new(art, name, LARGE_COVER, gtk::Orientation::Vertical);
        for label in [&card.title, &card.artists, &card.album] {
            label.set_justify(gtk::Justification::Center);
        }
        card.widget.set_valign(gtk::Align::Center);
        card.widget.set_vexpand(true);
        card
    }

    /// The song named `name`, a file's, side by side.
    pub(super) fn compact(art: Art, name: &str) -> Self {
        let card = Self::new(art, name, COMPACT_COVER, gtk::Orientation::Horizontal);
        for label in [&card.title, &card.artists, &card.album] {
            label.set_xalign(0.0);
        }
        card.widget.add_css_class("compact");
        card
    }

    fn new(art: Art, name: &str, side: i32, orientation: gtk::Orientation) -> Self {
        let label = |class: &str, text: &str| {
            gtk::Label::builder()
                .label(text)
                .visible(!text.is_empty())
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes([class])
                .build()
        };
        let stem = std::path::Path::new(name)
            .file_stem()
            .map_or_else(|| name.into(), std::ffi::OsStr::to_string_lossy);
        let title = label("audio-title", &stem);
        let artists = label("audio-text", "");
        let album = label("audio-text", "");
        let texts = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .build();
        for text in [&title, &artists, &album] {
            texts.append(text);
        }
        let widget = gtk::Box::builder()
            .orientation(orientation)
            .hexpand(true)
            .css_classes(["audio-card"])
            .build();
        widget.append(&ArtImage::new(art, side));
        widget.append(&texts);
        Self {
            widget,
            side,
            title,
            artists,
            album,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Shows the song's own title, artists and album, those it has.
    pub(super) fn set_texts(&self, title: Option<&str>, artists: Option<&str>, album: Option<&str>) {
        if let Some(title) = title.filter(|title| !title.is_empty()) {
            self.title.set_text(title);
        }
        for (label, text) in [(&self.artists, artists), (&self.album, album)] {
            label.set_text(text.unwrap_or_default());
            label.set_visible(!label.text().is_empty());
        }
    }

    /// Shows the cover `request` asks for, once it is read or made; the
    /// icon stays without one.
    pub(super) fn show_cover(&self, request: Option<PreviewRequest>) {
        let Some(request) = request else {
            return;
        };
        let pixels = self.side * self.widget.scale_factor().max(1);
        let card = self.clone();
        let widget = self.widget.downgrade();
        glib::spawn_future_local(async move {
            let cover = crate::thumbnails::preview(PreviewRequest { pixels, ..request }).await;
            // Not once another item shows.
            if let Some(cover) =
                cover.filter(|_| widget.upgrade().is_some_and(|widget| widget.root().is_some()))
            {
                card.set_cover(&cover);
            }
        });
    }

    /// Puts `cover` in the icon's place, a square of the same size.
    fn set_cover(&self, cover: &gdk::Texture) {
        let picture = gtk::Picture::builder()
            .paintable(cover)
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        // The square alone says how large it is, not the cover's pixels.
        let square = gtk::Box::builder()
            .width_request(self.side)
            .height_request(self.side)
            .build();
        let shown = gtk::Overlay::builder()
            .child(&square)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["audio-cover"])
            .build();
        shown.add_overlay(&picture);
        if let Some(before) = self.widget.first_child() {
            self.widget.remove(&before);
        }
        self.widget.prepend(&shown);
    }

    /// The title, artists and album shown, and whether a cover is, for
    /// tests.
    #[cfg(test)]
    pub(super) fn shown(&self) -> (Vec<String>, bool) {
        let texts = [&self.title, &self.artists, &self.album]
            .into_iter()
            .filter(|label| label.is_visible())
            .map(|label| label.text().to_string())
            .collect();
        let cover = self
            .widget
            .first_child()
            .is_some_and(|shown| shown.has_css_class("audio-cover"));
        (texts, cover)
    }
}
