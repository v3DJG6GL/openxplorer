// SPDX-License-Identifier: AGPL-3.0-only
//! Files a cloud client keeps online only (DEV-016).
//!
//! The desktop clients of Nextcloud (version 35 and later), `OpenCloud`
//! and others of the ownCloud family keep a synced folder as "virtual
//! files" through `OpenVFS`, `OpenCloud`'s FUSE file system: the folder is
//! a mount of the type `fuse.openvfs`, every item lists with its real
//! size, and an item whose contents are not on this computer is
//! downloaded as soon as a program opens it, the reading program waiting
//! until it is. Each item carries its state in the extended attribute
//! `user.openvfs.data`, a `MessagePack` map whose `state` says whether
//! the contents are here (`0`, hydrated), online only (`1`) or on their
//! way (`2`), and whose `pinstate` says what the user chose for it.
//!
//! The app reads nothing of an item on such a mount on its own unless
//! that attribute says its contents are here: no thumbnail, no preview,
//! no metadata and no text for a search. A missing, unreadable or
//! malformed attribute counts as online only, so nothing is downloaded
//! by mistake. Windows' Cloud Files API keeps the same rule: Explorer
//! draws an online-only file by its type's icon. The mount is told by
//! its type alone, whichever client registered it.
//!
//! Asking the file system blocks: run it off the main thread.

pub mod client_menu;
mod msgpack;
pub mod socket;
pub mod sync;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::network::{mount_for_path, parse_mount_table, MountEntry};

use msgpack::Value;

/// The mount table's type of an `OpenVFS` mount.
pub const OPENVFS_FILESYSTEM: &str = "fuse.openvfs";

/// The extended attribute that holds an item's state.
pub const DATA_ATTRIBUTE: &str = "user.openvfs.data";

/// `statfs`'s number for every FUSE file system.
const FUSE_MAGIC: u64 = 0x6573_5546;

/// How long a mount table read is used again: a folder listed after that
/// reads it anew, so a client that mounts or unmounts its folder is seen.
const TABLE_LIFE: Duration = Duration::from_secs(2);

/// Whether an item's contents are on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// Its contents are here (`OpenVFS`'s `Hydrated`).
    Local,
    /// Only a placeholder is here (`DeHydrated`).
    OnlineOnly,
    /// Its contents are being downloaded (`Hydrating`).
    Downloading,
    /// The state is missing, malformed or one the app does not know.
    Unknown,
}

/// What the user chose for an item: `OpenVFS`'s `PinStates`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    /// Nothing chosen.
    Unspecified,
    /// "Free up space": kept online only.
    OnlineOnly,
    /// "Always keep on this device".
    AlwaysLocal,
    /// As its folder.
    Inherited,
    /// Not synced.
    Excluded,
    /// Missing or not known.
    Unknown,
}

/// The cloud state of an item on an `OpenVFS` mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloudState {
    /// Whether its contents are here.
    pub availability: Availability,
    /// What the user chose for it.
    pub pin: Pin,
}

impl CloudState {
    /// The state of an item whose attribute is missing or malformed.
    pub const UNKNOWN: Self = Self {
        availability: Availability::Unknown,
        pin: Pin::Unknown,
    };

    /// Whether the item's contents are on this computer, so reading it
    /// downloads nothing.
    pub fn is_local(self) -> bool {
        self.availability == Availability::Local
    }

    /// The state the attribute `bytes` hold ([`DATA_ATTRIBUTE`]).
    pub fn decode(bytes: &[u8]) -> Self {
        let Some(map) = msgpack::decode(bytes).filter(|value| matches!(value, Value::Map(_))) else {
            return Self::UNKNOWN;
        };
        let availability = match map.get("state") {
            Some(Value::Int(0)) => Availability::Local,
            Some(Value::Int(1)) => Availability::OnlineOnly,
            Some(Value::Int(2)) => Availability::Downloading,
            Some(Value::Str(name)) => match name.as_str() {
                "hydrated" => Availability::Local,
                "dehydrated" => Availability::OnlineOnly,
                "hydrating" => Availability::Downloading,
                _ => Availability::Unknown,
            },
            _ => Availability::Unknown,
        };
        let pin = match map.get("pinstate") {
            Some(Value::Int(0)) => Pin::Unspecified,
            Some(Value::Int(1)) => Pin::OnlineOnly,
            Some(Value::Int(2)) => Pin::AlwaysLocal,
            Some(Value::Int(3)) => Pin::Inherited,
            Some(Value::Int(4)) => Pin::Excluded,
            _ => Pin::Unknown,
        };
        Self { availability, pin }
    }
}

