// SPDX-License-Identifier: AGPL-3.0-only
//! The line above an archive's list: Up, the way to the folder shown, each
//! name in it a button that goes there, and how many items the folder has.
//! At the archive's top it says the count alone, and "Password protected"
//! where files are.
//!
//! When the way is too long, its first folders go behind a « button, as in
//! the address bar; a click on it goes to the last of them. A line under
//! [`NARROW`] px has no room for the « and the count: only what fits of the
//! way, at least the folder shown, cut at its end.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use ox_core::archive::clean_member_name;
use ox_core::i18n::{format_message, gettext};

use super::count_text;
use super::row::LOCKED;
use crate::icons::{self, Icon};
use crate::window::preview_controls::{connect_roving, settle_roving};

/// A line narrower than this has neither « nor the count, in pixels.
const NARROW: i32 = 280;

/// The least room between the way and the count, in pixels.
const GAP: i32 = 8;

/// Called with the folder a button of the line goes to.
type Opened = Rc<RefCell<Option<Box<dyn Fn(String)>>>>;

/// A folder on the way to the one shown.
#[derive(Debug, Clone)]
struct Crumb {
    prefix: String,
    /// Its button and the chevron after it.
    parts: gtk::Box,
}

/// The line.
#[derive(Clone)]
pub(super) struct Line {
    archive: String,
    bar: gtk::Box,
    up: gtk::Button,
    left_out: gtk::Button,
    way: gtk::Box,
    crumbs: Rc<RefCell<Vec<Crumb>>>,
    current: gtk::Label,
    count: gtk::Label,
    /// How many of [`Self::crumbs`] are behind the «.
    hidden: Rc<Cell<usize>>,
    opened: Opened,
}

impl std::fmt::Debug for Line {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Line")
            .field("crumbs", &self.crumbs)
            .finish_non_exhaustive()
    }
}

/// A flat button of the line showing `child`, which leaves the keyboard
/// where it is when clicked.
fn button(child: &impl IsA<gtk::Widget>, class: &str) -> gtk::Button {
    gtk::Button::builder()
        .child(child)
        .css_classes(["flat", class])
        .valign(gtk::Align::Center)
        .focus_on_click(false)
        .build()
}

impl Line {
    /// The line of the archive named `archive`.
    pub(super) fn new(archive: &str) -> Self {
        let up = button(&icons::image(Icon::ArrowUp16, 16), "archive-up");
        up.update_property(&[gtk::accessible::Property::Label(&gettext("Up"))]);
        let glyph = gtk::Box::builder().css_classes(["archive-left-out"]).build();
        let left_out = button(&glyph, "archive-crumb");
        let tip = gettext("Folders left out");
        left_out.set_tooltip_text(Some(&tip));
        left_out.update_property(&[gtk::accessible::Property::Label(&tip)]);
        let way = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let current = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .single_line_mode(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["archive-current"])
            .build();
        let count = gtk::Label::builder().css_classes(["archive-count"]).build();
        let bar = gtk::Box::builder()
            .css_classes(["archive-line"])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        bar.update_property(&[gtk::accessible::Property::Label(archive)]);
        for part in [
            up.upcast_ref::<gtk::Widget>(),
            left_out.upcast_ref(),
            way.upcast_ref(),
            current.upcast_ref(),
            count.upcast_ref(),
        ] {
            bar.append(part);
        }
        connect_roving(&bar);
        let line = Self {
            archive: archive.to_owned(),
            bar,
            up,
            left_out,
            way,
            crumbs: Rc::default(),
            current,
            count,
            hidden: Rc::default(),
            opened: Rc::default(),
        };
        // Up goes to the last folder on the way, « to the last behind it.
        let above = {
            let crumbs = Rc::clone(&line.crumbs);
            move || crumbs.borrow().last().map(|crumb| crumb.prefix.clone())
        };
        line.up.connect_clicked(line.opens(above));
        let last_hidden = {
            let (crumbs, hidden) = (Rc::clone(&line.crumbs), Rc::clone(&line.hidden));
            move || {
                let crumbs = crumbs.borrow();
                let last = hidden.get().checked_sub(1)?;
                crumbs.get(last).map(|crumb| crumb.prefix.clone())
            }
        };
        line.left_out.connect_clicked(line.opens(last_hidden));
        line
    }

    /// Opens the folder `target` gives, as a button is clicked.
    fn opens(&self, target: impl Fn() -> Option<String> + 'static) -> impl Fn(&gtk::Button) + 'static {
        let opened = Rc::clone(&self.opened);
        move |_| {
            if let (Some(prefix), Some(open)) = (target(), &*opened.borrow()) {
                open(prefix);
            }
        }
    }

    /// Has `opened` called with the folder a button goes to.
    pub(super) fn connect_opened(&self, opened: impl Fn(String) + 'static) {
        self.opened.replace(Some(Box::new(opened)));
    }

    /// The line's widget.
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.bar
    }

    /// Puts the keyboard on Up, while there is a folder above.
    pub(super) fn grab_focus(&self) -> bool {
        self.up.is_visible() && self.up.grab_focus()
    }

