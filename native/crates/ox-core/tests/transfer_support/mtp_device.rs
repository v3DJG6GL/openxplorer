// SPDX-License-Identifier: AGPL-3.0-only
//! A simulated MTP device behind real `mtp://` URIs: the counterpart of
//! `FakeGFile` in `v2.0.0:desktop/tests/test_device_staging.py`.
//!
//! GIO lets a process add its own handler for a URI scheme. Every
//! `mtp://fake-device-N/...` URI of a [`FakeDevice`] resolves to a
//! `gio::File` answered by that device (see `file.rs`); every other `mtp://`
//! URI still reaches the real `GVfs` backend. The production `GioNode`
//! therefore runs unchanged, and each test sees which device calls it made.
//! [`FakeDevice::ftp`] is an FTP server behind `ftp://` URIs instead.

mod file;

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use gio::prelude::*;
use ox_core::gio_node::GioNode;

use file::DeviceFile;

/// The folder every test works in, below the device root.
const DOWNLOAD_FOLDER: &str = "Internal%20shared%20storage/Download";

/// One call that changes the device, in the order it was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceCall {
    /// `set_display_name` (MTP `SetObjectPropValue`) of `from` to `name`.
    Rename {
        /// The escaped URI of the renamed item.
        from: String,
        /// The new name, as text.
        name: String,
    },
    /// `g_file_move` (MTP `MoveObject`) with its flags.
    Move {
        /// The escaped URI of the moved item.
        from: String,
        /// The escaped URI it was moved to.
        to: String,
        /// The flags of the move, which must never allow a copy fallback.
        flags: gio::FileCopyFlags,
    },
    /// `g_file_delete` (MTP `DeleteObject`).
    Delete(String),
    /// `g_file_make_directory` (MTP `SendObjectInfo` of a folder).
    MakeFolder(String),
}

/// How the device answers a rename.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RenameAnswer {
    /// The rename works.
    #[default]
    Done,
    /// The device renames, then reports an error, as when the client's
    /// wait timed out or was cancelled.
    DoneButReportsError,
    /// Another program takes the new name first, so the device refuses.
    NameTakenMeanwhile,
    /// The device refuses and changes nothing, as when it disconnects.
    Refused,
}

/// The items of one simulated device and the calls it received. Items are
/// keyed by their escaped URI.
#[derive(Debug)]
pub struct FakeDevice {
    root: String,
    items: Mutex<BTreeMap<String, gio::FileType>>,
    calls: Mutex<Vec<DeviceCall>>,
    rename_answer: Mutex<RenameAnswer>,
    /// Whether an item replaces a file whose name differs from its own only
    /// in case, as on Android.
    ignores_case: bool,
    /// The URI each item was added under, by where it is now.
    origins: Mutex<BTreeMap<String, String>>,
    /// The folders listed, in order.
    listed: Mutex<Vec<String>>,
    /// The folder whose next listing fails.
    unlistable: Mutex<Option<String>>,
}

impl FakeDevice {
    /// A new device holding only the folder `Internal shared storage/Download`.
    pub fn new() -> Arc<Self> {
        Self::with("mtp", false)
    }

    /// [`Self::new`], where an item silently replaces a file whose name
    /// differs from its own only in case.
    #[allow(dead_code, reason = "used by the `ops_*` tests only")]
    pub fn android() -> Arc<Self> {
        Self::with("mtp", true)
    }

    /// An FTP server that keeps names apart by case. `GVfs` moves an item
    /// into a folder that has the name it is to get, and reports success.
    #[allow(dead_code, reason = "used by the `ops_*` tests only")]
    pub fn ftp() -> Arc<Self> {
        Self::with("ftp", false)
    }

    fn with(scheme: &str, ignores_case: bool) -> Arc<Self> {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(1);
        register_scheme_handlers();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let authority = format!("fake-device-{id}");
        let device = Arc::new(Self {
            root: format!("{scheme}://{authority}/"),
            items: Mutex::default(),
            calls: Mutex::default(),
            rename_answer: Mutex::default(),
            ignores_case,
            origins: Mutex::default(),
            listed: Mutex::default(),
            unlistable: Mutex::default(),
        });
        device.add_folder("");
        let mut registry = devices().lock().expect("device registry");
        registry.insert(authority, Arc::clone(&device));
        device
    }

    /// The URI of `relative` below the Download folder (`""` for the folder).
    pub fn uri(&self, relative: &str) -> String {
        let folder = format!("{}{DOWNLOAD_FOLDER}", self.root);
        if relative.is_empty() {
            folder
        } else {
            format!("{folder}/{relative}")
        }
    }

    /// The production adapter for `relative` below the Download folder.
    pub fn node(&self, relative: &str) -> GioNode {
        GioNode::new(&self.uri(relative))
    }

    /// Adds a file (and any missing parent folders).
    pub fn add_file(&self, relative: &str) {
        self.add(relative, gio::FileType::Regular);
    }

