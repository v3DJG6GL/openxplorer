// SPDX-License-Identifier: AGPL-3.0-only
//! The sync state of items in an `OpenVFS` folder (DEV-017), as Windows 11
//! File Explorer shows `OneDrive`'s in its Status column and over icons.
//!
//! Two sources say it. Every item's own attribute ([`super::CloudState`])
//! says whether its contents are here and what the user chose for it,
//! read with the listing and never by opening the file. The cloud
//! client that keeps the folder says the rest through its local socket,
//! the "socket API" the ownCloud family's desktop clients (Nextcloud,
//! `OpenCloud`, ownCloud and their branded builds) offer file managers:
//! one line per message, UTF-8, ended by `\n`, as
//!
//! - `REGISTER_PATH:<folder>` and `UNREGISTER_PATH:<folder>`: the folders
//!   the client syncs, sent as a file manager connects and whenever one
//!   is added or removed;
//! - `STATUS:<status>:<path>`: an item's sync status, the answer to
//!   `RETRIEVE_FILE_STATUS:<path>` and, for the items of every folder a
//!   status was asked in, pushed as it changes. `<status>` is `OK`,
//!   `SYNC`, `NEW`, `IGNORE`, `WARNING`, `ERROR` or `NOP`, with `+SWM`
//!   for an item shared with or by the user and, from `OpenCloud`, `+VIRT`,
//!   `+AL` (always kept here) and `+OO` (online only);
//! - `UPDATE_VIEW:<folder>`: the folder's sync ended, and its items may
//!   have changed.
//!
//! The app asks with `RETRIEVE_FILE_STATUS:<path>` and sets what the user
//! chose with `MAKE_AVAILABLE_LOCALLY:<paths>` ("Always keep on this
//! device") and `MAKE_ONLINE_ONLY:<paths>` ("Free up space"), several
//! paths parted by the record separator `\x1e`. The protocol is
//! reimplemented here from its description; no client code is used.
//!
//! The client is found through the folder's mount: `OpenVFS` records the
//! owner, `<client>:<account>`, in the attribute
//! `user.openvfs.registration` of the folder it mounts on, and some
//! builds name it as the mount's source too. The ownCloud family's
//! clients listen on `$XDG_RUNTIME_DIR/<client>/socket`.
//!
//! A folder a client syncs in full, without virtual files (a plain
//! folder on this computer, such as `~/Documents`), is on no mount: it is
//! found among the folders the family's clients register
//! ([`family_sockets`]), and has no attributes. Such a client speaks the
//! same protocol, never sends `+VIRT`, `+AL` or `+OO`, and offers neither
//! command; an item it calls in step is on this device.

use std::path::{Path, PathBuf};

use super::client_menu::{self, OfferedItem};
use super::msgpack::{self, Value};
use super::{Availability, CloudState, Pin};

/// The attribute of an `OpenVFS` mount's folder naming the client that
/// registered it.
pub const REGISTRATION_ATTRIBUTE: &str = "user.openvfs.registration";

/// What separates several paths in one command.
const RECORD_SEPARATOR: char = '\u{1e}';

/// The longest client name taken from an owner, as a folder name.
const MAX_CLIENT_NAME: usize = 64;

/// The longest path a client's message or a command may hold, in bytes;
/// a longer one is ignored (`PATH_MAX` on Linux).
pub const MAX_PATH_BYTES: usize = 4096;

/// The clients of the ownCloud family whose socket is tried for a mount
/// that records no owner, in this order; a mount that records one is
/// asked of its owner's socket only.
const FAMILY: [&str; 3] = ["Nextcloud", "OpenCloud", "ownCloud"];

/// What a client says an item's sync is doing (`STATUS`'s first part).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Activity {
    /// In step with the server (`OK`).
    UpToDate,
    /// Being uploaded or downloaded (`SYNC`).
    Syncing,
    /// Waiting to be synced (`NEW`).
    Pending,
    /// Not synced: left out on purpose, or a warning (`IGNORE`, `WARNING`).
    NotSynced,
    /// Its sync failed (`ERROR`).
    Error,
    /// The client knows nothing of it (`NOP`).
    Unknown,
}

/// An item's status as a client reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reported {
    /// What its sync is doing.
    pub activity: Activity,
    /// It is shared with or by the user (`+SWM`).
    pub shared: bool,
    /// What the user chose, where the client says (`+AL`, `+OO`).
    pub pin: Option<Pin>,
}

