// SPDX-License-Identifier: AGPL-3.0-only
//! Which colour art a file gets: its type, from its extension or, for a name
//! without a known one, its content type.
//!
//! Replaces the `map` of `fileIcon` and `isZipEntry` in `v2.0.0:desktop/ui/app.js`.
//! Every common type has a picture of its own, as Windows 11 File Explorer
//! shows one for each type (owner, 2026-12-20). Documents, pictures, videos
//! and audio keep their Fluent colour icons; each other type is Fluent's
//! colour page in the type's colours with a white Fluent glyph on
//! it, written by `native/tools/build_file_type_icons.py` (owner,
//! 2026-12-20). An open icon set cannot use Office or Adobe logos (owner,
//! 2026-09-27), so a page names at most its format, such as "PDF", in
//! capitals from 32 pixels up: the families keep one colour each and the
//! name tells their formats apart, Word's from `OpenDocument`'s for one,
//! and an archive's or disc image's by its extension ("7Z", "TAR.XZ",
//! "ISO"), while each design format takes its programs' colour family
//! (owner, 2026-12-20) and each language or data format a colour of its own
//! (owner, 2026-12-22).

mod formats;

use std::cell::Cell;

pub(crate) use self::formats::{CodeFormat, ConfigFormat, PlainFormat, ScriptFormat, WebFormat};
use crate::icons::Icon;

thread_local! {
    /// Whether pictures name their format, as Settings' "Show format
    /// names on file icons" says.
    static FORMAT_NAMES: Cell<bool> = const { Cell::new(true) };
}

/// Follows Settings' "Show format names on file icons" (off in Pure
/// Windows mode, as Windows' type icons come from the apps and carry no
/// name the app adds): when it changed, every view draws its items again,
/// as for new file icons.
pub(crate) fn follow_format_names(shown: bool) {
    if FORMAT_NAMES.replace(shown) != shown {
        super::file_icons::count_new_generation();
    }
}

/// Whether pictures name their format.
pub(crate) fn format_names_shown() -> bool {
    FORMAT_NAMES.get()
}

/// The kind of file a colour icon shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FileType {
    /// Every file of no other type.
    Document,
    /// Plain text, markup such as Markdown, and logs.
    Text(PlainFormat),
    /// Spreadsheets and CSV files.
    Spreadsheet(SheetFormat),
    /// Pictures.
    Image,
    /// Videos.
    Video,
    /// Music and other audio.
    Audio,
    /// Source code, JSON, XML and other structured text.
    Code(CodeFormat),
    /// PDFs.
    Pdf,
    /// Archives other than ZIP (7z, TAR and its compressed forms, RAR).
    Archive(ArchiveFormat),
    /// Programs.
    Executable,
    /// Shell, batch and `PowerShell` scripts.
    Script(ScriptFormat),
    /// `.desktop` launchers and Windows shortcuts.
    Shortcut,
    /// Word-processing documents: Word, `OpenDocument` text, RTF.
    WordProcessing(TextFormat),
    /// Slide presentations.
    Presentation(SlideFormat),
    /// Web pages and Internet shortcuts.
    Web(WebFormat),
    /// Fonts.
    Font,
    /// Disc and virtual disk images.
    DiscImage(DiscFormat),
    /// Settings files and system files such as libraries and drivers.
    Config(ConfigFormat),
    /// Installer packages.
    Package,
    /// E-books and comic books.
    Ebook,
    /// Calendars and events.
    Calendar,
    /// Contacts.
    Contact,
    /// E-mail messages and mailboxes.
    Mail,
    /// Certificates, keys and signatures.
    Certificate,
    /// Databases.
    Database,
    /// 3D models.
    Model3D,
    /// Pictures in the working formats of drawing, layout and painting
    /// programs, with their layers.
    Design(DesignFormat),
}

/// The format named on a word-processing document's page. Each family
/// keeps one colour; the name tells its formats apart (owner, 2026-12-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TextFormat {
    /// A format with no name of its own on the page (`.pages`, `.abw`,
    /// `.wpd`), and the picture Settings > File icons offers for the
    /// family: no format's name is stamped on a file of another.
    Other,
    /// Word's formats.
    Doc,
    /// `OpenDocument` text.
    Odt,
    /// Rich Text Format.
    Rtf,
}

/// The format named on a spreadsheet's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SheetFormat {
    /// A format with no name of its own on the page (`.numbers`, `.tsv`),
    /// and the family's picture in Settings > File icons.
    Other,
    /// Excel's formats.
    Xls,
    /// `OpenDocument` spreadsheets.
    Ods,
    /// Comma-separated values.
    Csv,
}

/// The format named on a presentation's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SlideFormat {
    /// A format with no name of its own on the page (Keynote's), and the
    /// family's picture in Settings > File icons.
    Other,
    /// `PowerPoint`'s formats.
    Ppt,
    /// `OpenDocument` presentations.
    Odp,
}

/// The format named on a design file's page, in capitals on a page in the
/// colour family of the programs that make it, never a vendor's tile,
/// lettering or logo (owner, 2026-12-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DesignFormat {
    /// The family's picture in Settings > File icons, which names no
    /// program's format; every design format has a picture of its own.
    Other,
    /// Photoshop documents.
    Psd,
    /// Illustrator drawings.
    Ai,
    /// Encapsulated `PostScript`. Plain `PostScript` (`.ps`) is a
    /// document, as before.
    Eps,
    /// `InDesign` layouts.
    Indd,
    /// GIMP images.
    Xcf,
    /// Krita images.
    Kra,
    /// `OpenRaster` images.
    Ora,
}

/// The format named on an archive's page: its extension, the double one of
/// a compressed TAR archive included, so `Sources.tar.gz` says "TAR.GZ" and
/// `Sources.tgz` "TGZ" (owner, 2026-12-22). All of them share the archive
/// colour and the zipper. A double ending is too wide for the 32-pixel page,
/// which says "TGZ" instead; any other name too wide for it keeps the
/// unlabelled picture there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArchiveFormat {
    /// A format without a picture of its own (`.lzma`, too wide a name),
    /// and the archive picture Settings > File icons offers.
    Other,
    /// 7z archives.
    SevenZ,
    /// RAR archives.
    Rar,
    /// TAR archives.
    Tar,
    /// gzip files.
    Gz,
    /// `.tgz`, a TAR archive compressed with gzip.
    Tgz,
    /// `.tar.gz`, the same: "TGZ" at 32 pixels.
    TarGz,
    /// bzip2 files.
    Bz2,
    /// `.tbz2`, a TAR archive compressed with bzip2.
    Tbz2,
    /// `.tar.bz2`, the same: "TBZ2" at 32 pixels.
    TarBz2,
    /// xz files.
    Xz,
    /// `.txz`, a TAR archive compressed with xz.
    Txz,
    /// `.tar.xz`, the same: "TXZ" at 32 pixels.
    TarXz,
    /// Zstandard files.
    Zst,
    /// `.tzst`, a TAR archive compressed with Zstandard.
    Tzst,
    /// `.tar.zst`, the same: "TZST" at 32 pixels.
    TarZst,
    /// lzip files.
    Lz,
    /// LZ4 files.
    Lz4,
    /// Cabinet files.
    Cab,
    /// LZMA files, `.tar.lzma` too: named at 48 pixels only, as "LZMA"
    /// is too wide for the 32-pixel page.
    Lzma,
}

