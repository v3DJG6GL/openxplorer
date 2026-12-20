// SPDX-License-Identifier: AGPL-3.0-only
//! The file types and their pictures.

use std::collections::{BTreeSet, HashSet};

use gtk::gdk_pixbuf::PixbufLoader;
use gtk::gio;
use gtk::prelude::*;

use super::*;

/// A file and the type its icon shows.
struct TypeCase {
    name: &'static str,
    content_type: Option<&'static str>,
    expected: FileType,
}

/// A case, written on one line of a table.
const fn case(name: &'static str, content_type: Option<&'static str>, expected: FileType) -> TypeCase {
    TypeCase {
        name,
        content_type,
        expected,
    }
}

/// Checks that each case's file has the expected type.
fn assert_types(cases: &[TypeCase]) {
    for case in cases {
        let file_type = FileType::of(case.name, case.content_type);
        assert_eq!(file_type, case.expected, "{}", case.name);
    }
}

/// parity: LOOK-015
#[test]
fn a_known_extension_decides_the_type() {
    let cases = [
        case(
            "Quarterly report.docx",
            None,
            FileType::WordProcessing(TextFormat::Doc),
        ),
        case("Brochure.PDF", None, FileType::Pdf),
        case(
            "Q3 presentation.pptx",
            None,
            FileType::Presentation(SlideFormat::Ppt),
        ),
        case("Read me.txt", None, FileType::Text),
        case("Research notes.md", None, FileType::Text),
        case("Budget.xlsx", None, FileType::Spreadsheet(SheetFormat::Xls)),
        case("Budget.ods", None, FileType::Spreadsheet(SheetFormat::Ods)),
        case("Export.csv", None, FileType::Spreadsheet(SheetFormat::Csv)),
        case("Letter.odt", None, FileType::WordProcessing(TextFormat::Odt)),
        case("Poster.psd", None, FileType::Design(DesignFormat::Psd)),
        case("Site mockup.png", None, FileType::Image),
        case("Clip.mp4", None, FileType::Video),
        case("Song.flac", None, FileType::Audio),
        case("index.html", None, FileType::Web),
        case("data.json", None, FileType::Code),
        case("script.py", None, FileType::Code),
        case("clip.txt", Some("video/mp4"), FileType::Text),
    ];
    assert_types(&cases);
}

/// parity: LOOK-015
#[test]
fn a_name_without_a_known_extension_follows_its_content_type() {
    let cases = [
        case("IMG_0001", Some("image/jpeg"), FileType::Image),
        case("notes", Some("text/plain"), FileType::Text),
        case("page", Some("text/html"), FileType::Web),
        case("cargo", Some("application/x-executable"), FileType::Executable),
        case("README", None, FileType::Document),
    ];
    assert_types(&cases);
}

/// The kinds a Windows icon file can draw on their own: PDFs, archives
/// other than ZIP, programs, scripts and shortcuts, by extension or
/// content type.
///
/// parity: LOOK-030
#[test]
fn windows_file_kinds_are_told_apart() {
    let cases = [
        case("Manual.pdf", None, FileType::Pdf),
        case("scan", Some("application/pdf"), FileType::Pdf),
        case("Backup.7z", None, FileType::Archive(ArchiveFormat::SevenZ)),
        case("Sources.tar.gz", None, FileType::Archive(ArchiveFormat::Gz)),
        case(
            "logs",
            Some("application/x-compressed-tar"),
            FileType::Archive(ArchiveFormat::Tgz),
        ),
        case("Setup.EXE", None, FileType::Executable),
        case("Tool.AppImage", None, FileType::Executable),
        case("tool", Some("application/x-pie-executable"), FileType::Executable),
        case("build.sh", None, FileType::Script),
        case("Start.bat", None, FileType::Script),
        case("deploy", Some("application/x-shellscript"), FileType::Script),
        case("Editor.desktop", None, FileType::Shortcut),
        case("Report.lnk", None, FileType::Shortcut),
    ];
    assert_types(&cases);
}

