#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Write the file-type colour icons from Fluent's page, a Fluent symbol and a label.

Each picture is Fluent's colour document (`document_{20,32,48}_color`, each
size its own design) in the type's colours, with a white symbol on it in the
style of Fluent's `document_text_*_color` lines: a Fluent `_filled` glyph
where Microsoft publishes one, or one of the few drawn here (the zipper). A
picture that names one format, such as PDF or ODS, also carries the format's
name in capitals at 32 and 48 pixels, written as the outlines of a real
typeface (Selawik Semibold, SIL OFL 1.1) so that no font is needed to show
it. At 20 pixels three letters no longer fit the page legibly, so the small
design shows the symbol and the colour alone.

Inputs, none fetched while building:
- the Fluent files in native/icon-sources/file-types/fluent/, copied
  unedited from npm @fluentui/svg-icons (FLUENT_VERSION); their SHA-256
  values are in FLUENT_FILES and are checked;
- the font, native/icon-sources/file-types/fonts/selawksb.ttf (Selawik
  Semibold 1.01, copied unedited from Microsoft's release), whose SHA-256
  must be FONT_SHA256; --font names another copy of the same file.

Run with Python and the fontTools and uharfbuzz packages:

    python3 native/tools/build_file_type_icons.py

Every picture is named type-<kind>[-<format>], <kind> being the key
Settings > File icons saves for the type (pdf, spreadsheet, archive,
disc-image...) and <format> the format named on the page (xls, 7z, iso...);
a family's unlabelled picture has no <format> (so PDF's labelled one is
type-pdf-pdf), and a design format's drawing without its name, for format
names off, is type-design-<format>-plain at 32 and 48 pixels (its 20-pixel
design has no name anyway). A format drawn in its family's colour and symbol has files only
at the sizes its name is drawn at (32 and 48, or 48 alone for a name too wide
for the 32-pixel page); elsewhere it would look exactly like the family's
picture, and the app shows the family's, as it does for every type with
Settings' "Show format names on file icons" off. The generator writes each
picture to native/icon-sources/file-types/<name>-<size>-color.svg and, byte
for byte, to the app's mimetypes/ox-<name>-<size>-color.svg, removes the
pictures it no longer writes (renamed or dropped ones), and rewrites
SOURCES.md's rows of them. --check writes nothing and fails when a file
differs from what it would write or is left over.
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass, field, replace
import hashlib
from io import BytesIO
from pathlib import Path
import re
import sys

NATIVE = Path(__file__).resolve().parents[1]
DRAWINGS = NATIVE / 'icon-sources' / 'file-types'
FLUENT = DRAWINGS / 'fluent'
FONT = DRAWINGS / 'fonts' / 'selawksb.ttf'
ICONS = NATIVE / 'crates' / 'ox-app' / 'resources' / 'icons'
OUTPUT = ICONS / 'hicolor' / 'scalable' / 'mimetypes'
SOURCES_MD = ICONS / 'SOURCES.md'

FLUENT_VERSION = '1.1.348'
FONT_NAME = 'Selawik Semibold 1.01'
FONT_SHA256 = '0a9e9d0549a10f24bef9b3a29e06fe6e0b5c21e7a784c503b048a307841a7783'

SIZES = (20, 32, 48)

# The versions of the libraries that wrote the shipped pictures; others may
# place a point differently, so the build warns when it runs with others.
TESTED_WITH = {'fontTools': '4.69.1', 'uharfbuzz': '0.57.0'}

# The Fluent inputs and their SHA-256, as in the npm package, read from
# fluent/SHA256SUMS by load_fluent().
FLUENT_FILES: dict[str, str] = {}


# --- colours --------------------------------------------------------------

def _rgb(colour: str) -> tuple[int, int, int]:
    return tuple(int(colour[i:i + 2], 16) for i in (1, 3, 5))


def _hex(rgb) -> str:
    return '#' + ''.join(f'{max(0, min(255, round(c))):02x}' for c in rgb)


def mix(a: str, b: str, t: float) -> str:
    """The colour t of the way from a to b."""
    return _hex(x + (y - x) * t for x, y in zip(_rgb(a), _rgb(b)))


