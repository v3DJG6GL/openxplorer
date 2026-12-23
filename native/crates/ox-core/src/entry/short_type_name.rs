// SPDX-License-Identifier: AGPL-3.0-only
//! Short names of file types for the lists (VIEW-087): "Tar Archive" for
//! the "Tar Archive (gzip-compressed)" that [`super::type_label`] and
//! Windows' way of naming write.
//!
//! The short name comes from the full one, so nothing is read again when
//! Settings > "Type names" changes, and Properties can still show the full
//! name. In order:
//!
//! 1. [`COMMON_TYPES`]: the short names of the types people have most.
//!    Another language uses one only where the interface's catalogue
//!    translates it.
//! 2. Anything in brackets goes, in every language. What is left takes a
//!    name of step 1 if it has one.
//! 3. In English, a name of [`EXCEPTIONS`], else, while the name is longer
//!    than [`LONG`], the words of [`SHORTER_WORDS`] and
//!    [`NEEDLESS_ENDINGS`]. Words go whole; none is cut.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use super::type_label::{registered_name, Desktop};
use crate::i18n::message_id;

/// A name of more characters than this is made shorter; the Type column
/// shows about as many at its first width.
const LONG: usize = 20;

/// Short names by content type; two for a type that shared-mime-info has
/// renamed.
const COMMON_TYPES: [(&str, &str); 20] = [
    ("application/zip", message_id("ZIP Archive")),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        message_id("Word Document"),
    ),
    ("application/msword", message_id("Word Document")),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        message_id("Excel Worksheet"),
    ),
    ("application/vnd.ms-excel", message_id("Excel Worksheet")),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        message_id("PowerPoint Presentation"),
    ),
    (
        "application/vnd.ms-powerpoint",
        message_id("PowerPoint Presentation"),
    ),
    (
        "application/vnd.oasis.opendocument.text",
        message_id("ODT Document"),
    ),
    (
        "application/vnd.oasis.opendocument.spreadsheet",
        message_id("ODS Spreadsheet"),
    ),
    (
        "application/vnd.oasis.opendocument.presentation",
        message_id("ODP Presentation"),
    ),
    // The same as one XML file: told apart, as the brackets that say so go.
    (
        "application/vnd.oasis.opendocument.text-flat-xml",
        message_id("FODT Document"),
    ),
    (
        "application/vnd.oasis.opendocument.spreadsheet-flat-xml",
        message_id("FODS Spreadsheet"),
    ),
    (
        "application/vnd.oasis.opendocument.presentation-flat-xml",
        message_id("FODP Presentation"),
    ),
    (
        "application/vnd.oasis.opendocument.graphics-flat-xml",
        message_id("FODG Drawing"),
    ),
    ("application/vnd.appimage", message_id("AppImage")),
    ("application/x-iso9660-appimage", message_id("AppImage")),
    ("application/vnd.efi.iso", message_id("Disc Image")),
    ("application/x-cd-image", message_id("Disc Image")),
    ("application/x-bittorrent", message_id("Torrent File")),
    ("application/x-msi", message_id("Installer Package")),
];