/// The extensions of each type that has a picture of its own, as the
/// tables list them.
const EXTENSIONS: [(FileType, &[&str]); 65] = [
    (FileType::Text, &["txt", "md", "markdown", "log", "rst"]),
    (
        FileType::Spreadsheet(SheetFormat::Xls),
        &["xls", "xlsx", "xlsm", "xlt", "xltx"],
    ),
    (FileType::Spreadsheet(SheetFormat::Ods), &["ods", "ots", "fods"]),
    (FileType::Spreadsheet(SheetFormat::Csv), &["csv"]),
    (FileType::Spreadsheet(SheetFormat::Other), &["numbers", "tsv"]),
    (
        FileType::Image,
        &[
            "png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "tif", "tiff", "heic", "avif", "jxl", "ico",
        ],
    ),
    (
        FileType::Video,
        &[
            "mp4", "mkv", "webm", "mov", "avi", "m4v", "mpg", "mpeg", "wmv", "flv", "ogv", "3gp",
        ],
    ),
    (
        FileType::Audio,
        &[
            "mp3", "flac", "ogg", "oga", "opus", "wav", "m4a", "aac", "wma", "aif", "aiff", "mid", "midi",
        ],
    ),
    (
        FileType::Code,
        &[
            "py", "js", "mjs", "cjs", "jsx", "ts", "tsx", "rs", "c", "h", "cc", "cpp", "cxx", "hpp", "cs",
            "go", "java", "kt", "swift", "rb", "php", "lua", "vue", "css", "scss", "sass", "less", "json",
            "xml", "toml", "yaml", "yml", "sql",
        ],
    ),
    (FileType::Pdf, &["pdf"]),
    (FileType::Archive(ArchiveFormat::Other), &["z", "taz"]),
    (FileType::Archive(ArchiveFormat::Lzma), &["lzma"]),
    (FileType::Archive(ArchiveFormat::SevenZ), &["7z"]),
    (FileType::Archive(ArchiveFormat::Rar), &["rar"]),
    (FileType::Archive(ArchiveFormat::Tar), &["tar"]),
    (FileType::Archive(ArchiveFormat::Gz), &["gz"]),
    (FileType::Archive(ArchiveFormat::Tgz), &["tgz"]),
    (FileType::Archive(ArchiveFormat::Bz2), &["bz2"]),
    (FileType::Archive(ArchiveFormat::Tbz2), &["tbz2"]),
    (FileType::Archive(ArchiveFormat::Xz), &["xz"]),
    (FileType::Archive(ArchiveFormat::Txz), &["txz"]),
    (FileType::Archive(ArchiveFormat::Zst), &["zst"]),
    (FileType::Archive(ArchiveFormat::Tzst), &["tzst"]),
    (FileType::Archive(ArchiveFormat::Lz), &["lz"]),
    (FileType::Archive(ArchiveFormat::Lz4), &["lz4"]),
    (FileType::Archive(ArchiveFormat::Cab), &["cab"]),
    (FileType::Executable, &["exe", "com", "appimage", "run"]),
    (
        FileType::Script,
        &["sh", "bash", "zsh", "fish", "bat", "cmd", "ps1", "psm1", "vbs"],
    ),
    (FileType::Shortcut, &["desktop", "lnk"]),
    (
        FileType::WordProcessing(TextFormat::Doc),
        &["doc", "docx", "docm", "dot", "dotx"],
    ),
    (
        FileType::WordProcessing(TextFormat::Other),
        &["pages", "abw", "wpd"],
    ),
    (FileType::WordProcessing(TextFormat::Odt), &["odt", "ott", "fodt"]),
    (FileType::WordProcessing(TextFormat::Rtf), &["rtf"]),
    (
        FileType::Presentation(SlideFormat::Ppt),
        &["ppt", "pptx", "pptm", "pps", "ppsx", "pot", "potx"],
    ),
    (FileType::Presentation(SlideFormat::Odp), &["odp", "otp", "fodp"]),
    (FileType::Presentation(SlideFormat::Other), &[]),
    (FileType::Design(DesignFormat::Other), &[]),
    (FileType::Design(DesignFormat::Psd), &["psd", "psb"]),
    (FileType::Design(DesignFormat::Ai), &["ai"]),
    (FileType::Design(DesignFormat::Eps), &["eps"]),
    (FileType::Design(DesignFormat::Indd), &["indd", "idml", "indt"]),
    (FileType::Design(DesignFormat::Xcf), &["xcf"]),
    (FileType::Design(DesignFormat::Kra), &["kra"]),
    (FileType::Design(DesignFormat::Ora), &["ora"]),
    (
        FileType::Web,
        &["html", "htm", "xhtml", "mht", "mhtml", "url", "webloc"],
    ),
    (
        FileType::Font,
        &["ttf", "otf", "ttc", "woff", "woff2", "pfb", "pfa", "fon"],
    ),
    (FileType::DiscImage(DiscFormat::Other), &["qcow2"]),
    (FileType::DiscImage(DiscFormat::Vhdx), &["vhdx"]),
    (FileType::DiscImage(DiscFormat::Vmdk), &["vmdk"]),
    (FileType::DiscImage(DiscFormat::Qcow), &["qcow"]),
    (FileType::DiscImage(DiscFormat::Iso), &["iso"]),
    (FileType::DiscImage(DiscFormat::Img), &["img"]),
    (FileType::DiscImage(DiscFormat::Vhd), &["vhd"]),
    (FileType::DiscImage(DiscFormat::Vdi), &["vdi"]),
    (FileType::DiscImage(DiscFormat::Dmg), &["dmg"]),
    (
        FileType::Config,
        &[
            "ini",
            "cfg",
            "conf",
            "config",
            "inf",
            "reg",
            "properties",
            "dll",
            "so",
            "sys",
            "drv",
            "ocx",
        ],
    ),
    (
        FileType::Package,
        &[
            "msi",
            "msix",
            "appx",
            "deb",
            "rpm",
            "flatpak",
            "flatpakref",
            "flatpakrepo",
            "snap",
            "apk",
            "pkg",
        ],
    ),
    (
        FileType::Ebook,
        &["epub", "mobi", "azw", "azw3", "fb2", "djvu", "cbz", "cbr"],
    ),
    (FileType::Calendar, &["ics", "ical", "ifb", "vcs"]),
    (FileType::Contact, &["vcf", "vcard"]),
    (FileType::Mail, &["eml", "emlx", "msg", "mbox"]),
    (
        FileType::Certificate,
        &[
            "crt", "cer", "pem", "der", "p12", "pfx", "p7b", "p7c", "csr", "key", "pub", "gpg", "pgp", "asc",
            "sig",
        ],
    ),
    (
        FileType::Database,
        &["db", "sqlite", "sqlite3", "db3", "mdb", "accdb", "odb", "dbf"],
    ),
    (
        FileType::Model3D,
        &[
            "stl", "obj", "3mf", "gltf", "glb", "blend", "fbx", "ply", "dae", "step", "stp", "3ds",
        ],
    ),
    (FileType::Document, &[]),
];