impl Reported {
    /// The status `token` names (`OK+SWM`, `SYNC`, `IGNORE+VIRT+AL`);
    /// `None` for a token that is not one.
    pub fn parse(token: &str) -> Option<Self> {
        let mut parts = token.split('+');
        let activity = match parts.next()? {
            "OK" => Activity::UpToDate,
            "SYNC" => Activity::Syncing,
            "NEW" => Activity::Pending,
            "IGNORE" | "WARNING" => Activity::NotSynced,
            "ERROR" => Activity::Error,
            "NOP" => Activity::Unknown,
            _ => return None,
        };
        let mut reported = Self {
            activity,
            shared: false,
            pin: None,
        };
        for flag in parts {
            match flag {
                "SWM" => reported.shared = true,
                "AL" => reported.pin = Some(Pin::AlwaysLocal),
                "OO" => reported.pin = Some(Pin::OnlineOnly),
                // `+VIRT` says what the attribute says; others are not known.
                _ => {}
            }
        }
        Some(reported)
    }
}

/// One line a client sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// It syncs this folder.
    RegisterPath(PathBuf),
    /// It no longer syncs this folder.
    UnregisterPath(PathBuf),
    /// The item at the path has this status.
    Status(Reported, PathBuf),
    /// The folder's sync ended.
    UpdateView(PathBuf),
    /// The client's name for its submenu (`STRING:CONTEXT_MENU_TITLE:…`,
    /// DEV-018), cleaned.
    MenuTitle(String),
    /// The answer to a menu question begins (`GET_MENU_ITEMS:BEGIN`).
    MenuBegin,
    /// An item of the menu being answered (`MENU_ITEM:…`).
    MenuItem(OfferedItem),
    /// The answer to a menu question ends (`GET_MENU_ITEMS:END`).
    MenuEnd,
    /// The version of the socket protocol the client speaks
    /// (`VERSION:<client>:<major>.<minor>`, DEV-018).
    Version(u32, u32),
    /// The client does not know the menu question (`ERROR:…` naming
    /// `GET_MENU_ITEMS`): the answer to the oldest one. An `ERROR:` about
    /// anything else, such as a command an older client does not know, is
    /// [`Message::Other`].
    MenuError,
    /// Anything else: other strings, an item that cannot be offered.
    Other,
}

impl Message {
    /// The message `line` holds, without its line end. A path must be
    /// absolute and at most [`MAX_PATH_BYTES`] long; one that is not, or a
    /// status not known, reads as [`Message::Other`].
    pub fn parse(line: &str) -> Self {
        let line = line.trim_end_matches(['\n', '\r']);
        let absolute = |path: &str| {
            let path = Path::new(path);
            (path.is_absolute() && path.as_os_str().len() <= MAX_PATH_BYTES).then(|| path.to_path_buf())
        };
        let Some((verb, rest)) = line.split_once(':') else {
            return Self::Other;
        };
        let message = match verb {
            "REGISTER_PATH" => absolute(rest).map(Self::RegisterPath),
            "UNREGISTER_PATH" => absolute(rest).map(Self::UnregisterPath),
            "UPDATE_VIEW" => absolute(rest).map(Self::UpdateView),
            // The path may hold colons itself: the status ends at the
            // first one.
            "STATUS" => rest
                .split_once(':')
                .and_then(|(status, path)| Some(Self::Status(Reported::parse(status)?, absolute(path)?))),
            "STRING" => client_menu::parse_title(rest).map(Self::MenuTitle),
            "GET_MENU_ITEMS" => match rest {
                "BEGIN" => Some(Self::MenuBegin),
                "END" => Some(Self::MenuEnd),
                _ => None,
            },
            "MENU_ITEM" => OfferedItem::parse(rest).map(Self::MenuItem),
            "VERSION" => rest.rsplit_once(':').and_then(|(_, protocol)| {
                let (major, minor) = protocol.split_once('.')?;
                Some(Self::Version(major.parse().ok()?, minor.parse().ok()?))
            }),
            "ERROR" => rest
                .contains(client_menu::GET_MENU_ITEMS)
                .then_some(Self::MenuError),
            _ => None,
        };
        message.unwrap_or(Self::Other)
    }
}

/// Whether the path `path` can be sent to a client and mean the same
/// item there: absolute, UTF-8, at most [`MAX_PATH_BYTES`] long, without
/// a line end or the record separator, and unchanged by what the client
/// does to every line it reads. Nextcloud's client trims a line's white
/// space and puts it in Unicode's composed form (NFC) first, so a path
/// that ends in white space, or a name in another form, would name
/// another item or none.
pub fn sendable(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return false;
    };
    path.is_absolute()
        && text.len() <= MAX_PATH_BYTES
        && !text.contains(['\n', '\r', RECORD_SEPARATOR])
        && text.trim() == text
        && glib::normalize(text, glib::NormalizeMode::DefaultCompose) == text
}

