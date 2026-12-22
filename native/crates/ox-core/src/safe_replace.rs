// SPDX-License-Identifier: AGPL-3.0-only
//! Replacing a file on this PC with a new version without losing it or
//! another program's change: editing an archive in place (ARC-030) and
//! Rotate (HOME-032).
//!
//! - The new version is written beside the file under a hidden, random,
//!   private (0600) name, `.openxplorer-edit-<32 hex digits>.part`
//!   ([`Staging`]), so a failure, a cancellation or a crash leaves the
//!   file as it was, and what a killed run leaves behind no one else can
//!   read.
//! - The file is replaced only while it is still the file that was read
//!   ([`Fingerprint`]: device, inode, size, and the modification and
//!   change times to the nanosecond). It is checked just before the
//!   replacement, and the replacement exchanges the two names and checks
//!   what it took out, putting it back when another program changed it,
//!   so a change made meanwhile is never lost ([`publish`]).
//! - The new version keeps what the file had besides its bytes
//!   ([`Staging::finish`]): its group (and, for root, its owner), its
//!   extended attributes (the app's tags, where it was downloaded from),
//!   its access control list and its permissions, never giving more
//!   people access than the file did. A folder's default list does not
//!   apply to it.
//! - The folder is written to the disk after the replacement
//!   ([`sync_folder`]).
//!
//! Each caller keeps its own errors through [`ReplaceError`].

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rustix::fs::{access, renameat_with, Access, OFlags, RenameFlags, CWD};

use crate::location::file_uri;
use crate::private_storage::KernelOpenFlags;
use crate::random::{random_hex, NAME_BYTES};

/// Staging files are `.openxplorer-edit-<32 hex digits>.part`.
pub(crate) const STAGING_PREFIX: &str = ".openxplorer-edit-";
pub(crate) const STAGING_SUFFIX: &str = ".part";

/// The errors of a caller that replaces files: its own error for a file
/// that changed meanwhile, and for a staging file left behind.
pub trait ReplaceError: From<io::Error> + From<glib::Error> {
    /// The file changed while the new version was made.
    fn changed() -> Self;
    /// `cause` stopped the replacement, and the staging file at
    /// `staging_uri` could not be removed, for `cleanup`.
    fn left_behind(cause: Self, staging_uri: String, cleanup: io::Error) -> Self;
}

/// What identifies a file and its contents: it is replaced only while
/// all of it stays the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    /// Changed by any write, also one that sets the modification time
    /// back, and by a rename.
    changed: (i64, i64),
    /// Not compared: the permissions the new version gets.
    pub mode: u32,
    /// Not compared: the file's owner and group.
    pub owner: (u32, u32),
}

impl Fingerprint {
    /// The fingerprint of the file `metadata` describes.
    pub fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            size: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
            mode: metadata.mode() & 0o7777,
            owner: (metadata.uid(), metadata.gid()),
        }
    }

    /// The fingerprint of the regular file at `path`, never following a
    /// link; `None` for anything else, which is not replaced.
    ///
    /// # Errors
    ///
    /// The error of reading the item's metadata.
    pub fn at(path: &Path) -> io::Result<Option<Self>> {
        let metadata = std::fs::symlink_metadata(path)?;
        Ok(metadata.file_type().is_file().then(|| Self::of(&metadata)))
    }

    /// The file's size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// True when `other` is the same file with the same contents.
    pub fn is_same(&self, other: &Self) -> bool {
        self.is_same_but_renamed(other) && self.changed == other.changed
    }

    /// [`Self::is_same`] for a file that was renamed since, which changes
    /// its change time.
    fn is_same_but_renamed(&self, other: &Self) -> bool {
        (self.device, self.inode, self.size, self.modified)
            == (other.device, other.inode, other.size, other.modified)
    }
}

/// Which of a file and its folder the user may not write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unwritable {
    /// The file, with the system's reason.
    File(rustix::io::Errno),
    /// Its folder, where the new version is written and renamed.
    Folder(rustix::io::Errno),
}