    /// Adds a folder (and any missing parent folders).
    pub fn add_folder(&self, relative: &str) {
        self.add(relative, gio::FileType::Directory);
    }

    /// Sets how the device answers every later rename.
    pub fn answer_renames(&self, answer: RenameAnswer) {
        *self.rename_answer.lock().expect("rename answer") = answer;
    }

    /// Refuses the next listing of `relative` below the Download folder.
    #[allow(dead_code, reason = "used by the `ops_*` tests only")]
    pub fn refuse_next_listing(&self, relative: &str) {
        *self.unlistable.lock().expect("unlistable") = Some(self.uri(relative));
    }

    /// The calls that changed the device, in order.
    pub fn calls(&self) -> Vec<DeviceCall> {
        self.calls.lock().expect("call log").clone()
    }

    /// The items below the Download folder, relative to it, sorted.
    pub fn items(&self) -> Vec<String> {
        let prefix = format!("{}/", self.uri(""));
        let items = self.items.lock().expect("items");
        items
            .keys()
            .filter_map(|uri| uri.strip_prefix(&prefix))
            .map(str::to_owned)
            .collect()
    }

    /// The items below the Download folder with the names they were added
    /// under, relative to it, sorted.
    #[allow(dead_code, reason = "used by the `ops_*` tests only")]
    pub fn files(&self) -> Vec<(String, String)> {
        let origins = self.origins.lock().expect("origins");
        let relative = |uri: &str| uri.strip_prefix(&format!("{}/", self.uri(""))).map(str::to_owned);
        origins
            .iter()
            .filter(|(uri, _)| self.file_type(uri) == Some(gio::FileType::Regular))
            .filter_map(|(uri, origin)| relative(uri).zip(relative(origin)))
            .collect()
    }

    /// How often `relative` below the Download folder was listed.
    #[allow(dead_code, reason = "used by the `ops_*` tests only")]
    pub fn listings(&self, relative: &str) -> usize {
        let listed = self.listed.lock().expect("listings");
        let uri = self.uri(relative);
        listed.iter().filter(|folder| **folder == uri).count()
    }

    /// Makes room for an item at `to` where the device takes the name of
    /// another, spelled differently, for it: that file is gone.
    ///
    /// # Errors
    ///
    /// The other item is a folder.
    fn write_over(&self, to: &str, from: Option<&str>) -> Result<(), glib::Error> {
        if !self.ignores_case {
            return Ok(());
        }
        let mut items = self.items.lock().expect("items");
        let is_other = |uri: &&String| {
            uri.as_str() != to && Some(uri.as_str()) != from && uri.to_lowercase() == to.to_lowercase()
        };
        let Some(other) = items.keys().find(is_other).cloned() else {
            return Ok(());
        };
        if items.get(&other) == Some(&gio::FileType::Directory) {
            return Err(device_error(
                gio::IOErrorEnum::Failed,
                "libmtp error: general error",
            ));
        }
        items.remove(&other);
        self.origins.lock().expect("origins").remove(&other);
        Ok(())
    }

    /// MTP `SendObjectInfo` of the new folder `uri`.
    fn make_folder(&self, uri: &str) -> Result<(), glib::Error> {
        self.record(DeviceCall::MakeFolder(uri.to_owned()));
        if self.file_type(uri).is_some() {
            return Err(device_error(
                gio::IOErrorEnum::Exists,
                "Target file already exists",
            ));
        }
        self.write_over(uri, None)?;
        let mut items = self.items.lock().expect("items");
        items.insert(uri.to_owned(), gio::FileType::Directory);
        Ok(())
    }

    /// Adds the item `relative` of `file_type`, and any missing parent
    /// folders.
    fn add(&self, relative: &str, file_type: gio::FileType) {
        let mut items = self.items.lock().expect("items");
        let mut uri = self.root.trim_end_matches('/').to_owned();
        let path = format!("{DOWNLOAD_FOLDER}/{relative}");
        let mut parts = path.split('/').filter(|part| !part.is_empty()).peekable();
        while let Some(part) = parts.next() {
            uri = format!("{uri}/{part}");
            let part_type = if parts.peek().is_none() {
                file_type
            } else {
                gio::FileType::Directory
            };
            items.entry(uri.clone()).or_insert(part_type);
            let mut origins = self.origins.lock().expect("origins");
            origins.entry(uri.clone()).or_insert_with(|| uri.clone());
        }
    }

    /// What the item at `uri` is, or `None` when it does not exist.
    fn file_type(&self, uri: &str) -> Option<gio::FileType> {
        self.items.lock().expect("items").get(uri).copied()
    }

    /// The escaped names of the items directly inside `folder`, sorted.
    fn children_of(&self, folder: &str) -> Vec<(String, gio::FileType)> {
        let prefix = format!("{folder}/");
        let items = self.items.lock().expect("items");
        items
            .iter()
            .filter_map(|(uri, file_type)| Some((uri.strip_prefix(&prefix)?.to_owned(), *file_type)))
            .filter(|(rest, _)| !rest.contains('/'))
            .collect()
    }

