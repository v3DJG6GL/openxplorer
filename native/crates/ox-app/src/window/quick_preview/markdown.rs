// SPDX-License-Identifier: AGPL-3.0-only
//! A Markdown file shown formatted, in Quick preview and in the Preview
//! and Details panes (#112). [`ox_core::markdown`] reads it; here its code
//! is coloured and the files its links and pictures name are looked for,
//! off the main thread, and [`view`] shows it.
//!
//! The file is not trusted. Nothing is loaded from the internet. A link or
//! a picture reaches only plain files in the document's own folder or
//! below: the kernel resolves the path and refuses one that leaves the
//! folder, also through a symbolic link, or enters another file system
//! ([`open_below`]). Such a file is shown in Quick preview, never opened
//! with a program or started.

mod pictures;
mod place;
mod switch;
mod table;
mod view;

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::prelude::*;
use ox_core::markdown::{parse, BlockKind, Document, PictureSource, Target, BYTE_LIMIT};
use rustix::fs::{Mode, OFlags, ResolveFlags};

use super::code;
use crate::window::details_pane::{allowed, decoded_text, shown_text};

pub(in crate::window) use place::{show_line, top_line};
#[cfg(test)]
pub(in crate::window) use view::tooltip_of;
pub(in crate::window) use view::{MarkdownPage, PageLook};

/// The style class of a table in the text, which has its own menu.
pub(in crate::window) const TABLE: &str = "markdown-table";
/// The most files links name that are looked for; a link to another one is
/// plain text.
const FILE_LIMIT: usize = 500;
/// The most stretches of coloured code; the rest is plain.
const RUN_LIMIT: usize = 30_000;
/// The longest a file's code is coloured; the rest is plain. The page waits
/// for it.
const COLOUR_TIME: Duration = Duration::from_secs(1);
/// The bytes of a picture read for its size.
const HEADER_LIMIT: u64 = 64 * 1024;

/// A Markdown file, read.
#[derive(Debug)]
pub(in crate::window) enum ReadMarkdown {
    /// To be shown formatted.
    Formatted(Box<Formatted>),
    /// Too large or too deeply nested for that: its text as written.
    TooLarge(String),
}

/// A Markdown file that is shown formatted.
#[derive(Debug)]
pub(in crate::window) struct Formatted {
    document: Document,
    /// The colours of its code, for a `dark` page or a light one.
    colours: Vec<code::Run>,
    dark: bool,
    /// What was found of each of the document's pictures.
    pictures: Vec<FoundPicture>,
    /// Where its links and pictures start.
    folder: Folder,
    /// Its encoding, line ends and lines, as the caption of a text file.
    pub(in crate::window) caption: String,
}

/// What was found of a picture before it is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FoundPicture {
    /// It is on the internet or outside the folder: nothing is read.
    NotLoaded,
    /// There is no such file.
    Missing,
    /// It is there; its size, when its header says it.
    File(Option<(i32, i32)>),
}

/// The folder a document is in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Folder {
    path: PathBuf,
    /// Network previews are off: nothing on a network file system is read.
    local_only: bool,
}

/// Whether the text of `page` is light, on a dark page.
pub(in crate::window) fn is_dark_page(page: &impl IsA<gtk::Widget>) -> bool {
    view::is_light(&page.as_ref().color())
}

