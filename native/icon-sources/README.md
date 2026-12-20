<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Icon sources

The original drawings of the app's own icons, the few that no published
icon set has, and the file-type pictures built from Fluent's files (below).
Every other icon is a Fluent file, listed in
`crates/ox-app/resources/icons/SOURCES.md`.

| Drawing | Icon | What it is |
|---|---|---|
| `select-all.svg` | `ox-select-all-24-symbolic.svg` | Select all in the command bar's "…" menu |
| `select-none.svg` | `ox-select-none-24-symbolic.svg` | Select none in the same menu |
| `invert-selection.svg` | `ox-invert-selection-24-symbolic.svg` | Invert selection in the same menu |
| `options.svg` | `ox-options-24-symbolic.svg` | Options in the same menu |
| `add-network-location.svg` | `ox-add-network-location-24-symbolic.svg` | Add a network location in This PC's "…" |
| `map-network-drive.svg` | `ox-map-network-drive-24-symbolic.svg` | Map network drive in the same menu |
| `disconnect-network-drive.svg` | `ox-disconnect-network-drive-24-symbolic.svg` | Disconnect network drive in the same menu |
| `desktop-color.svg` | `ox-desktop-20-color.svg` | Desktop in colour, in the navigation pane and on tabs |
| `downloads-color.svg` | `ox-downloads-20-color.svg` | Downloads in colour, in the same places |
| `music-color.svg` | `ox-music-20-color.svg` | Music in colour, in the same places |
| `network-color.svg` | `ox-network-20-color.svg` | Network in colour, in the same places |
| `file-types/<picture>-<size>-color.svg` | `ox-<picture>-<size>-color.svg` (96 files, `mimetypes/`) | The pictures of file types, built by `native/tools/build_file_type_icons.py` (below) |

The first seven are original icons made for OpenXplorer to match Windows 11 File
Explorer's command-bar glyphs: Microsoft publishes no Fluent design of
them, and Windows' own bitmaps cannot be shipped. They have no third-party
source and are under the project's licence, AGPL-3.0-only.

The four colour drawings are original icons made for OpenXplorer in the
style of Fluent's colour icons, which Windows 11 File Explorer's navigation
pane resembles: Microsoft publishes no colour Fluent design of a desktop,
download, music note or network. They are drawn on Fluent's 20-unit grid
with Fluent's colour-icon gradients, and the app ships each one unchanged
(`crates/ox-app/resources/icons/hicolor/scalable/places/`): after changing
one, copy it there and record its new checksum in `SOURCES.md`.

These drawings are the form to edit. The first three are rounded
rectangles; the other four are traced as filled paths, on a 600 by 600
canvas (Options) and a 340 by 320 one shared by the three network
commands. GTK 4.14 recolours a symbolic icon by its fills only, so
`native/tools/expand_icon_strokes.py` writes each icon from its drawing:
strokes become the areas they paint, which keeps every shape and size, and
a traced drawing keeps its paths as drawn, framed in the icon's 24 units
without cropping (the three network drawings together, at one scale). The
grey (#3b3b3b and #4a4a4a outlines, #424242 fills) then follows the menu's text colour
in both themes, and the blue takes Windows' blue through GTK's icon palette
(`resources/skin/menus.css`): #0078d4 as drawn in the light theme, and
Windows' lighter dark-theme accent, #60cdff, in the dark one. After
changing a drawing, run

    python3 native/tools/expand_icon_strokes.py

and record the new checksums in `SOURCES.md`. Its test checks that the
bundled icons are its output.

## File types

The pictures in `file-types/` give each common file type a picture of its
own, as Windows 11 File Explorer shows one (owner, 2026-12-20). Documents,
text, pictures, videos, audio and code keep their Fluent colour icons; these
are the other types. Each picture has three designs, for 20, 32 and 48
pixels (`src/icons/file_type.rs` draws the one nearest the size shown), and
the app ships each one unchanged in
`crates/ox-app/resources/icons/hicolor/scalable/mimetypes/` with `ox-` in
front of its name.

Every picture is named `type-<kind>[-<format>]-<size>-color.svg` (shipped as
`ox-type-…`): `<kind>` is the key Settings > File icons saves for the type
(`pdf`, `word-processing`, `spreadsheet`, `archive`, `disc-image`, `3d-model`
…), and `<format>` the format named on the page (`xls`, `7z`, `iso` …). A
family's picture without a label, which Settings > File icons offers for the
whole kind, has no `<format>`. The `Icon` names in `src/icons/icon.rs`
follow the file names (`TypeArchive7zColor48` is
`ox-type-archive-7z-48-color`). The names are the app's own: nothing outside
the app's resource bundle refers to them, and settings save the kind keys,
never a file name.

They are not drawn by hand: `native/tools/build_file_type_icons.py` builds
them, following Fluent's own `document_text_*_color` icons (owner's choice,
2026-12-20, of Fluent's layout over the project's earlier page and band):

