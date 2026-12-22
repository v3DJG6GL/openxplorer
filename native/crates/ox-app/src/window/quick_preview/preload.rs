// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview draws the first page of the files next to the one shown
//! while it rests, so a step to one shows it at once (#78).
//!
//! * Once no step came for [`REST`] and the file shown is read, the next
//!   file in the direction last stepped, then the one behind, then the
//!   second one ahead: one at a time, never beside the file shown being
//!   read. Only the files ← and → go through, so "Show only files with a
//!   preview" holds too.
//! * Only PDFs and office documents, whose pages take long to draw: their
//!   first page, two with Two pages, at the width the card draws them,
//!   into the pages kept ([`details_pane::preload_pages`]), which hold
//!   96 MB for every file and let go of all of them as the card closes.
//!   An office document is converted after the Preview pane's and before
//!   the views' thumbnails. A file that could not be drawn, or ran out of
//!   time, is not tried again while the card is open.
//! * Office documents up to [`LOCAL_DOCUMENT_LIMIT`]; PDFs of any size,
//!   as pdftoppm reads only the pages it draws. On a network share (and
//!   only with network previews on, as every preview there), only the next
//!   file, office documents up to [`NETWORK_DOCUMENT_LIMIT`], and never on
//!   a metered connection (owner, 2026-12-21). Nothing in power saver mode.
//! * A file is read as its preview is, found again and checked right
//!   before: never one a cloud client keeps online only.
//! * A step stops the preloading at once, unless it goes to the file being
//!   preloaded, which then goes on: an office document's conversion is
//!   then the one its preview waits for.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::kind::{self, Kind};
use super::{is_smb_location, BrowserWindow, QuickPreview};
use crate::window::details_pane::{self, PreviewPage};
use crate::folder_view::item::FileItem;

/// How long Quick preview rests on a file before the next ones are drawn.
const REST: Duration = Duration::from_millis(250);

/// The largest office document preloaded on this computer: a conversion
/// can take up to 15 s of one core.
const LOCAL_DOCUMENT_LIMIT: u64 = 20 * 1024 * 1024;

/// The largest office document preloaded from a network share, which is
/// read whole: 10 MB took 1.5 s on a slow share.
const NETWORK_DOCUMENT_LIMIT: u64 = 10 * 1024 * 1024;

/// Quick preview's preloading: its wait and what it draws.
#[derive(Default)]
pub(super) struct Preloader {
    /// The wait for the rest, then for the file shown to be read.
    timer: RefCell<Option<glib::SourceId>>,
    /// The file being preloaded, and what stops it.
    running: RefCell<Option<(String, gio::Cancellable)>>,
    /// The direction of the last step: 1 forward, -1 back.
    direction: Cell<isize>,
    /// The files that could not be drawn.
    failed: RefCell<HashSet<String>>,
}

impl Preloader {
    /// Notes a step from the file at `from` to the one at `to` among those
    /// ← and → go through.
    pub(super) fn note_step(&self, from: usize, to: usize) {
        if from != to {
            self.direction.set(if to > from { 1 } else { -1 });
        }
    }

    /// Stops the wait and the file being preloaded, unless it is `uri`,
    /// the file shown now.
    pub(super) fn stop_unless(&self, uri: Option<&str>) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
        let keep = matches!((&*self.running.borrow(), uri), (Some((running, _)), Some(uri)) if running == uri);
        if !keep {
            if let Some((_, cancellation)) = self.running.take() {
                cancellation.cancel();
            }
        }
    }

    /// The direction of the last step, forward until one came.
    fn direction(&self) -> isize {
        match self.direction.get() {
            0 => 1,
            direction => direction,
        }
    }
}

/// Where a file next to the one shown is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// On this computer.
    Local,
    /// On a network share, over a connection that is metered or not.
    Network { metered: bool },
}

/// Whether a file next to the one shown is preloaded: the `nth` in turn
/// (0, the next one), an office document (`document`) or a PDF of `size`
/// bytes, at `place`. Nothing is in power saver mode ([`saves_power`]).
fn may_preload(nth: usize, document: bool, size: u64, place: Place) -> bool {
    match place {
        Place::Local => !document || size <= LOCAL_DOCUMENT_LIMIT,
        Place::Network { metered } => nth == 0 && !metered && (!document || size <= NETWORK_DOCUMENT_LIMIT),
    }
}

/// Whether the computer is in power saver mode.
fn saves_power() -> bool {
    gio::PowerProfileMonitor::get_default().is_power_saver_enabled()
}

