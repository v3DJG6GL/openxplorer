// SPDX-License-Identifier: AGPL-3.0-only
//! The pictures of a formatted Markdown file. One in the document's folder
//! or below is decoded as every picture shown is, in the decoder's own
//! process and within its limits; in place of any other a box says why it
//! is not there. None is ever loaded from the internet.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio};
use ox_core::i18n::{format_message, gettext};
use ox_core::markdown::{Picture, PictureSource};

use super::{open_below, Folder, FoundPicture};
use crate::icons::{self, Icon};
use crate::picture_guard::{self, Limits};
use crate::window::widget_tree::descendants;

/// The size a picture is decoded to fit, in pixels: the text's widest, at
/// two device pixels each, and long enough for a screenshot of a page.
const DECODED_WIDTH: i32 = 1600;
const DECODED_HEIGHT: i32 = 8000;
/// The most pixels all the pictures of a document have together once
/// decoded, 192 MB; those after them show as a box.
pub(super) const PIXEL_LIMIT: u64 = 48 * 1000 * 1000;
/// The widest the box in place of a picture is, in pixels.
const BOX_WIDTH: i32 = 480;
/// The most letters of a description a box among words shows.
const BOX_CHARS: i32 = 40;
const BOX_ICON: i32 = 20;

/// A picture in the text, or the box in its place.
#[derive(Debug, Clone)]
pub(super) struct ShownPicture {
    room: gtk::Box,
    description: Rc<str>,
    name: Rc<str>,
    /// Nothing else is in its paragraph.
    alone: bool,
    /// Where the link it is in leads.
    leads_to: Option<Rc<str>>,
    /// Its own size, once it is known.
    size: Rc<Cell<Option<(i32, i32)>>>,
    /// The box says why there is no picture.
    is_box: Rc<Cell<bool>>,
}

impl ShownPicture {
    /// The room of `picture`, still empty when its file was `found`. The
    /// link it is in `leads_to` that address.
    pub(super) fn new(picture: &Picture, found: FoundPicture, leads_to: Option<&str>) -> Self {
        let room = gtk::Box::builder()
            .css_classes(["markdown-picture"])
            .halign(gtk::Align::Start)
            .build();
        let shown = Self {
            room,
            description: picture.description.as_str().into(),
            name: picture.source.name().into(),
            alone: picture.alone,
            leads_to: leads_to.map(Into::into),
            size: Rc::default(),
            is_box: Rc::default(),
        };
        match found {
            FoundPicture::File(size) => shown.size.set(size),
            FoundPicture::Missing => shown.say(&gettext("Picture not found: {name}")),
            FoundPicture::NotLoaded => shown.say(&match picture.source {
                PictureSource::Internet(_) => gettext("Picture from the internet ({name}), not loaded"),
                _ => gettext("Picture outside this folder, not loaded: {name}"),
            }),
        }
        shown
    }

    /// Whether a box with the description is in the picture's place.
    pub(super) fn is_box(&self) -> bool {
        self.is_box.get()
    }

    /// Whether that description shows whole, as it is copied then.
    pub(super) fn shows_description(&self) -> bool {
        let labels = descendants::<gtk::Label>(&self.room);
        self.is_box() && !labels.iter().any(|label| label.layout().is_ellipsized())
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.room
    }

    /// Shows the picture decoded, or that it cannot be shown.
    pub(super) fn show(&self, decoded: Option<(gdk::Texture, (i32, i32))>) {
        let Some((texture, size)) = decoded else {
            self.say(&gettext("Picture cannot be shown: {name}"));
            return;
        };
        self.size.set(Some(size));
        let picture = gtk::Picture::builder()
            .paintable(&texture)
            .alternative_text(&*self.description)
            .can_shrink(true)
            .hexpand(true)
            .vexpand(true)
            .build();
        self.room.append(&picture);
    }