/// Reads the Markdown file at `path`, its code coloured for a `dark` page
/// or a light one; `None` when it may not be read, is no text or the read
/// was cancelled. With `local_only`, not on a network file system. Blocks.
pub(in crate::window) fn read_markdown(
    path: &Path,
    local_only: bool,
    dark: bool,
    cancellation: &gio::Cancellable,
) -> Option<ReadMarkdown> {
    if !allowed(path, local_only) {
        return None;
    }
    let limit = u64::try_from(BYTE_LIMIT).unwrap_or(u64::MAX);
    let mut bytes = Vec::new();
    super::open_plain_file(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if cancellation.is_cancelled() {
        return None;
    }
    let cut = bytes.len() > BYTE_LIMIT;
    bytes.truncate(BYTE_LIMIT);
    let text = decoded_text(&bytes, cut)?;
    let Some(mut document) = (!cut).then(|| parse(&text).ok()).flatten() else {
        return Some(ReadMarkdown::TooLarge(shown_text(&text)));
    };
    let folder = Folder {
        path: path.parent()?.to_owned(),
        local_only,
    };
    keep_links_to_files(&mut document, &folder, cancellation);
    let pictures = document.pictures.iter();
    let pictures = pictures
        .take_while(|_| !cancellation.is_cancelled())
        .map(|picture| find_picture(&picture.source, &folder))
        .collect();
    let colours = colours(&document, dark, cancellation);
    (!cancellation.is_cancelled()).then(|| {
        ReadMarkdown::Formatted(Box::new(Formatted {
            document,
            colours,
            dark,
            pictures,
            folder,
            caption: code::caption(&text),
        }))
    })
}

/// The colours of the code in `document` for a `dark` page or a light one,
/// for its first [`code::COLOURED_LINES`] lines in all and for at most
/// [`COLOUR_TIME`]. Blocks.
fn colours(document: &Document, dark: bool, cancellation: &gio::Cancellable) -> Vec<code::Run> {
    let started = Instant::now();
    let is_over = || cancellation.is_cancelled() || started.elapsed() > COLOUR_TIME;
    let mut runs = Vec::new();
    let mut lines = 0;
    let mut rest = document.body.text.as_str();
    let mut at = 0;
    for block in &document.blocks {
        rest = split_at_character(rest, block.range.start.saturating_sub(at)).1;
        let (words, after) = split_at_character(rest, block.range.len());
        (rest, at) = (after, block.range.end);
        let BlockKind::Code(language) = &block.kind else {
            continue;
        };
        lines += words.split('\n').count();
        if language.is_empty() || lines > code::COLOURED_LINES {
            continue;
        }
        if is_over() || runs.len() >= RUN_LIMIT {
            break;
        }
        let start = i32::try_from(block.range.start).unwrap_or(i32::MAX);
        let coloured = code::colour(words, false, language, dark, is_over);
        runs.extend(coloured.runs.into_iter().map(|run| code::Run {
            start: start.saturating_add(run.start),
            end: start.saturating_add(run.end),
            ..run
        }));
    }
    runs.truncate(RUN_LIMIT);
    runs
}

/// `text` before and from its character `index` on.
fn split_at_character(text: &str, index: usize) -> (&str, &str) {
    let byte = text.char_indices().nth(index).map_or(text.len(), |(at, _)| at);
    text.split_at(byte)
}

/// Leaves out the links of `document` to files that are not plain files
/// in `folder` or below; a read that was cancelled looks for no more.
/// Blocks.
fn keep_links_to_files(document: &mut Document, folder: &Folder, cancellation: &gio::Cancellable) {
    let mut found: HashMap<String, bool> = HashMap::new();
    let mut leads_somewhere = |target: &Target| match target {
        Target::Web(_) | Target::Heading(_) => true,
        Target::File(path) => match found.get(path) {
            Some(found) => *found,
            None if found.len() >= FILE_LIMIT || cancellation.is_cancelled() => false,
            None => {
                let is_there = find_below(folder, path).is_some();
                found.insert(path.clone(), is_there);
                is_there
            }
        },
    };
    let cells = document.tables.iter_mut().flat_map(|table| &mut table.rows);
    for inline in cells.flatten().chain([&mut document.body]) {
        inline.links.retain(|link| leads_somewhere(&link.target));
    }
}

/// Looks for the picture at `source` and reads its size. Blocks.
fn find_picture(source: &PictureSource, folder: &Folder) -> FoundPicture {
    let PictureSource::File(path) = source else {
        return FoundPicture::NotLoaded;
    };
    let Some(file) = open_below(folder, path) else {
        return FoundPicture::Missing;
    };
    let mut header = Vec::new();
    let _ = file.take(HEADER_LIMIT).read_to_end(&mut header);
    let size = crate::picture_guard::declared_dimensions(&header);
    FoundPicture::File(
        size.and_then(|(width, height)| Some((i32::try_from(width).ok()?, i32::try_from(height).ok()?))),
    )
}

/// The plain file at `path` from `folder` on, found but not opened: opening
/// a pipe or a device can do something. `None` for one that leaves the
/// folder on its way, by `..` or a symbolic link, or that is on another
/// file system than the folder, so no document has a network folder
/// mounted below it asked; for one kept online only; and with network
/// previews off, on a network file system. Blocks.
fn find_below(folder: &Folder, path: &str) -> Option<File> {
    let file = resolve_below(folder, path, OFlags::PATH)?;
    let real = std::fs::read_link(descriptor_path(&file)).ok()?;
    allowed(&real, folder.local_only).then_some(file)
}

/// [`find_below`]'s file, opened for reading. Blocks.
fn open_below(folder: &Folder, path: &str) -> Option<File> {
    find_below(folder, path)?;
    // Checked again, as another file may have taken its place since; the
    // open does not wait for a pipe.
    resolve_below(folder, path, OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY)
}

/// Opens the plain file at `path` from `folder` on with `flags`; the kernel
/// refuses one outside it.
fn resolve_below(folder: &Folder, path: &str, flags: OFlags) -> Option<File> {
    let directory = rustix::fs::open(
        &folder.path,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let file = rustix::fs::openat2(
        &directory,
        path,
        flags | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::BENEATH | ResolveFlags::NO_MAGICLINKS | ResolveFlags::NO_XDEV,
    )
    .ok()?;
    let file = File::from(file);
    file.metadata().ok()?.is_file().then_some(file)
}

/// Whether the link to the file at `path` from the document at `document`
/// on still leads to a plain file in its folder or below. Blocks.
pub(in crate::window) fn link_leads_to_file(document: &Path, path: &str, local_only: bool) -> bool {
    document.parent().is_some_and(|folder| {
        let folder = Folder {
            path: folder.to_owned(),
            local_only,
        };
        find_below(&folder, path).is_some()
    })
}

/// Where the kernel names the file open as `file`.
fn descriptor_path(file: &File) -> PathBuf {
    use std::os::fd::AsRawFd;
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

#[cfg(test)]
mod tests;
