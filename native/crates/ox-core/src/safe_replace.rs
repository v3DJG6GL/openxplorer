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
//! - The folder is written to the disk after the replacement
//!   ([`sync_folder`]).
//!
//! Each caller keeps its own errors through [`ReplaceError`].

use std::fs::{File, OpenOptions};
use std::io;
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

    /// Gives the finished staging file the permissions `mode` and writes
    /// it to the disk.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::open_own`], of setting the permissions (a
    /// location that cannot set them refuses the replacement) and of
    /// writing to the disk.
    pub fn finish<E: ReplaceError>(&self, mode: u32) -> Result<(), E> {
        use std::os::unix::fs::PermissionsExt;
        let file = self.open_own::<E>()?;
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        Ok(())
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
mod tests {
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

    /// A default access control list that lets user 65534 read and write
    /// what is created in a folder.
    fn default_list() -> Vec<u8> {
        let mut list = 2_u32.to_le_bytes().to_vec();
        for (tag, permissions, id) in [
            (0x01_u16, 6_u16, u32::MAX),
            (0x02, 6, 65534),
            (0x04, 6, u32::MAX),
            (0x10, 6, u32::MAX),
            (0x20, 6, u32::MAX),
        ] {
            list.extend_from_slice(&tag.to_le_bytes());
            list.extend_from_slice(&permissions.to_le_bytes());
            list.extend_from_slice(&id.to_le_bytes());
        }
        list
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
            &default_list(),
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
}
