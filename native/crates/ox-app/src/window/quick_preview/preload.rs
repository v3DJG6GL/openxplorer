// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview draws the first page of the files next to the one shown
//! while it rests, so a step to one shows it at once (#78).
//!
//! * Once no step came for [`REST`] and the file shown is read, the next
//!   file in the direction last stepped, then the one behind, then the
//!   second one ahead: one at a time, never beside the file shown being
//!   read. Only the files ← and → go through, so "Show only files with a
//!   preview" holds too.
//! * PDFs and office documents, whose pages take long to draw: their
//!   first page, two with Two pages, at the width the card draws them,
//!   into the pages kept ([`details_pane::preload_pages`]), which hold
//!   192 MB for every file and let go of all of them as the card closes.
//!   An office document is converted after the Preview pane's and before
//!   the views' thumbnails. Pictures too, read as the card reads them, to
//!   fit its room, and kept in the same 192 MB ([`preload_picture`]); one
//!   the app cannot decode, which the desktop's thumbnailer makes, is not.
//!   Texts, tables and archives show fast enough without, and videos and
//!   music are never read ahead. A file that could not be read, or ran out
//!   of time, is not tried again while the card is open.
//! * Office documents up to [`LOCAL_DOCUMENT_LIMIT`], pictures up to
//!   [`LOCAL_PICTURE_LIMIT`]; PDFs of any size, as pdftoppm reads only the
//!   pages it draws. On a network share (and only with network previews
//!   on, as every preview there), only the next file, office documents and
//!   pictures up to [`NETWORK_LIMIT`], and never on a metered connection
//!   (owner, 2026-12-21). Nothing in power saver mode. Where a file is,
//!   and its size, are asked of the file opened, off the main thread: an
//!   NFS, sshfs or `GVfs` mount counts as a share.
//! * A file is read as its preview is, found again and checked right
//!   before: never one a cloud client keeps online only.
//! * An office document only read ahead, never shown, leaves nothing
//!   behind: its PDF goes from the cache as the card closes, unless it was
//!   there before.
//! * A step stops the preloading at once, unless it goes to the file being
//!   preloaded, which then goes on: an office document's conversion is
//!   then the one its preview waits for.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

use super::kind::{self, Kind};
use super::{is_smb_location, BrowserWindow, QuickPreview};
use crate::folder_view::item::FileItem;
use crate::window::details_pane::{self, Preloaded, PreviewFile, PreviewPage};

/// How long Quick preview rests on a file before the next ones are drawn.
const REST: Duration = Duration::from_millis(250);

/// The largest office document preloaded on this computer: a conversion
/// can take up to 15 s of one core.
const LOCAL_DOCUMENT_LIMIT: u64 = 20 * 1024 * 1024;

/// The largest picture preloaded on this computer: one of 50 MB, a
/// camera's largest JPEG or PNG, decodes in about a second.
const LOCAL_PICTURE_LIMIT: u64 = 50 * 1024 * 1024;

/// The largest office document or picture preloaded from a network share,
/// which is read whole: 10 MB took 1.5 s on a slow share.
const NETWORK_LIMIT: u64 = 10 * 1024 * 1024;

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
    /// The card reads the file it shows itself.
    card_reads: Cell<bool>,
    /// The files shown since the card opened.
    shown: RefCell<HashSet<String>>,
    /// The PDFs office documents were converted to here, which were not in
    /// the cache before, by document.
    converted: RefCell<Vec<(String, PathBuf)>>,
}

impl Preloader {
    /// Notes a step from the file at `from` to the one at `to` among those
    /// ← and → go through.
    pub(super) fn note_step(&self, from: usize, to: usize) {
        self.card_reads.set(false);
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
        let keep =
            matches!((&*self.running.borrow(), uri), (Some((running, _)), Some(uri)) if running == uri);
        if !keep {
            if let Some((_, cancellation)) = self.running.take() {
                cancellation.cancel();
            }
        }
    }

    /// The card reads the file it shows itself, or is done with it.
    pub(super) fn note_card_reads(&self, reads: bool) {
        self.card_reads.set(reads);
    }

    /// Stops it all as the card closes, and removes the PDFs converted
    /// here of the documents never shown ([`Self::remove_unshown`]).
    pub(super) fn close(&self) {
        self.stop_unless(None);
        self.failed.borrow_mut().clear();
        self.card_reads.set(false);
        self.remove_unshown();
        self.shown.borrow_mut().clear();
    }

