// SPDX-License-Identifier: AGPL-3.0-only
//! The icons the user chose for kinds of item (LOOK-029), as Settings >
//! Appearance > Icons saves them in `fileIcons`.
//!
//! A folder, a ZIP archive or a file of one of the colour icons' types can
//! show another of the app's pictures, such as a ZIP archive shown as a
//! document with a zipper so it no longer looks like a folder, or a
//! picture of the user's. Files whose names end a certain way, such as
//! `.iso` or `.tar.gz`, can have their own; the longest ending that
//! matches wins over the file's type.
//!
//! The choice lives here, on the main thread, so that every
//! [`Art::for_entry`] follows it: folder views, Properties, the details
//! pane and the dialogs. Each change counts a new [`generation`], so a
//! folder view knows to draw its items again. A picture of the user's
//! stands in the icon's place where the views look up custom icons, after
//! the item's own icon and its preview.

use std::cell::{Cell, RefCell};

use ox_core::entry::Entry;
use ox_core::settings::FileIcons;

use super::{
    ArchiveFormat, Art, CodeFormat, ConfigFormat, DesignFormat, DiscFormat, FileType, PlainFormat,
    ScriptFormat, SheetFormat, SlideFormat, TextFormat, WebFormat,
};

thread_local! {
    /// The chosen icons, by kind of item.
    static CHOSEN: RefCell<FileIcons> = const { RefCell::new(FileIcons::new()) };
    /// How many times the chosen icons changed.
    static GENERATION: Cell<u32> = const { Cell::new(0) };
}

/// One of the app's own pictures an item may show, by the name
/// `fileIcons` stores it under, as the File icons list offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ArtChoice {
    /// The name `fileIcons` stores.
    pub(crate) key: &'static str,
    /// What the picture shows.
    pub(crate) art: Art,
    /// Its name for people, translated where it is shown.
    pub(crate) name: &'static str,
}

/// The pictures the File icons list offers, in its order: the folder, the
/// ZIP archive's two pictures, then each file type's.
pub(crate) const ART_CHOICES: [ArtChoice; 30] = [
    ArtChoice {
        key: "folder",
        art: Art::Folder,
        name: crate::i18n::message_id("Folder"),
    },
    ArtChoice {
        key: "zip-folder",
        art: Art::ZipFolder,
        name: crate::i18n::message_id("Folder with a zipper"),
    },
    ArtChoice {
        key: "zip-document",
        art: Art::ZipDocument,
        name: crate::i18n::message_id("Document with a zipper"),
    },
    ArtChoice {
        key: "document",
        art: Art::File(FileType::Document),
        name: crate::i18n::message_id("Document"),
    },
    ArtChoice {
        key: "text",
        art: Art::File(FileType::Text(PlainFormat::Other)),
        name: crate::i18n::message_id("Text document"),
    },
    ArtChoice {
        key: "word-processing",
        art: Art::File(FileType::WordProcessing(TextFormat::Other)),
        name: crate::i18n::message_id("Word-processing document"),
    },
    ArtChoice {
        key: "spreadsheet",
        art: Art::File(FileType::Spreadsheet(SheetFormat::Other)),
        name: crate::i18n::message_id("Spreadsheet"),
    },
    ArtChoice {
        key: "presentation",
        art: Art::File(FileType::Presentation(SlideFormat::Other)),
        name: crate::i18n::message_id("Presentation"),
    },
    ArtChoice {
        key: "pdf",
        art: Art::File(FileType::Pdf),
        name: crate::i18n::message_id("PDF"),
    },
    ArtChoice {
        key: "image",
        art: Art::File(FileType::Image),
        name: crate::i18n::message_id("Picture"),
    },
    ArtChoice {
        key: "design",
        art: Art::File(FileType::Design(DesignFormat::Other)),
        name: crate::i18n::message_id("Design file"),
    },
    ArtChoice {
        key: "video",
        art: Art::File(FileType::Video),
        name: crate::i18n::message_id("Video"),
    },
    ArtChoice {
        key: "audio",
        art: Art::File(FileType::Audio),
        name: crate::i18n::message_id("Music"),
    },
    ArtChoice {
        key: "code",
        art: Art::File(FileType::Code(CodeFormat::Other)),
        name: crate::i18n::message_id("Code"),
    },
    ArtChoice {
        key: "script",
        art: Art::File(FileType::Script(ScriptFormat::Other)),
        name: crate::i18n::message_id("Script"),
    },
    ArtChoice {
        key: "web",
        art: Art::File(FileType::Web(WebFormat::Other)),
        name: crate::i18n::message_id("Web page"),
    },
    ArtChoice {
        key: "program",
        art: Art::File(FileType::Executable),
        name: crate::i18n::message_id("Program"),
    },
    ArtChoice {
        key: "package",
        art: Art::File(FileType::Package),
        name: crate::i18n::message_id("Installer package"),
    },
    ArtChoice {
        key: "archive",
        art: Art::File(FileType::Archive(ArchiveFormat::Other)),
        name: crate::i18n::message_id("Archive"),
    },
    ArtChoice {
        key: "disc-image",
        art: Art::File(FileType::DiscImage(DiscFormat::Other)),
        name: crate::i18n::message_id("Disc image"),
    },
    ArtChoice {
        key: "font",
        art: Art::File(FileType::Font),
        name: crate::i18n::message_id("Font"),
    },
    ArtChoice {
        key: "ebook",
        art: Art::File(FileType::Ebook),
        name: crate::i18n::message_id("E-book"),
    },
    ArtChoice {
        key: "mail",
        art: Art::File(FileType::Mail),
        name: crate::i18n::message_id("E-mail"),
    },
    ArtChoice {
        key: "calendar",
        art: Art::File(FileType::Calendar),
        name: crate::i18n::message_id("Calendar"),
    },
    ArtChoice {
        key: "contact",
        art: Art::File(FileType::Contact),
        name: crate::i18n::message_id("Contact"),
    },
    ArtChoice {
        key: "certificate",
        art: Art::File(FileType::Certificate),
        name: crate::i18n::message_id("Certificate"),
    },
    ArtChoice {
        key: "database",
        art: Art::File(FileType::Database),
        name: crate::i18n::message_id("Database"),
    },
    ArtChoice {
        key: "3d-model",
        art: Art::File(FileType::Model3D),
        name: crate::i18n::message_id("3D model"),
    },
    ArtChoice {
        key: "config",
        art: Art::File(FileType::Config(ConfigFormat::Other)),
        name: crate::i18n::message_id("Settings file"),
    },
    ArtChoice {
        key: "shortcut",
        art: Art::File(FileType::Shortcut),
        name: crate::i18n::message_id("Shortcut"),
    },
];