/// Whether the user may write the file at `path` and its folder, which
/// replacing it needs. Asked of the system: nothing is opened to write,
/// which a share or a phone might take as a change.
///
/// # Errors
///
/// What the user may not write, and why.
pub fn may_replace(path: &Path) -> Result<(), Unwritable> {
    access(path, Access::WRITE_OK).map_err(Unwritable::File)?;
    let folder = path.parent().unwrap_or(Path::new("/"));
    access(folder, Access::WRITE_OK).map_err(Unwritable::Folder)
}

/// The staging file a new version is written into.
pub struct Staging {
    path: PathBuf,
    /// The device and inode of the file this run created.
    identity: (u64, u64),
}

impl Staging {
    /// Creates a new private staging file in `folder`, never over an
    /// existing item.
    ///
    /// # Errors
    ///
    /// The errors of reserving a random name and creating the file, and
    /// [`ReplaceError::changed`] when the new file cannot be identified.
    pub fn create<E: ReplaceError>(
        folder: &Path,
        cancellable: Option<&gio::Cancellable>,
    ) -> Result<(Self, gio::FileOutputStream), E> {
        use gio::prelude::*;
        let digits = random_hex(NAME_BYTES).map_err(|error| {
            io::Error::other(crate::i18n::format_message(
                "Could not reserve a private staging name. {error}",
                &[("error", &error.to_string())],
            ))
        })?;
        let path = folder.join(format!("{STAGING_PREFIX}{digits}{STAGING_SUFFIX}"));
        let output = gio::File::for_path(&path).create(gio::FileCreateFlags::PRIVATE, cancellable)?;
        // Without its identity the file could not be told apart from
        // another later, so the run stops before writing anything.
        let Some(identity) = identity_at(&path) else {
            drop(output);
            let _ = std::fs::remove_file(&path);
            return Err(E::changed());
        };
        Ok((Self { path, identity }, output))
    }

    /// The staging file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The staging file, opened to read without following a link, while
    /// it is still the file this run created.
    ///
    /// # Errors
    ///
    /// The error of opening it, or [`ReplaceError::changed`].
    pub fn open_own<E: ReplaceError>(&self) -> Result<File, E> {
        let file = OpenOptions::new()
            .read(true)
            .kernel_flags(OFlags::NOFOLLOW | OFlags::NONBLOCK)
            .open(&self.path)?;
        let metadata = file.metadata()?;
        if (metadata.dev(), metadata.ino()) != self.identity {
            return Err(E::changed());
        }
        Ok(file)
    }

    /// Gives the finished staging file what the file at `path`, which
    /// `original` describes, has besides its bytes, and writes it to the
    /// disk: its group (and, for root, its owner), its extended attributes
    /// and access control list, then its permissions. When the group cannot
    /// be given and had access, `without_group` says whether to stop there
    /// or to go on with no rights for the new file's group: none in its
    /// permissions, or, with a list, none in the list's entry for the group,
    /// the named entries and mask kept. The new file never gives anyone
    /// more access than the original did. Returns what could not be kept.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::open_own`], of giving the group, of copying
    /// the access control list, of setting the permissions (a location
    /// that cannot set them refuses the replacement) and of writing to the
    /// disk.
    pub fn finish<E: ReplaceError>(
        &self,
        path: &Path,
        original: &Fingerprint,
        without_group: WithoutGroup,
    ) -> Result<Kept, E> {
        use std::os::unix::fs::PermissionsExt;
        let file = self.open_own::<E>()?;
        let group = keep_owner(&file, original)?;
        if !group && without_group == WithoutGroup::Stop {
            return Ok(Kept {
                group,
                attributes: Ok(()),
            });
        }
        // Before the permissions, so the new file is never open to more
        // people than the original: the folder's default list goes, and the
        // original's own list gives the same group bits as its permissions.
        let copied = copy_attributes(path, &file, group)?;
        // With a list, the group bits are its mask, which the named
        // entries keep; the list itself took the group's rights away.
        let mode = if group || copied.has_list {
            original.mode
        } else {
            original.mode & !0o070
        };
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        Ok(Kept {
            group,
            attributes: copied.unkept,
        })
    }

