<!-- SPDX-License-Identifier: AGPL-3.0-only -->
# Icon sources

Every icon the native app shows is one of these files, copied byte for byte
from its upstream set or, for the project's own drawings and the file-type
pictures below, from `native/icon-sources/`; none is drawn by the app or
edited here. The product owner approved the set and its mapping on
2026-09-27.

Added on 2026-11-03 and 2026-11-04 to match Windows 11 File Explorer's
"…" and View menus (CMD-006, CMD-007), from the same pinned package and
awaiting the owner's review: `wrench_20_regular` (Properties), `rectangle_landscape_20_regular` (Extra large and Large
icons), `text_column_two_20_regular` (List), `panel_left_20_regular`
(Navigation pane), `arrow_autofit_height_20_regular` (Compact view),
`checkbox_checked_20_regular` (Item check boxes),
`panel_right_gallery_20_regular` (Preview pane) and `circle_small_20_filled`
(the dot that marks a chosen view, sort or open pane). Added on 2026-11-06,
also awaiting the owner's review: `apps_list_detail_20_regular` (Tiles) and
`content_view_20_regular` (Content). Added on 2026-11-08, also awaiting the
owner's review: `search_settings_20_regular` (Search options while searching). Added on 2026-11-09, also awaiting the owner's review: `warning_32_color`
(the warning icon of the Rename and Confirm Save As message boxes, which Windows 11
draws in colour). Added on 2026-11-17, also awaiting the owner's review: `dismiss_circle_32_color` (the error icon of the message box that says a typed address was not found, the red circle Windows 11's File Explorer error box shows). Added on 2026-11-23, also awaiting the owner's review: `cloud_20_regular` (Google Drive and OneDrive drives, as Windows 11 draws OneDrive). Added on 2026-12-02, also awaiting the owner's review, for Windows 11's two-tone command glyphs: `desktop_16_regular` (Large icons and the View button in Large icons), `text_description_ltr_20_regular` (Details), `expand_up_right_20_regular` (Show more options), `panel_right_20_filled` (the open Details pane), `pin_off_20_regular` (Unpin) and `pin_16_filled` (a pinned item). Added on 2026-12-02, also awaiting the owner's review: `caret_up_12_filled` and `caret_down_12_filled` (Gallery's date scrubber). Added on 2026-12-02, also awaiting the owner's review: `globe_desktop_20_regular` (Network and servers in the address bar). Added on 2026-12-02, also awaiting the owner's review: `filter_20_regular` (Home's Filter). Added on 2026-12-08, also awaiting the owner's review: `branch_20_regular` (the Git branch in the status bar, shown only while Settings › Files & folders › "Show Git status and branch in repositories" is on). Added on 2026-12-08, also awaiting the owner's review: `tag_20_regular` (colour tags: the item menu's Tags and the navigation pane's Tags). Added on 2026-12-08, also awaiting the owner's review: `home_20_color` and `laptop_20_color`, which with the bundled `image_20_color`, `document_20_color` and `video_20_color` draw Home, Gallery, This PC and the standard folders in colour in the navigation pane and on tabs, as Windows 11 File Explorer draws them (issue #526). Undo, Redo and Pin
are drawn in Windows' blue (#0078d4, or #60cdff in the dark theme) by the menu's CSS, and Redo shows
`arrow_undo_20_regular` mirrored by it (`-gtk-icon-transform`), as Windows
11 draws them; the files are not changed. Microsoft publishes no colour
(`_color`) Fluent design of these, in 1.1.343 or in 1.1.345 (the newest on
2026-11-04).

**Not Fluent:** `ox-select-all-24-symbolic.svg`,
`ox-select-none-24-symbolic.svg`, `ox-invert-selection-24-symbolic.svg`,
`ox-options-24-symbolic.svg`, `ox-add-network-location-24-symbolic.svg`,
`ox-map-network-drive-24-symbolic.svg` and
`ox-disconnect-network-drive-24-symbolic.svg` (Select all, Select none,
Invert selection and Options in the "…" menu, and This PC's Add a network
location, Map network drive and Disconnect network drive) are original icons
made for OpenXplorer to match Windows 11's command-bar glyphs, with no
third-party source, under the project's licence (AGPL-3.0-only). Their
drawings are in `native/icon-sources/` (see the README there), and each file
here is `native/tools/expand_icon_strokes.py`'s output for its drawing: the
same shapes, with strokes written as fills and grey as the foreground, so
GTK can recolour them, and the blue kept through its icon palette. As
CONTRIBUTING.md asks for Fluent icons only, they await the owner's
acceptance.

**Not Fluent either:** `ox-desktop-20-color.svg`, `ox-downloads-20-color.svg`,
`ox-music-20-color.svg` and `ox-network-20-color.svg` (Desktop, Downloads,
Music and Network in colour in the navigation pane and on tabs, issue #526)
are original colour icons made for OpenXplorer in Fluent's colour style, as
Microsoft publishes no colour (`_color`) Fluent design of a desktop,
download, music note or network in 1.1.343 or 1.1.347 (the newest on
2026-12-08). They reuse only colour values from Fluent's colour icons, have
no third-party drawing as their source, and are under the project's licence
(AGPL-3.0-only). Each file here is its drawing in `native/icon-sources/`,
byte for byte. They too await the owner's acceptance.

**Built from Fluent, the file types:** the 158 `mimetypes/ox-type-*` files
that the table below lists as "OpenXplorer, from Fluent UI System Icons
1.1.348" (programs, scripts, shortcuts, PDFs, word-processing documents,
spreadsheets, presentations, design files, web pages, fonts, disc images,
settings and system files, installer packages, archives other than ZIP,
e-books, calendars, contacts, e-mail, certificates and keys, databases and
3D models, with a picture for each common format of a family) give every
common file type a picture of its own, as in Windows 11 File Explorer
(owner, 2026-12-20). The build writes their rows below. They are not upstream files but are
built from them by `native/tools/build_file_type_icons.py`: Fluent's colour
document page (`document_20_color`, `document_32_color` and
`document_48_color` of `@fluentui/svg-icons` 1.1.348, each size its own
design) with its colours changed to the type's, and a white Fluent
`_filled` glyph on it, scaled, as Fluent's own `document_text` icons carry
their lines (the archives' zipper is drawn there, as Fluent has no zipper
glyph). A picture that names one format, such as "PDF", "DOC", "ODS",
"PSD", "7Z" or "ISO", carries the name in capitals at 32 and 48 pixels, set in Selawik
Semibold 1.01 (Microsoft's open font metric-compatible with Segoe UI, SIL
Open Font License 1.1) and written as outlines, so no font is needed to
show it; the SIL Open Font License does not cover artwork made with a font
(OFL FAQ 1.1, 1.1.1 and 1.13). The font is not compiled into the app:
an unmodified copy is a build input in
`native/icon-sources/file-types/fonts/selawksb.ttf`, so the pictures can be
rebuilt offline (owner, 2026-12-20). The
build's inputs are in `native/icon-sources/file-types/fluent/`, copied
unedited from the npm package with their SHA-256 in `SHA256SUMS` there, and
the font's source and checksum are in `native/icon-sources/README.md`. No
picture uses or imitates a company's logo, a lone application letter on
that application's colour, a vendor's tile or two-letter mark, or any trade
dress; the design formats only take the colour families of the programs
that make them (owner, 2026-12-20). Each file here is its copy in
`native/icon-sources/file-types/`, byte for byte. They are under the
project's licence (AGPL-3.0-only) with Microsoft's MIT notice for the
Fluent parts (`licenses/Fluent-UI-System-Icons-MIT.txt`).

The files use the `hicolor/scalable/<context>/` layout of a GTK icon theme and
are compiled into the application as a GResource (`icons.gresource.xml`, built
by `build.rs`). Every name starts with `ox-`, so no desktop icon theme can
replace one. Monochrome glyphs end in `-symbolic`, which makes GTK paint them
in the CSS `color` of their widget; colour art keeps its own colours.
`src/icons/icon.rs` is the only place in the code that names these files.