/// The state of the item at `path` when it is on an `OpenVFS` mount;
/// `None` anywhere else. A link is followed, as a reader would follow it.
/// Blocks.
pub fn state_of(path: &Path) -> Option<CloudState> {
    is_on_openvfs(path).then(|| read_state(path))
}

/// Whether reading the item at `path` would download it: it is on an
/// `OpenVFS` mount and its attribute does not say its contents are here.
/// Blocks.
pub fn is_online_only(path: &Path) -> bool {
    state_of(path).is_some_and(|state| !state.is_local())
}

/// The state [`DATA_ATTRIBUTE`] of the item at `path` says, which is
/// [`CloudState::UNKNOWN`] when it cannot be read. Asks only for the
/// attribute: the file is never opened. Blocks.
pub fn read_state(path: &Path) -> CloudState {
    match xattr::get_deref(path, DATA_ATTRIBUTE) {
        Ok(Some(bytes)) => CloudState::decode(&bytes),
        _ => CloudState::UNKNOWN,
    }
}

/// Whether `path` is on an `OpenVFS` mount: a FUSE file system that the
/// mount table names `fuse.openvfs`, or, where the mount table cannot be
/// read, whose item carries `OpenVFS`'s attribute. A path that cannot be
/// asked about is not. Blocks.
pub fn is_on_openvfs(path: &Path) -> bool {
    if is_pretended(path) {
        return true;
    }
    let Ok(stat) = rustix::fs::statfs(path) else {
        return false;
    };
    // The magic number is positive; f_type's width and sign differ between
    // targets.
    if u64::try_from(stat.f_type).unwrap_or_default() != FUSE_MAGIC {
        return false;
    }
    // statfs followed the links on the way; the mount table names the
    // real path's mount.
    let Ok(real) = std::fs::canonicalize(path) else {
        return false;
    };
    is_openvfs_by(&real, mounts().as_deref().map(Vec::as_slice), || {
        matches!(xattr::get_deref(path, DATA_ATTRIBUTE), Ok(Some(_)))
    })
}

/// Whether `path`, on a FUSE file system, is on an `OpenVFS` mount, by the
/// mount table `mounts`, or by `has_attribute`, whether the item carries
/// `OpenVFS`'s attribute, when the table could not be read.
fn is_openvfs_by(path: &Path, mounts: Option<&[MountEntry]>, has_attribute: impl FnOnce() -> bool) -> bool {
    match mounts {
        Some(mounts) => is_openvfs_in(path, mounts),
        None => has_attribute(),
    }
}

/// Whether `path` is on a mount of `mounts` of the type `fuse.openvfs`:
/// the deepest mount point that holds it, the one mounted last of several
/// at the same point.
fn is_openvfs_in(path: &Path, mounts: &[MountEntry]) -> bool {
    mount_for_path(&path.to_string_lossy(), mounts)
        .is_some_and(|mount| mount.filesystem == OPENVFS_FILESYSTEM)
}

/// Whether any `OpenVFS` mount is on this computer, so a link anywhere may
/// lead into one. Reads the mount table at most every [`TABLE_LIFE`];
/// blocks.
pub fn any_openvfs_mount() -> bool {
    if !PRETENDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_empty()
    {
        return true;
    }
    mounts().is_some_and(|mounts| mounts.iter().any(|mount| mount.filesystem == OPENVFS_FILESYSTEM))
}

