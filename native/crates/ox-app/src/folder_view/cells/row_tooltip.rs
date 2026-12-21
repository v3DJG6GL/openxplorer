// SPDX-License-Identifier: AGPL-3.0-only
//! The tooltip of an item: Windows Explorer's infotip (a file's type, size
//! and date modified, a picture's lines of Windows' `InfoTip` for its type,
//! such as a photo's item type, date taken, dimensions and size, a
//! folder's date created, size, first folders and first files), or its
//! full path while searching. A folder's contents
//! ([`super::folder_summary`]) and a picture's header (Content's reader,
//! [`super::FileCell`]) are read off the main thread.
//!
//! Ports `row.title=state.query?displayUri(e.uri):e.name` of `renderRows`
//! in `v2.0.0:desktop/ui/app.js` (VIEW-001, VIEW-042), with Explorer's
//! infotip in place of a name the row already shows: it shows over the
//! item itself (its icon and name, or its tile), under the full name when
//! that is cut short, and the other columns show their own tooltips, or
//! their full text when it is cut short. GTK reuses cells for other items, so the
//! text is worked out when the tooltip is asked for, from the item the
//! cell shows then and whether the window searches then.

use std::rc::Rc;

use gtk::prelude::*;
use ox_core::format;
use ox_core::i18n::format_message;
use ox_core::search::display_path;

use super::folder_summary::{summary_or_read, FolderSummary};
use super::{is_picture, CellOwners, FileCell, PictureHeader};
use crate::folder_view::item::FileItem;

/// What the tooltip of every item names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RowTooltip {
    /// The item's infotip, while a folder is listed.
    #[default]
    Name,
    /// The item's full display path, while the window searches, so a
    /// result is told apart from others of the same name.
    FullPath,
    /// Nothing but a name cut short, while a folder is listed with Folder
    /// Options' "Show pop-up description for folder and desktop items"
    /// off.
    NameOnly,
}

impl RowTooltip {
    /// The tooltip of the item `item`, if it has one.
    pub(crate) fn text(self, item: &FileItem) -> Option<String> {
        self.text_with(item, None)
    }

    /// [`Self::text`], the infotip with what was `read` off the main
    /// thread.
    fn text_with(self, item: &FileItem, read: Option<&ReadInfo>) -> Option<String> {
        match self {
            RowTooltip::Name => infotip(item, read),
            RowTooltip::FullPath => Some(display_path(&item.entry().uri)),
            RowTooltip::NameOnly => None,
        }
    }
}

/// What an item's infotip shows once it is read off the main thread.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ReadInfo {
    /// What a folder holds.
    Folder(FolderSummary),
    /// What a picture's header says.
    Picture(PictureHeader),
}

/// A line of a file's infotip, each a property of Windows' `InfoTip` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InfoLine {
    /// "Type:", `System.ItemTypeText`.
    Type,
    /// "Item type:", `System.ItemType`, which pictures list.
    ItemType,
    /// "Date taken:", `System.Photo.DateTaken`.
    DateTaken,
    /// "Tags:", `System.Keywords`.
    Tags,
    /// "Rating:", `System.Rating`.
    Rating,
    /// "Dimensions:", `System.Image.Dimensions`.
    Dimensions,
    /// "Size:", `System.Size`.
    Size,
    /// "Title:", `System.Title`.
    Title,
    /// "Date modified:", `System.DateModified`.
    DateModified,
}

/// Every file's infotip, Windows' fallback (`HKCR\*`):
/// `prop:System.ItemTypeText;System.Size;System.DateModified`.
const FILE_INFOTIP: [InfoLine; 3] = [InfoLine::Type, InfoLine::Size, InfoLine::DateModified];

/// A photo's infotip, as `HKCR\SystemFileAssociations\.jpg` lists it on
/// Windows 10 and 11 (and `.tif`'s on Windows 7):
/// `prop:System.ItemType;System.Photo.DateTaken;System.Keywords;
/// *System.Photo.PeopleNames;System.Rating;*System.Image.Dimensions;
/// *System.Size;System.Title`. People is left out: it is read from XMP
/// regions, which nothing here reads.
const PHOTO_INFOTIP: [InfoLine; 7] = [
    InfoLine::ItemType,
    InfoLine::DateTaken,
    InfoLine::Tags,
    InfoLine::Rating,
    InfoLine::Dimensions,
    InfoLine::Size,
    InfoLine::Title,
];

