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
    /// `bluetooth_20_regular`: Send to ▸ Bluetooth device.
    Bluetooth,
    /// `braces_20_regular`: New JSON file until New took Windows 11's list (2026-11-06);
    /// still bundled with the approved set, for the owner to keep or remove.
    Braces,
    /// `checkbox_checked_20_regular`: View > Show > Item check boxes.
    CheckboxChecked,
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
    /// `code_20_color`: code and JSON files at small sizes.
    CodeColor20,
    /// `code_24_color`: code and JSON files at larger sizes, the
    /// largest design of this picture.
    CodeColor24,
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
    /// `document_text_20_color`: text and Markdown files at small sizes.
    DocumentTextColor20,
    /// `document_text_32_color`: the same at medium sizes.
    DocumentTextColor32,
    /// `document_text_48_color`: the same at large sizes.
    DocumentTextColor48,
    /// The colour icon of PDFs without their format name: at small sizes, and at every size with
    /// format names off at small sizes: Fluent's colour page in the type's colours with text lines,
    /// written by `native/tools/build_file_type_icons.py`. Their family's picture, which Settings >
    /// File icons offers for the kind and every format of the family shows where its name is not
    /// drawn.
    TypePdfColor20,
    /// The same at medium sizes.
    TypePdfColor32,
    /// The same at large sizes.
    TypePdfColor48,
    /// The colour icon of PDFs at medium sizes: Fluent's colour page in the type's colours with
    /// text lines and the label "PDF", written by `native/tools/build_file_type_icons.py`. At small
    /// sizes, where the label is not drawn, and with format names off, they show their family's
    /// picture, [`Icon::TypePdfColor20`].
    TypePdfPdfColor32,
    /// The same at large sizes.
    TypePdfPdfColor48,
    /// The colour icon of word-processing documents without a picture of their own (`.pages`,
    /// `.abw`, `.wpd`) at small sizes: Fluent's colour page in the type's colours with a paragraph
    /// mark, written by `native/tools/build_file_type_icons.py`. Their family's picture, which
    /// Settings > File icons offers for the kind and every format of the family shows where its
    /// name is not drawn.
    TypeWordProcessingColor20,
    /// The same at medium sizes.
    TypeWordProcessingColor32,
    /// The same at large sizes.
    TypeWordProcessingColor48,
    /// The colour icon of Word's documents at medium sizes: Fluent's colour page in the type's
    /// colours with a paragraph mark and the label "DOC", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture,
    /// [`Icon::TypeWordProcessingColor20`].
    TypeWordProcessingDocColor32,
    /// The same at large sizes.
    TypeWordProcessingDocColor48,
    /// The colour icon of `OpenDocument` text at medium sizes: Fluent's colour page in the type's
    /// colours with a paragraph mark and the label "ODT", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture,
    /// [`Icon::TypeWordProcessingColor20`].
    TypeWordProcessingOdtColor32,
    /// The same at large sizes.
    TypeWordProcessingOdtColor48,
    /// The colour icon of Rich Text Format documents at medium sizes: Fluent's colour page in the
    /// type's colours with a paragraph mark and the label "RTF", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture,
    /// [`Icon::TypeWordProcessingColor20`].
    TypeWordProcessingRtfColor32,
    /// The same at large sizes.
    TypeWordProcessingRtfColor48,
    /// The colour icon of spreadsheets without a picture of their own (`.numbers`, `.tsv`) at small
    /// sizes: Fluent's colour page in the type's colours with a table, written by
    /// `native/tools/build_file_type_icons.py`. Their family's picture, which Settings > File icons
    /// offers for the kind and every format of the family shows where its name is not drawn.
    TypeSpreadsheetColor20,
    /// The same at medium sizes.
    TypeSpreadsheetColor32,
    /// The same at large sizes.
    TypeSpreadsheetColor48,
    /// The colour icon of Excel's spreadsheets at medium sizes: Fluent's colour page in the type's
    /// colours with a table and the label "XLS", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeSpreadsheetColor20`].
    TypeSpreadsheetXlsColor32,
    /// The same at large sizes.
    TypeSpreadsheetXlsColor48,
    /// The colour icon of `OpenDocument` spreadsheets at medium sizes: Fluent's colour page in the
    /// type's colours with a table and the label "ODS", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeSpreadsheetColor20`].
    TypeSpreadsheetOdsColor32,
    /// The same at large sizes.
    TypeSpreadsheetOdsColor48,
    /// The colour icon of comma-separated values at medium sizes: Fluent's colour page in the
    /// type's colours with a table and the label "CSV", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeSpreadsheetColor20`].
    TypeSpreadsheetCsvColor32,
    /// The same at large sizes.
    TypeSpreadsheetCsvColor48,
    /// The colour icon of presentations without a picture of their own (Keynote) at small sizes:
    /// Fluent's colour page in the type's colours with a bar chart, written by
    /// `native/tools/build_file_type_icons.py`. Their family's picture, which Settings > File icons
    /// offers for the kind and every format of the family shows where its name is not drawn.
    TypePresentationColor20,
    /// The same at medium sizes.
    TypePresentationColor32,
    /// The same at large sizes.
    TypePresentationColor48,
    /// The colour icon of `PowerPoint`'s presentations at medium sizes: Fluent's colour page in the
    /// type's colours with a bar chart and the label "PPT", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypePresentationColor20`].
    TypePresentationPptColor32,
    /// The same at large sizes.
    TypePresentationPptColor48,
    /// The colour icon of `OpenDocument` presentations at medium sizes: Fluent's colour page in the
    /// type's colours with a bar chart and the label "ODP", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypePresentationColor20`].
    TypePresentationOdpColor32,
    /// The same at large sizes.
    TypePresentationOdpColor48,
    /// The colour icon of design files as a family at small sizes: Fluent's colour page in the
    /// type's colours with a drawn shape, written by `native/tools/build_file_type_icons.py`. The
    /// picture Settings > File icons offers for the kind.
    TypeDesignColor20,
    /// The same at medium sizes.
    TypeDesignColor32,
    /// The same at large sizes.
    TypeDesignColor48,
    /// The colour icon of Photoshop documents at small sizes: Fluent's colour page in the type's
    /// colours with a picture (and the label "PSD" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignPsdColor20,
    /// The same at medium sizes.
    TypeDesignPsdColor32,
    /// The same at large sizes.
    TypeDesignPsdColor48,
    /// The colour icon of Photoshop documents at medium sizes with Settings' "Show format names on
    /// file icons" off: [`Icon::TypeDesignPsdColor32`] without its label, written by
    /// `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignPsdColor20`] serves, which has none.
    TypeDesignPsdPlainColor32,
    /// The same at large sizes.
    TypeDesignPsdPlainColor48,
    /// The colour icon of Illustrator drawings at small sizes: Fluent's colour page in the type's
    /// colours with a pen (and the label "AI" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignAiColor20,
    /// The same at medium sizes.
    TypeDesignAiColor32,
    /// The same at large sizes.
    TypeDesignAiColor48,
    /// The colour icon of Illustrator drawings at medium sizes with Settings' "Show format names on
    /// file icons" off: [`Icon::TypeDesignAiColor32`] without its label, written by
    /// `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignAiColor20`] serves, which has none.
    TypeDesignAiPlainColor32,
    /// The same at large sizes.
    TypeDesignAiPlainColor48,
    /// The colour icon of Encapsulated `PostScript` files at small sizes: Fluent's colour page in
    /// the type's colours with shapes (and the label "EPS" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignEpsColor20,
    /// The same at medium sizes.
    TypeDesignEpsColor32,
    /// The same at large sizes.
    TypeDesignEpsColor48,
    /// The colour icon of Encapsulated `PostScript` files at medium sizes with Settings' "Show
    /// format names on file icons" off: [`Icon::TypeDesignEpsColor32`] without its label, written
    /// by `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignEpsColor20`] serves, which has none.
    TypeDesignEpsPlainColor32,
    /// The same at large sizes.
    TypeDesignEpsPlainColor48,
    /// The colour icon of `InDesign` layouts at small sizes: Fluent's colour page in the type's
    /// colours with two text columns (and the label "INDD" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignInddColor20,
    /// The same at medium sizes.
    TypeDesignInddColor32,
    /// The same at large sizes.
    TypeDesignInddColor48,
    /// The colour icon of `InDesign` layouts at medium sizes with Settings' "Show format names on
    /// file icons" off: [`Icon::TypeDesignInddColor32`] without its label, written by
    /// `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignInddColor20`] serves, which has none.
    TypeDesignInddPlainColor32,
    /// The same at large sizes.
    TypeDesignInddPlainColor48,
    /// The colour icon of GIMP images at small sizes: Fluent's colour page in the type's colours
    /// with a paint brush (and the label "XCF" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignXcfColor20,
    /// The same at medium sizes.
    TypeDesignXcfColor32,
    /// The same at large sizes.
    TypeDesignXcfColor48,
    /// The colour icon of GIMP images at medium sizes with Settings' "Show format names on file
    /// icons" off: [`Icon::TypeDesignXcfColor32`] without its label, written by
    /// `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignXcfColor20`] serves, which has none.
    TypeDesignXcfPlainColor32,
    /// The same at large sizes.
    TypeDesignXcfPlainColor48,
    /// The colour icon of Krita images at small sizes: Fluent's colour page in the type's colours
    /// with a palette (and the label "KRA" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignKraColor20,
    /// The same at medium sizes.
    TypeDesignKraColor32,
    /// The same at large sizes.
    TypeDesignKraColor48,
    /// The colour icon of Krita images at medium sizes with Settings' "Show format names on file
    /// icons" off: [`Icon::TypeDesignKraColor32`] without its label, written by
    /// `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignKraColor20`] serves, which has none.
    TypeDesignKraPlainColor32,
    /// The same at large sizes.
    TypeDesignKraPlainColor48,
    /// The colour icon of `OpenRaster` images at small sizes: Fluent's colour page in the type's
    /// colours with layers (and the label "ORA" at medium and large sizes), written by
    /// `native/tools/build_file_type_icons.py`.
    TypeDesignOraColor20,
    /// The same at medium sizes.
    TypeDesignOraColor32,
    /// The same at large sizes.
    TypeDesignOraColor48,
    /// The colour icon of `OpenRaster` images at medium sizes with Settings' "Show format names on
    /// file icons" off: [`Icon::TypeDesignOraColor32`] without its label, written by
    /// `native/tools/build_file_type_icons.py`. At small sizes the format's own
    /// [`Icon::TypeDesignOraColor20`] serves, which has none.
    TypeDesignOraPlainColor32,
    /// The same at large sizes.
    TypeDesignOraPlainColor48,
    /// The colour icon of archives without a picture of their own (`.Z`, `.taz`) at small sizes:
    /// Fluent's colour page in the type's colours with a zipper, written by
    /// `native/tools/build_file_type_icons.py`. Their family's picture, which Settings > File icons
    /// offers for the kind and every format of the family shows where its name is not drawn.
    TypeArchiveColor20,
    /// The same at medium sizes.
    TypeArchiveColor32,
    /// The same at large sizes.
    TypeArchiveColor48,
    /// The colour icon of 7z archives at medium sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "7Z", written by `native/tools/build_file_type_icons.py`. At
    /// small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchive7zColor32,
    /// The same at large sizes.
    TypeArchive7zColor48,
    /// The colour icon of RAR archives at medium sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "RAR", written by `native/tools/build_file_type_icons.py`. At
    /// small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveRarColor32,
    /// The same at large sizes.
    TypeArchiveRarColor48,
    /// The colour icon of TAR archives at medium sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "TAR", written by `native/tools/build_file_type_icons.py`. At
    /// small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveTarColor32,
    /// The same at large sizes.
    TypeArchiveTarColor48,
    /// The colour icon of gzip files, `.tar.gz` ones too at medium sizes: Fluent's colour page in
    /// the type's colours with a zipper and the label "GZ", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveGzColor32,
    /// The same at large sizes.
    TypeArchiveGzColor48,
    /// The colour icon of `.tgz` archives at medium sizes: Fluent's colour page in the type's
    /// colours with a zipper and the label "TGZ", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveTgzColor32,
    /// The same at large sizes.
    TypeArchiveTgzColor48,
    /// The colour icon of bzip2 files, `.tar.bz2` ones too at medium sizes: Fluent's colour page in
    /// the type's colours with a zipper and the label "BZ2", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveBz2Color32,
    /// The same at large sizes.
    TypeArchiveBz2Color48,
    /// The colour icon of `.tbz2` archives at medium sizes: Fluent's colour page in the type's
    /// colours with a zipper and the label "TBZ2", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveTbz2Color32,
    /// The same at large sizes.
    TypeArchiveTbz2Color48,
    /// The colour icon of xz files, `.tar.xz` ones too at medium sizes: Fluent's colour page in the
    /// type's colours with a zipper and the label "XZ", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveXzColor32,
    /// The same at large sizes.
    TypeArchiveXzColor48,
    /// The colour icon of `.txz` archives at medium sizes: Fluent's colour page in the type's
    /// colours with a zipper and the label "TXZ", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveTxzColor32,
    /// The same at large sizes.
    TypeArchiveTxzColor48,
    /// The colour icon of Zstandard files, `.tar.zst` ones too at medium sizes: Fluent's colour
    /// page in the type's colours with a zipper and the label "ZST", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveZstColor32,
    /// The same at large sizes.
    TypeArchiveZstColor48,
    /// The colour icon of `.tzst` archives at medium sizes: Fluent's colour page in the type's
    /// colours with a zipper and the label "TZST", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveTzstColor32,
    /// The same at large sizes.
    TypeArchiveTzstColor48,
    /// The colour icon of lzip files at medium sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "LZ", written by `native/tools/build_file_type_icons.py`. At
    /// small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveLzColor32,
    /// The same at large sizes.
    TypeArchiveLzColor48,
    /// The colour icon of LZ4 files at medium sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "LZ4", written by `native/tools/build_file_type_icons.py`. At
    /// small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveLz4Color32,
    /// The same at large sizes.
    TypeArchiveLz4Color48,
    /// The colour icon of Cabinet files at medium sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "CAB", written by `native/tools/build_file_type_icons.py`. At
    /// small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveCabColor32,
    /// The same at large sizes.
    TypeArchiveCabColor48,
    /// The colour icon of LZMA files at large sizes: Fluent's colour page in the type's colours
    /// with a zipper and the label "LZMA", written by `native/tools/build_file_type_icons.py`. At
    /// small and medium sizes, where the label is not drawn, and with format names off, they show
    /// their family's picture, [`Icon::TypeArchiveColor20`].
    TypeArchiveLzmaColor48,
    /// The colour icon of disc and disk images without a picture of their own (`.qcow2`) at small
    /// sizes: Fluent's colour page in the type's colours with a disc, written by
    /// `native/tools/build_file_type_icons.py`. Their family's picture, which Settings > File icons
    /// offers for the kind and every format of the family shows where its name is not drawn.
    TypeDiscImageColor20,
    /// The same at medium sizes.
    TypeDiscImageColor32,
    /// The same at large sizes.
    TypeDiscImageColor48,
    /// The colour icon of ISO disc images at medium sizes: Fluent's colour page in the type's
    /// colours with a disc and the label "ISO", written by `native/tools/build_file_type_icons.py`.
    /// At small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeDiscImageColor20`].
    TypeDiscImageIsoColor32,
    /// The same at large sizes.
    TypeDiscImageIsoColor48,
    /// The colour icon of raw disk images at medium sizes: Fluent's colour page in the type's
    /// colours with a disc and the label "IMG", written by `native/tools/build_file_type_icons.py`.
    /// At small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeDiscImageColor20`].
    TypeDiscImageImgColor32,
    /// The same at large sizes.
    TypeDiscImageImgColor48,
    /// The colour icon of virtual hard disks at medium sizes: Fluent's colour page in the type's
    /// colours with a disc and the label "VHD", written by `native/tools/build_file_type_icons.py`.
    /// At small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeDiscImageColor20`].
    TypeDiscImageVhdColor32,
    /// The same at large sizes.
    TypeDiscImageVhdColor48,
    /// The colour icon of `VirtualBox` disk images at medium sizes: Fluent's colour page in the
    /// type's colours with a disc and the label "VDI", written by
    /// `native/tools/build_file_type_icons.py`. At small sizes, where the label is not drawn, and
    /// with format names off, they show their family's picture, [`Icon::TypeDiscImageColor20`].
    TypeDiscImageVdiColor32,
    /// The same at large sizes.
    TypeDiscImageVdiColor48,
    /// The colour icon of Apple disk images at medium sizes: Fluent's colour page in the type's
    /// colours with a disc and the label "DMG", written by `native/tools/build_file_type_icons.py`.
    /// At small sizes, where the label is not drawn, and with format names off, they show their
    /// family's picture, [`Icon::TypeDiscImageColor20`].
    TypeDiscImageDmgColor32,
    /// The same at large sizes.
    TypeDiscImageDmgColor48,
    /// The colour icon of Hyper-V virtual hard disks (VHDX) at large sizes: Fluent's colour page in
    /// the type's colours with a disc and the label "VHDX", written by
    /// `native/tools/build_file_type_icons.py`. At small and medium sizes, where the label is not
    /// drawn, and with format names off, they show their family's picture,
    /// [`Icon::TypeDiscImageColor20`].
    TypeDiscImageVhdxColor48,
    /// The colour icon of `VMware` virtual disks at large sizes: Fluent's colour page in the type's
    /// colours with a disc and the label "VMDK", written by
    /// `native/tools/build_file_type_icons.py`. At small and medium sizes, where the label is not
    /// drawn, and with format names off, they show their family's picture,
    /// [`Icon::TypeDiscImageColor20`].
    TypeDiscImageVmdkColor48,
    /// The colour icon of QEMU disk images (`.qcow`) at large sizes: Fluent's colour page in the
    /// type's colours with a disc and the label "QCOW", written by
    /// `native/tools/build_file_type_icons.py`. At small and medium sizes, where the label is not
    /// drawn, and with format names off, they show their family's picture,
    /// [`Icon::TypeDiscImageColor20`].
    TypeDiscImageQcowColor48,
    /// The colour icon of fonts at small sizes: Fluent's colour page in the type's colours with
    /// "Aa", written by `native/tools/build_file_type_icons.py`.
    TypeFontColor20,
    /// The same at medium sizes.
    TypeFontColor32,
    /// The same at large sizes.
    TypeFontColor48,
    /// The colour icon of settings and system files at small sizes: Fluent's colour page in the
    /// type's colours with a gear, written by `native/tools/build_file_type_icons.py`.
    TypeConfigColor20,
    /// The same at medium sizes.
    TypeConfigColor32,
    /// The same at large sizes.
    TypeConfigColor48,
    /// The colour icon of certificates and keys at small sizes: Fluent's colour page in the type's
    /// colours with a certificate, written by `native/tools/build_file_type_icons.py`.
    TypeCertificateColor20,
    /// The same at medium sizes.
    TypeCertificateColor32,
    /// The same at large sizes.
    TypeCertificateColor48,
    /// The colour icon of shortcuts at small sizes: Fluent's colour page in the type's colours with
    /// a link, written by `native/tools/build_file_type_icons.py`.
    TypeShortcutColor20,
    /// The same at medium sizes.
    TypeShortcutColor32,
    /// The same at large sizes.
    TypeShortcutColor48,
    /// The colour icon of programs at small sizes: Fluent's colour page in the type's colours with
    /// an application window, written by `native/tools/build_file_type_icons.py`.
    TypeProgramColor20,
    /// The same at medium sizes.
    TypeProgramColor32,
    /// The same at large sizes.
    TypeProgramColor48,
    /// The colour icon of scripts at small sizes: Fluent's colour page in the type's colours with a
    /// console window, written by `native/tools/build_file_type_icons.py`.
    TypeScriptColor20,
    /// The same at medium sizes.
    TypeScriptColor32,
    /// The same at large sizes.
    TypeScriptColor48,
    /// The colour icon of web pages and Internet shortcuts at small sizes: Fluent's colour page in
    /// the type's colours with a globe, written by `native/tools/build_file_type_icons.py`.
    TypeWebColor20,
    /// The same at medium sizes.
    TypeWebColor32,
    /// The same at large sizes.
    TypeWebColor48,
    /// The colour icon of installer packages at small sizes: Fluent's colour page in the type's
    /// colours with a box, written by `native/tools/build_file_type_icons.py`.
    TypePackageColor20,
    /// The same at medium sizes.
    TypePackageColor32,
    /// The same at large sizes.
    TypePackageColor48,
    /// The colour icon of e-books at small sizes: Fluent's colour page in the type's colours with a
    /// book, written by `native/tools/build_file_type_icons.py`.
    TypeEbookColor20,
    /// The same at medium sizes.
    TypeEbookColor32,
    /// The same at large sizes.
    TypeEbookColor48,
    /// The colour icon of calendars at small sizes: Fluent's colour page in the type's colours with
    /// a calendar, written by `native/tools/build_file_type_icons.py`.
    TypeCalendarColor20,
    /// The same at medium sizes.
    TypeCalendarColor32,
    /// The same at large sizes.
    TypeCalendarColor48,
    /// The colour icon of contacts at small sizes: Fluent's colour page in the type's colours with
    /// a contact card, written by `native/tools/build_file_type_icons.py`.
    TypeContactColor20,
    /// The same at medium sizes.
    TypeContactColor32,
    /// The same at large sizes.
    TypeContactColor48,
    /// The colour icon of e-mail messages and mailboxes at small sizes: Fluent's colour page in the
    /// type's colours with an envelope, written by `native/tools/build_file_type_icons.py`.
    TypeMailColor20,
    /// The same at medium sizes.
    TypeMailColor32,
    /// The same at large sizes.
    TypeMailColor48,
    /// The colour icon of databases at small sizes: Fluent's colour page in the type's colours with
    /// a database, written by `native/tools/build_file_type_icons.py`.
    TypeDatabaseColor20,
    /// The same at medium sizes.
    TypeDatabaseColor32,
    /// The same at large sizes.
    TypeDatabaseColor48,
    /// The colour icon of 3D models at small sizes: Fluent's colour page in the type's colours with
    /// a cube, written by `native/tools/build_file_type_icons.py`.
    Type3dModelColor20,
    /// The same at medium sizes.
    Type3dModelColor32,
    /// The same at large sizes.
    Type3dModelColor48,
    /// `eye_20_regular`: Show hidden files.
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
    /// Map network drive in This PC's "…": an original icon
    /// made for `OpenXplorer` to match Windows 11's command-bar glyph
    /// (`native/icon-sources`).
    MapNetworkDrive24,
    /// `markdown_20_regular`: New Markdown document until New took Windows 11's list (2026-11-06);
    /// still bundled with the approved set, for the owner to keep or remove.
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
            Icon::Bluetooth => "ox-bluetooth-20-symbolic",
            Icon::Braces => "ox-braces-20-symbolic",
            Icon::CheckboxChecked => "ox-checkbox-checked-20-symbolic",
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
            Icon::CodeColor20 => "ox-code-20-color",
            Icon::CodeColor24 => "ox-code-24-color",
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
            Icon::DocumentTextColor20 => "ox-document-text-20-color",
            Icon::DocumentTextColor32 => "ox-document-text-32-color",
            Icon::DocumentTextColor48 => "ox-document-text-48-color",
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
            Icon::TypeWebColor20 => "ox-type-web-20-color",
            Icon::TypeWebColor32 => "ox-type-web-32-color",
            Icon::TypeWebColor48 => "ox-type-web-48-color",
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
            Icon::InvertSelection24 => "ox-invert-selection-24-symbolic",
            Icon::Laptop => "ox-laptop-20-symbolic",
            Icon::LaptopColor20 => "ox-laptop-20-color",
            Icon::GlobeDesktop => "ox-globe-desktop-20-symbolic",
            Icon::Link | Icon::CopyAsPath => "ox-link-20-symbolic",
            Icon::MailColor20 => "ox-mail-20-color",
            Icon::MapNetworkDrive24 => "ox-map-network-drive-24-symbolic",
            Icon::Markdown => "ox-markdown-20-symbolic",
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
pub(crate) const ALL_ICONS: [Icon; 299] = [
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
    Icon::Bluetooth,
    Icon::Braces,
    Icon::CaretDown12Filled,
    Icon::CaretUp12Filled,
    Icon::CheckboxChecked,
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
    Icon::CodeColor20,
    Icon::CodeColor24,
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
    Icon::DocumentTextColor20,
    Icon::DocumentTextColor32,
    Icon::DocumentTextColor48,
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
    Icon::TypeWebColor20,
    Icon::TypeWebColor32,
    Icon::TypeWebColor48,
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
    Icon::InvertSelection24,
    Icon::Laptop,
    Icon::LaptopColor20,
    Icon::GlobeDesktop,
    Icon::Link,
    Icon::MailColor20,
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
                files.insert(name, format!("{context_name}/{file_name}"));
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
        for icon in ALL_ICONS {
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
