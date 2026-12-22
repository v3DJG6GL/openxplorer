// SPDX-License-Identifier: AGPL-3.0-only
//! The checkerboard Quick preview puts behind a picture where it is
//! transparent (#116), so that a black, a white and a coloured drawing are
//! all seen, whatever the theme. Its two greys are the same in both: black
//! and white stand out from each at 3.2 : 1 or more, where the usual white
//! and light grey hide a white drawing.

use gtk::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

/// The two greys, #707070 and #8f8f8f.
const GREYS: [u8; 2] = [0x70, 0x8f];

/// A square's side in logical pixels, the same at every zoom.
const SQUARE: f32 = 8.0;

thread_local! {
    /// Two by two squares, a pixel each, repeated over the board.
    static SQUARES: gdk::Texture = {
        let [dark, light] = GREYS;
        let pixels: Vec<u8> = [dark, light, light, dark].into_iter().flat_map(|grey| [grey; 3]).collect();
        gdk::MemoryTexture::new(2, 2, gdk::MemoryFormat::R8g8b8, &glib::Bytes::from_owned(pixels), 6).upcast()
    };
}

/// Draws the board over `bounds`, the picture's place, its first square in
/// their corner.
pub(super) fn draw(snapshot: &gtk::Snapshot, bounds: &graphene::Rect) {
    let squares = graphene::Rect::new(bounds.x(), bounds.y(), 2.0 * SQUARE, 2.0 * SQUARE);
    snapshot.push_repeat(bounds, Some(&squares));
    SQUARES.with(|texture| snapshot.append_scaled_texture(texture, gsk::ScalingFilter::Nearest, &squares));
    snapshot.pop();
}

/// Whether anything behind `texture` shows through it: it has alpha, and a
/// pixel that is not opaque. A picture's decode has told already
/// ([`crate::picture_guard::Decoded::texture`]); a pane's or a thumbnail
/// with alpha is looked through here.
pub(super) fn shows_through(texture: &gdk::Texture) -> bool {
    let has_alpha = !matches!(
        texture.format(),
        gdk::MemoryFormat::R8g8b8 | gdk::MemoryFormat::R8g8b8x8
    );
    has_alpha && {
        let mut downloader = gdk::TextureDownloader::new(texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        let (pixels, stride) = downloader.download_bytes();
        crate::picture_guard::has_clear_pixel(&pixels, texture.width(), stride)
    }
}