/// A command for a client: `verb` with `paths`, parted by the record
/// separator, and its line end. `None` when a path cannot be sent (see
/// [`sendable`]), or there is none.
pub fn command(verb: &str, paths: &[&Path]) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    let mut line = format!("{verb}:");
    for (index, path) in paths.iter().enumerate() {
        if !sendable(path) {
            return None;
        }
        let text = path.to_str()?;
        if index > 0 {
            line.push(RECORD_SEPARATOR);
        }
        line.push_str(text);
    }
    line.push('\n');
    Some(line)
}

/// What the Status column shows for an item, and the emblem over its
/// icon, as Windows 11 shows a `OneDrive` item's: its icon's name says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CloudStatus {
    /// "Available when online": a cloud outline.
    OnlineOnly,
    /// "Available on this device": a green check outline.
    Local,
    /// "Always available on this device": a filled green check circle.
    AlwaysLocal,
    /// "Syncing": two arrows.
    Syncing,
    /// "Sync pending": two arrows, as Windows draws an item waiting to
    /// sync.
    Pending,
    /// "Not synced": a warning, as for an item the client leaves out.
    NotSynced,
    /// "Sync error": a red cross.
    Error,
}

impl CloudStatus {
    /// Every status, in the order the Status column sorts them.
    pub const ALL: [Self; 7] = [
        Self::OnlineOnly,
        Self::Local,
        Self::AlwaysLocal,
        Self::Syncing,
        Self::Pending,
        Self::NotSynced,
        Self::Error,
    ];

    /// The stable key of the status, for CSS classes and tests.
    pub const fn key(self) -> &'static str {
        match self {
            Self::OnlineOnly => "online-only",
            Self::Local => "local",
            Self::AlwaysLocal => "always-local",
            Self::Syncing => "syncing",
            Self::Pending => "pending",
            Self::NotSynced => "not-synced",
            Self::Error => "error",
        }
    }
}

/// What the Status column and the icon views show for an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Shown {
    /// The item's status; `None` shows none.
    pub status: Option<CloudStatus>,
    /// It is shared with or by the user: Windows' "Shared" people icon.
    pub shared: bool,
}

impl Shown {
    /// What an item shows: `state`, its attribute's state (`None` outside
    /// an `OpenVFS` folder), and `reported`, what its client said of it.
    /// What the sync is doing goes first (syncing, an error); else the
    /// attribute says whether the contents are here. A folder, whose
    /// attribute `OpenVFS` fills in as here whatever its contents, shows
    /// only what the user chose for it (always kept here, or online only)
    /// or a sync the client reports as running, waiting or failed: a
    /// folder the client calls in step may still hold files online only,
    /// so it shows no status, as Windows shows none. Without an attribute,
    /// in a folder a client syncs without virtual files, everything is
    /// here: an item, file or folder, the client calls in step is on this
    /// device, and one it knows nothing of shows nothing.
    pub fn of(state: Option<CloudState>, is_dir: bool, reported: Option<Reported>) -> Self {
        let shared = reported.is_some_and(|reported| reported.shared);
        let activity = reported.map(|reported| reported.activity);
        let pin = reported
            .and_then(|reported| reported.pin)
            .or_else(|| state.map(|state| state.pin));
        let from_activity = match activity {
            Some(Activity::Syncing) => Some(CloudStatus::Syncing),
            Some(Activity::Pending) => Some(CloudStatus::Pending),
            Some(Activity::Error) => Some(CloudStatus::Error),
            Some(Activity::NotSynced) => Some(CloudStatus::NotSynced),
            _ => None,
        };
        let status = from_activity.or_else(|| {
            let pinned = pin == Some(Pin::AlwaysLocal);
            let Some(state) = state else {
                return match activity {
                    Some(Activity::UpToDate) if pinned => Some(CloudStatus::AlwaysLocal),
                    Some(Activity::UpToDate) => Some(CloudStatus::Local),
                    _ => None,
                };
            };
            if is_dir {
                return match pin {
                    Some(Pin::AlwaysLocal) => Some(CloudStatus::AlwaysLocal),
                    Some(Pin::OnlineOnly) => Some(CloudStatus::OnlineOnly),
                    _ => None,
                };
            }
            match state.availability {
                Availability::Local if pinned => Some(CloudStatus::AlwaysLocal),
                Availability::Local => Some(CloudStatus::Local),
                Availability::Downloading => Some(CloudStatus::Syncing),
                // A missing or odd attribute counts as online only, as
                // everywhere else.
                Availability::OnlineOnly | Availability::Unknown => Some(CloudStatus::OnlineOnly),
            }
        });
        Self { status, shared }
    }