/// The format named on a disc image's page, by its extension as for
/// archives. All of them share the disc colour and the disc. A name too
/// wide for the 32-pixel page but not the 48-pixel one (VHDX, VMDK, QCOW)
/// is named at 48 pixels only; QCOW2, too wide for both, is never named
/// (owner, 2026-12-20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DiscFormat {
    /// A format whose name fits no page (`.qcow2`), and the disc-image
    /// picture Settings > File icons offers.
    Other,
    /// ISO disc images.
    Iso,
    /// Raw disk images.
    Img,
    /// Virtual hard disks.
    Vhd,
    /// `VirtualBox` disk images.
    Vdi,
    /// Apple disk images.
    Dmg,
    /// Hyper-V virtual hard disks, named at 48 pixels only.
    Vhdx,
    /// `VMware` virtual disks, named at 48 pixels only.
    Vmdk,
    /// QEMU disk images of the first format (`.qcow`), named at 48 pixels
    /// only. A `.qcow2` file is [`DiscFormat::Other`].
    Qcow,
}

impl ArchiveFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [ArchiveFormat; 20] = [
        ArchiveFormat::Other,
        ArchiveFormat::SevenZ,
        ArchiveFormat::Rar,
        ArchiveFormat::Tar,
        ArchiveFormat::Gz,
        ArchiveFormat::Tgz,
        ArchiveFormat::TarGz,
        ArchiveFormat::Bz2,
        ArchiveFormat::Tbz2,
        ArchiveFormat::TarBz2,
        ArchiveFormat::Xz,
        ArchiveFormat::Txz,
        ArchiveFormat::TarXz,
        ArchiveFormat::Zst,
        ArchiveFormat::Tzst,
        ArchiveFormat::TarZst,
        ArchiveFormat::Lz,
        ArchiveFormat::Lz4,
        ArchiveFormat::Cab,
        ArchiveFormat::Lzma,
    ];

    /// The format's 20-, 32- and 48-pixel designs.
    #[expect(clippy::too_many_lines, reason = "one arm per format")]
    const fn designs(self) -> [Icon; 3] {
        match self {
            ArchiveFormat::Other => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveColor32,
                Icon::TypeArchiveColor48,
            ],
            ArchiveFormat::SevenZ => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchive7zColor32,
                Icon::TypeArchive7zColor48,
            ],
            ArchiveFormat::Rar => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveRarColor32,
                Icon::TypeArchiveRarColor48,
            ],
            ArchiveFormat::Tar => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTarColor32,
                Icon::TypeArchiveTarColor48,
            ],
            ArchiveFormat::Gz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveGzColor32,
                Icon::TypeArchiveGzColor48,
            ],
            ArchiveFormat::Tgz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTgzColor32,
                Icon::TypeArchiveTgzColor48,
            ],
            ArchiveFormat::TarGz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTgzColor32,
                Icon::TypeArchiveTarGzColor48,
            ],
            ArchiveFormat::Bz2 => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveBz2Color32,
                Icon::TypeArchiveBz2Color48,
            ],
            ArchiveFormat::Tbz2 => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTbz2Color32,
                Icon::TypeArchiveTbz2Color48,
            ],
            ArchiveFormat::TarBz2 => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTbz2Color32,
                Icon::TypeArchiveTarBz2Color48,
            ],
            ArchiveFormat::Xz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveXzColor32,
                Icon::TypeArchiveXzColor48,
            ],
            ArchiveFormat::Txz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTxzColor32,
                Icon::TypeArchiveTxzColor48,
            ],
            ArchiveFormat::TarXz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTxzColor32,
                Icon::TypeArchiveTarXzColor48,
            ],
            ArchiveFormat::Zst => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveZstColor32,
                Icon::TypeArchiveZstColor48,
            ],
            ArchiveFormat::Tzst => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTzstColor32,
                Icon::TypeArchiveTzstColor48,
            ],
            ArchiveFormat::TarZst => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveTzstColor32,
                Icon::TypeArchiveTarZstColor48,
            ],
            ArchiveFormat::Lz => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveLzColor32,
                Icon::TypeArchiveLzColor48,
            ],
            ArchiveFormat::Lz4 => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveLz4Color32,
                Icon::TypeArchiveLz4Color48,
            ],
            ArchiveFormat::Cab => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveCabColor32,
                Icon::TypeArchiveCabColor48,
            ],
            ArchiveFormat::Lzma => [
                Icon::TypeArchiveColor20,
                Icon::TypeArchiveColor32,
                Icon::TypeArchiveLzmaColor48,
            ],
        }
    }
}

impl DiscFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [DiscFormat; 9] = [
        DiscFormat::Other,
        DiscFormat::Iso,
        DiscFormat::Img,
        DiscFormat::Vhd,
        DiscFormat::Vdi,
        DiscFormat::Dmg,
        DiscFormat::Vhdx,
        DiscFormat::Vmdk,
        DiscFormat::Qcow,
    ];

    /// The format's 20-, 32- and 48-pixel designs.
    const fn designs(self) -> [Icon; 3] {
        match self {
            DiscFormat::Other => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageColor32,
                Icon::TypeDiscImageColor48,
            ],
            DiscFormat::Iso => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageIsoColor32,
                Icon::TypeDiscImageIsoColor48,
            ],
            DiscFormat::Img => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageImgColor32,
                Icon::TypeDiscImageImgColor48,
            ],
            DiscFormat::Vhd => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageVhdColor32,
                Icon::TypeDiscImageVhdColor48,
            ],
            DiscFormat::Vdi => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageVdiColor32,
                Icon::TypeDiscImageVdiColor48,
            ],
            DiscFormat::Dmg => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageDmgColor32,
                Icon::TypeDiscImageDmgColor48,
            ],
            DiscFormat::Vhdx => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageColor32,
                Icon::TypeDiscImageVhdxColor48,
            ],
            DiscFormat::Vmdk => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageColor32,
                Icon::TypeDiscImageVmdkColor48,
            ],
            DiscFormat::Qcow => [
                Icon::TypeDiscImageColor20,
                Icon::TypeDiscImageColor32,
                Icon::TypeDiscImageQcowColor48,
            ],
        }
    }
}

/// The 20-, 32- and 48-pixel designs of a format, with its name and
/// without.
#[derive(Debug, Clone, Copy)]
struct Designs {
    /// The designs while pictures name their format.
    named: [Icon; 3],
    /// The same pictures without the name.
    plain: [Icon; 3],
}

