// SPDX-License-Identifier: AGPL-3.0-only
//! Rotate left and Rotate right (HOME-032), as Windows 11 File Explorer
//! offers them for photos: a quarter turn of the file itself.
//!
//! A JPEG is turned without touching its pixels: only its EXIF
//! orientation changes, which every viewer (and the app's own previews)
//! applies, so nothing is lost. The orientation is changed in place when
//! the JPEG has one; else IFD0 is copied, with an orientation added, to
//! the end of the EXIF block and the header pointed at the copy, so no
//! value moves and every offset in the block stays right; a JPEG without
//! EXIF gets a small EXIF block that holds only the orientation. A PNG
//! has no orientation viewers agree on, so its pixels are turned, which is
//! lossless too: the `png` crate reads them and writes them turned at
//! the depth they are stored with (1 to 16 bits a channel, a palette
//! kept, interlaced or not), and the other chunks (colour profile,
//! gamma, transparency, text, time, EXIF) and any bytes after the end are
//! kept as they are; a resolution that differs across and down swaps its
//! two values. A chunk that no longer fits turned pixels, such as a scale,
//! an offset or Apple's `iDOT`, is left out. An animated PNG, whose frames
//! would have to turn too, and one whose pixel data is split, are
//! refused. Other types are not turned.
//!
//! Nothing of the picture is lost on the way:
//!
//! - A link is followed: the picture it points to is turned, and the link
//!   stays a link. Another hard link to the picture keeps the old picture,
//!   as the new one is a new file.
//! - A picture or folder the user may not write, a picture another user
//!   owns and one larger than 512 MB are refused before anything is
//!   written, with the app's words, and one kept online only is not
//!   read, which would download it.
//! - The picture is replaced as an edited archive is
//!   ([`ox_core::safe_replace`]): the turned picture is written beside it
//!   under a private, random name, given its group, extended attributes
//!   (the app's tags, where it was downloaded from), access control list
//!   and permissions, and put in its place only while the picture is still
//!   the file that was read, so another program's save is kept and the
//!   turn refused.

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use ox_core::safe_replace::{
    may_replace, publish, sync_folder, Fingerprint, ReplaceError, Staging, Unwritable,
};

/// Why a photo was not turned.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RotateError {
    /// The system's error, in the app's words.
    #[error("{}", ox_core::system_error::describe_io(.0))]
    Io(#[from] std::io::Error),
    /// Not a JPEG or PNG, or damaged.
    #[error("{}", ox_core::i18n::gettext("This picture can't be rotated."))]
    Unsupported,
    /// The user may not change the file.
    #[error("{}", ox_core::i18n::gettext("This picture is read-only."))]
    ReadOnly,
    /// The user may not add or rename files in its folder.
    #[error("{}", ox_core::i18n::gettext("This folder is read-only."))]
    FolderReadOnly,
    /// Another program saved the picture while it was turned.
    #[error(
        "{}",
        ox_core::i18n::gettext("Another program changed this picture while it was being rotated.")
    )]
    Changed,
    /// Kept online only by a cloud client: reading it would download it.
    #[error(
        "{}",
        ox_core::i18n::gettext("This picture is online only. Download it first.")
    )]
    OnlineOnly,
    /// An animated PNG, whose frames are not turned.
    #[error("{}", ox_core::i18n::gettext("Animated pictures can't be rotated."))]
    Animated,
    /// Another user's picture, which a turned copy would take over.
    #[error("{}", ox_core::i18n::gettext("This picture belongs to another user."))]
    OtherOwner,
    /// A picture shared with a group the user is not in, which the turned
    /// picture could not keep.
    #[error(
        "{}",
        ox_core::i18n::gettext("This picture belongs to a group you're not in.")
    )]
    OtherGroup,
    /// More than [`MAX_PICTURE_BYTES`], which is not read into memory.
    #[error("{}", ox_core::i18n::gettext("This picture is too large to rotate."))]
    TooLarge,
    /// A GIO error, in the app's words.
    #[error("{0}")]
    Gio(String),
    /// The turn stopped for `cause`, and the turned copy could not be
    /// removed.
    #[error(
        "{}",
        ox_core::i18n::format_message(
            "{cause} The unfinished copy remains at {file}.",
            &[("cause", &cause.to_string()), ("file", file)]
        )
    )]
    LeftBehind { cause: Box<RotateError>, file: String },
}

impl From<gtk::glib::Error> for RotateError {
    fn from(error: gtk::glib::Error) -> Self {
        RotateError::Gio(ox_core::system_error::describe(&error))
    }
}

/// Rotate's errors for [`ox_core::safe_replace`].
impl ReplaceError for RotateError {
    fn changed() -> Self {
        RotateError::Changed
    }

    fn left_behind(cause: Self, staging_uri: String, _cleanup: std::io::Error) -> Self {
        RotateError::LeftBehind {
            cause: Box::new(cause),
            file: staging_uri,
        }
    }
}

/// The largest picture Rotate reads into memory.
const MAX_PICTURE_BYTES: u64 = 512 * 1024 * 1024;

/// The most bytes a PNG's pixels may take to be turned in memory.
const PNG_BYTE_LIMIT: usize = 400_000_000;

/// The kinds of picture Rotate turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rotatable {
    Jpeg,
    Png,
}

impl Rotatable {
    /// The kind for a content type, if Rotate turns it.
    pub(crate) fn of_type(content_type: &str) -> Option<Self> {
        match content_type {
            "image/jpeg" | "image/pjpeg" => Some(Rotatable::Jpeg),
            "image/png" => Some(Rotatable::Png),
            _ => None,
        }
    }

    fn of_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(&[0xff, 0xd8]) {
            Some(Rotatable::Jpeg)
        } else if bytes.starts_with(PNG_SIGNATURE) {
            Some(Rotatable::Png)
        } else {
            None
        }
    }
}

