// SPDX-License-Identifier: AGPL-3.0-only
//! "Download an icon from a web address:" in Change Icon (PROP-016), with
//! "Get folder icons from the web" on: a field for a picture's address
//! (a PNG, SVG, ICO or WebP from an icon collection) or a site's, whose
//! icon is found ([`ox_core::web_icon`]), and Download, as `KeePassXC`'s
//! "Download favicon". The icon downloaded joins the grid chosen, as a
//! picture Browse... found does.
//!
//! What a site sends is untrusted. [`ox_core::web_icon`] fetches it
//! within its limits; here it is drawn by the app's picture decoder
//! ([`crate::picture_guard`]) in a child process with limited time and
//! memory, an SVG drawn without anything it links to, an ICO's largest
//! picture, an animation's first frame, at most 256 pixels square, and
//! encoded again as a PNG by the app. Where bubblewrap works, that child
//! also runs without the network and without the user's files; where it
//! does not, only the time and memory limits apply. Only the PNG is kept,
//! in the app's own store, named by its BLAKE3 hash
//! ([`ox_core::web_icon::store_png`]); the folder itself is never written
//! to, and the bytes the site sent are never kept.
//!
//! The download runs on a worker thread; Stop, Cancel or closing the
//! dialog ends it.
//!
//! A download leaves nothing behind that no folder uses: an icon a
//! download added to the store is held while a dialog shows it or a
//! Customize tab has it chosen ([`hold`]), and removed once nothing holds
//! it unless a folder was given it meanwhile ([`given_to_folder`]). An
//! icon the store had already is never removed here, as a folder may show
//! it; a folder's icon taken off goes through [`forget_if_unused`].

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use ox_core::web_icon::{self, StoredPng, WebAddress, WebIconClient, WebIconError};

use super::super::window::{push_button, PropertiesWindow};
use crate::picture_guard::{self, Limits, Refusal};
use crate::progress_ring::ProgressRing;

/// The largest side of an icon kept: the largest icon the views draw.
const ICON_PIXELS: i32 = 256;

/// What a downloaded picture may have: no more than an icon needs.
const ICON_LIMITS: Limits = Limits {
    max_pixels: 4096 * 4096,
    max_jpeg_pixels: 4096 * 4096,
    time: Duration::from_secs(10),
};

thread_local! {
    /// Whether "Get folder icons from the web" is on.
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    /// How many dialogs and tabs hold each icon of the store.
    static HELD: RefCell<HashMap<PathBuf, usize>> = RefCell::default();
    /// The icons a download added to the store in this run that no folder
    /// was given yet.
    static UNUSED: RefCell<HashSet<PathBuf>> = RefCell::default();
}

/// The icon of the store at `uri`, if it is one.
pub(crate) fn stored_icon(uri: &str) -> Option<PathBuf> {
    let path = ox_core::tags::local_path(uri)?;
    web_icon::is_stored(&path, &web_icon::store_folder()).then_some(path)
}

/// Holds the icon at `path` while a dialog shows it or a tab has it
/// chosen.
pub(crate) fn hold(path: &Path) {
    HELD.with_borrow_mut(|held| *held.entry(path.to_owned()).or_default() += 1);
}

/// Lets go of the icon at `path`; one a download added that nothing holds
/// any more and no folder was given is removed.
pub(crate) fn release(path: &Path) {
    let free = HELD.with_borrow_mut(|held| {
        let Some(count) = held.get_mut(path) else {
            return true;
        };
        *count = count.saturating_sub(1);
        if *count == 0 {
            held.remove(path);
            true
        } else {
            false
        }
    });
    if free && UNUSED.with_borrow_mut(|unused| unused.remove(path)) {
        let _ = std::fs::remove_file(path);
    }
}

/// Notes that a folder was given the icon at `path`, which is then never
/// removed as unused.
pub(crate) fn given_to_folder(path: &Path) {
    UNUSED.with_borrow_mut(|unused| unused.remove(path));
}

/// Notes that the icon at `path` was written into a folder's `.directory`
/// too, so it is never removed from the store
/// ([`web_icon::remember_kept_in_folder`]).
pub(crate) fn kept_in_folder(path: &Path) {
    let _ = web_icon::remember_kept_in_folder(path, &web_icon::store_folder());
}

