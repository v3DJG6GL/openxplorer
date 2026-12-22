// SPDX-License-Identifier: AGPL-3.0-only
//! Reading an archive for its list ([`super::ArchiveList`]), and what shows
//! instead: its icon and a ring while it is read, and why there is no list.
//!
//! An archive is read because it was selected, not because the user opened
//! it. So a file kept online only is never read (DEV-016), nor one on a
//! network file system with network previews off (VIEW-058); no password is
//! asked, nothing is unpacked to disk, and the reading ends at
//! [`ContentsLimits::PREVIEW`] or as another file is selected.

use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use ox_core::archive::{ArchiveContents, ContentsLimits};
use ox_core::i18n::gettext;
use ox_core::transfer::Cancellation;

use crate::i18n::message_id;
use crate::icons::{Art, ArtImage};
use crate::progress_ring::ProgressRing;
use crate::window::details_pane::NO_PREVIEW;
use crate::window::quick_preview::{readable_path, reduces_motion, Unread};

/// When the ring shows, and when its words do, counted from the ring.
const RING_AFTER: Duration = Duration::from_millis(500);
const WORDS_AFTER: Duration = Duration::from_millis(1500);
const LOADING: &str = message_id("Loading preview…");

/// The icon's size, the ring's, and the room under each, in pixels.
const ICON: i32 = 96;
const RING: i32 = 32;
const GAP: i32 = 12;
/// The words' widest line.
const WORDS_WIDTH: i32 = 360;
/// What the words may need under the icon: a low room has the icon higher
/// from the start, so that it does not move for them.
const UNDER_ICON: i32 = 104;

/// Why an archive has no list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::window) enum Unlisted {
    /// It is kept online only.
    OnlineOnly,
    /// It may not be read, or cannot be, with the reason to show, if any.
    Failed(Option<String>),
}

/// Reads what the archive at `uri` holds; with `local_only` (network
/// previews off) only one on no network file system. `cancellable` ends it.
pub(in crate::window) async fn read_archive(
    uri: String,
    local_only: bool,
    cancellable: &gio::Cancellable,
) -> Result<ArchiveContents, Unlisted> {
    match readable_path(uri.clone(), local_only).await {
        Ok(_) => {}
        // One with no path of its own is read by GIO where network previews
        // are on.
        Err(Unread::Refused) if !local_only => {}
        Err(Unread::Refused) => return Err(Unlisted::Failed(None)),
        Err(Unread::OnlineOnly) => return Err(Unlisted::OnlineOnly),
    }
    let cancellation = Cancellation::new();
    let stop = cancellation.clone();
    let handler = cancellable.connect_cancelled(move |_| stop.cancel());
    let read = crate::archive_view::archive_browser()
        .contents_in_background(uri, ContentsLimits::PREVIEW, cancellation)
        .await;
    if let Some(handler) = handler {
        cancellable.disconnect_cancelled(handler);
    }
    read.map_err(|error| Unlisted::Failed(Some(error.to_string())))
}

/// Waits for `reading`, and has `show` show the loading page of a file with
/// the icon `art` once that takes longer than [`RING_AFTER`].
pub(in crate::window) async fn with_loading_page<T>(
    reading: impl Future<Output = T>,
    art: Art,
    show: impl FnOnce(&gtk::Widget),
) -> T {
    let mut reading = pin!(reading);
    if let Ok(read) = glib::future_with_timeout(RING_AFTER, &mut reading).await {
        return read;
    }
    show(&loading_page(art));
    reading.await
}

/// The icon `art` over a ring, with "Loading preview…" under it after
/// [`WORDS_AFTER`], or at once where nothing moves.
fn loading_page(art: Art) -> gtk::Widget {
    let under = gtk::Box::new(gtk::Orientation::Vertical, GAP);
    let ring = ProgressRing::new(RING);
    ring.set_halign(gtk::Align::Center);
    under.append(&ring);
    let page = icon_page(art, &under);
    let words = first_line(LOADING);
    let under = under.downgrade();
    let say = move || {
        if let Some(under) = under.upgrade() {
            under.append(&words);
            let said = words.text();
            crate::announcement::announce(&words, &said, gtk::AccessibleAnnouncementPriority::Medium);
        }
    };
    if reduces_motion(&page) {
        say();
    } else {
        glib::timeout_add_local_once(WORDS_AFTER, say);
    }
    page
}