    /// Makes the picture its own size, at most `room` pixels wide.
    pub(super) fn fit(&self, room: i32) {
        let room = room.max(1);
        if self.is_box.get() {
            let width = if self.alone {
                BOX_WIDTH
            } else {
                // The text gives a widget the least it can do with.
                self.room.set_size_request(-1, -1);
                self.room.measure(gtk::Orientation::Horizontal, -1).1
            };
            self.room.set_size_request(width.min(room), -1);
            return;
        }
        let Some((width, height)) = self.size.get() else {
            return;
        };
        let shown = width.min(room);
        let tall = i64::from(height) * i64::from(shown) / i64::from(width.max(1));
        self.room
            .set_size_request(shown, i32::try_from(tall).unwrap_or(i32::MAX).clamp(1, 30_000));
    }

    /// Puts a box in the picture's place, with its description and the
    /// `reason` it is not shown, in which `{name}` is its file or server.
    /// Among words, only the description, the reason in its tooltip.
    fn say(&self, reason: &str) {
        self.is_box.set(true);
        let reason = format_message(reason, &[("name", &self.name)]);
        self.room.add_css_class("missing");
        self.room.append(&icons::image(Icon::Image, BOX_ICON));
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let line = |text: &str| {
            gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .build()
        };
        let description = line(&self.description);
        words.append(&description);
        if self.alone {
            let reason = line(&reason);
            reason.add_css_class("reason");
            words.append(&reason);
        } else {
            self.room.add_css_class("among-words");
            description.set_wrap(false);
            description.set_ellipsize(gtk::pango::EllipsizeMode::End);
            description.set_max_width_chars(BOX_CHARS);
            // It hides the tooltip of the link the box is in.
            let tooltip = match &self.leads_to {
                Some(address) => format!("{address}\n{reason}"),
                None => reason,
            };
            self.room.set_tooltip_text(Some(&tooltip));
        }
        self.room.append(&words);
    }

    /// The words of the box, and its tooltip, for tests.
    #[cfg(test)]
    pub(super) fn said(&self) -> Option<String> {
        let labels = descendants::<gtk::Label>(&self.room);
        let words: Vec<String> = labels.iter().map(|label| label.text().to_string()).collect();
        self.is_box.get().then(|| {
            self.room
                .tooltip_text()
                .map_or(words.join("\n"), |tip| tip.to_string())
        })
    }
}

/// The pictures to decode, by their place in the document, with the path
/// each is at.
pub(super) fn wanted(pictures: &[Picture], found: &[FoundPicture]) -> Vec<(usize, String)> {
    let there = pictures.iter().zip(found).enumerate();
    there
        .filter_map(|(index, (picture, found))| match (&picture.source, found) {
            (PictureSource::File(path), FoundPicture::File(_)) => Some((index, path.clone())),
            _ => None,
        })
        .collect()
}

/// Decodes the picture at `path` of `folder` off the main thread, with its
/// own size; `None` when it cannot be shown or has more than `room` pixels
/// decoded.
pub(super) async fn decode(
    folder: Folder,
    path: String,
    room: u64,
    cancellation: gio::Cancellable,
) -> Option<(gdk::Texture, (i32, i32))> {
    gio::spawn_blocking(move || {
        if cancellation.is_cancelled() || room == 0 {
            return None;
        }
        let file = open_below(&folder, &path)?;
        let decoded = picture_guard::decode_file_to_fit(
            file,
            DECODED_WIDTH,
            DECODED_HEIGHT,
            Limits::DISPLAY,
            Some(&cancellation),
        )
        .ok()?;
        let texture = gdk::Texture::for_pixbuf(&decoded.pixbuf);
        (pixels_of(&texture) <= room).then(|| (texture, decoded.upright_size()))
    })
    .await
    .ok()
    .flatten()
}

/// The pixels `texture` has.
pub(super) fn pixels_of(texture: &gdk::Texture) -> u64 {
    u64::from(texture.width().unsigned_abs()) * u64::from(texture.height().unsigned_abs())
}