| Set | Version | Licence | Licence text |
|---|---|---|---|
| [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) | npm `@fluentui/svg-icons` 1.1.343 (tarball SHA-1 `2b74740b18af25923a00061d80a00245a207f5f9`) | MIT, © 2020 Microsoft Corporation | `licenses/Fluent-UI-System-Icons-MIT.txt` |
| [Fluent Emoji](https://github.com/microsoft/fluentui-emoji) | commit `1ffb34c752ecf5d402f04cfb4b392c77f57c54bc` | MIT, © Microsoft Corporation | `licenses/Fluent-Emoji-MIT.txt` |
| [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons), the file-type pictures' inputs only | npm `@fluentui/svg-icons` 1.1.348 (tarball SHA-1 `53ed8e5d553e0488b5efc483cc73f892e931e633`, SHA-256 `480f00b88a01e901091be5fe3dfa2aeece46d3ad31da68414327a7e6161b0183`) | MIT, © 2020 Microsoft Corporation | `licenses/Fluent-UI-System-Icons-MIT.txt` |
| [Selawik](https://github.com/microsoft/Selawik), the file-type labels' letter outlines (the font is a build input in `native/icon-sources/file-types/fonts/`, not part of the app) | release 1.01, `selawksb.ttf` (SHA-256 `0a9e9d0549a10f24bef9b3a29e06fe6e0b5c21e7a784c503b048a307841a7783`) | SIL OFL 1.1, © 2015 Microsoft Corporation, Reserved Font Name Selawik | `licenses/Selawik-OFL-1.1.txt` |

The npm package ships no licence file, so the Fluent UI System Icons licence
text is the repository's
([LICENSE](https://github.com/microsoft/fluentui-system-icons/blob/main/LICENSE)),
copied unedited; the Fluent Emoji text is `LICENSE` at the commit above.

An app file name is the upstream file name with `ox-` in front and dashes for
underscores, with the style in GTK's convention: `_regular` becomes
`-symbolic`, `_filled` becomes `-filled-symbolic`, and `_color` and `_flat`
stay. Upstream paths are relative to the npm package for Fluent UI System
Icons and to the repository root for Fluent Emoji. The SHA-256 is of the file
here, which equals the upstream file's (for a file-type picture, its copy in
`native/icon-sources/file-types/`, the build's output); a test in
`src/icons/icon.rs` checks it.

| File (under `hicolor/scalable/`) | Set | Upstream file | SHA-256 |
|---|---|---|---|
| `actions/ox-add-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/add_20_regular.svg` | eace2d0d89e66e50d5c93cf82d21eb9e73a452dc370a76846d1f1802788dd71c |
| `actions/ox-add-network-location-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/add-network-location.svg` | d9eed91ea0f0973b2c3724e1c6f73a040a19371ebe2be4b455ba8e12b7f373b6 |
| `actions/ox-apps-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/apps_20_regular.svg` | 0ad15fd4cca3d66e5221e3533d1fafd4d705ebdbc68e74e0674a72106fe627ba |
| `actions/ox-apps-list-detail-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/apps_list_detail_20_regular.svg` | 89dfd154ac8e78a6b166f67bd5f076a63c10b4d00f2a80c44e8832fb1643a1d6 |
| `actions/ox-arrow-autofit-height-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_autofit_height_20_regular.svg` | 6c520e2e07a8b86ced98036b6b5f9cf3018a1a153d80c8be9842770f78990552 |
| `actions/ox-arrow-clockwise-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_clockwise_20_regular.svg` | e216c5859ca5368c3ce795d1ffaf19b4be5e5ba2df6d09e7ff544d3c2fef0466 |
| `actions/ox-arrow-counterclockwise-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_counterclockwise_20_regular.svg` | 932290054023ca03b2f567d1c351d5d53fc1b73a312cc8df9902c6dcc09aea1e |
| `actions/ox-arrow-down-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_down_20_regular.svg` | c1548448de9cc56a3569bb51e54e954337eff72fa6d6e68a910c1586033780f8 |
| `actions/ox-arrow-eject-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_eject_20_regular.svg` | c308ecfb2513a7def3bcd991c233b3f1e32106adfda35ea048eb95323540269b |
| `actions/ox-arrow-left-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_left_20_regular.svg` | d94a8b83b6764b02c7e80a80d7854b37eaa2ce0b505f289ed2a0e3b2a1d2f82c |
| `actions/ox-arrow-redo-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_redo_20_regular.svg` | 8f73a88da11b8732934b8136c55e8bab7470f81dedaf3aa11019ac5f472d7564 |
| `actions/ox-arrow-reset-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_reset_20_regular.svg` | 0b1fff894154d44bdf4a6e2645f3a2dfa9d1389ff8b1deb8f973095fe37532a1 |
| `actions/ox-arrow-right-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_right_20_regular.svg` | be74746338292cc2bb120ab6fa119bf8d8065e4bdcd67baef406c3444368b08d |
| `actions/ox-arrow-sort-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_sort_20_regular.svg` | ecfbd11d50c36da825902f00639c0cc02a3990a3d4c5fe7d185537935a92505d |
| `actions/ox-arrow-swap-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_swap_20_regular.svg` | e7e6de1e4d107a047e20cb8952d048643cb954ea7fe4e55d556ea894387eafd2 |
| `actions/ox-arrow-undo-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_undo_20_regular.svg` | 6ddfab37900746fb49d4acae7296e154274fd12f4faad3bf41fdeab66ae0bb39 |
| `actions/ox-arrow-up-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_up_20_regular.svg` | 895cf1471c758a2e3ed183ac90f3f58566ae6c792228b742c2303eac34cfdf6e |
| `actions/ox-bluetooth-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/bluetooth_20_regular.svg` | 8aca45dde436287bce2568ab6ecc281250606502a33565872e7098af3efef2d7 |
| `actions/ox-braces-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/braces_20_regular.svg` | 831e9dbe8a711887b0212ccaedca58056f72121d16a8c0fc2b7061dac770d29b |
| `actions/ox-caret-down-12-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/caret_down_12_filled.svg` | 26774cdc489e3ab64ae72701ecaa7de73640965a38dc23e97cf78370dc9c7512 |
| `actions/ox-caret-up-12-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/caret_up_12_filled.svg` | d24095127826b731be88cdfb190de14998d6c8447b516c46b2b9ecb198ffccb6 |
| `actions/ox-checkbox-checked-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/checkbox_checked_20_regular.svg` | e283886c405bba6ffc78d236a38e211360e7d02b16e446d2eba71e9f8697bcc3 |
| `actions/ox-checkmark-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/checkmark_20_regular.svg` | 9ad90a13e5d3dd6309544d09a14817b7e609015db6e6c60ecd44ef120d2b3470 |
| `actions/ox-chevron-double-left-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_double_left_16_regular.svg` | 9bb0f038fd84313dce771fdcd12500fb54bed2dc4e94916b5101a8e0d7a3b10c |
| `actions/ox-chevron-double-right-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_double_right_16_regular.svg` | 67f59dacb708a2662ffedef5c63e360e08ec225af5959ca87a9ca0cfc862c2ba |
| `actions/ox-chevron-down-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_down_16_regular.svg` | 33efa668d236d70a945c00cbbd3fda019994794a5b5a2e17f5e66aac19abd199 |
| `actions/ox-chevron-down-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_down_20_regular.svg` | 2584741754fe0e27641d7423ff96e675167119889fbc1e5129516973cbfb136a |
| `actions/ox-chevron-left-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_left_16_regular.svg` | 51d4eeb4a620aec50aa0aed834830f5d7e035203c0cf15f87cf11a8e76f56bab |
| `actions/ox-chevron-right-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_right_16_regular.svg` | 44acaeb0e0f9c84a14c7ad635e9d11424e524a4f1b140893281e2329e94767ab |
| `actions/ox-chevron-up-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_up_16_regular.svg` | 540041d671dfb1c7815bde83212ad161f64100007296adb1246bafe109048fb9 |
| `actions/ox-branch-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/branch_20_regular.svg` | 746c47859a7d5a1d5952d9f41275ac47556836575ece85bf14a3b235fed50932 |
| `actions/ox-clipboard-paste-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/clipboard_paste_20_regular.svg` | ec9306a57faababc7c2ea24526b65109d68337b71ef2b3af8edf5eb54e04f386 |
| `actions/ox-content-view-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/content_view_20_regular.svg` | 9aeafda6180a243f57fcfdaad1b6b3bf9121a9103243a401e8a11869f5a7f2f9 |
| `actions/ox-copy-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/copy_20_regular.svg` | 069105eaa258ab181db8e66234677d149d26d3e8caed4e034ed6cfdf0c9511f9 |
| `actions/ox-cut-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/cut_20_regular.svg` | 22e7e4781d227d384403a319309f10bfb5c73776bd1eb2804a4692689f44e753 |
| `actions/ox-delete-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/delete_20_regular.svg` | 117dd937dfea155b95a157489089b658bb0611c736cbad4e5339c8470d5a3b93 |
| `actions/ox-delete-dismiss-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/delete_dismiss_20_regular.svg` | 7b5d57fe5c168ce7cff9429e561043c0e4c4edc6806aeab9b408e45ce811bd56 |
| `actions/ox-desktop-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/desktop_16_regular.svg` | 1d481c4a7b9aafec9e4117b31cd9126527aeeae9a27ec200b499afad1cc2557a |
| `actions/ox-disconnect-network-drive-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/disconnect-network-drive.svg` | 621fb43678342ff95809cda41aa8b68db7e644df7f0c34af46acfa153d410811 |
| `actions/ox-dismiss-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/dismiss_16_regular.svg` | 16ad1ebc24e77252d69c5b2a8c036ce428621d4045cc3ac64599267c604dd0c6 |
| `actions/ox-dismiss-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/dismiss_20_regular.svg` | 3d95fdce4bb3a29b983377648e5528d73d965ed90409bce5fa096ef790b75ccb |
| `actions/ox-document-add-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_add_20_regular.svg` | 291dad1da68908c2a3eb190f2fb95be01281e82744a27c1b0f72a941ad1a1ca3 |
| `actions/ox-document-copy-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_copy_20_regular.svg` | 3cd4ddb3473b836b3cf8954e3ec6592a149cd9680a201ee8bf719bf5d60d8433 |
| `actions/ox-document-text-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_text_20_regular.svg` | 4c1e89ff1d85152da67997db13c68af58a9b930de199e9a91922aa7b6a8dc7cb |
| `actions/ox-expand-up-right-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/expand_up_right_20_regular.svg` | 48f82a281fa2d754b3d5a28485db054c6eb75ba8154bc4580e7db4f94dae279f |
| `actions/ox-eye-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/eye_20_regular.svg` | 453fff6c012ee96342c6de537404ee2927f4b6f40515c26dca890eb2f3b36327 |
| `actions/ox-filter-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/filter_20_regular.svg` | f3a36ac80135c010c83a1360e89b40a7df9f30fe3aac6dd64d8a17d5f2ddde6f |
| `actions/ox-folder-add-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/folder_add_20_regular.svg` | ce74be6268ef151cc9accc0452df91f8164c3f8389c14fa7473a66fd15389661 |
| `actions/ox-globe-desktop-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/globe_desktop_20_regular.svg` | 49aa6f7de1662b447e04c87d0f56ee1a416c3834be309f2f193603edc588ff65 |
| `actions/ox-grid-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/grid_20_regular.svg` | e39560fcf33db8035a28269765f079779c6938dbc8a51bc80f00a7293878c825 |
| `actions/ox-history-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/history_20_regular.svg` | 44499869f85aa37f46046e9652d5912a3f9a1ce2c4b835dd3c556d23cb664ef7 |
| `actions/ox-invert-selection-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/invert-selection.svg` | da9aa32ff3d024f44bd9ea1b1177889f331bc52c1717bbcd9acb2a5b79f11655 |
| `actions/ox-link-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/link_20_regular.svg` | 0d7ca18928ccb48ddc7dc5eb69102c49e1a83cc4aa8d7a455bf600ecdc3b5b69 |
| `actions/ox-mail-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/mail_20_color.svg` | 7a75cf8f2aa390adeeb5836ee8a95eb1ab9d1a5084d6c5eab51b408cc9afda12 |
| `actions/ox-map-network-drive-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/map-network-drive.svg` | a40b3c0149867e82b1d1e8d85ba32c317aa0de3da79b76318763b597945f09b4 |
| `actions/ox-markdown-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/markdown_20_regular.svg` | d403eefaecab68909090c42910f354cfeb7a63d9085437d8cbf9f7b333e149fe |
| `actions/ox-maximize-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/maximize_20_regular.svg` | 7f3aec5319b7e66c5f088f26bb8b0c1135496757f999aa421b1860414ce0e84f |
| `actions/ox-more-horizontal-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/more_horizontal_20_regular.svg` | d700fdb05f2b48ed931352413ce2fd110fbbaa77f661858568312d31aadd2cdf |
| `actions/ox-open-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/open_20_regular.svg` | ac1788bb4ce4e3fa50668a6569ac0021a5da1d27c4c3035cceb1ba26eda99584 |
| `actions/ox-options-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/options.svg` | 56e1eb45a9c7f62dc6a21245e606e3e843a99834f3a37bfe3e04066053c79545 |
| `actions/ox-paint-brush-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/paint_brush_20_regular.svg` | 208ec8628a886146383d3a520f1beff702d3b904cd9eabe2152570b6e8d172a0 |
| `actions/ox-panel-left-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_left_20_regular.svg` | f31a8664092ca1bfb4fdb6809c936ab3e4109063641f8548f013bbe869a65461 |
| `actions/ox-panel-right-20-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_right_20_filled.svg` | 28875c271d601329cced271ccd878d075e87e9ff580c12bd2c1526cae5b45e82 |
| `actions/ox-panel-right-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_right_20_regular.svg` | a4830810b33a540cc4e7d78a355b7bafbe43f1893e344efd3961589c91a59625 |
| `actions/ox-panel-right-gallery-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_right_gallery_20_regular.svg` | 97f8ee2e1e8ecc0be7cb7ee9293a4087213266b2ea5873e6a4d28527ea445ce5 |
| `actions/ox-pause-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pause_16_regular.svg` | f7dca0915417f45c18b04d0cef2f70138d8a3670117d9a651bd080d7359ca410 |
| `actions/ox-pin-off-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_off_20_regular.svg` | c0bcf5dba65ac16d27a2afc3d16fc29925e9b39b5a81b1c942c6c9491fac6e37 |
| `actions/ox-play-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/play_16_regular.svg` | 14deab264d598f2942eb0c7df63f7fc5e51a9ee0f5347408e9b385344143c1db |
| `actions/ox-rectangle-landscape-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/rectangle_landscape_20_regular.svg` | 0ff1b572b52110eebe5f13c6ee3fa7b0ad8b0edbba55f4bde353f221ac304f87 |
| `actions/ox-rename-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/rename_20_regular.svg` | e4cd064a10bd0345430f78eccb012c966502bc6285ff70c9ee23962d52836f47 |
| `actions/ox-search-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/search_20_regular.svg` | bdcaed7e5348ba774acf854b840ef8bcf30c024bf5d3bf50b1e08d3aac8aab17 |
| `actions/ox-search-settings-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/search_settings_20_regular.svg` | a9781033dd55931b19d57b06c0aab1f27fa3c7372e0d7809fc52b789c7765fb6 |
| `actions/ox-select-all-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/select-all.svg` | db931e919e6ce6933dbed59895ad40b935869f17af47ce68d1270a98f7dbaad4 |
| `actions/ox-select-all-off-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/select_all_off_20_regular.svg` | bb1a786c70234a30f5f26f92c3d885a7a91159d9b31c1a0c4fa6a9505b2b910f |
| `actions/ox-select-all-on-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/select_all_on_20_regular.svg` | 199464932860850ba995faf317487f035e08707fd062dc682607deb69ec261f9 |
| `actions/ox-select-none-24-symbolic.svg` | OpenXplorer, original | `native/icon-sources/select-none.svg` | d5c479e248d083537d2c60fa4272956f7b33826bc39ae99d9853da2ad679552b |
| `actions/ox-settings-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/settings_20_regular.svg` | 082803991d9af2fdb934957c5c8cddb04885665c7669d73d0c3d3dfee7ac7e6a |
| `actions/ox-share-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/share_20_regular.svg` | c0f5d5c7dd6ea4bb52da116b5809256f349384b24339945891164b6854f98c5a |
| `actions/ox-square-multiple-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/square_multiple_20_regular.svg` | de601d733420494510b8129cc413f76463435f7366a727faefde9b9e9a457a9f |
| `actions/ox-tag-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/tag_20_regular.svg` | e89c24a59eac7dde64f14e2533c2e95e829cf73c1e6ea7e83b06ea653a58e37a |
| `actions/ox-subtract-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/subtract_20_regular.svg` | a724aae5ef54510875cf0b1dda4b49e6bb39dcb9f44dad450cdb1f64d5feb85b |
| `actions/ox-table-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/table_20_regular.svg` | 01abb91aad998f162fd39dd5989844c43afd428597b9824dcb7ba1e2cd965572 |
| `actions/ox-text-bullet-list-ltr-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_bullet_list_ltr_20_regular.svg` | e3e8e7fc40d3b9a39d731dc8c6886551d489329f792df8f20c80ffed78f3bcee |
| `actions/ox-text-column-two-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_column_two_20_regular.svg` | 8b692956fd7b4e8a1cb26ec17fe0cd1d5976914752e673d8d1d08e205b34fcfd |
| `actions/ox-text-description-ltr-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_description_ltr_20_regular.svg` | 7904b6d64dd93af239031a18a1916fbbfeaab5db9f5250c80f4060b6a060106f |
| `actions/ox-window-console-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/window_console_20_regular.svg` | 6d198e13d313e59254a22ccc759fcf47bb32a9f73ae68a075004e0d6ca9aa579 |
| `actions/ox-window-multiple-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/window_multiple_20_regular.svg` | 6f885abfd54d205612317a62c5bd8cf9017783a817eca5e141fdc7ba5136968f |
| `actions/ox-window-new-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/window_new_20_regular.svg` | c64f483ea659f4446541cbf77e6712ba8e28673cdc7594e11a56afa44d263273 |
| `actions/ox-wrench-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/wrench_20_regular.svg` | 35032e75227053783c0a35d87fdd3e99a8287b57175876e4ea04304e305ce554 |
| `devices/ox-cloud-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/cloud_20_regular.svg` | 0ae91870f8a328febd6a9ece3d87663b7fd3e9db39b652d9191e62e7a93e6812 |
| `devices/ox-hard-drive-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/hard_drive_20_regular.svg` | 04551457489e67a9b568cc7d2f710a26776d3675ee4dd92b4535692085104b35 |
| `devices/ox-laptop-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/laptop_20_regular.svg` | e0ff6f7f08ec6ed92b4264dab67f248627f5b12abbbec7eb231b1029f7469085 |
| `devices/ox-phone-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/phone_20_regular.svg` | 3ee7532f1327fcd58e57b51fd523ef4bc781780bd9cd59b60fc67e02f10554f0 |
| `devices/ox-server-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/server_20_regular.svg` | 13fb53a15a383d600d24062d14a92b6df8e47d65f01b81af23cc47c54009b7a7 |
| `emblems/ox-circle-small-20-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/circle_small_20_filled.svg` | 2c66febb23b8b5f7233500418e110ecb83c3b3afccefd6f86cc784f99a184bfa |
| `emblems/ox-dismiss-circle-16-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/dismiss_circle_16_filled.svg` | 9e28ebc2b04e1a528968f227ba83d5a54ea2657305ef0cafd44440a93917a3bf |
| `emblems/ox-folder-zip-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/folder_zip_20_regular.svg` | 7fa45a1da754ab612939a3806d6a5079642c0a2d897db59da2f9be5034e8870c |
| `emblems/ox-pin-16-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_16_filled.svg` | 1e9fc8cf55a9d40372e95d7a2bab6299606163497649eae2c337820504173ec7 |
| `emblems/ox-pin-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_16_regular.svg` | 4294f30fef80b1ad90e746cb161321be97ff3ea40b4316812619624aab6a12a2 |
| `mimetypes/ox-type-3d-model-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-3d-model-20-color.svg` | 6f2880e2f40415101a9c997f2116f7d7cf85ea58e191f602e7ee034a50cc3de0 |
| `mimetypes/ox-type-3d-model-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-3d-model-32-color.svg` | 32513599f5ab2d12ba8e736399b1f01b11e1937749ae76625d5b18fb1b49aad0 |
| `mimetypes/ox-type-3d-model-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-3d-model-48-color.svg` | a2cc0fceb312158eafe1b8f7d8e46553f5f19ce5c7a3259e194ad549c1f8b302 |
| `mimetypes/ox-type-archive-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-20-color.svg` | b04a980ddf2f5012e9965d82e03fc83aafd8f3c8efb5d0ea0d0621abcd220378 |
| `mimetypes/ox-type-archive-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-32-color.svg` | 25f315fdd5d24a86d0cef1de29904ab14b6f8e31ea0d71401c03fe072cfec863 |
| `mimetypes/ox-type-archive-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-48-color.svg` | de6ea74b282d4796d92b2e5017f34420c8f6fc6a200fd010e116dd277f82f6a9 |
| `mimetypes/ox-type-archive-7z-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-7z-32-color.svg` | a5e2b79336ec78d706c2e1bdef49b42a65b56dee3198124dcae96d71d12cb88e |
| `mimetypes/ox-type-archive-7z-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-7z-48-color.svg` | a93882826e419327609d020dc689dd15b868679fd06dbb01ae3e816f946aff94 |
| `mimetypes/ox-type-archive-bz2-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-bz2-32-color.svg` | a9b589639136a982ba4a01c4d6d6452bd1edffcdc0085fc3b0db109a3fe584aa |
| `mimetypes/ox-type-archive-bz2-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-bz2-48-color.svg` | 49a3ea22bb35cf788c584236d4000d9a9003772e7f77181a2a26b7dc430ddd99 |
| `mimetypes/ox-type-archive-cab-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-cab-32-color.svg` | a455315e3fc124734aae19bb22d40217ad94d92b6610fd567836a61562c4bb32 |
| `mimetypes/ox-type-archive-cab-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-cab-48-color.svg` | 9c67b60cc7e1e270d75a2fbc85fb16746922d7c79c570d5cc619f3944ed157a4 |
| `mimetypes/ox-type-archive-gz-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-gz-32-color.svg` | ea5bcde2e541f746e1ce5ff1bb58c738a553bd9ab7ec7032471e2b46e2e32fd7 |
| `mimetypes/ox-type-archive-gz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-gz-48-color.svg` | 996ca7bffbfae95db399b5f20b9ac52a6e90f649570505c13ae46ebaae2e0557 |
| `mimetypes/ox-type-archive-lz-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-lz-32-color.svg` | 02b9ea2502ce710d2481a5e5dbc4455b66dde209ebd6930bcb3713e19730acdc |
| `mimetypes/ox-type-archive-lz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-lz-48-color.svg` | 78ff9a8782efbf8589dd6f4654b9154fdaeb623faafbe40ff27df535e9db1ffd |
| `mimetypes/ox-type-archive-lz4-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-lz4-32-color.svg` | f4bcd2cddeca54ef2dc2770a998bafd660bef75c5b0c81b371a4f7f8053c8384 |
| `mimetypes/ox-type-archive-lz4-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-lz4-48-color.svg` | 66abccbe5d4e1ef686edb20c72fb34fafef7cf27f925f12deb1c166c1365ee73 |
| `mimetypes/ox-type-archive-lzma-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-lzma-48-color.svg` | 5aae694ba8a3ff398f8fc4e0da0880f7505e00d72a6fd565fdaa053e60c334ae |
| `mimetypes/ox-type-archive-rar-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-rar-32-color.svg` | 274856bbd7cbd26d797aafe69acb58b30b063d31d7b892f7d23e550c86465e7d |
| `mimetypes/ox-type-archive-rar-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-rar-48-color.svg` | 623fce870bfd5936256e1fdfb123b849b2ffa0d8e10f3861886960e6cce306be |
| `mimetypes/ox-type-archive-tar-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tar-32-color.svg` | 18bbc06543f281dc7f93c592db9f0da4491771743f7e5588fede97c1300de4f7 |
| `mimetypes/ox-type-archive-tar-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tar-48-color.svg` | bc25d5da7b49f72b903cd41b69b1c2064b9af03b1e10aec338f5cd805bc303ad |
| `mimetypes/ox-type-archive-tbz2-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tbz2-32-color.svg` | 445ce9c529ad8f4913f5adc69cca030981fc66e5362e7d59a38298cb90513b42 |
| `mimetypes/ox-type-archive-tbz2-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tbz2-48-color.svg` | c5d4647e9987a338839acb0c29410bb13e39540e92da54456e3216ede24a085c |
| `mimetypes/ox-type-archive-tgz-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tgz-32-color.svg` | 1a297ba7b04d2599b2a44b4a318f6f835d16189f0cbc4ebc30a05e2a7cb85e9b |
| `mimetypes/ox-type-archive-tgz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tgz-48-color.svg` | db3014b8d9f8a7f7bf3a900f34650e35b63fce37c135114b494c35fac5d5db84 |
| `mimetypes/ox-type-archive-txz-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-txz-32-color.svg` | ee8b160536e02f56586cac46918ace67fe4351e038b2d4e8d628a44b69375e6b |
| `mimetypes/ox-type-archive-txz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-txz-48-color.svg` | fe3489b74af15f19be1e43cdc2291535a2361e5c8aef59b0977a64c83d8b186b |
| `mimetypes/ox-type-archive-tzst-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tzst-32-color.svg` | 848e7a7c398559527f78589c6f1ff4bafe58c20dd1b1acaade3c9ee47a661cd5 |
| `mimetypes/ox-type-archive-tzst-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tzst-48-color.svg` | 4fa5b60a08061cf9df3a66caab0cd5283525e756a17b815e1d618d61b5b42559 |
| `mimetypes/ox-type-archive-xz-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-xz-32-color.svg` | 2ca833b8ae66eb062fa6fef70356695190379daecffe51b3befed1d88486d020 |
| `mimetypes/ox-type-archive-xz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-xz-48-color.svg` | def5ab2875276ae035dd1c4cb3a28c32e8ae28cb946dcb86fefaad1e57f55534 |
| `mimetypes/ox-type-archive-zst-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-zst-32-color.svg` | 3a4d8faa0e5cc989eb771b9d3596a7a5c1b43525bedffd3ce749645896098d98 |
| `mimetypes/ox-type-archive-zst-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-zst-48-color.svg` | 62e8949eb1e2fa0a8d43583efc1a11501d297040987040253f8dcc690805dcb2 |
| `mimetypes/ox-type-calendar-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-calendar-20-color.svg` | 3c5b7c3147c438f0aa70a8d79df3760fd08c04ee8d75095e1ec59069f9c59d37 |
| `mimetypes/ox-type-calendar-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-calendar-32-color.svg` | 3b429db47dd8119c6261dbf71f263f871f1a6368b228cad964143d2cdc911d9e |
| `mimetypes/ox-type-calendar-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-calendar-48-color.svg` | 0b60ffd79c6d411d7a1fbb5f448191eb39b425187fe2a6513b86c19944a400cc |
| `mimetypes/ox-type-certificate-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-certificate-20-color.svg` | d9df06265800a4a3dfe3cd2ae13d735c42c1233410a7a66f182ad1945516abf3 |
| `mimetypes/ox-type-certificate-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-certificate-32-color.svg` | 72f1a478575bf538a2fa5df1560c867f2bf29d44cc94c307e26ac796c6a300e2 |
| `mimetypes/ox-type-certificate-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-certificate-48-color.svg` | b68c880b0a876c0d901c1c294e6fa98541f606d579d5abd3c132e5210b1d6a80 |
| `mimetypes/ox-type-config-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-20-color.svg` | 4578189acc6a7e838956cc6894ac0e97081ef014c6815a41fca3545781e4698e |
| `mimetypes/ox-type-config-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-32-color.svg` | f7431061751ff2e6657363f79e2d3a9a2a87429b3fe5912f5e6abeb6b55e057d |
| `mimetypes/ox-type-config-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-48-color.svg` | ef9b1c1c71fefb6f3cb5c9763c2709610d2083169b48314c1990b75a4807649a |
| `mimetypes/ox-type-contact-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-contact-20-color.svg` | 705da60298e57001f48d9310b3b70a5fce4e6f971d31d04b4abb6a2de16c09a2 |
| `mimetypes/ox-type-contact-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-contact-32-color.svg` | 46f25caceb3aca6b9e08d7c09f54a7948145ee59f0367d7f40d4393e50336b17 |
| `mimetypes/ox-type-contact-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-contact-48-color.svg` | 49280616d0eb32e750faad4d4438c69bb06425dd794f5c93ebda036c413e1791 |
| `mimetypes/ox-type-database-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-database-20-color.svg` | 0920a62a56205e5d029bbcf1c0c4125eea64bf2ef820a6f3bc3c250f9fd26f53 |
| `mimetypes/ox-type-database-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-database-32-color.svg` | ec96c029c3cd241d321dae6463d382220cfa611f753ae7761219c5544bc898b1 |
| `mimetypes/ox-type-database-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-database-48-color.svg` | 78fa67ede1cf0c6c49a55445c0e427ffe5974933942d1260c22fb0cc9ffe9eed |
| `mimetypes/ox-type-design-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-20-color.svg` | cabc7c9fe4360de17b9c1ff343dbbd8cd553642593b6fbbb2062ddc9cc93d6d4 |
| `mimetypes/ox-type-design-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-32-color.svg` | 8f2061d6b67df37dcf015c9464c6e653b3242f2bcc0642a642e25bc9553fe060 |
| `mimetypes/ox-type-design-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-48-color.svg` | 2a51efe1d9a809e8ddf5646343d34277ca60ff865cd5ba4d843ed35aa2d604d2 |
| `mimetypes/ox-type-design-ai-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ai-20-color.svg` | fac6a7de2d29ea66ebc0e77a21d946a8c06cd1ccefd42e5a5d7f24e232e6d20a |
| `mimetypes/ox-type-design-ai-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ai-32-color.svg` | 9d27111620e62b78fbe4a87d9a132be40b004d1dd1582b16e848549a6fe9f9e5 |
| `mimetypes/ox-type-design-ai-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ai-48-color.svg` | 4bd2e2e57e8fb400248a547de68871cfd762487248d6d0fe257d8736ef9fd0e4 |
| `mimetypes/ox-type-design-ai-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ai-plain-32-color.svg` | 7f06629e3adbf5d8b11a1a17938863b53aec403ce66cbfc59d48c35bffdba1c7 |
| `mimetypes/ox-type-design-ai-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ai-plain-48-color.svg` | e6340e13bf49e036c2c4cadb681f6b8353fae0ee2cb9df60518f3b4b12b4e371 |
| `mimetypes/ox-type-design-eps-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-eps-20-color.svg` | 9b9fc8f409bca55d5ae44f42559b38eb3012713d0de7913c16fb60faea1aa6a6 |
| `mimetypes/ox-type-design-eps-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-eps-32-color.svg` | 84b985f1c46aef9618af240cd1616dcbd68327a7cbe804c8bcb47e30f598ba5b |
| `mimetypes/ox-type-design-eps-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-eps-48-color.svg` | 83340dbb6c816636ed1a16463e5920f556712e7929fc5e901840a5326147e303 |
| `mimetypes/ox-type-design-eps-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-eps-plain-32-color.svg` | 9f3929dc2e85341050c5490f499dd835a69416d7a005881c840f857445e80dd0 |
| `mimetypes/ox-type-design-eps-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-eps-plain-48-color.svg` | 38fc4d8459aaaf70cffe329d38cf6793ebcccedfafca47fc21bc90c6c7948b90 |
| `mimetypes/ox-type-design-indd-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-indd-20-color.svg` | 86842216eae16c739b594ba329ea0e8658ff00ec7178d2efe833a15049420ea5 |
| `mimetypes/ox-type-design-indd-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-indd-32-color.svg` | d25bd5a366f34834fb42e3d4973e8d6abe6b143479f932fc1d7bc0d760b22066 |
| `mimetypes/ox-type-design-indd-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-indd-48-color.svg` | 7689c445066ce857907d965cbc9571b085d751cdef8d89703eed9875b59dfa96 |
| `mimetypes/ox-type-design-indd-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-indd-plain-32-color.svg` | fe19df934c5582280ec20b4616abe5cd0fb76f869e43ab6b7fd1a357199fe908 |
| `mimetypes/ox-type-design-indd-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-indd-plain-48-color.svg` | d4343bf10fa3e68b046a6624d15d9a200c011ab7aadbfa5ffcec31cab240554f |
| `mimetypes/ox-type-design-kra-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-kra-20-color.svg` | d7724fef87a13d36ac737e13050ff3fb776794b95c68e70f9529ac194a7b1ff4 |
| `mimetypes/ox-type-design-kra-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-kra-32-color.svg` | 32d0326a10de8789ad4e5fe744a7806fc69eec7b6e2682843af3a3f9dc8ca943 |
| `mimetypes/ox-type-design-kra-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-kra-48-color.svg` | d00253b929b253023e08d2267177274c24038b752c6b348d1a18b65b7062be78 |
| `mimetypes/ox-type-design-kra-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-kra-plain-32-color.svg` | 9ea7008e4572b0fa4f6efec6246f191746814c6afaaf3be1ec13261113f2dd82 |
| `mimetypes/ox-type-design-kra-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-kra-plain-48-color.svg` | c6bd61f27a3511a700a02ab6177bd12999d439d1fde2f2f5bf0a93a8e65f1754 |
| `mimetypes/ox-type-design-ora-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ora-20-color.svg` | 7d384b5ba0f4d81a73cc3a526e951b47507721557b7506e84b3bbe407b95bfd3 |
| `mimetypes/ox-type-design-ora-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ora-32-color.svg` | d860b11ab0e4a2a5adc56a0027c2d81958969ca200d2e84d30f935af50fec297 |
| `mimetypes/ox-type-design-ora-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ora-48-color.svg` | cd71b7eeb6e7dd3a240d1b1932724b73b97078020287da1837372342bef52236 |
| `mimetypes/ox-type-design-ora-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ora-plain-32-color.svg` | a3e4ff73f7c10c59a875950ca3243aad60d5c6abcd448a759a91cf9affbc2a6b |
| `mimetypes/ox-type-design-ora-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-ora-plain-48-color.svg` | 9230450595ecf8281c0df47becc6205c343169ba2975b461d67443b3ef54cd68 |
| `mimetypes/ox-type-design-psd-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-psd-20-color.svg` | 5bfb56abb44c0584293b0b8a06c292202b30a13cc14b52e16849cf4f31508231 |
| `mimetypes/ox-type-design-psd-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-psd-32-color.svg` | 3f9481038d15e72629b436939583039bbb3e97121eb4bd91a28e021bc1acff79 |
| `mimetypes/ox-type-design-psd-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-psd-48-color.svg` | 6e288d73f16cbc03e0717a67d9aaa7ddcc073aee0a73f054cb3ed92a93749aad |
| `mimetypes/ox-type-design-psd-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-psd-plain-32-color.svg` | e5db4f928d7a9e00edabe2d490aafea14f4cf8c833c365f6089e42656c66364c |
| `mimetypes/ox-type-design-psd-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-psd-plain-48-color.svg` | fefe4fa2c31eb5ac20755be3731d117ab10e5245927171bc686ad074fcfdffcc |
| `mimetypes/ox-type-design-xcf-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-xcf-20-color.svg` | 161e8fb9ba1b271dadd400cd6c8df7bdc4b5a723166b02e6c4401bcec09628c4 |
| `mimetypes/ox-type-design-xcf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-xcf-32-color.svg` | 5cd85cd97b82de378b68bbda4aace364d086d27614b4ec59028bcffad5469cd4 |
| `mimetypes/ox-type-design-xcf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-xcf-48-color.svg` | e504dfa6a9c43ca642339103e2078637cf0a425a568293a9cebde7efb64acc1a |
| `mimetypes/ox-type-design-xcf-plain-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-xcf-plain-32-color.svg` | bf3f7a2ba01be2b510dc91f346a85b259aaf2757da4cec22bb5b7a3249301c36 |
| `mimetypes/ox-type-design-xcf-plain-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-design-xcf-plain-48-color.svg` | 25ffdb19ab8ab295ce4722a0ae46cdb496eabe568dc14b7ab52882b865603957 |
| `mimetypes/ox-type-disc-image-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-20-color.svg` | 9fdda1d923031a2a1f3405c985b388e985b90804f6779633191d28055909e735 |
| `mimetypes/ox-type-disc-image-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-32-color.svg` | cef68af428416b6c3819a73232b0707667e8ab38af52921dc0268ca29dd71831 |
| `mimetypes/ox-type-disc-image-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-48-color.svg` | 9a7487bd192b3f347cb2514c3eb0babe33e4bd7afa74f2b0394065c370527358 |
| `mimetypes/ox-type-disc-image-dmg-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-dmg-32-color.svg` | 474dcf83a8cd96aac0c3594deca0934ef36439a3a0372feb2144baa2406c4969 |
| `mimetypes/ox-type-disc-image-dmg-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-dmg-48-color.svg` | 0858e80a67ca1ac7affdd3c5951e6d238420c1c03e13cc1ff0433a05ebfda157 |
| `mimetypes/ox-type-disc-image-img-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-img-32-color.svg` | 209d61e06894a6f751ca6df02da3183198f1ef92455b7b62734645c9b895c88c |
| `mimetypes/ox-type-disc-image-img-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-img-48-color.svg` | 32839cb8d810ddb6feb53a7831f63183849114175cc8cfeb6948684a0659b511 |
| `mimetypes/ox-type-disc-image-iso-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-iso-32-color.svg` | 80e62b425999e4fc405bfd88fed3e9766f2ff8efcd06b76b48c5067d17e8e723 |
| `mimetypes/ox-type-disc-image-iso-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-iso-48-color.svg` | a7cc97b22ff0e4b33580f3b7e984d172f2cfdd7bea94b095acf7899738848051 |
| `mimetypes/ox-type-disc-image-qcow-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-qcow-48-color.svg` | 36207e33bbdd8ac51af59113fcf29ece1e8dd38ee1d57d99d6fa6ce020bdf3c5 |
| `mimetypes/ox-type-disc-image-vdi-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-vdi-32-color.svg` | fbe9b34348752b5d7057959f366bb0781e4fdf1ab925b6f27f96261ce8606f9f |
| `mimetypes/ox-type-disc-image-vdi-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-vdi-48-color.svg` | 0321c1dfcf4069ab642c31318cf0d2bd97055d9e2c89c224943497c40e90b920 |
| `mimetypes/ox-type-disc-image-vhd-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-vhd-32-color.svg` | 435c6b1aa69912052da25ce41196eddfdcfdf13eeaf518906a11c68712c1c05c |
| `mimetypes/ox-type-disc-image-vhd-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-vhd-48-color.svg` | e054ae7cc46ea0c37daf1b167d36677f5eacafd30718d412420ad21e05ad3a5e |
| `mimetypes/ox-type-disc-image-vhdx-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-vhdx-48-color.svg` | 696155e3be07f343d99553b0e8d06d966d976c68e59bf983c6a808d61d5a669b |
| `mimetypes/ox-type-disc-image-vmdk-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-disc-image-vmdk-48-color.svg` | 61776166221388681f1d41af42a125bd6005538c1b53f553ad94c176011f45fc |
| `mimetypes/ox-type-ebook-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-ebook-20-color.svg` | 01eed1c8f13263db56ece0c53aac882aad00da4cf4827eb8857952ff21d6c3dc |
| `mimetypes/ox-type-ebook-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-ebook-32-color.svg` | cde00d32b2afb46eee4cdf79f3a91e10ca08e6bef2e7780f9651aba05a8a8670 |
| `mimetypes/ox-type-ebook-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-ebook-48-color.svg` | 13fc767060442ba65c8228dcfd55aee52d317090619f049f155ae291eeb46de1 |
| `mimetypes/ox-type-font-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-font-20-color.svg` | 1c0938ec3d822389789f3da8e20ae7f39af0427338e4c197f4292e74c529fd6a |
| `mimetypes/ox-type-font-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-font-32-color.svg` | e6477d7c71b311487f29e6f2aa07a8d85cb5e49a8d4e6e0dd4fee43c1f8fe8e9 |
| `mimetypes/ox-type-font-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-font-48-color.svg` | 511163c179cd6b80ae574f0fb704eff5478dc96d28c17f3704289769e7ea1f6c |
| `mimetypes/ox-type-mail-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-mail-20-color.svg` | c21e4c34c56e1bdedd818c1b6a63873381747d99b67d8d9a19ad25f494f604c4 |
| `mimetypes/ox-type-mail-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-mail-32-color.svg` | 9def2885671d27225325d16a03d32a4fd8cc1f2b4dec0592af190e4bdfd5a0b8 |
| `mimetypes/ox-type-mail-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-mail-48-color.svg` | 1221ad93a715473728f41aac31941b070f2150d5cb950f291e1c7cd4986a45b5 |
| `mimetypes/ox-type-package-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-package-20-color.svg` | 94ead3b60d10d87f29eb2717337b81a4a7fe1e36341e3a8db17a872c03ffe153 |
| `mimetypes/ox-type-package-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-package-32-color.svg` | 8391b9a751a2e80caa1cd11f417e332af2ce2911339a985201b506ab47d0ccd9 |
| `mimetypes/ox-type-package-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-package-48-color.svg` | a2b82f971a756a39e6c33abb094555ce5337cd72ecd0a66aede13c892bd1bd3a |
| `mimetypes/ox-type-pdf-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-pdf-20-color.svg` | df9fbab937f7a9bf834288ca5e84bbd306448857afd2e2f557651d0b91b014ab |
| `mimetypes/ox-type-pdf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-pdf-32-color.svg` | 6028978a005394a668a9b20fabd4841d2b8203ad2b939547ebb0d4635eb0626f |
| `mimetypes/ox-type-pdf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-pdf-48-color.svg` | 07687b0d8de2180a30d59620e95e19d475210daf502d2bc42bd993fccd8b6cee |
| `mimetypes/ox-type-pdf-pdf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-pdf-pdf-32-color.svg` | 43c770ca81ea352a7bceca833240e4feb0e7d61a8c50151aa054f77979b3953c |
| `mimetypes/ox-type-pdf-pdf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-pdf-pdf-48-color.svg` | 70376c937370a9a5604abe8392ff8be9aff1080f702b179fc62c6a474af507c3 |
| `mimetypes/ox-type-presentation-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-20-color.svg` | d8c5ac9873c9b7bff8e77a9c0bb309329fff6f28b35999f983980e8d455e9e22 |
| `mimetypes/ox-type-presentation-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-32-color.svg` | 8c266371aea8653f32047f6bd80fbc21b4f0a00a327f137c77e967163567c851 |
| `mimetypes/ox-type-presentation-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-48-color.svg` | 57d879c1a53f5f6c1ef268af8ac6b6c0461e91529a1d24e2ad87a47e720f04cc |
| `mimetypes/ox-type-presentation-odp-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-odp-32-color.svg` | f8e7ba936f1d5f6188367d12aed60c0848437f1bfb0912f71fb24fdc6518f948 |
| `mimetypes/ox-type-presentation-odp-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-odp-48-color.svg` | d4f76ac5f88f578682872a9152d73a5b3c990e7edabeb51f04722624d9c48e4f |
| `mimetypes/ox-type-presentation-ppt-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-ppt-32-color.svg` | 548239a23988a88923918264f6a0660513db54914e3e51e92e5132550e7179a5 |
| `mimetypes/ox-type-presentation-ppt-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-presentation-ppt-48-color.svg` | 72e9f6e33714988cb832a010882b56728ef76f52088c5f75a4db72c5ce6d8c2e |
| `mimetypes/ox-type-program-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-program-20-color.svg` | d00f941083c0ede41c801c108f56d5422934388fde0259a035f89e90f655714d |
| `mimetypes/ox-type-program-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-program-32-color.svg` | 1abbee10ba5972c38af19b01812cfbaaa95e5897861f143f9d92d8e1d301e868 |
| `mimetypes/ox-type-program-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-program-48-color.svg` | e489a34920fa71c1555ce83235836c49ac82cc2af94cdbf1c38ddc65988a8364 |
| `mimetypes/ox-type-script-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-20-color.svg` | 0b4142de9cda8525333c0cbe4f726985a1d859cca730d6a2a52b2c323b590c3e |
| `mimetypes/ox-type-script-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-32-color.svg` | 367ab00a82c9d56c2adbeb2eb29b494a1270f0e6b282dd436d6d5bee5bf40c50 |
| `mimetypes/ox-type-script-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-48-color.svg` | 9f78bdf3c4e43218148145c68c59b7046b4359ed5b0f97bc3c9ad64cbdb41f77 |
| `mimetypes/ox-type-shortcut-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-shortcut-20-color.svg` | 551a6e7ac8ea18012464d3ded65b6d161f4a357fbe2738723e88f36776c96770 |
| `mimetypes/ox-type-shortcut-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-shortcut-32-color.svg` | bd50adf1a4fe00f433ef89306bad869f240c49d2b5323225fb713fd9cd8cb01f |
| `mimetypes/ox-type-shortcut-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-shortcut-48-color.svg` | a6dacc068583dd3c41420a080f3c96bc5747c934815440fed197e6b4a8063dac |
| `mimetypes/ox-type-spreadsheet-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-20-color.svg` | 03e5db44d764295127724dc849eb75febc46ff493374cec38f551f7c00b3938b |
| `mimetypes/ox-type-spreadsheet-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-32-color.svg` | 7b44e80b0c3b95230b0cc742c48b0c493d46766f50d7430a2e47a760abb536fe |
| `mimetypes/ox-type-spreadsheet-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-48-color.svg` | 73ccf396391e83abb4b1b1ab24c929aa0eb56bcf2769630c138a6dfd937cbf6d |
| `mimetypes/ox-type-spreadsheet-csv-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-csv-32-color.svg` | 455ea024d85a3b57be564e3792bb25507001c7d2080cbf6fcc81f9a37fe8a7c4 |
| `mimetypes/ox-type-spreadsheet-csv-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-csv-48-color.svg` | 6bb4a2fba6465bd731eab8d7e90b3bdffcbc63c768172ba8ce5875175536e9da |
| `mimetypes/ox-type-spreadsheet-ods-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-ods-32-color.svg` | bf168d45caafb44fc1928f74695008b3d9fa5a0a879be6a274a456d19ec67d08 |
| `mimetypes/ox-type-spreadsheet-ods-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-ods-48-color.svg` | cd0793f421be11c2aa8217d416ba86acb06bca3b0338a881984ef0834a22c16c |
| `mimetypes/ox-type-spreadsheet-xls-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-xls-32-color.svg` | b2322a138a0683d7b8a6fa57a65047919122eae61e6d8bebc8e5ea7901216643 |
| `mimetypes/ox-type-spreadsheet-xls-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-spreadsheet-xls-48-color.svg` | ce3da16d0e557acefdecb4d5383b1f1baefd02049a94c49109372f03fd2dcfa6 |
| `mimetypes/ox-type-web-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-20-color.svg` | 80c830fd75dc4df6692a8d616e06b82f2f9d066273362b7cc5f0ae0d366de207 |
| `mimetypes/ox-type-web-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-32-color.svg` | 04cc653e0df17d1e19cd2ed6afabab61e7c6110fa3941c656d6bb3322ecb21da |
| `mimetypes/ox-type-web-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-48-color.svg` | 2cc667648021921d4f952cb5f572361ac87815eec1eae00d6cb5dfc70d1ade16 |
| `mimetypes/ox-type-word-processing-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-20-color.svg` | 2b7a11b30c62f6313d5c7598c58fb677284bfc814424b598168d386e09579f5d |
| `mimetypes/ox-type-word-processing-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-32-color.svg` | d6539682d0dc698dcca1ce1413e46e337d87caa72359cf6b6971668839136e95 |
| `mimetypes/ox-type-word-processing-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-48-color.svg` | dc99cc5036fa4ad09cfd618b18246e5aa615f5c4f567cc5eb01b1cd3dcdbc285 |
| `mimetypes/ox-type-word-processing-doc-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-doc-32-color.svg` | 601792b5ae855a592e0553b9535ba2e2185d97fe6dd0fdd36dc80ddd5c55578a |
| `mimetypes/ox-type-word-processing-doc-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-doc-48-color.svg` | fb45210ad6dabadfc9ba0cba868d9e7e94e2e013c990e0bdbcddfdc2d8ba3a5a |
| `mimetypes/ox-type-word-processing-odt-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-odt-32-color.svg` | 718809c74ad10db1e36549a9a0ca21e418e32f142604b96f99fc6a8dc68744b2 |
| `mimetypes/ox-type-word-processing-odt-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-odt-48-color.svg` | 65d816dd22f60b7e3957854ce5f698862bf8f3ad1e641261b698d6da5e2dcb24 |
| `mimetypes/ox-type-word-processing-rtf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-rtf-32-color.svg` | 2bb5df2a6e2766a1a7244d38cba53256c731dfb0b12d3c975b7566bcd8a75be2 |
| `mimetypes/ox-type-word-processing-rtf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-rtf-48-color.svg` | cca1ab6c9f4408731c40f1f38d067b71a2e68edb2fbb8781505e3063b6c4c3ef |
| `mimetypes/ox-code-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/code_20_color.svg` | 67ccde98fd9e13659526f6a1bc34b9da75aeec62f383c245982fec2485a2f354 |
| `mimetypes/ox-code-24-color.svg` | Fluent UI System Icons 1.1.343 | `icons/code_24_color.svg` | b3b2f8ab097efd98de249f1a3878fb71d4b76b5fc8005823c62733d8ac80c7e1 |
| `mimetypes/ox-document-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_20_color.svg` | 0cb9dc43eb3d8035cfae7cc231846a1d534fbe3b205218514551b3e307339bb7 |
| `mimetypes/ox-document-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_32_color.svg` | 9a221f4e3a7d4eadeb1246738d112f603b7b4a3fe51c3c0c4aa26fa4c1efd6e5 |
| `mimetypes/ox-document-48-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_48_color.svg` | 1fae3603f9a4455a56dab69ef95c7e56b8960e96a5f392d6f09b48f17e808f59 |
| `mimetypes/ox-document-text-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_text_20_color.svg` | ad4ebf18e4821533f0b344d0285d0476be70defb2fb92522cf03954da80bcacf |
| `mimetypes/ox-document-text-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_text_32_color.svg` | b8e540e01c44f222f9548a698ddc0c7747d2a22875aa5e7c0b2e4404a2b9a3d4 |
| `mimetypes/ox-document-text-48-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_text_48_color.svg` | 2f24ece3d9297b3a3af63aefa649f0f6c884f3d155d580b6d5b0ab48908a56a1 |
| `mimetypes/ox-headphones-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/headphones_20_color.svg` | c483604d4aef17cfa21bc3817b4cb42e5ac0802292e4553b4947039330cba267 |
| `mimetypes/ox-headphones-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/headphones_32_color.svg` | 68efdfb61c052e96a965c22684fb4c65bd1d8e42d726853c7a09e95e6e0916ba |
| `mimetypes/ox-headphones-48-color.svg` | Fluent UI System Icons 1.1.343 | `icons/headphones_48_color.svg` | 097c85b072ca3d2eefe75ea25b78bcee05d8b533c2da75d9a7751786e3f7d7c6 |
| `mimetypes/ox-image-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/image_20_color.svg` | 90f913d66f42c521156d20605239ef17eb928917745eff1543fcc5086a06189f |
| `mimetypes/ox-image-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/image_32_color.svg` | 0f90593b22e8abfe427f7f60a797c9dfc038fa272898238b2fef0b85bd944988 |
| `mimetypes/ox-image-48-color.svg` | Fluent UI System Icons 1.1.343 | `icons/image_48_color.svg` | 094d17f2c293ab9fdc104f57d258c4500366659012c1fa977dfb69be9779ef0e |
| `mimetypes/ox-video-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/video_20_color.svg` | 35229cc6d92621f9d26137be6af04e88430ac1207f1f18ea6361f7374a8ab630 |
| `mimetypes/ox-video-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/video_32_color.svg` | 912cc61ef867de0a02b09a1342e55249db7d29b3287af0700619b3917bcd9873 |
| `mimetypes/ox-video-48-color.svg` | Fluent UI System Icons 1.1.343 | `icons/video_48_color.svg` | bb04990432790ab4281e5e423ddf2f69df3b7a752a50459fc1291e5664e81f90 |
| `places/ox-arrow-download-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_download_20_regular.svg` | cc965b2de3fca74d76e48d93fb2a2c68756e1fab748bb06de904a8e17ca4e5c2 |
| `places/ox-desktop-20-color.svg` | OpenXplorer, original | `native/icon-sources/desktop-color.svg` | 7c2bd85422c0628ed36648ad330ab814bc2120048a5ad1d41b4bc36f39108987 |
| `places/ox-desktop-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/desktop_20_regular.svg` | 941d16c07f8f5468d0e2461710b7806affd20e6604f9be15374548370bcdd9e1 |
| `places/ox-document-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_20_regular.svg` | 5f5416510d8a774d427a05e8102dd878aa7317478644480a57a9ab50a1104650 |
| `places/ox-downloads-20-color.svg` | OpenXplorer, original | `native/icon-sources/downloads-color.svg` | a69cddb8f68dd91e96899dc50b751a752ddba34dccf3afe7db1b36fc2bd045e8 |
| `places/ox-file-folder-flat.svg` | Fluent Emoji 1ffb34c | `assets/File folder/Flat/file_folder_flat.svg` | 870727aa9758f76359181c035456aba47e87d622a619a0ee80fb60b40070fbd1 |
| `places/ox-folder-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/folder_20_regular.svg` | d144cc84fe8997e44aede97843ba009454b5302e9d9827e01c6540e8eef4aaa8 |
| `places/ox-home-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/home_20_color.svg` | f62b136745de85ab987f20bb67e3345f6a31471aa07a39eb3784cee38c4f7d78 |
| `places/ox-home-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/home_20_regular.svg` | dac78c102bf3fbd572d213673fc45c4cee38208fd80d42a12fc34ae94016b069 |
| `places/ox-image-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/image_20_regular.svg` | 0e57f2cad97fe254f56e0997f877e1bb902efc9e2fc9b14f2091d1ce7301226c |
| `places/ox-laptop-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/laptop_20_color.svg` | d7bbbd4574260377c79510f6b4a09540a24774344cda9c23dc27cf15abb6c728 |
| `places/ox-music-20-color.svg` | OpenXplorer, original | `native/icon-sources/music-color.svg` | e1fe5b7917012ece994712cd00e1a27f33a0d00868252176062262ea99e0d22a |
| `places/ox-music-note-2-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/music_note_2_20_regular.svg` | e23841dcf78e78a5b5f624ab8cd702836e485a21216ba8e5058265f1f3522c69 |
| `places/ox-network-20-color.svg` | OpenXplorer, original | `native/icon-sources/network-color.svg` | 0e44b20700686cc485b1facd578d17d4713920bc290c25876659e40fd44e8232 |
| `places/ox-organization-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/organization_20_regular.svg` | b996c1ee7354c2b5bbed026cf8cb6e51298876381954cfb2d63372f1719937bd |
| `places/ox-video-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/video_20_regular.svg` | 0d08b2e62ce110c379e9f726a954a81f8ee8eeb279d60e2eae4ebcea8a025365 |
| `status/ox-clock-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/clock_20_regular.svg` | fd5202fb96544171c260e8541138dfb49c29a7db3c1801cdc5a15333f673e067 |
| `status/ox-dismiss-circle-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/dismiss_circle_32_color.svg` | 46205ce332b27341fd4396e1f93c82f74914ecd3c10ff40d2e629c505c2a7f37 |
| `status/ox-info-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/info_20_regular.svg` | b2171313057fcd3cffca9c20cf905a05977e63eebe5275bab4371b1f0d4a1ff8 |
| `status/ox-shield-lock-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/shield_lock_20_regular.svg` | 1ee2491675efa4f0882313130035a5ae4bcf7b3a0634fe33f60ddf30390dbc2b |
| `status/ox-star-20-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/star_20_filled.svg` | cc9978158a2dc62250a2321e1ba54d6f96108e3ec739eef52ed48c628604cbac |
| `status/ox-star-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/star_20_regular.svg` | ed9f5a8c58c4a2b0f240467fe5f63d5849425004971214bee6ba8afbced27e7d |
| `status/ox-warning-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/warning_32_color.svg` | d8013191359f101085880ce06483b8e660ad96b37360ef9c5bc25bd37ce368d9 |
| `status/ox-weather-moon-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/weather_moon_20_regular.svg` | b2d3062ea927710445bb892b35988e106978fc57fe37ede9cf37549eb0d58cd7 |
| `status/ox-weather-sunny-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/weather_sunny_20_regular.svg` | 488eef0eb62101ae3350dc2ae0c8ca77f4caacdcd56946dd0b503e63940b9b02 |
