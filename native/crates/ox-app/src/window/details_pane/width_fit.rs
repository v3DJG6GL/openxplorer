// SPDX-License-Identifier: AGPL-3.0-only
//! The width a double-click on the pane's edge fits the details and
//! Preview pane to (PROP-041), as a double-click on a column divider fits
//! the column, while Settings' "Double-click a pane's edge to fit it to
//! its contents" is on.
//!
//! The Details pane is made wide enough that:
//!
//! * no Details row's value is cut short with "…": the widest name, the
//!   space between the columns and the widest value, each on one line;
//! * the name under the preview wraps onto no more lines than it does
//!   now, so a fit never makes it taller, and a name on one line stays on
//!   one;
//! * Share and Properties show whole;
//! * a picture of the content fills the pane across at the height the
//!   user gave the preview with its divider, its shape kept, and a video
//!   at its player's height.
//!
//! A picture in a preview as tall as its content needs counts for
//! nothing: that preview grows with the pane, so a wider pane only shows
//! the picture larger, and a fit to it would widen the pane again at each
//! double-click.
//!
//! The widest of those wins, within the pane's limits, which the edge
//! applies ([`super::width_edge`]); the room around each part (the pane's
//! margins and border, a scroll bar that takes room) is added as the pane
//! draws it now. Share and Properties sit at the pane's start, narrower
//! than the pane, so they take the room drawn around the name's row,
//! which runs across it with the same margins. Windows' hint box and the
//! "Details" heading wrap, and count for nothing.
//!
//! The Preview pane is fitted to its picture: as wide as shows it whole
//! at the pane's height. Text, a document or a message has no width of
//! its own: the pane then returns to the width the window gives it.

use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::{DetailsPane, NAME_COLUMN, PANE_BORDER, VALUE_COLUMN};

/// The widest a picture's fit is reckoned: a header may give any size,
/// and the room around the picture is added to the width.
const WIDEST_FIT: i32 = i32::MAX / 2;

/// How wide a picture `width` by `height` pixels is drawn `room` pixels
/// tall, its shape kept, rounded up; `None` for a picture of no size, or
/// one wider than [`WIDEST_FIT`].
pub(super) fn width_at_height(width: i32, height: i32, room: i32) -> Option<i32> {
    if width <= 0 || height <= 0 || room <= 0 {
        return None;
    }
    let scaled = (i64::from(room) * i64::from(width) + i64::from(height) - 1) / i64::from(height);
    i32::try_from(scaled).ok().filter(|scaled| *scaled <= WIDEST_FIT)
}

/// The narrowest width, from 1 to `widest`, at which `lines` of text
/// wrap onto at most `most` lines; `widest` when none does. `lines` must
/// wrap onto fewer lines, or as many, the wider it is drawn.
fn narrowest_within(widest: i32, most: i32, lines: impl Fn(i32) -> i32) -> i32 {
    let (mut narrow, mut wide) = (1, widest.max(1));
    if lines(wide) > most {
        return wide;
    }
    while narrow < wide {
        let middle = narrow + (wide - narrow) / 2;
        if lines(middle) <= most {
            wide = middle;
        } else {
            narrow = middle + 1;
        }
    }
    wide
}

/// The pane's width as drawn, border included.
fn drawn_width(pane: &DetailsPane) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "pane widths are small")]
    pane.compute_bounds(pane)
        .map_or(0, |bounds| bounds.width().round() as i32)
}

/// The room the pane draws around `part` across: its margins, the pane's
/// border and a scroll bar that takes room; `None` while `part` is not
/// laid out.
fn room_around(pane: &DetailsPane, part: &impl IsA<gtk::Widget>) -> Option<i32> {
    if !part.is_drawable() {
        return None;
    }
    let bounds = part.compute_bounds(pane)?;
    #[expect(clippy::cast_possible_truncation, reason = "pane widths are small")]
    let width = bounds.width().round() as i32;
    Some((drawn_width(pane) - width).max(0))
}

/// How wide `text` is in `label`'s font, on one line.
fn one_line_width(label: &gtk::Label, text: &str) -> i32 {
    label.create_pango_layout(Some(text)).pixel_size().0
}

impl DetailsPane {
    /// The width a double-click on the edge fits the pane to (see the
    /// module's notes); `None` when what it shows has no width of its
    /// own, which returns it to the width the window gives it.
    pub(super) fn width_for_contents(&self) -> Option<i32> {
        if self.shows_preview_page() {
            return self.preview_picture_fit();
        }
        [
            self.width_for_rows(),
            self.width_for_name(),
            self.width_for_buttons(),
            self.width_for_media(),
        ]
        .into_iter()
        .flatten()
        .max()
    }

