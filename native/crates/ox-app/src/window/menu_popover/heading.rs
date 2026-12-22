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
    /// lines of the menu's width, else cut in its middle to fit them. The
    /// heading's own visibility counts: the rows, and with them the
    /// heading, are built as the menu opens, before GTK shows it.
    pub(super) fn fit_heading(&self) {
        let Some(heading) = self.imp().heading.get().filter(|heading| heading.get_visible()) else {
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
/// whole. It is cut only where the text cursor can stand, never inside a
/// character, such as between a letter and its vowel sign.
fn cut_in_the_middle(layout: &pango::Layout, name: &str, lines: i32) -> Option<String> {
    layout.set_text(name);
    if layout.line_count() <= lines {
        return None;
    }
    let text = gtk::TextBuffer::builder().text(name).build();
    let mut starts: Vec<usize> = (0..)
        .zip(name.char_indices())
        .filter(|(at, _)| text.iter_at_offset(*at).is_cursor_position())
        .map(|(_, (byte, _))| byte)
        .collect();
    starts.push(name.len());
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A name is cut between characters only, wherever the menu's width
    /// puts the cut: not between a Hindi or Tamil letter and its vowel
    /// sign, inside a family emoji or before a Thai tone mark.
    ///
    /// parity: CMD-037
    #[gtk::test]
    fn a_name_is_cut_between_characters_only() {
        const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";
        for (characters, times) in [
            (vec!["की"], 40),
            (vec!["கொ", "டு", "க்", "ஷி"], 9),
            (vec![FAMILY], 40),
            (vec!["ที่", "นี่"], 20),
        ] {
            let name = characters.concat().repeat(times) + ".txt";
            let mut between = vec![0];
            for character in characters
                .iter()
                .cycle()
                .take(characters.len() * times)
                .chain(&[".", "t", "x", "t"])
            {
                between.push(between[between.len() - 1] + character.len());
            }
            assert_eq!(between.last(), Some(&name.len()));
            let layout = gtk::Label::new(None).layout().copy();
            layout.set_wrap(pango::WrapMode::WordChar);
            let mut cuts = 0;
            for width in 40..120 {
                layout.set_width(width * pango::SCALE);
                let Some(cut) = cut_in_the_middle(&layout, &name, HEADING_LINES) else {
                    continue;
                };
                let (head, tail) = cut.split_once('…').expect("an ellipsis");
                assert!(name.starts_with(head) && name.ends_with(tail), "{cut}");
                assert!(between.contains(&head.len()), "{cut}: its beginning");
                assert!(between.contains(&(name.len() - tail.len())), "{cut}: its end");
                cuts += 1;
            }
            assert!(cuts > 40, "{name}: cut at many widths, not {cuts}");
        }
    }
}