@dataclass(frozen=True)
class Palette:
    """A page's colours: Fluent's document gradient runs from `top` to
    `bottom` (extra stops in `middle`), shaded towards `shade` at its top
    left, its fold in two tints of `top`, and the symbol and label in white
    fading to `tint` at the bottom right."""
    top: str
    bottom: str
    shade: str
    middle: tuple = ()
    tint_amount: float = 0.33

    @property
    def fold(self) -> tuple[str, str]:
        return mix(self.top, '#ffffff', 0.45), mix(self.top, '#ffffff', 0.6)

    @property
    def tint(self) -> str:
        return mix(self.top, '#ffffff', self.tint_amount)


# --- the pictures ---------------------------------------------------------

@dataclass(frozen=True)
class Picture:
    name: str            # file name stem, as Icon in src/icons/icon.rs names it
    what: str            # the types it shows, for the README table
    symbol: str          # Fluent `_filled` glyph name, or 'own:<drawing>'
    palette: Palette
    label: str | None = None
    # The family picture this one shares its colour and symbol with: where no
    # label is drawn (20 pixels, see label_sizes) the format would look exactly
    # like it, and the app shows the family's.
    family: str | None = None
    # The sizes the label is drawn at. A name too wide for the 32-pixel page
    # but not for the 48-pixel one (VHDX, VMDK, LZMA, QCOW) is drawn at 48
    # only; at the smaller sizes the format shows its family's picture.
    label_sizes: tuple[int, ...] = (32, 48)
    # The labelled picture this one draws without its label at 32 and 48
    # pixels, for Settings' "Show format names on file icons" off: a design
    # format keeps its own colour and symbol then, and its 20-pixel design,
    # which has no label anyway, serves that size.
    plain_of: str | None = None


RED = Palette('#ff8a80', '#d13438', '#8e1b1f')
WORD = Palette('#6cb4ff', '#1f5fc8', '#123a87')
SHEET = Palette('#5cd593', '#107c41', '#0b4f2a')
SLIDE = Palette('#ffa56b', '#d24a1c', '#8a2a0b')

ARCHIVE = Palette('#f7cf6b', '#c98a10', '#80520a')
DISC = Palette('#a9b6c8', '#4f5d73', '#283244')

