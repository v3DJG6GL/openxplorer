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
//! lossless too: they are read and written again by the app itself, at
//! the depth they are stored with (1 to 16 bits a channel, a palette
//! kept), and every other chunk (colour profile, gamma, transparency,
//! text, time, EXIF) is kept as it is; only a resolution that differs
//! across and down swaps its two values. An animated PNG, whose frames
//! would have to turn too, is refused. Other types are not turned.
//!
//! Nothing of the picture is lost on the way (CMD-049):
//!
//! - A link is followed: the picture it points to is turned, and the link
//!   stays a link. Another hard link to the picture keeps the old picture,
//!   as the new one is a new file.
//! - A picture or folder the user may not write is refused before
//!   anything is opened to write, with the app's words, and one kept
//!   online only is not read, which would download it.
//! - The new file is written beside the picture, given its permissions,
//!   its extended attributes (the app's tags, where it was downloaded
//!   from) and its access control list, and renamed over it only once
//!   complete, so a failure leaves the picture as it was.
//! - The picture is renamed over only while it is still the file that was
//!   read: if another program saved it meanwhile, its save is kept and
//!   the turn refused.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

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
}

/// The most bytes a PNG's pixels may take to be turned in memory.
const PNG_BYTE_LIMIT: u64 = 400_000_000;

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

/// What identifies the picture's file and its contents: the turned file
/// replaces it only while all of it stays the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fingerprint {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
}

impl Fingerprint {
    /// The fingerprint of the file at `path`, never following a link.
    fn at(path: &Path) -> std::io::Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            size: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
        })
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
    let read = Fingerprint::at(path)?;
    let bytes = fs::read(path)?;
    let turned = match Rotatable::of_bytes(&bytes).ok_or(RotateError::Unsupported)? {
        Rotatable::Jpeg => {
            let quarters = if clockwise { 1 } else { 3 };
            turn_jpeg(&bytes, quarters).ok_or(RotateError::Unsupported)?
        }
        Rotatable::Png => turn_png(&bytes, clockwise)?,
    };
    replace_file(path, &turned, read)
}

/// Refuses the file at `path` when the user may not write to it, or to
/// its folder, where the turned file is written and renamed: asked of the
/// system, so nothing opens the file to write, which a share or a phone
/// might take as a change.
fn refuse_unwritable(path: &Path) -> Result<(), RotateError> {
    use rustix::fs::{access, Access};
    use rustix::io::Errno;
    let refused = |path: &Path, read_only: RotateError| match access(path, Access::WRITE_OK) {
        Ok(()) => Ok(()),
        Err(Errno::ACCESS | Errno::PERM | Errno::ROFS) => Err(read_only),
        Err(error) => Err(RotateError::Io(error.into())),
    };
    refused(path, RotateError::ReadOnly)?;
    refused(
        path.parent().ok_or(RotateError::Unsupported)?,
        RotateError::FolderReadOnly,
    )
}

