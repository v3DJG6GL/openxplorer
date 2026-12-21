// SPDX-License-Identifier: AGPL-3.0-only
//! Emblems over a listed item's icon: the link glyph on a symbolic link
//! or a `.desktop` launcher, as Dolphin and Windows (its shortcut arrow)
//! mark one (VIEW-074), and the lock on
//! an item GIO reports as not writable, the parity behaviour. Dolphin's
//! `KFileItem::overlays` locks items that are not readable instead; an item
//! the user cannot change is the more useful warning in a file manager
//! that writes. Mounted network locations carry the green network bar
//! instead ([`super::Art::Network`]). Search results carry no emblems:
//! the search index does not record links or write access.
//!
//! Settings › Files and folders can leave the lock out
//! (`lockEmblems`), as Windows 11 marks no read-only item.
//!
//! In a folder of a Git repository, an item Git reports as not clean
//! carries its Git status in the bottom-right corner while Settings ›
//! Files & folders › "Show Git status in repositories" shows badges: the
//! Git status column's icon, in its colour. A clean item carries none.
//!
//! An emblem is a real bundled glyph on a small plate in the window's
//! background colour, a little outside the icon's corner, so it reads on
//! any artwork; all three are of one size. The link sits in the
//! bottom-left corner, where Windows draws the shortcut arrow; the lock
//! in the top-right corner, clear of the zip badge in the bottom-right,
//! which a Git badge covers.

use std::cell::Cell;

use gtk::prelude::*;
use ox_core::entry::Entry;
use ox_core::git::GitStatus;

use super::Icon;
use crate::window::widget_tree::toggle_class;

thread_local! {
    /// Whether Settings shows the lock on items the user cannot change.
    static LOCKS_SHOWN: Cell<bool> = const { Cell::new(true) };
    /// Whether Settings shows the Git status on items' icons.
    static GIT_BADGES_SHOWN: Cell<bool> = const { Cell::new(false) };
}

/// Follows Settings' "Mark items you can't change with a lock": when it
/// changed, the views draw their items again, as for new file icons.
pub(crate) fn follow_lock_emblems(shown: bool) {
    if LOCKS_SHOWN.replace(shown) != shown {
        super::file_icons::count_new_generation();
    }
}

/// Whether locks are drawn.
pub(super) fn locks_shown() -> bool {
    LOCKS_SHOWN.get()
}

/// Follows Settings' "Show Git status in repositories": when its badges
/// were turned on or off, the views draw their items again, as for the
/// lock.
pub(crate) fn follow_git_badges(shown: bool) {
    if GIT_BADGES_SHOWN.replace(shown) != shown {
        super::file_icons::count_new_generation();
    }
}

/// Whether Git badges are drawn.
pub(crate) fn git_badges_shown() -> bool {
    GIT_BADGES_SHOWN.get()
}

/// The icon of the Git status `status`, in the Git status column and on
/// an item's icon.
pub(crate) const fn git_status_icon(status: GitStatus) -> Icon {
    match status {
        GitStatus::Modified => Icon::CircleEditFilled,
        GitStatus::Added => Icon::AddCircleFilled,
        GitStatus::Renamed => Icon::ArrowCircleRightFilled,
        GitStatus::Deleted => Icon::SubtractCircleFilled,
        GitStatus::Untracked => Icon::QuestionCircle,
        GitStatus::Ignored => Icon::Prohibited,
        GitStatus::Conflicted => Icon::WarningFilled,
    }
}

/// The icon of the Git status `status` on an item's icon: the Git status
/// column's, those drawn as outlines in the design for 12 pixels, whose
/// lines are heavy enough to read at a badge's size.
const fn git_badge_icon(status: GitStatus) -> Icon {
    match status {
        GitStatus::Untracked => Icon::QuestionCircle12,
        GitStatus::Ignored => Icon::Prohibited12,
        _ => git_status_icon(status),
    }
}