/// English names the words below do not make short, or not well: the full
/// name without brackets, then the short one. To change a single name, add
/// or change its line here.
#[rustfmt::skip]
const EXCEPTIONS: &[(&str, &str)] = &[
    // Office documents.
    ("Excel Spreadsheet", "Excel Worksheet"),
    ("Excel 2007 Binary Spreadsheet", "Excel Worksheet"),
    ("OpenDocument Drawing", "ODG Drawing"),
    ("OpenDocument Formula", "ODF Formula"),
    ("OpenDocument Database", "ODB Database"),
    ("OpenDocument Master Document", "ODM Document"),
    ("OpenDocument Text Template", "ODT Template"),
    ("OpenDocument Spreadsheet Template", "ODS Template"),
    ("OpenDocument Presentation Template", "ODP Template"),
    ("OpenDocument Drawing Template", "ODG Template"),
    ("OpenDocument Master Document Template", "ODM Template"),
    ("OLE2 Compound Document Storage", "OLE2 Document"),
    ("Spreadsheet Interchange Document", "SYLK Spreadsheet"),
    ("Lotus 1-2-3 Spreadsheet", "Lotus Spreadsheet"),
    ("Applix Spreadsheets Spreadsheet", "Applix Spreadsheet"),
    // Text, books and contacts.
    ("Electronic Book Document", "EPUB E-book"),
    ("Electronic Business Card", "Business Card"),
    ("Enriched Text Document", "Enriched Text"),
    ("ReStructuredText Document", "ReStructuredText"),
    ("Installation Instructions", "Install Instructions"),
    ("PostScript Printer Description", "Printer Description"),
    ("Vocabulary Trainer Document", "Vocabulary Document"),
    ("PGN Chess Game Notation", "PGN Chess Game"),
    // Code and settings.
    ("DOS/Windows Batch File", "Windows Batch File"),
    ("Differences Between Files", "Patch File"),
    ("Binary Differences Between Files", "Binary Patch"),
    ("Docker Container Build File", "Dockerfile"),
    ("SCSS Pre-processor File", "SCSS Stylesheet"),
    ("Sass CSS Pre-processor File", "Sass Stylesheet"),
    ("Visual Basic .NET Source Code", "Visual Basic Source"),
    ("C++ for OpenCL Source Code", "OpenCL C++ Source"),
    ("Encoded JScript Program", "Encoded JScript"),
    ("Encoded VBScript Program", "Encoded VBScript"),
    ("GTK+ Builder Interface Document", "GTK Interface"),
    ("Qt Designer Interface Document", "Qt Interface"),
    ("Intel® Hexadecimal Object File", "Intel Hex File"),
    ("Proxy Auto-Configuration File", "Proxy Auto-Config"),
    ("KConfigXT Configuration Options", "KConfigXT Options"),
    ("KConfigXT Code Generation Options", "KConfigXT Generator"),
    ("Kate File List Loader Plugin List", "Kate File List"),
    ("Cachegrind/Callgrind Profile Dump", "Valgrind Profile"),
    ("Apple System Profiler", "Profiler Results"),
    ("Umbrello UML Modeller File", "Umbrello UML Model"),
    ("Meld Comparison Description", "Meld Comparison"),
    ("AppStream Releases Information", "AppStream Releases"),
    ("AppStream Software Component", "AppStream Component"),
    // Pictures, music and video.
    ("Microsoft Media Format", "Windows Media"),
    ("AVC-encoded Image Encapsulated in HEIF", "HEIF Image"),
    ("JPEG 2000 Image Encapsulated in HEIF", "HEIF Image"),
    ("KDE Raw Image Formats", "Raw Image"),
    ("PDF-compatible .ait Template", "Illustrator Template"),
    ("Macintosh Quickdraw/PICT Drawing", "PICT Drawing"),
    ("WordPerfect/Drawperfect Image", "WordPerfect Image"),
    ("OBJ 3D Model Material Library", "OBJ Material Library"),
    ("PostScript Type-1 Font", "PostScript Font"),
    ("Linux PSF Console Font", "Linux Console Font"),
    ("MPEG-2 Transport Stream", "MPEG-2 Stream"),
    ("MP3 ShoutCast Playlist", "ShoutCast Playlist"),
    ("Google Video Pointer Shortcut", "Google Video Pointer"),
    ("Audible Enhanced Audio", "Audible Audio"),
    ("Dynamic Studio Module Audio", "Dynamic Studio Audio"),
    ("WavPack Audio Correction File", "WavPack Correction"),
    // Apps, packages and downloads.
    ("Windows HTML Desktop Application", "HTML Application"),
    ("Flatpak Application Bundle", "Flatpak Bundle"),
    ("Flatpak Repository Description", "Flatpak Repository"),
    ("Flatpak Repository Reference", "Flatpak Reference"),
    ("Alpine Package Keeper Package", "Alpine Package"),
    ("XPInstall Installer Module", "XPInstall Module"),
    ("Configuration Extension DDI", "Configuration DDI"),
    ("Partially Downloaded File", "Partial Download"),
    ("Network Packet Capture", "Packet Capture"),
    ("PCAPNG Packet Capture", "Packet Capture"),
    ("Reference To Remote File", "Remote Reference"),
    ("Macintosh AppleDouble-encoded File", "AppleDouble File"),
    ("Macintosh BinHex-encoded File", "BinHex File"),
    ("Archive Used for Storing and Transporting IPLD", "IPLD Archive"),
    // Keys and certificates.
    ("Certificate Revocation List", "Revocation List"),
    ("PKCS#10 Certificate Request", "Certificate Request"),
    ("PKCS#10 Certification Request", "Certificate Request"),
    ("PKCS#12 Certificate Bundle", "PKCS#12 Key Bundle"),
    ("PKCS#12 Personal Key and Certificates", "PKCS#12 Key Bundle"),
    ("PKCS#7 Message and Certificates", "PKCS#7 Certificates"),
    ("SPKAC Certificate Request", "Certificate Request"),
    ("PkiPath Certification Path", "Certification Path"),
    ("PGP/MIME-encrypted Message Header", "PGP/MIME Message"),
    // Disks, tapes and games of older computers.
    ("Nero Burning ROM Disc Image", "Nero Disc Image"),
    ("Padus DiscJuggler CD Image", "DiscJuggler CD Image"),
    ("Nintendo Switch Encrypted ROM", "Nintendo Switch ROM"),
    ("Commodore C64 Headered Disk Image", "Commodore 64 Disk"),
    ("Commodore D9090/D9060 Hard Disk Image", "Commodore Hard Disk"),
    ("Amstrad CPC/ZX Spectrum DSK Floppy Disk Image", "DSK Disk Image"),
    ("ZX Spectrum/SAM Coupé MGT Floppy Disk Image", "MGT Disk Image"),
    ("Sinclair Microdrive Tape Cartridge Image", "Microdrive Cartridge"),
    ("ZX Spectrum PZX Tape Archival Image", "ZX Spectrum PZX Tape"),
    ("ZX Spectrum RZX Replay Snapshot", "ZX Spectrum Replay"),
    ("ZX Spectrum SLT Multiload Snapshot", "ZX Spectrum Snapshot"),
    ("ZX Spectrum SNA Snapshot", "ZX Spectrum Snapshot"),
    ("ZX Spectrum SZX Snapshot", "ZX Spectrum Snapshot"),
    ("ZX Spectrum Z80 Snapshot", "ZX Spectrum Snapshot"),
    // Projects of office suites.
    ("Calligra Plan Project Management Document", "Calligra Project"),
    ("Calligra Plan Work Package Document", "Calligra Work Package"),
    ("KPlato Project Management Document", "KPlato Project"),
    ("KPlato Project Management Work Package", "KPlato Work Package"),
];

