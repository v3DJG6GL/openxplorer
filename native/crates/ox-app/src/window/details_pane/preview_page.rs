// SPDX-License-Identifier: AGPL-3.0-only
//! What the Preview pane (View > Preview pane, Alt+P; VIEW-070) shows of
//! the selection, decided without widgets so it is tested on its own, and
//! how a text file's first bytes become the text it shows.
//!
//! As Windows 11 File Explorer's Preview pane: a text or source file's
//! beginning as plain, read-only text in a fixed-width font that wraps at
//! the pane's edge (the Windows TXT Previewer cannot turn wrapping off), a
//! PDF's pages one under the other, an office document's pages as
//! `LibreOffice` draws them (Windows draws them with Office's preview
//! handlers), a picture as large as the pane allows
//! and never stretched, and "No preview available." in the middle of the
//! pane for a folder, several items, a file of another type, or a file
//! the app may not read (on a network share with network previews off).
//! With nothing selected Windows says "Select a file to preview.". Audio
//! and video keep the details pane's own player ([`PreviewPage::Media`]).

use gtk::gio;
use gtk::prelude::FileExt;

use ox_core::location::is_smb_location;

use crate::folder_view::item::FileItem;
use crate::i18n::message_id;
use crate::icons::Art;

/// What Windows' Preview pane says when it has nothing to show.
pub(in crate::window) const NO_PREVIEW: &str = message_id("No preview available.");
/// What Windows' Preview pane says with nothing selected.
pub(in crate::window) const SELECT_A_FILE: &str = message_id("Select a file to preview.");

/// How much of a text file is read: its first mebibyte. Windows' text
/// previewer shows a long file's beginning without a note, so the rest is
/// left out silently.
pub(in crate::window) const TEXT_LIMIT: usize = 1024 * 1024;

/// The longest line drawn as one paragraph; a longer one (a minified
/// script, a log of one line) is broken there, which looks the same in a
/// pane that wraps anyway and keeps the text's layout quick.
const LINE_LIMIT: usize = 4096;

/// The most lines shown, after long ones are broken: a file of many short
/// lines (a log, a CSV) shows its first ones, as its first mebibyte.
pub(in crate::window) const LINE_COUNT_LIMIT: usize = 20_000;

/// The share of a text's bytes that may be invalid UTF-8 or control
/// characters before it counts as binary: one in fifty.
const BINARY_SHARE: usize = 50;

/// The extensions previewed as text whatever type the system names for
/// them: Windows' own text previewer takes these, and the system may
/// call a `.ts` script a video or a `.log` file plain data.
const TEXT_EXTENSIONS: [&str; 31] = [
    "txt", "text", "md", "markdown", "log", "csv", "tsv", "json", "xml", "ini", "conf", "cfg", "toml",
    "yaml", "yml", "rs", "py", "js", "mjs", "ts", "tsx", "jsx", "c", "cc", "cpp", "h", "hpp", "sh", "html",
    "htm", "css",
];

/// The types that are text without saying so through `text/plain`.
const TEXT_TYPES: [&str; 8] = [
    "application/json",
    "application/xml",
    "application/javascript",
    "application/x-shellscript",
    "application/toml",
    "application/x-yaml",
    "application/x-desktop",
    "application/sql",
];

/// What the Preview pane shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::window) enum PreviewPage {
    /// Words in the middle of the pane: [`NO_PREVIEW`] or
    /// [`SELECT_A_FILE`] (message ids, translated when shown).
    Message(&'static str),
    /// The beginning of the text file at `uri`, as it was at `modified`.
    Text(PreviewFile),
    /// The text of the Rich Text Format document at `uri`, without its
    /// markup ([`super::rich_text`]).
    RichText(PreviewFile),
    /// The Markdown file at `uri`, formatted.
    Markdown(PreviewFile),
    /// The picture at `uri`.
    Picture(PreviewFile),
    /// The pages of the local PDF at `uri`.
    Pdf(PreviewFile),
    /// The pages of the office document at `uri` (a Word, Excel or
    /// `PowerPoint` file, or an `OpenDocument`), as `LibreOffice` draws them in
    /// its sandbox ([`crate::thumbnails::documents`]); without
    /// `LibreOffice`, [`NO_PREVIEW`] under the item's `Art`, its icon.
    Document(PreviewFile, Art),
    /// What the archive at `uri` holds, folder by folder (#93); its icon,
    /// the item's `Art`, while it is read or when it cannot be.
    Archive(PreviewFile, Art),
    /// The details pane's own preview: the player of an audio or video
    /// file, as the Preview pane showed it before.
    Media,
    /// A file a cloud client keeps online only (DEV-016), whose page
    /// would read and so download it: "Available when online" under its
    /// icon, with "Download and preview", which downloads it and then shows
    /// its page. Nothing is read before.
    OnlineOnly(OnlineOnly),
}