/// Marks `widget` with the class of `status` (`git-modified` and the
/// like, coloured by folder-views.css), and no other.
pub(crate) fn show_git_status_class(widget: &impl IsA<gtk::Widget>, status: Option<GitStatus>) {
    for other in GitStatus::ALL {
        toggle_class(widget, &format!("git-{}", other.key()), Some(other) == status);
    }
}

/// The CSS class of every emblem, for the skin's plate.
const EMBLEM_CLASS: &str = "emblem";
/// The CSS class of an emblem under [`FULL_EMBLEM`], on a row's icon.
const SMALL_EMBLEM_CLASS: &str = "small";
/// The CSS class of an emblem over [`LARGE_EMBLEM`], on Extra large icons.
const LARGE_EMBLEM_CLASS: &str = "large";
/// The largest emblem whose plate, its corners a fifth of its edge, still
/// covers the corner of the icon.
const LARGE_EMBLEM: i32 = 48;
/// The edge of an emblem on icons of 32 to 48 pixels.
const FULL_EMBLEM: i32 = 16;

/// The emblems an item's icon carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Emblems {
    /// The item is a symbolic link or a launcher: a shortcut.
    pub(crate) link: bool,
    /// The user cannot change the item.
    pub(crate) read_only: bool,
    /// What Git says of the item, when it is not clean.
    pub(crate) git: Option<GitStatus>,
}

impl Emblems {
    /// The emblems of a listed item. Shares in a server listing and items
    /// in the Recycle Bin carry none: they are not the user's files to
    /// write, and a lock on every one of them would say nothing.
    pub(crate) fn for_entry(entry: &Entry) -> Self {
        let is_plain_item = !entry.is_virtual && entry.trash_orig_path.is_none();
        Self {
            link: is_plain_item && (entry.is_symlink || is_launcher(entry)),
            read_only: is_plain_item && entry.can_write == Some(false),
            git: None,
        }
    }

    /// True when the icon carries no emblem.
    pub(crate) fn is_empty(self) -> bool {
        !self.link && !self.read_only && self.git.is_none()
    }
}

/// Whether `entry` is a `.desktop` launcher, a shortcut as Windows has
/// them: a file of the desktop-entry type, or named `.desktop` where GIO
/// gave no type.
fn is_launcher(entry: &Entry) -> bool {
    let is_file = !entry.is_dir;
    let by_type = entry.content_type.as_deref() == Some("application/x-desktop");
    let by_name = entry.content_type.is_none() && entry.name.to_ascii_lowercase().ends_with(".desktop");
    is_file && (by_type || by_name)
}

/// An emblem's edge for an icon `size` pixels high: half the icon up to 32
/// pixels, never under 8, so the glyph stays legible on 16-pixel rows; then
/// [`FULL_EMBLEM`], which on Tiles' and Medium icons' 48 pixels is a third
/// of the icon, and that third on larger ones.
fn emblem_size(size: i32) -> i32 {
    ((size + 1) / 2).clamp(8, FULL_EMBLEM).max(size / 3)
}

/// The emblem images, laid over an icon once an item needs one.
#[derive(Debug)]
pub(super) struct EmblemPieces {
    /// The link glyph, bottom left.
    pub(super) link: gtk::Image,
    /// The lock, top right.
    pub(super) lock: gtk::Image,
    /// The Git status, bottom right.
    pub(super) git: gtk::Image,
}

impl EmblemPieces {
    pub(super) fn new() -> Self {
        Self {
            link: emblem_image(Icon::Link, gtk::Align::Start, gtk::Align::End),
            lock: emblem_image(Icon::ShieldLock, gtk::Align::End, gtk::Align::Start),
            git: emblem_image(Icon::CircleEditFilled, gtk::Align::End, gtk::Align::End),
        }
    }