/// Words of a long English name and what stands for them, tried in order
/// until the name is short enough. Words with a space before them are
/// replaced anywhere behind the first word, the others at the start.
const SHORTER_WORDS: &[(&str, &str)] = &[
    // Whose the type is, where its app or format says it already.
    ("Microsoft ", ""),
    ("Adobe ", ""),
    ("Apple ", ""),
    ("Bandai ", ""),
    ("Office Open XML ", ""),
    ("OpenOffice.org 1.0 ", "OpenOffice "),
    // That a file is packed, as for the archives above.
    ("Compressed ", ""),
    (" Compressed ", " "),
    ("Detached ", ""),
    // The version of its app.
    (" 2007 ", " "),
    (" 3-4 ", " "),
    (" 4 ", " "),
    (" 5 ", " "),
    // What the last word says alone.
    (" Text Document", " Document"),
    (" Document Template", " Template"),
    (" Worksheet Template", " Template"),
    (" Spreadsheet Template", " Template"),
    (" Presentation Template", " Template"),
    (" Drawing Template", " Template"),
    (" Syndication Feed", " Feed"),
    (" App Store ", " App "),
    // "Objective-C Source", "Commodore 1571 Disk", "Olympus ORF Raw".
    (" Source Code", " Source"),
    (" Floppy Disk Image", " Disk Image"),
    (" Disk Image", " Disk"),
    (" Disc Image", " Disc"),
    (" Tape Image", " Tape"),
    (" Raw Image", " Raw"),
    (" Filesystem Image", " Image"),
    (" Image Format", " Image"),
    ("Windows ", ""),
];

