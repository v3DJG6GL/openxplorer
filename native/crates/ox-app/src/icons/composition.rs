// SPDX-License-Identifier: AGPL-3.0-only
//! Where the pieces of an [`Art`] go at one size: the picture, the badge
//! in a corner, and the stem and bar of the green network bar.
//!
//! Ports the geometry of `networkIcon` and `zipFolderIcon` in
//! `v2.0.0:desktop/ui/app.js` to the owner's rules for the Fluent icons (icon
//! mapping, 2026-09-27): at 16 pixels a network location's picture is 12
//! pixels on a 2 x 2 stem and a 16 x 2 bar, scaled in proportion at every
//! other size, and a badge is 9/16 of the icon. Computed without widgets,
//! so the geometry is tested on its own; [`super::ArtImage`] applies it.

use std::cell::Cell;

use ox_core::places::KnownFolder;

use super::art::{Art, Connection, NamedPicture, NetworkArt, NetworkPlace};
use super::file_type::{unnamed_zip_folder_icon, zip_document_icon, zip_folder_icon, FileType};
use super::tint::Tint;
use super::Icon;

/// The CSS class of a mapped drive's glyph, which the skin draws grey.
const MAPPED_DRIVE_CLASS: &str = "mapped-drive";

/// The CSS class of a server's glyph, which the skin draws in the share
/// blue of the current app (`#4b96c0`).
const SERVER_CLASS: &str = "server";

/// The CSS class of the red cross of a disconnected location.
const DISCONNECTED_BADGE_CLASS: &str = "disconnected-badge";

thread_local! {
    /// Whether places draw their glyphs, not their colour pictures: in
    /// high contrast, where Windows 11 draws its icons in one colour too
    /// and the skin gives every tinted glyph the text colour.
    static GLYPHS_FOR_PLACES: Cell<bool> = const { Cell::new(false) };
}

/// Has places drawn as glyphs in the text colour while `high_contrast` is
/// on, and as colour pictures otherwise; `true` when that changed.
pub(super) fn draw_places_as_glyphs(high_contrast: bool) -> bool {
    GLYPHS_FOR_PLACES.replace(high_contrast) != high_contrast
}

/// Every piece of an icon of one size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Composition {
    /// The main picture.
    pub(super) picture: Picture,
    /// The small icon over a corner, if any.
    pub(super) badge: Option<Badge>,
    /// The stem and bar under a network location's picture, if any.
    pub(super) network_bar: Option<NetworkBar>,
}

/// The main picture, centred, or at the top centre above a network bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picture {
    /// What it shows.
    pub(super) icon: Icon,
    /// Its edge in logical pixels.
    pub(super) size: i32,
    /// CSS classes that colour a glyph.
    pub(super) classes: &'static [&'static str],
}

impl Picture {
    /// `icon` at `size` pixels, in its own colours or, for a glyph, the
    /// text colour.
    const fn plain(icon: Icon, size: i32) -> Self {
        Self::coloured(icon, size, &[])
    }

    /// `icon` at `size` pixels, a glyph coloured by the skin's `classes`.
    const fn coloured(icon: Icon, size: i32, classes: &'static [&'static str]) -> Self {
        Self { icon, size, classes }
    }
}

/// A small icon over the bottom-left corner of the picture, where Windows
/// puts the red cross of a disconnected drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Badge {
    /// What it shows.
    pub(super) icon: Icon,
    /// Its edge in logical pixels.
    pub(super) size: i32,
    /// Pixels between its bottom edge and the icon's: the network bar's
    /// height, so the badge sits on the picture, not on the bar.
    pub(super) raised_by: i32,
    /// The CSS class that colours it.
    pub(super) class: &'static str,
    /// The edge of the white disc behind a red cross, which makes its
    /// cross white as Windows draws it; `None` for other badges.
    pub(super) plate: i32,
}

/// The Windows-style network bar: a short stem centred under the picture
/// and a bar as wide as the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NetworkBar {
    /// The stem's width in logical pixels.
    pub(super) stem_width: i32,
    /// The stem's height.
    pub(super) stem_height: i32,
    /// The bar's height; it is as wide as the icon.
    pub(super) bar_height: i32,
}