    /// Removes the staging file after `cause` stopped the run, and returns
    /// the error to report: `cause`, or [`ReplaceError::left_behind`] when
    /// it could not be removed.
    pub fn discard<E: ReplaceError>(&self, cause: E) -> E {
        match std::fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return cause,
            Ok(metadata) if (metadata.dev(), metadata.ino()) != self.identity => return cause,
            _ => {}
        }
        match std::fs::remove_file(&self.path) {
            Ok(()) => cause,
            Err(error) if error.kind() == io::ErrorKind::NotFound => cause,
            Err(error) => E::left_behind(cause, file_uri(&self.path), error),
        }
    }
}

/// What [`Staging::finish`] does when the original's group cannot be
/// given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithoutGroup {
    /// Gives the new file nothing more, for a caller that then refuses.
    Stop,
    /// Goes on, the new file's group getting no access.
    TakeAway,
}

/// What [`Staging::finish`] kept of the original besides its bytes.
#[derive(Debug)]
pub struct Kept {
    /// False when the original's group, which had access to it, could not
    /// be given: the user is not in it. The new file is then the user's
    /// group's, with no access for its group, or, with
    /// [`WithoutGroup::Stop`], given nothing else.
    pub group: bool,
    /// The error of the first extended attribute that could not be copied,
    /// such as the app's tags; the others are copied.
    pub attributes: io::Result<()>,
}

/// Gives the new `file` the group of the original `original` describes
/// (and, for root, its owner), so a group that shares it keeps its
/// access. Returns false when the group could not be given and had access
/// to the original; a group with no access is not missed.
fn keep_owner(file: &File, original: &Fingerprint) -> io::Result<bool> {
    use rustix::fs::{fchown, Gid, Uid};
    let (owner, group) = original.owner;
    let new = file.metadata()?;
    // A file system that gives every file the same owner, such as a USB
    // stick's, has nothing to change.
    if (new.uid(), new.gid()) == (owner, group) {
        return Ok(true);
    }
    let owner = rustix::process::geteuid().is_root().then(|| Uid::from_raw(owner));
    group_given(fchown(file, owner, Some(Gid::from_raw(group))), original.mode)
}

/// What giving a group to the new version of a file with the permissions
/// `mode` came to: false when it could not be given and had access.
fn group_given(given: rustix::io::Result<()>, mode: u32) -> io::Result<bool> {
    use rustix::io::Errno;
    match given {
        Ok(()) => Ok(true),
        Err(Errno::PERM | Errno::ACCESS | Errno::NOTSUP | Errno::NOSYS) => Ok(mode & 0o070 == 0),
        Err(error) => Err(error.into()),
    }
}

/// The extended attribute that holds a file's access control list.
const ACCESS_ACL: &str = "system.posix_acl_access";