/// Removes the icon at `path`, which a folder no longer shows, from the
/// store, unless something may still use it: a dialog or tab of the app,
/// another folder's metadata, or a folder's `.directory`
/// ([`web_icon::may_remove`]). Reading the metadata store runs off the
/// main thread.
pub(crate) fn forget_if_unused(path: PathBuf) {
    if HELD.with_borrow(|held| held.contains_key(&path)) {
        return;
    }
    glib::spawn_future_local(async move {
        let checked = path.clone();
        let removable = gio::spawn_blocking(move || {
            web_icon::may_remove(&checked, &web_icon::store_folder(), &web_icon::metadata_folder())
        })
        .await
        .unwrap_or(false);
        // Held again meanwhile, by a dialog that downloaded it anew.
        if removable && !HELD.with_borrow(|held| held.contains_key(&path)) {
            let _ = std::fs::remove_file(&path);
        }
    });
}

/// Takes in the icon a download kept: held by the caller, and noted as
/// unused when the download added it to the store.
fn take_in(stored: &StoredPng) {
    if stored.created {
        UNUSED.with_borrow_mut(|unused| unused.insert(stored.path.clone()));
    }
    hold(&stored.path);
}

/// Whether Change Icon offers a download.
pub(crate) fn enabled() -> bool {
    ENABLED.get()
}

/// Follows "Get folder icons from the web".
pub(crate) fn follow(on: bool) {
    ENABLED.set(on);
}

/// Why no icon was added.
#[derive(Debug)]
pub(crate) enum Failure {
    /// The download, or the picture, was refused.
    Web(WebIconError),
    /// The icon could not be kept.
    Store(std::io::Error),
}

impl Failure {
    /// What the dialog says, or `None` for a download the user stopped.
    fn message(&self) -> Option<String> {
        use ox_core::i18n::{format_message, gettext};
        let message = match self {
            Self::Web(WebIconError::Cancelled) => return None,
            Self::Web(WebIconError::NotWebAddress) => {
                gettext("Type a web address, such as https://www.example.com.")
            }
            Self::Web(WebIconError::NotHttps) => gettext("Only https:// addresses can be used."),
            Self::Web(WebIconError::Unreachable) => {
                gettext("Couldn't reach the site. Check the address and your internet connection.")
            }
            Self::Web(WebIconError::Status(status)) => format_message(
                "The site answered with an error ({status}).",
                &[("status", &status.to_string())],
            ),
            Self::Web(WebIconError::TooManyRedirects) => gettext("The site redirected too many times."),
            Self::Web(WebIconError::RedirectRefused) => {
                gettext("The site redirected to an address that isn't an https:// address.")
            }
            Self::Web(WebIconError::TooLarge) => gettext("The file is too large to use as an icon."),
            Self::Web(WebIconError::NotAnImage) => {
                gettext("This address doesn't lead to a picture that can be used as an icon.")
            }
            Self::Web(WebIconError::NoIconFound) => gettext("No icon was found on this site."),
            Self::Web(WebIconError::TimedOut) => gettext("The site took too long to answer."),
            Self::Web(WebIconError::LocalAddress) => gettext(
                "The site led to an address on your own network, which a site on the internet may not do.",
            ),
            Self::Web(WebIconError::ThroughProxy) => gettext(
                "Your proxy can only be given a site's name on the internet, not an IP address or a name on your own network.",
            ),
            Self::Store(error) => format_message(
                "The icon couldn't be saved: {error}",
                &[("error", &error.to_string())],
            ),
        };
        Some(message)
    }
}

/// The client that downloads icons, through the desktop's proxy
/// settings. A build of the tests contacts their plain-HTTP servers on
/// 127.0.0.1, directly: their downloads start on worker threads while
/// other tests start the session bus, where setting up the proxy
/// resolver can deadlock ([`prepare_proxies`]).
pub(crate) fn client() -> WebIconClient {
    let client = WebIconClient::new();
    #[cfg(test)]
    let client = client.allowing_plain_http().connecting_directly();
    client
}

/// Sets up GIO's proxy resolver, which every download asks, before the
/// first one starts: on the thread that builds the controls, the main
/// one. Setting it up loads GIO's proxy modules, which on a worker
/// thread can deadlock with the session bus starting meanwhile; once set
/// up it is kept for the whole run, so asking again costs nothing.
fn prepare_proxies() {
    let _ = gio::ProxyResolver::default();
}