- **Page:** Fluent's colour document, `document_20_color`,
  `document_32_color` and `document_48_color`, each size its own design,
  with only its colours changed: the page's gradient runs from the type's
  light colour to its dark one, the shading at its top left takes a deeper
  shade, and the fold two light tints of the light colour.
- **Symbol:** a Fluent `_filled` glyph, in white fading to a tint of the
  page at its bottom right and 90 % opaque, as Fluent's text lines are. It
  is the glyph's design for the size it is drawn at where Fluent has one,
  else the nearest larger design scaled down. It fills a 24-pixel box on the
  48-pixel page (16 with a label), 16 on the 32-pixel page (12 with a label)
  and 11 on the 20-pixel page, below the fold.
- **Label:** a picture that names one format carries the name in capitals,
  centred under the symbol, at 32 and 48 pixels: Selawik Semibold, kerned by
  HarfBuzz from the font's own tables with 4 % of the em added between
  letters, its capitals 5 pixels tall on a whole-pixel baseline at 32 pixels
  (baseline 28) and 6 at 48 (baseline 40), and at most 19 and 28 pixels
  wide. The letters are written as outlines, so no font is needed to show
  them. At 20 pixels three capitals no longer fit the 12-pixel page
  legibly, so the small design shows the symbol and the colour alone. A
  format of a family drawn in one colour with one symbol (PDF, word
  processing, spreadsheets, presentations, archives, disc images) would
  then look exactly like its family's picture, so it has no file of a size
  its name is not drawn at: the app shows the family's there. Each design
  format has a colour and glyph of its own and keeps its own 20-pixel
  design.
- **Format names off:** Settings > Appearance > Icons > "Show format names
  on file icons" (`formatNamesOnIcons`) is on by default and off in Pure
  Windows mode. Off, every type shows its unlabelled picture at every size:
  a format of a one-colour family its family's, a PDF `type-pdf`, the red
  page without "PDF", whose labelled picture is `type-pdf-pdf`, and a design
  format its own colour and symbol without the name,
  `type-design-<format>-plain` at 32 and 48 pixels and its own 20-pixel
  design, as the setting hides names, not colours.