    /// Shows the emblems of `emblems` over an icon `size` pixels high.
    pub(super) fn show(&self, emblems: Emblems, size: i32) {
        let git = emblems.git.map_or(Icon::CircleEditFilled, git_badge_icon);
        show_git_status_class(&self.git, emblems.git);
        let edge = emblem_size(size);
        // At a badge's size the shield round the lock and the chain's thin
        // lines blur: plain, solid designs take their place.
        let (link, lock) = if edge <= FULL_EMBLEM {
            (Icon::Link12Filled, Icon::LockClosed12Filled)
        } else {
            (Icon::Link, Icon::ShieldLock)
        };
        let pieces = [
            (&self.link, link, emblems.link),
            (&self.lock, lock, emblems.read_only),
            (&self.git, git, emblems.git.is_some()),
        ];
        for (image, icon, is_shown) in pieces {
            image.set_icon_name(Some(icon.name()));
            toggle_class(image, SMALL_EMBLEM_CLASS, edge < FULL_EMBLEM);
            toggle_class(image, LARGE_EMBLEM_CLASS, edge > LARGE_EMBLEM);
            image.set_pixel_size(edge);
            super::keep_loaded(image, icon.name(), edge);
            image.set_visible(is_shown);
        }
    }

    /// The least width and height that keep two emblems shown on the same
    /// side apart: a preview can be narrower or lower than its icon.
    pub(super) fn least_room(&self) -> (i32, i32) {
        let room = |other: &gtk::Image| {
            let both = other.is_visible() && self.git.is_visible();
            if both {
                2 * self.git.pixel_size()
            } else {
                0
            }
        };
        (room(&self.link), room(&self.lock))
    }
}