# Every picture is named ox-type-<kind>[-<format>], <kind> being the key
# Settings > File icons saves for the type (src/icons/file_icons.rs).
PICTURES = [
    Picture('type-pdf', 'PDFs with format names off; the PDF picture at 20 px', 'text_description', RED),
    Picture('type-pdf-pdf', 'PDF', 'text_description', RED, 'PDF', family='type-pdf'),
    Picture('type-word-processing', 'Other word-processing documents (.pages, .abw, .wpd); the family picture',
            'text_paragraph', WORD),
    Picture('type-word-processing-doc', 'Word documents',
            'text_paragraph', WORD, 'DOC', family='type-word-processing'),
    Picture('type-word-processing-odt', 'OpenDocument text',
            'text_paragraph', WORD, 'ODT', family='type-word-processing'),
    Picture('type-word-processing-rtf', 'Rich Text Format',
            'text_paragraph', WORD, 'RTF', family='type-word-processing'),
    Picture('type-spreadsheet', 'Other spreadsheets (.numbers, .tsv); the family picture', 'table', SHEET),
    Picture('type-spreadsheet-xls', 'Excel spreadsheets', 'table', SHEET, 'XLS', family='type-spreadsheet'),
    Picture('type-spreadsheet-ods', 'OpenDocument spreadsheets',
            'table', SHEET, 'ODS', family='type-spreadsheet'),
    Picture('type-spreadsheet-csv', 'Comma-separated values',
            'table', SHEET, 'CSV', family='type-spreadsheet'),
    Picture('type-presentation', 'Other presentations (Keynote); the family picture',
            'data_histogram', SLIDE),
    Picture('type-presentation-ppt', 'PowerPoint presentations',
            'data_histogram', SLIDE, 'PPT', family='type-presentation'),
    Picture('type-presentation-odp', 'OpenDocument presentations',
            'data_histogram', SLIDE, 'ODP', family='type-presentation'),
    Picture('type-design', 'Design files: the family picture in Settings', 'draw_shape',
            Palette('#ffb08a', '#7b3fa0', '#3d1557', middle=((0.5, '#e0679a'),))),
    Picture('type-design-psd', 'Photoshop documents',
            'image', Palette('#4aa8ff', '#0b3a73', '#001e36'), 'PSD'),
    Picture('type-design-ai', 'Illustrator drawings', 'pen', Palette('#ffae3d', '#a84300', '#4d1200'), 'AI'),
    Picture('type-design-eps', 'Encapsulated PostScript',
            'shapes', Palette('#a3a9b1', '#4a4f57', '#24272b'), 'EPS'),
    Picture('type-design-indd', 'InDesign layouts', 'text_column_two',
            Palette('#ff6f9b', '#a3134f', '#49021f'), 'INDD'),
    Picture('type-design-xcf', 'GIMP images', 'paint_brush', Palette('#c9b07c', '#6e5a37', '#3d311d'), 'XCF'),
    Picture('type-design-kra', 'Krita images', 'color',
            Palette('#3d8ef5', '#e5408f', '#3b1a78', middle=((0.55, '#8c4ff0'),)), 'KRA'),
    Picture('type-design-ora', 'OpenRaster images', 'layer', Palette('#8fb6cc', '#3e6079', '#1f3445'), 'ORA'),
    Picture('type-archive', 'Other archives (.Z, .taz); the archive picture in Settings', 'own:zipper', ARCHIVE),
    Picture('type-archive-7z', '7z archives', 'own:zipper', ARCHIVE, '7Z', family='type-archive'),
    Picture('type-archive-rar', 'RAR archives', 'own:zipper', ARCHIVE, 'RAR', family='type-archive'),
    Picture('type-archive-tar', 'TAR archives', 'own:zipper', ARCHIVE, 'TAR', family='type-archive'),
    Picture('type-archive-gz', 'gzip files, .tar.gz too', 'own:zipper', ARCHIVE, 'GZ', family='type-archive'),
    Picture('type-archive-tgz', '.tgz archives', 'own:zipper', ARCHIVE, 'TGZ', family='type-archive'),
    Picture('type-archive-bz2', 'bzip2 files, .tar.bz2 too',
            'own:zipper', ARCHIVE, 'BZ2', family='type-archive'),
    Picture('type-archive-tbz2', '.tbz2 archives', 'own:zipper', ARCHIVE, 'TBZ2', family='type-archive'),
    Picture('type-archive-xz', 'xz files, .tar.xz too', 'own:zipper', ARCHIVE, 'XZ', family='type-archive'),
    Picture('type-archive-txz', '.txz archives', 'own:zipper', ARCHIVE, 'TXZ', family='type-archive'),
    Picture('type-archive-zst', 'Zstandard files, .tar.zst too',
            'own:zipper', ARCHIVE, 'ZST', family='type-archive'),
    Picture('type-archive-tzst', '.tzst archives', 'own:zipper', ARCHIVE, 'TZST', family='type-archive'),
    Picture('type-archive-lz', 'lzip files', 'own:zipper', ARCHIVE, 'LZ', family='type-archive'),
    Picture('type-archive-lz4', 'LZ4 files', 'own:zipper', ARCHIVE, 'LZ4', family='type-archive'),
    Picture('type-archive-cab', 'Cabinet files', 'own:zipper', ARCHIVE, 'CAB', family='type-archive'),
    Picture('type-archive-lzma', 'LZMA files, .tar.lzma too', 'own:zipper', ARCHIVE, 'LZMA',
            family='type-archive', label_sizes=(48,)),
    Picture('type-disc-image',
            'Other disc and disk images (.qcow2); the disc-image picture in Settings',
            'cd', DISC),
    Picture('type-disc-image-iso', 'ISO disc images', 'cd', DISC, 'ISO', family='type-disc-image'),
    Picture('type-disc-image-img', 'Raw disk images', 'cd', DISC, 'IMG', family='type-disc-image'),
    Picture('type-disc-image-vhd', 'Virtual hard disks (VHD)', 'cd', DISC, 'VHD', family='type-disc-image'),
    Picture('type-disc-image-vdi', 'VirtualBox disk images', 'cd', DISC, 'VDI', family='type-disc-image'),
    Picture('type-disc-image-dmg', 'Apple disk images', 'cd', DISC, 'DMG', family='type-disc-image'),
    Picture('type-disc-image-vhdx', 'Hyper-V virtual hard disks (VHDX)', 'cd', DISC, 'VHDX',
            family='type-disc-image', label_sizes=(48,)),
    Picture('type-disc-image-vmdk', 'VMware virtual disks', 'cd', DISC, 'VMDK',
            family='type-disc-image', label_sizes=(48,)),
    Picture('type-disc-image-qcow', 'QEMU disk images (.qcow)', 'cd', DISC, 'QCOW',
            family='type-disc-image', label_sizes=(48,)),
    Picture('type-font', 'Fonts', 'text_font', Palette('#c29bff', '#6b3fd1', '#3a1d8a')),
    Picture('type-config', 'Settings and system files', 'settings', Palette('#b0bac4', '#5d6875', '#2f3740')),
    Picture('type-certificate', 'Certificates, keys and signatures', 'certificate',
            Palette('#ffc94d', '#c27100', '#7a3d00')),
    Picture('type-shortcut', 'Shortcuts', 'link', Palette('#5fdbe3', '#0e8a9c', '#0a4f5c')),
    Picture('type-program', 'Programs', 'app_generic', Palette('#8fa2ff', '#3a4bc8', '#1f2680')),
    Picture('type-script', 'Scripts', 'window_console', Palette('#7d90a5', '#36414e', '#151b22')),
    Picture('type-web', 'Web pages and Internet shortcuts',
            'globe', Palette('#4cc2ff', '#0f6cbd', '#0a3d7a')),
    Picture('type-package', 'Installer packages', 'box', Palette('#e8b77e', '#9a612a', '#5a3410')),
    Picture('type-ebook', 'E-books', 'book', Palette('#5cd1b0', '#0f7d64', '#064a3b')),
    Picture('type-calendar', 'Calendars', 'calendar_ltr', Palette('#ff8a9b', '#c4314b', '#7a1028')),
    Picture('type-contact', 'Contacts', 'contact_card', Palette('#b59cff', '#5b4bd1', '#2e2387')),
    Picture('type-mail', 'E-mail', 'mail', Palette('#62b6ff', '#1a62d6', '#0d3584')),
    Picture('type-database', 'Databases', 'database', Palette('#4fd6d0', '#0b7a80', '#05484d')),
    Picture('type-3d-model', '3D models', 'cube', Palette('#e29af7', '#9a2bc0', '#55146d')),
]


