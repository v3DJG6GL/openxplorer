# Third-party notices and licensing scope

## Original Winspace material

The desktop is based on the Winspace 0.7.0 source supplied in this conversation. Its original MIT copyright, permission and disclaimer notice is preserved without editing in `licenses/Winspace-MIT.txt`. The modified combined application is offered under AGPL-3.0-only; the original permissive grant is not erased.

## Distribution runtime libraries

GTK, GLib/GIO, GStreamer, WebKitGTK, GVfs, libsecret and other APT-provided libraries are not vendored or relicensed by this repository. Obtain their source/notices from the relevant distribution packages. The package declares the libraries it needs.

The AppImage is the one release file that carries such libraries: GTK 4 and the libraries it and the app need that a desktop may lack, unmodified from Ubuntu 24.04's packages, and dynamically linked, so each can be replaced. GLib, GIO, gdk-pixbuf and GStreamer still come from the system it runs on. Each library keeps its own licence (LGPL, MIT, BSD and others); the image holds each package's copyright file under `usr/share/doc/`, and `usr/share/licenses/openxplorer/bundled-libraries.txt` names the Ubuntu source package and version each library was built from, whose source is in Ubuntu's archive; the licence texts their copyright files cite are under `usr/share/common-licenses/`. The program at the start of the image that mounts it is the AppImage type 2 runtime, release 20251108 (MIT; its notice is `native/packaging/appimage/type2-runtime-LICENSE`, installed in the image beside the app's licences), which statically links libfuse 3 (LGPL-2.1, with the patch in its repository), squashfuse (BSD-2-Clause), zstd, zlib, mimalloc and the musl C library; its source, patches and build instructions are at https://github.com/AppImage/type2-runtime/tree/20251108.

## Rust crates of the native app

The native app compiles in third-party Rust crates from crates.io, unmodified. Each package installs every crate's own licence files under `rust-crates/` beside the AGPL, with `rust-crates/INDEX.txt` naming each crate's licence. Most are MIT, Apache-2.0 or both; the EXIF reader of the Details tab, `kamadak-exif`, and its dependency `mutate_once` are BSD-2-Clause, whose notice they ship and the packages install.

## Website dependencies

Next.js and React/React DOM are MIT-licensed upstream projects; TypeScript is Apache-2.0; DefinitelyTyped type packages use their own included notices. pnpm is build tooling, not a project-authored dependency. They are installed separately through the package manager, not copied into this delivery. Preserve their package notices in deployments/distributions as required. Lock and review the actual dependency graph on the connected build machine; this document is not a generated complete transitive software bill of materials.

## Icons of the native app

The native preview (`native/crates/ox-app`) bundles unmodified SVG icons from two Microsoft sets, both under the MIT licence, pictures built from them, and icons of the project's own. Their copyright and permission notices are preserved without editing in `licenses/`:

- Fluent UI System Icons, npm package `@fluentui/svg-icons` 1.1.343, and 1.1.348 for the file-type pictures' inputs (https://github.com/microsoft/fluentui-system-icons): `licenses/Fluent-UI-System-Icons-MIT.txt`.
- Fluent Emoji, commit 1ffb34c752ecf5d402f04cfb4b392c77f57c54bc (https://github.com/microsoft/fluentui-emoji): `licenses/Fluent-Emoji-MIT.txt`.
- Selawik 1.01, Microsoft's open font (https://github.com/microsoft/Selawik), SIL Open Font License 1.1: `licenses/Selawik-OFL-1.1.txt`. The outlines of the capitals that name formats on the file-type pictures ("PDF", "DOC", "PSD" and the like) come from it. An unmodified copy of Selawik Semibold (`native/icon-sources/file-types/fonts/selawksb.ttf`, Reserved Font Name Selawik) is in the source tree as an input of the pictures' build, so they can be rebuilt offline; the app neither ships nor loads the font. The OFL does not apply to artwork made with a font and asks for no attribution there (OFL FAQ 1.1, 1.1.1, 1.1.2 and 1.13); the pictures name it as an acknowledgement.

`native/crates/ox-app/resources/icons/SOURCES.md` lists every bundled file with its upstream name and SHA-256. The Fluent files are renamed with an `ox-` prefix but their contents are byte-identical to upstream. The file-type pictures, which SOURCES.md lists as "OpenXplorer, from Fluent UI System Icons 1.1.348", are not byte-identical to any upstream file: `native/tools/build_file_type_icons.py` builds each from Fluent's colour document page, recoloured, with a Fluent glyph on it and, at 32 and 48 pixels, a format's name in Selawik's letters as outlines; its Fluent inputs are vendored unmodified in `native/icon-sources/file-types/fluent/`. The ZIP archive's pictures, listed as "OpenXplorer, from Fluent Emoji 1ffb34c", are built the same way from the bundled Fluent Emoji folder with a zipper drawn on it. They keep Microsoft's MIT notice for the Fluent parts and are otherwise AGPL-3.0-only like the rest of the project. The files SOURCES.md lists as "OpenXplorer, original" (a few command glyphs and the Desktop, Downloads, Music and Network pictures) are not Microsoft's: they were drawn for this project in Fluent's colour style, have no third-party drawing as their source, and are AGPL-3.0-only like the rest of the project; their sources are in `native/icon-sources/`. No Office, Adobe, Windows or other product logos are included.

## Art and documentation

The desktop app's folder icon comes from the original project (the native app's is Fluent Emoji, see above). Website inline line icons and CSS geometry were created for this project. There are no bundled Windows/Zorin/Vercel logos, proprietary typefaces, stock photographs or copied third-party screenshots. Website UI illustrations use explicitly fictional sample files. AppStream metadata continues to use CC0-1.0 as declared in the file. GNU license text is reproduced for its stated purpose and must not be changed.

## Reference sources

These informed the scaffolding and licensing; they are not application dependencies:

- Next.js installation: https://nextjs.org/docs/app/getting-started/installation
- Next.js static exports: https://nextjs.org/docs/app/guides/static-exports
- Next.js/React package metadata: https://registry.npmjs.org/next/latest and https://registry.npmjs.org/react/latest (versions selected on 2026-09-06).
- pnpm setup: https://pnpm.io/installation
- GNU AGPLv3 text: https://www.gnu.org/licenses/agpl-3.0.html
- SPDX AGPL-3.0-only text: https://raw.githubusercontent.com/spdx/license-list-data/main/text/AGPL-3.0-only.txt