impl PreviewPage {
    /// Whether the Details pane shows this page in place of its art with
    /// a full preview on: a text, a formatted Markdown file, a PDF's or an office document's pages, an
    /// archive's list, and the page of a file kept online only, with its "Download and
    /// preview". A picture and a recording keep the pane's own preview,
    /// and a message its art.
    pub(in crate::window) fn fills_details_preview(&self) -> bool {
        matches!(
            self,
            Self::Text(_)
                | Self::RichText(_)
                | Self::Markdown(_)
                | Self::Pdf(_)
                | Self::Document(..)
                | Self::Archive(..)
                | Self::OnlineOnly(_)
        )
    }

    /// Whether `other` is this page of the same file, perhaps of another
    /// version of it: a file changed on disk.
    pub(in crate::window) fn is_page_of_same_file(&self, other: &Self) -> bool {
        match (self, other) {
            // A Markdown file's text is another view of it.
            (Self::Text(one) | Self::Markdown(one), Self::Text(other) | Self::Markdown(other))
            | (Self::RichText(one), Self::RichText(other))
            | (Self::Picture(one), Self::Picture(other))
            | (Self::Pdf(one), Self::Pdf(other))
            | (Self::Document(one, _), Self::Document(other, _)) => one.uri == other.uri,
            _ => self == other,
        }
    }
}

/// A file kept online only, as the Preview pane shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::window) struct OnlineOnly {
    /// The file.
    pub uri: String,
    /// Its icon.
    pub art: Art,
    /// The page shown once it is downloaded.
    pub page: Box<PreviewPage>,
}

/// The file a page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::window) struct PreviewFile {
    /// The file.
    pub uri: String,
    /// When it was changed, so a changed file is read again.
    pub modified: Option<u64>,
    /// Its size as listed, so a file replaced with one of another size
    /// in the same second, or with its time kept, is too.
    pub size: Option<u64>,
    /// Network previews are off: the file is read only once the file
    /// system it is really on (after its links) is found to be no network
    /// one, as its thumbnail is (VIEW-058). That is asked off the main
    /// thread, where a server that does not answer holds nothing up.
    pub local_only: bool,
}

/// What [`preview_page`] reads besides the selection.
#[expect(clippy::struct_excessive_bools, reason = "each flag is a rule of its own")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) struct PreviewRules {
    /// The folder or the selected item is on a network share, a phone or
    /// a camera, by its location: a recent item or a search result is
    /// judged by its own.
    pub remote: bool,
    /// The user lets such folders show previews (Settings' network
    /// previews, which thumbnails follow too).
    pub remote_previews: bool,
    /// The panes list what an archive holds (Settings' "Archive contents"),
    /// which Windows' do not.
    pub archive_contents: bool,
    /// Markdown files show formatted (Settings' "Markdown previews", or
    /// Quick preview's own switch), which Windows' do not.
    pub markdown_formatted: bool,
}

/// What the Preview pane shows for `selection`: a file a cloud client
/// keeps online only that has a page of its own waits for the user to
/// download it ([`PreviewPage::OnlineOnly`]).
pub(in crate::window) fn preview_page(selection: &[FileItem], rules: PreviewRules) -> PreviewPage {
    let page = contents_page(selection, rules);
    match selection {
        [item]
            if !matches!(page, PreviewPage::Message(_))
                && crate::online_only::is_online_only(item.entry()) =>
        {
            PreviewPage::OnlineOnly(OnlineOnly {
                uri: item.entry().item_uri().to_owned(),
                art: Art::for_entry(item.entry()),
                page: Box::new(page),
            })
        }
        _ => page,
    }
}