/// Every listed extension, in lower and upper case, names its type, and
/// each is listed for one type only.
///
/// parity: LOOK-015
#[test]
fn every_listed_extension_maps_to_its_type_in_any_case() {
    let mut seen = BTreeSet::new();
    for (expected, extensions) in EXTENSIONS {
        for extension in extensions {
            assert!(seen.insert(*extension), "{extension} is listed twice");
            let lower = format!("Example.{extension}");
            let upper = format!("EXAMPLE.{}", extension.to_uppercase());
            assert_eq!(FileType::of(&lower, None), expected, "{lower}");
            assert_eq!(FileType::of(&upper, None), expected, "{upper}");
        }
    }
    let listed: HashSet<FileType> = EXTENSIONS.iter().map(|(file_type, _)| *file_type).collect();
    assert_eq!(listed.len(), FileType::ALL.len(), "every type is listed");
}

/// Files of the new types known only by their content type.
///
/// parity: LOOK-015
#[test]
fn content_types_name_every_new_type() {
    let cases = [
        case(
            "item a",
            Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            FileType::WordProcessing(TextFormat::Doc),
        ),
        case(
            "item b",
            Some("application/vnd.oasis.opendocument.text"),
            FileType::WordProcessing(TextFormat::Odt),
        ),
        case(
            "item c",
            Some("text/rtf"),
            FileType::WordProcessing(TextFormat::Rtf),
        ),
        case(
            "item d",
            Some("application/vnd.oasis.opendocument.spreadsheet"),
            FileType::Spreadsheet(SheetFormat::Ods),
        ),
        case(
            "item e",
            Some("application/vnd.ms-powerpoint"),
            FileType::Presentation(SlideFormat::Ppt),
        ),
        case(
            "item f",
            Some("application/vnd.oasis.opendocument.presentation"),
            FileType::Presentation(SlideFormat::Odp),
        ),
        case("item g", Some("application/xhtml+xml"), FileType::Web),
        case("item h", Some("font/woff2"), FileType::Font),
        case("item i", Some("application/x-font-ttf"), FileType::Font),
        case(
            "item j",
            Some("application/x-cd-image"),
            FileType::DiscImage(DiscFormat::Iso),
        ),
        case("item k", Some("application/x-sharedlib"), FileType::Config),
        case("item l", Some("text/x-ms-regedit"), FileType::Config),
        case(
            "item m",
            Some("application/vnd.debian.binary-package"),
            FileType::Package,
        ),
        case("item n", Some("application/x-msi"), FileType::Package),
        case("item o", Some("application/epub+zip"), FileType::Ebook),
        case("item p", Some("image/vnd.djvu"), FileType::Ebook),
        case("item q", Some("text/calendar"), FileType::Calendar),
        case("item r", Some("text/vcard"), FileType::Contact),
        case("item s", Some("message/rfc822"), FileType::Mail),
        case("item t", Some("application/mbox"), FileType::Mail),
        case(
            "item u",
            Some("application/x-x509-ca-cert"),
            FileType::Certificate,
        ),
        case("item v", Some("application/pgp-keys"), FileType::Certificate),
        case("item w", Some("application/vnd.sqlite3"), FileType::Database),
        case("item x", Some("model/gltf-binary"), FileType::Model3D),
        case(
            "item y",
            Some("application/vnd.rar"),
            FileType::Archive(ArchiveFormat::Rar),
        ),
        case("item z", Some("application/x-desktop"), FileType::Shortcut),
    ];
    assert_types(&cases);
}