/// Downloads the icon at the address `typed`, draws it with the picture
/// decoder, and keeps it as a PNG in the icon store; answers where it is
/// kept. Blocks: run it off the main thread.
///
/// # Errors
///
/// [`Failure::Web`] when the download or the picture is refused,
/// [`Failure::Store`] when the PNG cannot be kept.
pub(crate) fn download_folder_icon(
    client: &WebIconClient,
    typed: &str,
    cancellable: &gio::Cancellable,
) -> Result<StoredPng, Failure> {
    let png = client
        .download_icon(typed, cancellable, clean_png)
        .map_err(Failure::Web)?;
    web_icon::store_png(&png, &web_icon::store_folder()).map_err(Failure::Store)
}

/// The picture `bytes` drawn by the picture decoder's child process to fit
/// [`ICON_PIXELS`] and encoded as a PNG here, from its pixels alone.
fn clean_png(bytes: Vec<u8>, cancellable: &gio::Cancellable) -> Result<Vec<u8>, WebIconError> {
    let decoded =
        picture_guard::decode_bytes_to_fit(bytes, ICON_PIXELS, ICON_PIXELS, ICON_LIMITS, Some(cancellable))
            .map_err(|refusal| match refusal {
            Refusal::TooLarge { .. } => WebIconError::TooLarge,
            Refusal::TimedOut => WebIconError::TimedOut,
            Refusal::Cancelled => WebIconError::Cancelled,
            Refusal::Unreadable | Refusal::Damaged => WebIconError::NotAnImage,
        })?;
    decoded
        .pixbuf
        .save_to_bufferv("png", &[])
        .map_err(|_| WebIconError::NotAnImage)
}

/// Hands an icon downloaded to the grid: its location and name.
type Added = Box<dyn Fn(String, &str)>;

/// The download's controls and what it shows.
struct Download {
    entry: gtk::Entry,
    button: gtk::Button,
    ring: ProgressRing,
    status: gtk::Label,
    /// Ends the download running now, if one is.
    running: RefCell<Option<gio::Cancellable>>,
    /// Hands an icon downloaded to the grid, with its name.
    added: Added,
    /// The icons this dialog downloaded, held until it closes.
    held: RefCell<Vec<PathBuf>>,
    /// Set once the dialog closed.
    closed: Cell<bool>,
}

impl Download {
    /// Download, or Stop while a download runs.
    fn press(self: &Rc<Self>) {
        if let Some(running) = self.running.take() {
            running.cancel();
            self.show_busy(false);
            self.status.set_visible(false);
            return;
        }
        let typed = self.entry.text().trim().to_owned();
        if typed.is_empty() {
            return;
        }
        let cancellable = gio::Cancellable::new();
        self.running.replace(Some(cancellable.clone()));
        self.show_busy(true);
        self.show_status(&ox_core::i18n::gettext("Downloading…"), false);
        let download = Rc::downgrade(self);
        let name = WebAddress::from_typed(&typed).map_or_else(
            |_| typed.clone(),
            |address| ox_core::i18n::format_message("Icon from {site}", &[("site", &address.host())]),
        );
        glib::spawn_future_local(async move {
            let working = cancellable.clone();
            let result = gio::spawn_blocking(move || download_folder_icon(&client(), &typed, &working))
                .await
                .unwrap_or(Err(Failure::Web(WebIconError::Cancelled)));
            // A download that ends after its dialog closed, or after it was
            // stopped and another started, leaves nothing behind.
            let current = download.upgrade().filter(|download| {
                !download.closed.get()
                    && download
                        .running
                        .borrow()
                        .as_ref()
                        .is_none_or(|running| *running == cancellable)
            });
            let Some(download) = current else {
                if let Ok(stored) = &result {
                    take_in(stored);
                    release(&stored.path);
                }
                return;
            };
            download.running.take();
            download.show_busy(false);
            download.finish(result, &name);
        });
    }