| Picture | Types | Symbol (Fluent `_filled` glyph) | Label | Page (light → dark) |
|---|---|---|---|---|
| `type-pdf` | PDFs with format names off; the PDF picture at 20 px | `text_description` | — | #ff8a80 → #d13438 |
| `type-pdf-pdf` | PDF | `text_description` | "PDF", 32 and 48 px only | #ff8a80 → #d13438 |
| `type-word-processing` | Other word-processing documents (.pages, .abw, .wpd); the family picture | `text_paragraph` | — | #6cb4ff → #1f5fc8 |
| `type-word-processing-doc` | Word documents | `text_paragraph` | "DOC", 32 and 48 px only | #6cb4ff → #1f5fc8 |
| `type-word-processing-odt` | OpenDocument text | `text_paragraph` | "ODT", 32 and 48 px only | #6cb4ff → #1f5fc8 |
| `type-word-processing-rtf` | Rich Text Format | `text_paragraph` | "RTF", 32 and 48 px only | #6cb4ff → #1f5fc8 |
| `type-spreadsheet` | Other spreadsheets (.numbers, .tsv); the family picture | `table` | — | #5cd593 → #107c41 |
| `type-spreadsheet-xls` | Excel spreadsheets | `table` | "XLS", 32 and 48 px only | #5cd593 → #107c41 |
| `type-spreadsheet-ods` | OpenDocument spreadsheets | `table` | "ODS", 32 and 48 px only | #5cd593 → #107c41 |
| `type-spreadsheet-csv` | Comma-separated values | `table` | "CSV", 32 and 48 px only | #5cd593 → #107c41 |
| `type-presentation` | Other presentations (Keynote); the family picture | `data_histogram` | — | #ffa56b → #d24a1c |
| `type-presentation-ppt` | PowerPoint presentations | `data_histogram` | "PPT", 32 and 48 px only | #ffa56b → #d24a1c |
| `type-presentation-odp` | OpenDocument presentations | `data_histogram` | "ODP", 32 and 48 px only | #ffa56b → #d24a1c |
| `type-design` | Design files: the family picture in Settings | `draw_shape` | — | #ffb08a → #e0679a → #7b3fa0 |
| `type-design-psd` | Photoshop documents | `image` | "PSD" | #4aa8ff → #0b3a73 |
| `type-design-psd-plain` | Photoshop documents, with format names off | `image` | —, 32 and 48 px only | #4aa8ff → #0b3a73 |
| `type-design-ai` | Illustrator drawings | `pen` | "AI" | #ffae3d → #a84300 |
| `type-design-ai-plain` | Illustrator drawings, with format names off | `pen` | —, 32 and 48 px only | #ffae3d → #a84300 |
| `type-design-eps` | Encapsulated PostScript | `shapes` | "EPS" | #a3a9b1 → #4a4f57 |
| `type-design-eps-plain` | Encapsulated PostScript, with format names off | `shapes` | —, 32 and 48 px only | #a3a9b1 → #4a4f57 |
| `type-design-indd` | InDesign layouts | `text_column_two` | "INDD" | #ff6f9b → #a3134f |
| `type-design-indd-plain` | InDesign layouts, with format names off | `text_column_two` | —, 32 and 48 px only | #ff6f9b → #a3134f |
| `type-design-xcf` | GIMP images | `paint_brush` | "XCF" | #c9b07c → #6e5a37 |
| `type-design-xcf-plain` | GIMP images, with format names off | `paint_brush` | —, 32 and 48 px only | #c9b07c → #6e5a37 |
| `type-design-kra` | Krita images | `color` | "KRA" | #3d8ef5 → #8c4ff0 → #e5408f |
| `type-design-kra-plain` | Krita images, with format names off | `color` | —, 32 and 48 px only | #3d8ef5 → #8c4ff0 → #e5408f |
| `type-design-ora` | OpenRaster images | `layer` | "ORA" | #8fb6cc → #3e6079 |
| `type-design-ora-plain` | OpenRaster images, with format names off | `layer` | —, 32 and 48 px only | #8fb6cc → #3e6079 |
| `type-archive` | Other archives (.Z, .taz); the archive picture in Settings | a zipper drawn here (Fluent has none) | — | #f7cf6b → #c98a10 |
| `type-archive-7z` | 7z archives | a zipper drawn here (Fluent has none) | "7Z", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-rar` | RAR archives | a zipper drawn here (Fluent has none) | "RAR", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-tar` | TAR archives | a zipper drawn here (Fluent has none) | "TAR", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-gz` | gzip files, .tar.gz too | a zipper drawn here (Fluent has none) | "GZ", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-tgz` | .tgz archives | a zipper drawn here (Fluent has none) | "TGZ", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-bz2` | bzip2 files, .tar.bz2 too | a zipper drawn here (Fluent has none) | "BZ2", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-tbz2` | .tbz2 archives | a zipper drawn here (Fluent has none) | "TBZ2", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-xz` | xz files, .tar.xz too | a zipper drawn here (Fluent has none) | "XZ", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-txz` | .txz archives | a zipper drawn here (Fluent has none) | "TXZ", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-zst` | Zstandard files, .tar.zst too | a zipper drawn here (Fluent has none) | "ZST", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-tzst` | .tzst archives | a zipper drawn here (Fluent has none) | "TZST", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-lz` | lzip files | a zipper drawn here (Fluent has none) | "LZ", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-lz4` | LZ4 files | a zipper drawn here (Fluent has none) | "LZ4", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-cab` | Cabinet files | a zipper drawn here (Fluent has none) | "CAB", 32 and 48 px only | #f7cf6b → #c98a10 |
| `type-archive-lzma` | LZMA files, .tar.lzma too | a zipper drawn here (Fluent has none) | "LZMA", 48 px only | #f7cf6b → #c98a10 |
| `type-disc-image` | Other disc and disk images (.qcow2); the disc-image picture in Settings | `cd` | — | #a9b6c8 → #4f5d73 |
| `type-disc-image-iso` | ISO disc images | `cd` | "ISO", 32 and 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-img` | Raw disk images | `cd` | "IMG", 32 and 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-vhd` | Virtual hard disks (VHD) | `cd` | "VHD", 32 and 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-vdi` | VirtualBox disk images | `cd` | "VDI", 32 and 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-dmg` | Apple disk images | `cd` | "DMG", 32 and 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-vhdx` | Hyper-V virtual hard disks (VHDX) | `cd` | "VHDX", 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-vmdk` | VMware virtual disks | `cd` | "VMDK", 48 px only | #a9b6c8 → #4f5d73 |
| `type-disc-image-qcow` | QEMU disk images (.qcow) | `cd` | "QCOW", 48 px only | #a9b6c8 → #4f5d73 |
| `type-font` | Fonts | `text_font` | — | #c29bff → #6b3fd1 |
| `type-config` | Settings and system files | `settings` | — | #b0bac4 → #5d6875 |
| `type-certificate` | Certificates, keys and signatures | `certificate` | — | #ffc94d → #c27100 |
| `type-shortcut` | Shortcuts | `link` | — | #5fdbe3 → #0e8a9c |
| `type-program` | Programs | `app_generic` | — | #8fa2ff → #3a4bc8 |
| `type-script` | Scripts | `window_console` | — | #7d90a5 → #36414e |
| `type-web` | Web pages and Internet shortcuts | `globe` | — | #4cc2ff → #0f6cbd |
| `type-package` | Installer packages | `box` | — | #e8b77e → #9a612a |
| `type-ebook` | E-books | `book` | — | #5cd1b0 → #0f7d64 |
| `type-calendar` | Calendars | `calendar_ltr` | — | #ff8a9b → #c4314b |
| `type-contact` | Contacts | `contact_card` | — | #b59cff → #5b4bd1 |
| `type-mail` | E-mail | `mail` | — | #62b6ff → #1a62d6 |
| `type-database` | Databases | `database` | — | #4fd6d0 → #0b7a80 |
| `type-3d-model` | 3D models | `cube` | — | #e29af7 → #9a2bc0 |

A family keeps one colour and one symbol, blue for word processing, green
for spreadsheets, orange for presentations, amber with a zipper for archives
and steel grey with a disc for disc images, and the name tells its formats
apart (owner, 2026-12-20). Archives and disc images are named by their last
extension, the one Windows' Type column goes by, so `Sources.tar.gz` says
"GZ" and `Sources.tgz` "TGZ". A name is never squeezed: one wider than
the 32-pixel page allows but not the 48-pixel one (LZMA, VHDX, VMDK, QCOW)
is drawn at 48 pixels only, those files showing the family's unlabelled
picture at 32 and 20, and QCOW2, too wide for both, shows it at every size
(owner, 2026-12-20). A word-processing document, spreadsheet or
presentation in a format without a name of its own on the page (`.pages`,
`.abw`, `.wpd`, `.numbers`, `.tsv`, Keynote) shows its family's unlabelled
picture too, so no file carries another format's name; the family pictures
are also the ones Settings > File icons offers for the families, the
design files' (`type-design`, a drawn shape) included. ZIP archives keep
the folder with a zipper, as in Windows. Each design format takes the colour family of the
programs that make it, and a glyph of its own, so the formats are told
apart at a glance (owner, 2026-12-20): the colours are the only thing
borrowed, always as Fluent's page with a white glyph and white capitals,
never a vendor's rounded-square tile, its two-letter mixed-case mark ("Ps",
"Ai", "Id"), its mascot or its logo. No picture uses or imitates a
company's logo or trade dress: no lone W, X or P on an office suite's
colour, no Acrobat swirl, no Windows flag. EPS and ORA belong to no one
program and take neutral colours.

### Inputs and building

The Fluent inputs are in `file-types/fluent/`, copied unedited from npm
`@fluentui/svg-icons` 1.1.348 (tarball
`https://registry.npmjs.org/@fluentui/svg-icons/-/svg-icons-1.1.348.tgz`,
SHA-256 `480f00b88a01e901091be5fe3dfa2aeece46d3ad31da68414327a7e6161b0183`),
MIT, with their SHA-256 in `file-types/fluent/SHA256SUMS`; the build checks
them and fails on an input it does not use. To use another glyph, copy its
`_filled` files from the package's `icons/` folder there and add them to
`SHA256SUMS`.