/// This process's mount table, read again once [`TABLE_LIFE`] has passed.
fn mounts() -> Option<Arc<Vec<MountEntry>>> {
    static TABLE: Mutex<Option<(Instant, Arc<Vec<MountEntry>>)>> = Mutex::new(None);
    let mut table = TABLE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, mounts)) = table.as_ref().filter(|(read, _)| read.elapsed() < TABLE_LIFE) {
        return Some(Arc::clone(mounts));
    }
    let text = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    let mounts = Arc::new(parse_mount_table(&text));
    *table = Some((Instant::now(), Arc::clone(&mounts)));
    Some(mounts)
}

/// Folders the tests treat as `OpenVFS` mounts, which no test can mount.
static PRETENDED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Whether `path`, or where its links lead, is in a folder a test treats
/// as an `OpenVFS` mount.
fn is_pretended(path: &Path) -> bool {
    let pretended = PRETENDED.lock().unwrap_or_else(PoisonError::into_inner);
    if pretended.is_empty() {
        return false;
    }
    let real = std::fs::canonicalize(path).ok();
    pretended
        .iter()
        .any(|root| path.starts_with(root) || real.as_ref().is_some_and(|real| real.starts_with(root)))
}

/// The folder a test treats as an `OpenVFS` mount that holds the real
/// path `real`, the deepest of several.
fn pretended_root(real: &Path) -> Option<PathBuf> {
    let pretended = PRETENDED.lock().unwrap_or_else(PoisonError::into_inner);
    pretended
        .iter()
        .filter(|root| real.starts_with(root))
        .max_by_key(|root| root.as_os_str().len())
        .cloned()
}

/// A folder treated as an `OpenVFS` mount until this is dropped.
#[doc(hidden)]
#[derive(Debug)]
pub struct PretendedMount(PathBuf);

impl Drop for PretendedMount {
    fn drop(&mut self) {
        let mut pretended = PRETENDED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = pretended.iter().position(|root| *root == self.0) {
            pretended.remove(at);
        }
    }
}

/// Treats the folder `root` as an `OpenVFS` mount, for tests, which
/// cannot mount one: its items' states are read from their attributes
/// as on a real mount.
#[doc(hidden)]
pub fn pretend_openvfs_mount(root: &Path) -> PretendedMount {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    PRETENDED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(root.clone());
    PretendedMount(root)
}

/// The attribute [`DATA_ATTRIBUTE`] as `OpenVFS` writes it for an item of
/// `size` bytes in `state` with `pin`, for tests.
#[doc(hidden)]
pub fn encode_data_for_tests(state: u8, pin: u8, size: u32) -> Vec<u8> {
    let mut bytes = vec![0x85];
    let key = |bytes: &mut Vec<u8>, name: &str| {
        bytes.push(0xa0 | u8::try_from(name.len()).unwrap_or(0));
        bytes.extend_from_slice(name.as_bytes());
    };
    key(&mut bytes, "etag");
    key(&mut bytes, "\"5f3e1a\"");
    key(&mut bytes, "fileid");
    key(&mut bytes, "00000042ocabcdef");
    key(&mut bytes, "size");
    bytes.push(0xce);
    bytes.extend_from_slice(&size.to_be_bytes());
    key(&mut bytes, "state");
    bytes.push(state & 0x7f);
    key(&mut bytes, "pinstate");
    bytes.push(pin & 0x7f);
    bytes
}

/// Marks the file at `path` as `OpenVFS` marks an item in `state` with
/// `pin` ([`encode_data_for_tests`]), for tests.
///
/// # Errors
///
/// When its file system keeps no user attributes.
#[doc(hidden)]
pub fn mark_for_tests(path: &Path, state: u8, pin: u8) -> std::io::Result<()> {
    let size = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
    let data = encode_data_for_tests(state, pin, u32::try_from(size).unwrap_or(u32::MAX));
    xattr::set(path, DATA_ATTRIBUTE, &data)
}