/// The names older shared-mime-info releases give Apple's formats and
/// AppImages name the same types as today's names do.
///
/// parity: LOOK-015
#[test]
fn older_shared_mime_info_names_name_their_types() {
    let cases = [
        case(
            "item old 1",
            Some("application/x-iwork-pages-sffpages"),
            FileType::WordProcessing(TextFormat::Other),
        ),
        case(
            "item old 2",
            Some("application/x-iwork-numbers-sffnumbers"),
            FileType::Spreadsheet(SheetFormat::Other),
        ),
        case(
            "item old 3",
            Some("application/x-iwork-keynote-sffkey"),
            FileType::Presentation(SlideFormat::Other),
        ),
        case(
            "item old 4",
            Some("application/x-iso9660-appimage"),
            FileType::Executable,
        ),
    ];
    assert_types(&cases);
}

/// The formats of a family share its colour and are told apart by the
/// name on the page, known by content type too: Excel's from
/// `OpenDocument`'s and from CSV, and the design formats, which also
/// take their programs' colours (owner, 2026-12-20). Plain `PostScript` is no EPS file: a document, as
/// before.
///
/// parity: LOOK-015
#[test]
fn content_types_name_each_format_of_a_family() {
    let cases = [
        case(
            "item a",
            Some("text/csv"),
            FileType::Spreadsheet(SheetFormat::Csv),
        ),
        case(
            "item b",
            Some("application/vnd.ms-excel"),
            FileType::Spreadsheet(SheetFormat::Xls),
        ),
        case(
            "item c",
            Some("application/rtf"),
            FileType::WordProcessing(TextFormat::Rtf),
        ),
        case(
            "item d",
            Some("application/msword"),
            FileType::WordProcessing(TextFormat::Doc),
        ),
        case(
            "item e",
            Some("image/vnd.adobe.photoshop"),
            FileType::Design(DesignFormat::Psd),
        ),
        case("item f", Some("image/x-xcf"), FileType::Design(DesignFormat::Xcf)),
        case("item g", Some("image/x-eps"), FileType::Design(DesignFormat::Eps)),
        case("item h", Some("application/postscript"), FileType::Document),
        case(
            "item i",
            Some("application/illustrator"),
            FileType::Design(DesignFormat::Ai),
        ),
        case(
            "item j",
            Some("application/x-krita"),
            FileType::Design(DesignFormat::Kra),
        ),
        case(
            "item k",
            Some("image/openraster"),
            FileType::Design(DesignFormat::Ora),
        ),
        case(
            "item l",
            Some("application/vnd.apple.numbers"),
            FileType::Spreadsheet(SheetFormat::Other),
        ),
        case(
            "item m",
            Some("application/vnd.apple.pages"),
            FileType::WordProcessing(TextFormat::Other),
        ),
        case(
            "item n",
            Some("application/vnd.oasis.opendocument.text-flat-xml"),
            FileType::WordProcessing(TextFormat::Odt),
        ),
        case(
            "item o",
            Some("application/vnd.oasis.opendocument.spreadsheet-flat-xml"),
            FileType::Spreadsheet(SheetFormat::Ods),
        ),
        case(
            "item p",
            Some("application/vnd.oasis.opendocument.presentation-flat-xml"),
            FileType::Presentation(SlideFormat::Odp),
        ),
        case(
            "item q",
            Some("application/vnd.ms-excel.sheet.macroenabled.12"),
            FileType::Spreadsheet(SheetFormat::Xls),
        ),
        case(
            "item r",
            Some("application/vnd.adobe.indesign-idml-package"),
            FileType::Design(DesignFormat::Indd),
        ),
        case("item s", Some("application/msix"), FileType::Package),
        case("item t", Some("application/appx"), FileType::Package),
        case("item u.ps", Some("application/postscript"), FileType::Document),
    ];
    assert_types(&cases);
}

