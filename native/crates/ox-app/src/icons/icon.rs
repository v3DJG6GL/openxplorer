// SPDX-License-Identifier: AGPL-3.0-only
//! Every icon the app shows, by name: the only place icon names live.
//!
//! Replaces the `paths` table and the art functions of `v2.0.0:desktop/ui/app.js`
//! (`icon()`, `folderIcon`, `fileIcon`), which drew their own SVG, with the
//! Fluent icons the product owner approved, vendored unmodified, the
//! project's own drawings in their style, and the file-type pictures built
//! from Fluent's colour page and glyphs, in
//! `resources/icons/hicolor/scalable/<context>/`; `resources/icons/SOURCES.md`
//! records where each comes from.

use ox_core::places::KnownFolder;

/// An icon bundled with the app, named after its upstream Fluent file, or
/// for the file-type pictures, `Type<Kind>[<Format>]` after their files
/// `ox-type-<kind>[-<format>]`, `<kind>` being the key Settings > File
/// icons saves for the type (so [`Icon::TypeScriptColor20`] is the script
/// picture, not a `TypeScript` file's).
///
/// Each file-type picture is Fluent's colour page in the type's colours with
/// a white Fluent glyph, or a zipper drawn for the project, written by
/// `native/tools/build_file_type_icons.py`. `Type<Kind>` is the family's
/// picture, which Settings > File icons offers for the kind and formats
/// without a picture of their own show at every size. A format with one,
/// `Type<Kind><Format>`, adds its name as a label from 32 pixels up, or at 48
/// only where the name is too wide for 32; at the sizes it has no design for,
/// and with "Show format names on file icons" off, the format shows its
/// family's picture. Design formats differ: each keeps its own colour and
/// glyph at every size, labelled from 32 pixels up, and
/// `TypeDesign<Format>Plain` is its 32- and 48-pixel design without the
/// label, for format names off.
///
/// Monochrome glyphs (Fluent's regular and filled styles) are symbolic
/// icons: GTK paints them in the CSS `color` of their image, so they follow
/// the theme and the hover and disabled states. Colour art (the `...Color...`
/// variants and [`Icon::FileFolder`]) keeps its own colours.
///
/// Glyphs are Fluent's 20-pixel design, drawn at whatever size each place of
/// the window asks for. A number in a variant's name marks a second design of
/// the same picture: the 16-pixel design for the smallest glyphs (the icon
/// mapping's allowance for small carets and close buttons), and the colour
/// art's designs, which [`FileType::icon`](super::file_type::FileType::icon)
/// picks by size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Icon {
    /// `add_20_regular`: New, the new-tab "+", Map network drive and
    /// Larger text.
    Add,
    /// Add a network location in This PC's "…": an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    AddNetworkLocation24,
    /// `apps_20_regular`: the Default apps settings.
    Apps,
    /// `apps_list_detail_20_regular`: View > Tiles.
    AppsListDetail,
    /// `arrow_autofit_height_20_regular`: View > Show > Compact view, as Windows 11 draws it.
    ArrowAutofitHeight,
    /// `arrow_clockwise_20_regular`: Refresh, Check for updates, and the
    /// Refresh and Reset buttons of Settings.
    ArrowClockwise,
    /// `arrow_counterclockwise_20_regular`: Restore, in the Recycle Bin.
    ArrowCounterclockwise,
    /// `arrow_down_20_regular`: the Descending sort.
    ArrowDown,
    /// The command bar's Rotate left for a picture: draws
    /// `arrow_counterclockwise_20_regular`, as Restore does, but takes
    /// its own glyph from the Windows symbol font ([`COMMAND_ROLES`]).
    RotateLeft,
    /// The command bar's Rotate right: draws `arrow_clockwise_20_regular`,
    /// with its own glyph from the Windows symbol font.
    RotateRight,
    /// The command bar's Set as background: draws `image_20_regular`,
    /// with its own glyph from the Windows symbol font.
    SetAsBackground,
    /// The menus' Copy as path: draws `link_20_regular`, with its own
    /// glyph from the Windows symbol font.
    CopyAsPath,
    /// The menus' Open with: draws `apps_20_regular`, with its own glyph
    /// from the Windows symbol font.
    OpenWith,
    /// The menus' Open in new window: draws `window_new_20_regular`, with
    /// its own glyph from the Windows symbol font.
    OpenInNewWindow,
    /// The menus' Unpin from Quick access: draws `pin_16_regular`, with
    /// Windows' crossed-out pin from the Windows symbol font.
    Unpin,
    /// The menus' Show more options: draws `more_horizontal_20_regular`,
    /// with its own glyph from the Windows symbol font.
    ShowMoreOptions,
    /// Large icons on the View button and in the View menu:
    /// `desktop_16_regular`, Windows' own (matched against its capture),
    /// with or without the Windows symbol font.
    ViewLarge,
    /// Extra large icons on the View button and in the View menu: draws
    /// `desktop_20_regular`, Windows' own, with or without the font.
    ViewExtraLarge,
    /// Medium icons on the View button and in the View menu: draws
    /// `desktop_20_regular` with the font's monitor, as Desktop does; a
    /// role of its own so Windows Explorer's icons folder can draw it.
    ViewMedium,
    /// Small icons on the View button and in the View menu: draws the
    /// grid with the font's `ViewAll`, as Grid does; a role of its own so
    /// Windows Explorer's icons folder can draw it.
    ViewSmall,
    /// Extract all, in the command bar and the menus: draws the zipped
    /// folder with the font's compressed-folder glyph, as Compress to
    /// does; a role of its own so Windows Explorer's icons folder can draw
    /// its own picture.
    ExtractAll,
    /// The menus' Open in new tab: draws `window_new_20_regular`, Windows'
    /// own, with or without the font.
    OpenInNewTab,
    /// `arrow_eject_20_regular`: Eject, Safely remove, Disconnect and
    /// Sign out of server, the commands app.js drew with its eject
    /// glyph, and the eject button of a removable drive's sidebar row.
    ArrowEject,
    /// `arrow_download_20_regular`: the Downloads folder and the Brave &
    /// downloads settings.
    ArrowDownload,
    /// The Downloads folder in colour: an original colour icon made for `OpenXplorer` in Fluent's colour style
    /// (`native/icon-sources`), as Microsoft publishes no colour design of it.
    DownloadsColor20,
    /// `arrow_left_20_regular`: Back, Back to files and a settings page's
    /// way back.
    ArrowLeft,
    /// `arrow_redo_20_regular`: Redo.
    ArrowRedo,
    /// `arrow_reset_20_regular`: Reset text size.
    ArrowReset,
    /// `arrow_right_20_regular`: Forward.
    ArrowRight,
    /// `arrow_sort_20_regular`: Sort and its columns.
    ArrowSort,
    /// `arrow_swap_20_regular`: the file organizer's Organize folder… in
    /// "…"; Invert selection's until "…" took Windows 11's glyph for it
    /// (2026-11-03).
    ArrowSwap,
    /// `arrow_undo_20_regular`: Undo, and "Skip this file" in Replace or
    /// Skip Files.
    ArrowUndo,
    /// `arrow_up_20_regular`: Up and the Ascending sort.
    ArrowUp,
    /// `arrow_up_16_regular`: Up in the list of an archive's
    /// contents, which previews show (#93).
    ArrowUp16,
    /// `bluetooth_20_regular`: Send to ▸ Bluetooth device.
    Bluetooth,
    /// `braces_20_regular`: New JSON file until New took Windows 11's list (2026-11-06);
    /// still bundled with the approved set, for the owner to keep or remove.
    Braces,
    /// `checkbox_checked_20_regular`: View > Show > Item check boxes, and a
    /// checked box in a formatted Markdown preview.
    CheckboxChecked,
    /// `checkbox_unchecked_20_regular`: a box not checked in a formatted
    /// Markdown preview.
    CheckboxUnchecked,
    /// `checkmark_20_regular`: a checked menu item, the chosen option of a
    /// settings drop-down, and "Replace the file in the destination".
    Checkmark,
    /// `chevron_down_20_regular`: the menu carets of New, Sort and View.
    ChevronDown,
    /// `chevron_double_left_16_regular`: the address bar's « button, which
    /// lists the crumbs a long path hides (named by
    /// `resources/skin/navigation.css`).
    ChevronDoubleLeft16,
    /// `chevron_double_right_16_regular`: the same button in a
    /// right-to-left language.
    ChevronDoubleRight16,
    /// `chevron_down_16_regular`: the small carets (the address bar's edit
    /// chevron, a column title's sort arrow, the sidebar's expanders and a
    /// settings drop-down).
    ChevronDown16,
    /// `caret_down_12_filled`: the down arrow at the foot of Gallery's date
    /// scrubber, solid as Windows 11 draws it.
    CaretDown12Filled,
    /// `caret_up_12_filled`: the up arrow at the top of Gallery's date
    /// scrubber, solid as Windows 11 draws it.
    CaretUp12Filled,
    /// `chevron_left_16_regular`: the address bar's crumb dividers in a
    /// right-to-left language (named by `resources/skin/navigation.css`)
    /// and the tab strip's arrow that scrolls it back.
    ChevronLeft16,
    /// `chevron_right_16_regular`: a settings row that opens a page of its
    /// own, and the tab strip's arrow that scrolls it forward.
    ChevronRight16,
    /// `chevron_up_16_regular`: the progress window's "Fewer details".
    ChevronUp16,
    /// `circle_small_20_filled`: the dot a menu shows beside the chosen view or sort, and the open
    /// Details pane, as Windows 11 marks a choice.
    CircleSmallFilled,
    /// `branch_20_regular`: the Git branch in the status bar.
    Branch,
    /// `clipboard_paste_20_regular`: Paste.
    ClipboardPaste,
    /// `clock_20_regular`: Previous versions, and the banner of a tab that
    /// browses one (`icon('clock')` in app.js).
    Clock,
    /// `cloud_20_regular`: Google Drive and `OneDrive` (DEV-013), as Windows
    /// 11 draws `OneDrive` in the navigation pane.
    Cloud,
    /// `content_view_20_regular`: View > Content.
    ContentView,
    /// `copy_20_regular`: Copy, and the details pane's picture of several
    /// selected items.
    Copy,
    /// `cut_20_regular`: Cut.
    Cut,
    /// `delete_20_regular`: Move to Trash.
    Delete,
    /// `delete_dismiss_20_regular`: Empty Recycle Bin.
    DeleteDismiss,
    /// `desktop_20_regular`: the Desktop folder, the open-windows menu's
    /// windows, Use system appearance, Discovered servers and Settings'
    /// Open windows….
    Desktop,
    /// The Desktop folder in colour, in the navigation pane and on its tab:
    /// an original colour icon made for `OpenXplorer` in Fluent's colour style
    /// (`native/icon-sources`), as Microsoft publishes no colour design of it.
    DesktopColor20,
    /// Disconnect network drive in This PC's "…": an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    DisconnectNetworkDrive24,
    /// `dismiss_20_regular`: the window's close button and Quit
    /// `OpenXplorer`.
    Dismiss,
    /// `dismiss_16_regular`: the close buttons of tabs and the details pane.
    Dismiss16,
    /// `dismiss_circle_16_filled`: the badge of a disconnected network share
    /// or mapped drive, as Windows marks one with a red cross.
    DismissCircleFilled,
    /// `dismiss_circle_32_color`: the error icon of a message box, such as
    /// the one that says a typed address was not found, in colour as
    /// Windows draws it.
    DismissCircleColor32,
    /// `document_20_regular`: the Documents and Templates folders, License &
    /// source, and New ▸ Rich Text Document and the user's templates.
    Document,
    /// `document_add_20_regular`: the panel of a file being created.
    DocumentAdd,
    /// `document_20_color`: files of no other type at small sizes, and
    /// Send to ▸ Documents.
    DocumentColor20,
    /// `document_32_color`: the same at medium sizes.
    DocumentColor32,
    /// `document_48_color`: the same at large sizes.
    DocumentColor48,
    /// `document_copy_20_regular`: Duplicate, Compare files, and "Compare
    /// info for both files".
    DocumentCopy,
    /// `document_text_20_regular`: New text document.
    DocumentText,
    /// Other plain text: three lines, at small sizes.
    TypeTextColor20,
    /// The same at medium sizes.
    TypeTextColor32,
    /// The same at large sizes.
    TypeTextColor48,
    /// Plain text with the label "TXT" at medium sizes.
    TypeTextTxtColor32,
    /// The same at large sizes.
    TypeTextTxtColor48,
    /// Markdown and `reStructuredText`: a hash sign, at small sizes.
    TypeTextMarkupColor20,
    /// The same at medium sizes.
    TypeTextMarkupColor32,
    /// The same at large sizes.
    TypeTextMarkupColor48,
    /// Markdown with the label "MD" at medium sizes.
    TypeTextMarkupMdColor32,
    /// The same at large sizes.
    TypeTextMarkupMdColor48,
    /// `reStructuredText` with the label "RST" at medium sizes.
    TypeTextMarkupRstColor32,
    /// The same at large sizes.
    TypeTextMarkupRstColor48,
    /// Logs: a clock, at small sizes.
    TypeTextLogColor20,
    /// The same at medium sizes.
    TypeTextLogColor32,
    /// The same at large sizes.
    TypeTextLogColor48,
    /// Log files with the label "LOG" at medium sizes.
    TypeTextLogLogColor32,
    /// The same at large sizes.
    TypeTextLogLogColor48,
    /// Other source code: `</>`, at small sizes.
    TypeCodeColor20,
    /// The same at medium sizes.
    TypeCodeColor32,
    /// The same at large sizes.
    TypeCodeColor48,
    /// JSON: braces, at small sizes.
    TypeCodeJsonColor20,
    /// The same at medium sizes.
    TypeCodeJsonColor32,
    /// The same at large sizes.
    TypeCodeJsonColor48,
    /// JSON with the label "JSON" at medium sizes.
    TypeCodeJsonJsonColor32,
    /// The same at large sizes.
    TypeCodeJsonJsonColor48,
    /// YAML: an indented list, at small sizes.
    TypeCodeYamlColor20,
    /// The same at medium sizes.
    TypeCodeYamlColor32,
    /// The same at large sizes.
    TypeCodeYamlColor48,
    /// YAML with the label "YAML" at medium sizes.
    TypeCodeYamlYamlColor32,
    /// The same at large sizes.
    TypeCodeYamlYamlColor48,
    /// TOML: braces, at small sizes.
    TypeCodeTomlColor20,
    /// The same at medium sizes.
    TypeCodeTomlColor32,
    /// The same at large sizes.
    TypeCodeTomlColor48,
    /// TOML with the label "TOML" at medium sizes.
    TypeCodeTomlTomlColor32,
    /// The same at large sizes.
    TypeCodeTomlTomlColor48,
    /// XML: `</>`, at small sizes.
    TypeCodeXmlColor20,
    /// The same at medium sizes.
    TypeCodeXmlColor32,
    /// The same at large sizes.
    TypeCodeXmlColor48,
    /// XML with the label "XML" at medium sizes.
    TypeCodeXmlXmlColor32,
    /// The same at large sizes.
    TypeCodeXmlXmlColor48,
    /// CSS: a paint bucket, at small sizes.
    TypeCodeCssColor20,
    /// The same at medium sizes.
    TypeCodeCssColor32,
    /// The same at large sizes.
    TypeCodeCssColor48,
    /// CSS style sheets with the label "CSS" at medium sizes.
    TypeCodeCssCssColor32,
    /// The same at large sizes.
    TypeCodeCssCssColor48,
    /// Sass: a paint bucket, at small sizes.
    TypeCodeSassColor20,
    /// The same at medium sizes.
    TypeCodeSassColor32,
    /// The same at large sizes.
    TypeCodeSassColor48,
    /// Sass style sheets (.scss) with the label "SCSS" at medium sizes.
    TypeCodeSassScssColor32,
    /// The same at large sizes.
    TypeCodeSassScssColor48,
    /// Sass style sheets (.sass) with the label "SASS" at medium sizes.
    TypeCodeSassSassColor32,
    /// The same at large sizes.
    TypeCodeSassSassColor48,
    /// Less: a paint bucket, at small sizes.
    TypeCodeLessColor20,
    /// The same at medium sizes.
    TypeCodeLessColor32,
    /// The same at large sizes.
    TypeCodeLessColor48,
    /// Less style sheets with the label "LESS" at medium sizes.
    TypeCodeLessLessColor32,
    /// The same at large sizes.
    TypeCodeLessLessColor48,
    /// JavaScript: `</>`, at small sizes.
    TypeCodeJsColor20,
    /// The same at medium sizes.
    TypeCodeJsColor32,
    /// The same at large sizes.
    TypeCodeJsColor48,
    /// JavaScript with the label "JS" at medium sizes.
    TypeCodeJsJsColor32,
    /// The same at large sizes.
    TypeCodeJsJsColor48,
    /// JavaScript with JSX with the label "JSX" at medium sizes.
    TypeCodeJsJsxColor32,
    /// The same at large sizes.
    TypeCodeJsJsxColor48,
    /// TypeScript: `</>`, at small sizes.
    TypeCodeTsColor20,
    /// The same at medium sizes.
    TypeCodeTsColor32,
    /// The same at large sizes.
    TypeCodeTsColor48,
    /// TypeScript with the label "TS" at medium sizes.
    TypeCodeTsTsColor32,
    /// The same at large sizes.
    TypeCodeTsTsColor48,
    /// TypeScript with JSX with the label "TSX" at medium sizes.
    TypeCodeTsTsxColor32,
    /// The same at large sizes.
    TypeCodeTsTsxColor48,
    /// PHP: `</>`, at small sizes.
    TypeCodePhpColor20,
    /// The same at medium sizes.
    TypeCodePhpColor32,
    /// The same at large sizes.
    TypeCodePhpColor48,
    /// PHP with the label "PHP" at medium sizes.
    TypeCodePhpPhpColor32,
    /// The same at large sizes.
    TypeCodePhpPhpColor48,
    /// Python: `</>`, at small sizes.
    TypeCodePyColor20,
    /// The same at medium sizes.
    TypeCodePyColor32,
    /// The same at large sizes.
    TypeCodePyColor48,
    /// Python with the label "PY" at medium sizes.
    TypeCodePyPyColor32,
    /// The same at large sizes.
    TypeCodePyPyColor48,
    /// Rust: `</>`, at small sizes.
    TypeCodeRsColor20,
    /// The same at medium sizes.
    TypeCodeRsColor32,
    /// The same at large sizes.
    TypeCodeRsColor48,
    /// Rust with the label "RS" at medium sizes.
    TypeCodeRsRsColor32,
    /// The same at large sizes.
    TypeCodeRsRsColor48,
    /// C and its headers: `</>`, at small sizes.
    TypeCodeCColor20,
    /// The same at medium sizes.
    TypeCodeCColor32,
    /// The same at large sizes.
    TypeCodeCColor48,
    /// C with the label "C" at medium sizes.
    TypeCodeCCColor32,
    /// The same at large sizes.
    TypeCodeCCColor48,
    /// C and C++ headers (.h) with the label "H" at medium sizes.
    TypeCodeCHColor32,
    /// The same at large sizes.
    TypeCodeCHColor48,
    /// C++: `</>`, at small sizes.
    TypeCodeCppColor20,
    /// The same at medium sizes.
    TypeCodeCppColor32,
    /// The same at large sizes.
    TypeCodeCppColor48,
    /// C++ with the label "C++" at medium sizes.
    TypeCodeCppCppColor32,
    /// The same at large sizes.
    TypeCodeCppCppColor48,
    /// C++ headers (.hpp) with the label "HPP" at medium sizes.
    TypeCodeCppHppColor32,
    /// The same at large sizes.
    TypeCodeCppHppColor48,
    /// C#: `</>`, at small sizes.
    TypeCodeCsColor20,
    /// The same at medium sizes.
    TypeCodeCsColor32,
    /// The same at large sizes.
    TypeCodeCsColor48,
    /// C# with the label "C#" at medium sizes.
    TypeCodeCsCsharpColor32,
    /// The same at large sizes.
    TypeCodeCsCsharpColor48,
    /// Go: `</>`, at small sizes.
    TypeCodeGoColor20,
    /// The same at medium sizes.
    TypeCodeGoColor32,
    /// The same at large sizes.
    TypeCodeGoColor48,
    /// Go with the label "GO" at medium sizes.
    TypeCodeGoGoColor32,
    /// The same at large sizes.
    TypeCodeGoGoColor48,
    /// Java: `</>`, at small sizes.
    TypeCodeJavaColor20,
    /// The same at medium sizes.
    TypeCodeJavaColor32,
    /// The same at large sizes.
    TypeCodeJavaColor48,
    /// Java with the label "JAVA" at medium sizes.
    TypeCodeJavaJavaColor32,
    /// The same at large sizes.
    TypeCodeJavaJavaColor48,
    /// Kotlin: `</>`, at small sizes.
    TypeCodeKtColor20,
    /// The same at medium sizes.
    TypeCodeKtColor32,
    /// The same at large sizes.
    TypeCodeKtColor48,
    /// Kotlin with the label "KT" at medium sizes.
    TypeCodeKtKtColor32,
    /// The same at large sizes.
    TypeCodeKtKtColor48,
    /// Swift: `</>`, at small sizes.
    TypeCodeSwiftColor20,
    /// The same at medium sizes.
    TypeCodeSwiftColor32,
    /// The same at large sizes.
    TypeCodeSwiftColor48,
    /// Swift with the label "SWIFT" at medium sizes.
    TypeCodeSwiftSwiftColor32,
    /// The same at large sizes.
    TypeCodeSwiftSwiftColor48,
    /// Ruby: `</>`, at small sizes.
    TypeCodeRbColor20,
    /// The same at medium sizes.
    TypeCodeRbColor32,
    /// The same at large sizes.
    TypeCodeRbColor48,
    /// Ruby with the label "RB" at medium sizes.
    TypeCodeRbRbColor32,
    /// The same at large sizes.
    TypeCodeRbRbColor48,
    /// Lua: `</>`, at small sizes.
    TypeCodeLuaColor20,
    /// The same at medium sizes.
    TypeCodeLuaColor32,
    /// The same at large sizes.
    TypeCodeLuaColor48,
    /// Lua with the label "LUA" at medium sizes.
    TypeCodeLuaLuaColor32,
    /// The same at large sizes.
    TypeCodeLuaLuaColor48,
    /// Vue components: `</>`, at small sizes.
    TypeCodeVueColor20,
    /// The same at medium sizes.
    TypeCodeVueColor32,
    /// The same at large sizes.
    TypeCodeVueColor48,
    /// Vue components with the label "VUE" at medium sizes.
    TypeCodeVueVueColor32,
    /// The same at large sizes.
    TypeCodeVueVueColor48,
    /// SQL: a cylinder, at small sizes.
    TypeCodeSqlColor20,
    /// The same at medium sizes.
    TypeCodeSqlColor32,
    /// The same at large sizes.
    TypeCodeSqlColor48,
    /// SQL queries with the label "SQL" at medium sizes.
    TypeCodeSqlSqlColor32,
    /// The same at large sizes.
    TypeCodeSqlSqlColor48,
    /// PDFs: text lines without "PDF", at small sizes.
    TypePdfColor20,
    /// The same at medium sizes.
    TypePdfColor32,
    /// The same at large sizes.
    TypePdfColor48,
    /// PDFs with the label "PDF" at medium sizes.
    TypePdfPdfColor32,
    /// The same at large sizes.
    TypePdfPdfColor48,
    /// Word-processing documents (and `.pages`, `.abw`, `.wpd`): a paragraph mark, at small sizes.
    TypeWordProcessingColor20,
    /// The same at medium sizes.
    TypeWordProcessingColor32,
    /// The same at large sizes.
    TypeWordProcessingColor48,
    /// Word's documents with the label "DOC" at medium sizes.
    TypeWordProcessingDocColor32,
    /// The same at large sizes.
    TypeWordProcessingDocColor48,
    /// `OpenDocument` text with the label "ODT" at medium sizes.
    TypeWordProcessingOdtColor32,
    /// The same at large sizes.
    TypeWordProcessingOdtColor48,
    /// Rich Text Format documents with the label "RTF" at medium sizes.
    TypeWordProcessingRtfColor32,
    /// The same at large sizes.
    TypeWordProcessingRtfColor48,
    /// Spreadsheets (and `.numbers`, `.tsv`): a table, at small sizes.
    TypeSpreadsheetColor20,
    /// The same at medium sizes.
    TypeSpreadsheetColor32,
    /// The same at large sizes.
    TypeSpreadsheetColor48,
    /// Excel's spreadsheets with the label "XLS" at medium sizes.
    TypeSpreadsheetXlsColor32,
    /// The same at large sizes.
    TypeSpreadsheetXlsColor48,
    /// `OpenDocument` spreadsheets with the label "ODS" at medium sizes.
    TypeSpreadsheetOdsColor32,
    /// The same at large sizes.
    TypeSpreadsheetOdsColor48,
    /// Comma-separated values with the label "CSV" at medium sizes.
    TypeSpreadsheetCsvColor32,
    /// The same at large sizes.
    TypeSpreadsheetCsvColor48,
    /// Presentations (and Keynote): a bar chart, at small sizes.
    TypePresentationColor20,
    /// The same at medium sizes.
    TypePresentationColor32,
    /// The same at large sizes.
    TypePresentationColor48,
    /// `PowerPoint`'s presentations with the label "PPT" at medium sizes.
    TypePresentationPptColor32,
    /// The same at large sizes.
    TypePresentationPptColor48,
    /// `OpenDocument` presentations with the label "ODP" at medium sizes.
    TypePresentationOdpColor32,
    /// The same at large sizes.
    TypePresentationOdpColor48,
    /// Design files: a drawn shape, at small sizes.
    TypeDesignColor20,
    /// The same at medium sizes.
    TypeDesignColor32,
    /// The same at large sizes.
    TypeDesignColor48,
    /// Photoshop documents: a picture, at small sizes.
    TypeDesignPsdColor20,
    /// The same at medium sizes.
    TypeDesignPsdColor32,
    /// The same at large sizes.
    TypeDesignPsdColor48,
    /// Photoshop documents without "PSD", for format names off, at medium sizes.
    TypeDesignPsdPlainColor32,
    /// The same at large sizes.
    TypeDesignPsdPlainColor48,
    /// Illustrator drawings: a pen, at small sizes.
    TypeDesignAiColor20,
    /// The same at medium sizes.
    TypeDesignAiColor32,
    /// The same at large sizes.
    TypeDesignAiColor48,
    /// Illustrator drawings without "AI", for format names off, at medium sizes.
    TypeDesignAiPlainColor32,
    /// The same at large sizes.
    TypeDesignAiPlainColor48,
    /// Encapsulated `PostScript` files: shapes, at small sizes.
    TypeDesignEpsColor20,
    /// The same at medium sizes.
    TypeDesignEpsColor32,
    /// The same at large sizes.
    TypeDesignEpsColor48,
    /// Encapsulated `PostScript` files without "EPS", for format names off, at medium sizes.
    TypeDesignEpsPlainColor32,
    /// The same at large sizes.
    TypeDesignEpsPlainColor48,
    /// `InDesign` layouts: two text columns, at small sizes.
    TypeDesignInddColor20,
    /// The same at medium sizes.
    TypeDesignInddColor32,
    /// The same at large sizes.
    TypeDesignInddColor48,
    /// `InDesign` layouts without "INDD", for format names off, at medium sizes.
    TypeDesignInddPlainColor32,
    /// The same at large sizes.
    TypeDesignInddPlainColor48,
    /// GIMP images: a paint brush, at small sizes.
    TypeDesignXcfColor20,
    /// The same at medium sizes.
    TypeDesignXcfColor32,
    /// The same at large sizes.
    TypeDesignXcfColor48,
    /// GIMP images without "XCF", for format names off, at medium sizes.
    TypeDesignXcfPlainColor32,
    /// The same at large sizes.
    TypeDesignXcfPlainColor48,
    /// Krita images: a palette, at small sizes.
    TypeDesignKraColor20,
    /// The same at medium sizes.
    TypeDesignKraColor32,
    /// The same at large sizes.
    TypeDesignKraColor48,
    /// Krita images without "KRA", for format names off, at medium sizes.
    TypeDesignKraPlainColor32,
    /// The same at large sizes.
    TypeDesignKraPlainColor48,
    /// `OpenRaster` images: layers, at small sizes.
    TypeDesignOraColor20,
    /// The same at medium sizes.
    TypeDesignOraColor32,
    /// The same at large sizes.
    TypeDesignOraColor48,
    /// `OpenRaster` images without "ORA", for format names off, at medium sizes.
    TypeDesignOraPlainColor32,
    /// The same at large sizes.
    TypeDesignOraPlainColor48,
    /// Archives (and `.Z`, `.taz`): a zipper, at small sizes.
    TypeArchiveColor20,
    /// The same at medium sizes.
    TypeArchiveColor32,
    /// The same at large sizes.
    TypeArchiveColor48,
    /// 7z archives with the label "7Z" at medium sizes.
    TypeArchive7zColor32,
    /// The same at large sizes.
    TypeArchive7zColor48,
    /// RAR archives with the label "RAR" at medium sizes.
    TypeArchiveRarColor32,
    /// The same at large sizes.
    TypeArchiveRarColor48,
    /// TAR archives with the label "TAR" at medium sizes.
    TypeArchiveTarColor32,
    /// The same at large sizes.
    TypeArchiveTarColor48,
    /// gzip files, `.tar.gz` ones too, with the label "GZ" at medium sizes.
    TypeArchiveGzColor32,
    /// The same at large sizes.
    TypeArchiveGzColor48,
    /// `.tgz` archives with the label "TGZ" at medium sizes.
    TypeArchiveTgzColor32,
    /// The same at large sizes.
    TypeArchiveTgzColor48,
    /// bzip2 files, `.tar.bz2` ones too, with the label "BZ2" at medium sizes.
    TypeArchiveBz2Color32,
    /// The same at large sizes.
    TypeArchiveBz2Color48,
    /// `.tbz2` archives with the label "TBZ2" at medium sizes.
    TypeArchiveTbz2Color32,
    /// The same at large sizes.
    TypeArchiveTbz2Color48,
    /// xz files, `.tar.xz` ones too, with the label "XZ" at medium sizes.
    TypeArchiveXzColor32,
    /// The same at large sizes.
    TypeArchiveXzColor48,
    /// `.txz` archives with the label "TXZ" at medium sizes.
    TypeArchiveTxzColor32,
    /// The same at large sizes.
    TypeArchiveTxzColor48,
    /// Zstandard files, `.tar.zst` ones too, with the label "ZST" at medium sizes.
    TypeArchiveZstColor32,
    /// The same at large sizes.
    TypeArchiveZstColor48,
    /// `.tzst` archives with the label "TZST" at medium sizes.
    TypeArchiveTzstColor32,
    /// The same at large sizes.
    TypeArchiveTzstColor48,
    /// lzip files with the label "LZ" at medium sizes.
    TypeArchiveLzColor32,
    /// The same at large sizes.
    TypeArchiveLzColor48,
    /// LZ4 files with the label "LZ4" at medium sizes.
    TypeArchiveLz4Color32,
    /// The same at large sizes.
    TypeArchiveLz4Color48,
    /// Cabinet files with the label "CAB" at medium sizes.
    TypeArchiveCabColor32,
    /// The same at large sizes.
    TypeArchiveCabColor48,
    /// LZMA files with the label "LZMA", at large sizes only.
    TypeArchiveLzmaColor48,
    /// .tar.xz archives with the label "TAR.XZ", at large sizes only.
    TypeArchiveTarXzColor48,
    /// .tar.gz archives with the label "TAR.GZ", at large sizes only.
    TypeArchiveTarGzColor48,
    /// .tar.bz2 archives with the label "TAR.BZ2", at large sizes only.
    TypeArchiveTarBz2Color48,
    /// .tar.zst archives with the label "TAR.ZST", at large sizes only.
    TypeArchiveTarZstColor48,
    /// The document with a zipper File icons offers, at small sizes.
    TypeZipDocumentColor20,
    /// The same at medium sizes.
    TypeZipDocumentColor32,
    /// The same at large sizes.
    TypeZipDocumentColor48,
    /// ZIP archives: the folder with a zipper, at small sizes.
    TypeZipFolderColor20,
    /// The same at medium sizes.
    TypeZipFolderColor32,
    /// The same at large sizes.
    TypeZipFolderColor48,
    /// ZIP archives with the label "ZIP" at medium sizes.
    TypeZipFolderZipColor32,
    /// The same at large sizes.
    TypeZipFolderZipColor48,
    /// Disc and disk images (and `.qcow2`): a disc, at small sizes.
    TypeDiscImageColor20,
    /// The same at medium sizes.
    TypeDiscImageColor32,
    /// The same at large sizes.
    TypeDiscImageColor48,
    /// ISO disc images with the label "ISO" at medium sizes.
    TypeDiscImageIsoColor32,
    /// The same at large sizes.
    TypeDiscImageIsoColor48,
    /// Raw disk images with the label "IMG" at medium sizes.
    TypeDiscImageImgColor32,
    /// The same at large sizes.
    TypeDiscImageImgColor48,
    /// Virtual hard disks with the label "VHD" at medium sizes.
    TypeDiscImageVhdColor32,
    /// The same at large sizes.
    TypeDiscImageVhdColor48,
    /// `VirtualBox` disk images with the label "VDI" at medium sizes.
    TypeDiscImageVdiColor32,
    /// The same at large sizes.
    TypeDiscImageVdiColor48,
    /// Apple disk images with the label "DMG" at medium sizes.
    TypeDiscImageDmgColor32,
    /// The same at large sizes.
    TypeDiscImageDmgColor48,
    /// Hyper-V virtual hard disks with the label "VHDX", at large sizes only.
    TypeDiscImageVhdxColor48,
    /// `VMware` virtual disks with the label "VMDK", at large sizes only.
    TypeDiscImageVmdkColor48,
    /// QEMU disk images (`.qcow`) with the label "QCOW", at large sizes only.
    TypeDiscImageQcowColor48,
    /// Fonts: "Aa", at small sizes.
    TypeFontColor20,
    /// The same at medium sizes.
    TypeFontColor32,
    /// The same at large sizes.
    TypeFontColor48,
    /// Settings and system files: a gear, at small sizes.
    TypeConfigColor20,
    /// The same at medium sizes.
    TypeConfigColor32,
    /// The same at large sizes.
    TypeConfigColor48,
    /// INI files with the label "INI" at medium sizes.
    TypeConfigIniColor32,
    /// The same at large sizes.
    TypeConfigIniColor48,
    /// Configuration files (.cfg) with the label "CFG" at medium sizes.
    TypeConfigCfgColor32,
    /// The same at large sizes.
    TypeConfigCfgColor48,
    /// Configuration files (.conf) with the label "CONF" at medium sizes.
    TypeConfigConfColor32,
    /// The same at large sizes.
    TypeConfigConfColor48,
    /// Registry files with the label "REG" at medium sizes.
    TypeConfigRegColor32,
    /// The same at large sizes.
    TypeConfigRegColor48,
    /// Setup information files with the label "INF" at medium sizes.
    TypeConfigInfColor32,
    /// The same at large sizes.
    TypeConfigInfColor48,
    /// Windows libraries with the label "DLL" at medium sizes.
    TypeConfigDllColor32,
    /// The same at large sizes.
    TypeConfigDllColor48,
    /// Linux libraries with the label "SO" at medium sizes.
    TypeConfigSoColor32,
    /// The same at large sizes.
    TypeConfigSoColor48,
    /// Windows system files with the label "SYS" at medium sizes.
    TypeConfigSysColor32,
    /// The same at large sizes.
    TypeConfigSysColor48,
    /// Certificates and keys: a certificate, at small sizes.
    TypeCertificateColor20,
    /// The same at medium sizes.
    TypeCertificateColor32,
    /// The same at large sizes.
    TypeCertificateColor48,
    /// Shortcuts: a link, at small sizes.
    TypeShortcutColor20,
    /// The same at medium sizes.
    TypeShortcutColor32,
    /// The same at large sizes.
    TypeShortcutColor48,
    /// Programs: an application window, at small sizes.
    TypeProgramColor20,
    /// The same at medium sizes.
    TypeProgramColor32,
    /// The same at large sizes.
    TypeProgramColor48,
    /// Scripts: a console window, at small sizes.
    TypeScriptColor20,
    /// The same at medium sizes.
    TypeScriptColor32,
    /// The same at large sizes.
    TypeScriptColor48,
    /// Shell scripts with the label "SH" at medium sizes.
    TypeScriptShColor32,
    /// The same at large sizes.
    TypeScriptShColor48,
    /// Bash scripts with the label "BASH" at medium sizes.
    TypeScriptBashColor32,
    /// The same at large sizes.
    TypeScriptBashColor48,
    /// Z shell scripts with the label "ZSH" at medium sizes.
    TypeScriptZshColor32,
    /// The same at large sizes.
    TypeScriptZshColor48,
    /// fish scripts with the label "FISH" at medium sizes.
    TypeScriptFishColor32,
    /// The same at large sizes.
    TypeScriptFishColor48,
    /// Batch files with the label "BAT" at medium sizes.
    TypeScriptBatColor32,
    /// The same at large sizes.
    TypeScriptBatColor48,
    /// Command scripts with the label "CMD" at medium sizes.
    TypeScriptCmdColor32,
    /// The same at large sizes.
    TypeScriptCmdColor48,
    /// `VBScript` with the label "VBS" at medium sizes.
    TypeScriptVbsColor32,
    /// The same at large sizes.
    TypeScriptVbsColor48,
    /// `PowerShell` scripts: a console window, at small sizes.
    TypeScriptPs1Color20,
    /// The same at medium sizes.
    TypeScriptPs1Color32,
    /// The same at large sizes.
    TypeScriptPs1Color48,
    /// `PowerShell` scripts with the label "PS1" at medium sizes.
    TypeScriptPs1Ps1Color32,
    /// The same at large sizes.
    TypeScriptPs1Ps1Color48,
    /// Web pages and Internet shortcuts: a globe, at small sizes.
    TypeWebColor20,
    /// The same at medium sizes.
    TypeWebColor32,
    /// The same at large sizes.
    TypeWebColor48,
    /// Web pages with the label "HTML" at medium sizes.
    TypeWebHtmlColor32,
    /// The same at large sizes.
    TypeWebHtmlColor48,
    /// Internet shortcuts with the label "URL" at medium sizes.
    TypeWebUrlColor32,
    /// The same at large sizes.
    TypeWebUrlColor48,
    /// Installer packages: a box, at small sizes.
    TypePackageColor20,
    /// The same at medium sizes.
    TypePackageColor32,
    /// The same at large sizes.
    TypePackageColor48,
    /// E-books: a book, at small sizes.
    TypeEbookColor20,
    /// The same at medium sizes.
    TypeEbookColor32,
    /// The same at large sizes.
    TypeEbookColor48,
    /// Calendars: a calendar, at small sizes.
    TypeCalendarColor20,
    /// The same at medium sizes.
    TypeCalendarColor32,
    /// The same at large sizes.
    TypeCalendarColor48,
    /// Contacts: a contact card, at small sizes.
    TypeContactColor20,
    /// The same at medium sizes.
    TypeContactColor32,
    /// The same at large sizes.
    TypeContactColor48,
    /// E-mail messages and mailboxes: an envelope, at small sizes.
    TypeMailColor20,
    /// The same at medium sizes.
    TypeMailColor32,
    /// The same at large sizes.
    TypeMailColor48,
    /// Databases: a database, at small sizes.
    TypeDatabaseColor20,
    /// The same at medium sizes.
    TypeDatabaseColor32,
    /// The same at large sizes.
    TypeDatabaseColor48,
    /// 3D models: a cube, at small sizes.
    Type3dModelColor20,
    /// The same at medium sizes.
    Type3dModelColor32,
    /// The same at large sizes.
    Type3dModelColor48,
    /// `eye_20_regular`: Show hidden files and Quick preview.
    Eye,
    /// Fluent Emoji `file_folder_flat`: the yellow folder of folders, tabs,
    /// the address bar, Quick access and network shares.
    FileFolder,
    /// `folder_20_regular`: the empty-folder page and Default file explorer.
    Folder,
    /// `folder_add_20_regular`: New folder.
    FolderAdd,
    /// `folder_zip_20_regular`: the badge that marks a ZIP archive, and New
    /// ▸ Compressed (zipped) Folder.
    /// `filter_20_regular`: Home's Filter button (Windows' funnel comes from
    /// the symbol font).
    Filter,
    FolderZip,
    /// `grid_20_regular`: View and the icon views.
    Grid,
    /// `hard_drive_20_regular`: Local Disk, drives and mapped network drives.
    HardDrive,
    /// `headphones_20_color`: audio files at small sizes.
    HeadphonesColor20,
    /// `headphones_32_color`: the same at medium sizes.
    HeadphonesColor32,
    /// `headphones_48_color`: the same at large sizes.
    HeadphonesColor48,
    /// `history_20_regular`: Previous versions.
    History,
    /// `home_20_regular`: Home.
    Home,
    /// `home_20_color`: Home in colour, in the navigation pane and on its tab.
    HomeColor20,
    /// `image_20_regular`: the Pictures folder and New ▸ Bitmap image.
    Image,
    /// `image_20_color`: pictures at small sizes.
    ImageColor20,
    /// `image_32_color`: the same at medium sizes.
    ImageColor32,
    /// `image_48_color`: the same at large sizes.
    ImageColor48,
    /// `info_20_regular`: About this build, the details pane's note, and the
    /// About settings and the notes of Settings.
    Info,
    /// `info_16_regular`: the note at the end of the list of an
    /// archive's contents (#93).
    Info16,
    /// Invert selection in the "…" menu: an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    InvertSelection24,
    /// `laptop_20_regular`: This PC.
    Laptop,
    /// `laptop_20_color`: This PC in colour, in the navigation pane and on
    /// its tab.
    LaptopColor20,
    /// `globe_desktop_20_regular`: the address bar's first icon on Network
    /// and its servers, as Windows 11 draws it (reference ref-27).
    GlobeDesktop,
    /// `link_20_regular`: Copy as path in the context menus, and New ▸
    /// Shortcut.
    Link,
    /// `mail_20_color`: Send to ▸ Mail recipient, in colour as in Windows.
    MailColor20,
    /// `lock_closed_16_regular`: a password-protected file in the list of an
    /// archive's contents (#93).
    LockClosed16,
    /// Map network drive in This PC's "…": an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    MapNetworkDrive24,
    /// `markdown_20_regular`: Quick preview's Markdown button, which shows
    /// a file formatted or as its source.
    Markdown,
    /// `maximize_20_regular`: the window's maximise button.
    Maximize,
    /// `more_horizontal_20_regular`: More options.
    MoreHorizontal,
    /// `music_note_2_20_regular`: the Music folder.
    MusicNote,
    /// The Music folder in colour: an original colour icon made for `OpenXplorer` in Fluent's colour style
    /// (`native/icon-sources`), as Microsoft publishes no colour design of it.
    MusicColor20,
    /// `open_20_regular`: the details pane's Open and a link's Show target.
    Open,
    /// Options in the "…" menu: an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    Options24,
    /// `organization_20_regular`: Network, its page, SMB addresses, Map
    /// network location and a location that cannot be reached.
    Organization,
    /// Network in colour, in the navigation pane: an original colour icon made for `OpenXplorer` in Fluent's colour style
    /// (`native/icon-sources`), as Microsoft publishes no colour design of it.
    NetworkColor20,
    /// `paint_brush_20_regular`: the Appearance settings.
    PaintBrush,
    /// `panel_left_20_regular`: View > Show > Navigation pane.
    PanelLeft,
    /// `panel_right_20_regular`: the details pane toggle.
    PanelRight,
    /// `panel_right_20_filled`: the open Details pane's filled pane, drawn
    /// in the accent over [`Icon::PanelRight`] on the Details button.
    PanelRightFilled,
    /// `panel_right_gallery_20_regular`: View > Preview pane.
    PanelRightGallery,
    /// `pause_16_regular`: pausing an action in the progress window.
    Pause16,
    /// `phone_20_regular`: phones and other devices.
    Phone,
    /// `play_16_regular`: resuming a paused action in the progress
    /// window.
    Play16,
    /// `pin_16_regular`: pins and the Quick access headings.
    Pin,
    /// `pin_16_filled`: the pin beside a pinned folder in the navigation pane
    /// and on Home's Quick access tiles, filled as Windows 11 draws it.
    PinFilled,
    /// `rectangle_landscape_20_regular`: View > Extra large icons and Large icons.
    RectangleLandscape,
    /// `rename_20_regular`: Rename.
    Rename,
    /// `search_20_regular`: the search box, Cache this folder for search,
    /// Select items matching, the settings search and the Search &
    /// indexing settings.
    Search,
    /// Search options in the command bar while searching, as Windows 11
    /// File Explorer shows it (SRCH-046).
    SearchSettings,
    /// `tag_20_regular`: colour tags, the item menu's Tags and the
    /// navigation pane's Tags.
    Tag,
    /// Select all in the "…" menu: an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    SelectAll24,
    /// `select_all_off_20_regular`: Select none until "…" took Windows 11's
    /// four squares for it (2026-11-03); still bundled with the approved
    /// set, for the owner to keep or remove.
    SelectAllOff,
    /// `select_all_on_20_regular`: Select all until "…" took Windows 11's
    /// blue squares for it (2026-11-04); still bundled with the approved
    /// set, for the owner to keep or remove.
    SelectAllOn,
    /// Select none in the "…" menu: an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    SelectNone24,
    /// `server_20_regular`: an SMB server on the network bar.
    Server,
    /// `settings_20_regular`: Settings.
    Settings,
    /// `share_20_regular`: Share in the command bar.
    Share,
    /// `shield_lock_20_regular`: the search index's privacy note.
    ShieldLock,
    /// `square_multiple_20_regular`: the window's restore button.
    SquareMultiple,
    /// `star_20_regular`: an empty star of the Details tab's Rating.
    Star,
    /// `star_20_filled`: a star the Rating gives.
    StarFilled,
    /// `subtract_20_regular`: the window's minimise button and Smaller text.
    Subtract,
    /// `table_20_regular`: New CSV file until New took Windows 11's list (2026-11-06);
    /// still bundled with the approved set, for the owner to keep or remove.
    Table,
    /// `text_bullet_list_ltr_20_regular`: the details view.
    TextBulletList,
    /// `text_description_ltr_20_regular`: the View button in Details, four
    /// plain lines as Windows 11 draws it.
    TextDescription,
    /// `desktop_16_regular`: Large icons' monitor on the View button.
    Desktop16,
    /// `expand_up_right_20_regular`: Show more options, as Windows 11's menus.
    ExpandUpRight,
    /// `pin_off_20_regular`: Unpin from Quick access, as Windows 11's menus.
    PinOff,
    /// `text_column_two_20_regular`: View > List.
    TextColumnTwo,
    /// `video_20_regular`: the Videos folder.
    Video,
    /// `video_20_color`: videos at small sizes.
    VideoColor20,
    /// `video_32_color`: the same at medium sizes.
    VideoColor32,
    /// `video_48_color`: the same at large sizes.
    VideoColor48,
    /// `warning_32_color`: the warning icon of a message box, such as
    /// Rename's question about a changed extension and Confirm Save As,
    /// in colour as Windows draws it.
    WarningColor32,
    /// `weather_moon_20_regular`: the dark appearance.
    WeatherMoon,
    /// `weather_sunny_20_regular`: the light appearance.
    WeatherSunny,
    /// `window_console_20_regular`: Open in Terminal.
    WindowConsole,
    /// `window_multiple_20_regular`: the General settings.
    WindowMultiple,
    /// `window_new_20_regular`: New window, in menus and in Settings.
    WindowNew,
    /// `wrench_20_regular`: Properties in the "…" menu, as Windows 11 draws it.
    Wrench,
    /// `play_20_regular`: Quick preview's Play.
    Play20,
    /// `pause_20_regular`: Quick preview's Pause.
    Pause20,
    /// `skip_back_10_20_regular`: Quick preview's Back 10 seconds.
    SkipBack10,
    /// `skip_forward_10_20_regular`: Quick preview's Forward 10 seconds.
    SkipForward10,
    /// `speaker_2_20_regular`: Quick preview's Volume.
    Speaker,
    /// `speaker_mute_20_regular`: Quick preview's Volume while muted.
    SpeakerMute,
    /// `book_open_20_regular`: Quick preview's Two pages.
    BookOpen,
    /// `text_wrap_20_regular`: Quick preview's Wrap lines.
    TextWrap,
    /// `arrow_maximize_16_regular`: the panes' button for the enlarged
    /// preview.
    ArrowMaximize16,
    /// `document_fit_16_regular`: the panes' Fit of a tall picture.
    DocumentFit16,
    /// `document_fit_20_regular`: Fit, which fills the height.
    DocumentFit20,
    /// The panes' Fit page of wide pages (own drawing).
    FitPageLandscape16,
    /// Fit page of wide pages (own drawing).
    FitPageLandscape20,
    /// The panes' Fit page of upright pages (own drawing).
    FitPagePortrait16,
    /// Fit page of upright pages (own drawing).
    FitPagePortrait20,
    /// The panes' Fit width of wide pages (own drawing).
    FitWidthLandscape16,
    /// Fit width of wide pages (own drawing).
    FitWidthLandscape20,
    /// The panes' Fit width of upright pages (own drawing).
    FitWidthPortrait16,
    /// Fit width of upright pages (own drawing).
    FitWidthPortrait20,
    /// `page_fit_16_regular`: the panes' Fit of a wide picture.
    PageFit16,
    /// `page_fit_20_regular`: Fit, which fills the width.
    PageFit20,
    /// `full_screen_maximize_20_regular`: Quick preview's Fill window.
    FullScreenMaximize,
    /// `full_screen_minimize_20_regular`: Quick preview's Exit fill window.
    FullScreenMinimize,
    /// `pin_12_regular`: the pin of a Fill window bar that may hide.
    Pin12,
    /// `pin_12_filled`: the pin of a Fill window bar kept shown.
    Pin12Filled,
    /// `filmstrip_20_regular`: Quick preview's Show filmstrip.
    Filmstrip,
    /// `play_12_filled`: the play mark on a video's or a song's tile in
    /// Quick preview's filmstrip.
    Play12Filled,
}