/// Whether the file system of `folder` keeps user extended attributes,
/// which some temporary folders (tmpfs before Linux 6.6) do not: a test
/// that needs them says so and returns early where they are missing.
#[doc(hidden)]
pub fn keeps_user_attributes_for_tests(folder: &Path) -> bool {
    let probe = folder.join(".ox-attribute-probe");
    let kept = std::fs::write(&probe, b"").is_ok() && xattr::set(&probe, "user.ox-probe", b"1").is_ok();
    let _ = std::fs::remove_file(&probe);
    if !kept {
        eprintln!("skipped: {} keeps no user attributes", folder.display());
    }
    kept
}

/// Watches files for being opened, so a test proves that something read
/// nothing of them: only opening or reading a file is seen, never asking
/// for its attributes.
#[doc(hidden)]
#[derive(Debug)]
pub struct OpenWatch(rustix::fd::OwnedFd);

impl OpenWatch {
    /// Watches `paths`.
    ///
    /// # Panics
    ///
    /// When the kernel cannot watch them.
    pub fn new(paths: &[&Path]) -> Self {
        use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
        let watch =
            inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).expect("an inotify descriptor");
        for path in paths {
            inotify::add_watch(&watch, *path, WatchFlags::OPEN | WatchFlags::ACCESS).expect("a watch");
        }
        Self(watch)
    }

    /// Whether a watched file was opened or read since the watch began
    /// or since this was last asked.
    pub fn opened(&self) -> bool {
        let mut buffer = [0_u8; 4096];
        matches!(rustix::io::read(&self.0, &mut buffer[..]), Ok(read) if read > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The map `OpenVFS` writes reads as the item's state: its `state`
    /// says whether the contents are here and its `pinstate` what the user
    /// chose, in the order of `OpenVFS`'s own enumerations
    /// (`openvfconstants.h`).
    ///
    /// parity: DEV-016
    #[test]
    fn the_openvfs_attribute_reads_as_the_items_state() {
        let state = |state, pin| CloudState::decode(&encode_data_for_tests(state, pin, 1_048_576));
        assert_eq!(
            state(0, 0),
            CloudState {
                availability: Availability::Local,
                pin: Pin::Unspecified
            }
        );
        assert!(state(0, 2).is_local());
        assert_eq!(state(1, 1).availability, Availability::OnlineOnly);
        assert_eq!(state(1, 1).pin, Pin::OnlineOnly);
        assert_eq!(state(2, 3).availability, Availability::Downloading);
        assert_eq!(state(2, 3).pin, Pin::Inherited);
        assert_eq!(state(0, 4).pin, Pin::Excluded);
        assert_eq!(state(0, 2).pin, Pin::AlwaysLocal);
        assert_eq!(
            state(7, 9).availability,
            Availability::Unknown,
            "a state not known"
        );
        assert_eq!(state(7, 9).pin, Pin::Unknown);
        for state in [1, 2, 7] {
            assert!(!CloudState::decode(&encode_data_for_tests(state, 0, 1)).is_local());
        }
    }

    /// The attribute as the Nextcloud desktop client writes it on a real
    /// `OpenVFS` mount, byte for byte (its etag and file id replaced by
    /// fictional ones of the same lengths and encodings): keys in the
    /// order etag, fileid, pinstate, size, state; the etag a str8, the file
    /// id a fixstr, numbers as fixints and a uint16. A file that is here
    /// says size 0 though it is not empty, so `size` is never read.
    ///
    /// parity: DEV-016
    #[test]
    fn the_attribute_a_real_client_writes_reads_as_its_state() {
        let real = |size: &[u8], state: u8| {
            let mut bytes = vec![0x85, 0xa4];
            bytes.extend_from_slice(b"etag");
            bytes.extend_from_slice(&[0xd9, 0x20]);
            bytes.extend_from_slice(b"0123456789abcdef0123456789abcdef");
            bytes.push(0xa6);
            bytes.extend_from_slice(b"fileid");
            bytes.push(0xb4);
            bytes.extend_from_slice(b"00000042ocexample001");
            bytes.push(0xa8);
            bytes.extend_from_slice(b"pinstate");
            bytes.push(0x03);
            bytes.push(0xa4);
            bytes.extend_from_slice(b"size");
            bytes.extend_from_slice(size);
            bytes.push(0xa5);
            bytes.extend_from_slice(b"state");
            bytes.push(state);
            bytes
        };
        let hydrated = real(&[0x00], 0x00);
        let dehydrated = real(&[0xcd, 0x24, 0x51], 0x01);
        assert_eq!(hydrated.len(), 91, "the length of the real attribute");

        assert_eq!(
            CloudState::decode(&hydrated),
            CloudState {
                availability: Availability::Local,
                pin: Pin::Inherited
            }
        );
        assert_eq!(
            CloudState::decode(&dehydrated),
            CloudState {
                availability: Availability::OnlineOnly,
                pin: Pin::Inherited
            }
        );
        let map = msgpack::decode(&dehydrated).expect("a map");
        assert_eq!(map.get("size"), Some(&Value::Int(9297)));
    }

    /// Keys the app does not know are passed over, the state may be
    /// written by name, and a map without a state, a value of the wrong
    /// type, a value that is no map and malformed or cut bytes all count
    /// as not here.
    ///
    /// parity: DEV-016
    #[test]
    fn an_unknown_or_malformed_attribute_counts_as_online_only() {
        // {"extra": [1, 2], "state": 0, "pinstate": 2}
        let mut extra = vec![0x83, 0xa5];
        extra.extend_from_slice(b"extra");
        extra.extend_from_slice(&[0x92, 0x01, 0x02, 0xa5]);
        extra.extend_from_slice(b"state");
        extra.push(0x00);
        extra.push(0xa8);
        extra.extend_from_slice(b"pinstate");
        extra.push(0x02);
        assert!(CloudState::decode(&extra).is_local());
        // {"state": "dehydrated"}
        let mut named = vec![0x81, 0xa5];
        named.extend_from_slice(b"state");
        named.push(0xaa);
        named.extend_from_slice(b"dehydrated");
        assert_eq!(CloudState::decode(&named).availability, Availability::OnlineOnly);
        // {"state": true}
        let mut wrong_type = vec![0x81, 0xa5];
        wrong_type.extend_from_slice(b"state");
        wrong_type.push(0xc3);
        // {"size": 5}
        let mut no_state = vec![0x81, 0xa4];
        no_state.extend_from_slice(b"size");
        no_state.push(0x05);
        let whole = encode_data_for_tests(0, 0, 1);
        let cut = &whole[..whole.len() - 1];
        for bytes in [&wrong_type[..], &no_state, cut, &[0x00], &[], b"not msgpack"] {
            assert_eq!(CloudState::decode(bytes), CloudState::UNKNOWN, "{bytes:?}");
            assert!(!CloudState::decode(bytes).is_local());
        }
    }

    /// An `OpenVFS` mount is told by its type in the mount table, by the
    /// deepest mount point that holds the path, whoever mounted it; FUSE
    /// mounts of other types are not one.
    ///
    /// parity: DEV-016
    #[test]
    fn an_openvfs_mount_is_told_by_its_type() {
        let table = parse_mount_table(
            "\
22 1 8:1 / / rw - ext4 /dev/sda1 rw
61 22 0:61 / /home/demo/Nextcloud rw,nosuid,nodev - fuse.openvfs openvfs rw,user_id=1000,group_id=1000
62 22 0:62 / /home/demo/OpenCloud\\040Work rw,nosuid,nodev - fuse.openvfs openvfs rw,user_id=1000,group_id=1000
63 61 8:17 / /home/demo/Nextcloud/Inner rw - ext4 /dev/sdb1 rw
64 22 0:64 / /home/demo/Remote rw - fuse.sshfs demo@files.example: rw",
        );
        let on = |path: &str| is_openvfs_in(Path::new(path), &table);
        assert!(on("/home/demo/Nextcloud/Reports/Q3 summary.pdf"));
        assert!(on("/home/demo/Nextcloud"));
        assert!(on("/home/demo/OpenCloud Work/Plans/site.png"));
        assert!(!on("/home/demo/Nextcloud/Inner/kept.txt"), "a mount inside it");
        assert!(!on("/home/demo/Remote/notes.txt"));
        assert!(!on("/home/demo/Documents/notes.txt"));
        assert!(!on("/home/demo/Nextcloud-old/notes.txt"));
    }

    /// Where the mount table cannot be read, an item on a FUSE file
    /// system that carries `OpenVFS`'s attribute is taken to be on an
    /// `OpenVFS` mount, and one without it is not.
    ///
    /// parity: DEV-016
    #[test]
    fn without_the_mount_table_the_attribute_tells_an_openvfs_mount() {
        let path = Path::new("/home/demo/Cloud/Reports/plan.pdf");
        assert!(is_openvfs_by(path, None, || true));
        assert!(!is_openvfs_by(path, None, || false));
        let table = parse_mount_table("22 1 8:1 / / rw - ext4 /dev/sda1 rw");
        assert!(
            !is_openvfs_by(path, Some(&table), || true),
            "the table, when read, decides"
        );
    }

    /// A folder of this computer's own disk is no `OpenVFS` mount, and
    /// nothing in it is online only, whatever attribute it carries.
    ///
    /// parity: DEV-016
    #[test]
    fn a_local_folder_is_no_openvfs_mount() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let file = folder.path().join("Budget.ods");
        std::fs::write(&file, b"x").expect("the file is written");
        assert!(!is_on_openvfs(folder.path()));
        assert_eq!(state_of(&file), None);
        assert!(!is_online_only(&file));
        assert!(!is_online_only(&folder.path().join("missing.txt")));
    }

    /// On a mount, an item's attribute says whether it is online only,
    /// whichever client registered the mount (Nextcloud's, `OpenCloud`'s,
    /// or none recorded); one without the attribute counts as online
    /// only, and reading the state opens nothing.
    ///
    /// parity: DEV-016
    #[test]
    fn items_on_a_mount_are_online_only_by_their_attribute() {
        for owner in [Some("Nextcloud:3c6e0b8a"), Some("OpenCloud:9f1d2c44"), None] {
            let folder = tempfile::tempdir().expect("a temporary folder");
            if !crate::tags::keeps_user_attributes(folder.path()) {
                return;
            }
            if let Some(owner) = owner {
                // {"owner": <owner>, "version": 1}
                let mut registration = vec![0x82, 0xa5];
                registration.extend_from_slice(b"owner");
                registration.push(0xa0 | u8::try_from(owner.len()).expect("short"));
                registration.extend_from_slice(owner.as_bytes());
                registration.push(0xa7);
                registration.extend_from_slice(b"version");
                registration.push(0x01);
                xattr::set(folder.path(), "user.openvfs.registration", &registration).expect("registered");
            }
            let here = folder.path().join("Minutes.txt");
            let online = folder.path().join("Holiday.jpg");
            let bare = folder.path().join("Unmarked.dat");
            for file in [&here, &online, &bare] {
                std::fs::write(file, b"contents").expect("the file is written");
            }
            xattr::set(&here, DATA_ATTRIBUTE, &encode_data_for_tests(0, 0, 8)).expect("set");
            xattr::set(&online, DATA_ATTRIBUTE, &encode_data_for_tests(1, 1, 8)).expect("set");
            assert!(!is_online_only(&online), "{owner:?}: not a mount yet");
            let watch = OpenWatch::new(&[&here, &online, &bare]);
            let mount = pretend_openvfs_mount(folder.path());
            assert!(is_on_openvfs(folder.path()));
            assert!(!is_online_only(&here), "{owner:?}");
            assert!(is_online_only(&online), "{owner:?}");
            assert!(is_online_only(&bare), "{owner:?}");
            assert_eq!(state_of(&here).map(CloudState::is_local), Some(true));
            assert!(!watch.opened(), "{owner:?}: reading the state opens nothing");
            drop(mount);
            assert!(!is_online_only(&online));
        }
    }
}