impl Designs {
    /// `plain`, with the name on the two larger designs: `medium` and
    /// `large`.
    const fn labelled(plain: [Icon; 3], medium: Icon, large: Icon) -> Self {
        let [small, ..] = plain;
        Self {
            named: [small, medium, large],
            plain,
        }
    }

    /// `designs`, which name no format.
    const fn unnamed(designs: [Icon; 3]) -> Self {
        Self {
            named: designs,
            plain: designs,
        }
    }
}

/// Which of the designs of a colour icon is drawn. Each is made for one
/// size, so a file is drawn with the design nearest the size it is shown
/// at ("the 16/20/32/48 variant nearest the drawn size" in the approved
/// icon mapping; no picture is drawn below 19 pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Design {
    /// The 20-pixel design, up to 26 pixels.
    Small,
    /// The 32-pixel design, from 27 to 40 pixels.
    Medium,
    /// The 48-pixel design, above 40 pixels.
    Large,
}

impl Design {
    /// The design nearest `size` pixels.
    const fn nearest(size: i32) -> Self {
        if size <= 26 {
            Design::Small
        } else if size <= 40 {
            Design::Medium
        } else {
            Design::Large
        }
    }
}

impl FileType {
    /// Every type, for the tests.
    #[cfg(test)]
    pub(crate) fn all() -> Vec<FileType> {
        let mut all = vec![
            FileType::Document,
            FileType::Spreadsheet(SheetFormat::Other),
            FileType::Spreadsheet(SheetFormat::Xls),
            FileType::Spreadsheet(SheetFormat::Ods),
            FileType::Spreadsheet(SheetFormat::Csv),
            FileType::Image,
            FileType::Video,
            FileType::Audio,
            FileType::Pdf,
            FileType::Executable,
            FileType::Shortcut,
            FileType::WordProcessing(TextFormat::Other),
            FileType::WordProcessing(TextFormat::Doc),
            FileType::WordProcessing(TextFormat::Odt),
            FileType::WordProcessing(TextFormat::Rtf),
            FileType::Presentation(SlideFormat::Other),
            FileType::Presentation(SlideFormat::Ppt),
            FileType::Presentation(SlideFormat::Odp),
            FileType::Font,
            FileType::Package,
            FileType::Ebook,
            FileType::Calendar,
            FileType::Contact,
            FileType::Mail,
            FileType::Certificate,
            FileType::Database,
            FileType::Model3D,
            FileType::Design(DesignFormat::Other),
            FileType::Design(DesignFormat::Psd),
            FileType::Design(DesignFormat::Ai),
            FileType::Design(DesignFormat::Eps),
            FileType::Design(DesignFormat::Indd),
            FileType::Design(DesignFormat::Xcf),
            FileType::Design(DesignFormat::Kra),
            FileType::Design(DesignFormat::Ora),
        ];
        all.extend(PlainFormat::ALL.map(FileType::Text));
        all.extend(CodeFormat::ALL.map(FileType::Code));
        all.extend(ScriptFormat::ALL.map(FileType::Script));
        all.extend(WebFormat::ALL.map(FileType::Web));
        all.extend(ConfigFormat::ALL.map(FileType::Config));
        all.extend(ArchiveFormat::ALL.map(FileType::Archive));
        all.extend(DiscFormat::ALL.map(FileType::DiscImage));
        all
    }

    /// The type of a file called `name` whose content type GIO reported as
    /// `content_type`. The extension decides when it is a known one, as in
    /// app.js; otherwise the content type does, and any other file is a
    /// [`FileType::Document`].
    ///
    /// Two extensions name two kinds of file, so the content type decides
    /// when there is one: `.vhd` is a virtual hard disk or VHDL source,
    /// which a `text/` type marks, and `.obj` a 3D model only when GIO
    /// says `model/`, else a compiler's object file. Without a content
    /// type, as from the disk usage view or the file operation dialogs,
    /// they keep the extension's type.
    ///
    /// Known limits of GIO's answer: a fixed-size VHD has its `conectix`
    /// signature only in its footer, at the end of the file, which GIO's
    /// sniffing does not read, so GIO says `text/x-vhdl` and such a disk
    /// shows as code. On SMB, where the listing asks for the fast content
    /// type (by name only), GIO says `application/x-coff` for `.obj`, so a
    /// 3D model there shows as a document, as an object file does.
    pub(crate) fn of(name: &str, content_type: Option<&str>) -> Self {
        let extension = extension(name);
        let content_type = content_type.map(str::to_ascii_lowercase);
        let by_extension = match (extension.as_str(), content_type.as_deref()) {
            ("vhd", Some(content)) if content.starts_with("text/") => None,
            ("obj", Some(content)) if !content.starts_with("model/") => None,
            _ => Self::for_extension(&extension),
        };
        let by_content = content_type.as_deref().and_then(Self::for_content_type);
        by_extension.or(by_content).unwrap_or(FileType::Document)
    }