/// A PNG's infotip, as `HKCR\SystemFileAssociations\.png` lists it in
/// Windows 7's defaults:
/// `prop:System.ItemType;System.Photo.DateTaken;*System.Image.Dimensions;
/// *System.Size`.
const PNG_INFOTIP: [InfoLine; 4] = [
    InfoLine::ItemType,
    InfoLine::DateTaken,
    InfoLine::Dimensions,
    InfoLine::Size,
];

/// A bitmap's infotip, as `HKCR\SystemFileAssociations\.gif` (`.bmp`,
/// `.dib`, `.ico`, `.rle`) lists it in Windows 7's defaults:
/// `prop:System.ItemType;*System.DateModified;*System.Image.Dimensions;
/// *System.Size`.
const BITMAP_INFOTIP: [InfoLine; 4] = [
    InfoLine::ItemType,
    InfoLine::DateModified,
    InfoLine::Dimensions,
    InfoLine::Size,
];

/// The lines of Windows' own `InfoTip` for the picture `item`, by its
/// extension; `None` for any other file, and a picture of a type whose
/// `InfoTip` is not known here, which keep every file's.
fn picture_infotip(item: &FileItem) -> Option<&'static [InfoLine]> {
    if !is_picture(item) {
        return None;
    }
    let extension = ox_core::entry::known_extension(&item.entry().name)?.to_ascii_lowercase();
    match extension.as_str() {
        ".jpg" | ".jpeg" | ".jpe" | ".jfif" | ".tif" | ".tiff" => Some(&PHOTO_INFOTIP),
        ".png" => Some(&PNG_INFOTIP),
        ".bmp" | ".dib" | ".gif" | ".ico" | ".rle" => Some(&BITMAP_INFOTIP),
        _ => None,
    }
}