The font is `file-types/fonts/selawksb.ttf`, Selawik Semibold copied
unedited from Microsoft's Selawik 1.01 release
(`https://github.com/microsoft/Selawik/releases/download/1.01/Selawik_Release.zip`,
SHA-256 `3f62c51e05e3b5a1e6241cf92a371f0be2ea1183aa87b30718bbd40832a8d423`;
the font's SHA-256, which the build checks, is
`0a9e9d0549a10f24bef9b3a29e06fe6e0b5c21e7a784c503b048a307841a7783`), so the
pictures can be rebuilt offline (owner, 2026-12-20). It is a build input
only: the app neither ships nor loads it, and no package installs it. Keep
it unmodified: the OFL reserves the name Selawik, so a changed or subset
font would need another name. Selawik is Microsoft's open font metric-compatible
with Segoe UI, under the SIL Open Font License 1.1
(`licenses/Selawik-OFL-1.1.txt`, Reserved Font Name Selawik); the OFL does
not apply to artwork made with a font (OFL FAQ 1.1, 1.1.1 and 1.13), so the pictures are not under it.

The build needs Python with `fontTools` and `uharfbuzz` and no network.
The shipped pictures were written with fontTools 4.69.1 and uharfbuzz
0.57.0 (`TESTED_WITH` in the script); other versions may place a point
differently, so the build warns when it runs with others:

    python3 native/tools/build_file_type_icons.py

(`--font <path>` names another copy of the same file.)

It writes every picture here and, byte for byte, to the app's `mimetypes/`,
removes the pictures it no longer writes, and rewrites their rows in
`SOURCES.md`. With `--check` it writes nothing and fails if a picture or
its row in `SOURCES.md` differs from what it would write, or a picture is
left over; with
`--out <folder>` it writes only to that folder, for trying a change. The
colours, glyphs, labels and layout are the tables `PICTURES`, `LAYOUTS`,
`ZIPPERS` and `LABELLED_ZIPPERS` at the top of the script; edit those, not
the SVG files. A new picture also needs its `Icon` variants, its line in
`icons.gresource.xml` and its type in `src/icons/file_type.rs`.

The pictures are under the project's licence, AGPL-3.0-only, with
Microsoft's MIT notice for the Fluent parts
(`licenses/Fluent-UI-System-Icons-MIT.txt`).
