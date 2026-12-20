// SPDX-License-Identifier: AGPL-3.0-only
//! Files a cloud client keeps online only (DEV-016), as the app's views
//! treat them: nothing reads one on its own, since reading it downloads
//! it ([`ox_core::cloud_files`]). A view keeps such a file's type icon,
//! and the Preview pane and Quick preview offer "Download and preview",
//! which reads it on the user's word ([`download`]); a file opened on
//! purpose is read by the program that opens it, as always.
//!
//! Each item's state is read with its listing ([`Entry::is_online_only`]),
//! and every reader asks the file system again just before it reads
//! ([`is_online_only_path`]), so a row listed before the client freed up
//! the file's space again never has it read. A file the user downloaded
//! here counts as here while the client has not yet marked it so (its
//! state says it is on its way, or nothing), so a client slow to mark it
//! never hides what the user asked to see; once its state says it is
//! online only again, it is. Where a row carries no state (a Recent files
//! row, a cached search result), the readers' own check finds it, and the
//! Preview pane and Quick preview offer the download then.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use gtk::gio;
use gtk::prelude::*;
use ox_core::cloud_files::Availability;
use ox_core::entry::Entry;

use crate::i18n::message_id;

/// What the Preview pane and Quick preview say of a file kept online
/// only, as Windows' Status column names one.
pub(crate) const ONLINE_ONLY: &str = message_id("Available when online");
/// Their button that downloads it and shows its preview.
pub(crate) const DOWNLOAD_AND_PREVIEW: &str = message_id("Download and preview");
/// What they say while it is downloaded.
pub(crate) const DOWNLOADING: &str = message_id("Downloading…");

/// Shows `words`, how a download goes, in `message`, and reads them to
/// screen readers.
pub(crate) fn say(message: &gtk::Label, words: &str) {
    message.set_text(words);
    crate::announcement::announce(message, words, gtk::AccessibleAnnouncementPriority::Medium);
}

/// How much of a file is read at a time while it is downloaded.
const CHUNK_BYTES: usize = 1024 * 1024;

/// The files the user downloaded with "Download and preview" in this run.
static DOWNLOADED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Whether the file at `path` was downloaded on the user's word.
fn was_downloaded(path: &Path) -> bool {
    DOWNLOADED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|downloaded| downloaded.contains(path))
}

/// Whether `entry`, or the file it stands for, is kept online only, by
/// the state its listing read, and was not downloaded since.
pub(crate) fn is_online_only(entry: &Entry) -> bool {
    entry.is_online_only()
        && !gio::File::for_uri(entry.item_uri())
            .path()
            .is_some_and(|path| was_downloaded(&path))
}

/// Notes that the file at `uri` was downloaded on the user's word.
pub(crate) fn note_downloaded(uri: &str) {
    if let Some(path) = gio::File::for_uri(uri).path() {
        DOWNLOADED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashSet::new)
            .insert(path);
    }
}

/// Forgets that the file at `path` was downloaded here: its state says
/// it is online only again.
fn forget_download(path: &Path) {
    if let Some(downloaded) = DOWNLOADED.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        downloaded.remove(path);
    }
}

/// Whether reading the local file at `path` would download it, by the
/// state the file system gives it now: on an `OpenVFS` mount, not marked
/// as here, and not downloaded here since unless marked online only
/// again. Blocks: asks the file system.
pub(crate) fn is_online_only_path(path: &Path) -> bool {
    let Some(state) = ox_core::cloud_files::state_of(path) else {
        return false;
    };
    match state.availability {
        Availability::Local => false,
        Availability::OnlineOnly => {
            forget_download(path);
            true
        }
        Availability::Downloading | Availability::Unknown => !was_downloaded(path),
    }
}

/// Whether reading the item at `uri` or the file `target` it stands for
/// would download it, asked off the main thread; an item without a
/// local path is not one.
pub(crate) async fn is_online_only_item(uri: &str, target: Option<&str>) -> bool {
    let paths: Vec<PathBuf> = std::iter::once(uri)
        .chain(target)
        .filter_map(|uri| gio::File::for_uri(uri).path())
        .collect();
    if paths.is_empty() {
        return false;
    }
    gio::spawn_blocking(move || paths.iter().any(|path| is_online_only_path(path)))
        .await
        .unwrap_or(true)
}