def with_plain_designs(pictures: list[Picture]) -> list[Picture]:
    """`pictures` with each design format followed by its drawing without
    the format's name, type-design-<format>-plain: with format names off a
    design file keeps its colour and symbol, as the setting hides names,
    not colours (owner's review, 2026-12-20)."""
    result = []
    for pic in pictures:
        result.append(pic)
        if pic.name.startswith('type-design-') and pic.label is not None:
            result.append(replace(pic, name=f'{pic.name}-plain', what=f'{pic.what}, with format names off',
                                  label=None, plain_of=pic.name))
    return result


PICTURES = with_plain_designs(PICTURES)


# --- layout ---------------------------------------------------------------

@dataclass(frozen=True)
class Layout:
    """Where the symbol and the label go on one size's page.

    `symbol` is the box a Fluent glyph's whole canvas is scaled into, as
    (left, top, size); `labelled_symbol` the smaller box used with a label.
    The label's capitals stand `cap` pixels tall on `baseline`, centred on
    `centre`, with `tracking` em added between letters."""
    symbol: tuple[float, float, float]
    labelled_symbol: tuple[float, float, float] | None = None
    cap: float = 0
    baseline: float = 0
    centre: float = 0
    tracking: float = 0.04
    max_width: float = 0
    gradient: tuple[float, float, float, float] = (0, 0, 0, 0)


LAYOUTS = {
    20: Layout(symbol=(4.5, 7, 11), gradient=(14, 17, 9.4, 6.51)),
    32: Layout(symbol=(8, 13, 16), labelled_symbol=(10, 11.25, 12), cap=5, baseline=28,
               centre=16, max_width=19, gradient=(22, 29, 11.11, 10.35)),
    48: Layout(symbol=(12, 18, 24), labelled_symbol=(16, 17, 16), cap=6, baseline=40,
               centre=24, max_width=28, gradient=(33, 43.3, 17.47, 15.8)),
}


# --- inputs ---------------------------------------------------------------