/// Writes `bytes` beside `path` and renames them over it, keeping its
/// permissions, extended attributes and access control list, while it is
/// still the file `read` describes.
fn replace_file(path: &Path, bytes: &[u8], read: Fingerprint) -> Result<(), RotateError> {
    let folder = path.parent().ok_or(RotateError::Unsupported)?;
    let name = path.file_name().ok_or(RotateError::Unsupported)?;
    let permissions = fs::metadata(path)?.permissions();
    let mut temporary = folder.join(format!(".{}.rotating", name.to_string_lossy()));
    let mut attempt = 0;
    while temporary.exists() {
        attempt += 1;
        temporary = folder.join(format!(".{}.rotating-{attempt}", name.to_string_lossy()));
    }
    let written = (|| -> Result<(), RotateError> {
        let mut file = fs::File::options()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.set_permissions(permissions)?;
        // After the permissions: an access control list sets the group's
        // bits from its own.
        copy_attributes(path, &file)?;
        file.sync_all()?;
        if Fingerprint::at(path)? != read {
            return Err(RotateError::Changed);
        }
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Copies the extended attributes of the file at `from` onto `to`: the
/// user's (such as the app's tags and where a file was downloaded from)
/// and the system's access control list. A label the system gives every
/// file itself, such as `security.selinux`, is left to it.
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
    for name in names {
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

/// The most bytes one IDAT chunk of a turned PNG holds.
const IDAT_LENGTH: usize = 1 << 20;

/// The seven passes of an interlaced PNG (Adam7): the first column and
/// row of each, and the steps between its columns and rows.
const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

/// The one pass of a PNG that is not interlaced.
const ONE_PASS: [(usize, usize, usize, usize); 1] = [(0, 0, 1, 1)];

/// What a PNG's header (IHDR) says about its pixels.
#[derive(Debug, Clone, Copy)]
struct PngHeader {
    width: usize,
    height: usize,
    /// The bits one pixel takes: its channels times their depth.
    bits: usize,
    interlaced: bool,
}

impl PngHeader {
    /// The header in the IHDR data `data`; `None` for one the PNG
    /// standard does not allow, or whose pixels take more than
    /// [`PNG_BYTE_LIMIT`].
    fn of(data: &[u8]) -> Option<Self> {
        let [w0, w1, w2, w3, h0, h1, h2, h3, depth, colour, 0, 0, interlace] = *data else {
            return None;
        };
        let channels = match (colour, depth) {
            (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1,
            (4, 8 | 16) => 2,
            (2, 8 | 16) => 3,
            (6, 8 | 16) => 4,
            _ => return None,
        };
        let width = u64::from(u32::from_be_bytes([w0, w1, w2, w3]));
        let height = u64::from(u32::from_be_bytes([h0, h1, h2, h3]));
        let bits = channels * u64::from(depth);
        // Turned, a picture of less than a byte a pixel can take more.
        let bytes = ((width * bits).div_ceil(8) * height).max((height * bits).div_ceil(8) * width);
        if width == 0 || height == 0 || interlace > 1 || bytes > PNG_BYTE_LIMIT {
            return None;
        }
        Some(Self {
            width: usize::try_from(width).ok()?,
            height: usize::try_from(height).ok()?,
            bits: usize::try_from(bits).ok()?,
            interlaced: interlace == 1,
        })
    }

    /// The bytes a row of `width` pixels takes.
    fn row_bytes(&self, width: usize) -> usize {
        (width * self.bits).div_ceil(8)
    }

    /// The bytes between a byte and the one a filter compares it with:
    /// a pixel's, at least one.
    fn step(&self) -> usize {
        self.bits.div_ceil(8)
    }

    /// The passes the pixels are stored in.
    fn passes(&self) -> &'static [(usize, usize, usize, usize)] {
        if self.interlaced {
            &ADAM7
        } else {
            &ONE_PASS
        }
    }

    /// The width and height of the pass that starts at `column`, `row`
    /// and steps by `across`, `down`.
    fn pass_size(&self, (column, row, across, down): (usize, usize, usize, usize)) -> (usize, usize) {
        (
            self.width.saturating_sub(column).div_ceil(across),
            self.height.saturating_sub(row).div_ceil(down),
        )
    }
}

/// The chunks of the PNG `bytes`, each whole (length, type, data and
/// CRC), up to its end; `None` for a damaged one.
fn png_chunks(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut at = PNG_SIGNATURE.len();
    let mut chunks = Vec::new();
    while at < bytes.len() {
        let length = usize::try_from(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?)).ok()?;
        let end = at.checked_add(12)?.checked_add(length)?;
        let chunk = bytes.get(at..end)?;
        chunks.push(chunk);
        at = end;
        if chunk_type(chunk) == b"IEND" {
            return Some(chunks);
        }
    }
    None
}

/// The type of the PNG chunk `chunk`, such as `IHDR`.
fn chunk_type(chunk: &[u8]) -> &[u8] {
    &chunk[4..8]
}

/// The data of the PNG chunk `chunk`.
fn chunk_data(chunk: &[u8]) -> &[u8] {
    &chunk[8..chunk.len() - 4]
}

/// Adds a chunk of type `kind` holding `data` to the PNG `png`.
fn push_chunk(png: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    // Every chunk the turn writes is far shorter than 4 GiB.
    png.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    png.extend_from_slice(&crc.sum().to_be_bytes());
}

/// The PNG `bytes` with its pixels turned a quarter, clockwise or not,
/// and every other chunk kept.
fn turn_png(bytes: &[u8], clockwise: bool) -> Result<Vec<u8>, RotateError> {
    use std::io::Read;
    let chunks = png_chunks(bytes).ok_or(RotateError::Unsupported)?;
    let ihdr = chunks
        .first()
        .filter(|chunk| chunk_type(chunk) == b"IHDR")
        .ok_or(RotateError::Unsupported)?;
    let header = PngHeader::of(chunk_data(ihdr)).ok_or(RotateError::Unsupported)?;
    let mut compressed = Vec::new();
    for chunk in &chunks {
        match chunk_type(chunk) {
            b"acTL" | b"fcTL" | b"fdAT" => return Err(RotateError::Animated),
            b"IDAT" => compressed.extend_from_slice(chunk_data(chunk)),
            b"IHDR" | b"PLTE" | b"IEND" => {}
            // A critical chunk the standard does not know, such as
            // Apple's, changes how the pixels are read.
            kind if kind[0].is_ascii_uppercase() => return Err(RotateError::Unsupported),
            _ => {}
        }
    }
    let stored_size: usize = header
        .passes()
        .iter()
        .map(|pass| match header.pass_size(*pass) {
            (0, _) | (_, 0) => 0,
            (width, height) => height * (1 + header.row_bytes(width)),
        })
        .sum();
    let mut stored = Vec::with_capacity(stored_size);
    flate2::read::ZlibDecoder::new(compressed.as_slice())
        .take(u64::try_from(stored_size).map_err(|_| RotateError::Unsupported)?)
        .read_to_end(&mut stored)
        .map_err(|_| RotateError::Unsupported)?;
    if stored.len() != stored_size {
        return Err(RotateError::Unsupported);
    }
    let plain = plain_pixels(&header, &stored).ok_or(RotateError::Unsupported)?;
    drop(stored);
    let turned = turned_pixels(&header, &plain, clockwise);
    drop(plain);
    let turned_header = PngHeader {
        width: header.height,
        height: header.width,
        interlaced: false,
        ..header
    };
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&filtered(&turned_header, &turned))?;
    let compressed = encoder.finish()?;

    let mut png = PNG_SIGNATURE.to_vec();
    let mut idat_written = false;
    for chunk in &chunks {
        let data = chunk_data(chunk);
        match chunk_type(chunk) {
            b"IHDR" => {
                let mut swapped = data.to_vec();
                swapped[0..4].copy_from_slice(&data[4..8]);
                swapped[4..8].copy_from_slice(&data[0..4]);
                swapped[12] = 0;
                push_chunk(&mut png, b"IHDR", &swapped);
            }
            b"IDAT" if idat_written => {}
            b"IDAT" => {
                for part in compressed.chunks(IDAT_LENGTH) {
                    push_chunk(&mut png, b"IDAT", part);
                }
                idat_written = true;
            }
            // Pixels per unit across and down: they swap with the axes.
            b"pHYs" if data.len() == 9 => {
                let mut swapped = data.to_vec();
                swapped[0..4].copy_from_slice(&data[4..8]);
                swapped[4..8].copy_from_slice(&data[0..4]);
                push_chunk(&mut png, b"pHYs", &swapped);
            }
            _ => png.extend_from_slice(chunk),
        }
    }
    Ok(png)
}

/// The PNG filter `filter`'s guess for a byte from the bytes to its left
/// (`left`), above it (`up`) and above that (`corner`); `None` for a
/// filter the standard does not know.
fn predicted(filter: u8, left: u8, up: u8, corner: u8) -> Option<u8> {
    Some(match filter {
        0 => 0,
        1 => left,
        2 => up,
        3 => left.midpoint(up),
        4 => {
            let estimate = i16::from(left) + i16::from(up) - i16::from(corner);
            let (to_left, to_up, to_corner) = (
                (estimate - i16::from(left)).abs(),
                (estimate - i16::from(up)).abs(),
                (estimate - i16::from(corner)).abs(),
            );
            if to_left <= to_up && to_left <= to_corner {
                left
            } else if to_up <= to_corner {
                up
            } else {
                corner
            }
        }
        _ => return None,
    })
}

/// The rows of `stored`, each `row_bytes` long after its filter byte,
/// with their filters undone; `None` for an unknown filter.
fn unfilter(stored: &[u8], row_bytes: usize, step: usize) -> Option<Vec<u8>> {
    let rows = stored.len() / (row_bytes + 1);
    let mut plain = vec![0_u8; rows * row_bytes];
    for (row, line) in stored.chunks_exact(row_bytes + 1).enumerate() {
        let (done, rest) = plain.split_at_mut(row * row_bytes);
        let above = done
            .get(done.len().saturating_sub(row_bytes)..)
            .unwrap_or_default();
        let current = &mut rest[..row_bytes];
        for at in 0..row_bytes {
            let left = if at >= step { current[at - step] } else { 0 };
            let up = above.get(at).copied().unwrap_or(0);
            let corner = if at >= step {
                above.get(at - step).copied().unwrap_or(0)
            } else {
                0
            };
            current[at] = line[1 + at].wrapping_add(predicted(line[0], left, up, corner)?);
        }
    }
    Some(plain)
}

/// The rows of `plain` filtered for storing, each led by its filter: the
/// one of the five that leaves the smallest differences, as libpng
/// chooses, or none for a palette or less than a byte a pixel, as libpng
/// advises.
fn filtered(header: &PngHeader, plain: &[u8]) -> Vec<u8> {
    let row_bytes = header.row_bytes(header.width);
    let step = header.step();
    let filters: &[u8] = if header.bits < 8 { &[0] } else { &[0, 1, 2, 3, 4] };
    let mut stored = Vec::with_capacity(header.height * (row_bytes + 1));
    let mut candidate = vec![0_u8; row_bytes];
    let mut best = vec![0_u8; row_bytes];
    for row in 0..header.height {
        let current = &plain[row * row_bytes..][..row_bytes];
        let above = row
            .checked_sub(1)
            .map_or(&[][..], |up| &plain[up * row_bytes..][..row_bytes]);
        let mut best_filter = 0;
        let mut best_cost = u64::MAX;
        for &filter in filters {
            for at in 0..row_bytes {
                let left = if at >= step { current[at - step] } else { 0 };
                let up = above.get(at).copied().unwrap_or(0);
                let corner = if at >= step {
                    above.get(at - step).copied().unwrap_or(0)
                } else {
                    0
                };
                candidate[at] = current[at].wrapping_sub(predicted(filter, left, up, corner).unwrap_or(0));
            }
            let cost = candidate
                .iter()
                .map(|byte| u64::from(byte.cast_signed().unsigned_abs()))
                .sum();
            if cost < best_cost {
                best_cost = cost;
                best_filter = filter;
                best.copy_from_slice(&candidate);
            }
        }
        stored.push(best_filter);
        stored.extend_from_slice(&best);
    }
    stored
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

/// The plain rows of the pixels `stored`, filtered and in passes as the
/// PNG `header` describes stores them; `None` for an unknown filter.
fn plain_pixels(header: &PngHeader, stored: &[u8]) -> Option<Vec<u8>> {
    let row_bytes = header.row_bytes(header.width);
    if !header.interlaced {
        return unfilter(stored, row_bytes, header.step());
    }
    let mut plain = vec![0_u8; header.height * row_bytes];
    let mut at = 0;
    for &pass in header.passes() {
        let (width, height) = header.pass_size(pass);
        if width == 0 || height == 0 {
            continue;
        }
        let (column, row, across, down) = pass;
        let pass_row = header.row_bytes(width);
        let length = height * (pass_row + 1);
        let rows = unfilter(stored.get(at..at + length)?, pass_row, header.step())?;
        at += length;
        for y in 0..height {
            let target = &mut plain[(row + y * down) * row_bytes..][..row_bytes];
            for x in 0..width {
                copy_pixel(
                    &rows[y * pass_row..][..pass_row],
                    x,
                    target,
                    column + x * across,
                    header.bits,
                );
            }
        }
    }
    Some(plain)
}

/// The plain rows `plain` of the PNG `header` describes, turned a
/// quarter: its columns become rows.
fn turned_pixels(header: &PngHeader, plain: &[u8], clockwise: bool) -> Vec<u8> {
    let (width, height) = (header.width, header.height);
    let from_bytes = header.row_bytes(width);
    let to_bytes = header.row_bytes(height);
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
                header.bits,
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
    /// `colour`, interlaced or not, with the chunks `extra` before its
    /// pixels, its rows stored with each filter in turn; written here, not
    /// by the code it tests.
    fn png_of(
        (width, height): (usize, usize),
        (depth, colour): (u8, u8),
        interlaced: bool,
        extra: &[(&[u8; 4], &[u8])],
        pixel: impl Fn(usize, usize) -> u64,
    ) -> Vec<u8> {
        let channels = match colour {
            2 => 3,
            4 => 2,
            6 => 4,
            _ => 1,
        };
        let bits = channels * usize::from(depth);
        let passes: &[(usize, usize, usize, usize)] = if interlaced { &ADAM7 } else { &ONE_PASS };
        let mut stored = Vec::new();
        for &(column, row, across, down) in passes {
            let columns: Vec<usize> = (column..width).step_by(across).collect();
            if columns.is_empty() {
                continue;
            }
            let row_bytes = (columns.len() * bits).div_ceil(8);
            let step = bits.div_ceil(8);
            let mut above = vec![0_u8; row_bytes];
            for (number, y) in (row..height).step_by(down).enumerate() {
                let mut line = vec![0_u8; row_bytes];
                for (at, x) in columns.iter().enumerate() {
                    put_pixel(&mut line, at, bits, pixel(*x, y));
                }
                // Each of the five filters in turn.
                let filter = u8::try_from(number % 5).expect("a filter");
                stored.push(filter);
                for at in 0..row_bytes {
                    let left = at.checked_sub(step).map_or(0, |left| line[left]);
                    let corner = at.checked_sub(step).map_or(0, |left| above[left]);
                    let up = above[at];
                    let guess = match filter {
                        0 => 0,
                        1 => left,
                        2 => up,
                        3 => u8::try_from((u16::from(left) + u16::from(up)) >> 1).expect("a byte"),
                        _ => {
                            let base = i16::from(left) + i16::from(up) - i16::from(corner);
                            let distance = |byte: u8| (base - i16::from(byte)).abs();
                            if distance(left) <= distance(up) && distance(left) <= distance(corner) {
                                left
                            } else if distance(up) <= distance(corner) {
                                up
                            } else {
                                corner
                            }
                        }
                    };
                    stored.push(line[at].wrapping_sub(guess));
                }
                above = line;
            }
        }
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&stored).expect("compressed");
        let mut header = Vec::new();
        header.extend_from_slice(&u32::try_from(width).expect("a width").to_be_bytes());
        header.extend_from_slice(&u32::try_from(height).expect("a height").to_be_bytes());
        header.extend_from_slice(&[depth, colour, 0, 0, u8::from(interlaced)]);
        let mut png = PNG_SIGNATURE.to_vec();
        push_chunk(&mut png, b"IHDR", &header);
        for (kind, data) in extra {
            push_chunk(&mut png, *kind, data);
        }
        push_chunk(&mut png, b"IDAT", &encoder.finish().expect("compressed"));
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    /// The pixels of a turned PNG, as the app reads them, and its header.
    fn read_back(png: &[u8]) -> (PngHeader, Vec<u8>) {
        use std::io::Read;
        let chunks = png_chunks(png).expect("chunks");
        let header = PngHeader::of(chunk_data(chunks[0])).expect("a header");
        let compressed: Vec<u8> = chunks
            .iter()
            .filter(|chunk| chunk_type(chunk) == b"IDAT")
            .flat_map(|chunk| chunk_data(chunk).to_vec())
            .collect();
        let mut stored = Vec::new();
        flate2::read::ZlibDecoder::new(compressed.as_slice())
            .read_to_end(&mut stored)
            .expect("inflated");
        let plain = plain_pixels(&header, &stored).expect("pixels");
        (header, plain)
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
        /// Depth and colour type, interlaced, and chunks of its own.
        type Case<'a> = ((u8, u8), bool, &'a [(&'a [u8; 4], &'a [u8])]);
        let profile: &[u8] = b"Display P3\0\0x\x9c\x03\0\0\0\0\x01";
        let kept: [(&[u8; 4], &[u8]); 4] = [
            (b"iCCP", profile),
            (b"gAMA", &[0, 0, 0xb1, 0x8f]),
            (b"tEXt", b"Comment\0Harbour at dawn"),
            (b"tIME", &[0x07, 0xea, 12, 24, 10, 0, 0]),
        ];
        let resolution: [u8; 9] = [0, 0, 0x0b, 0x13, 0, 0, 0x16, 0x26, 1];
        let palette: [u8; 12] = [0, 0, 0, 0xff, 0, 0, 0, 0xff, 0, 0, 0, 0xff];
        let cases: [Case; 5] = [
            // RGBA, 16 bits a channel.
            ((16, 6), false, &[]),
            ((16, 6), true, &[]),
            // Grey, 1 bit a pixel.
            ((1, 0), true, &[]),
            // A palette of 2 bits a pixel.
            ((2, 3), false, &[(b"PLTE", &palette)]),
            ((8, 2), true, &[]),
        ];
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("harbour.png");
        for ((depth, colour), interlaced, own) in cases {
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
            let png = png_of((width, height), (depth, colour), interlaced, &extra, pixel);
            fs::write(&path, &png).expect("a PNG");
            let before = decoded(&path);

            rotate_file(&path, true).expect("turned");
            let turned = fs::read(&path).expect("the PNG");
            let (header, plain) = read_back(&turned);
            let case = format!("{depth} bits, colour {colour}, interlaced {interlaced}");
            assert_eq!(
                (header.width, header.height, header.interlaced),
                (height, width, false),
                "{case}"
            );
            let expected = png_of((height, width), (depth, colour), false, &[], |x, y| {
                pixel(y, height - 1 - x)
            });
            assert_eq!(plain, read_back(&expected).1, "{case}");
            let ihdr = chunk_data(png_chunks(&turned).expect("chunks")[0]).to_vec();
            assert_eq!((ihdr[8], ihdr[9]), (depth, colour), "{case}: the depth is kept");
            let chunks = png_chunks(&turned).expect("chunks");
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
                read_back(&png_of((width, height), (depth, colour), false, &[], pixel)).1,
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
        let png = png_of(
            (4, 3),
            (8, 2),
            false,
            &[(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0])],
            |x, _| x as u64,
        );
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
        let saves: [&dyn Fn(&Path); 3] = [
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
        ];
        for (case, save) in saves.iter().enumerate() {
            fs::write(&path, b"a photo of the same length as saved").expect("a file");
            let read = Fingerprint::at(&path).expect("read");
            save(&path);
            let saved = fs::read(&path).expect("the save");
            let refused = replace_file(&path, b"turned", read);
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
