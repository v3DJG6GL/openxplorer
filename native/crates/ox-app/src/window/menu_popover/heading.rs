// SPDX-License-Identifier: AGPL-3.0-only
//! A menu's heading: what the menu is for, such as the file the share
//! window shares (CMD-037), its art over the rows' icons and its name
//! over their labels.
//!
//! The rows set the menu's width, never the name. A name too long for two
//! lines of it is cut here rather than by GTK: Pango leaves what is left
//! of the line as a gap after an ellipsis in the middle.

use gtk::pango;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::{MenuPopover, HEADING_LINES};
use crate::window::BrowserWindow;

impl MenuPopover {
    /// The width of what the menu shows, inside its padding and border,
    /// known before the menu shows, when the popover itself measures
    /// nothing: its content's own, or the menus' least width, which GTK
    /// applies around it.
    pub(in crate::window) fn content_width(&self) -> i32 {
        let least = self.root().and_downcast::<BrowserWindow>().map_or(0, |window| {
            crate::theme::menu_least_width(window.skin().drawn_text_size().scale())
        });
        let own = self
            .child()
            .map_or(0, |content| content.measure(gtk::Orientation::Horizontal, -1).1);
        own.max(least)
    }

    /// Shows the heading's name whole where it fits [`HEADING_LINES`]
    /// lines of the menu's width, else cut in its middle to fit them.
    pub(super) fn fit_heading(&self) {
        let Some(heading) = self.imp().heading.get().filter(|heading| heading.is_visible()) else {
            return;
        };
        let title = self.imp().heading_title.borrow().clone();
        let (Some(title), Some(label)) = (title, heading.last_child().and_downcast::<gtk::Label>()) else {
            return;
        };
        label.set_text(&title);
        let natural = |widget: &gtk::Widget| widget.measure(gtk::Orientation::Horizontal, -1).1;
        let beside = natural(heading.upcast_ref()) - natural(label.upcast_ref());
        let layout = label.layout().copy();
        layout.set_ellipsize(pango::EllipsizeMode::None);
        layout.set_width((self.content_width() - beside).max(1) * pango::SCALE);
        if let Some(cut) = cut_in_the_middle(&layout, &title, HEADING_LINES) {
            label.set_text(&cut);
        }
    }
}

/// `name` with as little as possible of its middle replaced by "…", so it
/// takes at most `lines` lines of `layout`, two thirds of what is left
/// from its beginning and one from its end, its type; `None` when it fits
/// whole. It is cut only between characters as they are drawn, an accent
/// with its letter.
fn cut_in_the_middle(layout: &pango::Layout, name: &str, lines: i32) -> Option<String> {
    layout.set_text(name);
    if layout.line_count() <= lines {
        return None;
    }
    let mut starts = Vec::new();
    let mut clusters = layout.iter();
    loop {
        starts.extend(usize::try_from(clusters.index()).ok());
        if !clusters.next_cluster() {
            break;
        }
    }
    starts.push(name.len());
    starts.sort_unstable();
    starts.dedup();
    let characters = starts.len() - 1;
    let keeping = |kept: usize| {
        let end = kept / 3;
        let (head, tail) = (starts[kept - end], starts[characters - end]);
        format!("{}…{}", name[..head].trim_end(), name[tail..].trim_start())
    };
    let (mut fits, mut too_many) = (0, characters);
    while too_many - fits > 1 {
        let kept = usize::midpoint(fits, too_many);
        layout.set_text(&keeping(kept));
        if layout.line_count() <= lines {
            fits = kept;
        } else {
            too_many = kept;
        }
    }
    Some(keeping(fits))
}