/// Archives are told apart like documents: each common format has a page
/// of its own in the family's colour, named by the extension Windows'
/// Type column goes by, the last one, so a `.tar.gz` says "GZ" and a
/// `.tgz` "TGZ"; a file known only by its content type is named by it.
/// LZMA, too wide a name for the page, keeps the unlabelled archive
/// (owner, 2026-12-20).
///
/// parity: LOOK-015
#[test]
fn archives_are_told_apart_by_format() {
    let cases = [
        case("Sources.tar.gz", None, FileType::Archive(ArchiveFormat::Gz)),
        case("Sources.TGZ", None, FileType::Archive(ArchiveFormat::Tgz)),
        case("Sources.tar.bz2", None, FileType::Archive(ArchiveFormat::Bz2)),
        case("Sources.tar.xz", None, FileType::Archive(ArchiveFormat::Xz)),
        case("Sources.tar.zst", None, FileType::Archive(ArchiveFormat::Zst)),
        case("Sources.tar.lzma", None, FileType::Archive(ArchiveFormat::Lzma)),
        case("Sources.tar.Z", None, FileType::Archive(ArchiveFormat::Other)),
        case(
            "item a",
            Some("application/x-7z-compressed"),
            FileType::Archive(ArchiveFormat::SevenZ),
        ),
        case(
            "item b",
            Some("application/x-rar"),
            FileType::Archive(ArchiveFormat::Rar),
        ),
        case(
            "item c",
            Some("application/x-tar"),
            FileType::Archive(ArchiveFormat::Tar),
        ),
        case(
            "item d",
            Some("application/gzip"),
            FileType::Archive(ArchiveFormat::Gz),
        ),
        case(
            "item e",
            Some("application/x-bzip-compressed-tar"),
            FileType::Archive(ArchiveFormat::Tbz2),
        ),
        case(
            "item f",
            Some("application/x-xz-compressed-tar"),
            FileType::Archive(ArchiveFormat::Txz),
        ),
        case(
            "item g",
            Some("application/x-zstd-compressed-tar"),
            FileType::Archive(ArchiveFormat::Tzst),
        ),
        case(
            "item h",
            Some("application/x-bzip2"),
            FileType::Archive(ArchiveFormat::Bz2),
        ),
        case(
            "item i",
            Some("application/x-xz"),
            FileType::Archive(ArchiveFormat::Xz),
        ),
        case(
            "item j",
            Some("application/zstd"),
            FileType::Archive(ArchiveFormat::Zst),
        ),
        case(
            "item k",
            Some("application/vnd.ms-cab-compressed"),
            FileType::Archive(ArchiveFormat::Cab),
        ),
        case(
            "item k2",
            Some("application/x-lzma-compressed-tar"),
            FileType::Archive(ArchiveFormat::Lzma),
        ),
        case(
            "item k3",
            Some("application/x-compress"),
            FileType::Archive(ArchiveFormat::Other),
        ),
    ];
    assert_types(&cases);
    for format in ArchiveFormat::ALL {
        assert!(
            FileType::ALL.contains(&FileType::Archive(format)),
            "{format:?} is a type"
        );
    }
}

/// Disc images likewise: by the last extension, else by content type.
/// VHDX, VMDK and QCOW, too wide for the 32-pixel page, are named at 48
/// pixels only; QCOW2, too wide for both, keeps the unlabelled disc
/// (owner, 2026-12-20).
///
/// parity: LOOK-015
#[test]
fn disc_images_are_told_apart_by_format() {
    let cases = [
        case("Install.ISO", None, FileType::DiscImage(DiscFormat::Iso)),
        case("Server.vhdx", None, FileType::DiscImage(DiscFormat::Vhdx)),
        case("Guest.VMDK", None, FileType::DiscImage(DiscFormat::Vmdk)),
        case("Guest.qcow", None, FileType::DiscImage(DiscFormat::Qcow)),
        case("Guest.qcow2", None, FileType::DiscImage(DiscFormat::Other)),
        case(
            "item l",
            Some("application/x-raw-disk-image"),
            FileType::DiscImage(DiscFormat::Img),
        ),
        case(
            "item m",
            Some("application/x-apple-diskimage"),
            FileType::DiscImage(DiscFormat::Dmg),
        ),
        case(
            "item n",
            Some("application/x-virtualbox-vdi"),
            FileType::DiscImage(DiscFormat::Vdi),
        ),
        case(
            "item o",
            Some("application/x-virtualbox-vhd"),
            FileType::DiscImage(DiscFormat::Vhd),
        ),
        case(
            "item p",
            Some("application/x-virtualbox-vmdk"),
            FileType::DiscImage(DiscFormat::Vmdk),
        ),
        case(
            "item p2",
            Some("application/x-vhdx-disk"),
            FileType::DiscImage(DiscFormat::Vhdx),
        ),
        case(
            "item q",
            Some("application/x-qemu-disk"),
            FileType::DiscImage(DiscFormat::Other),
        ),
    ];
    assert_types(&cases);
    for format in DiscFormat::ALL {
        assert!(
            FileType::ALL.contains(&FileType::DiscImage(format)),
            "{format:?} is a type"
        );
    }
}

/// `.vhd` names a virtual hard disk and VHDL source, `.obj` a 3D model
/// and a compiler's object file: a `text/` content type makes a `.vhd`
/// file source, and only a `model/` one makes an `.obj` file a model.
/// Without a content type both keep the extension's type.
///
/// parity: LOOK-015
#[test]
fn the_content_type_decides_between_the_two_kinds_of_vhd_and_obj_files() {
    let cases = [
        case("adder.vhd", Some("text/x-vhdl"), FileType::Code),
        case(
            "Server.vhd",
            Some("application/x-vhd-disk"),
            FileType::DiscImage(DiscFormat::Vhd),
        ),
        case("Server.vhd", None, FileType::DiscImage(DiscFormat::Vhd)),
        case("Teapot.obj", Some("model/obj"), FileType::Model3D),
        case("main.obj", Some("application/x-coff"), FileType::Document),
        case("main.obj", Some("application/octet-stream"), FileType::Document),
        case("Teapot.obj", None, FileType::Model3D),
    ];
    assert_types(&cases);
}