    /// Shows the way to the folder `prefix`, which has `count` items, of an
    /// archive with encrypted files if `locked`.
    pub(super) fn show(&self, prefix: &str, count: usize, locked: bool) {
        crate::window::widget_tree::remove_children(&self.way);
        let mut names = vec![(String::new(), self.archive.clone())];
        for (end, _) in prefix.match_indices('/') {
            let folder = &prefix[..end];
            let name = clean_member_name(folder.rsplit('/').next().unwrap_or(folder));
            names.push((format!("{folder}/"), name));
        }
        let (_, current) = names.pop().expect("the archive itself at least");
        let inside = !prefix.is_empty();
        if let Some((_, above)) = names.last() {
            let tip = format_message("Up to {folder} (Backspace)", &[("folder", above)]);
            self.up.set_tooltip_text(Some(&tip));
        }
        let crumbs = names
            .into_iter()
            .map(|(prefix, name)| {
                let label = gtk::Label::builder().label(&name).single_line_mode(true).build();
                let crumb = button(&label, "archive-crumb");
                crumb.set_tooltip_text(Some(&name));
                let target = prefix.clone();
                crumb.connect_clicked(self.opens(move || Some(target.clone())));
                let parts = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                parts.append(&crumb);
                parts.append(
                    &gtk::Box::builder()
                        .css_classes(["archive-chevron"])
                        .valign(gtk::Align::Center)
                        .build(),
                );
                self.way.append(&parts);
                Crumb { prefix, parts }
            })
            .collect();
        self.crumbs.replace(crumbs);
        self.up.set_visible(inside);
        self.way.set_visible(inside);
        self.current.set_visible(inside);
        self.current.set_text(&current);
        self.current.set_tooltip_text(Some(&current));
        let words = match (inside, locked) {
            // An empty folder says so in the list's place.
            (true, _) if count == 0 => String::new(),
            (false, true) => format!("{} · {}", count_text(count), gettext(LOCKED)),
            _ => count_text(count),
        };
        self.count.set_text(&words);
        crate::window::widget_tree::toggle_class(&self.count, "alone", !inside);
        // Tab stops at Up in every folder.
        settle_roving(&self.bar, true);
    }

    /// Shows what a line `width` wide, in a list whose room is `room` wide
    /// ([`super::ArchiveList::room`]), has room for, and settles its Tab
    /// stop.
    pub(super) fn fit(&self, width: i32, room: i32) {
        let is_narrow = room < NARROW;
        let crumbs = self.crumbs.borrow();
        let inside = !crumbs.is_empty();
        self.count
            .set_visible(!inside || (!is_narrow && !self.count.text().is_empty()));
        for crumb in crumbs.iter() {
            crumb.parts.set_visible(true);
        }
        self.left_out.set_visible(true);
        let natural = |part: &gtk::Widget| part.measure(gtk::Orientation::Horizontal, -1).1;
        let widths: Vec<i32> = crumbs
            .iter()
            .map(|crumb| natural(crumb.parts.upcast_ref()))
            .collect();
        let count = if self.count.is_visible() {
            natural(self.count.upcast_ref()) + GAP
        } else {
            0
        };
        // The bar's own edges with nothing in it but Up.
        let edges = 8 + 16;
        let free = width - edges - natural(self.up.upcast_ref()) - count;
        let left_out = natural(self.left_out.upcast_ref());
        let hidden = hidden_crumbs(&widths, natural(self.current.upcast_ref()), left_out, free);
        self.hidden.set(hidden);
        for (index, crumb) in crumbs.iter().enumerate() {
            crumb.parts.set_visible(index >= hidden);
        }
        self.left_out.set_visible(inside && hidden > 0 && !is_narrow);
        drop(crumbs);
        settle_roving(&self.bar, false);
    }

    /// What it shows, for tests: whether «, then the names, then the count.
    #[cfg(test)]
    pub(super) fn shown(&self) -> (bool, Vec<String>, String) {
        let mut names: Vec<String> = crate::window::widget_tree::descendants::<gtk::Label>(&self.way)
            .into_iter()
            .filter(WidgetExt::is_mapped)
            .map(|label| label.text().to_string())
            .collect();
        if self.current.is_mapped() {
            names.push(self.current.text().to_string());
        }
        let count = if self.count.is_mapped() {
            self.count.text().to_string()
        } else {
            String::new()
        };
        (self.left_out.is_mapped(), names, count)
    }
}

/// How many of the first crumbs, `widths` wide, go behind the «, itself
/// `left_out` wide, so that the rest and the name of the folder shown fit
/// in `room`. That name always shows.
fn hidden_crumbs(widths: &[i32], current: i32, left_out: i32, room: i32) -> usize {
    (0..widths.len())
        .find(|&hidden| {
            let lead = if hidden > 0 { left_out } else { 0 };
            lead + widths[hidden..].iter().sum::<i32>() + current <= room
        })
        .unwrap_or(widths.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first folders go behind « until the rest fits; the folder shown
    /// always stays.
    ///
    /// parity: PROP-045
    #[test]
    fn the_first_folders_go_behind_the_button_until_the_rest_fits() {
        let widths = [100, 60, 50];
        assert_eq!(hidden_crumbs(&widths, 70, 28, 280), 0);
        assert_eq!(hidden_crumbs(&widths, 70, 28, 279), 1);
        assert_eq!(hidden_crumbs(&widths, 70, 28, 208), 1);
        assert_eq!(hidden_crumbs(&widths, 70, 28, 207), 2);
        assert_eq!(hidden_crumbs(&widths, 70, 28, 10), 3);
        assert_eq!(hidden_crumbs(&[], 0, 28, 0), 0);
    }
}
