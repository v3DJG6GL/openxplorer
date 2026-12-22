#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""Tests of build_file_type_icons.py's inputs and outputs that need no font.

Building itself needs fontTools and uharfbuzz, which the checks may not
have; where both are installed, the bundled pictures are also checked to be
the build's output.
"""
from __future__ import annotations

import hashlib
import importlib.util
import re
import unittest

import build_file_type_icons as build


class FileTypeIconTests(unittest.TestCase):
    """The file-type pictures are the build's, from recorded inputs."""

    def test_the_fluent_inputs_match_their_recorded_checksums(self) -> None:
        """Every vendored Fluent file is listed in SHA256SUMS with its checksum."""
        sums = build.load_fluent()
        files = {path.name for path in build.FLUENT.iterdir() if path.name != 'SHA256SUMS'}
        self.assertEqual(set(sums), files)
        self.assertIn('document_48_color.svg', sums)

    def test_the_vendored_font_is_the_recorded_selawik(self) -> None:
        """The labels' font is in the repository, unedited, so the build runs offline."""
        digest = hashlib.sha256(build.FONT.read_bytes()).hexdigest()
        self.assertEqual(digest, build.FONT_SHA256)

    @staticmethod
    def names() -> list[str]:
        """The file names of every picture, the ZIP folder's included: a
        format has files only at the sizes its label is drawn at."""
        names = [f'{picture.name}-{size}-color.svg'
                 for picture in build.PICTURES for size in build.picture_sizes(picture)]
        names += [f'type-zip-folder-{size}-color.svg' for size in build.SIZES]
        names += [f'type-zip-folder-zip-{size}-color.svg' for size in (32, 48)]
        return names

    def test_a_format_has_files_only_where_its_label_is_drawn(self) -> None:
        """Where no label is drawn (20 pixels, and 32 for a name too wide
        for that page), the app shows the family's picture, which has a
        file at every size."""
        for picture in build.PICTURES:
            if picture.family is None:
                continue
            for size in build.SIZES:
                name = f'{picture.name}-{size}-color.svg'
                drawn = size in picture.label_sizes
                self.assertEqual((build.OUTPUT / f'ox-{name}').exists(), drawn, name)
                self.assertTrue((build.OUTPUT / f'ox-{picture.family}-{size}-color.svg').exists(), name)
            self.assertNotIn(20, picture.label_sizes, picture.name)

    def test_every_picture_is_shipped_as_its_drawing(self) -> None:
        """Each picture's designs exist and the app ships them byte for byte."""
        self.assertEqual(set(self.names()), {path.name for path in build.DRAWINGS.glob('*-color.svg')})
        for name in self.names():
            drawing = (build.DRAWINGS / name).read_bytes()
            shipped = (build.OUTPUT / f'ox-{name}').read_bytes()
            self.assertEqual(drawing, shipped, name)

    def test_the_pictures_need_no_font_and_name_no_vendor(self) -> None:
        """Labels are outlines: no <text>, no font reference, no external link."""
        for path in build.DRAWINGS.glob('*-color.svg'):
            text = path.read_text(encoding='utf-8')
            self.assertNotRegex(text, r'<text|font-family|@font-face|xlink:href|<image', path.name)

    def test_sources_lists_each_picture_as_built_from_fluent(self) -> None:
        """SOURCES.md names the Fluent set each is built from and the shipped file's checksum."""
        rows = {}
        for line in build.SOURCES_MD.read_text(encoding='utf-8').splitlines():
            match = re.match(r'\| `mimetypes/ox-([^`]+)` \| ([^|]+) \|.* \| ([0-9a-f]{64}) \|$', line)
            if match:
                rows[match.group(1)] = (match.group(2).strip(), match.group(3))
        for name in self.names():
            source, digest = rows[name]
            expected = (f'OpenXplorer, from Fluent Emoji {build.EMOJI_COMMIT}'
                        if name.startswith('type-zip-folder')
                        else f'OpenXplorer, from Fluent UI System Icons {build.FLUENT_VERSION}')
            self.assertEqual(source, expected, name)
            shipped = (build.OUTPUT / f'ox-{name}').read_bytes()
            self.assertEqual(digest, hashlib.sha256(shipped).hexdigest(), name)

    @unittest.skipUnless(
        importlib.util.find_spec('fontTools') and importlib.util.find_spec('uharfbuzz'),
        'building needs fontTools and uharfbuzz',
    )
    def test_the_pictures_are_the_builds_output(self) -> None:
        """--check passes: nothing was edited by hand after building."""
        self.assertEqual(build.main(['--check']), 0)


if __name__ == '__main__':
    unittest.main()