class InputError(Exception):
    pass


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_fluent() -> dict[str, str]:
    """The vendored Fluent files' recorded SHA-256 values, checked."""
    sums = {}
    for line in (FLUENT / 'SHA256SUMS').read_text(encoding='utf-8').splitlines():
        if line.strip():
            digest, name = line.split(maxsplit=1)
            sums[name.strip()] = digest
    for name, digest in sums.items():
        actual = sha256(FLUENT / name)
        if actual != digest:
            raise InputError(f'{name}: SHA-256 {actual}, recorded {digest}')
    return sums


USED_INPUTS: set[str] = set()


def fluent_text(name: str) -> str:
    USED_INPUTS.add(name)
    if name not in FLUENT_FILES:
        raise InputError(f'{name} is not a recorded Fluent input')
    return (FLUENT / name).read_text(encoding='utf-8')


def glyph_sizes(glyph: str) -> list[int]:
    pattern = re.compile(rf'^{re.escape(glyph)}_(\d+)_filled\.svg$')
    return sorted(int(m.group(1)) for name in FLUENT_FILES if (m := pattern.match(name)))


# --- geometry -------------------------------------------------------------

def num(v: float) -> str:
    v = round(v, 2)
    if v == int(v):
        return str(int(v))
    text = f'{v:.2f}'.rstrip('0')
    return text.replace('0.', '.', 1) if text.startswith('0.') else text.replace('-0.', '-.', 1)


def transformed_path(d_list: list[str], scale: float, dx: float, dy: float) -> str:
    """The paths, scaled and moved, as one path's data with absolute numbers."""
    from fontTools.pens.svgPathPen import SVGPathPen
    from fontTools.pens.transformPen import TransformPen
    from fontTools.svgLib.path import parse_path

    out = SVGPathPen(None, ntos=num)
    pen = TransformPen(out, (scale, 0, 0, scale, dx, dy))
    for d in d_list:
        parse_path(d, pen)
    return out.getCommands()


def glyph_paths(svg: str) -> list[str]:
    if '<g' in svg or 'transform' in svg or 'fill-rule' in svg:
        raise InputError('a Fluent glyph with groups, transforms or fill rules')
    return re.findall(r'<path d="([^"]+)"', svg)


def symbol_path(glyph: str, box: tuple[float, float, float], page_size: int,
                labelled: bool = False) -> str:
    left, top, size = box
    if glyph.startswith('own:'):
        return OWN_DRAWINGS[glyph[4:]](page_size, labelled)
    sizes = glyph_sizes(glyph)
    if not sizes:
        raise InputError(f'no Fluent {glyph}_*_filled input')
    # The design drawn for this size if there is one, else the nearest
    # larger one (scaled down), else the largest.
    exact = [s for s in sizes if s == size]
    larger = [s for s in sizes if s > size]
    source = exact[0] if exact else (larger[0] if larger else sizes[-1])
    svg = fluent_text(f'{glyph}_{source}_filled.svg')
    return transformed_path(glyph_paths(svg), size / source, left, top)


# The zipper of each size, in page coordinates: its centre line, the rows
# of teeth from the page's top edge (top, count, pitch, tooth width), and
# the pull (top, width, height, corner radius, hole width, hole height).
# Above a label the zipper is shorter, so its pull ends clear of the name.
ZIPPERS = {
    20: dict(centre=7, top=2, rows=8, pitch=1, tooth=2, pull=(10.5, 4, 5.5, 1.25, 1.5, 2)),
    32: dict(centre=11.5, top=2, rows=10, pitch=1.5, tooth=2.5, pull=(17.5, 6, 8, 1.75, 2, 3)),
    48: dict(centre=17, top=4, rows=12, pitch=2, tooth=3.5, pull=(29, 9, 11, 2.5, 3, 4.5)),
}
LABELLED_ZIPPERS = {
    32: dict(centre=11.5, top=2, rows=8, pitch=1.5, tooth=2.5, pull=(14.5, 5, 6.5, 1.5, 1.75, 2.5)),
    48: dict(centre=17, top=4, rows=10, pitch=2, tooth=3.5, pull=(24.5, 7.5, 8.5, 2, 2.5, 3.5)),
}