    /// Removes from the cache the PDFs converted here of the documents
    /// not shown since the card opened, and forgets the others.
    fn remove_unshown(&self) {
        let converted = std::mem::take(&mut *self.converted.borrow_mut());
        let unshown: Vec<PathBuf> = {
            let shown = self.shown.borrow();
            converted
                .into_iter()
                .filter(|(uri, _)| !shown.contains(uri))
                .map(|(_, pdf)| pdf)
                .collect()
        };
        let converter = crate::thumbnails::documents::converter();
        if let (false, Some(converter)) = (unshown.is_empty(), converter) {
            gio::spawn_blocking(move || {
                for pdf in unshown {
                    converter.forget_converted(&pdf);
                }
            });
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

/// What a file next to the one shown is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Pdf,
    Document,
    Picture,
}

/// Whether a file next to the one shown is preloaded: the `nth` in turn
/// (0, the next one), `what` it is, of `size` bytes, at `place`. Nothing
/// is in power saver mode ([`saves_power`]).
fn may_preload(nth: usize, what: What, size: u64, place: Place) -> bool {
    match (place, what) {
        (Place::Local, What::Pdf) => true,
        (Place::Local, What::Document) => size <= LOCAL_DOCUMENT_LIMIT,
        (Place::Local, What::Picture) => size <= LOCAL_PICTURE_LIMIT,
        (Place::Network { metered }, _) => {
            nth == 0 && !metered && (what == What::Pdf || size <= NETWORK_LIMIT)
        }
    }
}

/// What is read ahead of a file.
enum Ahead {
    /// A PDF's or office document's first pages.
    Pages(PreviewPage),
    /// A picture.
    Picture(PreviewFile),
}

/// Reads the picture `file` to fit `edge` device pixels, as the card reads
/// it ([`super::decode_picture`]), into what is kept
/// ([`details_pane::keep_picture`]), unless it is kept already; only a
/// plain file, found again and checked right before, and only if `allows`
/// its size and whether it is on a network file system.
async fn preload_picture(
    file: PreviewFile,
    edge: i32,
    allows: impl Fn(u64, bool) -> bool + Send + 'static,
    cancellation: gio::Cancellable,
) -> Preloaded {
    let mut preloaded = Preloaded::default();
    if details_pane::kept_picture(&file, edge).is_some() {
        preloaded.drawn = true;
        return preloaded;
    }
    let Ok(path) = super::readable_path(file.uri.clone(), file.local_only).await else {
        return preloaded;
    };
    let read = gio::spawn_blocking(move || {
        // Taken before it is opened: a file replaced in between is found
        // otherwise when shown, and read anew.
        let version = crate::thumbnails::documents::Version::of(&path);
        let opened = super::open_plain_file(&path)?;
        let size = opened.metadata().ok()?.len();
        if !allows(size, crate::thumbnails::is_on_network_filesystem(&path)) {
            return Some(Err(()));
        }
        let (texture, own_width, size) = super::decode_picture(opened, edge, &cancellation)?;
        Some(Ok(details_pane::KeptPicture {
            texture,
            own_width,
            size,
            path,
            version,
        }))
    })
    .await
    .ok()
    .flatten();
    match read {
        Some(Ok(picture)) => {
            details_pane::keep_picture(&file, edge, picture);
            preloaded.drawn = true;
        }
        Some(Err(())) => preloaded.refused = true,
        None => {}
    }
    preloaded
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
        preview
            .preload
            .shown
            .borrow_mut()
            .insert(item.entry().uri.clone());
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
            if reads_held()
                || preview.pane.is_reading()
                || preview.preload.card_reads.get()
                || preview.preload.running.borrow().is_some()
            {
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
            let Some((ahead, what, network)) = self.page_to_preload(preview, &item, nth) else {
                continue;
            };
            let cancellation = gio::Cancellable::new();
            preview
                .preload
                .running
                .replace(Some((item.entry().uri.clone(), cancellation.clone())));
            // Where the file really is, and its size, are asked of it.
            let metered = gio::NetworkMonitor::default().is_network_metered();
            let allows = move |size, on_network_filesystem| {
                let place = if network || on_network_filesystem {
                    Place::Network { metered }
                } else {
                    Place::Local
                };
                may_preload(nth, what, size, place)
            };
            let (window, uri) = (self.downgrade(), item.entry().uri.clone());
            let read = match ahead {
                Ahead::Pages(page) => {
                    let width = preview.pane.unshown_page_width();
                    let count = if preview.controls.page_layout().0 { 2 } else { 1 };
                    let cancellation = cancellation.clone();
                    glib::spawn_future_local(async move {
                        details_pane::preload_pages(page, width, count, allows, cancellation).await
                    })
                }
                Ahead::Picture(file) => {
                    let edge = self.quick_picture_edge(preview);
                    let cancellation = cancellation.clone();
                    glib::spawn_future_local(async move {
                        preload_picture(file, edge, allows, cancellation).await
                    })
                }
            };
            glib::spawn_future_local(async move {
                let Ok(preloaded) = read.await else {
                    return;
                };
                let Some(window) = window.upgrade() else {
                    return;
                };
                let Some(preview) = window.quick_preview() else {
                    return;
                };
                if let Some(pdf) = preloaded.converted {
                    preview.preload.converted.borrow_mut().push((uri.clone(), pdf));
                    // Closed meanwhile.
                    if !preview.layer.is_shown() {
                        preview.preload.remove_unshown();
                    }
                }
                if !preloaded.drawn && !preloaded.refused && !cancellation.is_cancelled() {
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

    /// What to preload of `item`, the `nth` file next to the one shown,
    /// what it is, and whether its folder is known to be on a network share
    /// ([`may_preload`] decides with its size once it is opened), if any.
    fn page_to_preload(
        &self,
        preview: &QuickPreview,
        item: &FileItem,
        nth: usize,
    ) -> Option<(Ahead, What, bool)> {
        let entry = item.entry();
        if preview.preload.failed.borrow().contains(&entry.uri) || saves_power() || !preview.layer.is_shown()
        {
            return None;
        }
        let folder_uri = self.current_uri().unwrap_or_default();
        let rules = self.preview_rules(&folder_uri, std::slice::from_ref(item));
        let target = entry.meta.recent_target.as_deref().unwrap_or(&entry.uri);
        let on_network = rules.remote || is_smb_location(target);
        let withheld = !rules.remote_previews && on_network;
        let kind = kind::kind_of(entry, withheld);
        if !matches!(kind, Kind::Pane | Kind::Picture) {
            return None;
        }
        // The share's limits, before anything is opened.
        if on_network && nth > 0 {
            return None;
        }
        let page = self.quick_pane_content(item, rules).page;
        let (ahead, what) = match (kind, page) {
            (Kind::Pane, page @ PreviewPage::Pdf(_)) if preview.pane.is_mapped() => {
                (Ahead::Pages(page), What::Pdf)
            }
            (Kind::Pane, page @ PreviewPage::Document(..)) if preview.pane.is_mapped() => {
                (Ahead::Pages(page), What::Document)
            }
            (Kind::Picture, PreviewPage::Picture(file)) => (Ahead::Picture(file), What::Picture),
            _ => return None,
        };
        Some((ahead, what, on_network))
    }
}

/// Whether tests hold the reads ([`super::READ_LATER`]), and reading
/// ahead with them, to see what shows meanwhile.
#[cfg(test)]
fn reads_held() -> bool {
    !super::READ_LATER.get().is_zero()
}

/// Nothing holds the reads outside tests.
#[cfg(not(test))]
fn reads_held() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On this computer the next three files are preloaded, office
    /// documents up to 20 MB, pictures up to 50 MB and PDFs of any size;
    /// on a network share only the next one, office documents and pictures
    /// up to 10 MB, never on a metered connection.
    ///
    /// parity: VIEW-086
    #[test]
    fn preloading_keeps_to_its_limits() {
        const MB: u64 = 1024 * 1024;
        let share = Place::Network { metered: false };
        for nth in 0..3 {
            assert!(may_preload(nth, What::Document, 20 * MB, Place::Local));
            assert!(may_preload(nth, What::Pdf, 900 * MB, Place::Local));
            assert!(may_preload(nth, What::Picture, 50 * MB, Place::Local));
        }
        assert!(!may_preload(0, What::Document, 20 * MB + 1, Place::Local));
        assert!(!may_preload(0, What::Picture, 50 * MB + 1, Place::Local));
        for what in [What::Document, What::Picture] {
            assert!(may_preload(0, what, 10 * MB, share));
            assert!(!may_preload(0, what, 10 * MB + 1, share));
        }
        assert!(may_preload(0, What::Pdf, 900 * MB, share));
        assert!(!may_preload(1, What::Pdf, MB, share), "only the next file");
        let metered = Place::Network { metered: true };
        assert!(!may_preload(0, What::Pdf, MB, metered), "metered");
    }
}