/// "No preview available." under the icon `art`, and under that `reason`.
pub(in crate::window) fn failure_page(art: Art, reason: Option<&str>) -> gtk::Widget {
    let under = gtk::Box::new(gtk::Orientation::Vertical, 0);
    under.append(&first_line(NO_PREVIEW));
    if let Some(reason) = reason {
        under.append(
            &gtk::Label::builder()
                .label(reason)
                .wrap(true)
                .justify(gtk::Justification::Center)
                .css_classes(["archive-reason"])
                .build(),
        );
    }
    icon_page(art, &under)
}

/// `words`, translated, as the first line under an icon.
fn first_line(words: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(gettext(words))
        .wrap(true)
        .justify(gtk::Justification::Center)
        .css_classes(["archive-state"])
        .build()
}

/// The icon `art` where "No preview available." has it, in the middle with
/// one line under it, whatever `under` it holds.
fn icon_page(art: Art, under: &gtk::Box) -> gtk::Widget {
    let page = gtk::Box::builder()
        .hexpand(true)
        .vexpand(true)
        .overflow(gtk::Overflow::Hidden)
        .css_classes(["archive-page"])
        .build();
    page.append(&ArtImage::new(art, ICON));
    page.append(under);
    page.set_layout_manager(Some(glib::Object::new::<IconLayout>()));
    page.upcast()
}

mod imp {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::{icon_top, GAP, ICON, WORDS_WIDTH};

    /// Lays out an [`super::icon_page`]: its first child the icon, its last
    /// what is under it. It asks for no room of its own.
    #[derive(Debug, Default)]
    pub(crate) struct IconLayout;

    #[glib::object_subclass]
    impl ObjectSubclass for IconLayout {
        const NAME: &'static str = "OxArchiveIconLayout";
        type Type = super::IconLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for IconLayout {}

    impl LayoutManagerImpl for IconLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::ConstantSize
        }

        fn measure(&self, page: &gtk::Widget, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            // GTK wants the children asked before they are placed.
            let mut child = page.first_child();
            while let Some(asked) = child {
                asked.measure(gtk::Orientation::Horizontal, -1);
                child = asked.next_sibling();
            }
            (0, 0, -1, -1)
        }

        fn allocate(&self, page: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let (Some(icon), Some(under)) = (page.first_child(), page.last_child()) else {
                return;
            };
            let top = icon_top(height);
            let left = (width - ICON) / 2;
            icon.size_allocate(&gtk::Allocation::new(left, top, ICON, ICON), -1);
            let least = under.measure(gtk::Orientation::Horizontal, -1).0;
            let words = (width - 32).min(WORDS_WIDTH).max(least);
            let tall = under.measure(gtk::Orientation::Vertical, words).1;
            let place = gtk::Allocation::new((width - words) / 2, top + ICON + GAP, words, tall);
            under.size_allocate(&place, -1);
        }
    }
}

glib::wrapper! {
    /// The layout of an [`icon_page`].
    pub(crate) struct IconLayout(ObjectSubclass<imp::IconLayout>)
        @extends gtk::LayoutManager;
}

/// Where the icon starts in a room `height` pixels high.
fn icon_top(height: i32) -> i32 {
    let middle = (height - ICON - GAP - 20) / 2;
    middle.min(height - ICON - GAP - UNDER_ICON).max(GAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icon is where "No preview available." alone has it, and in a low
    /// room higher, so that the reason fits.
    ///
    /// parity: PROP-045
    #[test]
    fn the_icon_leaves_room_for_the_words_under_it() {
        assert_eq!(icon_top(640), 256);
        assert_eq!(icon_top(320), 96);
        assert_eq!(icon_top(280), 68);
        assert_eq!(icon_top(120), 12);
    }
}