def zipper(size: int, labelled: bool = False) -> str:
    """A zipper down the page from its top edge, with its pull, drawn here:
    Fluent publishes no zipper glyph. Teeth alternate either side of the
    centre line, as on Fluent's `folder_zip`."""
    z = LABELLED_ZIPPERS[size] if labelled else ZIPPERS[size]
    cx, pitch, tooth = z['centre'], z['pitch'], z['tooth']
    parts = []
    for row in range(z['rows']):
        y = z['top'] + row * pitch
        x = cx - tooth if row % 2 == 0 else cx
        r = min(pitch, tooth) / 2 * 0.6
        parts.append(_rounded_rect(x, y, tooth, pitch, r))
    top, w, h, r, hw, hh = z['pull']
    parts.append(_rounded_rect(cx - w / 2, top, w, h, r))
    parts.append(_rounded_rect(cx - hw / 2, top + h - hh - (w - hw) / 2, hw, hh, hw / 2, reverse=True))
    return transformed_path(parts, 1, 0, 0)


def _rounded_rect(x, y, w, h, r, reverse=False) -> str:
    if not reverse:
        return (f'M{x + r} {y}h{w - 2 * r}a{r} {r} 0 0 1 {r} {r}v{h - 2 * r}a{r} {r} 0 0 1 -{r} {r}'
                f'h-{w - 2 * r}a{r} {r} 0 0 1 -{r} -{r}v-{h - 2 * r}a{r} {r} 0 0 1 {r} -{r}z')
    return (f'M{x + r} {y}a{r} {r} 0 0 0 -{r} {r}v{h - 2 * r}a{r} {r} 0 0 0 {r} {r}h{w - 2 * r}'
            f'a{r} {r} 0 0 0 {r} -{r}v-{h - 2 * r}a{r} {r} 0 0 0 -{r} -{r}z')


OWN_DRAWINGS = {'zipper': zipper}


# --- the label --------------------------------------------------------------

@dataclass
class Font:
    path: Path
    face: object = field(default=None)
    glyphs: object = field(default=None)
    order: list = field(default_factory=list)
    upem: int = 0
    cap_height: int = 0

    def load(self) -> 'Font':
        import uharfbuzz as hb
        from fontTools.ttLib import TTFont

        try:
            data = self.path.read_bytes()
        except OSError as error:
            raise InputError(f'{self.path}: {error.strerror}') from None
        if hashlib.sha256(data).hexdigest() != FONT_SHA256:
            raise InputError(f'{self.path}: not {FONT_NAME} (SHA-256 {FONT_SHA256})')
        self.face = hb.Face(data)
        font = TTFont(BytesIO(data))
        self.glyphs = font.getGlyphSet()
        self.order = font.getGlyphOrder()
        self.upem = font['head'].unitsPerEm
        self.cap_height = font['OS/2'].sCapHeight
        return self

    def label(self, text: str, cap: float, baseline: float, centre: float,
              tracking: float, max_width: float) -> str:
        """The text's outlines, kerned by HarfBuzz, `cap` pixels tall."""
        import uharfbuzz as hb
        from fontTools.pens.boundsPen import BoundsPen
        from fontTools.pens.svgPathPen import SVGPathPen
        from fontTools.pens.transformPen import TransformPen

        hb_font = hb.Font(self.face)
        buf = hb.Buffer()
        buf.add_str(text)
        buf.guess_segment_properties()
        hb.shape(hb_font, buf, {'kern': True, 'liga': False})
        track = tracking * self.upem
        placed = []
        x = 0.0
        for i, (info, pos) in enumerate(zip(buf.glyph_infos, buf.glyph_positions)):
            if info.codepoint == 0:
                # A letter the font lacks would be drawn as its empty box.
                raise InputError(f'label {text}: {FONT_NAME} has no glyph for {text[info.cluster]!r}')
            placed.append((self.order[info.codepoint], x + pos.x_offset))
            x += pos.x_advance + (track if i < len(buf.glyph_infos) - 1 else 0)
        # Ink width: from the first glyph's left edge to the last's right edge.
        xmin, xmax = None, None
        for name, gx in placed:
            bp = BoundsPen(self.glyphs)
            self.glyphs[name].draw(bp)
            if bp.bounds:
                xmin = gx + bp.bounds[0] if xmin is None else min(xmin, gx + bp.bounds[0])
                xmax = gx + bp.bounds[2] if xmax is None else max(xmax, gx + bp.bounds[2])
        scale = cap / self.cap_height
        width = (xmax - xmin) * scale
        if width > max_width:
            # A name too long for the page is an error, never squeezed.
            raise InputError(f'label {text} is {width:.1f} px wide, over {max_width}')
        left = centre - width / 2 - xmin * scale
        out = SVGPathPen(self.glyphs, ntos=num)
        for name, gx in placed:
            pen = TransformPen(out, (scale, 0, 0, -scale, left + gx * scale, baseline))
            self.glyphs[name].draw(pen)
        return out.getCommands()