impl Icon {
    /// The icon's name in the app's icon theme: its file name under
    /// `resources/icons/hicolor/scalable/`, without `.svg`. An exhaustive
    /// table, hence its length.
    #[expect(clippy::too_many_lines, reason = "one arm per bundled icon")]
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Icon::Add => "ox-add-20-symbolic",
            Icon::AddNetworkLocation24 => "ox-add-network-location-24-symbolic",
            Icon::Apps | Icon::OpenWith => "ox-apps-20-symbolic",
            Icon::AppsListDetail => "ox-apps-list-detail-20-symbolic",
            Icon::ArrowAutofitHeight => "ox-arrow-autofit-height-20-symbolic",
            Icon::ArrowClockwise | Icon::RotateRight => "ox-arrow-clockwise-20-symbolic",
            Icon::ArrowCounterclockwise | Icon::RotateLeft => "ox-arrow-counterclockwise-20-symbolic",
            Icon::ArrowDown => "ox-arrow-down-20-symbolic",
            Icon::ArrowEject => "ox-arrow-eject-20-symbolic",
            Icon::ArrowDownload => "ox-arrow-download-20-symbolic",
            Icon::DownloadsColor20 => "ox-downloads-20-color",
            Icon::ArrowLeft => "ox-arrow-left-20-symbolic",
            Icon::ArrowRedo => "ox-arrow-redo-20-symbolic",
            Icon::ArrowReset => "ox-arrow-reset-20-symbolic",
            Icon::ArrowRight => "ox-arrow-right-20-symbolic",
            Icon::ArrowSort => "ox-arrow-sort-20-symbolic",
            Icon::ArrowSwap => "ox-arrow-swap-20-symbolic",
            Icon::ArrowUndo => "ox-arrow-undo-20-symbolic",
            Icon::ArrowUp => "ox-arrow-up-20-symbolic",
            Icon::ArrowUp16 => "ox-arrow-up-16-symbolic",
            Icon::Bluetooth => "ox-bluetooth-20-symbolic",
            Icon::Braces => "ox-braces-20-symbolic",
            Icon::CheckboxChecked => "ox-checkbox-checked-20-symbolic",
            Icon::CheckboxUnchecked => "ox-checkbox-unchecked-20-symbolic",
            Icon::Checkmark => "ox-checkmark-20-symbolic",
            Icon::ChevronDown => "ox-chevron-down-20-symbolic",
            Icon::CaretDown12Filled => "ox-caret-down-12-filled-symbolic",
            Icon::CaretUp12Filled => "ox-caret-up-12-filled-symbolic",
            Icon::ChevronDown16 => "ox-chevron-down-16-symbolic",
            Icon::ChevronDoubleLeft16 => "ox-chevron-double-left-16-symbolic",
            Icon::ChevronDoubleRight16 => "ox-chevron-double-right-16-symbolic",
            Icon::ChevronLeft16 => "ox-chevron-left-16-symbolic",
            Icon::ChevronRight16 => "ox-chevron-right-16-symbolic",
            Icon::ChevronUp16 => "ox-chevron-up-16-symbolic",
            Icon::CircleSmallFilled => "ox-circle-small-20-filled-symbolic",
            Icon::Branch => "ox-branch-20-symbolic",
            Icon::ClipboardPaste => "ox-clipboard-paste-20-symbolic",
            Icon::Clock => "ox-clock-20-symbolic",
            Icon::Cloud => "ox-cloud-20-symbolic",
            Icon::ContentView => "ox-content-view-20-symbolic",
            Icon::Copy => "ox-copy-20-symbolic",
            Icon::Cut => "ox-cut-20-symbolic",
            Icon::Delete => "ox-delete-20-symbolic",
            Icon::DeleteDismiss => "ox-delete-dismiss-20-symbolic",
            Icon::Desktop | Icon::ViewExtraLarge | Icon::ViewMedium => "ox-desktop-20-symbolic",
            Icon::DesktopColor20 => "ox-desktop-20-color",
            Icon::ViewLarge | Icon::Desktop16 => "ox-desktop-16-symbolic",
            Icon::TextDescription => "ox-text-description-ltr-20-symbolic",
            Icon::DisconnectNetworkDrive24 => "ox-disconnect-network-drive-24-symbolic",
            Icon::Dismiss => "ox-dismiss-20-symbolic",
            Icon::Dismiss16 => "ox-dismiss-16-symbolic",
            Icon::DismissCircleFilled => "ox-dismiss-circle-16-filled-symbolic",
            Icon::DismissCircleColor32 => "ox-dismiss-circle-32-color",
            Icon::Document => "ox-document-20-symbolic",
            Icon::DocumentAdd => "ox-document-add-20-symbolic",
            Icon::DocumentColor20 => "ox-document-20-color",
            Icon::DocumentColor32 => "ox-document-32-color",
            Icon::DocumentColor48 => "ox-document-48-color",
            Icon::DocumentCopy => "ox-document-copy-20-symbolic",
            Icon::DocumentText => "ox-document-text-20-symbolic",
            Icon::TypeTextColor20 => "ox-type-text-20-color",
            Icon::TypeTextColor32 => "ox-type-text-32-color",
            Icon::TypeTextColor48 => "ox-type-text-48-color",
            Icon::TypeTextTxtColor32 => "ox-type-text-txt-32-color",
            Icon::TypeTextTxtColor48 => "ox-type-text-txt-48-color",
            Icon::TypeTextMarkupColor20 => "ox-type-text-markup-20-color",
            Icon::TypeTextMarkupColor32 => "ox-type-text-markup-32-color",
            Icon::TypeTextMarkupColor48 => "ox-type-text-markup-48-color",
            Icon::TypeTextMarkupMdColor32 => "ox-type-text-markup-md-32-color",
            Icon::TypeTextMarkupMdColor48 => "ox-type-text-markup-md-48-color",
            Icon::TypeTextMarkupRstColor32 => "ox-type-text-markup-rst-32-color",
            Icon::TypeTextMarkupRstColor48 => "ox-type-text-markup-rst-48-color",
            Icon::TypeTextLogColor20 => "ox-type-text-log-20-color",
            Icon::TypeTextLogColor32 => "ox-type-text-log-32-color",
            Icon::TypeTextLogColor48 => "ox-type-text-log-48-color",
            Icon::TypeTextLogLogColor32 => "ox-type-text-log-log-32-color",
            Icon::TypeTextLogLogColor48 => "ox-type-text-log-log-48-color",
            Icon::TypeCodeColor20 => "ox-type-code-20-color",
            Icon::TypeCodeColor32 => "ox-type-code-32-color",
            Icon::TypeCodeColor48 => "ox-type-code-48-color",
            Icon::TypeCodeJsonColor20 => "ox-type-code-json-20-color",
            Icon::TypeCodeJsonColor32 => "ox-type-code-json-32-color",
            Icon::TypeCodeJsonColor48 => "ox-type-code-json-48-color",
            Icon::TypeCodeJsonJsonColor32 => "ox-type-code-json-json-32-color",
            Icon::TypeCodeJsonJsonColor48 => "ox-type-code-json-json-48-color",
            Icon::TypeCodeYamlColor20 => "ox-type-code-yaml-20-color",
            Icon::TypeCodeYamlColor32 => "ox-type-code-yaml-32-color",
            Icon::TypeCodeYamlColor48 => "ox-type-code-yaml-48-color",
            Icon::TypeCodeYamlYamlColor32 => "ox-type-code-yaml-yaml-32-color",
            Icon::TypeCodeYamlYamlColor48 => "ox-type-code-yaml-yaml-48-color",
            Icon::TypeCodeTomlColor20 => "ox-type-code-toml-20-color",
            Icon::TypeCodeTomlColor32 => "ox-type-code-toml-32-color",
            Icon::TypeCodeTomlColor48 => "ox-type-code-toml-48-color",
            Icon::TypeCodeTomlTomlColor32 => "ox-type-code-toml-toml-32-color",
            Icon::TypeCodeTomlTomlColor48 => "ox-type-code-toml-toml-48-color",
            Icon::TypeCodeXmlColor20 => "ox-type-code-xml-20-color",
            Icon::TypeCodeXmlColor32 => "ox-type-code-xml-32-color",
            Icon::TypeCodeXmlColor48 => "ox-type-code-xml-48-color",
            Icon::TypeCodeXmlXmlColor32 => "ox-type-code-xml-xml-32-color",
            Icon::TypeCodeXmlXmlColor48 => "ox-type-code-xml-xml-48-color",
            Icon::TypeCodeCssColor20 => "ox-type-code-css-20-color",
            Icon::TypeCodeCssColor32 => "ox-type-code-css-32-color",
            Icon::TypeCodeCssColor48 => "ox-type-code-css-48-color",
            Icon::TypeCodeCssCssColor32 => "ox-type-code-css-css-32-color",
            Icon::TypeCodeCssCssColor48 => "ox-type-code-css-css-48-color",
            Icon::TypeCodeSassColor20 => "ox-type-code-sass-20-color",
            Icon::TypeCodeSassColor32 => "ox-type-code-sass-32-color",
            Icon::TypeCodeSassColor48 => "ox-type-code-sass-48-color",
            Icon::TypeCodeSassScssColor32 => "ox-type-code-sass-scss-32-color",
            Icon::TypeCodeSassScssColor48 => "ox-type-code-sass-scss-48-color",
            Icon::TypeCodeSassSassColor32 => "ox-type-code-sass-sass-32-color",
            Icon::TypeCodeSassSassColor48 => "ox-type-code-sass-sass-48-color",
            Icon::TypeCodeLessColor20 => "ox-type-code-less-20-color",
            Icon::TypeCodeLessColor32 => "ox-type-code-less-32-color",
            Icon::TypeCodeLessColor48 => "ox-type-code-less-48-color",
            Icon::TypeCodeLessLessColor32 => "ox-type-code-less-less-32-color",
            Icon::TypeCodeLessLessColor48 => "ox-type-code-less-less-48-color",
            Icon::TypeCodeJsColor20 => "ox-type-code-js-20-color",
            Icon::TypeCodeJsColor32 => "ox-type-code-js-32-color",
            Icon::TypeCodeJsColor48 => "ox-type-code-js-48-color",
            Icon::TypeCodeJsJsColor32 => "ox-type-code-js-js-32-color",
            Icon::TypeCodeJsJsColor48 => "ox-type-code-js-js-48-color",
            Icon::TypeCodeJsJsxColor32 => "ox-type-code-js-jsx-32-color",
            Icon::TypeCodeJsJsxColor48 => "ox-type-code-js-jsx-48-color",
            Icon::TypeCodeTsColor20 => "ox-type-code-ts-20-color",
            Icon::TypeCodeTsColor32 => "ox-type-code-ts-32-color",
            Icon::TypeCodeTsColor48 => "ox-type-code-ts-48-color",
            Icon::TypeCodeTsTsColor32 => "ox-type-code-ts-ts-32-color",
            Icon::TypeCodeTsTsColor48 => "ox-type-code-ts-ts-48-color",
            Icon::TypeCodeTsTsxColor32 => "ox-type-code-ts-tsx-32-color",
            Icon::TypeCodeTsTsxColor48 => "ox-type-code-ts-tsx-48-color",
            Icon::TypeCodePhpColor20 => "ox-type-code-php-20-color",
            Icon::TypeCodePhpColor32 => "ox-type-code-php-32-color",
            Icon::TypeCodePhpColor48 => "ox-type-code-php-48-color",
            Icon::TypeCodePhpPhpColor32 => "ox-type-code-php-php-32-color",
            Icon::TypeCodePhpPhpColor48 => "ox-type-code-php-php-48-color",
            Icon::TypeCodePyColor20 => "ox-type-code-py-20-color",
            Icon::TypeCodePyColor32 => "ox-type-code-py-32-color",
            Icon::TypeCodePyColor48 => "ox-type-code-py-48-color",
            Icon::TypeCodePyPyColor32 => "ox-type-code-py-py-32-color",
            Icon::TypeCodePyPyColor48 => "ox-type-code-py-py-48-color",
            Icon::TypeCodeRsColor20 => "ox-type-code-rs-20-color",
            Icon::TypeCodeRsColor32 => "ox-type-code-rs-32-color",
            Icon::TypeCodeRsColor48 => "ox-type-code-rs-48-color",
            Icon::TypeCodeRsRsColor32 => "ox-type-code-rs-rs-32-color",
            Icon::TypeCodeRsRsColor48 => "ox-type-code-rs-rs-48-color",
            Icon::TypeCodeCColor20 => "ox-type-code-c-20-color",
            Icon::TypeCodeCColor32 => "ox-type-code-c-32-color",
            Icon::TypeCodeCColor48 => "ox-type-code-c-48-color",
            Icon::TypeCodeCCColor32 => "ox-type-code-c-c-32-color",
            Icon::TypeCodeCCColor48 => "ox-type-code-c-c-48-color",
            Icon::TypeCodeCHColor32 => "ox-type-code-c-h-32-color",
            Icon::TypeCodeCHColor48 => "ox-type-code-c-h-48-color",
            Icon::TypeCodeCppColor20 => "ox-type-code-cpp-20-color",
            Icon::TypeCodeCppColor32 => "ox-type-code-cpp-32-color",
            Icon::TypeCodeCppColor48 => "ox-type-code-cpp-48-color",
            Icon::TypeCodeCppCppColor32 => "ox-type-code-cpp-cpp-32-color",
            Icon::TypeCodeCppCppColor48 => "ox-type-code-cpp-cpp-48-color",
            Icon::TypeCodeCppHppColor32 => "ox-type-code-cpp-hpp-32-color",
            Icon::TypeCodeCppHppColor48 => "ox-type-code-cpp-hpp-48-color",
            Icon::TypeCodeCsColor20 => "ox-type-code-cs-20-color",
            Icon::TypeCodeCsColor32 => "ox-type-code-cs-32-color",
            Icon::TypeCodeCsColor48 => "ox-type-code-cs-48-color",
            Icon::TypeCodeCsCsharpColor32 => "ox-type-code-cs-csharp-32-color",
            Icon::TypeCodeCsCsharpColor48 => "ox-type-code-cs-csharp-48-color",
            Icon::TypeCodeGoColor20 => "ox-type-code-go-20-color",
            Icon::TypeCodeGoColor32 => "ox-type-code-go-32-color",
            Icon::TypeCodeGoColor48 => "ox-type-code-go-48-color",
            Icon::TypeCodeGoGoColor32 => "ox-type-code-go-go-32-color",
            Icon::TypeCodeGoGoColor48 => "ox-type-code-go-go-48-color",
            Icon::TypeCodeJavaColor20 => "ox-type-code-java-20-color",
            Icon::TypeCodeJavaColor32 => "ox-type-code-java-32-color",
            Icon::TypeCodeJavaColor48 => "ox-type-code-java-48-color",
            Icon::TypeCodeJavaJavaColor32 => "ox-type-code-java-java-32-color",
            Icon::TypeCodeJavaJavaColor48 => "ox-type-code-java-java-48-color",
            Icon::TypeCodeKtColor20 => "ox-type-code-kt-20-color",
            Icon::TypeCodeKtColor32 => "ox-type-code-kt-32-color",
            Icon::TypeCodeKtColor48 => "ox-type-code-kt-48-color",
            Icon::TypeCodeKtKtColor32 => "ox-type-code-kt-kt-32-color",
            Icon::TypeCodeKtKtColor48 => "ox-type-code-kt-kt-48-color",
            Icon::TypeCodeSwiftColor20 => "ox-type-code-swift-20-color",
            Icon::TypeCodeSwiftColor32 => "ox-type-code-swift-32-color",
            Icon::TypeCodeSwiftColor48 => "ox-type-code-swift-48-color",
            Icon::TypeCodeSwiftSwiftColor32 => "ox-type-code-swift-swift-32-color",
            Icon::TypeCodeSwiftSwiftColor48 => "ox-type-code-swift-swift-48-color",
            Icon::TypeCodeRbColor20 => "ox-type-code-rb-20-color",
            Icon::TypeCodeRbColor32 => "ox-type-code-rb-32-color",
            Icon::TypeCodeRbColor48 => "ox-type-code-rb-48-color",
            Icon::TypeCodeRbRbColor32 => "ox-type-code-rb-rb-32-color",
            Icon::TypeCodeRbRbColor48 => "ox-type-code-rb-rb-48-color",
            Icon::TypeCodeLuaColor20 => "ox-type-code-lua-20-color",
            Icon::TypeCodeLuaColor32 => "ox-type-code-lua-32-color",
            Icon::TypeCodeLuaColor48 => "ox-type-code-lua-48-color",
            Icon::TypeCodeLuaLuaColor32 => "ox-type-code-lua-lua-32-color",
            Icon::TypeCodeLuaLuaColor48 => "ox-type-code-lua-lua-48-color",
            Icon::TypeCodeVueColor20 => "ox-type-code-vue-20-color",
            Icon::TypeCodeVueColor32 => "ox-type-code-vue-32-color",
            Icon::TypeCodeVueColor48 => "ox-type-code-vue-48-color",
            Icon::TypeCodeVueVueColor32 => "ox-type-code-vue-vue-32-color",
            Icon::TypeCodeVueVueColor48 => "ox-type-code-vue-vue-48-color",
            Icon::TypeCodeSqlColor20 => "ox-type-code-sql-20-color",
            Icon::TypeCodeSqlColor32 => "ox-type-code-sql-32-color",
            Icon::TypeCodeSqlColor48 => "ox-type-code-sql-48-color",
            Icon::TypeCodeSqlSqlColor32 => "ox-type-code-sql-sql-32-color",
            Icon::TypeCodeSqlSqlColor48 => "ox-type-code-sql-sql-48-color",
            Icon::TypePdfColor20 => "ox-type-pdf-20-color",
            Icon::TypePdfColor32 => "ox-type-pdf-32-color",
            Icon::TypePdfColor48 => "ox-type-pdf-48-color",
            Icon::TypePdfPdfColor32 => "ox-type-pdf-pdf-32-color",
            Icon::TypePdfPdfColor48 => "ox-type-pdf-pdf-48-color",
            Icon::TypeWordProcessingColor20 => "ox-type-word-processing-20-color",
            Icon::TypeWordProcessingColor32 => "ox-type-word-processing-32-color",
            Icon::TypeWordProcessingColor48 => "ox-type-word-processing-48-color",
            Icon::TypeWordProcessingDocColor32 => "ox-type-word-processing-doc-32-color",
            Icon::TypeWordProcessingDocColor48 => "ox-type-word-processing-doc-48-color",
            Icon::TypeWordProcessingOdtColor32 => "ox-type-word-processing-odt-32-color",
            Icon::TypeWordProcessingOdtColor48 => "ox-type-word-processing-odt-48-color",
            Icon::TypeWordProcessingRtfColor32 => "ox-type-word-processing-rtf-32-color",
            Icon::TypeWordProcessingRtfColor48 => "ox-type-word-processing-rtf-48-color",
            Icon::TypeSpreadsheetColor20 => "ox-type-spreadsheet-20-color",
            Icon::TypeSpreadsheetColor32 => "ox-type-spreadsheet-32-color",
            Icon::TypeSpreadsheetColor48 => "ox-type-spreadsheet-48-color",
            Icon::TypeSpreadsheetXlsColor32 => "ox-type-spreadsheet-xls-32-color",
            Icon::TypeSpreadsheetXlsColor48 => "ox-type-spreadsheet-xls-48-color",
            Icon::TypeSpreadsheetOdsColor32 => "ox-type-spreadsheet-ods-32-color",
            Icon::TypeSpreadsheetOdsColor48 => "ox-type-spreadsheet-ods-48-color",
            Icon::TypeSpreadsheetCsvColor32 => "ox-type-spreadsheet-csv-32-color",
            Icon::TypeSpreadsheetCsvColor48 => "ox-type-spreadsheet-csv-48-color",
            Icon::TypePresentationColor20 => "ox-type-presentation-20-color",
            Icon::TypePresentationColor32 => "ox-type-presentation-32-color",
            Icon::TypePresentationColor48 => "ox-type-presentation-48-color",
            Icon::TypePresentationPptColor32 => "ox-type-presentation-ppt-32-color",
            Icon::TypePresentationPptColor48 => "ox-type-presentation-ppt-48-color",
            Icon::TypePresentationOdpColor32 => "ox-type-presentation-odp-32-color",
            Icon::TypePresentationOdpColor48 => "ox-type-presentation-odp-48-color",
            Icon::TypeDesignColor20 => "ox-type-design-20-color",
            Icon::TypeDesignColor32 => "ox-type-design-32-color",
            Icon::TypeDesignColor48 => "ox-type-design-48-color",
            Icon::TypeDesignPsdColor20 => "ox-type-design-psd-20-color",
            Icon::TypeDesignPsdColor32 => "ox-type-design-psd-32-color",
            Icon::TypeDesignPsdColor48 => "ox-type-design-psd-48-color",
            Icon::TypeDesignPsdPlainColor32 => "ox-type-design-psd-plain-32-color",
            Icon::TypeDesignPsdPlainColor48 => "ox-type-design-psd-plain-48-color",
            Icon::TypeDesignAiColor20 => "ox-type-design-ai-20-color",
            Icon::TypeDesignAiColor32 => "ox-type-design-ai-32-color",
            Icon::TypeDesignAiColor48 => "ox-type-design-ai-48-color",
            Icon::TypeDesignAiPlainColor32 => "ox-type-design-ai-plain-32-color",
            Icon::TypeDesignAiPlainColor48 => "ox-type-design-ai-plain-48-color",
            Icon::TypeDesignEpsColor20 => "ox-type-design-eps-20-color",
            Icon::TypeDesignEpsColor32 => "ox-type-design-eps-32-color",
            Icon::TypeDesignEpsColor48 => "ox-type-design-eps-48-color",
            Icon::TypeDesignEpsPlainColor32 => "ox-type-design-eps-plain-32-color",
            Icon::TypeDesignEpsPlainColor48 => "ox-type-design-eps-plain-48-color",
            Icon::TypeDesignInddColor20 => "ox-type-design-indd-20-color",
            Icon::TypeDesignInddColor32 => "ox-type-design-indd-32-color",
            Icon::TypeDesignInddColor48 => "ox-type-design-indd-48-color",
            Icon::TypeDesignInddPlainColor32 => "ox-type-design-indd-plain-32-color",
            Icon::TypeDesignInddPlainColor48 => "ox-type-design-indd-plain-48-color",
            Icon::TypeDesignXcfColor20 => "ox-type-design-xcf-20-color",
            Icon::TypeDesignXcfColor32 => "ox-type-design-xcf-32-color",
            Icon::TypeDesignXcfColor48 => "ox-type-design-xcf-48-color",
            Icon::TypeDesignXcfPlainColor32 => "ox-type-design-xcf-plain-32-color",
            Icon::TypeDesignXcfPlainColor48 => "ox-type-design-xcf-plain-48-color",
            Icon::TypeDesignKraColor20 => "ox-type-design-kra-20-color",
            Icon::TypeDesignKraColor32 => "ox-type-design-kra-32-color",
            Icon::TypeDesignKraColor48 => "ox-type-design-kra-48-color",
            Icon::TypeDesignKraPlainColor32 => "ox-type-design-kra-plain-32-color",
            Icon::TypeDesignKraPlainColor48 => "ox-type-design-kra-plain-48-color",
            Icon::TypeDesignOraColor20 => "ox-type-design-ora-20-color",
            Icon::TypeDesignOraColor32 => "ox-type-design-ora-32-color",
            Icon::TypeDesignOraColor48 => "ox-type-design-ora-48-color",
            Icon::TypeDesignOraPlainColor32 => "ox-type-design-ora-plain-32-color",
            Icon::TypeDesignOraPlainColor48 => "ox-type-design-ora-plain-48-color",
            Icon::TypeArchiveColor20 => "ox-type-archive-20-color",
            Icon::TypeArchiveColor32 => "ox-type-archive-32-color",
            Icon::TypeArchiveColor48 => "ox-type-archive-48-color",
            Icon::TypeArchive7zColor32 => "ox-type-archive-7z-32-color",
            Icon::TypeArchive7zColor48 => "ox-type-archive-7z-48-color",
            Icon::TypeArchiveRarColor32 => "ox-type-archive-rar-32-color",
            Icon::TypeArchiveRarColor48 => "ox-type-archive-rar-48-color",
            Icon::TypeArchiveTarColor32 => "ox-type-archive-tar-32-color",
            Icon::TypeArchiveTarColor48 => "ox-type-archive-tar-48-color",
            Icon::TypeArchiveGzColor32 => "ox-type-archive-gz-32-color",
            Icon::TypeArchiveGzColor48 => "ox-type-archive-gz-48-color",
            Icon::TypeArchiveTgzColor32 => "ox-type-archive-tgz-32-color",
            Icon::TypeArchiveTgzColor48 => "ox-type-archive-tgz-48-color",
            Icon::TypeArchiveBz2Color32 => "ox-type-archive-bz2-32-color",
            Icon::TypeArchiveBz2Color48 => "ox-type-archive-bz2-48-color",
            Icon::TypeArchiveTbz2Color32 => "ox-type-archive-tbz2-32-color",
            Icon::TypeArchiveTbz2Color48 => "ox-type-archive-tbz2-48-color",
            Icon::TypeArchiveXzColor32 => "ox-type-archive-xz-32-color",
            Icon::TypeArchiveXzColor48 => "ox-type-archive-xz-48-color",
            Icon::TypeArchiveTxzColor32 => "ox-type-archive-txz-32-color",
            Icon::TypeArchiveTxzColor48 => "ox-type-archive-txz-48-color",
            Icon::TypeArchiveZstColor32 => "ox-type-archive-zst-32-color",
            Icon::TypeArchiveZstColor48 => "ox-type-archive-zst-48-color",
            Icon::TypeArchiveTzstColor32 => "ox-type-archive-tzst-32-color",
            Icon::TypeArchiveTzstColor48 => "ox-type-archive-tzst-48-color",
            Icon::TypeArchiveLzColor32 => "ox-type-archive-lz-32-color",
            Icon::TypeArchiveLzColor48 => "ox-type-archive-lz-48-color",
            Icon::TypeArchiveLz4Color32 => "ox-type-archive-lz4-32-color",
            Icon::TypeArchiveLz4Color48 => "ox-type-archive-lz4-48-color",
            Icon::TypeArchiveCabColor32 => "ox-type-archive-cab-32-color",
            Icon::TypeArchiveCabColor48 => "ox-type-archive-cab-48-color",
            Icon::TypeArchiveLzmaColor48 => "ox-type-archive-lzma-48-color",
            Icon::TypeArchiveTarXzColor48 => "ox-type-archive-tar-xz-48-color",
            Icon::TypeArchiveTarGzColor48 => "ox-type-archive-tar-gz-48-color",
            Icon::TypeArchiveTarBz2Color48 => "ox-type-archive-tar-bz2-48-color",
            Icon::TypeArchiveTarZstColor48 => "ox-type-archive-tar-zst-48-color",
            Icon::TypeZipDocumentColor20 => "ox-type-zip-document-20-color",
            Icon::TypeZipDocumentColor32 => "ox-type-zip-document-32-color",
            Icon::TypeZipDocumentColor48 => "ox-type-zip-document-48-color",
            Icon::TypeZipFolderColor20 => "ox-type-zip-folder-20-color",
            Icon::TypeZipFolderColor32 => "ox-type-zip-folder-32-color",
            Icon::TypeZipFolderColor48 => "ox-type-zip-folder-48-color",
            Icon::TypeZipFolderZipColor32 => "ox-type-zip-folder-zip-32-color",
            Icon::TypeZipFolderZipColor48 => "ox-type-zip-folder-zip-48-color",
            Icon::TypeDiscImageColor20 => "ox-type-disc-image-20-color",
            Icon::TypeDiscImageColor32 => "ox-type-disc-image-32-color",
            Icon::TypeDiscImageColor48 => "ox-type-disc-image-48-color",
            Icon::TypeDiscImageIsoColor32 => "ox-type-disc-image-iso-32-color",
            Icon::TypeDiscImageIsoColor48 => "ox-type-disc-image-iso-48-color",
            Icon::TypeDiscImageImgColor32 => "ox-type-disc-image-img-32-color",
            Icon::TypeDiscImageImgColor48 => "ox-type-disc-image-img-48-color",
            Icon::TypeDiscImageVhdColor32 => "ox-type-disc-image-vhd-32-color",
            Icon::TypeDiscImageVhdColor48 => "ox-type-disc-image-vhd-48-color",
            Icon::TypeDiscImageVdiColor32 => "ox-type-disc-image-vdi-32-color",
            Icon::TypeDiscImageVdiColor48 => "ox-type-disc-image-vdi-48-color",
            Icon::TypeDiscImageDmgColor32 => "ox-type-disc-image-dmg-32-color",
            Icon::TypeDiscImageDmgColor48 => "ox-type-disc-image-dmg-48-color",
            Icon::TypeDiscImageVhdxColor48 => "ox-type-disc-image-vhdx-48-color",
            Icon::TypeDiscImageVmdkColor48 => "ox-type-disc-image-vmdk-48-color",
            Icon::TypeDiscImageQcowColor48 => "ox-type-disc-image-qcow-48-color",
            Icon::TypeFontColor20 => "ox-type-font-20-color",
            Icon::TypeFontColor32 => "ox-type-font-32-color",
            Icon::TypeFontColor48 => "ox-type-font-48-color",
            Icon::TypeConfigColor20 => "ox-type-config-20-color",
            Icon::TypeConfigColor32 => "ox-type-config-32-color",
            Icon::TypeConfigColor48 => "ox-type-config-48-color",
            Icon::TypeConfigIniColor32 => "ox-type-config-ini-32-color",
            Icon::TypeConfigIniColor48 => "ox-type-config-ini-48-color",
            Icon::TypeConfigCfgColor32 => "ox-type-config-cfg-32-color",
            Icon::TypeConfigCfgColor48 => "ox-type-config-cfg-48-color",
            Icon::TypeConfigConfColor32 => "ox-type-config-conf-32-color",
            Icon::TypeConfigConfColor48 => "ox-type-config-conf-48-color",
            Icon::TypeConfigRegColor32 => "ox-type-config-reg-32-color",
            Icon::TypeConfigRegColor48 => "ox-type-config-reg-48-color",
            Icon::TypeConfigInfColor32 => "ox-type-config-inf-32-color",
            Icon::TypeConfigInfColor48 => "ox-type-config-inf-48-color",
            Icon::TypeConfigDllColor32 => "ox-type-config-dll-32-color",
            Icon::TypeConfigDllColor48 => "ox-type-config-dll-48-color",
            Icon::TypeConfigSoColor32 => "ox-type-config-so-32-color",
            Icon::TypeConfigSoColor48 => "ox-type-config-so-48-color",
            Icon::TypeConfigSysColor32 => "ox-type-config-sys-32-color",
            Icon::TypeConfigSysColor48 => "ox-type-config-sys-48-color",
            Icon::TypeCertificateColor20 => "ox-type-certificate-20-color",
            Icon::TypeCertificateColor32 => "ox-type-certificate-32-color",
            Icon::TypeCertificateColor48 => "ox-type-certificate-48-color",
            Icon::TypeShortcutColor20 => "ox-type-shortcut-20-color",
            Icon::TypeShortcutColor32 => "ox-type-shortcut-32-color",
            Icon::TypeShortcutColor48 => "ox-type-shortcut-48-color",
            Icon::TypeProgramColor20 => "ox-type-program-20-color",
            Icon::TypeProgramColor32 => "ox-type-program-32-color",
            Icon::TypeProgramColor48 => "ox-type-program-48-color",
            Icon::TypeScriptColor20 => "ox-type-script-20-color",
            Icon::TypeScriptColor32 => "ox-type-script-32-color",
            Icon::TypeScriptColor48 => "ox-type-script-48-color",
            Icon::TypeScriptShColor32 => "ox-type-script-sh-32-color",
            Icon::TypeScriptShColor48 => "ox-type-script-sh-48-color",
            Icon::TypeScriptBashColor32 => "ox-type-script-bash-32-color",
            Icon::TypeScriptBashColor48 => "ox-type-script-bash-48-color",
            Icon::TypeScriptZshColor32 => "ox-type-script-zsh-32-color",
            Icon::TypeScriptZshColor48 => "ox-type-script-zsh-48-color",
            Icon::TypeScriptFishColor32 => "ox-type-script-fish-32-color",
            Icon::TypeScriptFishColor48 => "ox-type-script-fish-48-color",
            Icon::TypeScriptBatColor32 => "ox-type-script-bat-32-color",
            Icon::TypeScriptBatColor48 => "ox-type-script-bat-48-color",
            Icon::TypeScriptCmdColor32 => "ox-type-script-cmd-32-color",
            Icon::TypeScriptCmdColor48 => "ox-type-script-cmd-48-color",
            Icon::TypeScriptVbsColor32 => "ox-type-script-vbs-32-color",
            Icon::TypeScriptVbsColor48 => "ox-type-script-vbs-48-color",
            Icon::TypeScriptPs1Color20 => "ox-type-script-ps1-20-color",
            Icon::TypeScriptPs1Color32 => "ox-type-script-ps1-32-color",
            Icon::TypeScriptPs1Color48 => "ox-type-script-ps1-48-color",
            Icon::TypeScriptPs1Ps1Color32 => "ox-type-script-ps1-ps1-32-color",
            Icon::TypeScriptPs1Ps1Color48 => "ox-type-script-ps1-ps1-48-color",
            Icon::TypeWebColor20 => "ox-type-web-20-color",
            Icon::TypeWebColor32 => "ox-type-web-32-color",
            Icon::TypeWebColor48 => "ox-type-web-48-color",
            Icon::TypeWebHtmlColor32 => "ox-type-web-html-32-color",
            Icon::TypeWebHtmlColor48 => "ox-type-web-html-48-color",
            Icon::TypeWebUrlColor32 => "ox-type-web-url-32-color",
            Icon::TypeWebUrlColor48 => "ox-type-web-url-48-color",
            Icon::TypePackageColor20 => "ox-type-package-20-color",
            Icon::TypePackageColor32 => "ox-type-package-32-color",
            Icon::TypePackageColor48 => "ox-type-package-48-color",
            Icon::TypeEbookColor20 => "ox-type-ebook-20-color",
            Icon::TypeEbookColor32 => "ox-type-ebook-32-color",
            Icon::TypeEbookColor48 => "ox-type-ebook-48-color",
            Icon::TypeCalendarColor20 => "ox-type-calendar-20-color",
            Icon::TypeCalendarColor32 => "ox-type-calendar-32-color",
            Icon::TypeCalendarColor48 => "ox-type-calendar-48-color",
            Icon::TypeContactColor20 => "ox-type-contact-20-color",
            Icon::TypeContactColor32 => "ox-type-contact-32-color",
            Icon::TypeContactColor48 => "ox-type-contact-48-color",
            Icon::TypeMailColor20 => "ox-type-mail-20-color",
            Icon::TypeMailColor32 => "ox-type-mail-32-color",
            Icon::TypeMailColor48 => "ox-type-mail-48-color",
            Icon::TypeDatabaseColor20 => "ox-type-database-20-color",
            Icon::TypeDatabaseColor32 => "ox-type-database-32-color",
            Icon::TypeDatabaseColor48 => "ox-type-database-48-color",
            Icon::Type3dModelColor20 => "ox-type-3d-model-20-color",
            Icon::Type3dModelColor32 => "ox-type-3d-model-32-color",
            Icon::Type3dModelColor48 => "ox-type-3d-model-48-color",
            Icon::Eye => "ox-eye-20-symbolic",
            Icon::FileFolder => "ox-file-folder-flat",
            Icon::Folder => "ox-folder-20-symbolic",
            Icon::FolderAdd => "ox-folder-add-20-symbolic",
            Icon::FolderZip | Icon::ExtractAll => "ox-folder-zip-20-symbolic",
            Icon::Grid | Icon::ViewSmall => "ox-grid-20-symbolic",
            Icon::HardDrive => "ox-hard-drive-20-symbolic",
            Icon::HeadphonesColor20 => "ox-headphones-20-color",
            Icon::HeadphonesColor32 => "ox-headphones-32-color",
            Icon::HeadphonesColor48 => "ox-headphones-48-color",
            Icon::History => "ox-history-20-symbolic",
            Icon::Home => "ox-home-20-symbolic",
            Icon::HomeColor20 => "ox-home-20-color",
            Icon::Image | Icon::SetAsBackground => "ox-image-20-symbolic",
            Icon::ImageColor20 => "ox-image-20-color",
            Icon::ImageColor32 => "ox-image-32-color",
            Icon::ImageColor48 => "ox-image-48-color",
            Icon::Info => "ox-info-20-symbolic",
            Icon::Info16 => "ox-info-16-symbolic",
            Icon::InvertSelection24 => "ox-invert-selection-24-symbolic",
            Icon::Laptop => "ox-laptop-20-symbolic",
            Icon::LaptopColor20 => "ox-laptop-20-color",
            Icon::GlobeDesktop => "ox-globe-desktop-20-symbolic",
            Icon::Link | Icon::CopyAsPath => "ox-link-20-symbolic",
            Icon::MailColor20 => "ox-mail-20-color",
            Icon::LockClosed16 => "ox-lock-closed-16-symbolic",
            Icon::MapNetworkDrive24 => "ox-map-network-drive-24-symbolic",
            Icon::Markdown => "ox-markdown-20-symbolic",
            Icon::Play20 => "ox-play-20-symbolic",
            Icon::Pause20 => "ox-pause-20-symbolic",
            Icon::SkipBack10 => "ox-skip-back-10-20-symbolic",
            Icon::SkipForward10 => "ox-skip-forward-10-20-symbolic",
            Icon::Speaker => "ox-speaker-2-20-symbolic",
            Icon::SpeakerMute => "ox-speaker-mute-20-symbolic",
            Icon::BookOpen => "ox-book-open-20-symbolic",
            Icon::TextWrap => "ox-text-wrap-20-symbolic",
            Icon::ArrowMaximize16 => "ox-arrow-maximize-16-symbolic",
            Icon::DocumentFit16 => "ox-document-fit-16-symbolic",
            Icon::DocumentFit20 => "ox-document-fit-20-symbolic",
            Icon::FitPageLandscape16 => "ox-fit-page-landscape-16-symbolic",
            Icon::FitPageLandscape20 => "ox-fit-page-landscape-20-symbolic",
            Icon::FitPagePortrait16 => "ox-fit-page-portrait-16-symbolic",
            Icon::FitPagePortrait20 => "ox-fit-page-portrait-20-symbolic",
            Icon::FitWidthLandscape16 => "ox-fit-width-landscape-16-symbolic",
            Icon::FitWidthLandscape20 => "ox-fit-width-landscape-20-symbolic",
            Icon::FitWidthPortrait16 => "ox-fit-width-portrait-16-symbolic",
            Icon::FitWidthPortrait20 => "ox-fit-width-portrait-20-symbolic",
            Icon::PageFit16 => "ox-page-fit-16-symbolic",
            Icon::PageFit20 => "ox-page-fit-20-symbolic",
            Icon::FullScreenMaximize => "ox-full-screen-maximize-20-symbolic",
            Icon::FullScreenMinimize => "ox-full-screen-minimize-20-symbolic",
            Icon::Pin12 => "ox-pin-12-symbolic",
            Icon::Pin12Filled => "ox-pin-12-filled-symbolic",
            Icon::Filmstrip => "ox-filmstrip-20-symbolic",
            Icon::Play12Filled => "ox-play-12-filled-symbolic",
            Icon::Maximize => "ox-maximize-20-symbolic",
            Icon::ShowMoreOptions | Icon::ExpandUpRight => "ox-expand-up-right-20-symbolic",
            Icon::MoreHorizontal => "ox-more-horizontal-20-symbolic",
            Icon::MusicNote => "ox-music-note-2-20-symbolic",
            Icon::MusicColor20 => "ox-music-20-color",
            Icon::Open => "ox-open-20-symbolic",
            Icon::Options24 => "ox-options-24-symbolic",
            Icon::Organization => "ox-organization-20-symbolic",
            Icon::NetworkColor20 => "ox-network-20-color",
            Icon::PaintBrush => "ox-paint-brush-20-symbolic",
            Icon::PanelLeft => "ox-panel-left-20-symbolic",
            Icon::PanelRight => "ox-panel-right-20-symbolic",
            Icon::PanelRightFilled => "ox-panel-right-20-filled-symbolic",
            Icon::PanelRightGallery => "ox-panel-right-gallery-20-symbolic",
            Icon::Pause16 => "ox-pause-16-symbolic",
            Icon::Phone => "ox-phone-20-symbolic",
            Icon::Play16 => "ox-play-16-symbolic",
            Icon::Pin => "ox-pin-16-symbolic",
            Icon::Unpin | Icon::PinOff => "ox-pin-off-20-symbolic",
            Icon::PinFilled => "ox-pin-16-filled-symbolic",
            Icon::Filter => "ox-filter-20-symbolic",
            Icon::RectangleLandscape => "ox-rectangle-landscape-20-symbolic",
            Icon::Rename => "ox-rename-20-symbolic",
            Icon::Search => "ox-search-20-symbolic",
            Icon::SearchSettings => "ox-search-settings-20-symbolic",
            Icon::SelectAll24 => "ox-select-all-24-symbolic",
            Icon::SelectAllOff => "ox-select-all-off-20-symbolic",
            Icon::SelectAllOn => "ox-select-all-on-20-symbolic",
            Icon::SelectNone24 => "ox-select-none-24-symbolic",
            Icon::Server => "ox-server-20-symbolic",
            Icon::Settings => "ox-settings-20-symbolic",
            Icon::Share => "ox-share-20-symbolic",
            Icon::ShieldLock => "ox-shield-lock-20-symbolic",
            Icon::WarningColor32 => "ox-warning-32-color",
            Icon::SquareMultiple => "ox-square-multiple-20-symbolic",
            Icon::Star => "ox-star-20-symbolic",
            Icon::StarFilled => "ox-star-20-filled-symbolic",
            Icon::Subtract => "ox-subtract-20-symbolic",
            Icon::Tag => "ox-tag-20-symbolic",
            Icon::Table => "ox-table-20-symbolic",
            Icon::TextBulletList => "ox-text-bullet-list-ltr-20-symbolic",
            Icon::TextColumnTwo => "ox-text-column-two-20-symbolic",
            Icon::Video => "ox-video-20-symbolic",
            Icon::VideoColor20 => "ox-video-20-color",
            Icon::VideoColor32 => "ox-video-32-color",
            Icon::VideoColor48 => "ox-video-48-color",
            Icon::WeatherMoon => "ox-weather-moon-20-symbolic",
            Icon::WeatherSunny => "ox-weather-sunny-20-symbolic",
            Icon::WindowConsole => "ox-window-console-20-symbolic",
            Icon::WindowMultiple => "ox-window-multiple-20-symbolic",
            Icon::WindowNew | Icon::OpenInNewWindow | Icon::OpenInNewTab => "ox-window-new-20-symbolic",
            Icon::Wrench => "ox-wrench-20-symbolic",
        }
    }

    /// The glyph of a standard folder, as Quick access shows it; `None` for
    /// the Public folder, which shows the folder art. Templates shares the
    /// Documents glyph, as `KnownFolder::glyph` in ox-core says.
    pub(crate) const fn for_known_folder(folder: KnownFolder) -> Option<Icon> {
        match folder {
            KnownFolder::Desktop => Some(Icon::Desktop),
            KnownFolder::Downloads => Some(Icon::ArrowDownload),
            KnownFolder::Documents | KnownFolder::Templates => Some(Icon::Document),
            KnownFolder::Pictures => Some(Icon::Image),
            KnownFolder::Music => Some(Icon::MusicNote),
            KnownFolder::Videos => Some(Icon::Video),
            KnownFolder::Public => None,
        }
    }

    /// The colour picture that stands for a place's glyph where Windows 11
    /// File Explorer draws the place in colour (its navigation pane and
    /// tabs): Home, Gallery, This PC, Network and the standard folders.
    /// `None` for every other glyph, which keeps its tint.
    pub(crate) const fn in_colour(self) -> Option<Icon> {
        match self {
            Icon::Home => Some(Icon::HomeColor20),
            Icon::Image => Some(Icon::ImageColor20),
            Icon::Desktop => Some(Icon::DesktopColor20),
            Icon::ArrowDownload => Some(Icon::DownloadsColor20),
            Icon::Document => Some(Icon::DocumentColor20),
            Icon::MusicNote => Some(Icon::MusicColor20),
            Icon::Video => Some(Icon::VideoColor20),
            Icon::Laptop => Some(Icon::LaptopColor20),
            Icon::Organization => Some(Icon::NetworkColor20),
            _ => None,
        }
    }
}