    /// Whether it shows nothing.
    pub fn is_empty(self) -> bool {
        self.status.is_none() && !self.shared
    }
}

/// What the user chose for the folder `folder` on the `OpenVFS` mount at
/// `root`, following `Inherited` up to the first folder that chose,
/// `root` the last: the pin of an item in it that inherits its folder's.
/// Reads one attribute per folder; blocks.
pub fn folder_pin(folder: &Path, root: &Path) -> Pin {
    let mut current = Some(folder);
    while let Some(folder) = current.filter(|folder| folder.starts_with(root)) {
        let pin = super::read_state(folder).pin;
        if pin != Pin::Inherited {
            return pin;
        }
        current = folder.parent();
    }
    Pin::Inherited
}

/// The `OpenVFS` mount an item is on, and who registered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudRoot {
    /// The folder it is mounted on.
    pub root: PathBuf,
    /// Its owner, `<client>:<account>`, where the mount records one.
    pub owner: Option<String>,
}

impl CloudRoot {
    /// The sockets of the client that may keep this mount, in the order
    /// to try them, under the runtime folder `runtime`: its owner's,
    /// or, where it records none, each of the ownCloud family's.
    pub fn sockets(&self, runtime: &Path) -> Vec<PathBuf> {
        match self.owner.as_deref() {
            Some(owner) => client_name(owner)
                .map(|client| client_socket(runtime, client))
                .into_iter()
                .collect(),
            None => family_sockets(runtime),
        }
    }
}

/// The socket of the client `client` under the runtime folder `runtime`.
fn client_socket(runtime: &Path, client: &str) -> PathBuf {
    runtime.join(client).join("socket")
}

/// The sockets of the ownCloud family's clients under the runtime folder
/// `runtime`, in the order to try them: those a folder on no mount, which
/// a client syncs without virtual files, is looked for among. Only these
/// are tried, never every socket in the folder, which other programs
/// keep there too.
pub fn family_sockets(runtime: &Path) -> Vec<PathBuf> {
    FAMILY
        .into_iter()
        .map(|client| client_socket(runtime, client))
        .collect()
}

/// The client's name in the owner `owner` (`Nextcloud:3c6e…` gives
/// `Nextcloud`), when it is one a folder may be called
/// ([`crate::location::validate_name`]) and short.
pub fn client_name(owner: &str) -> Option<&str> {
    let (name, _) = owner.split_once(':')?;
    let fits = crate::location::validate_name(name).is_ok()
        && name.len() <= MAX_CLIENT_NAME
        // C1 controls too, which `validate_name` lets through.
        && !name.chars().any(char::is_control);
    fits.then_some(name)
}

/// The owner a registration attribute `bytes` names (a `MessagePack`
/// map with the string `owner`).
pub fn decode_registration(bytes: &[u8]) -> Option<String> {
    match msgpack::decode(bytes)?.get("owner")? {
        Value::Str(owner) if !owner.is_empty() => Some(owner.clone()),
        _ => None,
    }
}

/// The owner a mount's source names: `<client>:<account>`, not the
/// plain `openvfs` most mounts give.
fn owner_from_source(source: &str) -> Option<String> {
    client_name(source).map(|_| source.to_owned())
}

/// The `OpenVFS` mount the item at `path` is on and its owner; `None`
/// when it is on none. Reads the mount table and one attribute of the
/// mount's folder; blocks.
pub fn cloud_root_of(path: &Path) -> Option<CloudRoot> {
    if !super::is_on_openvfs(path) {
        return None;
    }
    let real = std::fs::canonicalize(path).ok()?;
    let (root, source) = if let Some(root) = super::pretended_root(&real) {
        (root, None)
    } else {
        let mounts = super::mounts()?;
        let mount = crate::network::mount_for_path(&real.to_string_lossy(), &mounts)?;
        (PathBuf::from(&mount.path), Some(mount.source.clone()))
    };
    let owner = source.as_deref().and_then(owner_from_source).or_else(|| {
        xattr::get(&root, REGISTRATION_ATTRIBUTE)
            .ok()
            .flatten()
            .and_then(|bytes| decode_registration(&bytes))
    });
    Some(CloudRoot { root, owner })
}