impl BrowserWindow {
    /// Stops the preloading for a step to `item`, unless it is the file
    /// being preloaded, and preloads the files next to it once the card
    /// rests ([`REST`]).
    pub(super) fn preload_after_step(&self, item: &FileItem) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        preview.preload.stop_unless(Some(&item.entry().uri));
        self.preload_after(REST);
    }

    /// Preloads the files next to the one shown after `wait`, or later
    /// while that one is still read.
    fn preload_after(&self, wait: Duration) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let window = self.downgrade();
        let timer = glib::timeout_add_local_once(wait, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            let Some(preview) = window.quick_preview() else {
                return;
            };
            preview.preload.timer.replace(None);
            if preview.pane.is_reading() || preview.preload.running.borrow().is_some() {
                window.preload_after(REST);
            } else {
                window.preload_next(0);
            }
        });
        if let Some(before) = preview.preload.timer.replace(Some(timer)) {
            before.remove();
        }
    }

    /// Preloads the `nth` file next to the one shown, and then the ones
    /// after it, one at a time.
    fn preload_next(&self, nth: usize) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let Some((index, count)) = self.quick_preview_place() else {
            return;
        };
        let direction = preview.preload.direction();
        let offsets = [direction, -direction, 2 * direction];
        for (nth, offset) in offsets.iter().enumerate().skip(nth) {
            let Some(next) = index.checked_add_signed(*offset).filter(|&next| next < count) else {
                continue;
            };
            let Some((_, item)) = self.quick_preview_item_at(next) else {
                continue;
            };
            let Some(page) = self.page_to_preload(preview, &item, nth) else {
                continue;
            };
            let cancellation = gio::Cancellable::new();
            preview
                .preload
                .running
                .replace(Some((item.entry().uri.clone(), cancellation.clone())));
            let width = preview.pane.fitted_page_width();
            let count = if preview.controls.page_layout().0 { 2 } else { 1 };
            let (window, uri) = (self.downgrade(), item.entry().uri.clone());
            glib::spawn_future_local(async move {
                let drawn = details_pane::preload_pages(page, width, count, cancellation.clone()).await;
                let Some(window) = window.upgrade() else {
                    return;
                };
                let Some(preview) = window.quick_preview() else {
                    return;
                };
                if !drawn && !cancellation.is_cancelled() {
                    preview.preload.failed.borrow_mut().insert(uri);
                }
                let ours = matches!(&*preview.preload.running.borrow(), Some((_, running)) if *running == cancellation);
                if ours {
                    preview.preload.running.replace(None);
                    if !cancellation.is_cancelled() {
                        window.preload_next(nth + 1);
                    }
                }
            });
            return;
        }
    }

    /// The page of `item`, the `nth` file next to the one shown, to
    /// preload ([`may_preload`]), if any.
    fn page_to_preload(&self, preview: &QuickPreview, item: &FileItem, nth: usize) -> Option<PreviewPage> {
        let entry = item.entry();
        if preview.preload.failed.borrow().contains(&entry.uri) {
            return None;
        }
        let folder_uri = self.current_uri().unwrap_or_default();
        let rules = self.preview_rules(&folder_uri, std::slice::from_ref(item));
        let target = entry.meta.recent_target.as_deref().unwrap_or(&entry.uri);
        let on_network = rules.remote || is_smb_location(target);
        let withheld = !rules.remote_previews && on_network;
        if kind::kind_of(entry, withheld) != Kind::Pane {
            return None;
        }
        let page = self.quick_pane_content(item, rules).page;
        let document = match &page {
            PreviewPage::Pdf(_) => false,
            PreviewPage::Document(..) => true,
            _ => return None,
        };
        let place = if on_network {
            Place::Network {
                metered: gio::NetworkMonitor::default().is_network_metered(),
            }
        } else {
            Place::Local
        };
        let size = entry.size.unwrap_or(u64::MAX);
        (may_preload(nth, document, size, place) && !saves_power() && preview.pane.is_mapped()).then_some(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On this computer the next three files are preloaded, office
    /// documents up to 20 MB and PDFs of any size; on a network share
    /// only the next one, office documents up to 10 MB, never on a
    /// metered connection.
    ///
    /// parity: VIEW-086
    #[test]
    fn preloading_keeps_to_its_limits() {
        const MB: u64 = 1024 * 1024;
        let share = Place::Network { metered: false };
        for nth in 0..3 {
            assert!(may_preload(nth, true, 20 * MB, Place::Local));
            assert!(may_preload(nth, false, 900 * MB, Place::Local));
        }
        assert!(!may_preload(0, true, 20 * MB + 1, Place::Local));
        assert!(may_preload(0, true, 10 * MB, share));
        assert!(!may_preload(0, true, 10 * MB + 1, share));
        assert!(may_preload(0, false, 900 * MB, share));
        assert!(!may_preload(1, false, MB, share), "only the next file");
        let metered = Place::Network { metered: true };
        assert!(!may_preload(0, false, MB, metered), "metered");
    }
}