    /// The width that shows every Details row whole, on one line.
    fn width_for_rows(&self) -> Option<i32> {
        let grid = &*self.imp().properties;
        let around = room_around(self, grid)?;
        let (mut names, mut values) = (None::<i32>, None::<i32>);
        for row in 0.. {
            let name = grid.child_at(NAME_COLUMN, row).and_downcast::<gtk::Label>();
            let value = grid.child_at(VALUE_COLUMN, row).and_downcast::<gtk::Label>();
            let (Some(name), Some(value)) = (name, value) else {
                break;
            };
            if !name.is_visible() {
                continue;
            }
            // A name is on one line already, at least the column's least.
            let name_width = name.measure(gtk::Orientation::Horizontal, -1).1;
            names = Some(names.unwrap_or_default().max(name_width));
            // A value's natural width is a few words; its whole text, on
            // one line, is what shows it uncut.
            let value_width = one_line_width(&value, &value.text());
            values = Some(values.unwrap_or_default().max(value_width));
        }
        let (names, values) = (names?, values?);
        let between = i32::try_from(grid.column_spacing()).unwrap_or_default();
        Some(names + between + values + around)
    }

    /// The width that wraps the name under the preview onto no more lines
    /// than it has now, beside the small icon while it shows.
    fn width_for_name(&self) -> Option<i32> {
        let imp = self.imp();
        let row = &*imp.title_row;
        let around = room_around(self, row)?;
        let name = &*imp.name;
        let text = name.text();
        if text.is_empty() || name.width() <= 0 {
            return None;
        }
        let shown_lines = name.layout().line_count();
        let wrapped = |width: i32| {
            let layout = name.create_pango_layout(Some(&text));
            layout.set_wrap(gtk::pango::WrapMode::WordChar);
            layout.set_width(width.saturating_mul(gtk::pango::SCALE));
            layout.line_count()
        };
        let needed = narrowest_within(one_line_width(name, &text), shown_lines, wrapped);
        let art = &*imp.small_art;
        let beside = if art.is_visible() {
            art.measure(gtk::Orientation::Horizontal, -1).1 + row.spacing()
        } else {
            0
        };
        Some(beside + needed + around)
    }

    /// The width that shows Share and Properties whole.
    fn width_for_buttons(&self) -> Option<i32> {
        let imp = self.imp();
        // The buttons are as wide as their text, at the pane's start: the
        // room beside one is not the pane's. The name's row and the
        // Details rows run across the pane inside the same margins.
        let around = room_around(self, &*imp.title_row).or_else(|| room_around(self, &*imp.properties))?;
        [&*imp.share_button, &*imp.properties_button]
            .into_iter()
            .filter(|button| button.is_drawable())
            .map(|button| button.measure(gtk::Orientation::Horizontal, -1).1 + around)
            .max()
    }

    /// The width at which a picture of the content fills the pane across
    /// at the height the user gave the preview, or a video at its
    /// player's height. A picture in a preview as tall as its content
    /// needs has none: see the module's notes.
    fn width_for_media(&self) -> Option<i32> {
        let shown = self.imp().preview_area.center_widget()?;
        if shown.is::<gtk::Picture>() {
            // The automatic room grows with the pane's width.
            self.preview_height()?;
            // The picture's own shape: the one decoded for the pane is
            // rounded to its pixels, and read again at the fitted width,
            // so its shape would move the next fit.
            let (width, height) = self.imp().picture_shape.get()?;
            let across = width_at_height(width, height, self.picture_room())?;
            // A picture is drawn one pixel narrower than the pane inside
            // its border ([`Self::picture_width`]).
            return Some(across + 1 + PANE_BORDER);
        }
        let video = shown.downcast_ref::<gtk::Video>()?;
        let paintable = video.media_stream()?;
        let across = width_at_height(
            paintable.intrinsic_width(),
            paintable.intrinsic_height(),
            self.video_height(),
        )?;
        Some(across + PANE_BORDER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// parity: PROP-041
    #[test]
    fn a_picture_is_as_wide_as_its_shape_at_the_height_it_has() {
        assert_eq!(width_at_height(1600, 1200, 180), Some(240));
        assert_eq!(width_at_height(1200, 1600, 180), Some(135));
        assert_eq!(width_at_height(1000, 300, 100), Some(334), "rounded up");
        assert_eq!(width_at_height(0, 100, 180), None);
        assert_eq!(width_at_height(100, 100, 0), None);
        assert_eq!(width_at_height(WIDEST_FIT, 1, 1), Some(WIDEST_FIT));
        assert_eq!(width_at_height(WIDEST_FIT + 1, 1, 1), None, "too wide");
        assert_eq!(width_at_height(i32::MAX, 1, 1000), None, "too wide");
    }

    /// parity: PROP-041
    #[test]
    fn the_narrowest_width_keeps_the_lines_a_name_has() {
        // A text 300 wide wraps onto as many lines as 300 / width,
        // rounded up.
        let lines = |width: i32| (300 + width - 1) / width;
        assert_eq!(narrowest_within(300, 1, lines), 300);
        assert_eq!(narrowest_within(300, 2, lines), 150);
        assert_eq!(narrowest_within(300, 3, lines), 100);
        assert_eq!(narrowest_within(300, 0, lines), 300, "none fits: widest");
    }
}