    /// The type of a lower-cased extension, `None` for an unknown one. An
    /// exhaustive table, hence its length. `.key` is a private key, as it
    /// mostly is on Linux, not a Keynote presentation, and `.ai` an
    /// Illustrator drawing, though GIO may call it a PDF.
    #[expect(clippy::too_many_lines, reason = "one arm per type")]
    fn for_extension(extension: &str) -> Option<Self> {
        let file_type = match extension {
            "txt" => FileType::Text(PlainFormat::Txt),
            "md" | "markdown" => FileType::Text(PlainFormat::Md),
            "rst" => FileType::Text(PlainFormat::Rst),
            "log" => FileType::Text(PlainFormat::Log),
            "xls" | "xlsx" | "xlsm" | "xlt" | "xltx" => FileType::Spreadsheet(SheetFormat::Xls),
            "numbers" | "tsv" => FileType::Spreadsheet(SheetFormat::Other),
            "ods" | "ots" | "fods" => FileType::Spreadsheet(SheetFormat::Ods),
            "csv" => FileType::Spreadsheet(SheetFormat::Csv),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg" | "tif" | "tiff" | "heic" | "avif"
            | "jxl" | "ico" => FileType::Image,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "mpg" | "mpeg" | "wmv" | "flv" | "ogv"
            | "3gp" => FileType::Video,
            "mp3" | "flac" | "ogg" | "oga" | "opus" | "wav" | "m4a" | "aac" | "wma" | "aif" | "aiff"
            | "mid" | "midi" => FileType::Audio,
            "json" => FileType::Code(CodeFormat::Json),
            "yaml" | "yml" => FileType::Code(CodeFormat::Yaml),
            "toml" => FileType::Code(CodeFormat::Toml),
            "xml" => FileType::Code(CodeFormat::Xml),
            "sql" => FileType::Code(CodeFormat::Sql),
            "css" => FileType::Code(CodeFormat::Css),
            "scss" => FileType::Code(CodeFormat::Scss),
            "sass" => FileType::Code(CodeFormat::Sass),
            "less" => FileType::Code(CodeFormat::Less),
            "js" | "mjs" | "cjs" => FileType::Code(CodeFormat::Js),
            "jsx" => FileType::Code(CodeFormat::Jsx),
            "ts" => FileType::Code(CodeFormat::Ts),
            "tsx" => FileType::Code(CodeFormat::Tsx),
            "php" => FileType::Code(CodeFormat::Php),
            "py" => FileType::Code(CodeFormat::Py),
            "rs" => FileType::Code(CodeFormat::Rs),
            "c" => FileType::Code(CodeFormat::C),
            "h" => FileType::Code(CodeFormat::H),
            "cpp" | "cc" | "cxx" => FileType::Code(CodeFormat::Cpp),
            "hpp" => FileType::Code(CodeFormat::Hpp),
            "cs" => FileType::Code(CodeFormat::Cs),
            "go" => FileType::Code(CodeFormat::Go),
            "java" => FileType::Code(CodeFormat::Java),
            "kt" => FileType::Code(CodeFormat::Kt),
            "swift" => FileType::Code(CodeFormat::Swift),
            "rb" => FileType::Code(CodeFormat::Rb),
            "lua" => FileType::Code(CodeFormat::Lua),
            "vue" => FileType::Code(CodeFormat::Vue),
            "pdf" => FileType::Pdf,
            "7z" => FileType::Archive(ArchiveFormat::SevenZ),
            "rar" => FileType::Archive(ArchiveFormat::Rar),
            "tar" => FileType::Archive(ArchiveFormat::Tar),
            "gz" => FileType::Archive(ArchiveFormat::Gz),
            "tgz" => FileType::Archive(ArchiveFormat::Tgz),
            "tar.gz" => FileType::Archive(ArchiveFormat::TarGz),
            "bz2" => FileType::Archive(ArchiveFormat::Bz2),
            "tbz2" => FileType::Archive(ArchiveFormat::Tbz2),
            "tar.bz2" => FileType::Archive(ArchiveFormat::TarBz2),
            "xz" => FileType::Archive(ArchiveFormat::Xz),
            "txz" => FileType::Archive(ArchiveFormat::Txz),
            "tar.xz" => FileType::Archive(ArchiveFormat::TarXz),
            "zst" => FileType::Archive(ArchiveFormat::Zst),
            "tzst" => FileType::Archive(ArchiveFormat::Tzst),
            "tar.zst" => FileType::Archive(ArchiveFormat::TarZst),
            "lz" => FileType::Archive(ArchiveFormat::Lz),
            "lz4" => FileType::Archive(ArchiveFormat::Lz4),
            "cab" => FileType::Archive(ArchiveFormat::Cab),
            "lzma" => FileType::Archive(ArchiveFormat::Lzma),
            "z" | "taz" => FileType::Archive(ArchiveFormat::Other),
            "exe" | "com" | "appimage" | "run" => FileType::Executable,
            "sh" => FileType::Script(ScriptFormat::Sh),
            "bash" => FileType::Script(ScriptFormat::Bash),
            "zsh" => FileType::Script(ScriptFormat::Zsh),
            "fish" => FileType::Script(ScriptFormat::Fish),
            "bat" => FileType::Script(ScriptFormat::Bat),
            "cmd" => FileType::Script(ScriptFormat::Cmd),
            "vbs" => FileType::Script(ScriptFormat::Vbs),
            "ps1" | "psm1" => FileType::Script(ScriptFormat::Ps1),
            "desktop" | "lnk" => FileType::Shortcut,
            "doc" | "docx" | "docm" | "dot" | "dotx" => FileType::WordProcessing(TextFormat::Doc),
            "pages" | "abw" | "wpd" => FileType::WordProcessing(TextFormat::Other),
            "odt" | "ott" | "fodt" => FileType::WordProcessing(TextFormat::Odt),
            "rtf" => FileType::WordProcessing(TextFormat::Rtf),
            "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "pot" | "potx" => {
                FileType::Presentation(SlideFormat::Ppt)
            }
            "odp" | "otp" | "fodp" => FileType::Presentation(SlideFormat::Odp),
            "psd" | "psb" => FileType::Design(DesignFormat::Psd),
            "ai" => FileType::Design(DesignFormat::Ai),
            "eps" => FileType::Design(DesignFormat::Eps),
            "indd" | "idml" | "indt" => FileType::Design(DesignFormat::Indd),
            "xcf" => FileType::Design(DesignFormat::Xcf),
            "kra" => FileType::Design(DesignFormat::Kra),
            "ora" => FileType::Design(DesignFormat::Ora),
            "html" | "htm" | "xhtml" => FileType::Web(WebFormat::Html),
            "url" => FileType::Web(WebFormat::Url),
            "mht" | "mhtml" | "webloc" => FileType::Web(WebFormat::Other),
            "ttf" | "otf" | "ttc" | "woff" | "woff2" | "pfb" | "pfa" | "fon" => FileType::Font,
            "iso" => FileType::DiscImage(DiscFormat::Iso),
            "img" => FileType::DiscImage(DiscFormat::Img),
            "vhd" => FileType::DiscImage(DiscFormat::Vhd),
            "vdi" => FileType::DiscImage(DiscFormat::Vdi),
            "dmg" => FileType::DiscImage(DiscFormat::Dmg),
            "vhdx" => FileType::DiscImage(DiscFormat::Vhdx),
            "vmdk" => FileType::DiscImage(DiscFormat::Vmdk),
            "qcow" => FileType::DiscImage(DiscFormat::Qcow),
            "qcow2" => FileType::DiscImage(DiscFormat::Other),
            "ini" => FileType::Config(ConfigFormat::Ini),
            "cfg" => FileType::Config(ConfigFormat::Cfg),
            "conf" => FileType::Config(ConfigFormat::Conf),
            "inf" => FileType::Config(ConfigFormat::Inf),
            "reg" => FileType::Config(ConfigFormat::Reg),
            "dll" => FileType::Config(ConfigFormat::Dll),
            "so" => FileType::Config(ConfigFormat::So),
            "sys" => FileType::Config(ConfigFormat::Sys),
            "config" | "properties" | "drv" | "ocx" => FileType::Config(ConfigFormat::Other),
            "msi" | "msix" | "appx" | "deb" | "rpm" | "flatpak" | "flatpakref" | "flatpakrepo" | "snap"
            | "apk" | "pkg" => FileType::Package,
            "epub" | "mobi" | "azw" | "azw3" | "fb2" | "djvu" | "cbz" | "cbr" => FileType::Ebook,
            "ics" | "ical" | "ifb" | "vcs" => FileType::Calendar,
            "vcf" | "vcard" => FileType::Contact,
            "eml" | "emlx" | "msg" | "mbox" => FileType::Mail,
            "crt" | "cer" | "pem" | "der" | "p12" | "pfx" | "p7b" | "p7c" | "csr" | "key" | "pub" | "gpg"
            | "pgp" | "asc" | "sig" => FileType::Certificate,
            "db" | "sqlite" | "sqlite3" | "db3" | "mdb" | "accdb" | "odb" | "dbf" => FileType::Database,
            "stl" | "obj" | "3mf" | "gltf" | "glb" | "blend" | "fbx" | "ply" | "dae" | "step" | "stp"
            | "3ds" => FileType::Model3D,
            _ => return None,
        };
        Some(file_type)
    }

    /// The type of a lower-cased GIO content type, `None` when it says
    /// nothing the icons show. GIO returns the canonical names of
    /// shared-mime-info, in their case (`…macroEnabled.12`), which
    /// [`Self::of`] lowers, as MIME types compare without case; aliases
    /// are kept beside them for other sources. An exhaustive table, hence
    /// its length.
    #[expect(clippy::too_many_lines, reason = "one arm per type")]
    fn for_content_type(content_type: &str) -> Option<Self> {
        let (family, subtype) = content_type.split_once('/')?;
        if let Some(source) = Self::for_source_type(family, subtype) {
            return Some(source);
        }
        let file_type = match (family, subtype) {
            // A type of its own first: some are named in the families of
            // pictures and text, which take the rest after them.
            ("image", "vnd.djvu")
            | (
                "application",
                "epub+zip" | "x-mobipocket-ebook" | "x-fictionbook+xml" | "vnd.comicbook+zip"
                | "vnd.comicbook-rar",
            ) => FileType::Ebook,
            ("text", "calendar") => FileType::Calendar,
            ("text", "vcard" | "x-vcard" | "directory") => FileType::Contact,
            ("text" | "application", "rtf") => FileType::WordProcessing(TextFormat::Rtf),
            (
                "application",
                "vnd.oasis.opendocument.text"
                | "vnd.oasis.opendocument.text-template"
                | "vnd.oasis.opendocument.text-flat-xml",
            ) => FileType::WordProcessing(TextFormat::Odt),
            (
                "application",
                "msword"
                | "vnd.openxmlformats-officedocument.wordprocessingml.document"
                | "vnd.openxmlformats-officedocument.wordprocessingml.template"
                | "vnd.ms-word.document.macroenabled.12"
                | "vnd.ms-word.template.macroenabled.12",
            ) => FileType::WordProcessing(TextFormat::Doc),
            (
                "application",
                "vnd.apple.pages" | "x-iwork-pages-sffpages" | "x-abiword" | "vnd.wordperfect",
            ) => FileType::WordProcessing(TextFormat::Other),
            ("text", "html") | ("application", "xhtml+xml") => FileType::Web(WebFormat::Html),
            ("application", "x-mswinurl") => FileType::Web(WebFormat::Url),
            ("application", "x-mimearchive") => FileType::Web(WebFormat::Other),
            ("text", "x-ms-regedit") => FileType::Config(ConfigFormat::Reg),
            ("application", "x-sharedlib") => FileType::Config(ConfigFormat::So),
            ("text", "csv") => FileType::Spreadsheet(SheetFormat::Csv),
            ("text", "tab-separated-values")
            | ("application", "vnd.apple.numbers" | "x-iwork-numbers-sffnumbers") => {
                FileType::Spreadsheet(SheetFormat::Other)
            }
            (
                "application",
                "vnd.ms-excel"
                | "vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                | "vnd.openxmlformats-officedocument.spreadsheetml.template"
                | "vnd.ms-excel.sheet.macroenabled.12"
                | "vnd.ms-excel.sheet.binary.macroenabled.12"
                | "vnd.ms-excel.template.macroenabled.12",
            ) => FileType::Spreadsheet(SheetFormat::Xls),
            (
                "application",
                "vnd.oasis.opendocument.spreadsheet"
                | "vnd.oasis.opendocument.spreadsheet-template"
                | "vnd.oasis.opendocument.spreadsheet-flat-xml",
            ) => FileType::Spreadsheet(SheetFormat::Ods),
            ("image", "vnd.adobe.photoshop") => FileType::Design(DesignFormat::Psd),
            ("image", "x-xcf") => FileType::Design(DesignFormat::Xcf),
            ("image", "x-eps") => FileType::Design(DesignFormat::Eps),
            ("image", "openraster") => FileType::Design(DesignFormat::Ora),
            ("application", "illustrator") => FileType::Design(DesignFormat::Ai),
            ("application", "vnd.adobe.indesign-idml-package") => FileType::Design(DesignFormat::Indd),
            ("application", "x-krita") => FileType::Design(DesignFormat::Kra),
            ("message", "rfc822") | ("application", "mbox" | "vnd.ms-outlook") => FileType::Mail,
            ("font", _)
            | (
                "application",
                "x-font-ttf" | "x-font-otf" | "font-woff" | "x-font-type1" | "vnd.ms-fontobject",
            ) => FileType::Font,
            ("model", _) | ("application", "x-blender" | "sla") => FileType::Model3D,
            ("image", _) => FileType::Image,
            ("video", _) => FileType::Video,
            ("audio", _) => FileType::Audio,
            ("text", _) => FileType::Text(PlainFormat::Other),
            ("application", "pdf") => FileType::Pdf,
            ("application", "x-desktop") => FileType::Shortcut,
            (
                "application",
                "x-executable"
                | "x-pie-executable"
                | "x-ms-dos-executable"
                | "x-msdownload"
                | "vnd.microsoft.portable-executable"
                | "x-appimage"
                | "x-iso9660-appimage"
                | "vnd.appimage",
            ) => FileType::Executable,
            ("application", "x-7z-compressed") => FileType::Archive(ArchiveFormat::SevenZ),
            ("application", "x-rar" | "vnd.rar") => FileType::Archive(ArchiveFormat::Rar),
            ("application", "x-tar") => FileType::Archive(ArchiveFormat::Tar),
            ("application", "x-compressed-tar") => FileType::Archive(ArchiveFormat::Tgz),
            ("application", "x-bzip2-compressed-tar" | "x-bzip-compressed-tar") => {
                FileType::Archive(ArchiveFormat::Tbz2)
            }
            ("application", "x-xz-compressed-tar") => FileType::Archive(ArchiveFormat::Txz),
            ("application", "x-zstd-compressed-tar") => FileType::Archive(ArchiveFormat::Tzst),
            ("application", "gzip") => FileType::Archive(ArchiveFormat::Gz),
            ("application", "x-bzip2") => FileType::Archive(ArchiveFormat::Bz2),
            ("application", "x-xz") => FileType::Archive(ArchiveFormat::Xz),
            ("application", "zstd") => FileType::Archive(ArchiveFormat::Zst),
            ("application", "vnd.ms-cab-compressed") => FileType::Archive(ArchiveFormat::Cab),
            ("application", "x-lzip" | "x-lzip-compressed-tar") => FileType::Archive(ArchiveFormat::Lz),
            ("application", "x-lz4" | "x-lz4-compressed-tar") => FileType::Archive(ArchiveFormat::Lz4),
            ("application", "x-lzma" | "x-lzma-compressed-tar") => FileType::Archive(ArchiveFormat::Lzma),
            ("application", "x-compress" | "x-tarz") => FileType::Archive(ArchiveFormat::Other),
            (
                "application",
                "vnd.ms-powerpoint"
                | "vnd.openxmlformats-officedocument.presentationml.presentation"
                | "vnd.openxmlformats-officedocument.presentationml.slideshow"
                | "vnd.openxmlformats-officedocument.presentationml.template"
                | "vnd.ms-powerpoint.presentation.macroenabled.12"
                | "vnd.ms-powerpoint.slideshow.macroenabled.12"
                | "vnd.ms-powerpoint.template.macroenabled.12",
            ) => FileType::Presentation(SlideFormat::Ppt),
            ("application", "vnd.apple.keynote" | "x-iwork-keynote-sffkey") => {
                FileType::Presentation(SlideFormat::Other)
            }
            (
                "application",
                "vnd.oasis.opendocument.presentation"
                | "vnd.oasis.opendocument.presentation-template"
                | "vnd.oasis.opendocument.presentation-flat-xml",
            ) => FileType::Presentation(SlideFormat::Odp),
            ("application", "vnd.efi.iso" | "x-cd-image") => FileType::DiscImage(DiscFormat::Iso),
            ("application", "vnd.efi.img" | "x-raw-disk-image") => FileType::DiscImage(DiscFormat::Img),
            ("application", "x-apple-diskimage") => FileType::DiscImage(DiscFormat::Dmg),
            ("application", "x-vdi-disk" | "x-virtualbox-vdi") => FileType::DiscImage(DiscFormat::Vdi),
            ("application", "x-vhd-disk" | "x-virtualbox-vhd") => FileType::DiscImage(DiscFormat::Vhd),
            ("application", "x-vhdx-disk" | "x-virtualbox-vhdx") => FileType::DiscImage(DiscFormat::Vhdx),
            ("application", "x-vmdk-disk" | "x-virtualbox-vmdk") => FileType::DiscImage(DiscFormat::Vmdk),
            ("application", "x-qemu-disk") => FileType::DiscImage(DiscFormat::Other),
            (
                "application",
                "x-msi"
                | "vnd.debian.binary-package"
                | "x-rpm"
                | "x-redhat-package-manager"
                | "vnd.flatpak"
                | "vnd.flatpak.ref"
                | "vnd.flatpak.repo"
                | "vnd.snap"
                | "vnd.android.package-archive"
                | "msix"
                | "msixbundle"
                | "appx"
                | "appxbundle",
            ) => FileType::Package,
            (
                "application",
                "x-x509-ca-cert"
                | "pkix-cert"
                | "x-pem-file"
                | "x-pkcs12"
                | "x-pkcs7-certificates"
                | "pkcs7-mime"
                | "pkcs7-signature"
                | "pkcs10"
                | "pgp-keys"
                | "pgp-signature"
                | "pgp-encrypted",
            ) => FileType::Certificate,
            (
                "application",
                "vnd.sqlite3" | "x-sqlite3" | "vnd.ms-access" | "vnd.oasis.opendocument.database",
            ) => FileType::Database,
            _ => return None,
        };
        Some(file_type)
    }

    /// The type of a content type that names source code, a script or
    /// markup, `None` for any other: `text/plain` too, which every program
    /// gives a file it knows nothing of. Some releases of shared-mime-info
    /// list a language under `text/`, others under `application/`, so both
    /// count. A script known only by its content type names no format, as
    /// `x-shellscript` covers `sh`, Bash and others alike, and a language
    /// without a picture of its own is [`CodeFormat::Other`].
    fn for_source_type(family: &str, subtype: &str) -> Option<Self> {
        if !matches!(family, "text" | "application") {
            return None;
        }
        let code = match subtype {
            "markdown" | "x-markdown" => return Some(FileType::Text(PlainFormat::Md)),
            "x-rst" => return Some(FileType::Text(PlainFormat::Rst)),
            "x-log" => return Some(FileType::Text(PlainFormat::Log)),
            "x-shellscript" | "x-csh" => return Some(FileType::Script(ScriptFormat::Other)),
            "x-fishscript" => return Some(FileType::Script(ScriptFormat::Fish)),
            "x-bat" => return Some(FileType::Script(ScriptFormat::Bat)),
            "vbscript" => return Some(FileType::Script(ScriptFormat::Vbs)),
            "x-powershell" => return Some(FileType::Script(ScriptFormat::Ps1)),
            "json" => CodeFormat::Json,
            "yaml" | "x-yaml" => CodeFormat::Yaml,
            "toml" => CodeFormat::Toml,
            "xml" => CodeFormat::Xml,
            "sql" | "x-sql" => CodeFormat::Sql,
            "css" => CodeFormat::Css,
            "x-scss" => CodeFormat::Scss,
            "x-sass" => CodeFormat::Sass,
            "javascript" | "x-javascript" => CodeFormat::Js,
            "typescript" => CodeFormat::Ts,
            "x-php" => CodeFormat::Php,
            "x-python" | "x-python2" | "x-python3" => CodeFormat::Py,
            "rust" => CodeFormat::Rs,
            "x-csrc" => CodeFormat::C,
            "x-chdr" => CodeFormat::H,
            "x-c++src" => CodeFormat::Cpp,
            "x-c++hdr" => CodeFormat::Hpp,
            "x-csharp" => CodeFormat::Cs,
            "x-go" => CodeFormat::Go,
            "x-java" => CodeFormat::Java,
            "x-kotlin" => CodeFormat::Kt,
            "x-ruby" => CodeFormat::Rb,
            "x-lua" => CodeFormat::Lua,
            "ecmascript" | "json5" | "julia" | "tcl" | "vnd.coffeescript" | "vnd.dart" | "x-adasrc"
            | "x-asm" | "x-asp" | "x-awk" | "x-basic" | "x-cmake" | "x-cobol" | "x-common-lisp"
            | "x-crystal" | "x-cython" | "x-dockerfile" | "x-dsrc" | "x-eiffel" | "x-elixir"
            | "x-emacs-lisp" | "x-erlang" | "x-fortran" | "x-gawk" | "x-gdscript" | "x-genie"
            | "x-gradle" | "x-gradle-kts" | "x-groovy" | "x-haskell" | "x-ipynb+json"
            | "x-literate-haskell" | "x-makefile" | "x-matlab" | "x-meson" | "x-nim" | "x-nix"
            | "x-objc++src" | "x-objcsrc" | "x-ocaml" | "x-opencl-csrc" | "x-opencl-c++src" | "x-pascal"
            | "x-perl" | "x-qml" | "x-scala" | "x-scheme" | "x-scons" | "x-svhdr" | "x-svsrc" | "x-vala"
            | "x-vb" | "x-verilog" | "x-vhdl" | "xslt+xml" => CodeFormat::Other,
            _ => return None,
        };
        Some(FileType::Code(code))
    }

    /// The colour icon of this type, in the design for `size` pixels: with
    /// its format's name where one is drawn, unless Settings' "Show format
    /// names on file icons" is off ([`follow_format_names`]).
    pub(crate) fn icon(self, size: i32) -> Icon {
        let designs = if FORMAT_NAMES.get() {
            self.designs()
        } else {
            self.plain_designs()
        };
        nearest_design(designs, size)
    }

    /// The colour icon of this type for `size` pixels, without a name.
    pub(super) const fn unnamed_icon(self, size: i32) -> Icon {
        nearest_design(self.plain_designs(), size)
    }

    /// This type's designs with no format's name on them: its family's
    /// unlabelled picture for a format of a family, PDF's page without
    /// "PDF", a design format's and a language's own colour and symbol
    /// without its name (the setting hides names, not colours), and its own designs for every
    /// other type, which name none.
    const fn plain_designs(self) -> [Icon; 3] {
        match self {
            FileType::Design(format) => format.plain_designs(),
            FileType::Pdf => [Icon::TypePdfColor20, Icon::TypePdfColor32, Icon::TypePdfColor48],
            FileType::WordProcessing(_) => FileType::WordProcessing(TextFormat::Other).designs(),
            FileType::Spreadsheet(_) => FileType::Spreadsheet(SheetFormat::Other).designs(),
            FileType::Presentation(_) => FileType::Presentation(SlideFormat::Other).designs(),
            FileType::Archive(_) => ArchiveFormat::Other.designs(),
            FileType::DiscImage(_) => DiscFormat::Other.designs(),
            FileType::Text(format) => format.designs().plain,
            FileType::Code(format) => format.designs().plain,
            FileType::Script(format) => format.designs().plain,
            FileType::Web(format) => format.designs().plain,
            FileType::Config(format) => format.designs().plain,
            other => other.designs(),
        }
    }

    /// This type's 20-, 32- and 48-pixel designs. An exhaustive table,
    /// hence its length.
    #[expect(clippy::too_many_lines, reason = "one arm per type and format")]
    const fn designs(self) -> [Icon; 3] {
        match self {
            FileType::Document => [
                Icon::DocumentColor20,
                Icon::DocumentColor32,
                Icon::DocumentColor48,
            ],
            FileType::Text(format) => format.designs().named,
            FileType::Spreadsheet(SheetFormat::Other) => [
                Icon::TypeSpreadsheetColor20,
                Icon::TypeSpreadsheetColor32,
                Icon::TypeSpreadsheetColor48,
            ],
            FileType::Spreadsheet(SheetFormat::Xls) => [
                Icon::TypeSpreadsheetColor20,
                Icon::TypeSpreadsheetXlsColor32,
                Icon::TypeSpreadsheetXlsColor48,
            ],
            FileType::Spreadsheet(SheetFormat::Ods) => [
                Icon::TypeSpreadsheetColor20,
                Icon::TypeSpreadsheetOdsColor32,
                Icon::TypeSpreadsheetOdsColor48,
            ],
            FileType::Spreadsheet(SheetFormat::Csv) => [
                Icon::TypeSpreadsheetColor20,
                Icon::TypeSpreadsheetCsvColor32,
                Icon::TypeSpreadsheetCsvColor48,
            ],
            FileType::Image => [Icon::ImageColor20, Icon::ImageColor32, Icon::ImageColor48],
            FileType::Video => [Icon::VideoColor20, Icon::VideoColor32, Icon::VideoColor48],
            FileType::Audio => [
                Icon::HeadphonesColor20,
                Icon::HeadphonesColor32,
                Icon::HeadphonesColor48,
            ],
            FileType::Code(format) => format.designs().named,
            FileType::Pdf => [
                Icon::TypePdfColor20,
                Icon::TypePdfPdfColor32,
                Icon::TypePdfPdfColor48,
            ],
            FileType::Archive(format) => format.designs(),
            FileType::Executable => [
                Icon::TypeProgramColor20,
                Icon::TypeProgramColor32,
                Icon::TypeProgramColor48,
            ],
            FileType::Script(format) => format.designs().named,
            FileType::Shortcut => [
                Icon::TypeShortcutColor20,
                Icon::TypeShortcutColor32,
                Icon::TypeShortcutColor48,
            ],
            FileType::WordProcessing(TextFormat::Other) => [
                Icon::TypeWordProcessingColor20,
                Icon::TypeWordProcessingColor32,
                Icon::TypeWordProcessingColor48,
            ],
            FileType::WordProcessing(TextFormat::Doc) => [
                Icon::TypeWordProcessingColor20,
                Icon::TypeWordProcessingDocColor32,
                Icon::TypeWordProcessingDocColor48,
            ],
            FileType::WordProcessing(TextFormat::Odt) => [
                Icon::TypeWordProcessingColor20,
                Icon::TypeWordProcessingOdtColor32,
                Icon::TypeWordProcessingOdtColor48,
            ],
            FileType::WordProcessing(TextFormat::Rtf) => [
                Icon::TypeWordProcessingColor20,
                Icon::TypeWordProcessingRtfColor32,
                Icon::TypeWordProcessingRtfColor48,
            ],
            FileType::Presentation(SlideFormat::Other) => [
                Icon::TypePresentationColor20,
                Icon::TypePresentationColor32,
                Icon::TypePresentationColor48,
            ],
            FileType::Presentation(SlideFormat::Ppt) => [
                Icon::TypePresentationColor20,
                Icon::TypePresentationPptColor32,
                Icon::TypePresentationPptColor48,
            ],
            FileType::Presentation(SlideFormat::Odp) => [
                Icon::TypePresentationColor20,
                Icon::TypePresentationOdpColor32,
                Icon::TypePresentationOdpColor48,
            ],
            FileType::Web(format) => format.designs().named,
            FileType::Font => [
                Icon::TypeFontColor20,
                Icon::TypeFontColor32,
                Icon::TypeFontColor48,
            ],
            FileType::DiscImage(format) => format.designs(),
            FileType::Config(format) => format.designs().named,
            FileType::Package => [
                Icon::TypePackageColor20,
                Icon::TypePackageColor32,
                Icon::TypePackageColor48,
            ],
            FileType::Ebook => [
                Icon::TypeEbookColor20,
                Icon::TypeEbookColor32,
                Icon::TypeEbookColor48,
            ],
            FileType::Calendar => [
                Icon::TypeCalendarColor20,
                Icon::TypeCalendarColor32,
                Icon::TypeCalendarColor48,
            ],
            FileType::Contact => [
                Icon::TypeContactColor20,
                Icon::TypeContactColor32,
                Icon::TypeContactColor48,
            ],
            FileType::Mail => [
                Icon::TypeMailColor20,
                Icon::TypeMailColor32,
                Icon::TypeMailColor48,
            ],
            FileType::Certificate => [
                Icon::TypeCertificateColor20,
                Icon::TypeCertificateColor32,
                Icon::TypeCertificateColor48,
            ],
            FileType::Database => [
                Icon::TypeDatabaseColor20,
                Icon::TypeDatabaseColor32,
                Icon::TypeDatabaseColor48,
            ],
            FileType::Model3D => [
                Icon::Type3dModelColor20,
                Icon::Type3dModelColor32,
                Icon::Type3dModelColor48,
            ],
            FileType::Design(DesignFormat::Other) => [
                Icon::TypeDesignColor20,
                Icon::TypeDesignColor32,
                Icon::TypeDesignColor48,
            ],
            FileType::Design(DesignFormat::Psd) => [
                Icon::TypeDesignPsdColor20,
                Icon::TypeDesignPsdColor32,
                Icon::TypeDesignPsdColor48,
            ],
            FileType::Design(DesignFormat::Ai) => [
                Icon::TypeDesignAiColor20,
                Icon::TypeDesignAiColor32,
                Icon::TypeDesignAiColor48,
            ],
            FileType::Design(DesignFormat::Eps) => [
                Icon::TypeDesignEpsColor20,
                Icon::TypeDesignEpsColor32,
                Icon::TypeDesignEpsColor48,
            ],
            FileType::Design(DesignFormat::Indd) => [
                Icon::TypeDesignInddColor20,
                Icon::TypeDesignInddColor32,
                Icon::TypeDesignInddColor48,
            ],
            FileType::Design(DesignFormat::Xcf) => [
                Icon::TypeDesignXcfColor20,
                Icon::TypeDesignXcfColor32,
                Icon::TypeDesignXcfColor48,
            ],
            FileType::Design(DesignFormat::Kra) => [
                Icon::TypeDesignKraColor20,
                Icon::TypeDesignKraColor32,
                Icon::TypeDesignKraColor48,
            ],
            FileType::Design(DesignFormat::Ora) => [
                Icon::TypeDesignOraColor20,
                Icon::TypeDesignOraColor32,
                Icon::TypeDesignOraColor48,
            ],
        }
    }
}

