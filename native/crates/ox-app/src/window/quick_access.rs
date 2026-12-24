// SPDX-License-Identifier: AGPL-3.0-only
//! Pinning folders to Quick access, and unpinning them.
//!
//! Ports `pinEntry`, `pinEntries`, `pinCurrent` and the pin half of
//! `removeBookmark` in `v2.0.0:desktop/ui/app.js` and the `pin` request of
//! `v2.0.0:desktop/winspace.py`: the one selected folder, or the folder the tab
//! shows, goes at the end of Quick access; folders dropped on Quick access
//! go where they were dropped (DND-014); and "Unpin from Quick access"
//! removes only the pin (a standard folder's pin is hidden), with the
//! Python app's messages. A dropped item that is not pinned yet must be a
//! whole share, or a folder, which GIO confirms off the main thread; a server or
//! network folder of the app's own pin-only drag is pinned as the "…"
//! menu pins it, without GIO. The pins are saved off the main thread
//! through the Python app's own settings file and lock; no file is moved
//! or deleted. One pin request runs at a time.

use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use ox_core::entry::{pin_target, verify_pin, EntryError};
use ox_core::location::{is_smb_share_root, normalise, same_location};
use ox_core::places::Place;
use ox_core::settings::{BookmarkAction, BookmarkKind, BookmarkRequest, SettingsError};

use crate::locations::Page;
use crate::settings_store::Change;

use super::file_drag::is_draggable_location;
use super::file_drop::DropRefusal;
use super::BrowserWindow;

/// The most folders one drop pins.
const MAX_DROPPED_PINS: usize = 200;

/// The toast when a file is among the items to pin (`pinEntries`).
const FOLDERS_ONLY: &str =
    crate::i18n::message_id("Only folders and network shares can be pinned. Select folders only.");

/// The folders a drop on Quick access pins: local and SMB locations,
/// canonical, in order and without duplicates. A share may be pinned
/// whole; a server may not, nor any other network folder: only the app's
/// own drag brings those ([`BrowserWindow::pin_offered`]). A pin Quick
/// access already `shown` is moved whatever its location, a WebDAV, SFTP
/// or FTP folder too, as Windows 11 reorders every pin (SIDE-008), and
/// keeps the address it is saved under.
///
/// # Errors
///
/// [`DropRefusal::PinCount`] for no items or more than 200, and
/// [`DropRefusal::NotPinnable`] for anything else (`receiveFileDrop`).
fn pinnable_uris(uris: &[String], shown: &[Place]) -> Result<Vec<String>, DropRefusal> {
    if !(1..=MAX_DROPPED_PINS).contains(&uris.len()) {
        return Err(DropRefusal::PinCount);
    }
    let mut pins: Vec<String> = Vec::with_capacity(uris.len());
    for uri in uris {
        let pin = normalise(uri).map_err(|_| DropRefusal::NotPinnable)?;
        let shown_pin = shown.iter().find(|place| same_location(&place.uri, &pin));
        let pin = match shown_pin {
            Some(place) => place.uri.clone(),
            // A copy taken out of a ZIP is removed a day later (ARC-026).
            None if !is_draggable_location(&pin) || super::zip_copies::is_zip_copy(&pin) => {
                return Err(DropRefusal::NotPinnable);
            }
            None => pin,
        };
        if !pins.contains(&pin) {
            pins.push(pin);
        }
    }
    Ok(pins)
}

/// The pin `place` of Quick access as it is saved again when it moves.
fn shown_pin(place: &Place) -> BookmarkRequest {
    BookmarkRequest::new(place.uri.clone(), place.label.clone())
}

/// Whether `uri`, one that [`pinnable_uris`] takes, is a whole share by
/// its own address: not a server browser's name for one
/// (`smb://nas/._projects`), whose real address only GIO knows.
fn is_whole_share(uri: &str) -> bool {
    is_smb_share_root(uri) && !uri.contains("/._")
}

/// The pin to save for the dropped `uri`: a place Quick access shows
/// already keeps its label, and may be reordered while its share or
/// server is away, without GIO (`verify_batch`). A whole share is a folder
/// by definition, so one that is not mounted is pinned too, without GIO,
/// labelled with its name as "Pin to Quick access" labels it. Anything
/// else is pinned only once GIO confirms a folder. Runs GIO synchronously;
/// call it on a worker.
fn verified_pin(uri: &str, shown: &[Place]) -> Result<BookmarkRequest, EntryError> {
    if let Some(place) = shown.iter().find(|place| place.uri == uri) {
        return Ok(shown_pin(place));
    }
    if is_whole_share(uri) {
        // Without a label the settings save the share's name.
        return Ok(BookmarkRequest::new(uri, ""));
    }
    let target = verify_pin(uri, None, None::<&gio::Cancellable>)?;
    Ok(BookmarkRequest::new(target.uri, target.label))
}