/// The page of `selection`'s contents.
fn contents_page(selection: &[FileItem], rules: PreviewRules) -> PreviewPage {
    let item = match selection {
        [] => return PreviewPage::Message(SELECT_A_FILE),
        [item] => item,
        _ => return PreviewPage::Message(NO_PREVIEW),
    };
    let entry = item.entry();
    if entry.is_dir || entry.is_virtual || (rules.remote && !rules.remote_previews) {
        return PreviewPage::Message(NO_PREVIEW);
    }
    // A Recent files row stands for a file elsewhere, which is the one
    // read, judged by its own location too.
    let uri = entry.meta.recent_target.as_deref().unwrap_or(&entry.uri);
    if is_smb_location(uri) && !rules.remote_previews {
        return PreviewPage::Message(NO_PREVIEW);
    }
    // A file of this computer is read through its path; one on an SMB
    // share through the path of a kernel mount or GVfs's FUSE export,
    // found off the main thread when it is read. An archive's member or
    // a phone's file has none and is not read.
    if gio::File::for_uri(uri).path().is_none() && !is_smb_location(uri) {
        return PreviewPage::Message(NO_PREVIEW);
    }
    let content_type = entry.content_type.as_deref().unwrap_or_default();
    let kind = content_type.split('/').next().unwrap_or_default();
    let file = PreviewFile {
        uri: uri.to_owned(),
        modified: entry.modified.and_then(|seconds| u64::try_from(seconds).ok()),
        size: entry.size,
        local_only: !rules.remote_previews,
    };
    if is_rich_text(content_type, &entry.name) {
        PreviewPage::RichText(file)
    } else if crate::thumbnails::documents::has_document_extension(&entry.name) {
        // Before text: an `.xls` or `.doc` exported as HTML or XML, which
        // the system may name as text, shows as the document it is.
        PreviewPage::Document(file, Art::for_entry(entry))
    } else if rules.markdown_formatted && is_markdown(&entry.name) {
        PreviewPage::Markdown(file)
    } else if is_text(content_type, &entry.name) {
        PreviewPage::Text(file)
    } else if kind == "image" {
        PreviewPage::Picture(file)
    } else if content_type == "application/pdf" || extension_of(&entry.name) == "pdf" {
        PreviewPage::Pdf(file)
    } else if crate::thumbnails::documents::is_document(content_type, &entry.name) {
        PreviewPage::Document(file, Art::for_entry(entry))
    } else if kind == "audio" || kind == "video" {
        PreviewPage::Media
    } else if rules.archive_contents
        && ox_core::archive::is_supported_archive(&entry.name, entry.content_type.as_deref())
    {
        PreviewPage::Archive(file, Art::for_entry(entry))
    } else {
        PreviewPage::Message(NO_PREVIEW)
    }
}

/// The lower-case extension of the file name `name`, or nothing.
fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Whether the file named `name` is a Markdown file, by its extension.
pub(in crate::window) fn is_markdown(name: &str) -> bool {
    matches!(extension_of(name).as_str(), "md" | "markdown")
}

/// Whether a file of `content_type` named `name` is a Rich Text Format
/// document, whose text is shown without its markup. The system makes
/// RTF a kind of plain text, so this is asked first.
fn is_rich_text(content_type: &str, name: &str) -> bool {
    matches!(content_type, "application/rtf" | "text/rtf") || extension_of(name) == "rtf"
}

/// Whether a file of `content_type` named `name` is shown as text: a
/// picture's type wins, so an SVG is drawn as Windows' pane draws it.
fn is_text(content_type: &str, name: &str) -> bool {
    if content_type.starts_with("image/") {
        return false;
    }
    let by_type = TEXT_TYPES.contains(&content_type)
        || (!content_type.is_empty() && gio::content_type_is_a(content_type, "text/plain"));
    by_type || TEXT_EXTENSIONS.contains(&extension_of(name).as_str())
}