/// The attributes to query the item `file` with, asked off the main
/// thread: without the full content type on an `OpenVFS` mount, where GIO
/// would read a file kept online only to type it
/// ([`ox_core::entry::attributes_for`]).
pub(crate) async fn attributes_for(file: &gio::File) -> &'static str {
    let file = file.clone();
    gio::spawn_blocking(move || ox_core::entry::attributes_for(&file))
        .await
        .unwrap_or(ox_core::entry::CLOUD_ATTRIBUTES)
}

/// The item `file`, queried off the main thread as a listing reads it on
/// an `OpenVFS` mount, or through a link into one: typed by its name and
/// its state read, never its contents ([`ox_core::entry::CloudListing`]).
/// `None` for an item that is neither, which the caller queries as usual.
pub(crate) async fn cloud_entry(file: &gio::File) -> Option<Result<Entry, ox_core::entry::EntryError>> {
    file.path()?;
    let item = file.clone();
    gio::spawn_blocking(move || {
        let cloud = ox_core::entry::CloudListing::following_links(&item);
        cloud.is_cloud().then(|| {
            let flags = gio::FileQueryInfoFlags::NONE;
            let info = item.query_info(cloud.attributes(), flags, gio::Cancellable::NONE)?;
            let mut entry = ox_core::entry::entry_from_info(&item, &info);
            cloud.read(&mut entry, &item, flags);
            Ok(entry)
        })
    })
    .await
    .ok()
    .flatten()
}

/// Downloads the file at `uri` by reading it to its end, off the main
/// thread: the cloud client fetches it while the read waits. Stops when
/// `cancellable` is cancelled. The file is noted as downloaded once it
/// was read whole.
///
/// # Errors
///
/// The error that stopped the read, in the system's words.
pub(crate) async fn download(uri: String, cancellable: gio::Cancellable) -> Result<(), String> {
    let path = gio::File::for_uri(&uri)
        .path()
        .ok_or_else(|| ox_core::i18n::gettext("The file is not on this computer."))?;
    let read = gio::spawn_blocking(move || read_through(&path, &cancellable))
        .await
        .unwrap_or_else(|_| Err(std::io::Error::other("the read stopped")));
    match read {
        Ok(()) => {
            #[cfg(test)]
            if let Some(path) = gio::File::for_uri(&uri).path() {
                tests_client::hydrate(&path);
            }
            note_downloaded(&uri);
            Ok(())
        }
        Err(error) => Err(ox_core::system_error::describe_io(&error)),
    }
}

/// Reads the file at `path` to its end, `CHUNK_BYTES` at a time. Blocks.
fn read_through(path: &Path, cancellable: &gio::Cancellable) -> std::io::Result<()> {
    let mut file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
    }
    let mut chunk = vec![0_u8; CHUNK_BYTES];
    loop {
        if cancellable.is_cancelled() {
            return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
        }
        if file.read(&mut chunk)? == 0 {
            return Ok(());
        }
    }
}

/// Forgets every download noted, for tests.
#[cfg(test)]
pub(crate) fn forget_downloads() {
    *DOWNLOADED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The cloud client of the tests, which no test can run: once a file was
/// read to its end, it marks it as here, as `OpenVFS` does once it has
/// downloaded it, while a test asks it to ([`tests_client::marks_downloads`]).
#[cfg(test)]
pub(crate) mod tests_client {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Whether downloaded files are marked as here.
    static MARKS: AtomicBool = AtomicBool::new(false);

    /// Marks the files downloaded from now on as here, until the guard
    /// returned is dropped.
    pub(crate) fn marks_downloads() -> Marking {
        MARKS.store(true, Ordering::SeqCst);
        Marking
    }

    /// Marks the files downloaded as here until it is dropped.
    pub(crate) struct Marking;

    impl Drop for Marking {
        fn drop(&mut self) {
            MARKS.store(false, Ordering::SeqCst);
            super::forget_downloads();
        }
    }

    /// Marks the file at `path`, just read to its end, as here.
    pub(super) fn hydrate(path: &Path) {
        if MARKS.load(Ordering::SeqCst) {
            let _ = ox_core::cloud_files::mark_for_tests(path, 0, 0);
        }
    }
}