impl BrowserWindow {
    /// Pins the one selected folder to Quick access (`pinEntry`).
    pub(super) fn pin_selected(&self) {
        let items = self.folder_pane().model().selected_items();
        let [item] = items.as_slice() else {
            return;
        };
        let entry = item.entry();
        // Without a label the pin is named after the folder
        // (`label or entry['name']` in Python).
        match pin_target(entry, None) {
            Ok(target) => self.pin(target.uri, target.label),
            Err(EntryError::NotPinnable) => self.show_message(ox_core::i18n::gettext_static(FOLDERS_ONLY)),
            Err(error) => self.show_message(&error.to_string()),
        }
    }

    /// Starts a pin request; false while another one runs.
    pub(super) fn start_pinning(&self) -> bool {
        !self.imp().pinning.replace(true)
    }

    /// Ends the pin request.
    pub(super) fn end_pinning(&self) {
        self.imp().pinning.set(false);
    }

    /// Ends the pin request and shows `message`.
    fn finish_pinning(&self, message: &str) {
        self.end_pinning();
        self.show_message(message);
    }

    /// Pins the folder the tab shows (`pinCurrent`); on search results in
    /// Windows 11's search layout, saves the search to the navigation pane
    /// instead (SRCH-046), as Windows 11's "…" > Pin to Quick access pins
    /// the search.
    pub(super) fn pin_folder(&self) {
        if self.pins_search() {
            self.save_search();
            return;
        }
        let Some(uri) = self.current_uri().filter(|uri| Page::from_uri(uri).is_none()) else {
            return;
        };
        let label = self.imp().locations.borrow().title_for(&uri);
        self.pin(uri, label);
    }

    /// Pins the location `uri` to Quick access, named as the window names
    /// it: a drive's Pin to Quick access.
    pub(super) fn pin_location(&self, uri: &str) {
        let label = self.imp().locations.borrow().title_for(uri);
        self.pin(uri.to_owned(), label);
    }

    /// Whether `uri` is pinned to Quick access.
    pub(super) fn is_pinned(&self, uri: &str) -> bool {
        self.places()
            .quick_access
            .iter()
            .any(|place| same_location(&place.uri, uri))
    }

    /// Adds a Quick access pin; as in Windows Explorer, only a failure
    /// is shown, and a folder pinned already stays as it is.
    fn pin(&self, uri: String, label: String) {
        let quick_access = self.places().quick_access;
        if quick_access.iter().any(|place| same_location(&place.uri, &uri)) {
            return;
        }
        if !self.start_pinning() {
            return;
        }
        self.save_pins(vec![BookmarkRequest::new(uri, label)], None, &quick_access);
    }