# --- the picture ------------------------------------------------------------

def page(size: int, prefix: str, palette: Palette) -> tuple[str, str]:
    """Fluent's document of this size in the palette's colours: its paths,
    and its gradients for <defs>."""
    svg = fluent_text(f'document_{size}_color.svg')
    svg = svg.replace(f'ic_fluent_document_{size}_color__', prefix)
    fold_a, fold_b = palette.fold
    middle = ''.join(f'<stop offset="{num(o)}" stop-color="{c}"/>' for o, c in palette.middle)
    replacements = [
        ('<stop stop-color="#6ce0ff"/><stop offset="1" stop-color="#4894fe"/>',
         f'<stop stop-color="{palette.top}"/>{middle}<stop offset="1" stop-color="{palette.bottom}"/>'),
        ('<stop stop-color="#9ff0f9"/><stop offset="1" stop-color="#b3e0ff"/>',
         f'<stop stop-color="{fold_a}"/><stop offset="1" stop-color="{fold_b}"/>'),
        ('#4a43cb', palette.shade),
    ]
    for old, new in replacements:
        if old not in svg:
            raise InputError(f'document_{size}_color.svg: no {old}')
        svg = svg.replace(old, new)
    body = svg[svg.index('>') + 1:svg.index('<defs>')]
    defs = svg[svg.index('<defs>') + 6:svg.index('</defs>')]
    return body, defs


def picture(pic: Picture, size: int, font: Font | None) -> str:
    layout = LAYOUTS[size]
    prefix = f"ox_{pic.name.replace('-', '_')}_{size}_color__"
    body, defs = page(size, prefix, pic.palette)
    labelled = pic.label is not None and layout.labelled_symbol is not None
    box = layout.labelled_symbol if labelled else layout.symbol
    content = symbol_path(pic.symbol, box, size, labelled)
    if labelled:
        content += font.label(pic.label, layout.cap, layout.baseline, layout.centre,
                              layout.tracking, layout.max_width)
    x1, y1, x2, y2 = layout.gradient
    gid = prefix + 'z'
    body += f'<path fill="url(#{gid})" fill-opacity=".9" d="{content}"/>'
    defs += (f'<linearGradient id="{gid}" x1="{num(x1)}" x2="{num(x2)}" y1="{num(y1)}" '
             f'y2="{num(y2)}" gradientUnits="userSpaceOnUse"><stop stop-color="{pic.palette.tint}"/>'
             f'<stop offset="1" stop-color="#fff"/></linearGradient>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" fill="none" '
            f'viewBox="0 0 {size} {size}">{body}<defs>{defs}</defs></svg>\n')


# --- writing ----------------------------------------------------------------

def check_families() -> None:
    """Each format sharing a family's 20-pixel design is drawn like it."""
    by_name = {pic.name: pic for pic in PICTURES}
    for pic in PICTURES:
        if pic.family is None:
            continue
        family = by_name.get(pic.family)
        if family is None or family.family is not None or family.label is not None:
            raise InputError(f'{pic.name}: {pic.family} is no unlabelled family picture')
        if pic.label is None or not set(pic.label_sizes) <= {32, 48}:
            raise InputError(f'{pic.name}: a format needs a label at 32 or 48 pixels')
        if (family.symbol, family.palette) != (pic.symbol, pic.palette):
            raise InputError(f'{pic.name}: drawn unlike its family {pic.family}')
    for pic in PICTURES:
        if pic.plain_of is None:
            continue
        named = by_name.get(pic.plain_of)
        if named is None or named.label is None or named.family is not None or pic.label is not None:
            raise InputError(f'{pic.name}: {pic.plain_of} is no labelled picture of its own')
        if (named.symbol, named.palette) != (pic.symbol, pic.palette):
            raise InputError(f'{pic.name}: drawn unlike {pic.plain_of}')


def picture_sizes(pic: Picture) -> tuple[int, ...]:
    """The sizes a picture has a file of: all three for one without a
    family; for a format, the sizes its label is drawn at; for a drawing
    without the label, 32 and 48, as the labelled picture's 20-pixel design
    has none."""
    if pic.plain_of is not None:
        return (32, 48)
    return SIZES if pic.family is None else pic.label_sizes


