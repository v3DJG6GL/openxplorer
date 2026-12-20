// SPDX-License-Identifier: AGPL-3.0-only
//! A PDF's own properties (PROP-043): the title, subject, keywords,
//! author, creating and producing programs and dates of its information
//! dictionary, its page count, PDF version and whether it is encrypted.
//!
//! The PDF is never parsed in the app: poppler's `pdfinfo` reads it in the
//! thumbnailers' sandbox ([`crate::thumbnails::pdf_info`]), and only its
//! plain-text answer is read here ([`read_pdfinfo`]). Every value comes
//! from the PDF's author, so each is cleaned before it is shown: control
//! and direction-changing characters are left out (a title cannot turn
//! the rest of its row around), and it is cut at [`TEXT_LIMIT`]
//! characters. A PDF locked by a password says only that it is encrypted.
//! What was read is kept for the PDF as it is on disk ([`Version`]), so
//! selecting it again starts no `pdfinfo`, and a changed PDF is read again.

use std::collections::VecDeque;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use gtk::{gio, glib};

use super::MediaDetails;
use crate::thumbnails::pdf_info::{pdf_info, PdfInfo};

/// The most characters of a value shown: as many as a picture's.
const TEXT_LIMIT: usize = 1024;

/// The longest date `pdfinfo -isodates` writes, with room to spare:
/// `2024-01-15T10:30:00+01:00` is 25 characters.
const DATE_LIMIT: usize = 40;

/// How many PDFs' properties are kept.
const CACHE_LIMIT: usize = 64;

/// A PDF as it is on disk: where it is, its size, when it was changed and
/// its inode, which name what was read of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    path: PathBuf,
    size: u64,
    modified: (i64, i64),
    inode: (u64, u64),
}

impl Version {
    fn of(path: PathBuf) -> Option<Self> {
        let metadata = std::fs::metadata(&path).ok()?;
        metadata.is_file().then(|| Self {
            size: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            inode: (metadata.dev(), metadata.ino()),
            path,
        })
    }
}

/// The properties read of the last [`CACHE_LIMIT`] PDFs, the newest last.
static READ: Mutex<VecDeque<(Version, MediaDetails)>> = Mutex::new(VecDeque::new());

/// Reads the properties of the PDF at `uri` into `details`: a file of
/// this computer, or one on a share mounted where it has a path
/// ([`ox_core::network::local_path`]). Nothing is read when nothing reads
/// PDFs here, the file is no PDF, `pdfinfo` could not read it, or
/// `cancellation` stopped it. Blocks.
pub(super) fn read_pdf(uri: &str, details: &mut MediaDetails, cancellation: &gio::Cancellable) {
    let Some(version) = ox_core::network::local_path(uri).and_then(Version::of) else {
        return;
    };
    let kept = READ
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(kept, _)| *kept == version)
        .map(|(_, read)| read.clone());
    if let Some(kept) = kept {
        *details = kept;
        return;
    }
    let Some(info) = pdf_info(&version.path, cancellation) else {
        return;
    };
    let mut read = MediaDetails::default();
    match info {
        PdfInfo::Text(text) => read_pdfinfo(&text, &mut read),
        PdfInfo::Locked => read.encrypted = Some(true),
    }
    let mut kept = READ.lock().unwrap_or_else(PoisonError::into_inner);
    kept.retain(|(kept, _)| kept.path != version.path);
    if kept.len() >= CACHE_LIMIT {
        kept.pop_front();
    }
    kept.push_back((version, read.clone()));
    *details = read;
}