/// Copies the extended attributes of the file at `from`, never following
/// a link, onto `to`: the user's (such as the app's tags, where a file
/// was downloaded from and Samba's DOS attributes) and the system's access
/// control list. A label the system gives every file itself, such as
/// `security.selinux`, is left to it, and so is a cloud client's record of
/// the old contents. The new file's own list, taken from its folder's default list,
/// goes when `from` has none. Without `owning_group`, the new file is not
/// in the original's group, and the list gives its group no rights; its
/// named entries and mask stay. Returns whether the new file has a list,
/// and the first error of an attribute that could not be set; the others
/// are still copied.
///
/// # Errors
///
/// The errors of reading `from`'s attributes, and of setting or removing
/// the access control list: without the original's list, the new file
/// could give more people access than the original did.
fn copy_attributes(from: &Path, to: &File, owning_group: bool) -> io::Result<Copied> {
    use rustix::fs::{fsetxattr, lgetxattr, lgetxattr_query, llistxattr, llistxattr_query, XattrFlags};
    use rustix::io::Errno;
    let size = match llistxattr_query(from) {
        Ok(size) => size,
        // A file system without extended attributes has none to keep.
        Err(Errno::NOTSUP | Errno::NOSYS) => {
            return Ok(Copied {
                has_list: false,
                unkept: Ok(()),
            })
        }
        Err(error) => return Err(error.into()),
    };
    let mut names = vec![0_u8; size];
    let listed = llistxattr(from, &mut names[..])?;
    let names: Vec<&[u8]> = names[..listed]
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .collect();
    let has_list = names.contains(&ACCESS_ACL.as_bytes());
    if !has_list {
        match rustix::fs::fremovexattr(to, ACCESS_ACL) {
            Ok(()) | Err(Errno::NODATA | Errno::NOTSUP) => {}
            Err(error) => return Err(error.into()),
        }
    }
    let mut unkept = Ok(());
    for name in names.into_iter().filter(|name| !is_cloud_state(name)) {
        let name = OsStr::from_bytes(name);
        let value = match lgetxattr_query(from, name) {
            Ok(length) => {
                let mut value = vec![0_u8; length];
                let read = lgetxattr(from, name, &mut value[..])?;
                value.truncate(read);
                value
            }
            // Removed since it was listed.
            Err(Errno::NODATA) => continue,
            Err(error) => return Err(error.into()),
        };
        let value = if name == ACCESS_ACL && !owning_group {
            without_owning_group(&value)
        } else {
            value
        };
        match fsetxattr(to, name, &value, XattrFlags::empty()) {
            Ok(()) => {}
            Err(_) if is_systems_label(name.as_bytes()) => {}
            Err(error) if name == ACCESS_ACL => return Err(error.into()),
            Err(error) => {
                if unkept.is_ok() {
                    unkept = Err(error.into());
                }
            }
        }
    }
    Ok(Copied { has_list, unkept })
}

/// What [`copy_attributes`] did.
struct Copied {
    /// Whether the new file has the original's access control list.
    has_list: bool,
    /// The first error of an attribute that could not be set.
    unkept: io::Result<()>,
}

/// The tag of an access control list's entry for the file's group.
const ACL_GROUP_OBJ: u16 = 0x04;

/// The access control list `list`, as `system.posix_acl_access` holds it
/// (a 4-byte version, then entries of a 2-byte tag, 2-byte rights and
/// 4-byte id, little-endian), with no rights for the file's group; named
/// entries and the mask as they were.
fn without_owning_group(list: &[u8]) -> Vec<u8> {
    let mut list = list.to_vec();
    for entry in list.get_mut(4..).unwrap_or_default().as_chunks_mut::<8>().0 {
        if entry[..2] == ACL_GROUP_OBJ.to_le_bytes() {
            entry[2..4].fill(0);
        }
    }
    list
}

/// Whether the extended attribute `name` is a cloud client's record of a
/// file's contents, such as `OpenVFS`'s `user.openvfs.data` (its version,
/// size and state, and the user's choice to keep it on this device): on
/// the new contents it would be false, and the client might take them for
/// the old ones.
fn is_cloud_state(name: &[u8]) -> bool {
    name.starts_with(b"user.openvfs.")
}

/// Whether the extended attribute `name` is a label the system gives
/// files itself, which a user cannot set.
fn is_systems_label(name: &[u8]) -> bool {
    name.starts_with(b"security.") || name.starts_with(b"trusted.")
}