/// The text the Preview pane shows for `bytes`, the first bytes of a file
/// (`truncated` when the file goes on), or `None` for a binary file
/// ([`decoded_text`]).
pub(in crate::window) fn decode_text(bytes: &[u8], truncated: bool) -> Option<String> {
    decoded_text(bytes, truncated).map(|text| shown_text(&text))
}

/// `bytes`, the first bytes of a file (`truncated` when the file goes
/// on), as text, or `None` for a binary file: one with a NUL byte, or with
/// more than one byte in [`BINARY_SHARE`] that is no text or a control
/// character. A byte-order mark picks UTF-16 or is dropped. Without one,
/// text whose characters beyond ASCII are mostly no UTF-8 is read as
/// Windows-1252, as Excel still saves CSV files in Western Europe;
/// otherwise a character cut by the limit is left out and a few invalid
/// bytes show as replacement characters.
pub(in crate::window) fn decoded_text(bytes: &[u8], truncated: bool) -> Option<String> {
    let text = if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        utf16(rest, u16::from_le_bytes)
    } else if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        utf16(rest, u16::from_be_bytes)
    } else if let Some(rest) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        utf8(rest, truncated)?
    } else {
        unmarked(bytes, truncated)?
    };
    let controls = text.chars().filter(|&c| is_binary_control(c)).count();
    if text.contains('\0') || controls * BINARY_SHARE > text.chars().count().max(1) {
        return None;
    }
    Some(text)
}

/// `text` as the pane shows it: long lines broken and only the first
/// [`LINE_COUNT_LIMIT`] lines.
pub(in crate::window) fn shown_text(text: &str) -> String {
    first_lines(&break_long_lines(text))
}

/// Reads `bytes` as the Preview pane reads a text file's start, cut short
/// or whole, for the fuzz targets.
#[cfg(feature = "fuzzing")]
pub(crate) fn fuzz_text(bytes: &[u8]) {
    let _ = decode_text(bytes, true);
    let _ = decode_text(bytes, false);
}

/// The first [`LINE_COUNT_LIMIT`] lines of `text`.
fn first_lines(text: &str) -> String {
    match text.match_indices('\n').nth(LINE_COUNT_LIMIT - 1) {
        Some((end, _)) => text[..=end].to_owned(),
        None => text.to_owned(),
    }
}

/// `bytes` as UTF-16 code units made by `unit`, with a dangling byte or
/// surrogate dropped and unpaired ones replaced.
fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]]));
    char::decode_utf16(units)
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

/// `bytes`, with no byte-order mark, as UTF-8 or else as Windows-1252:
/// Windows-1252 when more of the characters beyond ASCII are invalid
/// UTF-8 than valid, so that a UTF-8 file with a broken byte stays UTF-8.
/// `None` with a NUL byte or too many invalid bytes.
fn unmarked(bytes: &[u8], truncated: bool) -> Option<String> {
    let read = read_utf8(bytes, truncated)?;
    if read.broken > read.beyond_ascii {
        if let Some(text) = windows_1252(bytes) {
            return Some(text);
        }
    }
    read.text_if_mostly_valid(bytes)
}

/// `bytes` in Windows-1252, through the system's converters; `None` when
/// they lack it or a byte is one Windows-1252 leaves unassigned.
fn windows_1252(bytes: &[u8]) -> Option<String> {
    let (converted, _) = gtk::glib::convert(bytes, "UTF-8", "CP1252").ok()?;
    String::from_utf8(converted.to_vec()).ok()
}

/// `bytes` as UTF-8, or `None` with too many invalid bytes or any NUL.
fn utf8(bytes: &[u8], truncated: bool) -> Option<String> {
    read_utf8(bytes, truncated)?.text_if_mostly_valid(bytes)
}

/// Bytes read as UTF-8 ([`read_utf8`]).
struct Utf8 {
    /// The text, with a replacement character for each invalid sequence.
    text: String,
    /// The invalid sequences.
    broken: usize,
    /// Their bytes.
    invalid: usize,
    /// The valid characters beyond ASCII.
    beyond_ascii: usize,
}