    /// MTP `SetObjectPropValue`: renames `from` to the sibling URI
    /// `renamed`, answering as [`FakeDevice::answer_renames`] set. A taken
    /// name is refused, as devices do.
    fn rename(&self, from: &str, renamed: &str, name: &str) -> Result<(), glib::Error> {
        self.record(DeviceCall::Rename {
            from: from.to_owned(),
            name: name.to_owned(),
        });
        let answer = *self.rename_answer.lock().expect("rename answer");
        if answer == RenameAnswer::NameTakenMeanwhile {
            let mut items = self.items.lock().expect("items");
            items.insert(renamed.to_owned(), gio::FileType::Regular);
        }
        if answer == RenameAnswer::Refused || self.file_type(renamed).is_some() {
            return Err(device_error(
                gio::IOErrorEnum::Failed,
                "libmtp error: could not rename",
            ));
        }
        self.write_over(renamed, Some(from))?;
        self.relocate(from, renamed);
        if answer == RenameAnswer::DoneButReportsError {
            return Err(device_error(
                gio::IOErrorEnum::Cancelled,
                "Operation was cancelled",
            ));
        }
        Ok(())
    }

    /// MTP `MoveObject`, or [`Self::ftp`]'s rename: never overwrites.
    fn move_item(&self, from: &str, to: &str, flags: gio::FileCopyFlags) -> Result<(), glib::Error> {
        self.record(DeviceCall::Move {
            from: from.to_owned(),
            to: to.to_owned(),
            flags,
        });
        let is_into_folder =
            self.root.starts_with("ftp") && self.file_type(to) == Some(gio::FileType::Directory);
        let inside = from.rsplit_once('/').map(|(_, name)| format!("{to}/{name}"));
        let to = inside.as_deref().filter(|_| is_into_folder).unwrap_or(to);
        if self.file_type(to).is_some() {
            return Err(device_error(gio::IOErrorEnum::Exists, "Target file exists"));
        }
        self.write_over(to, Some(from))?;
        self.relocate(from, to);
        Ok(())
    }

    /// MTP `DeleteObject`: removes a file or an empty folder.
    fn delete(&self, uri: &str) -> Result<(), glib::Error> {
        self.record(DeviceCall::Delete(uri.to_owned()));
        if self.file_type(uri).is_none() {
            return Err(device_error(
                gio::IOErrorEnum::NotFound,
                "No such file or directory",
            ));
        }
        if !self.children_of(uri).is_empty() {
            return Err(device_error(gio::IOErrorEnum::NotEmpty, "Directory not empty"));
        }
        self.items.lock().expect("items").remove(uri);
        Ok(())
    }

    /// Adds `call` to the log.
    fn record(&self, call: DeviceCall) {
        self.calls.lock().expect("call log").push(call);
    }

    /// Renames `from` and everything below it to `to`.
    fn relocate(&self, from: &str, to: &str) {
        let mut items = self.items.lock().expect("items");
        let mut origins = self.origins.lock().expect("origins");
        let inside = format!("{from}/");
        let moved: Vec<String> = items
            .keys()
            .filter(|uri| *uri == from || uri.starts_with(&inside))
            .cloned()
            .collect();
        for old in moved {
            let file_type = items.remove(&old).expect("listed above");
            let new = format!("{to}{}", &old[from.len()..]);
            if let Some(origin) = origins.remove(&old) {
                origins.insert(new.clone(), origin);
            }
            items.insert(new, file_type);
        }
    }
}

/// A GIO error the device reports.
fn device_error(code: gio::IOErrorEnum, message: &str) -> glib::Error {
    glib::Error::new(code, message)
}

/// The devices by URI authority, for the scheme handler.
fn devices() -> &'static Mutex<HashMap<String, Arc<FakeDevice>>> {
    static DEVICES: OnceLock<Mutex<HashMap<String, Arc<FakeDevice>>>> = OnceLock::new();
    DEVICES.get_or_init(Mutex::default)
}

/// Routes the `mtp://` and `ftp://` URIs of fake devices to [`DeviceFile`],
/// once per test process.
fn register_scheme_handlers() {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        for scheme in ["mtp", "ftp"] {
            let registered = gio::Vfs::default().register_uri_scheme(
                scheme,
                Some(Box::new(|_vfs, uri| device_file_for(uri))),
                Some(Box::new(|_vfs, parse_name| device_file_for(parse_name))),
            );
            assert!(registered, "the {scheme} scheme handler could not be registered");
        }
    });
}

/// The fake file for `uri`, or `None` to let the real backend handle it.
fn device_file_for(uri: &str) -> Option<gio::File> {
    let authority = uri.split_once("://")?.1.split('/').next()?;
    let registry = devices().lock().expect("device registry");
    let device = registry.get(authority)?;
    Some(DeviceFile::new(uri.trim_end_matches('/'), Arc::clone(device)).upcast())
}