impl NetworkBar {
    /// The bar under an icon `size` pixels high: the bar is an eighth of
    /// the icon, the picture three quarters, and the stem, as wide as the
    /// bar is high, takes the rest.
    fn for_size(size: i32) -> Self {
        let bar_height = ((size + 4) / 8).max(1);
        let picture = picture_on_bar(size);
        let stem_height = (size - picture - bar_height).max(1);
        Self {
            stem_width: bar_height,
            stem_height,
            bar_height,
        }
    }

    /// The stem and the bar together.
    const fn height(self) -> i32 {
        self.stem_height + self.bar_height
    }
}

/// The edge of the picture above the network bar: three quarters of the
/// icon, rounded.
const fn picture_on_bar(size: i32) -> i32 {
    (size * 3 + 2) / 4
}

/// A badge's edge: 9/16 of the icon, rounded.
const fn badge_size(size: i32) -> i32 {
    (size * 9 + 8) / 16
}

/// The pieces of `art` drawn `size` pixels high.
pub(super) fn compose(art: Art, size: i32) -> Composition {
    match art {
        Art::Glyph(icon) => plain(icon, size),
        Art::TintedGlyph(icon, tint) => Composition {
            picture: place_picture(icon, tint, size),
            ..plain(icon, size)
        },
        Art::Folder | Art::StandardFolder(_) => plain(Icon::FileFolder, size),
        Art::RemovableDrive(_) | Art::SystemDrive => plain(Icon::HardDrive, size),
        Art::File(file_type) => plain(file_type.icon(size), size),
        Art::ZipFolder => plain(zip_folder_icon(size), size),
        Art::ZipDocument => plain(zip_document_icon(size), size),
        Art::Unnamed(NamedPicture::ZipFolder) => plain(unnamed_zip_folder_icon(size), size),
        Art::Unnamed(NamedPicture::Pdf) => plain(FileType::Pdf.unnamed_icon(size), size),
        Art::Network(network) => on_network_bar(network, size),
    }
}

/// A place's picture: its colour icon where it has one, as Windows 11 File
/// Explorer draws Home, Gallery, This PC, Network and the standard folders
/// in colour in its navigation pane and tabs (issue #526), else its glyph
/// in the place's tint: always in high contrast
/// ([`draw_places_as_glyphs`]), and for a glyph without a colour picture,
/// such as a colour tag's dot.
fn place_picture(icon: Icon, tint: Tint, size: i32) -> Picture {
    match icon.in_colour().filter(|_| !GLYPHS_FOR_PLACES.get()) {
        Some(colour) => Picture::plain(colour, size),
        None => Picture::coloured(icon, size, tint.css_classes()),
    }
}

/// A picture that fills the icon, with nothing else.
fn plain(icon: Icon, size: i32) -> Composition {
    Composition {
        picture: Picture::plain(icon, size),
        badge: None,
        network_bar: None,
    }
}

/// A network location's picture on the stem and bar, with the red cross
/// when a share or mapped drive is disconnected.
fn on_network_bar(network: NetworkArt, size: i32) -> Composition {
    let bar = NetworkBar::for_size(size);
    let is_disconnected = network.connection == Connection::Disconnected;
    let badge =
        (is_disconnected && network.place.can_be_disconnected()).then(|| disconnected_badge(size, bar));
    Composition {
        picture: network_picture(network.place, picture_on_bar(size)),
        badge,
        network_bar: Some(bar),
    }
}

/// The picture, `size` pixels square, that a network location shows on
/// the bar.
fn network_picture(place: NetworkPlace, size: i32) -> Picture {
    match place {
        NetworkPlace::Share => Picture::plain(Icon::FileFolder, size),
        NetworkPlace::MappedDrive => Picture::coloured(Icon::HardDrive, size, &[MAPPED_DRIVE_CLASS]),
        NetworkPlace::Server => Picture::coloured(Icon::Server, size, &[SERVER_CLASS]),
        NetworkPlace::Computer => Picture::coloured(Icon::Desktop, size, &[SERVER_CLASS]),
        NetworkPlace::KnownFolder(folder) => known_folder_picture(folder, size),
    }
}

