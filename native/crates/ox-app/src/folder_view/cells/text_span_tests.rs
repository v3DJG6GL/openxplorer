// SPDX-License-Identifier: AGPL-3.0-only
//! [`cell_text_span`] against where GTK draws a details cell's text, read
//! back from the cell's own drawing: the press on a cell's text is the
//! item, and beside it the folder's empty space (CMD-011, SEL-012), so the
//! span must be where the text is, on whichever side its paragraph puts
//! it.

use gtk::prelude::*;

use super::{cell_text_span, dim_cell_text};
use crate::test_support::harness::{wait_for_frames, wait_until};

/// How wide each cell is laid out.
const CELL_WIDTH: i32 = 160;

/// The left and right ends of what `text` draws, in its coordinates.
fn drawn_across(text: &gtk::Inscription) -> Option<(f64, f64)> {
    let paintable = gtk::WidgetPaintable::new(Some(text));
    let snapshot = gtk::Snapshot::new();
    gtk::gdk::prelude::PaintableExt::snapshot(
        &paintable,
        &snapshot,
        f64::from(text.width()),
        f64::from(text.height()),
    );
    let bounds = snapshot.to_node()?.bounds();
    Some((f64::from(bounds.x()), f64::from(bounds.x() + bounds.width())))
}

/// The span holds the drawn text, as GTK 4 aligns an inscription's text:
/// by its x alignment, mirrored when the text's paragraph reads right to
/// left, from its first strong letter, else by the cell's direction. A
/// size, all figures, follows the cell: at the right end of a
/// left-to-right cell and at the left end of a right-to-left one. Arabic
/// text in a left-to-right cell aligned to its start sits at the right
/// end, as its paragraph reads right to left.
///
/// parity: CMD-011, SEL-012
#[gtk::test]
fn the_text_span_is_where_the_cell_draws_its_text() {
    let cases = [
        ("Text Document", 0.0, gtk::TextDirection::Ltr),
        ("4.38 KB", 1.0, gtk::TextDirection::Ltr),
        ("4.38 KB", 1.0, gtk::TextDirection::Rtl),
        ("12/20/2026 3:04 PM", 0.0, gtk::TextDirection::Rtl),
        (
            "\u{645}\u{633}\u{62a}\u{646}\u{62f} \u{646}\u{635}\u{64a}",
            0.0,
            gtk::TextDirection::Ltr,
        ),
        (
            "\u{645}\u{633}\u{62a}\u{646}\u{62f} \u{646}\u{635}\u{64a}",
            0.0,
            gtk::TextDirection::Rtl,
        ),
        (
            "\u{5de}\u{5e1}\u{5de}\u{5da} 4.38 KB",
            1.0,
            gtk::TextDirection::Ltr,
        ),
    ];
    let window = gtk::Window::new();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 2);
    window.set_child(Some(&column));
    let cells: Vec<gtk::Inscription> = cases
        .iter()
        .map(|(shown, xalign, direction)| {
            let cell = dim_cell_text();
            cell.set_xalign(*xalign);
            cell.set_direction(*direction);
            cell.set_text(Some(shown));
            cell.set_size_request(CELL_WIDTH, -1);
            cell.set_halign(gtk::Align::Start);
            column.append(&cell);
            cell
        })
        .collect();
    window.present();
    wait_until("the cells to be laid out", || {
        cells
            .iter()
            .all(|cell| cell.is_mapped() && cell.width() >= CELL_WIDTH)
    });
    wait_for_frames(&window, 3);

    let mut wrong = Vec::new();
    for ((shown, xalign, direction), cell) in cases.iter().zip(&cells) {
        let span = cell_text_span(cell);
        let drawn = drawn_across(cell);
        let holds = match (span, drawn) {
            (Some((left, right)), Some((from, to))) => {
                from >= left - 2.0 && to <= right + 2.0 && to - from >= (right - left) / 2.0
            }
            _ => false,
        };
        if !holds {
            wrong.push(format!(
                "{shown:?} aligned {xalign} {direction:?}: span {span:?}, drawn {drawn:?}"
            ));
        }
    }
    window.destroy();
    assert!(
        wrong.is_empty(),
        "the span misses the text:\n{}",
        wrong.join("\n")
    );
}