impl Utf8 {
    /// The text, or `None` with more than one invalid byte in
    /// [`BINARY_SHARE`] of `bytes`.
    fn text_if_mostly_valid(self, bytes: &[u8]) -> Option<String> {
        (self.invalid * BINARY_SHARE <= bytes.len().max(1)).then_some(self.text)
    }
}

/// `bytes` read as UTF-8, or `None` with a NUL byte. A character cut by
/// the limit (`truncated`) is left out.
fn read_utf8(bytes: &[u8], truncated: bool) -> Option<Utf8> {
    if bytes.contains(&0) {
        return None;
    }
    let mut text = String::with_capacity(bytes.len());
    let mut invalid = 0_usize;
    let mut broken_count = 0_usize;
    let mut beyond_ascii = 0_usize;
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        beyond_ascii += chunk.valid().chars().filter(|c| !c.is_ascii()).count();
        let broken = chunk.invalid();
        if broken.is_empty() {
            continue;
        }
        // The last character, cut by the limit, is no fault of the file.
        let is_end = std::ptr::eq(broken.as_ptr_range().end, bytes.as_ptr_range().end);
        if truncated && is_end && broken.len() < 4 {
            break;
        }
        invalid += broken.len();
        broken_count += 1;
        text.push(char::REPLACEMENT_CHARACTER);
    }
    Some(Utf8 {
        text,
        broken: broken_count,
        invalid,
        beyond_ascii,
    })
}

/// Whether `c` is a control character no text file holds: not a tab, a
/// line break, a form feed or an escape (a log's colors).
fn is_binary_control(c: char) -> bool {
    c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0c' | '\x1b')
}