    fn finish(&self, result: Result<StoredPng, Failure>, name: &str) {
        match result {
            Ok(stored) => {
                take_in(&stored);
                self.held.borrow_mut().push(stored.path.clone());
                let uri = gio::File::for_path(&stored.path).uri().to_string();
                (self.added)(uri, name);
                self.show_status(
                    &ox_core::i18n::gettext("The icon was downloaded and added to the list."),
                    false,
                );
            }
            Err(failure) => match failure.message() {
                Some(message) => self.show_status(&message, true),
                None => self.status.set_visible(false),
            },
        }
    }

    fn show_busy(&self, busy: bool) {
        self.ring.set_visible(busy);
        self.entry.set_sensitive(!busy);
        let label = if busy {
            ox_core::i18n::gettext("Stop")
        } else {
            ox_core::i18n::gettext("Download")
        };
        self.button.set_label(&label);
        self.button
            .set_sensitive(busy || !self.entry.text().trim().is_empty());
    }

    fn show_status(&self, message: &str, is_error: bool) {
        self.status.set_label(message);
        self.status.set_visible(true);
        if is_error {
            self.status.add_css_class("dialog-error");
        } else {
            self.status.remove_css_class("dialog-error");
        }
        crate::announcement::announce(&self.status, message, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

/// The download's controls for `dialog`; an icon downloaded goes to
/// `added` with its location and name.
pub(super) fn controls(dialog: &PropertiesWindow, added: impl Fn(String, &str) + 'static) -> gtk::Box {
    prepare_proxies();
    let section = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["properties-web-icon"])
        .build();
    let entry = gtk::Entry::builder()
        .placeholder_text("https://example.com")
        .tooltip_text(ox_core::i18n::gettext(
            "A site's or a picture's address. Only https:// addresses can be used; https:// is added when you leave it out.",
        ))
        .input_purpose(gtk::InputPurpose::Url)
        .hexpand(true)
        .build();
    let caption = gtk::Label::builder()
        .label(ox_core::i18n::gettext("Download an icon from a _web address:"))
        .use_underline(true)
        .mnemonic_widget(&entry)
        .xalign(0.0)
        .css_classes(["properties-caption"])
        .build();
    section.append(&caption);
    let button = push_button(&ox_core::i18n::gettext("Download"));
    button.set_sensitive(false);
    let row = gtk::Box::builder()
        .spacing(10)
        .css_classes(["properties-button-row"])
        .build();
    row.append(&entry);
    row.append(&button);
    section.append(&row);
    let ring = ProgressRing::new(16);
    ring.set_visible(false);
    let status = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(48)
        .hexpand(true)
        .visible(false)
        .css_classes(["properties-text", "web-icon-status"])
        .build();
    let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    status_row.append(&ring);
    status_row.append(&status);
    section.append(&status_row);
    let note = gtk::Label::builder()
        .label(ox_core::i18n::gettext(
            "This contacts the site, its /favicon.ico, any site it redirects to or takes icons from, your name server, and your proxy if you have one.",
        ))
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(48)
        .css_classes(["properties-text", "dim-label"])
        .build();
    section.append(&note);

    let download = Rc::new(Download {
        entry: entry.clone(),
        button: button.clone(),
        ring,
        status,
        running: RefCell::new(None),
        added: Box::new(added),
        held: RefCell::new(Vec::new()),
        closed: Cell::new(false),
    });
    let pressed = Rc::clone(&download);
    button.connect_clicked(move |_| pressed.press());
    let pressed = Rc::clone(&download);
    entry.connect_activate(move |_| {
        if pressed.running.borrow().is_none() {
            pressed.press();
        }
    });
    let watched = Rc::downgrade(&download);
    entry.connect_changed(move |entry| {
        if let Some(download) = watched.upgrade() {
            let idle = download.running.borrow().is_none();
            download
                .button
                .set_sensitive(!idle || !entry.text().trim().is_empty());
        }
    });
    // Cancel, OK or closing the dialog ends a download still running, and
    // lets go of what it downloaded: OK handed the icon chosen to the
    // Customize tab, which holds it now.
    let closing = Rc::downgrade(&download);
    dialog.connect_closed_once(move || {
        let Some(download) = closing.upgrade() else {
            return;
        };
        download.closed.set(true);
        if let Some(running) = download.running.take() {
            running.cancel();
        }
        for path in download.held.take() {
            release(&path);
        }
    });
    section
}

#[cfg(test)]
mod tests;