/// The content-type table is checked against GIO itself: the type GIO
/// guesses for each sample name, given alone with no extension, names the
/// expected type. A name this system's shared-mime-info does not know
/// (`application/octet-stream`) is skipped.
///
/// parity: LOOK-015
#[test]
fn the_content_types_gio_returns_name_their_types() {
    use crate::icons::ArchiveFormat as A;
    use crate::icons::DiscFormat as D;
    let samples = [
        ("a.rtf", FileType::WordProcessing(TextFormat::Rtf)),
        ("a.docx", FileType::WordProcessing(TextFormat::Doc)),
        ("a.docm", FileType::WordProcessing(TextFormat::Doc)),
        ("a.dotm", FileType::WordProcessing(TextFormat::Doc)),
        ("a.odt", FileType::WordProcessing(TextFormat::Odt)),
        ("a.pages", FileType::WordProcessing(TextFormat::Other)),
        ("a.abw", FileType::WordProcessing(TextFormat::Other)),
        ("a.wpd", FileType::WordProcessing(TextFormat::Other)),
        ("a.xlsx", FileType::Spreadsheet(SheetFormat::Xls)),
        ("a.xlsm", FileType::Spreadsheet(SheetFormat::Xls)),
        ("a.xlsb", FileType::Spreadsheet(SheetFormat::Xls)),
        ("a.xltm", FileType::Spreadsheet(SheetFormat::Xls)),
        ("a.ods", FileType::Spreadsheet(SheetFormat::Ods)),
        ("a.csv", FileType::Spreadsheet(SheetFormat::Csv)),
        ("a.tsv", FileType::Spreadsheet(SheetFormat::Other)),
        ("a.numbers", FileType::Spreadsheet(SheetFormat::Other)),
        ("a.pptx", FileType::Presentation(SlideFormat::Ppt)),
        ("a.pptm", FileType::Presentation(SlideFormat::Ppt)),
        ("a.ppsm", FileType::Presentation(SlideFormat::Ppt)),
        ("a.potm", FileType::Presentation(SlideFormat::Ppt)),
        ("a.odp", FileType::Presentation(SlideFormat::Odp)),
        ("a.pdf", FileType::Pdf),
        ("a.ttf", FileType::Font),
        ("a.woff2", FileType::Font),
        ("a.7z", FileType::Archive(A::SevenZ)),
        ("a.rar", FileType::Archive(A::Rar)),
        ("a.tar", FileType::Archive(A::Tar)),
        ("a.tar.gz", FileType::Archive(A::Tgz)),
        ("a.tar.bz2", FileType::Archive(A::Tbz2)),
        ("a.tar.xz", FileType::Archive(A::Txz)),
        ("a.tar.zst", FileType::Archive(A::Tzst)),
        ("a.gz", FileType::Archive(A::Gz)),
        ("a.bz2", FileType::Archive(A::Bz2)),
        ("a.xz", FileType::Archive(A::Xz)),
        ("a.zst", FileType::Archive(A::Zst)),
        ("a.lz", FileType::Archive(A::Lz)),
        ("a.tar.lz", FileType::Archive(A::Lz)),
        ("a.lz4", FileType::Archive(A::Lz4)),
        ("a.tar.lz4", FileType::Archive(A::Lz4)),
        ("a.lzma", FileType::Archive(A::Lzma)),
        ("a.tar.lzma", FileType::Archive(A::Lzma)),
        ("a.Z", FileType::Archive(A::Other)),
        ("a.tar.Z", FileType::Archive(A::Other)),
        ("a.cab", FileType::Archive(A::Cab)),
        ("a.iso", FileType::DiscImage(D::Iso)),
        ("a.img", FileType::DiscImage(D::Img)),
        ("a.vdi", FileType::DiscImage(D::Vdi)),
        ("a.dmg", FileType::DiscImage(D::Dmg)),
        ("a.vhdx", FileType::DiscImage(D::Vhdx)),
        ("a.vmdk", FileType::DiscImage(D::Vmdk)),
        ("a.qcow2", FileType::DiscImage(D::Other)),
        ("a.vhdl", FileType::Code),
        ("a.p7m", FileType::Certificate),
        ("a.crt", FileType::Certificate),
        ("a.sig", FileType::Certificate),
        ("a.epub", FileType::Ebook),
        ("a.deb", FileType::Package),
        ("a.msi", FileType::Package),
        ("a.psd", FileType::Design(DesignFormat::Psd)),
        ("a.kra", FileType::Design(DesignFormat::Kra)),
        ("a.xcf", FileType::Design(DesignFormat::Xcf)),
        ("a.stl", FileType::Model3D),
        ("a.ics", FileType::Calendar),
        ("a.vcf", FileType::Contact),
        ("a.eml", FileType::Mail),
        ("a.appimage", FileType::Executable),
    ];
    let mut checked = 0;
    for (name, expected) in samples {
        let (content_type, _) = gio::content_type_guess(Some(name), None);
        if content_type == "application/octet-stream" {
            eprintln!("skipped {name}: this system's shared-mime-info does not know it");
            continue;
        }
        let file_type = FileType::of("item", Some(&content_type));
        assert_eq!(file_type, expected, "{name}, which GIO calls {content_type}");
        checked += 1;
    }
    eprintln!("checked {checked} of {} names against GIO", samples.len());
}