/// How a key or certificate is written down, said last.
const WRITTEN_AS: [&str; 2] = [" in PEM Format", " in OpenSSL Format"];

/// Last words a long English name of three words or more can do without.
const NEEDLESS_ENDINGS: [&str; 2] = [" File", " Document"];

/// The short name of the type whose full name is `full`; `full` itself
/// when it is short already.
pub fn short_type_name(full: &str) -> Cow<'_, str> {
    static COMMON: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    let desktop = Desktop::current();
    shorten(full, COMMON.get_or_init(|| common_names(desktop)), desktop)
}

/// The short names of [`COMMON_TYPES`] by the full names this desktop
/// shows for them.
fn common_names(desktop: Desktop) -> HashMap<String, &'static str> {
    let names = COMMON_TYPES.into_iter().filter_map(|(content_type, short)| {
        let short = if desktop.english {
            short
        } else {
            crate::i18n::translation(short)?
        };
        Some((registered_name(content_type, desktop)?, short))
    });
    names.collect()
}

fn shorten<'a>(full: &'a str, common: &HashMap<String, &'static str>, desktop: Desktop) -> Cow<'a, str> {
    if let Some(short) = common.get(full) {
        return Cow::Borrowed(short);
    }
    let name = without_brackets(full);
    if let Some(short) = common.get(&*name) {
        return Cow::Borrowed(short);
    }
    if !desktop.english {
        return name;
    }
    let plain = WRITTEN_AS
        .iter()
        .find_map(|ending| name.strip_suffix(ending))
        .unwrap_or(&name);
    if let Some((_, short)) = EXCEPTIONS.iter().find(|(long, _)| *long == plain) {
        return Cow::Borrowed(short);
    }
    if is_long(&name) {
        Cow::Owned(in_shorter_words(plain.to_owned()))
    } else {
        name
    }
}

fn is_long(name: &str) -> bool {
    name.chars().count() > LONG
}

/// `name`, a long one, in the words of [`SHORTER_WORDS`] and without
/// [`NEEDLESS_ENDINGS`], as far as it takes.
fn in_shorter_words(mut name: String) -> String {
    for (words, shorter) in SHORTER_WORDS {
        if !is_long(&name) {
            return name;
        }
        let place = if words.starts_with(' ') {
            name.find(words)
        } else {
            name.starts_with(words).then_some(0)
        };
        if let Some(place) = place {
            name.replace_range(place..place + words.len(), shorter);
        }
    }
    for ending in NEEDLESS_ENDINGS {
        if is_long(&name) && name.ends_with(ending) && name.matches(' ').count() > 1 {
            name.truncate(name.len() - ending.len());
        }
    }
    name
}