/// The registration attribute `OpenVFS` writes on the folder it mounts on
/// for `owner`, for tests.
#[doc(hidden)]
pub fn encode_registration_for_tests(owner: &str) -> Vec<u8> {
    // {"owner": <owner>, "version": 1}
    let mut bytes = vec![0x82, 0xa5];
    bytes.extend_from_slice(b"owner");
    let length = u8::try_from(owner.len()).unwrap_or(u8::MAX);
    bytes.extend_from_slice(&[0xd9, length]);
    bytes.extend_from_slice(&owner.as_bytes()[..usize::from(length)]);
    bytes.push(0xa7);
    bytes.extend_from_slice(b"version");
    bytes.push(0x01);
    bytes
}

/// Registers the folder `root` for `owner`, as `OpenVFS` does before it
/// mounts on it, for tests.
///
/// # Errors
///
/// When its file system keeps no user attributes.
#[doc(hidden)]
pub fn register_for_tests(root: &Path, owner: &str) -> std::io::Result<()> {
    xattr::set(
        root,
        REGISTRATION_ATTRIBUTE,
        &encode_registration_for_tests(owner),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(availability: Availability, pin: Pin) -> CloudState {
        CloudState { availability, pin }
    }

    /// Each status a client sends reads as what it says, with its
    /// flags in any order; a token that is none is refused.
    ///
    /// parity: DEV-017
    #[test]
    fn a_clients_status_tokens_read_as_what_they_say() {
        let read = |token| Reported::parse(token).map(|reported| reported.activity);
        assert_eq!(read("OK"), Some(Activity::UpToDate));
        assert_eq!(read("SYNC"), Some(Activity::Syncing));
        assert_eq!(read("NEW"), Some(Activity::Pending));
        assert_eq!(read("IGNORE"), Some(Activity::NotSynced));
        assert_eq!(read("WARNING"), Some(Activity::NotSynced));
        assert_eq!(read("ERROR"), Some(Activity::Error));
        assert_eq!(read("NOP"), Some(Activity::Unknown));
        assert_eq!(read("BUSY"), None);
        assert_eq!(read(""), None);
        let shared = Reported::parse("OK+SWM").expect("a status");
        assert!(shared.shared);
        assert_eq!(shared.pin, None);
        let pinned = Reported::parse("SYNC+VIRT+AL+SWM").expect("a status");
        assert_eq!(pinned.activity, Activity::Syncing);
        assert_eq!(pinned.pin, Some(Pin::AlwaysLocal));
        assert!(pinned.shared);
        assert_eq!(
            Reported::parse("OK+OO").and_then(|reported| reported.pin),
            Some(Pin::OnlineOnly)
        );
    }

    /// A client's lines read as their messages; a path may hold colons,
    /// a relative path or an unknown status is no message, and a line end
    /// is passed over.
    ///
    /// parity: DEV-017
    #[test]
    fn a_clients_lines_read_as_their_messages() {
        let path = PathBuf::from;
        assert_eq!(
            Message::parse("REGISTER_PATH:/home/demo/Cloud\n"),
            Message::RegisterPath(path("/home/demo/Cloud"))
        );
        assert_eq!(
            Message::parse("UNREGISTER_PATH:/home/demo/Cloud"),
            Message::UnregisterPath(path("/home/demo/Cloud"))
        );
        assert_eq!(
            Message::parse("UPDATE_VIEW:/home/demo/Cloud\r\n"),
            Message::UpdateView(path("/home/demo/Cloud"))
        );
        assert_eq!(
            Message::parse("STATUS:OK+SWM:/home/demo/Cloud/Plans: draft 2.odt"),
            Message::Status(
                Reported {
                    activity: Activity::UpToDate,
                    shared: true,
                    pin: None
                },
                path("/home/demo/Cloud/Plans: draft 2.odt")
            )
        );
        for line in [
            "STATUS:OK:relative/path",
            "STATUS:SOMETHING:/home/demo/Cloud/a",
            "STATUS:OK",
            "REGISTER_PATH:",
            "GET_STRINGS:BEGIN",
            "STRING:SHARE_MENU_TITLE:Share…",
            "GET_MENU_ITEMS:SOMETHING",
            "MENU_ITEM:SHARE::",
            "VERSION:1.1",
            "VERSION:3.0.0:one.1",
            "",
        ] {
            assert_eq!(Message::parse(line), Message::Other, "{line:?}");
        }
        let too_long = format!("STATUS:OK:/{}", "a".repeat(MAX_PATH_BYTES));
        assert_eq!(Message::parse(&too_long), Message::Other, "a path over 4 KiB");
    }

    /// A client's name and its answer to a menu question read as their
    /// messages (DEV-018), their texts cleaned.
    ///
    /// parity: DEV-018
    #[test]
    fn a_clients_menu_lines_read_as_their_messages() {
        assert_eq!(
            Message::parse("STRING:CONTEXT_MENU_TITLE:ExampleCloud\n"),
            Message::MenuTitle("ExampleCloud".into())
        );
        assert_eq!(Message::parse("GET_MENU_ITEMS:BEGIN\n"), Message::MenuBegin);
        assert_eq!(Message::parse("GET_MENU_ITEMS:END"), Message::MenuEnd);
        assert_eq!(
            Message::parse("MENU_ITEM:OPEN_PRIVATE_LINK:d:Open\u{7} in browser\r\n"),
            Message::MenuItem(OfferedItem {
                command: "OPEN_PRIVATE_LINK".into(),
                enabled: false,
                text: "Open in browser".into()
            })
        );
        assert_eq!(Message::parse("VERSION:3.13.0git:1.1\n"), Message::Version(1, 1));
        assert_eq!(Message::parse("VERSION:2.6.0:1.0"), Message::Version(1, 0));
        assert_eq!(
            Message::parse("ERROR:Function command_GET_MENU_ITEMS(QString,SocketListener*) not found"),
            Message::MenuError
        );
        for other in [
            "ERROR:Function command_MAKE_ONLINE_ONLY(QString,SocketListener*) not found",
            "ERROR:argument count is wrong",
            "ERROR:",
        ] {
            assert_eq!(Message::parse(other), Message::Other, "{other:?}");
        }
    }

    /// Commands carry their paths parted by the record separator and end
    /// with a line end; a path that would break the line is never sent.
    ///
    /// parity: DEV-017
    #[test]
    fn commands_carry_their_paths_or_none() {
        let a = Path::new("/home/demo/Cloud/Plans.odt");
        let b = Path::new("/home/demo/Cloud/Photos");
        assert_eq!(
            command("MAKE_AVAILABLE_LOCALLY", &[a]).as_deref(),
            Some("MAKE_AVAILABLE_LOCALLY:/home/demo/Cloud/Plans.odt\n")
        );
        assert_eq!(
            command("MAKE_ONLINE_ONLY", &[a, b]).as_deref(),
            Some("MAKE_ONLINE_ONLY:/home/demo/Cloud/Plans.odt\u{1e}/home/demo/Cloud/Photos\n")
        );
        assert_eq!(command("MAKE_ONLINE_ONLY", &[]), None);
        assert_eq!(command("RETRIEVE_FILE_STATUS", &[Path::new("relative")]), None);
        for odd in [
            "/home/demo/Cloud/two\nlines",
            "/home/demo/Cloud/a\u{1e}b",
            "/x\r",
            // The client trims a line and composes it (NFC) first.
            "/home/demo/Cloud/Notes ",
            "/home/demo/Cloud/Notes\u{3000}",
            "/home/demo/Cloud/Cafe\u{301}.txt",
        ] {
            assert!(!sendable(Path::new(odd)), "{odd:?}");
            assert_eq!(command("MAKE_ONLINE_ONLY", &[a, Path::new(odd)]), None, "{odd:?}");
        }
        assert!(sendable(Path::new("/home/demo/Cloud/Caf\u{e9}.txt")), "composed");
        assert!(sendable(Path::new("/home/demo/Cloud/ leading space.txt")));
        assert!(!sendable(Path::new(&format!("/{}", "a".repeat(MAX_PATH_BYTES)))));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let not_utf8 = Path::new(std::ffi::OsStr::from_bytes(b"/home/demo/\xff"));
            assert_eq!(command("RETRIEVE_FILE_STATUS", &[not_utf8]), None);
        }
    }

    /// A file shows what its attribute says, pinned as Windows' filled
    /// check; what the client reports of its sync goes first. A folder
    /// shows only what the user chose or what the client reports, and an
    /// item elsewhere shows nothing.
    ///
    /// parity: DEV-017
    #[test]
    fn an_items_status_comes_from_its_attribute_and_its_client() {
        use Availability as A;
        let file = |state, reported| Shown::of(Some(state), false, reported).status;
        let ok = Reported::parse("OK");
        assert_eq!(
            file(state(A::OnlineOnly, Pin::Inherited), None),
            Some(CloudStatus::OnlineOnly)
        );
        assert_eq!(
            file(state(A::Unknown, Pin::Unknown), None),
            Some(CloudStatus::OnlineOnly)
        );
        assert_eq!(
            file(state(A::Local, Pin::Inherited), ok),
            Some(CloudStatus::Local)
        );
        assert_eq!(
            file(state(A::Local, Pin::AlwaysLocal), None),
            Some(CloudStatus::AlwaysLocal)
        );
        assert_eq!(
            file(state(A::Local, Pin::Unspecified), Reported::parse("OK+AL")),
            Some(CloudStatus::AlwaysLocal),
            "the client's pin"
        );
        assert_eq!(
            file(state(A::Downloading, Pin::Inherited), ok),
            Some(CloudStatus::Syncing)
        );
        assert_eq!(
            file(state(A::Local, Pin::Inherited), Reported::parse("SYNC")),
            Some(CloudStatus::Syncing)
        );
        assert_eq!(
            file(state(A::OnlineOnly, Pin::Inherited), Reported::parse("ERROR")),
            Some(CloudStatus::Error)
        );
        assert_eq!(
            file(state(A::Local, Pin::Inherited), Reported::parse("IGNORE")),
            Some(CloudStatus::NotSynced)
        );
        assert_eq!(
            file(state(A::OnlineOnly, Pin::Inherited), Reported::parse("NEW")),
            Some(CloudStatus::Pending),
            "queued: Windows' Sync pending"
        );
        assert_eq!(
            Shown::of(None, false, None).status,
            None,
            "outside a cloud folder"
        );

        let folder = |state, reported| Shown::of(Some(state), true, reported).status;
        assert_eq!(folder(state(A::Local, Pin::Inherited), None), None);
        assert_eq!(
            folder(state(A::Local, Pin::Inherited), ok),
            None,
            "in step, but its files may be online only"
        );
        assert_eq!(
            folder(state(A::Local, Pin::Inherited), Reported::parse("SYNC")),
            Some(CloudStatus::Syncing)
        );
        assert_eq!(
            folder(state(A::Local, Pin::Inherited), Reported::parse("ERROR")),
            Some(CloudStatus::Error)
        );
        assert_eq!(
            folder(state(A::Local, Pin::AlwaysLocal), None),
            Some(CloudStatus::AlwaysLocal)
        );
        assert_eq!(
            folder(state(A::Local, Pin::OnlineOnly), ok),
            Some(CloudStatus::OnlineOnly)
        );

        let shared = Shown::of(
            Some(state(A::Local, Pin::Inherited)),
            false,
            Reported::parse("OK+SWM"),
        );
        assert!(shared.shared);
        assert!(!shared.is_empty());
        assert!(Shown::default().is_empty());
    }

    /// In a folder a client syncs without virtual files, where items have
    /// no attribute, an item it calls in step, file or folder, is on this
    /// device, as Dolphin and Files show such a folder; one it leaves out
    /// is not synced, a sync it runs, waits for or failed shows as such,
    /// and one it knows nothing of shows nothing.
    ///
    /// parity: DEV-017
    #[test]
    fn a_classic_folders_items_show_what_their_client_says() {
        for is_dir in [false, true] {
            let shown = |token| Shown::of(None, is_dir, Reported::parse(token)).status;
            assert_eq!(shown("OK"), Some(CloudStatus::Local), "is_dir {is_dir}");
            assert_eq!(shown("OK+SWM"), Some(CloudStatus::Local), "is_dir {is_dir}");
            assert_eq!(shown("IGNORE"), Some(CloudStatus::NotSynced), "is_dir {is_dir}");
            assert_eq!(shown("WARNING"), Some(CloudStatus::NotSynced), "is_dir {is_dir}");
            assert_eq!(shown("SYNC"), Some(CloudStatus::Syncing), "is_dir {is_dir}");
            assert_eq!(shown("NEW"), Some(CloudStatus::Pending), "is_dir {is_dir}");
            assert_eq!(shown("ERROR"), Some(CloudStatus::Error), "is_dir {is_dir}");
            assert_eq!(shown("NOP"), None, "is_dir {is_dir}");
            assert_eq!(Shown::of(None, is_dir, None).status, None, "is_dir {is_dir}");
        }
        let shared = Shown::of(None, false, Reported::parse("OK+SWM"));
        assert!(shared.shared);
    }

    /// The ownCloud family's sockets are the ones a folder on no mount is
    /// looked for among: one per client, in the runtime folder.
    ///
    /// parity: DEV-017
    #[test]
    fn a_folder_on_no_mount_is_looked_for_among_the_familys_sockets() {
        let runtime = Path::new("/run/user/1000");
        assert_eq!(
            family_sockets(runtime),
            [
                PathBuf::from("/run/user/1000/Nextcloud/socket"),
                PathBuf::from("/run/user/1000/OpenCloud/socket"),
                PathBuf::from("/run/user/1000/ownCloud/socket"),
            ]
        );
    }

    /// The client is the owner's, named before the colon, and its socket
    /// is in the runtime folder under that name; a mount without an owner
    /// tries the ownCloud family's clients, and a name that could leave
    /// the runtime folder is refused.
    ///
    /// parity: DEV-017
    #[test]
    fn the_client_is_found_by_the_mounts_owner() {
        let runtime = Path::new("/run/user/1000");
        let root = |owner: Option<&str>| CloudRoot {
            root: PathBuf::from("/home/demo/Cloud"),
            owner: owner.map(str::to_owned),
        };
        assert_eq!(
            root(Some("OpenCloud:9f1d2c44-0000-4000-8000-000000000001")).sockets(runtime),
            [PathBuf::from("/run/user/1000/OpenCloud/socket")]
        );
        assert_eq!(
            root(Some("ExampleCloud:1")).sockets(runtime),
            [PathBuf::from("/run/user/1000/ExampleCloud/socket")],
            "a branded client"
        );
        assert_eq!(root(None).sockets(runtime).len(), 3);
        assert_eq!(root(Some("../evil:1")).sockets(runtime), Vec::<PathBuf>::new());
        for owner in ["..:1", ".:1", ":1", "no-colon", "a/b:1", "tab\there:1"] {
            assert_eq!(client_name(owner), None, "{owner:?}");
        }
        assert_eq!(owner_from_source("openvfs"), None);
        assert_eq!(
            owner_from_source("Nextcloud:3c6e0b8a").as_deref(),
            Some("Nextcloud:3c6e0b8a")
        );
        assert_eq!(
            decode_registration(&encode_registration_for_tests("Nextcloud:3c6e0b8a")).as_deref(),
            Some("Nextcloud:3c6e0b8a")
        );
        assert_eq!(decode_registration(b"not msgpack"), None);
    }

    /// An item that inherits its folder's pin takes the pin of the first
    /// folder up to the mount's root that chose one.
    ///
    /// parity: DEV-017
    #[test]
    fn a_folders_pin_is_inherited_from_the_folder_that_chose() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        if !super::super::keeps_user_attributes_for_tests(folder.path()) {
            return;
        }
        let root = folder.path();
        let kept = root.join("Kept");
        let inner = kept.join("Inner");
        std::fs::create_dir_all(&inner).expect("folders");
        super::super::mark_for_tests(root, 0, 0).expect("attribute");
        super::super::mark_for_tests(&kept, 0, 2).expect("attribute");
        super::super::mark_for_tests(&inner, 0, 3).expect("attribute");
        assert_eq!(folder_pin(&inner, root), Pin::AlwaysLocal);
        assert_eq!(folder_pin(&kept, root), Pin::AlwaysLocal);
        assert_eq!(folder_pin(root, root), Pin::Unspecified);
        super::super::mark_for_tests(&kept, 0, 3).expect("attribute");
        assert_eq!(folder_pin(&inner, root), Pin::Unspecified, "up to the root");
    }

    /// On a mount, the root and its owner are found: the owner from the
    /// registration attribute on the mount's folder; elsewhere, none.
    ///
    /// parity: DEV-017
    #[test]
    fn a_mounts_root_and_owner_are_read_from_its_folder() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        if !super::super::keeps_user_attributes_for_tests(folder.path()) {
            return;
        }
        let inner = folder.path().join("Reports");
        std::fs::create_dir(&inner).expect("a folder");
        assert_eq!(cloud_root_of(&inner), None, "not a mount yet");
        let _mount = super::super::pretend_openvfs_mount(folder.path());
        let real = std::fs::canonicalize(folder.path()).expect("a real path");
        assert_eq!(
            cloud_root_of(&inner),
            Some(CloudRoot {
                root: real.clone(),
                owner: None
            })
        );
        xattr::set(
            folder.path(),
            REGISTRATION_ATTRIBUTE,
            &encode_registration_for_tests("ExampleCloud:00000000-0000-4000-8000-000000000042"),
        )
        .expect("registered");
        assert_eq!(
            cloud_root_of(&inner).and_then(|root| root.owner),
            Some("ExampleCloud:00000000-0000-4000-8000-000000000042".to_owned())
        );
    }
}