/// Reads `text`, what `pdfinfo -isodates -enc UTF-8` wrote, into
/// `details`: one `Key: value` line per property. The author's values
/// come first in it, and a value may hold a line break of its own, so a
/// title could forge a line: the last line of a key wins, and `pdfinfo`'s
/// own lines (Pages, Encrypted, PDF version) follow every value of the
/// author's.
pub(crate) fn read_pdfinfo(text: &str, details: &mut MediaDetails) {
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key {
            "Title" => details.title = cleaned(value),
            "Subject" => details.subject = cleaned(value),
            "Keywords" => details.tags = cleaned(value),
            "Author" => details.authors = cleaned(value),
            "Creator" => details.program_name = cleaned(value),
            "Producer" => details.pdf_producer = cleaned(value),
            "CreationDate" => details.content_created = iso_date(value),
            "ModDate" => details.date_saved = iso_date(value),
            "Pages" => details.pages = value.parse().ok().filter(|pages| *pages > 0),
            "Encrypted" => {
                details.encrypted = match value.split_whitespace().next() {
                    Some("yes") => Some(true),
                    Some("no") => Some(false),
                    _ => None,
                };
            }
            "PDF version" => {
                let well_formed = (1..=8).contains(&value.len())
                    && value.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.');
                details.pdf_version = well_formed.then(|| value.to_owned());
            }
            _ => {}
        }
    }
}

/// `value` as it is shown: without control characters (a tab or a line
/// break becomes a space) or characters that change the direction of
/// the text after them, at most [`TEXT_LIMIT`] characters with `…` after
/// a value cut, and `None` when nothing is left.
pub(crate) fn cleaned(value: &str) -> Option<String> {
    let mut shown = String::new();
    let mut count = 0;
    for character in value.chars() {
        if is_direction_mark(character) {
            continue;
        }
        if count == TEXT_LIMIT {
            shown.push('…');
            break;
        }
        let character = if character.is_control() || matches!(character, '\u{2028}' | '\u{2029}') {
            ' '
        } else {
            character
        };
        shown.push(character);
        count += 1;
    }
    let shown = shown.trim();
    (!shown.is_empty()).then(|| shown.to_owned())
}

/// Whether `character` changes the direction of the text around it, or
/// is a byte-order mark: the embeddings, overrides and isolates, and the
/// marks of Unicode's bidirectional algorithm.
fn is_direction_mark(character: char) -> bool {
    matches!(
        character,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
    )
}

/// The moment `value`, as `pdfinfo -isodates` writes it
/// (`2024-01-15T10:30:00+01`, `…Z`, or without a zone for the computer's
/// own time), in seconds since the Unix epoch.
pub(crate) fn iso_date(value: &str) -> Option<i64> {
    if value.len() > DATE_LIMIT || !value.is_ascii() {
        return None;
    }
    let time = glib::DateTime::from_iso8601(value, Some(&glib::TimeZone::local())).ok()?;
    (time.year() > 0).then(|| time.to_unix())
}