/// `name` without what it says in brackets, the full-width ones of East
/// Asian text too, and without the space before them; `name` itself when
/// nothing else would be left or a bracket has no partner. An extension can
/// hold brackets of its own ("PDF(1) File"), so a "(" opens one only behind
/// a space or a direction mark, which right-to-left text sets there.
fn without_brackets(name: &str) -> Cow<'_, str> {
    const OPEN: [char; 2] = ['(', '（'];
    const CLOSE: [char; 2] = [')', '）'];
    let is_gap = |letter: char| letter.is_whitespace() || matches!(letter, '\u{200e}' | '\u{200f}');
    if !name.contains(OPEN) {
        return Cow::Borrowed(name);
    }
    let mut kept = String::with_capacity(name.len());
    let mut depth = 0_usize;
    // Brackets that belong to a word and stay.
    let mut in_word = 0_usize;
    for letter in name.chars() {
        if OPEN.contains(&letter) {
            if depth == 0 && letter == '(' && !kept.ends_with(is_gap) {
                in_word += 1;
                kept.push(letter);
                continue;
            }
            kept.truncate(kept.trim_end_matches(is_gap).len());
            depth += 1;
        } else if CLOSE.contains(&letter) {
            if depth > 0 {
                depth -= 1;
            } else if in_word > 0 {
                in_word -= 1;
                kept.push(letter);
            } else {
                return Cow::Borrowed(name);
            }
        } else if depth == 0 {
            kept.push(letter);
        }
    }
    kept.truncate(kept.trim_end_matches(is_gap).len());
    if depth > 0 || kept.is_empty() {
        return Cow::Borrowed(name);
    }
    Cow::Owned(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: Desktop = Desktop {
        english: true,
        has_pdf_reader: true,
    };
    const OTHER_LANGUAGE: Desktop = Desktop {
        english: false,
        has_pdf_reader: true,
    };

    fn english(full: &str) -> String {
        shorten(full, &common_names(ENGLISH), ENGLISH).into_owned()
    }

    /// The names the owner approved (2026-12-23), from Windows' full ones.
    ///
    /// parity: VIEW-087
    #[test]
    fn common_types_have_the_approved_short_names() {
        for (full, short) in [
            ("Compressed (zipped) Folder", "ZIP Archive"),
            ("Tar Archive (gzip-compressed)", "Tar Archive"),
            ("Tar Archive (Zstandard-compressed)", "Tar Archive"),
            ("Tar Archive", "Tar Archive"),
            ("Microsoft Word Document", "Word Document"),
            ("Microsoft Word 97 - 2003 Document", "Word Document"),
            ("Microsoft Excel Worksheet", "Excel Worksheet"),
            ("Microsoft Excel 97-2003 Worksheet", "Excel Worksheet"),
            ("Microsoft PowerPoint Presentation", "PowerPoint Presentation"),
            (
                "Microsoft PowerPoint 97-2003 Presentation",
                "PowerPoint Presentation",
            ),
            ("OpenDocument Text", "ODT Document"),
            ("OpenDocument Text (Flat XML)", "FODT Document"),
            ("OpenDocument Spreadsheet (Flat XML)", "FODS Spreadsheet"),
            ("OpenDocument Presentation (Flat XML)", "FODP Presentation"),
            ("OpenDocument Drawing (Flat XML)", "FODG Drawing"),
            ("OpenDocument Spreadsheet", "ODS Spreadsheet"),
            ("OpenDocument Presentation", "ODP Presentation"),
        ] {
            assert_eq!(english(full), short, "{full}");
        }
        // The names GIO gives these, whatever the installed definitions
        // call them.
        for (content_type, short) in [
            ("application/vnd.appimage", "AppImage"),
            ("application/x-cd-image", "Disc Image"),
            ("application/x-bittorrent", "Torrent File"),
            ("application/x-msi", "Installer Package"),
        ] {
            let full = registered_name(content_type, ENGLISH).expect("GIO's description");
            assert_eq!(english(&full), short, "{full}");
        }
    }

    /// parity: VIEW-087
    #[test]
    fn long_names_lose_words_that_add_nothing() {
        for (full, short) in [
            ("Objective-C Source Code", "Objective-C Source"),
            ("Adobe Illustrator Document", "Illustrator Document"),
            ("Microsoft Word Document Template", "Word Template"),
            ("Word 2007 Document Template", "Word Template"),
            ("Commodore 1571 Floppy Disk Image", "Commodore 1571 Disk"),
            ("Olympus ORF Raw Image", "Olympus ORF Raw"),
            ("MAME Compressed Hard Disk Image", "MAME Hard Disk Image"),
            ("Windows App Store Package", "Windows App Package"),
            ("Windows Registry Extract", "Registry Extract"),
            ("Citrix ICA Settings File", "Citrix ICA Settings"),
            ("Electronic Book Document", "EPUB E-book"),
            ("Differences Between Files", "Patch File"),
            ("X.509 Certificate in PEM Format", "X.509 Certificate"),
            // A private key is inside, which the name must say.
            ("PKCS#12 Certificate Bundle", "PKCS#12 Key Bundle"),
            (
                "PKCS#12 Personal Key and Certificates in PEM Format",
                "PKCS#12 Key Bundle",
            ),
            ("OpenOffice.org 1.0 Text Document Template", "OpenOffice Template"),
            ("OpenOffice.org 1.0 Master Document", "OpenOffice Master"),
            // "Microsoft " and the like go only at the start.
            ("Old Microsoft Access Database", "Old Microsoft Access Database"),
        ] {
            assert_eq!(english(full), short, "{full}");
        }
    }

    /// A name that is short already keeps every word, and an extension of
    /// any length its "File".
    ///
    /// parity: VIEW-087
    #[test]
    fn short_names_and_extensions_stay() {
        for name in [
            "File",
            "PNG File",
            "Text Document",
            "PDF Document",
            "C++ Source Code",
            "Windows BMP Image",
            "File folder",
            "Network location",
            "SUBLIME-WORKSPACE-BACKUP File",
        ] {
            assert_eq!(english(name), name);
        }
    }

    /// parity: VIEW-087
    #[test]
    fn brackets_go_in_every_language() {
        for (full, short) in [
            ("Tar-Archiv (gzip-komprimiert)", "Tar-Archiv"),
            ("Tar アーカイブ（gzip 圧縮）", "Tar アーカイブ"),
            ("Dossier compressé (méthode ZIP)", "Dossier compressé"),
            ("圧縮 (zip 形式) フォルダー", "圧縮 フォルダー"),
            ("Archiv (Teil (1)) von zwei", "Archiv von zwei"),
            ("(gzip)", "(gzip)"),
            ("Archiv (gzip", "Archiv (gzip"),
            ("Archiv) (gzip", "Archiv) (gzip"),
            ("Archiv) (gzip)", "Archiv) (gzip)"),
            ("PDF(1) File", "PDF(1) File"),
            ("(1) File", "(1) File"),
            ("Tar(1) Archive (gzip)", "Tar(1) Archive"),
            ("Tar ארכיון\u{200f} (gzip)\u{200f}", "Tar ארכיון"),
            ("Tar ארכיון\u{200e}(gzip)", "Tar ארכיון"),
        ] {
            assert_eq!(without_brackets(full), short, "{full}");
        }
    }

    /// Without the catalogue's translation, which tests have none of,
    /// another language keeps today's name but for the brackets: no English
    /// word gets in, and no word is taken out.
    ///
    /// parity: VIEW-087
    #[test]
    fn another_language_loses_only_the_brackets() {
        let common = common_names(OTHER_LANGUAGE);
        assert!(common.is_empty(), "{common:?}");
        let other = |full| shorten(full, &common, OTHER_LANGUAGE).into_owned();
        assert_eq!(other("Tar-Archiv (XZ-komprimiert)"), "Tar-Archiv");
        for name in [
            "Microsoft Word-Dokument (alt) File",
            "Microsoft Publisher Document",
        ] {
            assert_eq!(other(name), without_brackets(name));
        }
    }

    /// Every type this computer knows: no name gets longer, empty or cut
    /// inside a word, and shortening twice changes nothing more.
    ///
    /// parity: VIEW-087
    #[test]
    fn every_installed_type_has_a_whole_name() {
        let common = common_names(ENGLISH);
        for content_type in gio::content_types_get_registered() {
            let Some(full) = registered_name(&content_type, ENGLISH) else {
                continue;
            };
            let short = shorten(&full, &common, ENGLISH);
            assert!(!short.is_empty() && short.len() <= full.len(), "{full}: {short}");
            assert!(!short.contains(['(', ')']), "{full}: {short}");
            assert_eq!(shorten(&short, &common, ENGLISH), short, "{full}");
            let chosen = common.values().any(|name| *name == short)
                || EXCEPTIONS.iter().any(|(_, name)| *name == short);
            let words: Vec<&str> = full.split(' ').chain(["OpenOffice"]).collect();
            assert!(
                chosen || short.split(' ').all(|word| words.contains(&word)),
                "{full}: {short}"
            );
        }
    }

    /// A name in the list twice, or one that needs no change, would be a
    /// mistake; so would a short name that is long itself.
    #[test]
    fn the_exceptions_are_short_and_told_apart() {
        for (index, (full, short)) in EXCEPTIONS.iter().enumerate() {
            assert!(short.len() < full.len(), "{full}");
            assert!(short.chars().count() <= LONG + 1, "{short}");
            assert!(
                !EXCEPTIONS[..index].iter().any(|(other, _)| other == full),
                "{full}"
            );
        }
    }
}