/// What an icon choice of `fileIcons` shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChosenIcon {
    /// One of the app's pictures.
    Art(Art),
    /// The picture of the user's at this `file://` location.
    Picture(String),
}

impl ChosenIcon {
    /// The icon `fileIcons` stores as `icon`; `None` for one the app does
    /// not know.
    pub(crate) fn from_key(icon: &str) -> Option<Self> {
        if let Some(choice) = ART_CHOICES.iter().find(|choice| choice.key == icon) {
            return Some(ChosenIcon::Art(choice.art));
        }
        ox_core::settings::is_file_icon(icon).then(|| ChosenIcon::Picture(icon.to_owned()))
    }
}

/// The kind of item the usual art `usual` stands for, as `fileIcons`
/// names it; `None` for art no choice replaces, such as a network share.
/// A standard folder is a folder.
pub(crate) fn kind_of(usual: Art) -> Option<&'static str> {
    Some(match usual {
        Art::Folder | Art::StandardFolder(_) => "folder",
        Art::ZipFolder => "zip",
        Art::File(file_type) => type_key(file_type),
        _ => return None,
    })
}

/// The name `fileIcons` gives files of `file_type`, as a kind and as a
/// picture.
const fn type_key(file_type: FileType) -> &'static str {
    match file_type {
        FileType::Document => "document",
        FileType::Text(_) => "text",
        FileType::WordProcessing(_) => "word-processing",
        FileType::Spreadsheet(_) => "spreadsheet",
        FileType::Presentation(_) => "presentation",
        FileType::Pdf => "pdf",
        FileType::Image => "image",
        FileType::Design(_) => "design",
        FileType::Video => "video",
        FileType::Audio => "audio",
        FileType::Code(_) => "code",
        FileType::Script(_) => "script",
        FileType::Web(_) => "web",
        FileType::Executable => "program",
        FileType::Package => "package",
        FileType::Archive(_) => "archive",
        FileType::DiscImage(_) => "disc-image",
        FileType::Font => "font",
        FileType::Ebook => "ebook",
        FileType::Mail => "mail",
        FileType::Calendar => "calendar",
        FileType::Contact => "contact",
        FileType::Certificate => "certificate",
        FileType::Database => "database",
        FileType::Model3D => "3d-model",
        FileType::Config(_) => "config",
        FileType::Shortcut => "shortcut",
    }
}

/// What choosing the picture `choice` saves for `kind`: `None`, the usual
/// icon, when it is the kind's own picture, so the formats of a family
/// keep their own labels (an ODS sheet stays "ODS" when the spreadsheet
/// picture is chosen for spreadsheets) and a folder stays the folder;
/// otherwise the picture. A file name ending keeps any picture chosen.
pub(crate) fn saved_choice(kind: &str, choice: &str) -> Option<String> {
    let own = choice == kind || (kind == "zip" && choice == "zip-folder");
    (!own).then(|| choice.to_owned())
}

/// Counts a new generation without a change of the chosen icons, for
/// another source of the same icons: Windows icon files were read or
/// turned off (LOOK-030), so a view draws its items again.
pub(crate) fn count_new_generation() {
    GENERATION.set(GENERATION.get().wrapping_add(1));
}