/// Turns the photo at `path` a quarter turn clockwise, or anticlockwise
/// with `clockwise` false. Blocks: run it off the main thread.
pub(crate) fn rotate_file(path: &Path, clockwise: bool) -> Result<(), RotateError> {
    // One turn at a time: two quick presses each read the file the other
    // writes.
    static TURNING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turning = TURNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // A link's picture is turned where it is, and the link stays.
    let path = &fs::canonicalize(path)?;
    if crate::online_only::is_online_only_path(path) {
        return Err(RotateError::OnlineOnly);
    }
    refuse_unwritable(path)?;
    let read = Fingerprint::at(path)?.ok_or(RotateError::Unsupported)?;
    refuse_other_owner(read.owner.0, rustix::process::geteuid())?;
    if read.size() > MAX_PICTURE_BYTES {
        return Err(RotateError::TooLarge);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_PICTURE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    // Grown since: the turn is refused anyway, as the picture changed.
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_PICTURE_BYTES {
        return Err(RotateError::TooLarge);
    }
    let turned = match Rotatable::of_bytes(&bytes).ok_or(RotateError::Unsupported)? {
        Rotatable::Jpeg => {
            let quarters = if clockwise { 1 } else { 3 };
            turn_jpeg(&bytes, quarters).ok_or(RotateError::Unsupported)?
        }
        Rotatable::Png => turn_png(&bytes, clockwise)?,
    };
    replace_file(path, &turned, &read)
}

/// Refuses the file at `path` when the user may not write to it, or to
/// its folder, where the turned file is written and renamed.
fn refuse_unwritable(path: &Path) -> Result<(), RotateError> {
    use rustix::io::Errno;
    let read_only = |error: Errno| matches!(error, Errno::ACCESS | Errno::PERM | Errno::ROFS);
    match may_replace(path) {
        Ok(()) => Ok(()),
        Err(Unwritable::File(error)) if read_only(error) => Err(RotateError::ReadOnly),
        Err(Unwritable::Folder(error)) if read_only(error) => Err(RotateError::FolderReadOnly),
        Err(Unwritable::File(error) | Unwritable::Folder(error)) => Err(RotateError::Io(error.into())),
    }
}

/// Refuses a picture that `owner` owns when `user` is someone else: the
/// turned picture would be the user's. Root keeps the owner.
fn refuse_other_owner(owner: u32, user: rustix::process::Uid) -> Result<(), RotateError> {
    if owner == user.as_raw() || user.is_root() {
        Ok(())
    } else {
        Err(RotateError::OtherOwner)
    }
}

/// Writes `bytes` beside `path` and puts them in its place, keeping its
/// group, extended attributes, access control list and permissions, while
/// it is still the file `read` describes.
fn replace_file(path: &Path, bytes: &[u8], read: &Fingerprint) -> Result<(), RotateError> {
    use gtk::gio::prelude::*;
    use std::os::unix::fs::PermissionsExt;
    let folder = path.parent().ok_or(RotateError::Unsupported)?;
    let (staging, output) = Staging::create::<RotateError>(folder, None)?;
    let written = (|| -> Result<(), RotateError> {
        output.write_all(bytes, gtk::gio::Cancellable::NONE)?;
        output.close(gtk::gio::Cancellable::NONE)?;
        let file = staging.open_own::<RotateError>()?;
        keep_group(&file, read)?;
        // Before the permissions, so the new file is never open to more
        // people than the picture: the folder's default list goes, and the
        // picture's own list gives the same group bits as its permissions.
        copy_attributes(path, &file)?;
        file.set_permissions(fs::Permissions::from_mode(read.mode))?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(error) = written {
        return Err(staging.discard(error));
    }
    publish::<RotateError>(&staging, path, read)?;
    sync_folder(folder);
    Ok(())
}

/// Gives the new `file` the picture's group (and, for root, its owner),
/// so a group that shares the picture keeps its access. A group the user
/// is not in, and so cannot give a file, refuses the turn when it has
/// access to the picture.
fn keep_group(file: &fs::File, read: &Fingerprint) -> Result<(), RotateError> {
    use rustix::fs::{fchown, Gid, Uid};
    use std::os::unix::fs::MetadataExt;
    let (owner, group) = read.owner;
    let new = file.metadata()?;
    // A file system that gives every file the same owner, such as a USB
    // stick's, has nothing to change.
    if (new.uid(), new.gid()) == (owner, group) {
        return Ok(());
    }
    let owner = rustix::process::geteuid().is_root().then(|| Uid::from_raw(owner));
    group_kept(fchown(file, owner, Some(Gid::from_raw(group))), read.mode)
}

/// What giving the turned picture the group of a picture with the
/// permissions `mode` came to: a group that may not be given refuses the
/// turn only when it had access.
fn group_kept(given: rustix::io::Result<()>, mode: u32) -> Result<(), RotateError> {
    use rustix::io::Errno;
    match given {
        Ok(()) => Ok(()),
        Err(Errno::PERM | Errno::ACCESS | Errno::NOTSUP | Errno::NOSYS) if mode & 0o070 == 0 => Ok(()),
        Err(Errno::PERM | Errno::ACCESS | Errno::NOTSUP | Errno::NOSYS) => Err(RotateError::OtherGroup),
        Err(error) => Err(RotateError::Io(error.into())),
    }
}

/// Copies the extended attributes of the file at `from` onto `to`: the
/// user's (such as the app's tags, where a file was downloaded from and
/// Samba's DOS attributes) and the system's access control list. A label
/// the system gives every file itself, such as `security.selinux`, is
/// left to it, and so is a cloud client's record of the old contents.
fn copy_attributes(from: &Path, to: &fs::File) -> Result<(), RotateError> {
    use rustix::fs::{fsetxattr, getxattr, getxattr_query, listxattr, listxattr_query, XattrFlags};
    use rustix::io::Errno;
    let size = match listxattr_query(from) {
        Ok(size) => size,
        // A file system without extended attributes has none to keep.
        Err(Errno::NOTSUP | Errno::NOSYS) => return Ok(()),
        Err(error) => return Err(RotateError::Io(error.into())),
    };
    let mut names = vec![0_u8; size];
    let listed = listxattr(from, &mut names[..]).map_err(std::io::Error::from)?;
    let names: Vec<&[u8]> = names[..listed]
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .collect();
    // The new file took the folder's default access control list, which
    // a picture without a list of its own did not keep.
    if !names.contains(&ACCESS_ACL.as_bytes()) {
        match rustix::fs::fremovexattr(to, ACCESS_ACL) {
            Ok(()) | Err(Errno::NODATA | Errno::NOTSUP) => {}
            Err(error) => return Err(RotateError::Io(error.into())),
        }
    }
    for name in names.into_iter().filter(|name| !is_cloud_state(name)) {
        let name = OsStr::from_bytes(name);
        let value = match getxattr_query(from, name) {
            Ok(length) => {
                let mut value = vec![0_u8; length];
                let read = getxattr(from, name, &mut value[..]).map_err(std::io::Error::from)?;
                value.truncate(read);
                value
            }
            // Removed since it was listed.
            Err(Errno::NODATA) => continue,
            Err(error) => return Err(RotateError::Io(error.into())),
        };
        match fsetxattr(to, name, &value, XattrFlags::empty()) {
            Ok(()) => {}
            Err(_) if is_systems_label(name.as_bytes()) => {}
            Err(error) => return Err(RotateError::Io(error.into())),
        }
    }
    Ok(())
}

/// The extended attribute that holds a file's access control list.
const ACCESS_ACL: &str = "system.posix_acl_access";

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

/// The words that say why the pictures of `failed`, each with why, were
/// not turned: the one picture and why, or how many and which, the first
/// few named with why.
pub(crate) fn failure_message(failed: &[(String, String)]) -> Option<String> {
    /// The most pictures named.
    const NAMED: usize = 3;
    match failed {
        [] => None,
        [(name, error)] => Some(ox_core::i18n::format_message(
            "Could not rotate {name}: {error}",
            &[("name", name), ("error", error)],
        )),
        _ => {
            let mut named = failed
                .iter()
                .take(NAMED)
                .map(|(name, error)| {
                    ox_core::i18n::format_message("{name} ({reason})", &[("name", name), ("reason", error)])
                })
                .collect::<Vec<_>>()
                .join(", ");
            if failed.len() > NAMED {
                named = ox_core::i18n::format_message(
                    "{named} and {more} more",
                    &[("named", &named), ("more", &(failed.len() - NAMED).to_string())],
                );
            }
            let count = u64::try_from(failed.len()).unwrap_or(u64::MAX);
            Some(ox_core::i18n::format_message(
                &ox_core::i18n::ngettext(
                    "Could not rotate {count} picture: {named}",
                    "Could not rotate {count} pictures: {named}",
                    count,
                ),
                &[("count", &failed.len().to_string()), ("named", &named)],
            ))
        }
    }
}

/// The eight bytes every PNG starts with.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The chunks of the PNG `bytes`, each whole (length, type, data and
/// CRC), up to its end, and the bytes after it; `None` for a damaged one.
fn png_chunks(bytes: &[u8]) -> Option<(Vec<&[u8]>, &[u8])> {
    let mut at = PNG_SIGNATURE.len();
    let mut chunks = Vec::new();
    while at < bytes.len() {
        let length = usize::try_from(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?)).ok()?;
        let end = at.checked_add(12)?.checked_add(length)?;
        let chunk = bytes.get(at..end)?;
        chunks.push(chunk);
        at = end;
        if chunk_type(chunk) == b"IEND" {
            return Some((chunks, &bytes[at..]));
        }
    }
    None
}

/// The standard chunks that are kept when the pixels turn, though their
/// type marks them as not safe to copy into a picture whose pixels
/// changed: they describe colours and times, not where pixels are.
/// `pHYs` is written anew.
const KEPT_WITH_NEW_PIXELS: [&[u8; 4]; 12] = [
    b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB", b"bKGD", b"hIST", b"tRNS", b"tIME", b"sPLT", b"cICP",
    b"cLLI",
];

/// Whether the chunk type `kind` is kept in the turned picture: a
/// critical chunk (upper-case first letter; the palette and the end), a
/// chunk marked safe to copy (lower-case fourth letter) or a standard one
/// that does not depend on where pixels are. Others, such as Apple's
/// `iDOT`, `sCAL`, `oFFs` or a signed content credential (`caBX`), no
/// longer fit the turned pixels and are left out.
fn is_kept(kind: &[u8]) -> bool {
    // The picture's offset on a page, though marked safe to copy.
    if kind == b"oFFs" {
        return false;
    }
    kind[0].is_ascii_uppercase()
        || kind[3].is_ascii_lowercase()
        || KEPT_WITH_NEW_PIXELS.iter().any(|kept| kept.as_slice() == kind)
}

/// The type of the PNG chunk `chunk`, such as `IHDR`.
fn chunk_type(chunk: &[u8]) -> &[u8] {
    &chunk[4..8]
}

/// The PNG `bytes` with its pixels turned a quarter, clockwise or not,
/// and every other chunk kept. The `png` crate reads the pixels as they
/// are stored (no transformation, so depth and palette stay) and writes
/// the turned ones; the new header, resolution and pixel data replace
/// the old ones among the original chunks.
fn turn_png(bytes: &[u8], clockwise: bool) -> Result<Vec<u8>, RotateError> {
    let (chunks, after_end) = png_chunks(bytes).ok_or(RotateError::Unsupported)?;
    // The pixel data must be one run of chunks, as the standard asks.
    let mut runs = chunks
        .chunk_by(|one, next| (chunk_type(one) == b"IDAT") == (chunk_type(next) == b"IDAT"))
        .filter(|run| chunk_type(run[0]) == b"IDAT");
    if runs.nth(1).is_some() {
        return Err(RotateError::Unsupported);
    }
    for chunk in &chunks {
        match chunk_type(chunk) {
            b"acTL" | b"fcTL" | b"fdAT" => return Err(RotateError::Animated),
            b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" => {}
            // A critical chunk the standard does not know, such as
            // Apple's, changes how the pixels are read.
            kind if kind[0].is_ascii_uppercase() => return Err(RotateError::Unsupported),
            _ => {}
        }
    }
    let unsupported = |_| RotateError::Unsupported;
    let limits = png::Limits {
        bytes: PNG_BYTE_LIMIT,
    };
    let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(bytes), limits);
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().map_err(unsupported)?;
    let info = reader.info().clone();
    let (width, height) = (
        usize::try_from(info.width).map_err(|_| RotateError::Unsupported)?,
        usize::try_from(info.height).map_err(|_| RotateError::Unsupported)?,
    );
    let bits = info.bits_per_pixel();
    // Turned, a picture of less than a byte a pixel can take more.
    let size = |across: usize, down: usize| across.checked_mul(bits)?.div_ceil(8).checked_mul(down);
    match (size(width, height), size(height, width)) {
        (Some(stored), Some(turned)) if stored.max(turned) <= PNG_BYTE_LIMIT => {}
        _ => return Err(RotateError::Unsupported),
    }
    let mut plain = vec![0_u8; reader.output_buffer_size().ok_or(RotateError::Unsupported)?];
    reader.next_frame(&mut plain).map_err(unsupported)?;
    let turned = turned_pixels(&plain, (width, height), bits, clockwise);
    drop(plain);

    let mut written = Vec::new();
    let mut encoder = png::Encoder::new(&mut written, info.height, info.width);
    encoder.set_color(info.color_type);
    encoder.set_depth(info.bit_depth);
    encoder.set_filter(png::Filter::Adaptive);
    if let Some(palette) = &info.palette {
        encoder.set_palette(palette.clone());
    }
    // Pixels per unit across and down swap with the axes.
    encoder.set_pixel_dims(info.pixel_dims.map(|dims| png::PixelDimensions {
        xppu: dims.yppu,
        yppu: dims.xppu,
        unit: dims.unit,
    }));
    let mut writer = encoder.write_header().map_err(|_| RotateError::Unsupported)?;
    writer
        .write_image_data(&turned)
        .map_err(|_| RotateError::Unsupported)?;
    writer.finish().map_err(|_| RotateError::Unsupported)?;
    drop(turned);

    let (new_chunks, _) = png_chunks(&written).ok_or(RotateError::Unsupported)?;
    let mut png = PNG_SIGNATURE.to_vec();
    let add_new = |png: &mut Vec<u8>, kind: &[u8]| {
        for chunk in new_chunks.iter().filter(|chunk| chunk_type(chunk) == kind) {
            png.extend_from_slice(chunk);
        }
    };
    let mut pixels_written = false;
    for chunk in &chunks {
        match chunk_type(chunk) {
            // Its new size, not interlaced, and its resolution.
            kind @ (b"IHDR" | b"pHYs") => add_new(&mut png, kind),
            b"IDAT" if pixels_written => {}
            b"IDAT" => {
                add_new(&mut png, b"IDAT");
                pixels_written = true;
            }
            kind if is_kept(kind) => png.extend_from_slice(chunk),
            _ => {}
        }
    }
    // What another program keeps after the end stays there.
    png.extend_from_slice(after_end);
    Ok(png)
}

/// Copies pixel `from_column` of the row `from` to pixel `to_column` of
/// the row `to`, each pixel `bits` long; a pixel of less than a byte is
/// added to the bits there, which start as 0.
fn copy_pixel(from: &[u8], from_column: usize, to: &mut [u8], to_column: usize, bits: usize) {
    if bits >= 8 {
        let bytes = bits / 8;
        to[to_column * bytes..][..bytes].copy_from_slice(&from[from_column * bytes..][..bytes]);
        return;
    }
    let mask = (1_u8 << bits) - 1;
    let from_shift = 8 - bits - (from_column * bits) % 8;
    let to_shift = 8 - bits - (to_column * bits) % 8;
    let value = (from[from_column * bits / 8] >> from_shift) & mask;
    to[to_column * bits / 8] |= value << to_shift;
}

/// The rows `plain` of a picture `width` × `height` pixels of `bits`
/// each, turned a quarter: its columns become rows.
fn turned_pixels(plain: &[u8], (width, height): (usize, usize), bits: usize, clockwise: bool) -> Vec<u8> {
    let from_bytes = (width * bits).div_ceil(8);
    let to_bytes = (height * bits).div_ceil(8);
    let mut turned = vec![0_u8; width * to_bytes];
    for row in 0..width {
        let target = &mut turned[row * to_bytes..][..to_bytes];
        for column in 0..height {
            // Clockwise, the new first row is the old first column read
            // from the bottom up.
            let (from_row, from_column) = if clockwise {
                (height - 1 - column, row)
            } else {
                (column, width - 1 - row)
            };
            copy_pixel(
                &plain[from_row * from_bytes..][..from_bytes],
                from_column,
                target,
                column,
                bits,
            );
        }
    }
    turned
}

/// EXIF orientation as (quarter turns clockwise, mirrored first).
fn orientation_parts(orientation: u16) -> (u8, bool) {
    match orientation {
        2 => (0, true),
        3 => (2, false),
        4 => (2, true),
        5 => (3, true),
        6 => (1, false),
        7 => (1, true),
        8 => (3, false),
        _ => (0, false),
    }
}

/// The EXIF orientation for `quarters` clockwise after `mirrored`.
fn orientation_of(quarters: u8, mirrored: bool) -> u16 {
    match (quarters % 4, mirrored) {
        (0, false) => 1,
        (1, false) => 6,
        (2, false) => 3,
        (3, false) => 8,
        (0, true) => 2,
        (1, true) => 7,
        (2, true) => 4,
        _ => 5,
    }
}

/// The orientation `orientation` turned `quarters` more clockwise.
pub(crate) fn turned_orientation(orientation: u16, quarters: u8) -> u16 {
    let (turns, mirrored) = orientation_parts(orientation);
    orientation_of(turns + quarters, mirrored)
}

/// The orientation tag.
const ORIENTATION: u16 = 0x0112;
/// TIFF's SHORT type.
const SHORT: u16 = 3;

/// Turns `bytes` as Rotate right and Rotate left turn a JPEG or PNG, and checks
/// the result turns back, for the fuzz targets.
///
/// # Panics
///
/// When a turned JPEG or PNG does not turn back.
#[cfg(feature = "fuzzing")]
pub(crate) fn fuzz_turn(bytes: &[u8]) {
    // Rotate turns only files that start as a JPEG or PNG does
    // (`of_bytes`).
    if Rotatable::of_bytes(bytes) == Some(Rotatable::Png) {
        if let Ok(turned) = turn_png(bytes, true) {
            let back = turn_png(&turned, false).expect("a turned PNG turns back");
            assert_eq!(turn_png(&back, true).expect("turns again"), turned);
        }
        return;
    }
    if Rotatable::of_bytes(bytes) != Some(Rotatable::Jpeg) {
        return;
    }
    for quarters in 1..=3 {
        if let Some(turned) = turn_jpeg(bytes, quarters) {
            if let Some(back) = turn_jpeg(&turned, 4 - quarters) {
                assert_eq!(turn_jpeg(&back, quarters).as_deref(), Some(turned.as_slice()));
            }
        }
    }
}

/// The JPEG `bytes` turned `quarters` clockwise by its EXIF orientation;
/// `None` for a JPEG whose segments or EXIF cannot be read.
pub(crate) fn turn_jpeg(bytes: &[u8], quarters: u8) -> Option<Vec<u8>> {
    let mut position = 2;
    let mut insert_at = 2;
    // The markers before the picture: APP0 (JFIF) stays first.
    while position + 4 <= bytes.len() && bytes[position] == 0xff {
        let marker = bytes[position + 1];
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        let length = usize::from(u16::from_be_bytes([bytes[position + 2], bytes[position + 3]]));
        if length < 2 || position + 2 + length > bytes.len() {
            return None;
        }
        let body = &bytes[position + 4..position + 2 + length];
        if marker == 0xe1 && body.starts_with(b"Exif\0\0") {
            let tiff = &body[6..];
            let turned = turn_tiff(tiff, quarters)?;
            let mut out = Vec::with_capacity(bytes.len() + 64);
            out.extend_from_slice(&bytes[..position]);
            out.extend(app1(&turned)?);
            out.extend_from_slice(&bytes[position + 2 + length..]);
            return Some(out);
        }
        if marker == 0xe0 && position == 2 {
            insert_at = position + 2 + length;
        }
        position += 2 + length;
    }
    // No EXIF: a block with only the orientation.
    let tiff = orientation_only_tiff(turned_orientation(1, quarters));
    let mut out = Vec::with_capacity(bytes.len() + 64);
    out.extend_from_slice(&bytes[..insert_at]);
    out.extend(app1(&tiff)?);
    out.extend_from_slice(&bytes[insert_at..]);
    Some(out)
}

/// An APP1 segment holding the TIFF block `tiff`.
fn app1(tiff: &[u8]) -> Option<Vec<u8>> {
    let length = u16::try_from(2 + 6 + tiff.len()).ok()?;
    let mut segment = vec![0xff, 0xe1];
    segment.extend_from_slice(&length.to_be_bytes());
    segment.extend_from_slice(b"Exif\0\0");
    segment.extend_from_slice(tiff);
    Some(segment)
}

/// A little-endian TIFF block whose IFD0 holds only `orientation`.
fn orientation_only_tiff(orientation: u16) -> Vec<u8> {
    let mut tiff = b"II*\0".to_vec();
    tiff.extend_from_slice(&8_u32.to_le_bytes());
    tiff.extend_from_slice(&1_u16.to_le_bytes());
    tiff.extend_from_slice(&ORIENTATION.to_le_bytes());
    tiff.extend_from_slice(&SHORT.to_le_bytes());
    tiff.extend_from_slice(&1_u32.to_le_bytes());
    tiff.extend_from_slice(&orientation.to_le_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&0_u32.to_le_bytes());
    tiff
}

/// Reads and writes a TIFF block's numbers in its byte order.
#[derive(Clone, Copy)]
struct Order(bool);

impl Order {
    fn u16(self, bytes: &[u8], at: usize) -> Option<u16> {
        let pair: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if self.0 {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        })
    }

    fn u32(self, bytes: &[u8], at: usize) -> Option<u32> {
        let quad: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if self.0 {
            u32::from_le_bytes(quad)
        } else {
            u32::from_be_bytes(quad)
        })
    }

    fn put_u16(self, value: u16) -> [u8; 2] {
        if self.0 {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    }

    fn put_u32(self, value: u32) -> [u8; 4] {
        if self.0 {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    }
}

/// The TIFF block `tiff` with IFD0's orientation turned `quarters`.
fn turn_tiff(tiff: &[u8], quarters: u8) -> Option<Vec<u8>> {
    let order = match tiff.get(..4)? {
        b"II*\0" => Order(true),
        b"MM\0*" => Order(false),
        _ => return None,
    };
    let ifd = usize::try_from(order.u32(tiff, 4)?).ok()?;
    let count = usize::from(order.u16(tiff, ifd)?);
    let entries = ifd + 2;
    let next_at = entries + count * 12;
    let next = order.u32(tiff, next_at)?;
    let mut out = tiff.to_vec();
    for index in 0..count {
        let entry = entries + index * 12;
        if order.u16(tiff, entry)? != ORIENTATION {
            continue;
        }
        if order.u16(tiff, entry + 2)? != SHORT || order.u32(tiff, entry + 4)? != 1 {
            return None;
        }
        let turned = turned_orientation(order.u16(tiff, entry + 8)?, quarters);
        out[entry + 8..entry + 10].copy_from_slice(&order.put_u16(turned));
        return Some(out);
    }
    // No orientation: IFD0 with one more entry, at the end of the block.
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let moved = u32::try_from(out.len()).ok()?;
    let mut rows: Vec<[u8; 12]> = (0..count)
        .map(|index| {
            let entry = entries + index * 12;
            tiff[entry..entry + 12].try_into().expect("twelve bytes")
        })
        .collect();
    let mut orientation = [0_u8; 12];
    orientation[0..2].copy_from_slice(&order.put_u16(ORIENTATION));
    orientation[2..4].copy_from_slice(&order.put_u16(SHORT));
    orientation[4..8].copy_from_slice(&order.put_u32(1));
    orientation[8..10].copy_from_slice(&order.put_u16(turned_orientation(1, quarters)));
    rows.push(orientation);
    rows.sort_by_key(|row| order.u16(row, 0).unwrap_or(u16::MAX));
    out.extend_from_slice(&order.put_u16(u16::try_from(rows.len()).ok()?));
    for row in rows {
        out.extend_from_slice(&row);
    }
    out.extend_from_slice(&order.put_u32(next));
    out[4..8].copy_from_slice(&order.put_u32(moved));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn orientation_in(bytes: &[u8]) -> Option<u32> {
        let exif = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(bytes))
            .ok()?;
        exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
            .value
            .get_uint(0)
    }

    /// Four quarter turns come back, and a mirrored photo stays mirrored.
    ///
    /// parity: HOME-032
    #[test]
    fn orientations_turn_a_quarter_at_a_time() {
        assert_eq!(turned_orientation(1, 1), 6);
        assert_eq!(turned_orientation(6, 1), 3);
        assert_eq!(turned_orientation(3, 1), 8);
        assert_eq!(turned_orientation(8, 1), 1);
        assert_eq!(turned_orientation(1, 3), 8);
        for start in 1..=8 {
            assert_eq!(turned_orientation(turned_orientation(start, 1), 3), start);
            let (_, mirrored) = orientation_parts(start);
            assert_eq!(orientation_parts(turned_orientation(start, 1)).1, mirrored);
        }
    }

    /// A JPEG without EXIF gets one with the orientation, a JPEG with
    /// EXIF but no orientation keeps its other fields, and one with an
    /// orientation has it changed in place; the picture's own bytes never
    /// change.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn jpegs_turn_by_their_orientation_alone() {
        let plain = crate::test_support::pictures::jpeg_bytes(0x0011_2233, None);
        let scan = |bytes: &[u8]| {
            let start = bytes
                .windows(2)
                .position(|pair| pair == [0xff, 0xda])
                .expect("a scan");
            bytes[start..].to_vec()
        };
        let turned = turn_jpeg(&plain, 1).expect("turned");
        assert_eq!(orientation_in(&turned), Some(6));
        assert_eq!(scan(&turned), scan(&plain));

        let dated = crate::test_support::pictures::jpeg_bytes(0x0011_2233, Some("2025:12:24 10:00:00"));
        let turned = turn_jpeg(&dated, 3).expect("turned");
        assert_eq!(orientation_in(&turned), Some(8));
        assert_eq!(
            crate::folder_view::gallery::date_taken_in(&turned),
            crate::folder_view::gallery::date_taken_in(&dated),
            "the date taken is kept"
        );
        let again = turn_jpeg(&turned, 1).expect("turned again");
        assert_eq!(orientation_in(&again), Some(1));
        assert_eq!(again.len(), turned.len(), "changed in place");
        assert_eq!(scan(&again), scan(&dated));

        assert!(turn_jpeg(b"\xff\xd8\xff\xe1\x00\x10Exif\0\0XX*\0", 1).is_none());
    }

    /// The pixels of `pixbuf`, row by row, without the padding of its
    /// rows.
    fn pixels_of(pixbuf: &gtk::gdk_pixbuf::Pixbuf) -> Vec<u8> {
        let bytes = pixbuf.read_pixel_bytes();
        let row = usize::try_from(pixbuf.width() * pixbuf.n_channels()).expect("a width");
        let stride = usize::try_from(pixbuf.rowstride()).expect("a stride");
        (0..usize::try_from(pixbuf.height()).expect("a height"))
            .flat_map(|y| bytes[y * stride..][..row].to_vec())
            .collect()
    }

    /// The PNG at `path`, decoded by gdk-pixbuf, not by the app's turn.
    fn decoded(path: &Path) -> gtk::gdk_pixbuf::Pixbuf {
        gtk::gdk_pixbuf::Pixbuf::from_file(path).expect("a PNG")
    }

    /// Stores `value`, `bits` long, as pixel `column` of `row`, most
    /// significant bits first, as a PNG stores them.
    fn put_pixel(row: &mut [u8], column: usize, bits: usize, value: u64) {
        if bits >= 8 {
            let bytes = bits / 8;
            row[column * bytes..][..bytes].copy_from_slice(&value.to_be_bytes()[8 - bytes..]);
        } else {
            let shift = 8 - bits - (column * bits) % 8;
            row[column * bits / 8] |= u8::try_from(value).expect("a small pixel") << shift;
        }
    }

    /// A PNG of `width` × `height` pixels whose pixel at column x, row y is
    /// `pixel(x, y)`, of `depth` bits a channel in the colour type
    /// `colour`, with the chunks `extra` before its pixels (a PLTE as its
    /// palette).
    fn png_of(
        (width, height): (usize, usize),
        (depth, colour): (u8, u8),
        extra: &[(&[u8; 4], &[u8])],
        pixel: impl Fn(usize, usize) -> u64,
    ) -> Vec<u8> {
        let colour = png::ColorType::from_u8(colour).expect("a colour type");
        let bits = colour.samples() * usize::from(depth);
        let depth = png::BitDepth::from_u8(depth).expect("a depth");
        let row_bytes = (width * bits).div_ceil(8);
        let mut rows = vec![0_u8; row_bytes * height];
        for y in 0..height {
            for x in 0..width {
                put_pixel(&mut rows[y * row_bytes..][..row_bytes], x, bits, pixel(x, y));
            }
        }
        let mut png = Vec::new();
        let size = |length: usize| u32::try_from(length).expect("a size");
        let mut encoder = png::Encoder::new(&mut png, size(width), size(height));
        encoder.set_color(colour);
        encoder.set_depth(depth);
        for (kind, data) in extra {
            if *kind == b"PLTE" {
                encoder.set_palette(data.to_vec());
            }
        }
        let mut writer = encoder.write_header().expect("a header");
        for (kind, data) in extra.iter().filter(|(kind, _)| *kind != b"PLTE") {
            writer
                .write_chunk(png::chunk::ChunkType(**kind), data)
                .expect("a chunk");
        }
        writer.write_image_data(&rows).expect("the pixels");
        writer.finish().expect("a PNG");
        png
    }

    /// The data of the PNG chunk `chunk`.
    fn chunk_data(chunk: &[u8]) -> &[u8] {
        &chunk[8..chunk.len() - 4]
    }

    /// The size, interlacing and pixels of the PNG `png`, as stored.
    fn read_back(png: &[u8]) -> ((u32, u32, bool), Vec<u8>) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
        decoder.set_transformations(png::Transformations::IDENTITY);
        let mut reader = decoder.read_info().expect("a PNG");
        let mut plain = vec![0_u8; reader.output_buffer_size().expect("a size")];
        reader.next_frame(&mut plain).expect("its pixels");
        let info = reader.info();
        ((info.width, info.height, info.interlaced), plain)
    }

    /// A PNG's pixels turn, each to where it belongs, as gdk-pixbuf turns
    /// them, and its file is replaced whole.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_png_turns_by_its_pixels() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("chart.png");
        // Smooth across, smooth down and noisy rows.
        let picture = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 37, 23)
            .expect("a picture");
        for y in 0..23_u8 {
            for x in 0..37_u8 {
                let noise = x.wrapping_mul(97) ^ y.wrapping_mul(61);
                let (red, green, blue) = match y % 4 {
                    0 => (x * 6, x * 6, x * 3),
                    1 => (y * 9, y * 9 + x, y * 2),
                    2 => (noise, noise / 2, x ^ y),
                    _ => (x * 5 + y * 3, x.wrapping_mul(y), (x + y) * 4),
                };
                picture.put_pixel(u32::from(x), u32::from(y), red, green, blue, 255 - x);
            }
        }
        picture.savev(&path, "png", &[]).expect("a PNG");
        let original = decoded(&path);
        rotate_file(&path, true).expect("turned");
        let turned = decoded(&path);
        assert_eq!((turned.width(), turned.height()), (23, 37));
        let expected = original
            .rotate_simple(gtk::gdk_pixbuf::PixbufRotation::Clockwise)
            .expect("turned by gdk-pixbuf");
        assert_eq!(pixels_of(&turned), pixels_of(&expected));
        rotate_file(&path, false).expect("turned back");
        assert_eq!(pixels_of(&decoded(&path)), pixels_of(&original));
        let names: Vec<_> = fs::read_dir(folder.path()).expect("listed").collect();
        assert_eq!(names.len(), 1, "nothing is left beside it");
        fs::write(&path, b"not a picture").expect("a file");
        assert!(matches!(rotate_file(&path, true), Err(RotateError::Unsupported)));
    }

    /// A PNG keeps how deep its pixels are, its palette and every chunk
    /// besides its pixels, interlaced or not: 16 bits a channel stay 16,
    /// and a resolution swaps across and down.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_png_keeps_its_depth_and_chunks() {
        /// Depth and colour type, and chunks of its own.
        type Case<'a> = ((u8, u8), &'a [(&'a [u8; 4], &'a [u8])]);
        let profile: &[u8] = b"Display P3\0\0x\x9c\x03\0\0\0\0\x01";
        let kept: [(&[u8; 4], &[u8]); 4] = [
            (b"iCCP", profile),
            (b"gAMA", &[0, 0, 0xb1, 0x8f]),
            (b"tEXt", b"Comment\0Harbour at dawn"),
            (b"tIME", &[0x07, 0xea, 12, 24, 10, 0, 0]),
        ];
        let resolution: [u8; 9] = [0, 0, 0x0b, 0x13, 0, 0, 0x16, 0x26, 1];
        let palette: [u8; 12] = [0, 0, 0, 0xff, 0, 0, 0, 0xff, 0, 0, 0, 0xff];
        let cases: [Case; 4] = [
            // RGBA, 16 bits a channel.
            ((16, 6), &[]),
            // Grey, 1 bit a pixel.
            ((1, 0), &[]),
            // A palette of 2 bits a pixel.
            ((2, 3), &[(b"PLTE", &palette)]),
            ((8, 2), &[]),
        ];
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("harbour.png");
        for ((depth, colour), own) in cases {
            let bits = match colour {
                6 => 4,
                2 => 3,
                _ => 1,
            } * u32::from(depth);
            let mask = if bits == 64 { u64::MAX } else { (1_u64 << bits) - 1 };
            let pixel = |x: usize, y: usize| {
                u64::try_from(x * 0x9e37_79b9 + y * 0x85eb_ca6b)
                    .expect("a value")
                    .wrapping_mul(0x0001_0001_0001_0001)
                    & mask
            };
            let extra: Vec<(&[u8; 4], &[u8])> = own
                .iter()
                .copied()
                .chain(kept)
                .chain([(b"pHYs", &resolution[..])])
                .collect();
            let (width, height) = (11, 6);
            let png = png_of((width, height), (depth, colour), &extra, pixel);
            fs::write(&path, &png).expect("a PNG");
            let before = decoded(&path);

            rotate_file(&path, true).expect("turned");
            let turned = fs::read(&path).expect("the PNG");
            let (size, plain) = read_back(&turned);
            let case = format!("{depth} bits, colour {colour}");
            assert_eq!(size, (6, 11, false), "{case}");
            let expected = png_of((height, width), (depth, colour), own, |x, y| {
                pixel(y, height - 1 - x)
            });
            assert_eq!(plain, read_back(&expected).1, "{case}");
            let ihdr = chunk_data(png_chunks(&turned).expect("chunks").0[0]).to_vec();
            assert_eq!((ihdr[8], ihdr[9]), (depth, colour), "{case}: the depth is kept");
            let (chunks, _) = png_chunks(&turned).expect("chunks");
            for (kind, data) in own.iter().chain(&kept) {
                assert!(
                    chunks
                        .iter()
                        .any(|chunk| chunk_type(chunk) == *kind && chunk_data(chunk) == *data),
                    "{case}: {} is kept",
                    String::from_utf8_lossy(*kind)
                );
            }
            let swapped: [u8; 9] = [0, 0, 0x16, 0x26, 0, 0, 0x0b, 0x13, 1];
            assert!(chunks
                .iter()
                .any(|chunk| chunk_type(chunk) == b"pHYs" && chunk_data(chunk) == swapped));
            let by_pixbuf = before
                .rotate_simple(gtk::gdk_pixbuf::PixbufRotation::Clockwise)
                .expect("turned by gdk-pixbuf");
            assert_eq!(
                pixels_of(&decoded(&path)),
                pixels_of(&by_pixbuf),
                "{case}: as gdk-pixbuf reads it"
            );
            rotate_file(&path, false).expect("turned back");
            assert_eq!(
                read_back(&fs::read(&path).expect("the PNG")).1,
                read_back(&png_of((width, height), (depth, colour), own, pixel)).1,
                "{case}: back"
            );
        }
    }

    /// An animated PNG is refused as it is, as its frames would not turn.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn an_animated_png_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("waves.png");
        let png = png_of((4, 3), (8, 2), &[(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0])], |x, _| {
            x as u64
        });
        fs::write(&path, &png).expect("a PNG");
        let refused = rotate_file(&path, true);
        assert!(matches!(refused, Err(RotateError::Animated)), "{refused:?}");
        assert_eq!(fs::read(&path).expect("the PNG"), png);
    }

    /// The value of the extended attribute `name` of `path`, if it has it.
    fn attribute(path: &Path, name: &str) -> Option<Vec<u8>> {
        let mut value = vec![0_u8; 4096];
        let length = rustix::fs::getxattr(path, name, &mut value[..]).ok()?;
        value.truncate(length);
        Some(value)
    }

    /// An access control list that lets the user `user` read and write
    /// and the owning group only read, in the form the system stores it.
    fn access_list(user: u32) -> Vec<u8> {
        let mut list = 2_u32.to_le_bytes().to_vec();
        for (tag, permissions, id) in [
            (0x01_u16, 6_u16, u32::MAX),
            (0x02, 6, user),
            (0x04, 4, u32::MAX),
            (0x10, 6, u32::MAX),
            (0x20, 4, u32::MAX),
        ] {
            list.extend_from_slice(&tag.to_le_bytes());
            list.extend_from_slice(&permissions.to_le_bytes());
            list.extend_from_slice(&id.to_le_bytes());
        }
        list
    }

    /// A turned picture keeps its extended attributes (the app's tags,
    /// where it was downloaded from) and its access control list, so its
    /// group may still only read it; a picture without a list gets none
    /// from its folder.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_turned_picture_keeps_its_attributes_and_access_list() {
        use rustix::fs::{setxattr, XattrFlags};
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("pier.jpg");
        fs::write(
            &path,
            crate::test_support::pictures::jpeg_bytes(0x0011_2233, None),
        )
        .expect("a JPEG");
        if setxattr(&path, "user.xdg.tags", b"Holiday,Sea", XattrFlags::empty()).is_err() {
            return;
        }
        setxattr(
            &path,
            "user.xdg.origin.url",
            b"https://example.invalid/pier.jpg",
            XattrFlags::empty(),
        )
        .expect("an origin");
        setxattr(&path, "user.DOSATTRIB", b"0x20", XattrFlags::empty()).expect("DOS attributes");
        // A cloud client's record of the old contents, as a plain
        // attribute in a temporary folder.
        setxattr(
            &path,
            "user.openvfs.data",
            b"\x81\xa5state\x00",
            XattrFlags::empty(),
        )
        .expect("a cloud state");
        let list = access_list(65534);
        let has_lists = setxattr(&path, ACCESS_ACL, &list, XattrFlags::empty()).is_ok();
        let stored_list = attribute(&path, ACCESS_ACL);
        let mode = fs::metadata(&path).expect("metadata").mode() & 0o7777;
        rotate_file(&path, true).expect("turned");
        assert_eq!(
            attribute(&path, "user.xdg.tags").as_deref(),
            Some(&b"Holiday,Sea"[..])
        );
        assert_eq!(
            attribute(&path, "user.xdg.origin.url").as_deref(),
            Some(&b"https://example.invalid/pier.jpg"[..])
        );
        assert_eq!(attribute(&path, "user.DOSATTRIB").as_deref(), Some(&b"0x20"[..]));
        assert_eq!(
            attribute(&path, "user.openvfs.data"),
            None,
            "the cloud client's record of the old contents is left"
        );
        assert_eq!(
            attribute(&path, ACCESS_ACL),
            stored_list,
            "the access control list is kept"
        );
        assert_eq!(fs::metadata(&path).expect("metadata").mode() & 0o7777, mode);
        assert_eq!(orientation_in(&fs::read(&path).expect("the photo")), Some(6));
        if !has_lists {
            return;
        }
        let plain = folder.path().join("dune.jpg");
        fs::write(
            &plain,
            crate::test_support::pictures::jpeg_bytes(0x0044_5566, None),
        )
        .expect("a JPEG");
        setxattr(
            folder.path(),
            "system.posix_acl_default",
            &list,
            XattrFlags::empty(),
        )
        .expect("a default list");
        rotate_file(&plain, true).expect("turned");
        assert_eq!(
            attribute(&plain, ACCESS_ACL),
            None,
            "no list of the folder's is added"
        );
    }

    /// Through a link, the picture the link points to is turned, and the
    /// link stays a link.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_link_turns_its_picture_and_stays_a_link() {
        let folder = tempfile::tempdir().expect("a folder");
        let real = folder.path().join("Photos");
        fs::create_dir(&real).expect("a folder");
        let picture = real.join("pier.jpg");
        fs::write(
            &picture,
            crate::test_support::pictures::jpeg_bytes(0x0011_2233, None),
        )
        .expect("a JPEG");
        let link = folder.path().join("pier.jpg");
        std::os::unix::fs::symlink(&picture, &link).expect("a link");
        rotate_file(&link, true).expect("turned");
        assert!(fs::symlink_metadata(&link)
            .expect("the link")
            .file_type()
            .is_symlink());
        assert_eq!(orientation_in(&fs::read(&picture).expect("the photo")), Some(6));
        assert_eq!(fs::read_dir(folder.path()).expect("listed").count(), 2);
        assert_eq!(fs::read_dir(&real).expect("listed").count(), 1);
    }

    /// A picture another program saved after it was read is not replaced:
    /// a new size, a new time to the nanosecond or a new file under its
    /// name keeps the other program's save.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_picture_saved_meanwhile_is_not_replaced() {
        use std::time::Duration;
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("pier.jpg");
        let saves: [&dyn Fn(&Path); 4] = [
            &|path| fs::write(path, b"saved by another program, longer").expect("saved"),
            &|path| {
                let file = fs::File::options().write(true).open(path).expect("opened");
                let modified = file.metadata().expect("metadata").modified().expect("a time");
                file.set_modified(modified + Duration::from_nanos(1))
                    .expect("a new time");
            },
            &|path| {
                let modified = fs::metadata(path).expect("metadata").modified().expect("a time");
                let other = path.with_extension("new");
                fs::copy(path, &other).expect("a copy");
                fs::File::options()
                    .write(true)
                    .open(&other)
                    .expect("opened")
                    .set_modified(modified)
                    .expect("the same time");
                fs::rename(&other, path).expect("saved");
            },
            // Saved in place, the same length, its time set back.
            &|path| {
                let modified = fs::metadata(path).expect("metadata").modified().expect("a time");
                let file = fs::File::options().write(true).open(path).expect("opened");
                std::os::unix::fs::FileExt::write_all_at(&file, b"A", 0).expect("saved");
                file.set_modified(modified).expect("the same time");
            },
        ];
        for (case, save) in saves.iter().enumerate() {
            fs::write(&path, b"a photo of the same length as saved").expect("a file");
            let read = Fingerprint::at(&path).expect("read").expect("a file");
            save(&path);
            let saved = fs::read(&path).expect("the save");
            let refused = replace_file(&path, b"turned", &read);
            assert!(
                matches!(refused, Err(RotateError::Changed)),
                "case {case}: {refused:?}"
            );
            assert_eq!(fs::read(&path).expect("the save"), saved, "case {case}");
            assert_eq!(
                fs::read_dir(folder.path()).expect("listed").count(),
                1,
                "case {case}"
            );
        }
        assert_eq!(
            RotateError::Changed.to_string(),
            "Another program changed this picture while it was being rotated."
        );
    }

    /// Whether `path` can be opened for writing: not when running as root.
    fn writable(path: &Path) -> bool {
        fs::File::options().append(true).open(path).is_ok()
    }

    /// A picture the user may not write, or in a folder they may not
    /// write, is refused in the app's words, and stays as it was.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_picture_that_cannot_be_written_stays_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("pier.jpg");
        let original = crate::test_support::pictures::jpeg_bytes(0x0011_2233, None);
        fs::write(&path, &original).expect("a JPEG");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("read-only");
        if writable(&path) {
            return;
        }
        let refused = rotate_file(&path, true);
        assert!(matches!(refused, Err(RotateError::ReadOnly)), "{refused:?}");
        assert_eq!(refused.unwrap_err().to_string(), "This picture is read-only.");
        assert_eq!(fs::read(&path).expect("the photo"), original);
        assert_eq!(fs::read_dir(folder.path()).expect("listed").count(), 1);

        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("writable");
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o555)).expect("a closed folder");
        let refused = rotate_file(&path, true);
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o755)).expect("open again");
        assert!(matches!(refused, Err(RotateError::FolderReadOnly)), "{refused:?}");
        assert_eq!(refused.unwrap_err().to_string(), "This folder is read-only.");
        assert_eq!(fs::read(&path).expect("the photo"), original);
        assert_eq!(fs::read_dir(folder.path()).expect("listed").count(), 1);

        let missing = rotate_file(&folder.path().join("gone.jpg"), true);
        assert_eq!(
            missing.unwrap_err().to_string(),
            "The system cannot find the file specified."
        );
    }

    /// The picture is never opened to write, so a share or a phone does
    /// not see a write, nor does a program watching it: only the new file
    /// is written.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn the_picture_is_never_opened_to_write() {
        use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("pier.jpg");
        fs::write(
            &path,
            crate::test_support::pictures::jpeg_bytes(0x0011_2233, None),
        )
        .expect("a JPEG");
        let watch = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).expect("a watch");
        inotify::add_watch(&watch, &path, WatchFlags::CLOSE_WRITE | WatchFlags::MODIFY).expect("watched");
        rotate_file(&path, true).expect("turned");
        let mut buffer = [std::mem::MaybeUninit::<u8>::uninit(); 1024];
        let mut events = inotify::Reader::new(&watch, &mut buffer);
        let written = std::iter::from_fn(|| events.next().ok().map(|event| event.events()))
            .find(|events| events.intersects(inotify::ReadFlags::CLOSE_WRITE | inotify::ReadFlags::MODIFY));
        assert_eq!(written, None, "the picture was opened to write");
    }

    /// Bytes another program keeps after the end of a PNG stay after it.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn bytes_after_a_png_are_kept() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("harbour.png");
        let mut png = png_of((5, 3), (8, 2), &[], |x, y| (x * 7 + y) as u64);
        let trailer: &[u8] = b"\0\x01kept by another program";
        png.extend_from_slice(trailer);
        fs::write(&path, &png).expect("a PNG");
        rotate_file(&path, true).expect("turned");
        let turned = fs::read(&path).expect("the PNG");
        let (chunks, after_end) = png_chunks(&turned).expect("chunks");
        assert_eq!(chunk_type(chunks[chunks.len() - 1]), b"IEND");
        assert_eq!(after_end, trailer);
        assert_eq!(read_back(&turned).0, (3, 5, false));
    }

    /// A PNG whose pixel data is split by another chunk is refused and
    /// stays as it was.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_png_with_split_pixel_data_is_refused() {
        let pixel = |x: usize, y: usize| (x * 7 + y) as u64;
        // Its chunks: IHDR, an empty IDAT, tEXt, the pixels' IDAT, IEND.
        let split = png_of(
            (5, 3),
            (8, 2),
            &[(b"IDAT", &[]), (b"tEXt", b"Comment\0between")],
            pixel,
        );
        let (split, _) = png_chunks(&split).expect("chunks");
        let whole = png_of((5, 3), (8, 2), &[], pixel);
        let (whole, _) = png_chunks(&whole).expect("chunks");
        // All the pixels, then another chunk and more pixel data.
        let pngs = [
            split.concat(),
            [whole[0], whole[1], split[2], split[1], whole[2]].concat(),
        ];
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("harbour.png");
        for (case, chunks) in pngs.iter().enumerate() {
            let png = [PNG_SIGNATURE, chunks.as_slice()].concat();
            fs::write(&path, &png).expect("a PNG");
            let refused = rotate_file(&path, true);
            assert!(
                matches!(refused, Err(RotateError::Unsupported)),
                "case {case}: {refused:?}"
            );
            assert_eq!(fs::read(&path).expect("the PNG"), png, "case {case}");
        }
    }

    /// Chunks that no longer fit turned pixels are left out; chunks that
    /// are safe to copy and the standard colour chunks are kept.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn chunks_that_do_not_fit_turned_pixels_are_left_out() {
        let chromaticities: Vec<u8> = [31270_u32, 32900, 64000, 33000, 30000, 60000, 15000, 6000]
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect();
        let kept: [(&[u8; 4], &[u8]); 3] = [
            (b"cHRM", &chromaticities),
            (b"bKGD", &[0, 1, 0, 2, 0, 3]),
            (b"prVt", b"a private chunk safe to copy"),
        ];
        let left_out: [(&[u8; 4], &[u8]); 5] = [
            (b"iDOT", &[0; 28]),
            (b"sCAL", b"\x011.5\x002.5"),
            (b"oFFs", &[0, 0, 0, 4, 0, 0, 0, 9, 0]),
            (b"caBX", b"a signed content credential"),
            (b"prVT", b"a private chunk not safe to copy"),
        ];
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("harbour.png");
        let extra: Vec<(&[u8; 4], &[u8])> = kept.iter().chain(&left_out).copied().collect();
        let png = png_of((5, 3), (8, 2), &extra, |x, y| (x * 7 + y) as u64);
        fs::write(&path, &png).expect("a PNG");
        rotate_file(&path, true).expect("turned");
        let turned = fs::read(&path).expect("the PNG");
        let (chunks, _) = png_chunks(&turned).expect("chunks");
        let has = |(kind, data): &(&[u8; 4], &[u8])| {
            chunks
                .iter()
                .any(|chunk| chunk_type(chunk) == *kind && chunk_data(chunk) == *data)
        };
        for chunk in &kept {
            assert!(has(chunk), "{} is kept", String::from_utf8_lossy(chunk.0));
        }
        for chunk in &left_out {
            assert!(!has(chunk), "{} is left out", String::from_utf8_lossy(chunk.0));
        }
        assert_eq!(read_back(&turned).0, (3, 5, false));
    }

    /// A picture larger than 512 MB is refused from its size, before it is
    /// read, and stays as it was.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn a_picture_too_large_is_not_read() {
        use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("panorama.jpg");
        let file = fs::File::create(&path).expect("a file");
        std::io::Write::write_all(&mut &file, &[0xff, 0xd8, 0xff, 0xe0]).expect("a header");
        // Sparse: no disk space is taken.
        file.set_len(MAX_PICTURE_BYTES + 1).expect("a size");
        drop(file);
        let before = fs::metadata(&path).expect("metadata");
        let watch = inotify::init(CreateFlags::NONBLOCK | CreateFlags::CLOEXEC).expect("a watch");
        inotify::add_watch(&watch, &path, WatchFlags::OPEN).expect("watched");
        let refused = rotate_file(&path, true);
        assert!(matches!(refused, Err(RotateError::TooLarge)), "{refused:?}");
        let mut buffer = [std::mem::MaybeUninit::<u8>::uninit(); 1024];
        let opened = inotify::Reader::new(&watch, &mut buffer).next().is_ok();
        assert!(!opened, "the picture was opened");
        let after = fs::metadata(&path).expect("metadata");
        assert_eq!(
            (after.ino(), after.len(), after.mtime(), after.mtime_nsec()),
            (before.ino(), before.len(), before.mtime(), before.mtime_nsec())
        );
        assert_eq!(fs::read_dir(folder.path()).expect("listed").count(), 1);
        assert_eq!(
            RotateError::TooLarge.to_string(),
            "This picture is too large to rotate."
        );
    }

    /// The turned picture keeps a group the user shares it with; another
    /// user's picture is refused, and a group the user may not give
    /// refuses the turn when it had access.
    ///
    /// parity: HOME-032
    #[gtk::test]
    fn the_owner_and_group_are_kept() {
        use rustix::io::Errno;
        use rustix::process::Uid;
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("pier.jpg");
        fs::write(
            &path,
            crate::test_support::pictures::jpeg_bytes(0x0011_2233, None),
        )
        .expect("a JPEG");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o660)).expect("shared");
        let own = rustix::process::getegid();
        let shared = rustix::process::getgroups()
            .unwrap_or_default()
            .into_iter()
            .find(|group| *group != own);
        if let Some(shared) = shared {
            std::os::unix::fs::chown(&path, None, Some(shared.as_raw())).expect("the group");
        }
        let group = fs::metadata(&path).expect("metadata").gid();
        rotate_file(&path, true).expect("turned");
        let turned = fs::metadata(&path).expect("metadata");
        assert_eq!((turned.gid(), turned.mode() & 0o7777), (group, 0o660));

        let user = Uid::from_raw(1000);
        assert!(refuse_other_owner(1000, user).is_ok());
        assert!(refuse_other_owner(1001, Uid::ROOT).is_ok());
        let refused = refuse_other_owner(1001, user);
        assert!(matches!(refused, Err(RotateError::OtherOwner)), "{refused:?}");
        assert_eq!(
            RotateError::OtherOwner.to_string(),
            "This picture belongs to another user."
        );

        assert!(group_kept(Ok(()), 0o660).is_ok());
        assert!(group_kept(Err(Errno::PERM), 0o600).is_ok());
        let refused = group_kept(Err(Errno::PERM), 0o640);
        assert!(matches!(refused, Err(RotateError::OtherGroup)), "{refused:?}");
        assert!(matches!(
            group_kept(Err(Errno::IO), 0o600),
            Err(RotateError::Io(_))
        ));
    }

    /// One failure names the picture and why; several say how many, and
    /// name the first few.
    ///
    /// parity: HOME-032
    #[test]
    fn failures_are_counted() {
        let failure = |name: &str| (name.to_owned(), "This picture is read-only.".to_owned());
        assert_eq!(failure_message(&[]), None);
        assert_eq!(
            failure_message(&[failure("pier.jpg")]).as_deref(),
            Some("Could not rotate pier.jpg: This picture is read-only.")
        );
        assert_eq!(
            failure_message(&[failure("pier.jpg"), failure("dune.png")]).as_deref(),
            Some(
                "Could not rotate 2 pictures: pier.jpg (This picture is read-only.), dune.png (This picture is read-only.)"
            )
        );
        let five: Vec<_> = ["a.jpg", "b.jpg", "c.jpg", "d.jpg", "e.jpg"]
            .map(failure)
            .to_vec();
        let message = failure_message(&five).expect("a message");
        assert!(
            message.starts_with("Could not rotate 5 pictures: a.jpg ("),
            "{message}"
        );
        assert!(
            message.ends_with("c.jpg (This picture is read-only.) and 2 more"),
            "{message}"
        );
    }

    /// A photo a cloud client keeps online only is not read, which would
    /// download it, and is not changed.
    ///
    /// parity: CMD-049
    #[gtk::test]
    fn a_photo_kept_online_only_is_not_read() {
        use ox_core::cloud_files::{self, OpenWatch};
        let folder = tempfile::tempdir().expect("a folder");
        if !cloud_files::keeps_user_attributes_for_tests(folder.path()) {
            return;
        }
        // The picture is looked at where any link leads.
        let folder = fs::canonicalize(folder.path()).expect("the folder");
        let path = folder.join("pier.jpg");
        let original = crate::test_support::pictures::jpeg_bytes(0x0011_2233, None);
        fs::write(&path, &original).expect("a JPEG");
        cloud_files::mark_for_tests(&path, 1, 0).expect("attribute");
        let _mount = cloud_files::pretend_openvfs_mount(&folder);
        let watch = OpenWatch::new(&[&path]);
        let refused = rotate_file(&path, false);
        assert!(matches!(refused, Err(RotateError::OnlineOnly)), "{refused:?}");
        assert!(!watch.opened(), "the photo was read");
        drop(watch);
        assert_eq!(fs::read(&path).expect("the photo"), original);
    }
}