/// Explorer's infotip for `item`: for a file every file's lines, or once
/// its picture's header is `read`, the lines of Windows' `InfoTip` for its
/// type ([`picture_infotip`]); for a folder "Date created" then what it
/// holds. Each line shows only when known; none when nothing is, as
/// Explorer shows none then.
fn infotip(item: &FileItem, read: Option<&ReadInfo>) -> Option<String> {
    let entry = item.entry();
    let mut lines = Vec::new();
    if entry.is_dir {
        if let Some(created) = entry.meta.created {
            let date = format::date_short_time_text(Some(created));
            lines.push(format_message("Date created: {date}", &[("date", &date)]));
        }
        if let Some(ReadInfo::Folder(summary)) = read {
            lines.extend(summary.lines());
        }
    } else {
        let header = match read {
            Some(ReadInfo::Picture(header)) => Some(header),
            _ => None,
        };
        let shown = header.and(picture_infotip(item)).unwrap_or(&FILE_INFOTIP);
        lines.extend(shown.iter().filter_map(|&line| file_line(line, item, header)));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The `line` of the infotip of the file `item`, with what its picture
/// `header` says; `None` when it is not known or empty.
fn file_line(line: InfoLine, item: &FileItem, header: Option<&PictureHeader>) -> Option<String> {
    let entry = item.entry();
    let type_label = || Some(entry.type_label.as_str()).filter(|label| !label.is_empty());
    Some(match line {
        InfoLine::Type => format_message("Type: {type}", &[("type", type_label()?)]),
        InfoLine::ItemType => format_message("Item type: {type}", &[("type", type_label()?)]),
        InfoLine::DateTaken => {
            let date = format::date_short_time_text(Some(header?.taken?));
            format_message("Date taken: {date}", &[("date", &date)])
        }
        InfoLine::Tags => format_message("Tags: {tags}", &[("tags", header?.tags.as_deref()?)]),
        InfoLine::Rating => {
            let rating = crate::properties::stars_text(header?.rating?);
            format_message("Rating: {rating}", &[("rating", &rating)])
        }
        InfoLine::Dimensions => {
            let (width, height) = header?.dimensions;
            let dimensions = format!("{width} x {height}");
            format_message("Dimensions: {dimensions}", &[("dimensions", &dimensions)])
        }
        InfoLine::Size => {
            let size = format::short_size(item.file_size()?);
            format_message("Size: {size}", &[("size", &size)])
        }
        InfoLine::Title => format_message("Title: {title}", &[("title", header?.title.as_deref()?)]),
        InfoLine::DateModified => {
            entry.modified?;
            let date = format::date_short_time_text(entry.modified);
            format_message("Date modified: {date}", &[("date", &date)])
        }
    })
}

/// What a screen reader hears after a tile's name: its type, then its
/// infotip ("Type: Text Document, Size: 1 KB, Date modified: ..."). A
/// folder's infotip names no type, so "Type: File folder" comes first.
pub(crate) fn spoken_infotip(item: &FileItem) -> String {
    let entry = item.entry();
    let mut parts = Vec::new();
    if entry.is_dir && !entry.type_label.is_empty() {
        parts.push(format_message("Type: {type}", &[("type", &entry.type_label)]));
    }
    parts.extend(
        infotip(item, None)
            .into_iter()
            .flat_map(|tip| tip.lines().map(str::to_owned).collect::<Vec<_>>()),
    );
    parts.join(", ")
}

/// A cell's own tooltip for `item`, which takes the place of the row's,
/// or `None` to show the row's.
pub(crate) type CellTooltip = fn(&FileItem) -> Option<String>;

/// Which cell of a row a tooltip is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TooltipCell {
    /// The item itself: its icon and name, or its tile. It shows the
    /// infotip.
    Item,
    /// Another column, which shows its own tooltip, its full text when that
    /// is cut short, or the full path while searching.
    Column,
}

/// Gives `cell`, one of the cells registered in `owners`, the tooltip
/// `own_tooltip` gives for its item, else what [`tooltip_text`] says.
pub(crate) fn show_row_tooltip(
    cell: &impl IsA<gtk::Widget>,
    owners: &Rc<CellOwners>,
    own_tooltip: CellTooltip,
    kind: TooltipCell,
) {
    let owners = Rc::clone(owners);
    cell.set_has_tooltip(true);
    cell.connect_query_tooltip(move |cell, _, _, _, tooltip| {
        let Some(item) = owners.item_of(cell) else {
            return false;
        };
        let cut_short = cut_short_text(cell.upcast_ref(), &owners.shown_name(&item));
        let row = match owners.row_tooltip() {
            RowTooltip::Name if owners.hides_infotips() => RowTooltip::NameOnly,
            row => row,
        };
        // A folder's contents and a picture's dimensions are read once,
        // off the main thread; the tooltip is asked for again when they
        // are.
        let read = (row == RowTooltip::Name && kind == TooltipCell::Item)
            .then(|| read_info(cell.upcast_ref(), &item))
            .flatten();
        let own = own_tooltip(&item);
        let Some(text) = tooltip_text(row, kind, &item, own, cut_short, read.as_ref()) else {
            return false;
        };
        tooltip.set_text(Some(&text));
        true
    });
}

/// What the infotip of `item`, shown in `cell`, shows that is read off
/// the main thread, if it is known yet: a folder's contents, or what a
/// picture's header says.
fn read_info(cell: &gtk::Widget, item: &FileItem) -> Option<ReadInfo> {
    let entry = item.entry();
    if entry.is_dir {
        return summary_or_read(&entry.uri, cell).map(ReadInfo::Folder);
    }
    // Only a picture whose type Windows lists its own lines for is read.
    let cell = cell
        .downcast_ref::<FileCell>()
        .filter(|_| picture_infotip(item).is_some())?;
    cell.picture_header_or_read(item, true).map(ReadInfo::Picture)
}

/// The tooltip of a `kind` cell showing `item`, or `None` for none: the
/// cell's `own` tooltip, else the full path while searching, else the
/// item's infotip (with what was `read` off the main thread) under its
/// full name when that is `cut_short`, or a column's full text when it is
/// `cut_short`, as Explorer shows them.
fn tooltip_text(
    row: RowTooltip,
    kind: TooltipCell,
    item: &FileItem,
    own: Option<String>,
    cut_short: Option<String>,
    read: Option<&ReadInfo>,
) -> Option<String> {
    if own.is_some() {
        return own;
    }
    match (row, kind) {
        (RowTooltip::FullPath, _) => row.text(item),
        (RowTooltip::Name | RowTooltip::NameOnly, TooltipCell::Item) => {
            match (cut_short, row.text_with(item, read)) {
                (Some(name), Some(tip)) => Some(format!("{name}\n{tip}")),
                (name, None) => name,
                (None, tip) => tip,
            }
        }
        (RowTooltip::Name | RowTooltip::NameOnly, TooltipCell::Column) => cut_short,
    }
}

/// The full text `cell` cuts short with an ellipsis, if it does: the
/// item's name as it shows (`shown_name`), or a column's text.
fn cut_short_text(cell: &gtk::Widget, shown_name: &str) -> Option<String> {
    if let Some(file_cell) = cell.downcast_ref::<super::FileCell>() {
        return file_cell.name_is_elided().then(|| shown_name.to_owned());
    }
    if let Some(text) = cell.downcast_ref::<gtk::Inscription>() {
        // An inscription keeps no layout to ask: its text is cut short
        // when it is wider than the cell.
        let shown = text.text()?.to_string();
        let (wide, _) = text.create_pango_layout(Some(&shown)).pixel_size();
        return (wide > text.width()).then_some(shown);
    }
    let label = cell.downcast_ref::<gtk::Label>()?;
    label.layout().is_ellipsized().then(|| label.text().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_view::cells::{CellLayout, PENDING_DIMENSIONS};
    use crate::test_support::harness::wait_until;
    use crate::test_support::pictures::{jpeg_sized, png_sized};
    use crate::test_support::{file_entry, folder_entry};

    /// A picture named `name` at `uri`, of `content_type` and the type
    /// named `type_label`, as a folder lists it.
    fn picture_item(name: &str, uri: &str, content_type: &str, type_label: &str) -> FileItem {
        let mut entry = file_entry(name);
        entry.uri = uri.to_owned();
        entry.content_type = Some(content_type.to_owned());
        entry.type_label = type_label.to_owned();
        entry.size = Some(2_048);
        entry.modified = Some(1_789_378_200);
        FileItem::new(entry)
    }

    /// The header of a picture whose `InfoTip` Windows lists, as read.
    fn read_header() -> ReadInfo {
        ReadInfo::Picture(PictureHeader {
            dimensions: (1920, 1080),
            taken: Some(1_766_570_400),
            tags: Some("harbour; boats".to_owned()),
            rating: Some(4),
            title: Some("Harbour at dusk".to_owned()),
        })
    }

    /// Once its header is read, a picture's infotip lists the lines of
    /// Windows' `InfoTip` for its type, in its order and with its labels: a
    /// photo's "Item type", "Date taken", "Tags", "Rating", "Dimensions",
    /// "Size" and "Title" (`.jpg`, `.tif`), a PNG's "Item type", "Date
    /// taken", "Dimensions" and "Size", a bitmap's "Item type", "Date
    /// modified", "Dimensions" and "Size" (`.gif`, `.bmp`, `.ico`). Until
    /// then, and for a picture of another type and any other file, every
    /// file's "Type", "Size" and "Date modified", as Windows' fallback.
    ///
    /// parity: VIEW-001
    #[test]
    fn a_pictures_infotip_lists_windows_lines_for_its_type() {
        let size = format::short_size(2_048);
        let modified = format::date_short_time_text(Some(1_789_378_200));
        let taken = format::date_short_time_text(Some(1_766_570_400));
        let header = read_header();
        let tip = |name: &str, content_type: &str, label: &str, read: Option<&ReadInfo>| {
            let uri = format!("file:///tmp/ox-test/{name}");
            RowTooltip::Name
                .text_with(&picture_item(name, &uri, content_type, label), read)
                .unwrap_or_default()
        };
        assert_eq!(
            tip("Harbour.JPG", "image/jpeg", "JPG File", Some(&header)),
            format!(
                "Item type: JPG File\nDate taken: {taken}\nTags: harbour; boats\nRating: 4 stars\n\
                 Dimensions: 1920 x 1080\nSize: {size}\nTitle: Harbour at dusk"
            )
        );
        let bare = ReadInfo::Picture(PictureHeader {
            dimensions: (1920, 1080),
            ..PictureHeader::default()
        });
        assert_eq!(
            tip("Harbour.tif", "image/tiff", "TIF File", Some(&bare)),
            format!("Item type: TIF File\nDimensions: 1920 x 1080\nSize: {size}"),
            "an empty property shows no line, as in Windows"
        );
        assert_eq!(
            tip("Harbour.png", "image/png", "PNG File", Some(&header)),
            format!("Item type: PNG File\nDate taken: {taken}\nDimensions: 1920 x 1080\nSize: {size}")
        );
        assert_eq!(
            tip("Harbour.gif", "image/gif", "GIF File", Some(&header)),
            format!("Item type: GIF File\nDate modified: {modified}\nDimensions: 1920 x 1080\nSize: {size}")
        );
        let every_file = |label: &str| format!("Type: {label}\nSize: {size}\nDate modified: {modified}");
        assert_eq!(
            tip("Harbour.png", "image/png", "PNG File", None),
            every_file("PNG File"),
            "not read, or no header found: every file's lines"
        );
        assert_eq!(
            tip("Harbour.webp", "image/webp", "WEBP File", Some(&header)),
            every_file("WEBP File"),
            "no InfoTip of Windows' own is known for it"
        );
        assert_eq!(
            tip("Notes 2.txt", "text/plain", "Text Document", None),
            every_file("Text Document"),
            "any other file as before"
        );
    }

    /// The EXIF of a fictional photo: its tags, a Windows title, four stars
    /// and when it was taken.
    fn tagged_exif() -> Vec<u8> {
        use exif::{Field, In, Tag, Value};
        let utf16 = |text: &str| {
            let mut bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            bytes.extend_from_slice(&[0, 0]);
            Value::Byte(bytes)
        };
        let fields = [
            (Tag(exif::Context::Tiff, 0x9c9b), utf16("Harbour at dusk")),
            (Tag(exif::Context::Tiff, 0x9c9e), utf16("harbour; boats")),
            (Tag(exif::Context::Tiff, 0x4746), Value::Short(vec![4])),
            (
                Tag::DateTimeOriginal,
                Value::Ascii(vec![b"2025:12:24 10:00:00".to_vec()]),
            ),
        ];
        let fields: Vec<Field> = fields
            .into_iter()
            .map(|(tag, value)| Field {
                tag,
                ifd_num: In::PRIMARY,
                value,
            })
            .collect();
        let mut writer = exif::experimental::Writer::new();
        for field in &fields {
            writer.push_field(field);
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, true).expect("the EXIF");
        tiff.into_inner()
    }

    /// A TIFF's own structure, `width` by `height` pixels, with no pixels:
    /// all its header says.
    fn bare_tiff(width: u32, height: u32) -> Vec<u8> {
        use exif::{Field, In, Tag, Value};
        let fields = [
            Field {
                tag: Tag::ImageWidth,
                ifd_num: In::PRIMARY,
                value: Value::Long(vec![width]),
            },
            Field {
                tag: Tag::ImageLength,
                ifd_num: In::PRIMARY,
                value: Value::Long(vec![height]),
            },
        ];
        let mut writer = exif::experimental::Writer::new();
        for field in &fields {
            writer.push_field(field);
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        writer.write(&mut tiff, true).expect("a TIFF");
        tiff.into_inner()
    }

    /// A TIFF's own tags give its size; a raw photo built on TIFF, whose
    /// tags there are a small preview's, gets none from them.
    ///
    /// parity: VIEW-001
    #[test]
    fn only_a_tiff_is_sized_by_its_own_tags() {
        use crate::folder_view::cells::picture_header_in;
        let tiff = bare_tiff(640, 480);
        assert_eq!(
            picture_header_in(&tiff, Some("image/tiff")).map(|header| header.dimensions),
            Some((640, 480))
        );
        for raw in ["image/x-adobe-dng", "image/x-nikon-nef"] {
            assert_eq!(picture_header_in(&tiff, Some(raw)), None, "{raw}");
        }
    }

    /// An icon whose first image is 256 pixels square, as its directory
    /// says it with 0, and whose second is 48.
    fn icon_256() -> Vec<u8> {
        let mut icon = vec![0, 0, 1, 0, 2, 0];
        icon.extend_from_slice(&[0, 0, 0, 0, 1, 0, 32, 0, 40, 0, 0, 0, 38, 0, 0, 0]);
        icon.extend_from_slice(&[48, 48, 0, 0, 1, 0, 32, 0, 40, 0, 0, 0, 78, 0, 0, 0]);
        icon.resize(118, 0);
        icon
    }

    /// The tooltip of a picture on this computer reads its header off the
    /// main thread, once however often it is asked for, with Content's
    /// reader: a PNG's and a JPEG's size, a photo's date taken, tags, rating
    /// and title from its EXIF, a TIFF's size from its own tags and an
    /// icon's from its directory. A file that is not such a picture, and a
    /// picture on a share, are never read.
    ///
    /// parity: VIEW-001
    #[gtk::test]
    fn a_pictures_tooltip_reads_its_header_only_on_this_computer() {
        use crate::media_details::tests::jpeg_with_exif;
        let folder = tempfile::tempdir().expect("a folder");
        let cell = FileCell::new(CellLayout::DetailsRow, 16);
        let read_of = |name: &str, bytes: &[u8], content_type: &str, label: &str| {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes).expect("a picture");
            let item = picture_item(name, &ox_core::location::file_uri(&path), content_type, label);
            cell.bind(&item);
            assert_eq!(read_info(cell.upcast_ref(), &item), None, "{name}: not read yet");
            for _ in 0..3 {
                assert_eq!(read_info(cell.upcast_ref(), &item), None, "{name}: still reading");
            }
            let key = (item.entry().uri.clone(), item.entry().modified);
            assert_eq!(
                PENDING_DIMENSIONS.with_borrow(|pending| pending.get(&key).map(|read| read.waiting.len())),
                Some(1),
                "{name}: one read, one waiting tooltip, however often it is asked for"
            );
            wait_until("the picture's header", || {
                read_info(cell.upcast_ref(), &item).is_some()
            });
            let read = read_info(cell.upcast_ref(), &item);
            (item, read)
        };
        for (name, bytes, content_type) in [
            ("Harbour.png", png_sized(1920, 1080, 0x0033_6699), "image/png"),
            ("Harbour.jpg", jpeg_sized(1920, 1080, 0x0033_6699), "image/jpeg"),
        ] {
            let (_, read) = read_of(name, &bytes, content_type, "PNG File");
            let Some(ReadInfo::Picture(header)) = read else {
                panic!("{name}: a header");
            };
            assert_eq!(header.dimensions, (1920, 1080), "{name}");
        }

        let (item, read) = read_of(
            "Pier.jpg",
            &jpeg_with_exif(64, 48, &tagged_exif()),
            "image/jpeg",
            "JPG File",
        );
        let taken = crate::media_details::NaiveDateTime::parse_exif("2025:12:24 10:00:00")
            .and_then(crate::media_details::NaiveDateTime::local_unix_seconds);
        assert_eq!(
            RowTooltip::Name.text_with(&item, read.as_ref()),
            Some(format!(
                "Item type: JPG File\nDate taken: {}\nTags: harbour; boats\nRating: 4 stars\n\
                 Dimensions: 64 x 48\nSize: {}\nTitle: Harbour at dusk",
                format::date_short_time_text(taken),
                format::short_size(2_048)
            ))
        );
        let (_, read) = read_of("Scan.tif", &bare_tiff(640, 480), "image/tiff", "TIF File");
        assert!(
            matches!(
                read,
                Some(ReadInfo::Picture(PictureHeader {
                    dimensions: (640, 480),
                    ..
                }))
            ),
            "{read:?}"
        );
        let (_, read) = read_of("App.ico", &icon_256(), "image/vnd.microsoft.icon", "ICO File");
        assert!(
            matches!(
                read,
                Some(ReadInfo::Picture(PictureHeader {
                    dimensions: (256, 256),
                    ..
                }))
            ),
            "{read:?}"
        );

        let not_read = |name: &str, uri: &str, content_type: &str| {
            let item = picture_item(name, uri, content_type, "File");
            cell.bind(&item);
            assert_eq!(read_info(cell.upcast_ref(), &item), None, "{name}");
            assert!(
                PENDING_DIMENSIONS.with_borrow(|pending| pending.keys().all(|(read, _)| read != uri)),
                "{name} is never read"
            );
        };
        let path = folder.path().join("Notes.txt");
        std::fs::write(&path, "fictional notes").expect("a file");
        not_read("Notes.txt", &ox_core::location::file_uri(&path), "text/plain");
        let path = folder.path().join("Harbour.webp");
        std::fs::write(&path, b"RIFF").expect("a file");
        not_read("Harbour.webp", &ox_core::location::file_uri(&path), "image/webp");
        not_read(
            "Harbour.png",
            "smb://example.invalid/Photos/Harbour.png",
            "image/png",
        );
    }

    /// Once a picture's header is read, its cell's tooltip is asked for
    /// again where the pointer rests, so a tooltip shown without it gains
    /// its lines without the pointer moving.
    ///
    /// parity: VIEW-001
    #[gtk::test]
    fn the_tooltip_is_asked_for_again_once_the_header_is_read() {
        use crate::test_support::pointer::{screen_point, Pointer};
        let mut pointer = Pointer::connect();
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("Harbour.png");
        std::fs::write(&path, png_sized(1920, 1080, 0x0033_6699)).expect("a picture");
        let item = picture_item(
            "Harbour.png",
            &ox_core::location::file_uri(&path),
            "image/png",
            "PNG File",
        );
        let cell = FileCell::new(CellLayout::DetailsRow, 16);
        cell.bind(&item);
        let asked = std::rc::Rc::new(std::cell::Cell::new(0_u32));
        cell.set_has_tooltip(true);
        cell.connect_query_tooltip({
            let asked = std::rc::Rc::clone(&asked);
            move |_, _, _, _, _| {
                asked.set(asked.get() + 1);
                false
            }
        });
        let window = gtk::Window::new();
        window.set_default_size(320, 80);
        window.set_child(Some(&cell));
        window.present();
        wait_until("the cell to show", || cell.is_mapped() && cell.width() > 0);
        let middle = (f64::from(cell.width()) / 2.0, f64::from(cell.height()) / 2.0);
        let (x, y) = screen_point(&mut pointer, &cell, middle, (200, 200));
        pointer.move_to(x, y);
        // GTK's own tooltip wait after the move passes first.
        crate::test_support::harness::wait_for(std::time::Duration::from_millis(1500));
        let before = asked.get();

        assert_eq!(read_info(cell.upcast_ref(), &item), None, "not read yet");
        wait_until("the tooltip to be asked for again", || asked.get() > before);
        assert!(
            read_info(cell.upcast_ref(), &item).is_some(),
            "the header is read"
        );
        window.destroy();
    }

    /// The infotip writes a size as the status bar and the details pane
    /// do, "4.38 KB" for 4,486 bytes, and one byte in the singular.
    ///
    /// parity: VIEW-001
    #[test]
    fn the_infotip_size_reads_as_the_status_bar_writes_it() {
        let size_line = |bytes| {
            let mut entry = file_entry("Notes 2.txt");
            entry.size = Some(bytes);
            let tooltip = RowTooltip::default()
                .text(&FileItem::new(entry))
                .unwrap_or_default();
            tooltip
                .lines()
                .find(|line| line.starts_with("Size:"))
                .map(str::to_owned)
        };
        assert_eq!(size_line(4_486).as_deref(), Some("Size: 4.38\u{a0}KB"));
        assert_eq!(size_line(1).as_deref(), Some("Size: 1\u{a0}byte"));
        assert_eq!(size_line(912).as_deref(), Some("Size: 912\u{a0}bytes"));
    }

    /// An item's tooltip is Explorer's infotip, with only what is known,
    /// or its full path while searching.
    ///
    /// parity: VIEW-001, VIEW-041, VIEW-042
    #[test]
    fn an_item_shows_its_infotip_or_its_full_path_while_searching() {
        let mut entry = file_entry("Notes 2.txt");
        entry.type_label = "Text document".to_owned();
        entry.size = Some(2_048);
        entry.modified = Some(1_789_378_200);
        let item = FileItem::new(entry);
        assert_eq!(
            RowTooltip::default().text(&item),
            Some(format!(
                "Type: Text document\nSize: {}\nDate modified: {}",
                format::short_size(2_048),
                format::date_short_time_text(Some(1_789_378_200))
            ))
        );
        assert_eq!(
            RowTooltip::FullPath.text(&item).as_deref(),
            Some("/tmp/ox-test/Notes 2.txt")
        );

        let mut folder = folder_entry("Photos");
        folder.modified = Some(1_789_378_200);
        folder.meta.created = Some(1_789_000_000);
        assert_eq!(
            RowTooltip::default().text(&FileItem::new(folder.clone())),
            Some(format!(
                "Date created: {}",
                format::date_short_time_text(Some(1_789_000_000))
            )),
            "a folder shows when it was created, as Explorer's infotip does"
        );
        folder.meta.created = None;
        let unknown = FileItem::new(folder);
        assert_eq!(
            RowTooltip::default().text(&unknown),
            None,
            "nothing Explorer shows is known: no infotip"
        );
        assert_eq!(
            tooltip_text(
                RowTooltip::Name,
                TooltipCell::Item,
                &unknown,
                None,
                Some("Photos".to_owned()),
                None
            ),
            Some("Photos".to_owned()),
            "a name cut short is still read in full"
        );
        assert_eq!(
            tooltip_text(RowTooltip::Name, TooltipCell::Item, &unknown, None, None, None),
            None
        );
    }

    /// With Folder Options' "Show pop-up description for folder and
    /// desktop items" off, an item shows no infotip, only its name when
    /// that is cut short, and a column its own tooltip as before.
    ///
    /// parity: VIEW-042
    #[test]
    fn pop_up_descriptions_off_leave_only_a_name_cut_short() {
        let mut entry = file_entry("Notes 2.txt");
        entry.type_label = "Text document".to_owned();
        entry.size = Some(2_048);
        let file = FileItem::new(entry);
        assert!(RowTooltip::Name.text(&file).is_some(), "an infotip by default");
        assert_eq!(RowTooltip::NameOnly.text(&file), None);
        assert_eq!(
            tooltip_text(RowTooltip::NameOnly, TooltipCell::Item, &file, None, None, None),
            None
        );
        assert_eq!(
            tooltip_text(
                RowTooltip::NameOnly,
                TooltipCell::Item,
                &file,
                None,
                Some("Notes 2.txt".to_owned()),
                None
            ),
            Some("Notes 2.txt".to_owned())
        );
        assert_eq!(
            tooltip_text(
                RowTooltip::NameOnly,
                TooltipCell::Column,
                &file,
                Some("Own".to_owned()),
                None,
                None
            ),
            Some("Own".to_owned())
        );
    }

    /// The item cell shows the infotip, under its full name when that is
    /// cut short; other columns show only their own tooltip, their full
    /// text when cut short, or the path while searching.
    ///
    /// parity: VIEW-001, VIEW-041, VIEW-042
    #[test]
    fn each_cell_shows_its_own_tooltip_or_the_infotip() {
        let file = FileItem::new({
            let mut entry = file_entry("A long report name.txt");
            entry.type_label = "Text document".to_owned();
            entry
        });
        let tip = RowTooltip::Name.text(&file).expect("a file's type is known");
        assert_eq!(
            tooltip_text(RowTooltip::Name, TooltipCell::Item, &file, None, None, None),
            Some(tip.clone())
        );
        assert_eq!(
            tooltip_text(
                RowTooltip::Name,
                TooltipCell::Item,
                &file,
                None,
                Some("A long report name.txt".to_owned()),
                None
            ),
            Some(format!("A long report name.txt\n{tip}")),
            "a name cut short is read in full above the infotip"
        );
        assert_eq!(
            tooltip_text(RowTooltip::Name, TooltipCell::Column, &file, None, None, None),
            None,
            "other columns do not repeat the infotip"
        );
        assert_eq!(
            tooltip_text(
                RowTooltip::Name,
                TooltipCell::Column,
                &file,
                None,
                Some("Text document".to_owned()),
                None
            ),
            Some("Text document".to_owned()),
            "a column cut short shows its full text"
        );
        assert_eq!(
            tooltip_text(RowTooltip::FullPath, TooltipCell::Column, &file, None, None, None),
            Some("/tmp/ox-test/A long report name.txt".to_owned()),
            "every cell shows the path while searching"
        );
        assert_eq!(
            tooltip_text(
                RowTooltip::Name,
                TooltipCell::Column,
                &file,
                Some("own".to_owned()),
                None,
                None
            ),
            Some("own".to_owned())
        );
    }
}
