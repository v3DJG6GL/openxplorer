// SPDX-License-Identifier: AGPL-3.0-only
//! The place in a Markdown file, by the file's lines: what is at the top of
//! the text as written is at the top of the page formatted, and back.

use std::cell::Cell;

use gtk::glib;
use gtk::prelude::*;
use ox_core::markdown::BlockKind;

use super::view::MarkdownView;

/// The frames after which a place that does not move any more is right, and
/// the most waited for, about a second.
const STILL_FRAMES: u32 = 5;
const MOST_FRAMES: u32 = 60;

/// The first letter in view of `text`.
fn top_letter(text: &gtk::TextView) -> gtk::TextIter {
    let shown = text.visible_rect();
    let at_top = text.iter_at_location(shown.x(), shown.y());
    at_top.unwrap_or_else(|| text.line_at_y(shown.y()).0)
}

/// Scrolls `text` so that the letter at `offset` is at its top.
pub(super) fn show_letter(text: &gtk::TextView, offset: usize) {
    let buffer = text.buffer();
    let letter = buffer.iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
    // By a mark, which waits for the lines above to be laid out.
    let mark = buffer.create_mark(None, &letter, true);
    text.scroll_to_mark(&mark, 0.0, true, 0.0, 0.0);
    buffer.delete_mark(&mark);
}

/// Puts the letter at `offset` of `text`, which was just filled, at its top,
/// with the share `above` of the letter's height over it. GTK measures the
/// lines before it over some frames, and its own scrolling would go where
/// the letter was before that. A new text that comes meanwhile stays where
/// it is.
fn start_at(text: &gtk::TextView, offset: usize, above: f64) {
    let buffer = text.buffer();
    let letter = buffer.iter_at_offset(i32::try_from(offset).unwrap_or(i32::MAX));
    let start = letter.offset();
    // A new text takes the mark along to its end.
    let mark = buffer.create_mark(None, &letter, false);
    // The frames it was still for, the frames in all, and where it was put.
    let state = Cell::new((0, 0, 0.0));
    text.add_tick_callback(move |text, _| {
        let buffer = text.buffer();
        let letter = buffer.iter_at_mark(&mark);
        let Some(down) = text.vadjustment().filter(|_| letter.offset() == start) else {
            buffer.delete_mark(&mark);
            return glib::ControlFlow::Break;
        };
        let (still, frames, put) = state.get();
        let at = text.iter_location(&letter);
        let top = f64::from(at.y() + text.top_margin()) + above * f64::from(at.height());
        let top = top.min(down.upper() - down.page_size()).max(0.0);
        let still = if (top - put).abs() < 1.0 { still + 1 } else { 0 };
        let is_scrolled = still > 1 && (down.value() - put).abs() > 1.0;
        if still > STILL_FRAMES || frames > MOST_FRAMES || is_scrolled {
            buffer.delete_mark(&mark);
            return glib::ControlFlow::Break;
        }
        down.set_value(top);
        state.set((still, frames + 1, top));
        glib::ControlFlow::Continue
    });
}

/// The line at the top of `text`, a file as written, from 0, and how much
/// of it is above.
pub(in crate::window) fn top_line(text: &gtk::TextView) -> f64 {
    let top = top_letter(text);
    f64::from(top.line()) + f64::from(top.line_offset()) / f64::from(top.chars_in_line().max(1))
}

/// Scrolls `text`, a file as written, to its `line`, as [`top_line`] gave
/// it.
pub(in crate::window) fn show_line(text: &gtk::TextView, line: f64) {
    let start = text
        .buffer()
        .iter_at_line(whole(line))
        .unwrap_or_else(|| text.buffer().end_iter());
    let into = part_of(line.fract(), start.chars_in_line());
    start_at(text, usize::try_from(start.offset() + into).unwrap_or(0), 0.0);
}

impl MarkdownView {
    /// The line of the file at the top of the page, as [`top_line`].
    pub(in crate::window) fn source_line(&self) -> f64 {
        let top = top_letter(self.upcast_ref());
        let offset = usize::try_from(top.offset()).unwrap_or(0);
        let blocks = self.blocks();
        let Some(block) = blocks.get(blocks.partition_point(|block| block.range.end < offset)) else {
            return 0.0;
        };
        let start = self
            .buffer()
            .iter_at_offset(i32::try_from(block.range.start).unwrap_or(i32::MAX));
        let above = match block.kind {
            BlockKind::Table(_) => {
                let (top, height) = self.line_yrange(&start);
                f64::from(self.visible_rect().y() - top) / f64::from(height.max(1))
            }
            BlockKind::Code(_) => {
                let end = self
                    .buffer()
                    .iter_at_offset(i32::try_from(block.range.end).unwrap_or(i32::MAX));
                f64::from(top.line() - start.line()) / f64::from(end.line() - start.line() + 1)
            }
            _ => f64::from(top.offset() - start.offset()) / length(block.range.len()),
        };
        length(block.lines.start) + above.clamp(0.0, 1.0) * length(block.lines.len())
    }

    /// Scrolls the page to the `line` of the file, as [`top_line`] gave it.
    pub(in crate::window) fn show_source_line(&self, line: f64) {
        let blocks = self.blocks();
        let next = blocks.partition_point(|block| length(block.lines.start) <= line);
        let Some(block) = next.checked_sub(1).and_then(|index| blocks.get(index)) else {
            return;
        };
        let above = (line - length(block.lines.start)) / length(block.lines.len().max(1));
        let Some(above) = (above < 1.0).then_some(above) else {
            // Below the block: on an empty line, or one that shows nothing.
            let next = blocks.get(next).unwrap_or(block);
            start_at(self.upcast_ref(), next.range.start, 0.0);
            return;
        };
        let start = self
            .buffer()
            .iter_at_offset(i32::try_from(block.range.start).unwrap_or(i32::MAX));
        if let BlockKind::Code(_) = block.kind {
            let end = self
                .buffer()
                .iter_at_offset(i32::try_from(block.range.end).unwrap_or(i32::MAX));
            let mut letter = start;
            letter.forward_lines(part_of(above, end.line() - start.line() + 1));
            let letter = usize::try_from(letter.offset()).unwrap_or(0);
            start_at(self.upcast_ref(), letter, 0.0);
            return;
        }
        if let BlockKind::Table(_) = block.kind {
            // One letter, as high as the table.
            start_at(self.upcast_ref(), block.range.start, above);
            return;
        }
        let into = part_of(above, i32::try_from(block.range.len()).unwrap_or(i32::MAX));
        let letter = block.range.start + usize::try_from(into).unwrap_or(0);
        start_at(self.upcast_ref(), letter, 0.0);
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a line of a file of at most 1 MB")]
fn whole(line: f64) -> i32 {
    line as i32
}

/// `share` of `all`, less than all of it.
fn part_of(share: f64, all: i32) -> i32 {
    whole(share * f64::from(all)).clamp(0, (all - 1).max(0))
}

/// `count` lines or letters of a file, of at most 1 MB.
fn length(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}