/// Follows the icons chosen in `icons`, counting a new generation when
/// they changed.
pub(crate) fn follow(icons: &FileIcons) {
    let changed = CHOSEN.with_borrow_mut(|chosen| {
        if chosen == icons {
            return false;
        }
        chosen.clone_from(icons);
        true
    });
    if changed {
        GENERATION.set(GENERATION.get().wrapping_add(1));
    }
}

/// How many times the chosen icons changed, so a view can tell whether
/// the icons it drew are still the chosen ones.
pub(crate) fn generation() -> u32 {
    GENERATION.get()
}

/// The icon chosen for an item called `name` whose usual art is `usual`:
/// the one for the longest matching name ending, else the one for its
/// kind. `None` when none was chosen.
fn chosen_for(name: &str, usual: Art) -> Option<ChosenIcon> {
    let kind = kind_of(usual)?;
    CHOSEN.with_borrow(|chosen| {
        let by_ending = (!matches!(usual, Art::Folder | Art::StandardFolder(_)))
            .then(|| {
                let name = name.to_lowercase();
                chosen
                    .iter()
                    .filter(|(ending, _)| ending.starts_with('.') && name.ends_with(ending.as_str()))
                    .max_by_key(|(ending, _)| ending.len())
                    .map(|(_, icon)| icon)
            })
            .flatten();
        by_ending
            .or_else(|| chosen.get(kind))
            .and_then(|icon| ChosenIcon::from_key(icon))
    })
}

/// The art an item called `name` shows instead of its usual art `usual`:
/// the picture chosen for it, naming its format only when that is the
/// item's, or `usual` when none was, or when a picture of the user's
/// stands in its place.
pub(crate) fn art_for(name: &str, usual: Art) -> Art {
    match chosen_for(name, usual) {
        Some(ChosenIcon::Art(art)) => art.chosen_for(usual),
        Some(ChosenIcon::Picture(_)) | None => usual,
    }
}

/// The location of the picture of the user's that `entry` shows in its
/// icon's place, if one was chosen for it.
pub(crate) fn picture_for(entry: &Entry) -> Option<String> {
    if entry.is_virtual {
        return None;
    }
    match chosen_for(&entry.name, Art::usual_for_entry(entry))? {
        ChosenIcon::Picture(uri) => Some(uri),
        ChosenIcon::Art(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use ox_core::settings::{FILE_ICON_ARTS, FILE_ICON_KINDS};

    use super::*;

    /// Every file type is a kind the list offers and a picture it offers,
    /// under the names ox-core keeps, in the same order, so a choice made
    /// for any type is saved and read back. The formats of a family, DOC
    /// and ODT for one, are one kind, offered with the first format's
    /// picture.
    ///
    /// parity: LOOK-029
    #[test]
    fn every_type_is_a_kind_and_a_picture_ox_core_keeps() {
        let choices: Vec<&str> = ART_CHOICES.iter().map(|choice| choice.key).collect();
        assert_eq!(choices, FILE_ICON_ARTS, "the pictures, in the list's order");
        let mut kinds = std::collections::HashSet::new();
        for file_type in FileType::all() {
            let kind = kind_of(Art::File(file_type)).expect("every type is a kind");
            assert!(FILE_ICON_KINDS.contains(&kind), "{file_type:?} is kept as {kind}");
            let choice = ART_CHOICES
                .iter()
                .find(|choice| choice.key == kind)
                .unwrap_or_else(|| panic!("{kind} is offered as a picture"));
            let Art::File(offered) = choice.art else {
                panic!("{kind}'s picture is a file type's");
            };
            assert_eq!(
                kind_of(Art::File(offered)),
                Some(kind),
                "{kind}'s picture is of its kind"
            );
            kinds.insert(kind);
        }
        assert_eq!(
            FILE_ICON_KINDS.len(),
            kinds.len() + 2,
            "folders, ZIP archives and the kinds of file"
        );
    }

    /// Choosing a kind's own picture keeps its usual icon, so each format
    /// of a family keeps its label; any other picture, and any picture for
    /// a file name ending, is saved.
    ///
    /// parity: LOOK-029
    #[test]
    fn choosing_a_kinds_own_picture_keeps_its_usual_icon() {
        assert_eq!(saved_choice("spreadsheet", "spreadsheet"), None);
        assert_eq!(saved_choice("word-processing", "word-processing"), None);
        assert_eq!(saved_choice("design", "design"), None);
        assert_eq!(saved_choice("folder", "folder"), None);
        assert_eq!(saved_choice("zip", "zip-folder"), None);
        assert_eq!(saved_choice("spreadsheet", "text").as_deref(), Some("text"));
        assert_eq!(
            saved_choice("zip", "zip-document").as_deref(),
            Some("zip-document")
        );
        assert_eq!(
            saved_choice(".csv", "spreadsheet").as_deref(),
            Some("spreadsheet")
        );
        for choice in ART_CHOICES {
            if let Art::File(file_type) = choice.art {
                let kind = kind_of(Art::File(file_type)).expect("a kind");
                assert_eq!(saved_choice(kind, choice.key), None, "{kind}'s own picture");
            }
        }
    }
}