/// An Illustrator drawing shows "AI" by its extension, though GIO may
/// call it a PDF, as it is one inside; and a PDF stays a PDF.
///
/// parity: LOOK-015
#[test]
fn an_illustrator_drawing_is_not_a_pdf() {
    let drawing = FileType::of("Logo draft.ai", Some("application/pdf"));
    assert_eq!(drawing, FileType::Design(DesignFormat::Ai));
    assert_eq!(drawing.icon(48), Icon::TypeDesignAiColor48);
    assert_eq!(
        FileType::of("Logo draft.pdf", Some("application/pdf")),
        FileType::Pdf
    );
}

/// parity: LOOK-015
#[test]
fn extensions_are_lower_cased() {
    assert_eq!(extension("Quarterly report.DOCX"), "docx");
    assert_eq!(extension("archive.tar.gz"), "gz");
    assert_eq!(extension("README"), "readme");
}

/// parity: ARC-001
#[test]
fn zip_is_detected_by_name_in_any_case_or_by_content_type() {
    assert!(is_zip("Brand kit.ZIP", None));
    assert!(is_zip("download", Some("application/x-zip-compressed")));
    assert!(!is_zip("notes.zip.txt", Some("text/plain")));
}

/// Each picture is drawn with the design nearest its size: rows (21
/// pixels) the 20-pixel one, small and medium tiles (28, 40) the
/// 32-pixel one, large tiles and the details pane (56, 83, 96) the
/// 48-pixel one.
#[test]
fn each_size_is_drawn_with_the_nearest_design() {
    assert_eq!(FileType::Document.icon(21), Icon::DocumentColor20);
    assert_eq!(FileType::Document.icon(28), Icon::DocumentColor32);
    assert_eq!(FileType::Document.icon(40), Icon::DocumentColor32);
    assert_eq!(FileType::Document.icon(56), Icon::DocumentColor48);
    assert_eq!(FileType::Image.icon(83), Icon::ImageColor48);
    assert_eq!(FileType::Pdf.icon(21), Icon::TypePdfColor20);
    assert_eq!(FileType::Pdf.icon(96), Icon::TypePdfPdfColor48);
    assert_eq!(
        FileType::Code.icon(96),
        Icon::CodeColor24,
        "code's largest design"
    );
}

/// The unlabelled picture of `file_type`'s family, for a format of a
/// family that shares one colour and symbol, else `None`.
fn family(file_type: FileType) -> Option<FileType> {
    match file_type {
        FileType::WordProcessing(_) => Some(FileType::WordProcessing(TextFormat::Other)),
        FileType::Spreadsheet(_) => Some(FileType::Spreadsheet(SheetFormat::Other)),
        FileType::Presentation(_) => Some(FileType::Presentation(SlideFormat::Other)),
        FileType::Archive(_) => Some(FileType::Archive(ArchiveFormat::Other)),
        FileType::DiscImage(_) => Some(FileType::DiscImage(DiscFormat::Other)),
        _ => None,
    }
}

/// Whether `file_type`'s format name is drawn at `size` pixels: never at
/// 20, and a name too wide for the 32-pixel page only at 48.
const fn named_at(file_type: FileType, size: i32) -> bool {
    let wide = matches!(
        file_type,
        FileType::Archive(ArchiveFormat::Lzma)
            | FileType::DiscImage(DiscFormat::Vhdx | DiscFormat::Vmdk | DiscFormat::Qcow)
    );
    match size {
        20 => false,
        32 => !wide,
        _ => true,
    }
}

/// Every type has a picture of its own where its format's name is drawn,
/// so one type can be told from another by its icon (owner, 2026-12-20).
/// Where no name is drawn (20 pixels, and 32 for VHDX, VMDK, LZMA and
/// QCOW), the formats of a family with one colour and symbol (word
/// processing, spreadsheets, presentations, archives, disc images) show
/// the family's picture, which no other type shows; every other type,
/// each design format included, keeps its own.
///
/// parity: LOOK-015
#[test]
fn every_type_has_a_picture_of_its_own_and_families_share_one_where_no_name_is_drawn() {
    let shown = |file_type: FileType, size: i32| match family(file_type) {
        Some(family) if !named_at(file_type, size) => family,
        _ => file_type,
    };
    for size in [20, 32, 48] {
        for a in FileType::ALL {
            for b in FileType::ALL {
                assert_eq!(
                    a.icon(size) == b.icon(size),
                    shown(a, size) == shown(b, size),
                    "{a:?} and {b:?} at {size} pixels"
                );
            }
            assert_eq!(a.icon(size), shown(a, size).icon(size), "{a:?} at {size} pixels");
        }
    }
    let at_48: BTreeSet<&str> = FileType::ALL
        .iter()
        .map(|file_type| file_type.icon(48).name())
        .collect();
    assert_eq!(at_48.len(), FileType::ALL.len(), "each its own at 48 pixels");
}