/// Replaces the file at `path` with the finished staging file, only while
/// it is still the file `original` describes. Returns where the previous
/// version remains when it could not be removed.
///
/// # Errors
///
/// [`ReplaceError::changed`] when another program changed the file (its
/// change is kept), the error of renaming, or
/// [`ReplaceError::left_behind`] when the staging file stays.
pub fn publish<E: ReplaceError>(
    staging: &Staging,
    path: &Path,
    original: &Fingerprint,
) -> Result<Option<String>, E> {
    let is_original_now = || {
        Fingerprint::at(path)
            .ok()
            .flatten()
            .is_some_and(|now| now.is_same(original))
    };
    let is_ours = || identity_at(&staging.path) == Some(staging.identity);
    if !is_original_now() || !is_ours() {
        return Err(staging.discard(E::changed()));
    }
    match renameat_with(CWD, &staging.path, CWD, path, RenameFlags::EXCHANGE) {
        Ok(()) => {
            // The staging name now holds what was under the file's name,
            // its change time moved by the exchange.
            let previous = Fingerprint::at(&staging.path).ok().flatten();
            let is_previous_original =
                previous.is_some_and(|previous| previous.is_same_but_renamed(original));
            let is_new_version = identity_at(path) == Some(staging.identity);
            if !is_previous_original || !is_new_version {
                // Another program's change goes back under its name.
                if let Err(error) = renameat_with(CWD, &staging.path, CWD, path, RenameFlags::EXCHANGE) {
                    return Err(E::left_behind(
                        E::changed(),
                        file_uri(&staging.path),
                        io::Error::from(error),
                    ));
                }
                return Err(staging.discard(E::changed()));
            }
            match std::fs::remove_file(&staging.path) {
                Ok(()) => Ok(None),
                Err(_) => Ok(Some(file_uri(&staging.path))),
            }
        }
        // A file system that cannot exchange names: the file was checked
        // just before.
        Err(error) if is_unsupported(error) => {
            std::fs::rename(&staging.path, path).map_err(|error| staging.discard(E::from(error)))?;
            Ok(None)
        }
        Err(error) => Err(staging.discard(io::Error::from(error).into())),
    }
}

/// The device and inode of the item at `path`, never following a link.
fn identity_at(path: &Path) -> Option<(u64, u64)> {
    std::fs::symlink_metadata(path)
        .ok()
        .map(|metadata| (metadata.dev(), metadata.ino()))
}

/// Whether a rename failed only because the file system cannot exchange.
fn is_unsupported(error: rustix::io::Errno) -> bool {
    use rustix::io::Errno;
    error == Errno::INVAL || error == Errno::NOSYS || error == Errno::OPNOTSUPP
}

