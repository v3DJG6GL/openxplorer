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
draws in colour). Added on 2026-11-17, also awaiting the owner's review: `dismiss_circle_32_color` (the error icon of the message box that says a typed address was not found, the red circle Windows 11's File Explorer error box shows). Added on 2026-11-23, also awaiting the owner's review: `cloud_20_regular` (Google Drive and OneDrive drives, as Windows 11 draws OneDrive). Added on 2026-12-02, also awaiting the owner's review, for Windows 11's two-tone command glyphs: `desktop_16_regular` (Large icons and the View button in Large icons), `text_description_ltr_20_regular` (Details), `expand_up_right_20_regular` (Show more options), `panel_right_20_filled` (the open Details pane), `pin_off_20_regular` (Unpin) and `pin_16_filled` (a pinned item). Added on 2026-12-02, also awaiting the owner's review: `caret_up_12_filled` and `caret_down_12_filled` (Gallery's date scrubber). Added on 2026-12-02, also awaiting the owner's review: `globe_desktop_20_regular` (Network and servers in the address bar). Added on 2026-12-02, also awaiting the owner's review: `filter_20_regular` (Home's Filter). Added on 2026-12-08, also awaiting the owner's review: `branch_20_regular` (the Git branch in the status bar, shown only while Settings › Files & folders › "Show Git status and branch in repositories" is on). Added on 2026-12-08, also awaiting the owner's review: `tag_20_regular` (colour tags: the item menu's Tags and the navigation pane's Tags). Added on 2026-12-08, also awaiting the owner's review: `home_20_color` and `laptop_20_color`, which with the bundled `image_20_color`, `document_20_color` and `video_20_color` draw Home, Gallery, This PC and the standard folders in colour in the navigation pane and on tabs, as Windows 11 File Explorer draws them (issue #526). Added on 2026-12-21, also awaiting the owner's review, for Quick preview's controls bar (#43): `play_20_regular`, `pause_20_regular`, `skip_back_10_20_regular`, `skip_forward_10_20_regular` (play, pause, back and forward 10 seconds), `speaker_2_20_regular` and `speaker_mute_20_regular` (Volume), `book_open_20_regular` (Two pages), `text_wrap_20_regular` (Wrap lines), `full_screen_maximize_20_regular` and `full_screen_minimize_20_regular` (Fill window and Exit fill window), `pin_12_regular` and `pin_12_filled` (the bars' pins). Added on 2026-12-21, also awaiting the owner's review, for Quick preview's filmstrip (#42): `filmstrip_20_regular` (Show or hide the filmstrip) and `play_12_filled` (the play mark on a video's or a song's tile). Added on 2026-12-22 for the list of an archive's contents in previews (#93), as on its approved mockup: `arrow_up_16_regular` (Up), `info_16_regular` (the note at the list's end) and `lock_closed_16_regular` (a password-protected file). Added on 2026-12-22 for formatted Markdown previews (#112), as on their approved mockup: `checkbox_unchecked_20_regular` (a task still to do; `checkbox_checked_20_regular` and `markdown_20_regular`, bundled before, show a task done and the Markdown button). Undo, Redo and Pin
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

The eight icons `ox-fit-…-symbolic.svg` (Fit width and Fit page for upright
and for wide pages, in Quick preview's bar and the panes' pill, issue #64)
are original icons too, drawn for OpenXplorer on Fluent's 20 px and 16 px
grids, under the project's licence. Fluent's `document_width_20_regular` was
too fine to read at these sizes, and Fluent has no counterpart for the
height. The owner chose them on 2026-12-21. Their drawings are in
`native/icon-sources/`, and each file here is what
`native/tools/expand_icon_strokes.py` writes for its drawing.
**Built from Fluent, the file types:** the 354 `mimetypes/ox-type-*` files
that the table below lists as "OpenXplorer, from Fluent UI System Icons
1.1.348" or, for the ZIP folder, "OpenXplorer, from Fluent Emoji 1ffb34c"
(text, source code, programs, scripts, shortcuts, PDFs, word-processing documents,
spreadsheets, presentations, design files, web pages, fonts, disc images,
settings and system files, installer packages, archives,
e-books, calendars, contacts, e-mail, certificates and keys, databases and
3D models, with a picture for each common format of a family) give every
common file type a picture of its own, as in Windows 11 File Explorer
(owner, 2026-12-20). The build writes their rows below. They are not upstream files but are
built from them by `native/tools/build_file_type_icons.py`: Fluent's colour
document page (`document_20_color`, `document_32_color` and
`document_48_color` of `@fluentui/svg-icons` 1.1.348, each size its own
design) with its colours changed to the type's, and a white Fluent
`_filled` glyph on it, scaled, as Fluent's own `document_text` icons carry
their lines (the archives' zipper and the braces of JSON and TOML are drawn
there, as Fluent has no such glyphs). The ZIP archives' five pictures are instead the bundled Fluent Emoji folder
(`places/ox-file-folder-flat.svg`) with a zipper drawn on it. A picture that names one format, such as "PDF", "DOC", "ODS",
"PSD", "JSON", "7Z" or "ISO", carries the name in capitals at 32 and 48 pixels, set in Selawik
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
that make them (owner, 2026-12-20), and the languages the colours their
communities use (owner, 2026-12-22). Each file here is its copy in
`native/icon-sources/file-types/`, byte for byte. They are under the
project's licence (AGPL-3.0-only) with Microsoft's MIT notice for the
Fluent parts (`licenses/Fluent-UI-System-Icons-MIT.txt`, and
`licenses/Fluent-Emoji-MIT.txt` for the ZIP folder).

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
| `actions/ox-book-open-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/book_open_20_regular.svg` | 507dc85fa9e68122daf9e77bb1a4ab8faf40358328d5978ffa2578dbb73aea2c |
| `actions/ox-braces-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/braces_20_regular.svg` | 831e9dbe8a711887b0212ccaedca58056f72121d16a8c0fc2b7061dac770d29b |
| `actions/ox-caret-down-12-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/caret_down_12_filled.svg` | 26774cdc489e3ab64ae72701ecaa7de73640965a38dc23e97cf78370dc9c7512 |
| `actions/ox-caret-up-12-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/caret_up_12_filled.svg` | d24095127826b731be88cdfb190de14998d6c8447b516c46b2b9ecb198ffccb6 |
| `actions/ox-checkbox-checked-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/checkbox_checked_20_regular.svg` | e283886c405bba6ffc78d236a38e211360e7d02b16e446d2eba71e9f8697bcc3 |
| `actions/ox-checkbox-unchecked-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/checkbox_unchecked_20_regular.svg` | 6732bac4e4c65055a7e800c2a14f14a337f18ede5e91fd7588394b3da5c78517 |
| `actions/ox-checkmark-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/checkmark_20_regular.svg` | 9ad90a13e5d3dd6309544d09a14817b7e609015db6e6c60ecd44ef120d2b3470 |
| `actions/ox-chevron-double-left-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_double_left_16_regular.svg` | 9bb0f038fd84313dce771fdcd12500fb54bed2dc4e94916b5101a8e0d7a3b10c |
| `actions/ox-chevron-double-right-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_double_right_16_regular.svg` | 67f59dacb708a2662ffedef5c63e360e08ec225af5959ca87a9ca0cfc862c2ba |
| `actions/ox-chevron-down-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_down_16_regular.svg` | 33efa668d236d70a945c00cbbd3fda019994794a5b5a2e17f5e66aac19abd199 |
| `actions/ox-chevron-down-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_down_20_regular.svg` | 2584741754fe0e27641d7423ff96e675167119889fbc1e5129516973cbfb136a |
| `actions/ox-chevron-left-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_left_16_regular.svg` | 51d4eeb4a620aec50aa0aed834830f5d7e035203c0cf15f87cf11a8e76f56bab |
| `actions/ox-chevron-right-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/chevron_right_16_regular.svg` | 44acaeb0e0f9c84a14c7ad635e9d11424e524a4f1b140893281e2329e94767ab |
| `actions/ox-arrow-maximize-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_maximize_16_regular.svg` | f0ad4d9d78087fb725dd1758e5755f3b93fdc783b43bb6143521525511ff8029 |
| `actions/ox-arrow-up-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/arrow_up_16_regular.svg` | ae35dbc99cc622f3b20d5abfe31f7eb95f4f9e70de16087fdaccfb1592552a86 |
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
| `actions/ox-document-fit-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_fit_16_regular.svg` | 90f931a28e66e1c2679e96cd8d5a17ae4798cbffd6c18fbb2596bd2fb8978aa9 |
| `actions/ox-document-fit-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_fit_20_regular.svg` | f4b804eace0cab05da08971716d11ac242b3fc0740b135996e2b6ee70e64bccd |
| `actions/ox-document-text-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/document_text_20_regular.svg` | 4c1e89ff1d85152da67997db13c68af58a9b930de199e9a91922aa7b6a8dc7cb |
| `actions/ox-expand-up-right-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/expand_up_right_20_regular.svg` | 48f82a281fa2d754b3d5a28485db054c6eb75ba8154bc4580e7db4f94dae279f |
| `actions/ox-eye-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/eye_20_regular.svg` | 453fff6c012ee96342c6de537404ee2927f4b6f40515c26dca890eb2f3b36327 |
| `actions/ox-filmstrip-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/filmstrip_20_regular.svg` | 8f27ffd6618ae67faeeda8aef5d0f84a46c2d588b16d9b3b674566c076f6d2af |
| `actions/ox-filter-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/filter_20_regular.svg` | f3a36ac80135c010c83a1360e89b40a7df9f30fe3aac6dd64d8a17d5f2ddde6f |
| `actions/ox-fit-page-landscape-16-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-page-landscape-16.svg` | 8a373f3951517b9daf9eb21528c107e3d00686aa8efca0d00aa3bca1d5963d65 |
| `actions/ox-fit-page-landscape-20-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-page-landscape-20.svg` | 59b4cdf9c3895f132f20be9a08ed4186c4e40cee86d49c0e3aa50464ff6de20c |
| `actions/ox-fit-page-portrait-16-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-page-portrait-16.svg` | fd294584106fec981065e75778ab2099867504b48da0a2c24bcf9312e39043cf |
| `actions/ox-fit-page-portrait-20-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-page-portrait-20.svg` | 02c9f28b1dce4f228e5ad4b4e792c50c49218a3bb49907d014107e41d7db8000 |
| `actions/ox-fit-width-landscape-16-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-width-landscape-16.svg` | f888ace6c748e63802a7ff6bdbc0804df779bb499bd2ca5d858d2cface6cd56e |
| `actions/ox-fit-width-landscape-20-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-width-landscape-20.svg` | a526f852d882995f7f46c5083e0804d72abf2e2560a3faac421e9a619b4adab4 |
| `actions/ox-fit-width-portrait-16-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-width-portrait-16.svg` | ea05ec7d5fb2346ffbe999d4cdf8f7682990945ac1d7331b39d12126472789c9 |
| `actions/ox-fit-width-portrait-20-symbolic.svg` | OpenXplorer | `native/icon-sources/fit-width-portrait-20.svg` | 497d3d1466879743da5597c8a9831f98c4452cd49bba4be25574e61f4747c22f |
| `actions/ox-folder-add-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/folder_add_20_regular.svg` | ce74be6268ef151cc9accc0452df91f8164c3f8389c14fa7473a66fd15389661 |
| `actions/ox-full-screen-maximize-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/full_screen_maximize_20_regular.svg` | 2210ec089c44f42c1fb77a0d4939a2cdb073d65351ae6370b5f6ecacf29857e3 |
| `actions/ox-full-screen-minimize-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/full_screen_minimize_20_regular.svg` | 1249f4d672b8932e8e4089969da5fb78fff0edffb89ac97ce4db81e153d44bc5 |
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
| `actions/ox-page-fit-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/page_fit_16_regular.svg` | dfb4a684d4784feb6534967a64f8d366561b608a4c5d0b060ed9b8fb01a29cdb |
| `actions/ox-page-fit-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/page_fit_20_regular.svg` | ce95bc9b2b575d4d3ea70d700de0d0ce692e158d8e931b97bf5ee8c243741704 |
| `actions/ox-paint-brush-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/paint_brush_20_regular.svg` | 208ec8628a886146383d3a520f1beff702d3b904cd9eabe2152570b6e8d172a0 |
| `actions/ox-panel-left-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_left_20_regular.svg` | f31a8664092ca1bfb4fdb6809c936ab3e4109063641f8548f013bbe869a65461 |
| `actions/ox-panel-right-20-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_right_20_filled.svg` | 28875c271d601329cced271ccd878d075e87e9ff580c12bd2c1526cae5b45e82 |
| `actions/ox-panel-right-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_right_20_regular.svg` | a4830810b33a540cc4e7d78a355b7bafbe43f1893e344efd3961589c91a59625 |
| `actions/ox-panel-right-gallery-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/panel_right_gallery_20_regular.svg` | 97f8ee2e1e8ecc0be7cb7ee9293a4087213266b2ea5873e6a4d28527ea445ce5 |
| `actions/ox-pause-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pause_16_regular.svg` | f7dca0915417f45c18b04d0cef2f70138d8a3670117d9a651bd080d7359ca410 |
| `actions/ox-pause-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pause_20_regular.svg` | 0a144a13786d586c21f51f0efe798060ce29710feccad543ed13ea064f9e8eb5 |
| `actions/ox-pin-off-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_off_20_regular.svg` | c0bcf5dba65ac16d27a2afc3d16fc29925e9b39b5a81b1c942c6c9491fac6e37 |
| `actions/ox-play-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/play_16_regular.svg` | 14deab264d598f2942eb0c7df63f7fc5e51a9ee0f5347408e9b385344143c1db |
| `actions/ox-play-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/play_20_regular.svg` | a70e85cb0889d75b42b9d72cb7de2aedf408b4377d5bc10583b1d5edcaec9bdd |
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
| `actions/ox-skip-back-10-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/skip_back_10_20_regular.svg` | 4bc3fea65785bb82a12e090ff306881642f6028d252d29f3e6ee5fb948ff67ef |
| `actions/ox-skip-forward-10-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/skip_forward_10_20_regular.svg` | bbcaaf745c51a0078d6bcc8b037f71b5782ba56af7430fc3e67dab1c9177df60 |
| `actions/ox-speaker-2-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/speaker_2_20_regular.svg` | 4459a050705f33030b6926ca627578509d504cb50aa14a9f278c07629b6c8fe0 |
| `actions/ox-speaker-mute-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/speaker_mute_20_regular.svg` | 57ff2d3019c1d8c3b4695899933ed99d9dd8816eab00d7caec92c7524cc2dc1c |
| `actions/ox-square-multiple-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/square_multiple_20_regular.svg` | de601d733420494510b8129cc413f76463435f7366a727faefde9b9e9a457a9f |
| `actions/ox-tag-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/tag_20_regular.svg` | e89c24a59eac7dde64f14e2533c2e95e829cf73c1e6ea7e83b06ea653a58e37a |
| `actions/ox-subtract-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/subtract_20_regular.svg` | a724aae5ef54510875cf0b1dda4b49e6bb39dcb9f44dad450cdb1f64d5feb85b |
| `actions/ox-table-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/table_20_regular.svg` | 01abb91aad998f162fd39dd5989844c43afd428597b9824dcb7ba1e2cd965572 |
| `actions/ox-text-bullet-list-ltr-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_bullet_list_ltr_20_regular.svg` | e3e8e7fc40d3b9a39d731dc8c6886551d489329f792df8f20c80ffed78f3bcee |
| `actions/ox-text-column-two-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_column_two_20_regular.svg` | 8b692956fd7b4e8a1cb26ec17fe0cd1d5976914752e673d8d1d08e205b34fcfd |
| `actions/ox-text-description-ltr-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_description_ltr_20_regular.svg` | 7904b6d64dd93af239031a18a1916fbbfeaab5db9f5250c80f4060b6a060106f |
| `actions/ox-text-wrap-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/text_wrap_20_regular.svg` | 79b1c01a038cc787bc9f7e7ad300c00d8a22465b145ec42164dd2a9d88772db3 |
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
| `emblems/ox-pin-12-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_12_filled.svg` | 0fca4a1cb87b5f21682f864067b358f039f2d61f67da5dbaa184fad8b68ffae8 |
| `emblems/ox-pin-12-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_12_regular.svg` | 0832a9ac2e84c775eefa2decf76b6a76d2fde6e2ab64db8934570a710fc0da44 |
| `emblems/ox-pin-16-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_16_filled.svg` | 1e9fc8cf55a9d40372e95d7a2bab6299606163497649eae2c337820504173ec7 |
| `emblems/ox-pin-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/pin_16_regular.svg` | 4294f30fef80b1ad90e746cb161321be97ff3ea40b4316812619624aab6a12a2 |
| `emblems/ox-play-12-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/play_12_filled.svg` | 16eb45aacbe097fdcaf1e5f47a18b3acc06e0b588bae69931a9d247bed214cbb |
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
| `mimetypes/ox-type-archive-tar-bz2-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tar-bz2-48-color.svg` | c3b2080fc2135cef29904601fbc94741e25de8774a8710237733336cc12802bb |
| `mimetypes/ox-type-archive-tar-gz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tar-gz-48-color.svg` | fe6de1065a88ddad0a3d003dc848fbd2ca4a73441be0e108b1294973238b7dd9 |
| `mimetypes/ox-type-archive-tar-xz-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tar-xz-48-color.svg` | 8bc21fb1c412505b971e622c330102b5dff4e8242bed87cf76b013d7cab63634 |
| `mimetypes/ox-type-archive-tar-zst-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-archive-tar-zst-48-color.svg` | 06d273f8ea5c9b85cc7a5b273886a884416fb7d3bd75dc62bc26a56d62caa46b |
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
| `mimetypes/ox-type-code-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-20-color.svg` | 853062e5f6a595b944363e672a9ce9b73d4ad819601e25e18f85e2e1d16eb5ad |
| `mimetypes/ox-type-code-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-32-color.svg` | 9474c7c6f15228442b7ab1671fd0ba9b2186be9d67c481826e9455c3c873379c |
| `mimetypes/ox-type-code-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-48-color.svg` | 4fa8bcee4c06a13178539284df9fbb20355b4d1ee19a27bfc2cbccbc134cef59 |
| `mimetypes/ox-type-code-c-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-20-color.svg` | a8b6cc9b656483cd8967aba527b69fa715a2ece8aafb54d9a7df77fe93750951 |
| `mimetypes/ox-type-code-c-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-32-color.svg` | ba513dae6189dea733a37f24f42bfafd564262cd29f8c9aaf9c7af56fc4eb554 |
| `mimetypes/ox-type-code-c-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-48-color.svg` | 4cdc19cd3bba33e12b3a360c807d434ca4c9c07605e79fae3f7ee9f583b8a02b |
| `mimetypes/ox-type-code-c-c-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-c-32-color.svg` | 35dc6532532f2d055c5b12ce24c235d783dffd86b80f59f5a28fa38be0faafc9 |
| `mimetypes/ox-type-code-c-c-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-c-48-color.svg` | 4939381e6b7e5b47aaf1e732f085838b2755ab4d8c2621ddbe41ed13f7c6bf9d |
| `mimetypes/ox-type-code-c-h-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-h-32-color.svg` | 40d366118588b075cea13273fe5d85aa09ca44861203a41a0e081b762abc6fa7 |
| `mimetypes/ox-type-code-c-h-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-c-h-48-color.svg` | e69947b4bcfa899af48f5d551866dbc72de92e854f08b00d9512abb6662620c6 |
| `mimetypes/ox-type-code-cpp-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-20-color.svg` | 55116d7be909bce25a5f763d4fd929aea5268a14649bc5a453bb1e8f296098d0 |
| `mimetypes/ox-type-code-cpp-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-32-color.svg` | 1d36562af0c2fdbb73ff06ad6221c5c54627da5da487866c0eb2dd2c6cb3a976 |
| `mimetypes/ox-type-code-cpp-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-48-color.svg` | cbb3a9a7d8c00c7f77aafd4eba87f3db80fdf78ff7e13bae4ff874d6daf36d4b |
| `mimetypes/ox-type-code-cpp-cpp-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-cpp-32-color.svg` | 45854a47e9432e14b6154e0b8aae183594a7ec5f2c101be30449a6ed049eb9bc |
| `mimetypes/ox-type-code-cpp-cpp-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-cpp-48-color.svg` | 4a674a00f1b5d75bbba834b36b448c443cca6a9e0bdcd620e3ec6baa09e46134 |
| `mimetypes/ox-type-code-cpp-hpp-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-hpp-32-color.svg` | 67b9efe081ecfe21460a6826c1fb6d0eb055b22ba689ccf8c8d8b07ac3d74f61 |
| `mimetypes/ox-type-code-cpp-hpp-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cpp-hpp-48-color.svg` | f2315fb606955a00c7a84a714d33603bf9e4f55a77daa6ef141296937ebeaa91 |
| `mimetypes/ox-type-code-cs-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cs-20-color.svg` | 58fd5551673548cd0d8647dd19ae257354c68eec7c88e859df218c29b2c88951 |
| `mimetypes/ox-type-code-cs-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cs-32-color.svg` | e4daf8022396af6f77a6aa58c0bba94163ccdb2a2f97776e307e176e25bb2487 |
| `mimetypes/ox-type-code-cs-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cs-48-color.svg` | c7eb2f845fb470b624fab79c7f4bdf59f55f0140a882821f2e43947a016caf8a |
| `mimetypes/ox-type-code-cs-csharp-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cs-csharp-32-color.svg` | 6ecd194474c04efabf9e2e3ae7791bcca6f83092cdad993ec6d236b2fc15471f |
| `mimetypes/ox-type-code-cs-csharp-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-cs-csharp-48-color.svg` | c14ea009b53fe98dc5a301fc2715cffa24e6ffc45fff55a6b38cd1f1ed117651 |
| `mimetypes/ox-type-code-css-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-css-20-color.svg` | d86a9fc4ad30afb0c00fca4f4353cfafc8576ff96bd591bc42cafee000a6c0f1 |
| `mimetypes/ox-type-code-css-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-css-32-color.svg` | 52174cb3ae30e20e458cd599b2994d1db1328332514110caa0296cc68f693fda |
| `mimetypes/ox-type-code-css-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-css-48-color.svg` | b3911aeda68870b3f9f110fa8729713cf6dcf1d9352cff55688d846bd777925a |
| `mimetypes/ox-type-code-css-css-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-css-css-32-color.svg` | 4a08e1f9fb8cbecf76ad2280b62eb02d7f9554452650a8a7faa3f2c5f1307d01 |
| `mimetypes/ox-type-code-css-css-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-css-css-48-color.svg` | bbd7047f560fea2390b48134a57a6b055a2915c18f29e844f601df49862676b7 |
| `mimetypes/ox-type-code-go-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-go-20-color.svg` | d89a00944ca72ded25d3c156a71099570947eea18a0a83639a7f8a3478cb08e7 |
| `mimetypes/ox-type-code-go-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-go-32-color.svg` | c454c893576f642b4417e6c708593af7e45f09f837c812166d91e0313a3ef3a8 |
| `mimetypes/ox-type-code-go-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-go-48-color.svg` | 8aaeeab42feeafe0c262cc1f5b55d6245953c886498430f500654c3cd3c0069c |
| `mimetypes/ox-type-code-go-go-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-go-go-32-color.svg` | 665727084edbff304b0682e1f425d41fc20a37104f2618bbc1a2cf71c235d05f |
| `mimetypes/ox-type-code-go-go-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-go-go-48-color.svg` | 385337ef4c590216c0b9b6df821cbff2ed74e4bc12dd08986e8d3b1fca5ee1f2 |
| `mimetypes/ox-type-code-java-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-java-20-color.svg` | 1faf91f07237ac005f1c22ab81f0c87358698b1378789e34184ee0f6c6076dde |
| `mimetypes/ox-type-code-java-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-java-32-color.svg` | fae2244ae4dff8841747c4d6783567d9bf601f19edf6334892960a79ace7ab9f |
| `mimetypes/ox-type-code-java-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-java-48-color.svg` | 5cf4c21e1f551bff828e7489d0e31ee8bac3c9975f435c5b071e1ee98cddc24b |
| `mimetypes/ox-type-code-java-java-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-java-java-32-color.svg` | 8897cc8647357bb31b62a2a73bcf02f5f56ed90ddb095756a5216a18b2852038 |
| `mimetypes/ox-type-code-java-java-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-java-java-48-color.svg` | 7282da8605592032a9a78e43bd20267dfea425a2d5ab2e133b068f809b001d8b |
| `mimetypes/ox-type-code-js-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-20-color.svg` | 78c55be3dbecc110b9d2d9cda021f8f951af1695a5974f2b2db54abfc3b87d86 |
| `mimetypes/ox-type-code-js-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-32-color.svg` | 1fc7d4fcea4e499ae561cad2275e6dea56a4a2cc3a0163084f1855cfa833770e |
| `mimetypes/ox-type-code-js-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-48-color.svg` | 1caeefba369b924da26223530ebbade3a3f06046a983016847d0bbcb58d1b29a |
| `mimetypes/ox-type-code-js-js-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-js-32-color.svg` | b9b734eb8d34356432d44950984f25d18b8cba552690d3d29ecbaa1df2ae69d5 |
| `mimetypes/ox-type-code-js-js-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-js-48-color.svg` | 5a0fd50b85bfa5a8d5480a00fe7dbc18fb6595792314bedb3793faaaf44d2e65 |
| `mimetypes/ox-type-code-js-jsx-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-jsx-32-color.svg` | 6f5a194adc98afdb7480b3b8f4948cfbc06379243f1017a34df5b84634651eff |
| `mimetypes/ox-type-code-js-jsx-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-js-jsx-48-color.svg` | b8ffd3b014ef5d3f3eca3de5158b6b71e220e6ead5121e82f9ee9dae4bd98100 |
| `mimetypes/ox-type-code-json-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-json-20-color.svg` | ad9f4e29334c5460a9f25a74281b00e19fc7db89cede2b8454396e7dc4f36477 |
| `mimetypes/ox-type-code-json-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-json-32-color.svg` | bb1ecac84073ca77cfac9f0f5f1a2a731f7a0aea0af34064f29b9e050fb5a72b |
| `mimetypes/ox-type-code-json-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-json-48-color.svg` | 1468c5b264ad9cf56e41f3f3f83bfde40f46acd9ced8db0244d2bd4a6f6bb021 |
| `mimetypes/ox-type-code-json-json-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-json-json-32-color.svg` | 0dfbbe307c265779b26224bb81e58568ba9f808aeb2520697162dff0797fa704 |
| `mimetypes/ox-type-code-json-json-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-json-json-48-color.svg` | fc40856f37c3a3f61ba51d2a232b997cd24be9b885ea58d057803cd4973eaad3 |
| `mimetypes/ox-type-code-kt-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-kt-20-color.svg` | 92daaee59943d11edcdc5bcc0bb26766f93c310e017bef3ad45aa0b9e9c10090 |
| `mimetypes/ox-type-code-kt-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-kt-32-color.svg` | 8bef288893df87a40df1d357a1417a479876c6f0b584b8d70cf4d9b2867ffb64 |
| `mimetypes/ox-type-code-kt-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-kt-48-color.svg` | bfc45bb102fef0fa33ac83f65f98a783a82d003f26be162ec49f0cf85bffde5e |
| `mimetypes/ox-type-code-kt-kt-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-kt-kt-32-color.svg` | 923c6fcc738ea47cbdb2f3a744ae9a5a4c29022929d5464979572f3fb175b5c4 |
| `mimetypes/ox-type-code-kt-kt-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-kt-kt-48-color.svg` | 6ee28f48c575f0469f9ff9357395d2b8cea4cf478caceed880be440f1f388fbb |
| `mimetypes/ox-type-code-less-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-less-20-color.svg` | c93331379d76e8a8cca6587fbfd3728547852820abc2fb0313e3d7bff5be88b0 |
| `mimetypes/ox-type-code-less-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-less-32-color.svg` | f9c19c99437c4726d541d892b7a675afa2ec76d97349c673c17e5d21558b4b48 |
| `mimetypes/ox-type-code-less-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-less-48-color.svg` | f596a24a11ab282ad73b88e0a1346511cd5594edfb15914e762d9be9f2aa7190 |
| `mimetypes/ox-type-code-less-less-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-less-less-32-color.svg` | 5b7d0cc27a1979fc8b2377dffb62b8cc48b0499b63626011392e23a3c2ef8e80 |
| `mimetypes/ox-type-code-less-less-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-less-less-48-color.svg` | f8513b0da8c8c2bc2e6c507d4929ec48a9afd48a0d012289afb85ac5604465c3 |
| `mimetypes/ox-type-code-lua-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-lua-20-color.svg` | e0feadbcdb4d993710d801b171ef766c5908496c7393651d60a538f1bb0b912b |
| `mimetypes/ox-type-code-lua-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-lua-32-color.svg` | 62ea04132ee538e1c65ee92727edc141b8046443931754e3708ced911f844cce |
| `mimetypes/ox-type-code-lua-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-lua-48-color.svg` | b0430aafe8070a1776b620af3d0668fd2d5ea0e5f57503f6c0f35dd5733a0c8c |
| `mimetypes/ox-type-code-lua-lua-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-lua-lua-32-color.svg` | ad306c87189e3bb62bbcc5aa7db85de891f030f29ab71fb6857595310454fa21 |
| `mimetypes/ox-type-code-lua-lua-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-lua-lua-48-color.svg` | b75d6543b59df2e8a5b25fa92ddebcba23df363c9396635ffafe6b07b07c84ee |
| `mimetypes/ox-type-code-php-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-php-20-color.svg` | 77c8ac471fbcf0d901a7c0c985ec83b3a820163b96a4fe86e506de9a40e5692d |
| `mimetypes/ox-type-code-php-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-php-32-color.svg` | 60994932626810c031d0e2179a100f5db1303726332d5f92972f28c899ef65e6 |
| `mimetypes/ox-type-code-php-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-php-48-color.svg` | 1e82a29a3d469553655a9576bd48c345e818d22913651c841107b4c64dc0ce78 |
| `mimetypes/ox-type-code-php-php-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-php-php-32-color.svg` | 5c52f322a5f78c77e678aae5614b2db5f3a964d0e5a43b12de9e1255cae5f08e |
| `mimetypes/ox-type-code-php-php-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-php-php-48-color.svg` | a1124264f385fdf6001d548961874f32c7320c888df7f4cdd5ed716abba4feaf |
| `mimetypes/ox-type-code-py-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-py-20-color.svg` | 8a872d14bf9107a1773d5b2d03818c82e59d7158d47ce3335ea33e28adc273c8 |
| `mimetypes/ox-type-code-py-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-py-32-color.svg` | 38561ab5524937af4d74c60abec1d2c7c9e7c494322f49df711a9073f0e224b7 |
| `mimetypes/ox-type-code-py-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-py-48-color.svg` | 490c633c281be0101af6f4adb7eb2e73bb9bf3ef841d070d734b20efbaef859f |
| `mimetypes/ox-type-code-py-py-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-py-py-32-color.svg` | d6a6aa947be8899f5ac51bd2d06ba3c450f7094d689c5544f5a6e9f40bf890d1 |
| `mimetypes/ox-type-code-py-py-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-py-py-48-color.svg` | 024e7be6bdbdbfb0151694effbd75d9e061d443491a5a23cc1fb3feaac8ac4cd |
| `mimetypes/ox-type-code-rb-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rb-20-color.svg` | 5623a895ce6b5ed59facf283d8f7e4b44c2da17aa7cfde1c730364be742e60d3 |
| `mimetypes/ox-type-code-rb-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rb-32-color.svg` | 6bb6846edb74430f7e80375dc4c5648b0f41d1b1bf0ab6064d8bcfd80ed85768 |
| `mimetypes/ox-type-code-rb-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rb-48-color.svg` | 3e702187e38847a386e289b4e7804a91e173ced1dbf8d3b7c0a247d83bbaf231 |
| `mimetypes/ox-type-code-rb-rb-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rb-rb-32-color.svg` | d700859fe67dae21abe7a97ff171db6f97e965f0d391599d44c82126959778f4 |
| `mimetypes/ox-type-code-rb-rb-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rb-rb-48-color.svg` | 7eadfebb185eba19660d2f81ecb13e31687b173d54fdaa35085f7b8b1217f702 |
| `mimetypes/ox-type-code-rs-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rs-20-color.svg` | 0b1832487d61c489e6ead9e7b00b3f4666622f515db3d7f576d0fa871e712e62 |
| `mimetypes/ox-type-code-rs-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rs-32-color.svg` | b79f2f58fb0d738b4529bb9129f7d1ac818638a9fa786dae779f6177d1e5cfdd |
| `mimetypes/ox-type-code-rs-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rs-48-color.svg` | f56ead0099b98717818917d2a1f8660da0a018769caee30cb4a4360144ffc12d |
| `mimetypes/ox-type-code-rs-rs-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rs-rs-32-color.svg` | 036c234025b06a6bdc56a08ee68c51a5ad0763675b770d49a75638e23a983202 |
| `mimetypes/ox-type-code-rs-rs-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-rs-rs-48-color.svg` | 9f18c55cabae2416e5d21cc2fcdc0d449ef53f8934f4bf38e0b9e900f6f5cfd6 |
| `mimetypes/ox-type-code-sass-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-20-color.svg` | 4de3233dc2d0e6b90efd8afc8a066cc532b42bafd48881821a057cea364e9589 |
| `mimetypes/ox-type-code-sass-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-32-color.svg` | 3604d8b1388fe356ba0289ca7da04396068d74c175f13314eec2f856de0beaa0 |
| `mimetypes/ox-type-code-sass-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-48-color.svg` | df369595d8a2153fdba1de3dab3d6a0782ee49d09b593c6be477848d7972c40f |
| `mimetypes/ox-type-code-sass-sass-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-sass-32-color.svg` | eca4853292f1096ab6aea14fb4654fdbd7d88a74d5d7d10a848bb91ff63079de |
| `mimetypes/ox-type-code-sass-sass-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-sass-48-color.svg` | 1d6afd196e52791de1caff116f5a27334e4da050ec96e4c75f0939668d92f6e5 |
| `mimetypes/ox-type-code-sass-scss-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-scss-32-color.svg` | 4cc0e7a6c64327c949c451e8c9c3d1d288596564d36370e39c748ba464c05389 |
| `mimetypes/ox-type-code-sass-scss-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sass-scss-48-color.svg` | 3ab78c4e962859fffabde4e0e5526d731ff8cecebdb2235b427a6ce2eeda58fb |
| `mimetypes/ox-type-code-sql-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sql-20-color.svg` | c9a0511f0fe1cf92b3233a6075649dff31a2fe05e7cc606fe0e08066c5769d37 |
| `mimetypes/ox-type-code-sql-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sql-32-color.svg` | 7e7593aa399600fc7c782b28a53321e32326713896406f281ab6b39b9613d003 |
| `mimetypes/ox-type-code-sql-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sql-48-color.svg` | 59eaebfb302a86dcd95ea203c625f079cd63d7e780a2fe716a184861bf6b3e7a |
| `mimetypes/ox-type-code-sql-sql-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sql-sql-32-color.svg` | 318b0069479fdfbdcd5fd9cb771d5ee27a488314ae0b667b3a06ef616494c3d5 |
| `mimetypes/ox-type-code-sql-sql-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-sql-sql-48-color.svg` | f1876ba1c6b33ba28e05f55f4e7677a42a3ce1a76eb165fec207c2ee01c2fb64 |
| `mimetypes/ox-type-code-swift-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-swift-20-color.svg` | 30542e35e02b6ca08dd3638f80b93890d5f2166e3f53c9e584c43f6e345eeee2 |
| `mimetypes/ox-type-code-swift-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-swift-32-color.svg` | bf7cc0fa2a746228623db3adeceaa7cb71c456a61fc7e212e3da9282bf4fcea1 |
| `mimetypes/ox-type-code-swift-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-swift-48-color.svg` | 399cc610732a8d640b633230e6b1b94fc1d7e93fe6996d9d15d6c4848050c9c9 |
| `mimetypes/ox-type-code-swift-swift-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-swift-swift-32-color.svg` | 4a1e7efac7ca9abe59c7ddb8477ca86370b67e59954b395ad815d4131707d6d7 |
| `mimetypes/ox-type-code-swift-swift-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-swift-swift-48-color.svg` | e3d5da9e411e7e0a69a67adfb5739f5e99e9472bcecf44f98583e2bafc4cf9dd |
| `mimetypes/ox-type-code-toml-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-toml-20-color.svg` | ed061aff4fa752753e6ef90dc90eacdbad9610a872beabeb2badebc00cfeac49 |
| `mimetypes/ox-type-code-toml-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-toml-32-color.svg` | ca121de5279ae24d90c44511acd5a2f213ddad49e47f058f3a6c3959bb194da4 |
| `mimetypes/ox-type-code-toml-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-toml-48-color.svg` | f981d02cd95ea469d9a02a4c5b7a988b8352c92a78a97b3a6c6daba37575dab7 |
| `mimetypes/ox-type-code-toml-toml-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-toml-toml-32-color.svg` | 7dbdb8844fada3769d94c5bbce7be3546b814bb00752b1131fc828039a96d2e7 |
| `mimetypes/ox-type-code-toml-toml-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-toml-toml-48-color.svg` | 9a2c70ad9bf377b8a4666da7c8d9e03ad9cafc70a55b77c3b0f36de17f9161f3 |
| `mimetypes/ox-type-code-ts-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-20-color.svg` | ca219adf875821ce5a365da13cd73d0185119203cde859364a79e9c2a3a8a0f0 |
| `mimetypes/ox-type-code-ts-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-32-color.svg` | 0a96ccaba4ae287eca9928f21d4d53a00ca8143632eb3bd4abc05cd965ba6fdd |
| `mimetypes/ox-type-code-ts-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-48-color.svg` | 4d7d5bc2af135d58709254e8db696844e693856d764c8955b89c5c6388bae998 |
| `mimetypes/ox-type-code-ts-ts-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-ts-32-color.svg` | c71be328ae933a558ec7121f6f03a5ef325e1ccef0f8b7b018c35d7c71736408 |
| `mimetypes/ox-type-code-ts-ts-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-ts-48-color.svg` | a15e7cba372f590e24d4845ed1174a2cc51efafa651ed4c86142437c23b902a9 |
| `mimetypes/ox-type-code-ts-tsx-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-tsx-32-color.svg` | 83d0f2f25eff026c4efbe751a3589d98fe7cd766ae8703cb1fd01046785dd40a |
| `mimetypes/ox-type-code-ts-tsx-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-ts-tsx-48-color.svg` | cf4699ae5a51cb82637c0e6b2fad96e2185cabb1cdb5d8e20674d790bc6100d4 |
| `mimetypes/ox-type-code-vue-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-vue-20-color.svg` | 912461a9e73b4006eb579887ab5d851b42701a1ae95bf686ef4bc65bdf1700b0 |
| `mimetypes/ox-type-code-vue-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-vue-32-color.svg` | 7797cc08bb386a61d9224fb636055d5631e915bd37cd748dd2ab7e7b1a8eb16f |
| `mimetypes/ox-type-code-vue-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-vue-48-color.svg` | dcbf8397b8055e5c3a69ee30c21c36c9ae7357571a7871182978fb11a6dcb8c6 |
| `mimetypes/ox-type-code-vue-vue-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-vue-vue-32-color.svg` | b9d3e9a7652df4a3792e1f83d726f052521f1e9f098938f0a5eb49616d869511 |
| `mimetypes/ox-type-code-vue-vue-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-vue-vue-48-color.svg` | b5432b7c1f1d796f3ea28040234fccbb862d82094dab89b3c87f4581239b80b1 |
| `mimetypes/ox-type-code-xml-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-xml-20-color.svg` | 1997b1d73dc4c9aa576cb6d15f4d1bd7d4efffc0ed2a1f45953f4ac2e5c53bb2 |
| `mimetypes/ox-type-code-xml-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-xml-32-color.svg` | e895c62979ed9be2cee447dded398183bbb10bf879bf73a6f9dfb70c07524409 |
| `mimetypes/ox-type-code-xml-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-xml-48-color.svg` | bc1cdf317ec350d11d3c434fb8bf89715876350f6743839567e61043beb65d6c |
| `mimetypes/ox-type-code-xml-xml-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-xml-xml-32-color.svg` | 31acec3ff31903af59a75c68fc6dd7d94b27f5d9871e2cdbca34a205227daf61 |
| `mimetypes/ox-type-code-xml-xml-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-xml-xml-48-color.svg` | 7679cda062e58b5ba6d7cb874cb1734159d42e88297d335c236148680f56f18e |
| `mimetypes/ox-type-code-yaml-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-yaml-20-color.svg` | 3cce39856c37bf37abc16ba7f516e0edefb30abd10519b4af439b8bf3b3309e6 |
| `mimetypes/ox-type-code-yaml-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-yaml-32-color.svg` | a13efbd94558d21fc126409503a43bd04d87222c09725673999680b8f6be0dcd |
| `mimetypes/ox-type-code-yaml-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-yaml-48-color.svg` | cd3bf4c98e1bc440ddd6fa8953017513d1815df149ebfdbec937022180a26889 |
| `mimetypes/ox-type-code-yaml-yaml-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-yaml-yaml-32-color.svg` | 1d42dd6f016fe1e2dbff8dd276d07782d38b3872f83db32375dbd83cc00673da |
| `mimetypes/ox-type-code-yaml-yaml-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-code-yaml-yaml-48-color.svg` | f6c6ebdfcc31b360194469527c5f5466ece8a57387a89b51115046e251442fdf |
| `mimetypes/ox-type-config-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-20-color.svg` | 4578189acc6a7e838956cc6894ac0e97081ef014c6815a41fca3545781e4698e |
| `mimetypes/ox-type-config-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-32-color.svg` | f7431061751ff2e6657363f79e2d3a9a2a87429b3fe5912f5e6abeb6b55e057d |
| `mimetypes/ox-type-config-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-48-color.svg` | ef9b1c1c71fefb6f3cb5c9763c2709610d2083169b48314c1990b75a4807649a |
| `mimetypes/ox-type-config-cfg-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-cfg-32-color.svg` | fc17de6e5d8821cca09c4f737ca30384fefed3796f6b813fe37b1184eb14241c |
| `mimetypes/ox-type-config-cfg-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-cfg-48-color.svg` | 0b175ad0e6a28d22e4e89ace0d066e0a49c9d4fe0c196e47cbb6266ce69cb4cc |
| `mimetypes/ox-type-config-conf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-conf-32-color.svg` | 4896fa27896cfccc90069302b2a65cc6b337c6c4a05fe4a3571dfc820665db52 |
| `mimetypes/ox-type-config-conf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-conf-48-color.svg` | e90c046580ff3911fa1e14f32ab94cdc7f5a5e5140476b127f5c2c5ba9b6e104 |
| `mimetypes/ox-type-config-dll-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-dll-32-color.svg` | c2ec321a5f9395daf9b82a2dfc7ff74720373a6fbc1dc20514842c4b9674d806 |
| `mimetypes/ox-type-config-dll-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-dll-48-color.svg` | dabed9871fe396efffffe13f889b3d703fccd16d3eb2f0ed4f4ec1a855cbd277 |
| `mimetypes/ox-type-config-inf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-inf-32-color.svg` | 77b65eb2d2a4ac7e74539c0c5a553ca3750100e7162c2d95f1129cf92aee7fe9 |
| `mimetypes/ox-type-config-inf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-inf-48-color.svg` | 8572eb7f6415b9196b3fa0807aeb1cd4ab370b5af99049402c53ccd2735e56aa |
| `mimetypes/ox-type-config-ini-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-ini-32-color.svg` | 43634e721551cb9c806f64a04ea5b5019d4eb54098441f3b02d830bffe7dd52d |
| `mimetypes/ox-type-config-ini-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-ini-48-color.svg` | ca01fca413bf0c15f1066f96943d539c71a041cbb5df3cf7e3888a8a69553f5a |
| `mimetypes/ox-type-config-reg-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-reg-32-color.svg` | 1112fe646bb99e1b96d2c90a83f600f838650470518e11924715e72f3e8a439a |
| `mimetypes/ox-type-config-reg-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-reg-48-color.svg` | 5b619ad21b9ec517b0669d1b0c234905bc940ee4f2f444c05f19b1f284d1b797 |
| `mimetypes/ox-type-config-so-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-so-32-color.svg` | 53d932a838fb390051ae187a5322699f7ad96c828ccd8bebf9c8fb364b6d8508 |
| `mimetypes/ox-type-config-so-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-so-48-color.svg` | 35da9a4ed764a9e2c4488947ad02b6c4135b625c380b0679a172948cc30ecc70 |
| `mimetypes/ox-type-config-sys-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-sys-32-color.svg` | c0b0e6414aaeff740bdd386aa1c4c7a78bf814aa349ccd73acea50360aeaecce |
| `mimetypes/ox-type-config-sys-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-config-sys-48-color.svg` | 57ad62dc815535a989678d5d8ffd53e087a01bdad6df1e1a199394a9becd403e |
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
| `mimetypes/ox-type-script-bash-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-bash-32-color.svg` | 5ab71823f55a71ad524fa635e135bc19a90cb54c1f0be29e2cc0726adb2f1dd6 |
| `mimetypes/ox-type-script-bash-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-bash-48-color.svg` | b2a19beba3ebd0a355f2f4e0effe2e3d6c945f933e16d0bb98436a7dc74e3c42 |
| `mimetypes/ox-type-script-bat-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-bat-32-color.svg` | 7db0de9bf4435a2d595ed59c76f94389953b006f108bfac5caacba8ca191fc0b |
| `mimetypes/ox-type-script-bat-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-bat-48-color.svg` | c51c9a049ad6dc051000c01443ba65be79798070ea1764c5d79b95788b7e659b |
| `mimetypes/ox-type-script-cmd-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-cmd-32-color.svg` | 8decbc0b14fc13676282d68ef44fffa238d5c18fc880953cc997065f79fbc6bb |
| `mimetypes/ox-type-script-cmd-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-cmd-48-color.svg` | 1bb0d03ba46b8386bdbd7ab90898eab5dff469afb248e30ea736610305d848a1 |
| `mimetypes/ox-type-script-fish-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-fish-32-color.svg` | 4a0011c9807d394772008abe8e3f7dfc85814b5e47647c182cb7759c757d7c6e |
| `mimetypes/ox-type-script-fish-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-fish-48-color.svg` | ee4d09d8b5dd06172eef1a84150ff6c8fb57ab9f89d72ab889fca8d68db72c36 |
| `mimetypes/ox-type-script-ps1-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-ps1-20-color.svg` | e86370d8c070c9bcac51d0f503598be5d5bafe7d9288319ac805c90b822f4381 |
| `mimetypes/ox-type-script-ps1-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-ps1-32-color.svg` | 3ac284c78ab485859837f641af495b8865303d5f59bad8b84d554d3c6f0c5c59 |
| `mimetypes/ox-type-script-ps1-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-ps1-48-color.svg` | b88117d417cacbc6bb1f45c9a7643e660f98b6a93cf5bb9359e6c3f57b82c38f |
| `mimetypes/ox-type-script-ps1-ps1-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-ps1-ps1-32-color.svg` | 1174b6a8bf309358b9bc982fd2d7c730502c44f71ce027cb6f0a5c075fadab27 |
| `mimetypes/ox-type-script-ps1-ps1-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-ps1-ps1-48-color.svg` | 7e1a288bced8553aada7605de25a82ee963e3b5f420a5f1ca20133c557c59d96 |
| `mimetypes/ox-type-script-sh-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-sh-32-color.svg` | 7f4b8132b6072eb8a3ef68b614c3142f454da816f549625bcb9da82187ec96d4 |
| `mimetypes/ox-type-script-sh-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-sh-48-color.svg` | 690cb5fe30d23c1754ad6a9f0c02831de3cafbc72cb2b3ce7e882e75c9360df0 |
| `mimetypes/ox-type-script-vbs-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-vbs-32-color.svg` | a4e46c77e4b0d7e3e0580133399dab727a533a30b86964b19f0e31644b6a7d52 |
| `mimetypes/ox-type-script-vbs-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-vbs-48-color.svg` | a8cc17d50c83687a32fdcbd0a0c25aee653203d2662fb9300ad18aef0a78ee4a |
| `mimetypes/ox-type-script-zsh-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-zsh-32-color.svg` | 8007f654bdde01a6887059ceddb05e79838e8ba4e7ef522df0944fe504d70e71 |
| `mimetypes/ox-type-script-zsh-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-script-zsh-48-color.svg` | e66848cdf71dccf0d1b993fcf329ec2a7ff1017ad2b40ca1049c55af6eeaa258 |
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
| `mimetypes/ox-type-text-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-20-color.svg` | 91657dbfc88b1477cbfa7767a8860a4e41cbe30d4ee3ef1fa905b7d9f2b16823 |
| `mimetypes/ox-type-text-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-32-color.svg` | 2cce2be42d1b734c07826fd383d167480fa2113237d838730bd9076f2a20bfb1 |
| `mimetypes/ox-type-text-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-48-color.svg` | 58e8bec4b58f3786d08a92cb8df0f1daaa10db903745ab9a6fce33aad6710389 |
| `mimetypes/ox-type-text-log-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-log-20-color.svg` | 0dd9af8fe52043adb4d9d78e06ff66663e36745c1d90f8b72fb62645a05b4263 |
| `mimetypes/ox-type-text-log-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-log-32-color.svg` | 611b087b91b3546f4219595a437eadf5021cca734e8833c5af9ff7eb6c0f78b4 |
| `mimetypes/ox-type-text-log-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-log-48-color.svg` | e6b386d8060a9944e68dba5c7092d5f4f74c4b99de70f978d9c0b320d56afc9f |
| `mimetypes/ox-type-text-log-log-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-log-log-32-color.svg` | 87a41225d0c375496571b2e8606d7a4c0524489aa472b0e252caf2d580b1661e |
| `mimetypes/ox-type-text-log-log-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-log-log-48-color.svg` | 51e520386cf23a631025901808326b330988a5cbd6cab6c3ee6fd3a25ac39a09 |
| `mimetypes/ox-type-text-markup-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-20-color.svg` | 746f93bda95f4bea238be795f62f0ede067ba1ff21d70f775c3af5e59bdb714d |
| `mimetypes/ox-type-text-markup-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-32-color.svg` | 123d9cafe198b937e7350da9864efcbb77e56c948845e2921bfbbf1b6e19be93 |
| `mimetypes/ox-type-text-markup-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-48-color.svg` | 71c317cd9eb930a837ec08bbff3f273547652337af5503203684c5cb59cf0417 |
| `mimetypes/ox-type-text-markup-md-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-md-32-color.svg` | b0428221c234be0c813ce24a87ee4f7bee3afdef7b4e4227029d7a2525f64d17 |
| `mimetypes/ox-type-text-markup-md-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-md-48-color.svg` | 04fa2de2b9416430048e527265b8584aabfe1196ea481e6d213e5ad453cb6937 |
| `mimetypes/ox-type-text-markup-rst-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-rst-32-color.svg` | dcb7680ad46928b9b7324dce6b355a4ac5fca99a231f763c8c4914c4c5901cb2 |
| `mimetypes/ox-type-text-markup-rst-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-markup-rst-48-color.svg` | 2864ad4332acc33d268e60e9d1da8903a6b4e9a78162c2f86adf226fcd9a159c |
| `mimetypes/ox-type-text-txt-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-txt-32-color.svg` | e7b70986618cc193c092faffab5f2a1dc55dbff9274d964d6203208210589dca |
| `mimetypes/ox-type-text-txt-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-text-txt-48-color.svg` | b84446f2151df7d23299d9d5dabb618cd3a671d7e46be50c049fd906a45456b2 |
| `mimetypes/ox-type-web-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-20-color.svg` | 80c830fd75dc4df6692a8d616e06b82f2f9d066273362b7cc5f0ae0d366de207 |
| `mimetypes/ox-type-web-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-32-color.svg` | 04cc653e0df17d1e19cd2ed6afabab61e7c6110fa3941c656d6bb3322ecb21da |
| `mimetypes/ox-type-web-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-48-color.svg` | 2cc667648021921d4f952cb5f572361ac87815eec1eae00d6cb5dfc70d1ade16 |
| `mimetypes/ox-type-web-html-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-html-32-color.svg` | 215ea9ddb28845d6a038f644e296ea547f449bd5a6b859da1f55a630a7a966e6 |
| `mimetypes/ox-type-web-html-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-html-48-color.svg` | 782dbb1bae9a560322b5c67b133c7e2103af3b5f657c87a6f885ef14ac9c83eb |
| `mimetypes/ox-type-web-url-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-url-32-color.svg` | 0b211c13ea237a606dc7a7e4a097ec1f43239723cd7e0a8ae93dc7bb5dfdc301 |
| `mimetypes/ox-type-web-url-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-web-url-48-color.svg` | 854477f33c9ad0e4018531c220abda06932a9918503cf96a97266293f5348cfe |
| `mimetypes/ox-type-word-processing-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-20-color.svg` | 2b7a11b30c62f6313d5c7598c58fb677284bfc814424b598168d386e09579f5d |
| `mimetypes/ox-type-word-processing-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-32-color.svg` | d6539682d0dc698dcca1ce1413e46e337d87caa72359cf6b6971668839136e95 |
| `mimetypes/ox-type-word-processing-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-48-color.svg` | dc99cc5036fa4ad09cfd618b18246e5aa615f5c4f567cc5eb01b1cd3dcdbc285 |
| `mimetypes/ox-type-word-processing-doc-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-doc-32-color.svg` | 601792b5ae855a592e0553b9535ba2e2185d97fe6dd0fdd36dc80ddd5c55578a |
| `mimetypes/ox-type-word-processing-doc-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-doc-48-color.svg` | fb45210ad6dabadfc9ba0cba868d9e7e94e2e013c990e0bdbcddfdc2d8ba3a5a |
| `mimetypes/ox-type-word-processing-odt-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-odt-32-color.svg` | 718809c74ad10db1e36549a9a0ca21e418e32f142604b96f99fc6a8dc68744b2 |
| `mimetypes/ox-type-word-processing-odt-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-odt-48-color.svg` | 65d816dd22f60b7e3957854ce5f698862bf8f3ad1e641261b698d6da5e2dcb24 |
| `mimetypes/ox-type-word-processing-rtf-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-rtf-32-color.svg` | 2bb5df2a6e2766a1a7244d38cba53256c731dfb0b12d3c975b7566bcd8a75be2 |
| `mimetypes/ox-type-word-processing-rtf-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-word-processing-rtf-48-color.svg` | cca1ab6c9f4408731c40f1f38d067b71a2e68edb2fbb8781505e3063b6c4c3ef |
| `mimetypes/ox-type-zip-document-20-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-zip-document-20-color.svg` | e267d998d682043825ad1533ae6ce41c268ce44c15a6e046c253220db8210517 |
| `mimetypes/ox-type-zip-document-32-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-zip-document-32-color.svg` | 969aaa9f318ed0abcdf15206545d72a4f48d0a40af16884f8986312ac1da7216 |
| `mimetypes/ox-type-zip-document-48-color.svg` | OpenXplorer, from Fluent UI System Icons 1.1.348 | `native/icon-sources/file-types/type-zip-document-48-color.svg` | 7fd5ab4e29c319c6ef8c6be478de0a948ed51293c8e757e27cf3e6545eda9503 |
| `mimetypes/ox-type-zip-folder-20-color.svg` | OpenXplorer, from Fluent Emoji 1ffb34c | `native/icon-sources/file-types/type-zip-folder-20-color.svg` | 4c03b1a420076a9d632ae9428095f4669e0b29ae02c1139503c2c3f10a30c3f8 |
| `mimetypes/ox-type-zip-folder-32-color.svg` | OpenXplorer, from Fluent Emoji 1ffb34c | `native/icon-sources/file-types/type-zip-folder-32-color.svg` | 46fd10feb44d55a11737a8f17dbe248397de1558fa066cb34bb0acc9822422e6 |
| `mimetypes/ox-type-zip-folder-48-color.svg` | OpenXplorer, from Fluent Emoji 1ffb34c | `native/icon-sources/file-types/type-zip-folder-48-color.svg` | 561dfc0fec553b68660017022f57896a2b13fc688f84ee0705570bfe66942bcf |
| `mimetypes/ox-type-zip-folder-zip-32-color.svg` | OpenXplorer, from Fluent Emoji 1ffb34c | `native/icon-sources/file-types/type-zip-folder-zip-32-color.svg` | 92f30cde2dd999ee2a2663dfe4c66c1c765371bee18664125f6af6f52eb2f3ab |
| `mimetypes/ox-type-zip-folder-zip-48-color.svg` | OpenXplorer, from Fluent Emoji 1ffb34c | `native/icon-sources/file-types/type-zip-folder-zip-48-color.svg` | 8cd97709063282934e2e486a8eb6bfd66a69b2186aedeaf03fb2d02f13105f16 |
| `mimetypes/ox-document-20-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_20_color.svg` | 0cb9dc43eb3d8035cfae7cc231846a1d534fbe3b205218514551b3e307339bb7 |
| `mimetypes/ox-document-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_32_color.svg` | 9a221f4e3a7d4eadeb1246738d112f603b7b4a3fe51c3c0c4aa26fa4c1efd6e5 |
| `mimetypes/ox-document-48-color.svg` | Fluent UI System Icons 1.1.343 | `icons/document_48_color.svg` | 1fae3603f9a4455a56dab69ef95c7e56b8960e96a5f392d6f09b48f17e808f59 |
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
| `status/ox-info-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/info_16_regular.svg` | 0128b038bd7e9bce9257a855d3a5a82bdb20d4b8af4e2d94249524d185ad9ee0 |
| `status/ox-info-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/info_20_regular.svg` | b2171313057fcd3cffca9c20cf905a05977e63eebe5275bab4371b1f0d4a1ff8 |
| `status/ox-lock-closed-16-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/lock_closed_16_regular.svg` | 48206c003cd04530f5f8297426433d137dc827fdff6da3c239867f2acfe438f3 |
| `status/ox-shield-lock-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/shield_lock_20_regular.svg` | 1ee2491675efa4f0882313130035a5ae4bcf7b3a0634fe33f60ddf30390dbc2b |
| `status/ox-star-20-filled-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/star_20_filled.svg` | cc9978158a2dc62250a2321e1ba54d6f96108e3ec739eef52ed48c628604cbac |
| `status/ox-star-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/star_20_regular.svg` | ed9f5a8c58c4a2b0f240467fe5f63d5849425004971214bee6ba8afbced27e7d |
| `status/ox-warning-32-color.svg` | Fluent UI System Icons 1.1.343 | `icons/warning_32_color.svg` | d8013191359f101085880ce06483b8e660ad96b37360ef9c5bc25bd37ce368d9 |
| `status/ox-weather-moon-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/weather_moon_20_regular.svg` | b2d3062ea927710445bb892b35988e106978fc57fe37ede9cf37549eb0d58cd7 |
| `status/ox-weather-sunny-20-symbolic.svg` | Fluent UI System Icons 1.1.343 | `icons/weather_sunny_20_regular.svg` | 488eef0eb62101ae3350dc2ae0c8ca77f4caacdcd56946dd0b503e63940b9b02 |