impl DesignFormat {
    /// This format's designs without its name, for Settings' "Show format
    /// names on file icons" off: its own 20-pixel design, which names none,
    /// and its larger ones drawn without the label.
    const fn plain_designs(self) -> [Icon; 3] {
        match self {
            DesignFormat::Other => FileType::Design(DesignFormat::Other).designs(),
            DesignFormat::Psd => [
                Icon::TypeDesignPsdColor20,
                Icon::TypeDesignPsdPlainColor32,
                Icon::TypeDesignPsdPlainColor48,
            ],
            DesignFormat::Ai => [
                Icon::TypeDesignAiColor20,
                Icon::TypeDesignAiPlainColor32,
                Icon::TypeDesignAiPlainColor48,
            ],
            DesignFormat::Eps => [
                Icon::TypeDesignEpsColor20,
                Icon::TypeDesignEpsPlainColor32,
                Icon::TypeDesignEpsPlainColor48,
            ],
            DesignFormat::Indd => [
                Icon::TypeDesignInddColor20,
                Icon::TypeDesignInddPlainColor32,
                Icon::TypeDesignInddPlainColor48,
            ],
            DesignFormat::Xcf => [
                Icon::TypeDesignXcfColor20,
                Icon::TypeDesignXcfPlainColor32,
                Icon::TypeDesignXcfPlainColor48,
            ],
            DesignFormat::Kra => [
                Icon::TypeDesignKraColor20,
                Icon::TypeDesignKraPlainColor32,
                Icon::TypeDesignKraPlainColor48,
            ],
            DesignFormat::Ora => [
                Icon::TypeDesignOraColor20,
                Icon::TypeDesignOraPlainColor32,
                Icon::TypeDesignOraPlainColor48,
            ],
        }
    }
}

