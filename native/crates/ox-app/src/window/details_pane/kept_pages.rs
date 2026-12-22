// SPDX-License-Identifier: AGPL-3.0-only
//! The first pages of the PDFs and office documents shown lately, kept in
//! memory so that a file shown again shows them in the step itself, with
//! no wait and nothing read ([`super::contents`]).
//!
//! A file is known by its address, its size and the time it was changed,
//! so a changed file is not shown from here; one replaced with its size
//! and time kept shows its kept pages only until the pages after them are
//! read, which finds it changed and reads it again from its first page
//! ([`super::document_text::Source`]'s version). Its pages are known by
//! the width they were drawn at: a page kept at least as wide as asked is
//! shown, scaled down, until the pages after it are drawn. Kept are at most
//! [`KEPT_BYTES`] of pages, the ones used longest ago going first, and
//! none once Quick preview closes ([`forget_kept_pages`]), nor once no
//! pane has shown a document for [`UNUSED_FOR`] ([`forget_later`]).

use std::cell::RefCell;
use std::time::Duration;

use gtk::glib;

use gtk::gdk;
use gtk::prelude::*;

use super::document_text::Source;
use super::preview_page::PreviewFile;

/// The most memory the kept pages take: 96 MB, about sixteen pages at 1x
/// and four at 2x.
const KEPT_BYTES: u64 = 96 * 1024 * 1024;

/// How long the pages stay kept once no pane shows a document, or a
/// window closed: stepping through a few other files keeps them.
const UNUSED_FOR: Duration = Duration::from_secs(60);

/// The first pages of a file drawn at a width.
struct Kept {
    /// The file, as it was when they were drawn.
    file: PreviewFile,
    /// How wide they were drawn, in pixels.
    width: i32,
    /// The pages, from the first.
    pages: Vec<gdk::Texture>,
    /// Where their text is read from.
    source: Source,
}

impl Kept {
    /// The memory the pages take, four bytes a pixel.
    fn bytes(&self) -> u64 {
        let side = |side: i32| u64::try_from(side).unwrap_or_default();
        self.pages
            .iter()
            .map(|page| side(page.width()) * side(page.height()) * 4)
            .sum()
    }
}

thread_local! {
    /// The kept pages, the one used last at the end.
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
    /// Lets go of them, [`UNUSED_FOR`] after a pane last showed a document.
    static FORGET: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
}

/// A pane shows a document: the pages stay kept.
pub(super) fn still_used() {
    if let Some(timer) = FORGET.with_borrow_mut(Option::take) {
        timer.remove();
    }
}

/// A pane shows something other than a document, or goes: the pages kept
/// go in [`UNUSED_FOR`], unless a document is shown before then.
pub(super) fn forget_later() {
    FORGET.with_borrow_mut(|timer| {
        if timer.is_none() {
            *timer = Some(glib::timeout_add_local_once(UNUSED_FOR, || {
                FORGET.with_borrow_mut(Option::take);
                forget_kept_pages();
            }));
        }
    });
}

/// The first pages kept of `file` drawn at least `width` pixels wide, and
/// where their text is read from, if any, marked as just used. A file
/// whose time of change is unknown is never kept.
pub(super) fn kept_pages(file: &PreviewFile, width: i32) -> Option<(Vec<gdk::Texture>, Source)> {
    still_used();
    file.modified?;
    KEPT.with_borrow_mut(|kept| {
        let at = kept
            .iter()
            .position(|entry| entry.file == *file && entry.width >= width)?;
        let entry = kept.remove(at);
        let found = (entry.pages.clone(), entry.source.clone());
        kept.push(entry);
        Some(found)
    })
}

/// Keeps `pages`, the first ones of `file` drawn `width` pixels wide, read
/// from `source`, in place of any kept of it before, dropping the ones
/// used longest ago beyond [`KEPT_BYTES`].
pub(super) fn keep_pages(file: &PreviewFile, width: i32, pages: &[gdk::Texture], source: &Source) {
    still_used();
    if file.modified.is_none() {
        return;
    }
    KEPT.with_borrow_mut(|kept| {
        kept.retain(|entry| entry.file.uri != file.uri);
        kept.push(Kept {
            file: file.clone(),
            width,
            pages: pages.to_vec(),
            source: source.clone(),
        });
        let mut total: u64 = kept.iter().map(Kept::bytes).sum();
        // The newest stays, whatever its size.
        while total > KEPT_BYTES && kept.len() > 1 {
            total -= kept.remove(0).bytes();
        }
    });
}

/// Lets go of the pages kept of `file`, which changed since they were
/// drawn.
pub(super) fn forget_kept(file: &PreviewFile) {
    KEPT.with_borrow_mut(|kept| kept.retain(|entry| entry.file.uri != file.uri));
}

/// Lets go of every kept page: Quick preview closed, and the panes keep
/// only what they show.
pub(in crate::window) fn forget_kept_pages() {
    KEPT.with_borrow_mut(Vec::clear);
}

/// How many files' pages are kept, for tests.
#[cfg(test)]
pub(in crate::window) fn kept_page_count() -> usize {
    KEPT.with_borrow(Vec::len)
}