/// Forgets what was read, for tests.
#[cfg(test)]
pub(crate) fn forget_read() {
    READ.lock().unwrap_or_else(PoisonError::into_inner).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `pdfinfo` writes of a PDF is read row by row, with only the
    /// rows it has.
    ///
    /// parity: PROP-043
    #[test]
    fn pdfinfo_output_is_read() {
        let text = "Title:           Quarterly plan\n\
                    Subject:         Plans: next quarter\n\
                    Keywords:        plan, budget\n\
                    Author:          Example Author\n\
                    Creator:         Example Writer\n\
                    Producer:        Example PDF Maker 1.0\n\
                    CreationDate:    2024-01-15T10:30:00+01\n\
                    ModDate:         2024-01-16T08:00:00Z\n\
                    Custom Metadata: no\n\
                    Pages:           12\n\
                    Encrypted:       yes (print:yes copy:no change:no addNotes:no algorithm:AES-256)\n\
                    Page size:       595 x 842 pts (A4)\n\
                    PDF version:     1.7\n";
        let mut details = MediaDetails::default();
        read_pdfinfo(text, &mut details);
        assert_eq!(details.title.as_deref(), Some("Quarterly plan"));
        assert_eq!(details.subject.as_deref(), Some("Plans: next quarter"));
        assert_eq!(details.tags.as_deref(), Some("plan, budget"));
        assert_eq!(details.authors.as_deref(), Some("Example Author"));
        assert_eq!(details.program_name.as_deref(), Some("Example Writer"));
        assert_eq!(details.pdf_producer.as_deref(), Some("Example PDF Maker 1.0"));
        assert_eq!(details.content_created, Some(1_705_311_000));
        assert_eq!(details.date_saved, Some(1_705_392_000));
        assert_eq!(details.pages, Some(12));
        assert_eq!(details.encrypted, Some(true));
        assert_eq!(details.pdf_version.as_deref(), Some("1.7"));

        let mut bare = MediaDetails::default();
        read_pdfinfo(
            "Pages:           1\nEncrypted:       no\nPDF version:     1.4\n",
            &mut bare,
        );
        assert_eq!(bare.title, None);
        assert_eq!(bare.content_created, None);
        assert_eq!(bare.encrypted, Some(false));
        assert_eq!(
            bare,
            MediaDetails {
                pages: Some(1),
                encrypted: Some(false),
                pdf_version: Some("1.4".to_owned()),
                ..MediaDetails::default()
            }
        );
    }

    /// Nonsense, empty values and lines a title forged give no rows of
    /// their own: `pdfinfo`'s own last lines win.
    ///
    /// parity: PROP-043
    #[test]
    fn forged_or_broken_lines_are_not_believed() {
        let text = "Title:           Plan\n\
                    Pages:           999\n\
                    Encrypted:       no\n\
                    Subject:            \n\
                    CreationDate:    yesterday\n\
                    ModDate:         2024-13-45T99:00:00\n\
                    Pages:           -3\n\
                    Encrypted:       maybe\n\
                    PDF version:     1.7; rm -rf\n\
                    no colon here\n";
        let mut details = MediaDetails::default();
        read_pdfinfo(text, &mut details);
        assert_eq!(details.title.as_deref(), Some("Plan"));
        assert_eq!(details.subject, None);
        assert_eq!(details.content_created, None);
        assert_eq!(details.date_saved, None);
        assert_eq!(details.pages, None);
        assert_eq!(details.encrypted, None);
        assert_eq!(details.pdf_version, None);
        let mut details = MediaDetails::default();
        read_pdfinfo("Title: x\nPages: 4\nPages: 2\n", &mut details);
        assert_eq!(details.pages, Some(2), "the last line wins");
    }

    /// A value's control and direction characters are left out, and a
    /// value longer than [`TEXT_LIMIT`] characters is cut.
    ///
    /// parity: PROP-043
    #[test]
    fn hostile_values_are_cleaned() {
        assert_eq!(
            cleaned("Quarterly\u{202E} plan\u{2066}\tdraft\u{0007}").as_deref(),
            Some("Quarterly plan draft")
        );
        assert_eq!(cleaned("\u{200F}\u{202E}  \u{0001}"), None);
        let long = "é".repeat(10_000);
        let shown = cleaned(&long).expect("a value");
        assert_eq!(shown.chars().count(), TEXT_LIMIT + 1);
        assert!(shown.ends_with('…'));
        assert_eq!(
            cleaned(&"a".repeat(TEXT_LIMIT)).map(|text| text.len()),
            Some(TEXT_LIMIT)
        );
    }

    /// A date without a zone is the computer's own time; one with a zone
    /// is that moment wherever the computer is.
    #[test]
    fn dates_with_and_without_a_zone() {
        assert_eq!(iso_date("2024-01-15T09:30:00Z"), Some(1_705_311_000));
        assert_eq!(iso_date("2024-01-15T10:30:00+01:00"), Some(1_705_311_000));
        let local = glib::DateTime::from_local(2024, 1, 15, 10, 30, 0.0).expect("a time");
        assert_eq!(iso_date("2024-01-15T10:30:00"), Some(local.to_unix()));
        assert_eq!(iso_date(&format!("2024-01-15T10:30:00{}", "0".repeat(50))), None);
        assert_eq!(iso_date("D:20240115103000"), None);
    }
}