/// The one of `designs`, for 20, 32 and 48 pixels, made for `size` pixels.
const fn nearest_design(designs: [Icon; 3], size: i32) -> Icon {
    let [small, medium, large] = designs;
    match Design::nearest(size) {
        Design::Small => small,
        Design::Medium => medium,
        Design::Large => large,
    }
}

/// The designs of the folder with a zipper.
const ZIP_FOLDER: Designs = Designs::labelled(
    [
        Icon::TypeZipFolderColor20,
        Icon::TypeZipFolderColor32,
        Icon::TypeZipFolderColor48,
    ],
    Icon::TypeZipFolderZipColor32,
    Icon::TypeZipFolderZipColor48,
);

/// The picture of a ZIP archive for `size` pixels: the folder with a
/// zipper, as Windows shows one, named "ZIP" from 32 pixels up like the
/// other archives (owner, 2026-12-22).
pub(super) fn zip_folder_icon(size: i32) -> Icon {
    if FORMAT_NAMES.get() {
        nearest_design(ZIP_FOLDER.named, size)
    } else {
        unnamed_zip_folder_icon(size)
    }
}

/// The folder with a zipper for `size` pixels, without a name.
pub(super) const fn unnamed_zip_folder_icon(size: i32) -> Icon {
    nearest_design(ZIP_FOLDER.plain, size)
}