/// Writes the folder's new entries to the disk, as far as it can.
pub fn sync_folder(folder: &Path) {
    if let Ok(folder) = File::open(folder) {
        // The file is already replaced; a folder that cannot be synced
        // is written out by the system later.
        let _ = folder.sync_all();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// The errors of a caller, for the tests.
    #[derive(Debug)]
    enum Failure {
        Io,
        Changed,
        LeftBehind,
    }

    impl From<io::Error> for Failure {
        fn from(_: io::Error) -> Self {
            Failure::Io
        }
    }

    impl From<glib::Error> for Failure {
        fn from(_: glib::Error) -> Self {
            Failure::Io
        }
    }

    impl ReplaceError for Failure {
        fn changed() -> Self {
            Failure::Changed
        }

        fn left_behind(_: Self, _: String, _: io::Error) -> Self {
            Failure::LeftBehind
        }
    }

    /// An access control list, as `system.posix_acl_access` or
    /// `system.posix_acl_default` hold it, that lets user 65534 read and
    /// write, the group `group_permissions` (4 read, 6 read and write) and
    /// others read.
    pub(crate) fn access_list(group_permissions: u16) -> Vec<u8> {
        list_of(&[
            (0x01, 6, u32::MAX),
            (0x02, 6, 65534),
            (0x04, group_permissions, u32::MAX),
            (0x10, 6, u32::MAX),
            (0x20, 4, u32::MAX),
        ])
    }

    /// The bytes of an access control list of `entries` (tag, rights, id).
    fn list_of(entries: &[(u16, u16, u32)]) -> Vec<u8> {
        let mut list = 2_u32.to_le_bytes().to_vec();
        for (tag, permissions, id) in entries {
            list.extend_from_slice(&tag.to_le_bytes());
            list.extend_from_slice(&permissions.to_le_bytes());
            list.extend_from_slice(&id.to_le_bytes());
        }
        list
    }

    /// The extended attribute `name` of the item at `path`, if it has it.
    pub(crate) fn attribute(path: &Path, name: &str) -> Option<Vec<u8>> {
        let length = rustix::fs::lgetxattr_query(path, name).ok()?;
        let mut value = vec![0_u8; length];
        let read = rustix::fs::lgetxattr(path, name, &mut value[..]).ok()?;
        value.truncate(read);
        Some(value)
    }

    /// One of the user's groups other than their own, if they are in one.
    pub(crate) fn another_group() -> Option<u32> {
        let own = rustix::process::getegid();
        rustix::process::getgroups()
            .unwrap_or_default()
            .into_iter()
            .find(|group| *group != own)
            .map(rustix::process::Gid::as_raw)
    }

    /// A group that could not be given is missed only when it had access;
    /// other failures stop the replacement.
    ///
    /// parity: ARC-030
    #[test]
    fn a_group_that_cannot_be_given_is_missed_when_it_had_access() {
        use rustix::io::Errno;
        assert!(group_given(Ok(()), 0o660).expect("given"));
        assert!(group_given(Err(Errno::PERM), 0o600).expect("not needed"));
        assert!(!group_given(Err(Errno::PERM), 0o640).expect("missed"));
        assert!(!group_given(Err(Errno::NOTSUP), 0o660).expect("missed"));
        assert!(group_given(Err(Errno::IO), 0o600).is_err());
    }

    /// The staging file is the user's alone while it is written, also in
    /// a folder whose default list would share it, so what a killed run
    /// leaves behind no one else can read.
    ///
    /// parity: ARC-030
    #[test]
    fn a_staging_file_is_private_while_written() {
        use rustix::fs::{setxattr, XattrFlags};
        let folder = tempfile::tempdir().expect("a folder");
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o777)).expect("open");
        let shared = setxattr(
            folder.path(),
            "system.posix_acl_default",
            &access_list(6),
            XattrFlags::empty(),
        )
        .is_ok();
        let (staging, output) = Staging::create::<Failure>(folder.path(), None).expect("created");
        let name = staging
            .path()
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        assert!(
            name.starts_with(STAGING_PREFIX) && name.ends_with(STAGING_SUFFIX),
            "{name}"
        );
        let mode = fs::metadata(staging.path()).expect("metadata").mode() & 0o7777;
        assert_eq!(mode, 0o600, "a default list applied: {shared}");
        drop(output);
        assert!(matches!(staging.discard(Failure::Io), Failure::Io));
        assert_eq!(fs::read_dir(folder.path()).expect("listed").count(), 0);
    }

    /// A file written in place since it was read, even with its time set
    /// back, is not replaced, and the staging file goes.
    ///
    /// parity: ARC-030
    #[test]
    fn a_file_saved_with_its_time_set_back_is_not_replaced() {
        use std::os::unix::fs::FileExt;
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("notes.zip");
        fs::write(&path, b"the first version").expect("a file");
        let read = Fingerprint::at(&path).expect("read").expect("a file");
        let modified = fs::metadata(&path).expect("metadata").modified().expect("a time");
        let file = fs::File::options().write(true).open(&path).expect("opened");
        file.write_all_at(b"T", 0).expect("saved");
        file.set_modified(modified).expect("the same time");
        drop(file);
        let (staging, output) = Staging::create::<Failure>(folder.path(), None).expect("created");
        drop(output);
        let refused = publish::<Failure>(&staging, &path, &read);
        assert!(matches!(refused, Err(Failure::Changed)), "{refused:?}");
        assert_eq!(fs::read(&path).expect("the file"), b"The first version");
        assert_eq!(fs::read_dir(folder.path()).expect("listed").count(), 1);
    }

    /// The list of a file whose group cannot be given gives its group no
    /// rights; its owner, named entries, mask and others stay.
    ///
    /// parity: ARC-030
    #[test]
    fn a_list_without_its_group_keeps_its_named_entries() {
        // user::rw-, user:7:rw-, group::rw-, mask::rw-, other::---
        let entries = |group| {
            [
                (0x01, 6, u32::MAX),
                (0x02, 6, 7),
                (0x04, group, u32::MAX),
                (0x10, 6, u32::MAX),
                (0x20, 0, u32::MAX),
            ]
        };
        assert_eq!(without_owning_group(&list_of(&entries(6))), list_of(&entries(0)));
        assert_eq!(without_owning_group(&[2, 0, 0]), [2, 0, 0]);
    }

    /// A file of a group the user is not in (as the reviewer's 1:6, 0660,
    /// user:7:rw, with the user as owner, which needs no root) is replaced
    /// by one whose group gets no rights, its named user keeping theirs;
    /// without a list, the group's bits go. With [`WithoutGroup::Stop`]
    /// nothing is given.
    ///
    /// parity: ARC-030
    #[test]
    fn a_group_that_cannot_be_given_gets_no_rights() {
        use rustix::fs::{setxattr, XattrFlags};
        let own = rustix::process::getegid().as_raw();
        let groups: Vec<u32> = rustix::process::getgroups()
            .unwrap_or_default()
            .into_iter()
            .map(rustix::process::Gid::as_raw)
            .collect();
        let Some(foreign) = (6..60000).find(|gid| *gid != own && !groups.contains(gid)) else {
            return;
        };
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("ledger.zip");
        fs::write(&path, b"the original").expect("a file");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o660)).expect("shared");
        if setxattr(&path, "user.xdg.tags", b"Accounts", XattrFlags::empty()).is_err() {
            return;
        }
        let list = list_of(&[
            (0x01, 6, u32::MAX),
            (0x02, 6, 7),
            (0x04, 6, u32::MAX),
            (0x10, 6, u32::MAX),
            (0x20, 0, u32::MAX),
        ]);
        let has_lists = setxattr(&path, ACCESS_ACL, &list, XattrFlags::empty()).is_ok();
        let mut original = Fingerprint::at(&path).expect("read").expect("a file");
        original.owner.1 = foreign;

        let (staging, output) = Staging::create::<Failure>(folder.path(), None).expect("created");
        drop(output);
        let kept = staging
            .finish::<Failure>(&path, &original, WithoutGroup::TakeAway)
            .expect("finished");
        assert!(!kept.group);
        let new = fs::metadata(staging.path()).expect("metadata");
        assert_eq!(new.gid(), own);
        assert_eq!(
            attribute(staging.path(), "user.xdg.tags").as_deref(),
            Some(&b"Accounts"[..])
        );
        if has_lists {
            // The mask stays read and write for user 7; the group has none.
            assert_eq!(new.mode() & 0o777, 0o660);
            assert_eq!(
                attribute(staging.path(), ACCESS_ACL),
                Some(without_owning_group(&list))
            );
        }
        let _ = staging.discard(Failure::Io);

        rustix::fs::removexattr(&path, ACCESS_ACL).ok();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("plain");
        let mut original = Fingerprint::at(&path).expect("read").expect("a file");
        original.owner.1 = foreign;
        let (staging, output) = Staging::create::<Failure>(folder.path(), None).expect("created");
        drop(output);
        staging
            .finish::<Failure>(&path, &original, WithoutGroup::TakeAway)
            .expect("finished");
        assert_eq!(
            fs::metadata(staging.path()).expect("metadata").mode() & 0o777,
            0o600
        );
        let _ = staging.discard(Failure::Io);

        let (staging, output) = Staging::create::<Failure>(folder.path(), None).expect("created");
        drop(output);
        let kept = staging
            .finish::<Failure>(&path, &original, WithoutGroup::Stop)
            .expect("stopped");
        assert!(!kept.group);
        assert_eq!(
            attribute(staging.path(), "user.xdg.tags"),
            None,
            "nothing is given"
        );
        assert_eq!(
            fs::metadata(staging.path()).expect("metadata").mode() & 0o777,
            0o600
        );
        let _ = staging.discard(Failure::Io);
    }
}