/// Turns format names back on when dropped, so a failing assertion
/// leaves no later test on this thread drawing pictures without names.
struct FormatNamesShown;

impl Drop for FormatNamesShown {
    fn drop(&mut self) {
        follow_format_names(true);
    }
}

/// With "Show format names on file icons" off (as in Pure Windows mode),
/// every type shows its pictures without a name at every size: a format
/// of a one-colour family its family's, a PDF the page without "PDF", and
/// a design format its own colour and symbol, as the setting hides names,
/// not colours. Each change counts a new generation of the file icons, so
/// the views draw their items again; following the same value again does
/// not.
///
/// parity: LOOK-015
#[test]
fn format_names_off_shows_every_type_without_its_name() {
    let _shown_again = FormatNamesShown;
    let before = crate::icons::file_icons::generation();
    follow_format_names(true);
    assert_eq!(
        crate::icons::file_icons::generation(),
        before,
        "no change, no redraw"
    );
    let named: Vec<[Icon; 3]> = FileType::ALL
        .iter()
        .map(|file_type| [20, 32, 48].map(|size| file_type.icon(size)))
        .collect();

    follow_format_names(false);
    assert!(!format_names_shown());
    assert_ne!(
        crate::icons::file_icons::generation(),
        before,
        "the views draw again"
    );
    for (file_type, named) in FileType::ALL.into_iter().zip(&named) {
        let plain = [20, 32, 48].map(|size| file_type.icon(size));
        match (file_type, family(file_type)) {
            (_, Some(family)) => {
                follow_format_names(true);
                let family_designs = [20, 32, 48].map(|size| family.icon(size));
                follow_format_names(false);
                assert_eq!(plain, family_designs, "{file_type:?} shows its family's");
            }
            (FileType::Design(DesignFormat::Other), None) => assert_eq!(plain, *named),
            (FileType::Design(_), None) => {
                assert_eq!(plain[0], named[0], "{file_type:?} keeps its 20-pixel design");
                for (shown, labelled) in plain[1..].iter().zip(&named[1..]) {
                    assert_ne!(shown, labelled, "{file_type:?} drops its name");
                    let name = labelled.name();
                    let (stem, size) = name.split_at(name.len() - "-48-color".len());
                    assert_eq!(
                        shown.name(),
                        format!("{stem}-plain{size}"),
                        "{file_type:?}: {labelled:?} without its name"
                    );
                }
            }
            (FileType::Pdf, None) => assert_eq!(
                plain,
                [Icon::TypePdfColor20, Icon::TypePdfColor32, Icon::TypePdfColor48],
                "PDF's page without its name"
            ),
            (_, None) => assert_eq!(plain, *named, "{file_type:?} names no format"),
        }
    }
    let designs = FileType::ALL
        .iter()
        .filter(|file_type| matches!(file_type, FileType::Design(_)));
    let design_pictures: BTreeSet<&str> = designs
        .clone()
        .map(|file_type| file_type.icon(48).name())
        .collect();
    assert_eq!(design_pictures.len(), designs.count(), "each its own colours");

    let off = crate::icons::file_icons::generation();
    follow_format_names(true);
    assert_ne!(
        crate::icons::file_icons::generation(),
        off,
        "the views draw again"
    );
    let again: Vec<[Icon; 3]> = FileType::ALL
        .iter()
        .map(|file_type| [20, 32, 48].map(|size| file_type.icon(size)))
        .collect();
    assert_eq!(again, named, "the names come back");
}

/// Every design of every type is bundled as an SVG file that loads, at
/// the size it is drawn for, and draws something: a tenth of its square
/// at least, as the thin code glyph does.
#[gtk::test]
fn every_type_picture_is_a_bundled_drawing_that_loads() {
    for file_type in FileType::ALL {
        for design in [20, 32, 48] {
            let icon = file_type.icon(design);
            let bytes = crate::icons::bundled_svg(icon, "mimetypes")
                .unwrap_or_else(|| panic!("{icon:?} is bundled under mimetypes"));
            let loader = PixbufLoader::with_type("svg").expect("GDK-Pixbuf reads SVG");
            loader.set_size(design, design);
            loader.write_bytes(&bytes).expect("a readable drawing");
            loader.close().expect("a complete drawing");
            let pixbuf = loader.pixbuf().expect("a drawn picture");
            assert_eq!((pixbuf.width(), pixbuf.height()), (design, design), "{icon:?}");
            let drawn = pixbuf
                .read_pixel_bytes()
                .iter()
                .skip(3)
                .step_by(4)
                .filter(|alpha| **alpha > 0)
                .count();
            let area = usize::try_from(design * design).expect("a small area");
            assert!(drawn > area / 10, "{icon:?} draws a tenth of its square at least");
        }
    }
}