def outputs(font: Font) -> dict[str, str]:
    check_families()
    files = {}
    for pic in PICTURES:
        for size in picture_sizes(pic):
            files[f'{pic.name}-{size}-color.svg'] = picture(pic, size, font)
    return files


GENERATED_SET = 'OpenXplorer, from Fluent UI System Icons'


def sources_text(files: dict[str, str]) -> str:
    """SOURCES.md with its rows of the pictures replaced by one row per
    file written, in name order, where the first of them stood."""
    lines = SOURCES_MD.read_text(encoding='utf-8').split('\n')
    kept, at = [], None
    for line in lines:
        cells = line.split(' | ')
        if line.startswith('| `mimetypes/ox-') and len(cells) > 1 and cells[1].startswith(GENERATED_SET):
            if at is None:
                at = len(kept)
            continue
        kept.append(line)
    if at is None:
        raise InputError('SOURCES.md has no rows of the file-type pictures to replace')
    rows = [f'| `mimetypes/ox-{name}` | {GENERATED_SET} {FLUENT_VERSION} | '
            f'`native/icon-sources/file-types/{name}` | {hashlib.sha256(text.encode()).hexdigest()} |'
            for name, text in sorted(files.items())]
    return '\n'.join(kept[:at] + rows + kept[at:])


def leftovers(files: dict[str, str]) -> list[Path]:
    """Pictures of an earlier run that this one does not write, such as
    renamed ones: every drawing in DRAWINGS and every ox-type-* file in
    OUTPUT is the generator's."""
    old = [path for path in DRAWINGS.glob('*-color.svg') if path.name not in files]
    old += [path for path in OUTPUT.glob('ox-type-*-color.svg') if path.name.removeprefix('ox-') not in files]
    return sorted(old)


def warn_on_other_versions() -> None:
    from importlib.metadata import PackageNotFoundError, version
    for package, tested in TESTED_WITH.items():
        try:
            found = version(package)
        except PackageNotFoundError:
            continue  # the import that needs it fails with its own message
        if found != tested:
            print(f'warning: {package} {found}, not {tested}: a point may land elsewhere, '
                  'so pictures may differ from the shipped ones', file=sys.stderr)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('--font', type=Path, default=FONT,
                        help=f'{FONT_NAME} (selawksb.ttf); the vendored copy by default')
    parser.add_argument('--check', action='store_true', help='write nothing; fail on a difference')
    parser.add_argument('--out', type=Path, help='write only to this directory (for trying a change)')
    parser.add_argument('--list-inputs', action='store_true', help='print the Fluent inputs used')
    args = parser.parse_args(argv)
    try:
        FLUENT_FILES.update(load_fluent())
        warn_on_other_versions()
        files = outputs(Font(args.font).load())
        sources = sources_text(files)
        if args.list_inputs:
            print('\n'.join(sorted(USED_INPUTS)))
            return 0
        unused = sorted(set(FLUENT_FILES) - USED_INPUTS)
        if unused:
            raise InputError(f'inputs recorded but not used: {unused}')
    except InputError as error:
        print(f'error: {error}', file=sys.stderr)
        return 1
    if args.out:
        args.out.mkdir(parents=True, exist_ok=True)
        for name, text in files.items():
            (args.out / f'ox-{name}').write_text(text, encoding='utf-8')
        return 0
    stale = []
    for name, text in files.items():
        for path in (DRAWINGS / name, OUTPUT / f'ox-{name}'):
            if args.check:
                if not path.exists() or path.read_text(encoding='utf-8') != text:
                    stale.append(str(path.relative_to(NATIVE)))
            else:
                path.write_text(text, encoding='utf-8')
    for path in leftovers(files):
        if args.check:
            stale.append(f'{path.relative_to(NATIVE)} (no longer written)')
        else:
            path.unlink()
    if args.check:
        if SOURCES_MD.read_text(encoding='utf-8') != sources:
            stale.append(f'{SOURCES_MD.relative_to(NATIVE)} (rows of the pictures)')
        if stale:
            print('out of date:\n' + '\n'.join(stale), file=sys.stderr)
            return 1
        return 0
    SOURCES_MD.write_text(sources, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