/// A hidden emblem image of `icon`, aligned to its corner.
fn emblem_image(icon: Icon, halign: gtk::Align, valign: gtk::Align) -> gtk::Image {
    let image = super::decorative_image();
    image.set_icon_name(Some(icon.name()));
    image.set_halign(halign);
    image.set_valign(valign);
    image.add_css_class(EMBLEM_CLASS);
    image.set_visible(false);
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::{Art, ArtImage};
    use crate::test_support::{file_entry, folder_entry};

    /// A symbolic link carries the link glyph in the bottom-left corner and
    /// an item the user cannot write the lock in the top-right; a share
    /// in a server listing and a deleted item carry none, and an image
    /// shown again for a plain file hides them.
    ///
    /// parity: LOOK-017
    #[gtk::test]
    fn links_and_read_only_items_carry_their_emblems() {
        let mut link = folder_entry("Projects");
        link.is_symlink = true;
        let mut read_only = file_entry("hosts");
        read_only.can_write = Some(false);
        let mut share = folder_entry("Media");
        share.is_virtual = true;
        share.can_write = Some(false);
        let mut deleted = file_entry("old.txt");
        deleted.can_write = Some(false);
        deleted.trash_orig_path = Some("/home/user/old.txt".into());

        let both = Emblems {
            link: true,
            read_only: true,
            git: None,
        };
        assert_eq!(
            Emblems::for_entry(&link),
            Emblems {
                link: true,
                ..Emblems::default()
            }
        );
        assert_eq!(
            Emblems::for_entry(&read_only),
            Emblems {
                read_only: true,
                ..Emblems::default()
            }
        );
        assert!(Emblems::for_entry(&share).is_empty());
        assert!(Emblems::for_entry(&deleted).is_empty());
        assert!(Emblems::for_entry(&file_entry("notes.txt")).is_empty());
        // A launcher is a shortcut too, and carries the arrow as a link does
        // (VIEW-074).
        let mut launcher = file_entry("Calculator.desktop");
        launcher.content_type = Some("application/x-desktop".into());
        assert_eq!(
            Emblems::for_entry(&launcher),
            Emblems {
                link: true,
                ..Emblems::default()
            }
        );

        let image = ArtImage::new(Art::Folder, 16);
        image.set_emblems(both, 16);
        let pieces = image.emblem_pieces().expect("the emblems were made");
        let names = || [&pieces.link, &pieces.lock].map(gtk::Image::icon_name);
        let small = [Icon::Link12Filled, Icon::LockClosed12Filled].map(|icon| Some(icon.name().into()));
        assert_eq!(names(), small);
        assert!(pieces.link.is_visible() && pieces.lock.is_visible());
        assert_eq!(pieces.link.pixel_size(), 8);
        assert_eq!(
            (pieces.link.halign(), pieces.link.valign()),
            (gtk::Align::Start, gtk::Align::End)
        );
        assert_eq!(
            (pieces.lock.halign(), pieces.lock.valign()),
            (gtk::Align::End, gtk::Align::Start)
        );
        assert!(pieces.link.has_css_class(EMBLEM_CLASS));

        image.set_emblems(Emblems::default(), 48);
        assert!(!pieces.link.is_visible() && !pieces.lock.is_visible());
        assert_eq!(names(), small);
        image.set_emblems(both, 96);
        assert_eq!(pieces.lock.pixel_size(), 32);
        let large = [Icon::Link, Icon::ShieldLock].map(|icon| Some(icon.name().into()));
        assert_eq!(names(), large);

        // Settings can leave the lock out, as Windows 11 draws none; the
        // link stays, as Windows' shortcut arrow does.
        follow_lock_emblems(false);
        image.set_emblems(both, 16);
        assert!(pieces.link.is_visible() && !pieces.lock.is_visible());
        follow_lock_emblems(true);
    }

    /// While Settings shows Git badges, an item Git reports as changed
    /// carries its status's icon, in its colour, in the bottom-right
    /// corner, the one the link and the lock leave free, at the size of
    /// the mockup: 16 pixels on a tile's 48; a clean item carries none, and with badges off no item
    /// does.
    ///
    /// parity: VIEW-065
    #[gtk::test]
    fn a_changed_item_carries_its_git_status_bottom_right_while_badges_show() {
        let image = ArtImage::new(Art::Folder, 48);
        let conflicted = Emblems {
            git: Some(GitStatus::Conflicted),
            ..Emblems::default()
        };
        follow_git_badges(true);
        image.set_emblems(conflicted, 48);
        let pieces = image.emblem_pieces().expect("the emblems were made");
        assert!(pieces.git.is_visible());
        assert_eq!(
            pieces.git.icon_name().as_deref(),
            Some(Icon::WarningFilled.name())
        );
        assert_eq!(
            (pieces.git.halign(), pieces.git.valign()),
            (gtk::Align::End, gtk::Align::End)
        );
        assert_eq!(pieces.git.pixel_size(), 16);
        let sizes = [16, 24, 32, 48, 96, 256].map(emblem_size);
        assert_eq!(sizes, [8, 12, 16, 16, 32, 85]);
        assert!(pieces.git.has_css_class(EMBLEM_CLASS) && pieces.git.has_css_class("git-conflicted"));
        assert_eq!(image.shown_emblems(), conflicted);

        image.set_emblems(Emblems::default(), 48);
        assert!(!pieces.git.is_visible(), "a clean item carries none");
        assert!(!pieces.git.has_css_class("git-conflicted"));

        follow_git_badges(false);
        image.set_emblems(conflicted, 48);
        assert!(!pieces.git.is_visible(), "badges off");
    }

    /// Untracked and Ignored, drawn as outlines, take the heavier design
    /// for 12 pixels on an item's icon of any size, and the usual one in
    /// the Git status column.
    ///
    /// parity: VIEW-065
    #[gtk::test]
    fn an_outlined_git_status_is_drawn_heavier_on_an_icon_than_in_the_column() {
        let heavier = [
            (GitStatus::Untracked, Icon::QuestionCircle12, Icon::QuestionCircle),
            (GitStatus::Ignored, Icon::Prohibited12, Icon::Prohibited),
        ];
        follow_git_badges(true);
        for (status, on_an_icon, in_the_column) in heavier {
            for size in [16, 48, 96] {
                let image = ArtImage::new(Art::Folder, size);
                let emblems = Emblems {
                    git: Some(status),
                    ..Emblems::default()
                };
                image.set_emblems(emblems, size);
                let pieces = image.emblem_pieces().expect("the emblems were made");
                let shown = pieces.git.icon_name();
                assert_eq!(shown.as_deref(), Some(on_an_icon.name()), "{size}");
            }
            assert_eq!(git_status_icon(status), in_the_column);
        }
        follow_git_badges(false);
    }
}