/// `text` with every line longer than [`LINE_LIMIT`] characters broken
/// there.
fn break_long_lines(text: &str) -> String {
    if !text.lines().any(|line| line.len() > LINE_LIMIT) {
        return text.to_owned();
    }
    let mut broken = String::with_capacity(text.len() + text.len() / LINE_LIMIT);
    let mut run = 0_usize;
    for c in text.chars() {
        if c == '\n' {
            run = 0;
        } else if run == LINE_LIMIT {
            broken.push('\n');
            run = 0;
        }
        if c != '\n' {
            run += 1;
        }
        broken.push(c);
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{file_entry, folder_entry};

    const LOCAL: PreviewRules = PreviewRules {
        remote: false,
        remote_previews: false,
        archive_contents: true,
        markdown_formatted: true,
    };

    fn item(name: &str, content_type: &str) -> FileItem {
        let mut entry = file_entry(name);
        entry.content_type = Some(content_type.to_owned());
        FileItem::new(entry)
    }

    fn page_of(name: &str, content_type: &str) -> PreviewPage {
        preview_page(&[item(name, content_type)], LOCAL)
    }

    /// Text and source files show their text, pictures and PDFs their
    /// content, audio and video the player; anything else, a folder and
    /// several items say "No preview available.", and nothing selected
    /// "Select a file to preview.", as in Windows 11.
    ///
    /// parity: VIEW-070
    #[test]
    fn each_kind_of_selection_gets_windows_preview() {
        for (name, content_type) in [
            ("Notes.txt", "text/plain"),
            ("main.rs", "text/rust"),
            ("build.sh", "application/x-shellscript"),
            ("data.json", "application/json"),
            ("app.ts", "video/mp2t"),
            ("server.log", "application/octet-stream"),
        ] {
            assert!(
                matches!(page_of(name, content_type), PreviewPage::Text(_)),
                "{name}"
            );
        }
        assert!(matches!(
            page_of("Read me.md", "text/markdown"),
            PreviewPage::Markdown(_)
        ));
        assert!(matches!(
            page_of("Beach.jpg", "image/jpeg"),
            PreviewPage::Picture(_)
        ));
        assert!(matches!(
            page_of("Report.pdf", "application/pdf"),
            PreviewPage::Pdf(_)
        ));
        assert_eq!(page_of("Song.mp3", "audio/mpeg"), PreviewPage::Media);
        assert_eq!(page_of("Clip.mp4", "video/mp4"), PreviewPage::Media);
        assert_eq!(
            page_of("setup.exe", "application/x-msdownload"),
            PreviewPage::Message(NO_PREVIEW)
        );
        // An `.xls` or `.doc` a site exported as HTML or XML, which the
        // system names as text, shows as the document LibreOffice draws.
        for (name, content_type) in [
            ("Budget.xls", "text/html"),
            ("Letter.doc", "application/xml"),
            ("Survey.xls", "text/plain"),
        ] {
            assert!(
                matches!(page_of(name, content_type), PreviewPage::Document(..)),
                "{name}"
            );
        }
        let folder = FileItem::new(folder_entry("Projects"));
        assert_eq!(preview_page(&[folder], LOCAL), PreviewPage::Message(NO_PREVIEW));
        let two = [item("a.txt", "text/plain"), item("b.txt", "text/plain")];
        assert_eq!(preview_page(&two, LOCAL), PreviewPage::Message(NO_PREVIEW));
        assert_eq!(preview_page(&[], LOCAL), PreviewPage::Message(SELECT_A_FILE));
    }

    /// Every kind of archive lists its contents with "Archive contents"
    /// on, and none with it off, as in Windows 11.
    ///
    /// parity: PROP-045
    #[test]
    fn an_archive_lists_its_contents_unless_settings_say_not() {
        let off = PreviewRules {
            archive_contents: false,
            ..LOCAL
        };
        for (name, content_type) in [
            ("Bundle.zip", "application/zip"),
            ("Bundle.7z", "application/x-7z-compressed"),
            ("Bundle.rar", "application/vnd.rar"),
            ("Bundle.tar.xz", "application/x-xz-compressed-tar"),
            ("Disc.iso", "application/vnd.efi.iso"),
        ] {
            let listed = page_of(name, content_type);
            assert!(matches!(listed, PreviewPage::Archive(..)), "{name}: {listed:?}");
            assert_eq!(
                preview_page(&[item(name, content_type)], off),
                PreviewPage::Message(NO_PREVIEW)
            );
        }
    }

    /// A share's file is read only while network previews are on, as its
    /// thumbnail is.
    ///
    /// parity: VIEW-070
    #[test]
    fn a_network_file_follows_the_network_previews_setting() {
        let notes = [item("Notes.txt", "text/plain")];
        let off = PreviewRules {
            remote: true,
            remote_previews: false,
            archive_contents: true,
            markdown_formatted: true,
        };
        assert_eq!(preview_page(&notes, off), PreviewPage::Message(NO_PREVIEW));
        let on = PreviewRules {
            remote_previews: true,
            archive_contents: true,
            ..off
        };
        assert!(matches!(preview_page(&notes, on), PreviewPage::Text(_)));
    }

    /// A Recent files row previews the file it stands for, judged by that
    /// file's own type and location.
    ///
    /// parity: VIEW-070
    #[test]
    fn a_recent_row_previews_the_file_it_stands_for() {
        let mut entry = file_entry("Notes.txt");
        entry.uri = "recent:///4f0c1a".to_owned();
        entry.content_type = Some("text/plain".to_owned());
        entry.meta.recent_target = Some("file:///tmp/ox-test/Notes.txt".to_owned());
        let PreviewPage::Text(file) = preview_page(&[FileItem::new(entry)], LOCAL) else {
            panic!("the target's text");
        };
        assert_eq!(file.uri, "file:///tmp/ox-test/Notes.txt");
    }

    /// A file browsed on an SMB share is previewed with network previews
    /// on, its local path (a CIFS mount or `GVfs`'s FUSE export) found off
    /// the main thread when it is read, and never with them off.
    ///
    /// parity: VIEW-070
    #[test]
    fn an_smb_file_is_previewed_only_with_network_previews_on() {
        let mut entry = file_entry("Notes.txt");
        entry.uri = "smb://studio-nas/projects/Notes.txt".to_owned();
        entry.content_type = Some("text/plain".to_owned());
        let notes = [FileItem::new(entry)];
        let on = PreviewRules {
            remote: true,
            remote_previews: true,
            archive_contents: true,
            markdown_formatted: true,
        };
        let PreviewPage::Text(file) = preview_page(&notes, on) else {
            panic!("the share's text");
        };
        assert_eq!(file.uri, "smb://studio-nas/projects/Notes.txt");
        let off = PreviewRules {
            remote_previews: false,
            archive_contents: true,
            markdown_formatted: true,
            ..on
        };
        assert_eq!(preview_page(&notes, off), PreviewPage::Message(NO_PREVIEW));
        let mut member = file_entry("inside.txt");
        member.uri = "archive://file%3A%2F%2F%2Ftmp%2Fa.zip/inside.txt".to_owned();
        member.content_type = Some("text/plain".to_owned());
        assert_eq!(
            preview_page(&[FileItem::new(member)], on),
            PreviewPage::Message(NO_PREVIEW),
            "a location without a file of its own is not read"
        );
    }

    /// parity: VIEW-070
    #[test]
    fn text_is_decoded_and_binary_refused() {
        assert_eq!(
            decode_text(b"hello\nworld\n", false).as_deref(),
            Some("hello\nworld\n")
        );
        assert_eq!(decode_text(b"\xef\xbb\xbfbom", false).as_deref(), Some("bom"));
        assert_eq!(decode_text(b"\xff\xfeh\0i\0", false).as_deref(), Some("hi"));
        assert_eq!(decode_text(b"\xfe\xff\0h\0i", false).as_deref(), Some("hi"));
        assert_eq!(decode_text(b"MZ\x90\0\x03\0\0\0", false), None, "a NUL byte");
        let mostly_invalid = [0xc3_u8, 0x28, 0xa0, 0xa1, 0xff, 0xfe, 0x80, 0x81];
        assert_eq!(decode_text(&mostly_invalid, false), None);
        let mut cafe = "café ".repeat(100).into_bytes();
        assert!(decode_text(&cafe, false).is_some());
        // Cut inside the last é: the half character is dropped quietly.
        cafe.truncate(cafe.len() - 2);
        let text = decode_text(&cafe, true).expect("text");
        assert!(text.ends_with("caf"), "{:?}", &text[text.len() - 8..]);
        assert!(!text.contains(char::REPLACEMENT_CHARACTER));
        let one_slip = [&"é".repeat(100).into_bytes()[..], b"\xe9", &b"y".repeat(200)[..]].concat();
        assert!(decode_text(&one_slip, false).is_some_and(|t| t.contains('\u{fffd}')));
        let controls = "\x01\x02\x03\x04".repeat(10);
        assert_eq!(decode_text(controls.as_bytes(), false), None);
        assert!(decode_text(b"\x1b[31mred\x1b[0m\tok\r\n", false).is_some());
    }

    /// Text with no byte-order mark that is no UTF-8 is read as
    /// Windows-1252, as Excel saves CSV files in German; UTF-8 cut by the
    /// limit or with a broken byte stays UTF-8.
    ///
    /// parity: VIEW-070
    #[test]
    fn windows_1252_text_is_read_and_utf8_stays_utf8() {
        let words = "Ort;Grösse;Preis\nZürich;Straße;12 € „gut“ ‘so’\n";
        let (ansi, _) = gtk::glib::convert(words.as_bytes(), "CP1252", "UTF-8").expect("Windows-1252");
        assert_eq!(decoded_text(&ansi, false).as_deref(), Some(words));
        assert_eq!(
            decoded_text(&ansi, true).as_deref(),
            Some(words),
            "cut after a line"
        );
        assert_eq!(
            decoded_text(b"Z\xfcrich\n", false).as_deref(),
            Some("Zürich\n"),
            "one byte beyond ASCII"
        );

        let long = words.repeat(40);
        let euro = long.rfind('€').expect("a euro sign");
        let cut = &long.as_bytes()[..=euro];
        let text = decoded_text(cut, true).expect("text");
        assert_eq!(text, long[..euro], "the cut euro sign is left out");

        let slip = [long.as_bytes(), b"\xfc", words.as_bytes()].concat();
        let text = decoded_text(&slip, false).expect("text");
        assert_eq!(text, format!("{long}\u{fffd}{words}"), "one broken byte");

        let unassigned = [&ansi[..], b"\x81\x8d\x8f\x90\x9d"].concat();
        assert_eq!(
            decoded_text(&unassigned, false),
            None,
            "bytes Windows-1252 leaves unassigned"
        );
    }

    /// parity: VIEW-070
    #[test]
    fn a_very_long_line_is_broken_into_paragraphs() {
        let long = "a".repeat(LINE_LIMIT * 2 + 5);
        let text = decode_text(long.as_bytes(), false).expect("text");
        let lines: Vec<usize> = text.lines().map(str::len).collect();
        assert_eq!(lines, [LINE_LIMIT, LINE_LIMIT, 5]);
        assert_eq!(break_long_lines("short\nlines"), "short\nlines");
    }

    /// A file of many short lines shows its first ones only.
    ///
    /// parity: VIEW-070
    #[test]
    fn only_the_first_lines_are_shown() {
        let many = "x\n".repeat(LINE_COUNT_LIMIT + 10);
        let text = decode_text(many.as_bytes(), false).expect("text");
        assert_eq!(text.lines().count(), LINE_COUNT_LIMIT);
        assert!(text.ends_with('\n'));
        assert_eq!(first_lines("a\nb"), "a\nb");
    }

    /// A file a cloud client keeps online only that has a page waits for
    /// the user to download it, whatever its kind; one whose contents are
    /// here, and one of a type with no preview, keep their pages, and one
    /// downloaded in this run shows its page at once.
    ///
    /// parity: DEV-016
    #[test]
    fn a_file_kept_online_only_waits_to_be_downloaded() {
        use ox_core::cloud_files::{Availability, CloudState, Pin};

        let in_cloud = |name: &str, content_type: &str, availability| {
            let mut entry = file_entry(name);
            entry.uri = format!("file:///tmp/ox-test/Cloud/{name}");
            entry.content_type = Some(content_type.to_owned());
            entry.meta.cloud = Some(CloudState {
                availability,
                pin: Pin::Unspecified,
            });
            FileItem::new(entry)
        };
        for (name, content_type) in [
            ("Notes.txt", "text/plain"),
            ("Beach.jpg", "image/jpeg"),
            ("Report.pdf", "application/pdf"),
            ("Song.mp3", "audio/mpeg"),
            ("Bundle.zip", "application/zip"),
            (
                "Letter.docx",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ),
        ] {
            for availability in [
                Availability::OnlineOnly,
                Availability::Downloading,
                Availability::Unknown,
            ] {
                let item = in_cloud(name, content_type, availability);
                let PreviewPage::OnlineOnly(online) = preview_page(std::slice::from_ref(&item), LOCAL) else {
                    panic!("{name} waits to be downloaded");
                };
                assert_eq!(online.uri, format!("file:///tmp/ox-test/Cloud/{name}"));
                assert!(!matches!(*online.page, PreviewPage::Message(_)), "{name}");
            }
            let here = in_cloud(name, content_type, Availability::Local);
            assert!(!matches!(
                preview_page(&[here], LOCAL),
                PreviewPage::OnlineOnly(..)
            ));
        }
        let setup = in_cloud("setup.exe", "application/x-msdownload", Availability::OnlineOnly);
        assert_eq!(preview_page(&[setup], LOCAL), PreviewPage::Message(NO_PREVIEW));

        let notes = in_cloud("Notes.txt", "text/plain", Availability::OnlineOnly);
        crate::online_only::note_downloaded(&notes.entry().uri);
        let page = preview_page(std::slice::from_ref(&notes), LOCAL);
        crate::online_only::forget_downloads();
        assert!(matches!(page, PreviewPage::Text(_)), "downloaded: {page:?}");
    }

    /// With network previews off a file is checked for a network file
    /// system before it is read; with them on it is not.
    ///
    /// parity: VIEW-070
    #[test]
    fn a_local_files_page_asks_for_its_file_system_with_network_previews_off() {
        let PreviewPage::Text(file) = page_of("Notes.txt", "text/plain") else {
            panic!("text");
        };
        assert!(file.local_only);
        let on = PreviewRules {
            remote: false,
            remote_previews: true,
            archive_contents: true,
            markdown_formatted: true,
        };
        let PreviewPage::Text(file) = preview_page(&[item("Notes.txt", "text/plain")], on) else {
            panic!("text");
        };
        assert!(!file.local_only);
    }
}