    /// Saves `requests` as pins before the pin at `before`, or at the end,
    /// in the Quick access order `shown`, and ends the pin request.
    fn save_pins(&self, requests: Vec<BookmarkRequest>, before: Option<String>, shown: &[Place]) {
        // Saved with the order the pane shows, so a pin at the end goes
        // after the last one, as in Windows 11; without it, the standard
        // folders the order did not name yet went after the new pin.
        let shown_order: Vec<String> = shown.iter().map(|place| place.uri.clone()).collect();
        let change: Change = Box::new(move |settings| {
            settings
                .pin_many(&requests, before.as_deref(), Some(&shown_order))
                .map(|_pins| ())
        });
        self.context().change_settings(
            change,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |result: Result<(), SettingsError>| match result {
                    Ok(()) => window.end_pinning(),
                    Err(error) => window.finish_pinning(&ox_core::i18n::format_message(
                        "Could not pin: {error}",
                        &[("error", &error.to_string())],
                    )),
                }
            ),
        );
    }

    /// Pins the folders at `uris`, dropped on Quick access, before the pin
    /// at `before`, or at the end (`pinEntries`).
    ///
    /// # Errors
    ///
    /// As [`pinnable_uris`]; what GIO or the settings file refuse later
    /// shows in the toast.
    pub(super) fn pin_dropped(&self, uris: &[String], before: Option<String>) -> Result<(), DropRefusal> {
        let shown = self.places().quick_access;
        let uris = pinnable_uris(uris, &shown)?;
        if !self.start_pinning() {
            return Ok(());
        }
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            async move {
                window.save_dropped_pins(uris, before, shown).await;
            }
        ));
        Ok(())
    }

    /// Takes `offered`, what the app's own pin-only drag brings
    /// (SIDE-008), dropped before the pin at `before`, or at the end: a pin
    /// moves there, and a computer, server or network folder that is not
    /// pinned yet is pinned there as "Pin to Quick access" pins it, without
    /// GIO, as the app itself offered it.
    pub(super) fn pin_offered(&self, offered: &[BookmarkRequest], before: Option<String>) {
        if !self.start_pinning() {
            return;
        }
        let shown = self.places().quick_access;
        let requests = offered
            .iter()
            .map(|pin| {
                shown
                    .iter()
                    .find(|place| same_location(&place.uri, &pin.uri))
                    .map_or_else(|| pin.clone(), shown_pin)
            })
            .collect();
        self.save_pins(requests, before, &shown);
    }

    /// Verifies the dropped `uris` off the main thread, then saves them as
    /// pins before `before` in the Quick access order `shown`.
    async fn save_dropped_pins(&self, uris: Vec<String>, before: Option<String>, shown: Vec<Place>) {
        let known = shown.clone();
        let verifying = gio::spawn_blocking(move || {
            uris.iter()
                .map(|uri| verified_pin(uri, &known))
                .collect::<Result<Vec<_>, _>>()
        });
        let requests = match verifying.await {
            Ok(Ok(requests)) => requests,
            Ok(Err(error)) => {
                self.finish_pinning(&ox_core::i18n::format_message(
                    "Could not pin: {error}",
                    &[("error", &error.to_string())],
                ));
                return;
            }
            Err(_panic) => {
                self.finish_pinning(ox_core::i18n::gettext_static(
                    "Could not pin: the folders could not be checked.",
                ));
                return;
            }
        };
        self.save_pins(requests, before, &shown);
    }

    /// "Unpin from Quick access": removes the pin of `uri`; the folder
    /// stays (SIDE-009).
    pub(super) fn unpin(&self, uri: &str) {
        let request = BookmarkRequest::new(uri.to_owned(), String::new());
        let change: Change =
            Box::new(move |settings| settings.bookmark(BookmarkAction::Remove, BookmarkKind::Pin, &request));
        self.context().change_settings(
            change,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |result: Result<(), SettingsError>| {
                    match result {
                        Ok(()) => {
                            window
                                .show_info(&ox_core::i18n::gettext("Unpinned. The folder was not deleted."));
                        }
                        Err(error) => window.show_message(&error.to_string()),
                    }
                }
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WebDAV folder pinned to Quick access, fictional.
    const SCANS: &str = "davs://cloud.example/remote.php/dav/files/demo/Scans";

    /// Quick access showing a local pin and the WebDAV pin.
    fn shown() -> Vec<Place> {
        [("file:///home/demo/Projects", "Projects"), (SCANS, "Scans")]
            .into_iter()
            .map(|(uri, label)| Place {
                label: label.to_owned(),
                uri: uri.to_owned(),
                known_folder: None,
                is_shared: false,
            })
            .collect()
    }

    /// A pin Quick access shows is moved whatever its location; a server,
    /// or a WebDAV, SFTP or FTP folder, that the app's own pin-only drag
    /// did not offer is not pinned.
    ///
    /// parity: SIDE-008, HOME-037
    #[test]
    fn a_shown_pin_of_any_location_moves_and_a_new_network_drop_is_refused() {
        let shown = shown();

        assert_eq!(
            pinnable_uris(&[SCANS.to_owned()], &shown),
            Ok(vec![SCANS.to_owned()])
        );
        assert_eq!(
            pinnable_uris(&[format!("{SCANS}/")], &shown),
            Ok(vec![SCANS.to_owned()]),
            "the pin keeps the address it is saved under"
        );
        for new in [
            "davs://cloud.example/remote.php/dav/files/demo/Other",
            "sftp://nas.example/srv/media",
            "ftp://nas.example/pub",
            "smb://nas/",
        ] {
            assert_eq!(
                pinnable_uris(&[new.to_owned()], &shown),
                Err(DropRefusal::NotPinnable),
                "{new}"
            );
        }
        assert_eq!(
            pinnable_uris(&["file:///home/demo/Notes".to_owned()], &shown),
            Ok(vec!["file:///home/demo/Notes".to_owned()]),
            "a local folder is pinned once GIO confirms it"
        );
    }

    /// A whole share is pinned without GIO, mounted or not; a server
    /// browser's name for one and a folder inside a share, here on a
    /// server that does not exist, are only pinned once GIO confirms them.
    ///
    /// parity: DND-014
    #[test]
    fn a_whole_share_needs_no_check_and_what_is_below_it_does() {
        let share = "smb://nas.invalid/Team%20files";

        assert_eq!(verified_pin(share, &[]), Ok(BookmarkRequest::new(share, "")));
        for checked in ["smb://nas.invalid/._projects", "smb://nas.invalid/projects/Plans"] {
            assert!(verified_pin(checked, &[]).is_err(), "{checked}");
        }
    }
}