/// A standard folder on a network mount: its own picture, as its
/// navigation pane row draws it (`networkIcon(19, glyph)` in app.js), or
/// the folder for one without a glyph.
fn known_folder_picture(folder: KnownFolder, size: i32) -> Picture {
    let Some(glyph) = Icon::for_known_folder(folder) else {
        return Picture::plain(Icon::FileFolder, size);
    };
    match Tint::for_known_folder(folder) {
        Some(tint) => place_picture(glyph, tint, size),
        None => Picture::plain(glyph, size),
    }
}

/// The red cross at the picture's bottom-left, on a white disc half its
/// size.
fn disconnected_badge(size: i32, bar: NetworkBar) -> Badge {
    let badge = badge_size(size);
    Badge {
        icon: Icon::DismissCircleFilled,
        size: badge,
        raised_by: bar.height(),
        class: DISCONNECTED_BADGE_CLASS,
        plate: (badge + 1) / 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::{FileType, PlainFormat};

    fn network(place: NetworkPlace, connection: Connection) -> Art {
        Art::Network(NetworkArt { place, connection })
    }

    /// parity: LOOK-016
    #[test]
    fn at_16_pixels_the_picture_is_12_on_a_2_by_2_stem_and_a_16_by_2_bar() {
        let share = compose(Art::SHARE, 16);
        assert_eq!(share.picture.icon, Icon::FileFolder);
        assert_eq!(share.picture.size, 12);
        let expected = NetworkBar {
            stem_width: 2,
            stem_height: 2,
            bar_height: 2,
        };
        assert_eq!(share.network_bar, Some(expected));
        assert_eq!(share.badge, None, "a connected share has no cross");
    }

    /// A network icon's size and its picture's, stem's and bar's.
    struct BarCase {
        size: i32,
        picture: i32,
        stem: i32,
        bar: i32,
    }

    /// parity: LOOK-016
    #[test]
    fn the_network_bar_scales_in_proportion() {
        let cases = [
            BarCase {
                size: 32,
                picture: 24,
                stem: 4,
                bar: 4,
            },
            BarCase {
                size: 48,
                picture: 36,
                stem: 6,
                bar: 6,
            },
            BarCase {
                size: 96,
                picture: 72,
                stem: 12,
                bar: 12,
            },
            BarCase {
                size: 21,
                picture: 16,
                stem: 2,
                bar: 3,
            },
        ];
        for case in cases {
            let composition = compose(Art::SHARE, case.size);
            let bar = composition.network_bar.expect("a share has the bar");
            assert_eq!(composition.picture.size, case.picture, "{} pixels", case.size);
            assert_eq!(
                (bar.stem_width, bar.bar_height),
                (case.bar, case.bar),
                "{} pixels",
                case.size
            );
            assert_eq!(bar.stem_height, case.stem, "{} pixels", case.size);
            assert_eq!(case.picture + bar.height(), case.size, "the pieces fill the icon");
        }
    }

    /// parity: LOOK-016
    #[test]
    fn a_disconnected_mapped_drive_shows_the_red_cross_on_a_grey_drive() {
        let drive = compose(network(NetworkPlace::MappedDrive, Connection::Disconnected), 16);
        assert_eq!(drive.picture.icon, Icon::HardDrive);
        assert_eq!(drive.picture.classes, [MAPPED_DRIVE_CLASS]);
        let cross = drive.badge.expect("a disconnected drive shows the cross");
        assert_eq!(cross.icon, Icon::DismissCircleFilled);
        assert_eq!((cross.size, cross.raised_by, cross.plate), (9, 4, 5));
    }

    #[test]
    fn a_server_is_never_marked_disconnected() {
        let server = compose(network(NetworkPlace::Server, Connection::Disconnected), 19);
        assert_eq!(server.picture.icon, Icon::Server);
        assert_eq!(server.picture.classes, [SERVER_CLASS]);
        assert_eq!(server.badge, None);
    }

    /// parity: LOOK-016
    #[test]
    fn a_standard_folder_on_a_network_mount_keeps_its_own_picture() {
        let place = NetworkPlace::KnownFolder(KnownFolder::Music);
        let music = compose(network(place, Connection::Connected), 19);
        assert_eq!(music.picture.icon, Icon::MusicColor20);
        assert!(music.picture.classes.is_empty(), "its own colours");
    }

    /// A ZIP archive is one picture, the folder with a zipper, in the
    /// design for its size: "ZIP" stands on it from 32 pixels up, unless
    /// format names are off (owner, 2026-12-22).
    ///
    /// parity: ARC-001
    #[test]
    fn a_zip_archive_is_the_folder_with_a_zipper_and_its_name() {
        let shown = |size| {
            let zip = compose(Art::ZipFolder, size);
            assert_eq!((zip.picture.size, zip.badge, zip.network_bar), (size, None, None));
            zip.picture.icon
        };
        assert_eq!(shown(21), Icon::TypeZipFolderColor20);
        assert_eq!(shown(32), Icon::TypeZipFolderZipColor32);
        assert_eq!(shown(96), Icon::TypeZipFolderZipColor48);
        crate::icons::follow_format_names(false);
        let plain = [21, 32, 96].map(shown);
        crate::icons::follow_format_names(true);
        assert_eq!(
            plain,
            [
                Icon::TypeZipFolderColor20,
                Icon::TypeZipFolderColor32,
                Icon::TypeZipFolderColor48,
            ]
        );
    }

    /// No picture File icons offers names a format on an item of another
    /// one: each is drawn as with format names off.
    ///
    /// parity: LOOK-029
    #[test]
    fn a_picture_chosen_for_another_kind_names_no_format() {
        use crate::icons::file_icons::ART_CHOICES;
        use crate::icons::{follow_format_names, ArchiveFormat};

        let sevenz = Art::File(FileType::Archive(ArchiveFormat::SevenZ));
        for size in [20, 32, 96] {
            for choice in ART_CHOICES {
                let chosen = compose(choice.art.chosen_for(sevenz), size);
                follow_format_names(false);
                let without_names = compose(choice.art, size);
                follow_format_names(true);
                assert_eq!(chosen, without_names, "{} at {size} pixels", choice.key);
            }
        }
        for named in [Art::ZipFolder, Art::File(FileType::Pdf)] {
            assert_eq!(named.chosen_for(named), named, "its own format keeps the name");
        }
    }

    /// The document with a zipper names no format, at any size.
    ///
    /// parity: LOOK-029
    #[test]
    fn the_document_with_a_zipper_is_one_picture_without_a_name() {
        for (size, icon) in [
            (21, Icon::TypeZipDocumentColor20),
            (32, Icon::TypeZipDocumentColor32),
            (96, Icon::TypeZipDocumentColor48),
        ] {
            assert_eq!(compose(Art::ZipDocument, size), plain(icon, size));
        }
    }

    /// parity: LOOK-015
    #[test]
    fn a_glyph_fills_its_icon_in_the_text_colour_or_its_places_tint() {
        let drive = compose(Art::Glyph(Icon::HardDrive), 18);
        assert_eq!((drive.picture.icon, drive.picture.size), (Icon::HardDrive, 18));
        assert!(drive.picture.classes.is_empty(), "the text colour");
        let home = compose(Art::TintedGlyph(Icon::Home, Tint::Home), 18);
        assert_eq!(home.picture.icon, Icon::HomeColor20, "Home in colour");
        assert!(home.picture.classes.is_empty(), "its own colours");
        assert!(draw_places_as_glyphs(true), "high contrast");
        let home = compose(Art::TintedGlyph(Icon::Home, Tint::Home), 18);
        assert_eq!(home.picture.icon, Icon::Home, "the glyph in high contrast");
        assert_eq!(home.picture.classes, ["tinted", "tint-home"]);
        draw_places_as_glyphs(false);
        assert_eq!((home.badge, home.network_bar), (None, None));
    }

    #[test]
    fn a_file_fills_its_icon_with_the_design_for_its_size() {
        let notes = compose(Art::File(FileType::Text(PlainFormat::Txt)), 56);
        assert_eq!(notes.picture.icon, Icon::TypeTextTxtColor48);
        assert_eq!(notes.picture.size, 56);
        assert_eq!((notes.badge, notes.network_bar), (None, None));
    }
}