/// The roles that draw another icon's bundled file but take a glyph of
/// their own from the Windows symbol font (LOOK-031): they are not in
/// [`ALL_ICONS`], whose names match the vendored files one to one.
pub(crate) const COMMAND_ROLES: [Icon; 14] = [
    Icon::RotateLeft,
    Icon::RotateRight,
    Icon::SetAsBackground,
    Icon::CopyAsPath,
    Icon::OpenWith,
    Icon::OpenInNewWindow,
    Icon::Unpin,
    Icon::ShowMoreOptions,
    Icon::ViewLarge,
    Icon::ViewExtraLarge,
    Icon::OpenInNewTab,
    Icon::ViewMedium,
    Icon::ViewSmall,
    Icon::ExtractAll,
];

/// Every icon, in the order of [`Icon`]: for the tests that check each one
/// ships, is recorded and resolves, and to find the icon a drawn name
/// stands for ([`super::user_glyphs`]).
pub(crate) const ALL_ICONS: &[Icon] = &[
    Icon::Add,
    Icon::AddNetworkLocation24,
    Icon::Apps,
    Icon::AppsListDetail,
    Icon::ArrowAutofitHeight,
    Icon::ArrowClockwise,
    Icon::ArrowCounterclockwise,
    Icon::ArrowDown,
    Icon::ArrowEject,
    Icon::ArrowDownload,
    Icon::DownloadsColor20,
    Icon::ArrowLeft,
    Icon::ArrowRedo,
    Icon::ArrowReset,
    Icon::ArrowRight,
    Icon::ArrowSort,
    Icon::ArrowSwap,
    Icon::ArrowUndo,
    Icon::ArrowUp,
    Icon::ArrowUp16,
    Icon::Bluetooth,
    Icon::Braces,
    Icon::CaretDown12Filled,
    Icon::CaretUp12Filled,
    Icon::CheckboxChecked,
    Icon::CheckboxUnchecked,
    Icon::Checkmark,
    Icon::ChevronDown,
    Icon::ChevronDoubleLeft16,
    Icon::ChevronDoubleRight16,
    Icon::ChevronDown16,
    Icon::ChevronLeft16,
    Icon::ChevronRight16,
    Icon::ChevronUp16,
    Icon::CircleSmallFilled,
    Icon::Branch,
    Icon::ClipboardPaste,
    Icon::Clock,
    Icon::Cloud,
    Icon::ContentView,
    Icon::Copy,
    Icon::Cut,
    Icon::Delete,
    Icon::DeleteDismiss,
    Icon::Desktop,
    Icon::DesktopColor20,
    Icon::DisconnectNetworkDrive24,
    Icon::Dismiss,
    Icon::Dismiss16,
    Icon::DismissCircleFilled,
    Icon::DismissCircleColor32,
    Icon::Document,
    Icon::DocumentAdd,
    Icon::DocumentColor20,
    Icon::DocumentColor32,
    Icon::DocumentColor48,
    Icon::DocumentCopy,
    Icon::DocumentText,
    Icon::TypeTextColor20,
    Icon::TypeTextColor32,
    Icon::TypeTextColor48,
    Icon::TypeTextTxtColor32,
    Icon::TypeTextTxtColor48,
    Icon::TypeTextMarkupColor20,
    Icon::TypeTextMarkupColor32,
    Icon::TypeTextMarkupColor48,
    Icon::TypeTextMarkupMdColor32,
    Icon::TypeTextMarkupMdColor48,
    Icon::TypeTextMarkupRstColor32,
    Icon::TypeTextMarkupRstColor48,
    Icon::TypeTextLogColor20,
    Icon::TypeTextLogColor32,
    Icon::TypeTextLogColor48,
    Icon::TypeTextLogLogColor32,
    Icon::TypeTextLogLogColor48,
    Icon::TypeCodeColor20,
    Icon::TypeCodeColor32,
    Icon::TypeCodeColor48,
    Icon::TypeCodeJsonColor20,
    Icon::TypeCodeJsonColor32,
    Icon::TypeCodeJsonColor48,
    Icon::TypeCodeJsonJsonColor32,
    Icon::TypeCodeJsonJsonColor48,
    Icon::TypeCodeYamlColor20,
    Icon::TypeCodeYamlColor32,
    Icon::TypeCodeYamlColor48,
    Icon::TypeCodeYamlYamlColor32,
    Icon::TypeCodeYamlYamlColor48,
    Icon::TypeCodeTomlColor20,
    Icon::TypeCodeTomlColor32,
    Icon::TypeCodeTomlColor48,
    Icon::TypeCodeTomlTomlColor32,
    Icon::TypeCodeTomlTomlColor48,
    Icon::TypeCodeXmlColor20,
    Icon::TypeCodeXmlColor32,
    Icon::TypeCodeXmlColor48,
    Icon::TypeCodeXmlXmlColor32,
    Icon::TypeCodeXmlXmlColor48,
    Icon::TypeCodeCssColor20,
    Icon::TypeCodeCssColor32,
    Icon::TypeCodeCssColor48,
    Icon::TypeCodeCssCssColor32,
    Icon::TypeCodeCssCssColor48,
    Icon::TypeCodeSassColor20,
    Icon::TypeCodeSassColor32,
    Icon::TypeCodeSassColor48,
    Icon::TypeCodeSassScssColor32,
    Icon::TypeCodeSassScssColor48,
    Icon::TypeCodeSassSassColor32,
    Icon::TypeCodeSassSassColor48,
    Icon::TypeCodeLessColor20,
    Icon::TypeCodeLessColor32,
    Icon::TypeCodeLessColor48,
    Icon::TypeCodeLessLessColor32,
    Icon::TypeCodeLessLessColor48,
    Icon::TypeCodeJsColor20,
    Icon::TypeCodeJsColor32,
    Icon::TypeCodeJsColor48,
    Icon::TypeCodeJsJsColor32,
    Icon::TypeCodeJsJsColor48,
    Icon::TypeCodeJsJsxColor32,
    Icon::TypeCodeJsJsxColor48,
    Icon::TypeCodeTsColor20,
    Icon::TypeCodeTsColor32,
    Icon::TypeCodeTsColor48,
    Icon::TypeCodeTsTsColor32,
    Icon::TypeCodeTsTsColor48,
    Icon::TypeCodeTsTsxColor32,
    Icon::TypeCodeTsTsxColor48,
    Icon::TypeCodePhpColor20,
    Icon::TypeCodePhpColor32,
    Icon::TypeCodePhpColor48,
    Icon::TypeCodePhpPhpColor32,
    Icon::TypeCodePhpPhpColor48,
    Icon::TypeCodePyColor20,
    Icon::TypeCodePyColor32,
    Icon::TypeCodePyColor48,
    Icon::TypeCodePyPyColor32,
    Icon::TypeCodePyPyColor48,
    Icon::TypeCodeRsColor20,
    Icon::TypeCodeRsColor32,
    Icon::TypeCodeRsColor48,
    Icon::TypeCodeRsRsColor32,
    Icon::TypeCodeRsRsColor48,
    Icon::TypeCodeCColor20,
    Icon::TypeCodeCColor32,
    Icon::TypeCodeCColor48,
    Icon::TypeCodeCCColor32,
    Icon::TypeCodeCCColor48,
    Icon::TypeCodeCHColor32,
    Icon::TypeCodeCHColor48,
    Icon::TypeCodeCppColor20,
    Icon::TypeCodeCppColor32,
    Icon::TypeCodeCppColor48,
    Icon::TypeCodeCppCppColor32,
    Icon::TypeCodeCppCppColor48,
    Icon::TypeCodeCppHppColor32,
    Icon::TypeCodeCppHppColor48,
    Icon::TypeCodeCsColor20,
    Icon::TypeCodeCsColor32,
    Icon::TypeCodeCsColor48,
    Icon::TypeCodeCsCsharpColor32,
    Icon::TypeCodeCsCsharpColor48,
    Icon::TypeCodeGoColor20,
    Icon::TypeCodeGoColor32,
    Icon::TypeCodeGoColor48,
    Icon::TypeCodeGoGoColor32,
    Icon::TypeCodeGoGoColor48,
    Icon::TypeCodeJavaColor20,
    Icon::TypeCodeJavaColor32,
    Icon::TypeCodeJavaColor48,
    Icon::TypeCodeJavaJavaColor32,
    Icon::TypeCodeJavaJavaColor48,
    Icon::TypeCodeKtColor20,
    Icon::TypeCodeKtColor32,
    Icon::TypeCodeKtColor48,
    Icon::TypeCodeKtKtColor32,
    Icon::TypeCodeKtKtColor48,
    Icon::TypeCodeSwiftColor20,
    Icon::TypeCodeSwiftColor32,
    Icon::TypeCodeSwiftColor48,
    Icon::TypeCodeSwiftSwiftColor32,
    Icon::TypeCodeSwiftSwiftColor48,
    Icon::TypeCodeRbColor20,
    Icon::TypeCodeRbColor32,
    Icon::TypeCodeRbColor48,
    Icon::TypeCodeRbRbColor32,
    Icon::TypeCodeRbRbColor48,
    Icon::TypeCodeLuaColor20,
    Icon::TypeCodeLuaColor32,
    Icon::TypeCodeLuaColor48,
    Icon::TypeCodeLuaLuaColor32,
    Icon::TypeCodeLuaLuaColor48,
    Icon::TypeCodeVueColor20,
    Icon::TypeCodeVueColor32,
    Icon::TypeCodeVueColor48,
    Icon::TypeCodeVueVueColor32,
    Icon::TypeCodeVueVueColor48,
    Icon::TypeCodeSqlColor20,
    Icon::TypeCodeSqlColor32,
    Icon::TypeCodeSqlColor48,
    Icon::TypeCodeSqlSqlColor32,
    Icon::TypeCodeSqlSqlColor48,
    Icon::TypePdfColor20,
    Icon::TypePdfColor32,
    Icon::TypePdfColor48,
    Icon::TypePdfPdfColor32,
    Icon::TypePdfPdfColor48,
    Icon::TypeWordProcessingColor20,
    Icon::TypeWordProcessingColor32,
    Icon::TypeWordProcessingColor48,
    Icon::TypeWordProcessingDocColor32,
    Icon::TypeWordProcessingDocColor48,
    Icon::TypeWordProcessingOdtColor32,
    Icon::TypeWordProcessingOdtColor48,
    Icon::TypeWordProcessingRtfColor32,
    Icon::TypeWordProcessingRtfColor48,
    Icon::TypeSpreadsheetColor20,
    Icon::TypeSpreadsheetColor32,
    Icon::TypeSpreadsheetColor48,
    Icon::TypeSpreadsheetXlsColor32,
    Icon::TypeSpreadsheetXlsColor48,
    Icon::TypeSpreadsheetOdsColor32,
    Icon::TypeSpreadsheetOdsColor48,
    Icon::TypeSpreadsheetCsvColor32,
    Icon::TypeSpreadsheetCsvColor48,
    Icon::TypePresentationColor20,
    Icon::TypePresentationColor32,
    Icon::TypePresentationColor48,
    Icon::TypePresentationPptColor32,
    Icon::TypePresentationPptColor48,
    Icon::TypePresentationOdpColor32,
    Icon::TypePresentationOdpColor48,
    Icon::TypeDesignColor20,
    Icon::TypeDesignColor32,
    Icon::TypeDesignColor48,
    Icon::TypeDesignPsdColor20,
    Icon::TypeDesignPsdColor32,
    Icon::TypeDesignPsdColor48,
    Icon::TypeDesignPsdPlainColor32,
    Icon::TypeDesignPsdPlainColor48,
    Icon::TypeDesignAiColor20,
    Icon::TypeDesignAiColor32,
    Icon::TypeDesignAiColor48,
    Icon::TypeDesignAiPlainColor32,
    Icon::TypeDesignAiPlainColor48,
    Icon::TypeDesignEpsColor20,
    Icon::TypeDesignEpsColor32,
    Icon::TypeDesignEpsColor48,
    Icon::TypeDesignEpsPlainColor32,
    Icon::TypeDesignEpsPlainColor48,
    Icon::TypeDesignInddColor20,
    Icon::TypeDesignInddColor32,
    Icon::TypeDesignInddColor48,
    Icon::TypeDesignInddPlainColor32,
    Icon::TypeDesignInddPlainColor48,
    Icon::TypeDesignXcfColor20,
    Icon::TypeDesignXcfColor32,
    Icon::TypeDesignXcfColor48,
    Icon::TypeDesignXcfPlainColor32,
    Icon::TypeDesignXcfPlainColor48,
    Icon::TypeDesignKraColor20,
    Icon::TypeDesignKraColor32,
    Icon::TypeDesignKraColor48,
    Icon::TypeDesignKraPlainColor32,
    Icon::TypeDesignKraPlainColor48,
    Icon::TypeDesignOraColor20,
    Icon::TypeDesignOraColor32,
    Icon::TypeDesignOraColor48,
    Icon::TypeDesignOraPlainColor32,
    Icon::TypeDesignOraPlainColor48,
    Icon::TypeArchiveColor20,
    Icon::TypeArchiveColor32,
    Icon::TypeArchiveColor48,
    Icon::TypeArchive7zColor32,
    Icon::TypeArchive7zColor48,
    Icon::TypeArchiveRarColor32,
    Icon::TypeArchiveRarColor48,
    Icon::TypeArchiveTarColor32,
    Icon::TypeArchiveTarColor48,
    Icon::TypeArchiveGzColor32,
    Icon::TypeArchiveGzColor48,
    Icon::TypeArchiveTgzColor32,
    Icon::TypeArchiveTgzColor48,
    Icon::TypeArchiveBz2Color32,
    Icon::TypeArchiveBz2Color48,
    Icon::TypeArchiveTbz2Color32,
    Icon::TypeArchiveTbz2Color48,
    Icon::TypeArchiveXzColor32,
    Icon::TypeArchiveXzColor48,
    Icon::TypeArchiveTxzColor32,
    Icon::TypeArchiveTxzColor48,
    Icon::TypeArchiveZstColor32,
    Icon::TypeArchiveZstColor48,
    Icon::TypeArchiveTzstColor32,
    Icon::TypeArchiveTzstColor48,
    Icon::TypeArchiveLzColor32,
    Icon::TypeArchiveLzColor48,
    Icon::TypeArchiveLz4Color32,
    Icon::TypeArchiveLz4Color48,
    Icon::TypeArchiveCabColor32,
    Icon::TypeArchiveCabColor48,
    Icon::TypeArchiveLzmaColor48,
    Icon::TypeArchiveTarXzColor48,
    Icon::TypeArchiveTarGzColor48,
    Icon::TypeArchiveTarBz2Color48,
    Icon::TypeArchiveTarZstColor48,
    Icon::TypeZipDocumentColor20,
    Icon::TypeZipDocumentColor32,
    Icon::TypeZipDocumentColor48,
    Icon::TypeZipFolderColor20,
    Icon::TypeZipFolderColor32,
    Icon::TypeZipFolderColor48,
    Icon::TypeZipFolderZipColor32,
    Icon::TypeZipFolderZipColor48,
    Icon::TypeDiscImageColor20,
    Icon::TypeDiscImageColor32,
    Icon::TypeDiscImageColor48,
    Icon::TypeDiscImageIsoColor32,
    Icon::TypeDiscImageIsoColor48,
    Icon::TypeDiscImageImgColor32,
    Icon::TypeDiscImageImgColor48,
    Icon::TypeDiscImageVhdColor32,
    Icon::TypeDiscImageVhdColor48,
    Icon::TypeDiscImageVdiColor32,
    Icon::TypeDiscImageVdiColor48,
    Icon::TypeDiscImageDmgColor32,
    Icon::TypeDiscImageDmgColor48,
    Icon::TypeDiscImageVhdxColor48,
    Icon::TypeDiscImageVmdkColor48,
    Icon::TypeDiscImageQcowColor48,
    Icon::TypeFontColor20,
    Icon::TypeFontColor32,
    Icon::TypeFontColor48,
    Icon::TypeConfigColor20,
    Icon::TypeConfigColor32,
    Icon::TypeConfigColor48,
    Icon::TypeConfigIniColor32,
    Icon::TypeConfigIniColor48,
    Icon::TypeConfigCfgColor32,
    Icon::TypeConfigCfgColor48,
    Icon::TypeConfigConfColor32,
    Icon::TypeConfigConfColor48,
    Icon::TypeConfigRegColor32,
    Icon::TypeConfigRegColor48,
    Icon::TypeConfigInfColor32,
    Icon::TypeConfigInfColor48,
    Icon::TypeConfigDllColor32,
    Icon::TypeConfigDllColor48,
    Icon::TypeConfigSoColor32,
    Icon::TypeConfigSoColor48,
    Icon::TypeConfigSysColor32,
    Icon::TypeConfigSysColor48,
    Icon::TypeCertificateColor20,
    Icon::TypeCertificateColor32,
    Icon::TypeCertificateColor48,
    Icon::TypeShortcutColor20,
    Icon::TypeShortcutColor32,
    Icon::TypeShortcutColor48,
    Icon::TypeProgramColor20,
    Icon::TypeProgramColor32,
    Icon::TypeProgramColor48,
    Icon::TypeScriptColor20,
    Icon::TypeScriptColor32,
    Icon::TypeScriptColor48,
    Icon::TypeScriptShColor32,
    Icon::TypeScriptShColor48,
    Icon::TypeScriptBashColor32,
    Icon::TypeScriptBashColor48,
    Icon::TypeScriptZshColor32,
    Icon::TypeScriptZshColor48,
    Icon::TypeScriptFishColor32,
    Icon::TypeScriptFishColor48,
    Icon::TypeScriptBatColor32,
    Icon::TypeScriptBatColor48,
    Icon::TypeScriptCmdColor32,
    Icon::TypeScriptCmdColor48,
    Icon::TypeScriptVbsColor32,
    Icon::TypeScriptVbsColor48,
    Icon::TypeScriptPs1Color20,
    Icon::TypeScriptPs1Color32,
    Icon::TypeScriptPs1Color48,
    Icon::TypeScriptPs1Ps1Color32,
    Icon::TypeScriptPs1Ps1Color48,
    Icon::TypeWebColor20,
    Icon::TypeWebColor32,
    Icon::TypeWebColor48,
    Icon::TypeWebHtmlColor32,
    Icon::TypeWebHtmlColor48,
    Icon::TypeWebUrlColor32,
    Icon::TypeWebUrlColor48,
    Icon::TypePackageColor20,
    Icon::TypePackageColor32,
    Icon::TypePackageColor48,
    Icon::TypeEbookColor20,
    Icon::TypeEbookColor32,
    Icon::TypeEbookColor48,
    Icon::TypeCalendarColor20,
    Icon::TypeCalendarColor32,
    Icon::TypeCalendarColor48,
    Icon::TypeContactColor20,
    Icon::TypeContactColor32,
    Icon::TypeContactColor48,
    Icon::TypeMailColor20,
    Icon::TypeMailColor32,
    Icon::TypeMailColor48,
    Icon::TypeDatabaseColor20,
    Icon::TypeDatabaseColor32,
    Icon::TypeDatabaseColor48,
    Icon::Type3dModelColor20,
    Icon::Type3dModelColor32,
    Icon::Type3dModelColor48,
    Icon::Eye,
    Icon::FileFolder,
    Icon::Folder,
    Icon::FolderAdd,
    Icon::Filter,
    Icon::FolderZip,
    Icon::Grid,
    Icon::HardDrive,
    Icon::HeadphonesColor20,
    Icon::HeadphonesColor32,
    Icon::HeadphonesColor48,
    Icon::History,
    Icon::Home,
    Icon::HomeColor20,
    Icon::Image,
    Icon::ImageColor20,
    Icon::ImageColor32,
    Icon::ImageColor48,
    Icon::Info,
    Icon::Info16,
    Icon::InvertSelection24,
    Icon::Laptop,
    Icon::LaptopColor20,
    Icon::GlobeDesktop,
    Icon::Link,
    Icon::MailColor20,
    Icon::LockClosed16,
    Icon::MapNetworkDrive24,
    Icon::Markdown,
    Icon::Maximize,
    Icon::MoreHorizontal,
    Icon::MusicNote,
    Icon::MusicColor20,
    Icon::Open,
    Icon::Options24,
    Icon::Organization,
    Icon::NetworkColor20,
    Icon::PaintBrush,
    Icon::PanelLeft,
    Icon::PanelRight,
    Icon::PanelRightFilled,
    Icon::PanelRightGallery,
    Icon::Pause16,
    Icon::Phone,
    Icon::Play16,
    Icon::Pin,
    Icon::PinFilled,
    Icon::RectangleLandscape,
    Icon::Rename,
    Icon::Search,
    Icon::SearchSettings,
    Icon::SelectAll24,
    Icon::SelectAllOff,
    Icon::SelectAllOn,
    Icon::SelectNone24,
    Icon::Server,
    Icon::Settings,
    Icon::Share,
    Icon::ShieldLock,
    Icon::SquareMultiple,
    Icon::Star,
    Icon::StarFilled,
    Icon::Subtract,
    Icon::Tag,
    Icon::Table,
    Icon::TextBulletList,
    Icon::TextDescription,
    Icon::Desktop16,
    Icon::ExpandUpRight,
    Icon::PinOff,
    Icon::TextColumnTwo,
    Icon::Video,
    Icon::VideoColor20,
    Icon::VideoColor32,
    Icon::VideoColor48,
    Icon::WarningColor32,
    Icon::WeatherMoon,
    Icon::WeatherSunny,
    Icon::WindowConsole,
    Icon::WindowMultiple,
    Icon::WindowNew,
    Icon::Wrench,
    Icon::Play20,
    Icon::Pause20,
    Icon::SkipBack10,
    Icon::SkipForward10,
    Icon::Speaker,
    Icon::SpeakerMute,
    Icon::BookOpen,
    Icon::TextWrap,
    Icon::ArrowMaximize16,
    Icon::DocumentFit16,
    Icon::DocumentFit20,
    Icon::FitPageLandscape16,
    Icon::FitPageLandscape20,
    Icon::FitPagePortrait16,
    Icon::FitPagePortrait20,
    Icon::FitWidthLandscape16,
    Icon::FitWidthLandscape20,
    Icon::FitWidthPortrait16,
    Icon::FitWidthPortrait20,
    Icon::PageFit16,
    Icon::PageFit20,
    Icon::FullScreenMaximize,
    Icon::FullScreenMinimize,
    Icon::Pin12,
    Icon::Pin12Filled,
    Icon::Filmstrip,
    Icon::Play12Filled,
];

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::path::{Path, PathBuf};

    use gtk::glib;

    use super::*;

    /// The vendored icons: `resources/icons/hicolor/scalable`.
    fn scalable_directory() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/icons/hicolor/scalable")
    }

    /// Every vendored file, by icon name, with its path relative to
    /// [`scalable_directory`] (such as `actions/ox-add-20-symbolic.svg`).
    fn vendored_files() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        for context in fs::read_dir(scalable_directory()).expect("the icons are vendored") {
            let context = context.expect("a readable icon context").path();
            let context_name = context
                .file_name()
                .expect("a context directory")
                .to_string_lossy()
                .into_owned();
            for file in fs::read_dir(&context).expect("a readable icon context") {
                let file_name = file
                    .expect("a readable icon")
                    .file_name()
                    .to_string_lossy()
                    .into_owned();
                let name = file_name
                    .strip_suffix(".svg")
                    .expect("icons are SVG files")
                    .to_owned();
                let path = format!("{context_name}/{file_name}");
                if let Some(twin) = files.insert(name, path.clone()) {
                    panic!("one icon in two places: {twin} and {path}");
                }
            }
        }
        files
    }

    /// The file path and SHA-256 of one row of the table in `SOURCES.md`,
    /// such as "| `actions/ox-add-20-symbolic.svg` | … | eace… |"; `None`
    /// for any other line.
    fn checksum_row(line: &str) -> Option<(String, String)> {
        let row = line.strip_prefix("| `")?;
        let (path, rest) = row.split_once('`')?;
        let checksum = rest.trim_end_matches(" |").rsplit("| ").next()?;
        Some((path.to_owned(), checksum.trim().to_owned()))
    }

    /// The SHA-256 each file has in `SOURCES.md`, by its path relative to
    /// [`scalable_directory`].
    fn recorded_checksums() -> BTreeMap<String, String> {
        let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/icons/SOURCES.md");
        let text = fs::read_to_string(sources).expect("SOURCES.md records the icons");
        text.lines().filter_map(checksum_row).collect()
    }

    #[test]
    fn every_icon_ships_as_a_file_and_every_file_is_an_icon() {
        let files: BTreeSet<String> = vendored_files().into_keys().collect();
        let names: BTreeSet<String> = ALL_ICONS.iter().map(|icon| icon.name().to_owned()).collect();
        assert_eq!(names.len(), ALL_ICONS.len(), "every icon has a name of its own");
        assert_eq!(names, files, "the icons and the vendored files match one to one");
    }

    /// Only colour art may keep its own colours; everything else must
    /// follow the text colour.
    #[test]
    fn only_colour_art_is_not_symbolic() {
        for &icon in ALL_ICONS {
            let is_colour_art = icon.name().ends_with("-color") || icon == Icon::FileFolder;
            assert_eq!(!icon.name().ends_with("-symbolic"), is_colour_art, "{icon:?}");
        }
    }

    /// The files are exactly the upstream ones: none was edited after its
    /// checksum was recorded.
    #[test]
    fn every_vendored_file_matches_the_checksum_in_sources() {
        let recorded = recorded_checksums();
        let files = vendored_files();
        assert_eq!(recorded.len(), files.len(), "SOURCES.md lists every file once");
        for relative in files.values() {
            let bytes = fs::read(scalable_directory().join(relative)).expect("a readable icon");
            let checksum = glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &bytes)
                .expect("GLib computes SHA-256");
            assert_eq!(
                recorded.get(relative).map(String::as_str),
                Some(checksum.as_str()),
                "{relative}"
            );
        }
    }

    /// A glyph name of app.js, as ox-core's `KnownFolder::glyph` gives it,
    /// and the Fluent icon the approved icon mapping chose for it.
    struct GlyphCase {
        app_glyph: &'static str,
        icon: Option<Icon>,
    }

    /// [`Icon::for_known_folder`] repeats ox-core's glyph table in Fluent
    /// icons; the two must agree, Templates sharing the Documents glyph
    /// included.
    #[test]
    fn every_known_folder_shows_the_fluent_icon_of_its_ox_core_glyph() {
        let mapping = [
            GlyphCase {
                app_glyph: "desktop",
                icon: Some(Icon::Desktop),
            },
            GlyphCase {
                app_glyph: "downloads",
                icon: Some(Icon::ArrowDownload),
            },
            GlyphCase {
                app_glyph: "documents",
                icon: Some(Icon::Document),
            },
            GlyphCase {
                app_glyph: "pictures",
                icon: Some(Icon::Image),
            },
            GlyphCase {
                app_glyph: "music",
                icon: Some(Icon::MusicNote),
            },
            GlyphCase {
                app_glyph: "videos",
                icon: Some(Icon::Video),
            },
            // "folder" is the folder art, not a glyph.
            GlyphCase {
                app_glyph: "folder",
                icon: None,
            },
        ];
        for folder in KnownFolder::ALL {
            let app_glyph = folder.glyph();
            let case = mapping
                .iter()
                .find(|case| case.app_glyph == app_glyph)
                .unwrap_or_else(|| panic!("the icon mapping has no icon for {app_glyph:?}"));
            assert_eq!(Icon::for_known_folder(folder), case.icon, "{folder:?}");
        }
    }

    /// parity: LOOK-015
    #[test]
    fn every_quick_access_folder_has_its_own_glyph() {
        let glyphs: BTreeSet<&str> = KnownFolder::QUICK_ACCESS
            .into_iter()
            .filter_map(Icon::for_known_folder)
            .map(Icon::name)
            .collect();
        assert_eq!(glyphs.len(), KnownFolder::QUICK_ACCESS.len());
        assert_eq!(
            Icon::for_known_folder(KnownFolder::Public),
            None,
            "Public shows the folder art"
        );
    }
}