/// The document with a zipper that File icons offers, for `size` pixels: the
/// blue text page with the archives' zipper, without a name.
pub(super) const fn zip_document_icon(size: i32) -> Icon {
    let designs = [
        Icon::TypeZipDocumentColor20,
        Icon::TypeZipDocumentColor32,
        Icon::TypeZipDocumentColor48,
    ];
    nearest_design(designs, size)
}

/// `.zip` names and ZIP content types, as `isZipEntry` in app.js.
pub(crate) fn is_zip(name: &str, content_type: Option<&str>) -> bool {
    let zip_name = name.to_lowercase().ends_with(".zip");
    let zip_type = matches!(
        content_type,
        Some("application/zip" | "application/x-zip" | "application/x-zip-compressed")
    );
    zip_name || zip_type
}

/// The double endings [`ArchiveFormat`] names whole.
const DOUBLE_ENDINGS: [&str; 4] = ["tar.gz", "tar.bz2", "tar.xz", "tar.zst"];

/// The lower-cased text after the last dot (the whole name when there is
/// none, as `split('.').pop()` does in app.js), or the double ending of a
/// compressed TAR archive.
fn extension(name: &str) -> String {
    let name = name.to_lowercase();
    let double = DOUBLE_ENDINGS
        .into_iter()
        .find(|ending| name.strip_suffix(ending).is_some_and(|stem| stem.ends_with('.')));
    let last = name.rsplit('.').next().unwrap_or_default();
    double.unwrap_or(last).to_owned()
}

#[cfg(test)]
mod tests;
