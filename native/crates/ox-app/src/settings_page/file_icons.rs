// SPDX-License-Identifier: AGPL-3.0-only
//! File icons (LOOK-029), the folded Icons group of the Appearance page:
//! the icon each kind of item shows, for people who cannot tell a ZIP
//! archive from a folder, or one type from another, by its usual icon.
//!
//! A row for folders, ZIP archives and each type the colour icons show
//! has the icon its items show now, Change..., which offers the app's
//! pictures and Browse for a picture..., and Reset while another icon is
//! chosen. "File name endings" gives files that end a certain way, such
//! as `.iso` or `.tar.gz`, an icon of their own. Each choice is saved at
//! once in `fileIcons` and every window draws its items again
//! ([`crate::icons::file_icons`]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use ox_core::settings::{file_name_ending, Preferences, PreferencesUpdate};

use super::bindings::PreferenceBinding;
use super::group::SettingsGroup;
use super::parts;
use super::row::{ControlName, RowLayout, SettingRow};
use super::search::RowText;
use super::{SettingsPage, MESSAGE};
use crate::folder_view::icon_texture;
use crate::icons::file_icons::{ChosenIcon, ART_CHOICES};
use crate::icons::{
    self, ArchiveFormat, Art, ArtImage, CodeFormat, ConfigFormat, DesignFormat, DiscFormat, FileType, Icon,
    PlainFormat, ScriptFormat, SheetFormat, SlideFormat, TextFormat, WebFormat,
};
use crate::window::ButtonStyle;

/// Names the kind a chooser saves its choice for, when there is one.
type KindOf = Rc<dyn Fn() -> Option<String>>;

/// The size the rows and the chooser show icons at.
const ICON_SIZE: i32 = 32;
/// The chevron of Change... (`.select .ico{width:12px}` in the mockup).
const CHEVRON_GLYPH: i32 = 12;

/// A kind of item the list offers: its `fileIcons` name, the art its
/// items show when no icon is chosen, and its row's words.
struct Kind {
    key: &'static str,
    usual: Art,
    text: RowText,
}

/// The kinds, in the list's order.
static KINDS: [Kind; 29] = [
    Kind {
        key: "folder",
        usual: Art::Folder,
        text: RowText {
            title: "Folder icon",
            description: "Every folder, unless you gave it its own icon in its Properties.",
            keywords: "file icons icon folder folders directory kind type change vision accessibility \
                       tell apart",
        },
    },
    Kind {
        key: "zip",
        usual: Art::ZipFolder,
        text: RowText {
            title: "ZIP archive icon",
            description: ".zip files, which look like folders unless you choose another icon.",
            keywords: "file icons icon zip archive archives compressed folder zipped kind type change \
                       vision accessibility tell apart",
        },
    },
    Kind {
        key: "document",
        usual: Art::File(FileType::Document),
        text: RowText {
            title: "Document icon",
            description: "Files of no other type.",
            keywords: "file icons icon document documents unknown other generic kind type change",
        },
    },
    Kind {
        key: "text",
        usual: Art::File(FileType::Text(PlainFormat::Other)),
        text: RowText {
            title: "Text file icon",
            description: ".txt, .md, .log and .rst files.",
            keywords: "file icons icon text txt markdown md log kind type change",
        },
    },
    Kind {
        key: "word-processing",
        usual: Art::File(FileType::WordProcessing(TextFormat::Other)),
        text: RowText {
            title: "Word-processing document icon",
            description: ".docx, .doc, .odt, .rtf and other word-processing documents.",
            keywords: "file icons icon word processing document documents docx doc odt rtf writer \
                       kind type change",
        },
    },
    Kind {
        key: "spreadsheet",
        usual: Art::File(FileType::Spreadsheet(SheetFormat::Other)),
        text: RowText {
            title: "Spreadsheet icon",
            description: ".ods, .xlsx, .xls, .csv, .tsv and other spreadsheets.",
            keywords: "file icons icon spreadsheet spreadsheets excel calc csv xlsx ods kind type change",
        },
    },
    Kind {
        key: "presentation",
        usual: Art::File(FileType::Presentation(SlideFormat::Other)),
        text: RowText {
            title: "Presentation icon",
            description: ".pptx, .ppt, .odp and other slide presentations.",
            keywords: "file icons icon presentation presentations slides slide show pptx ppt odp \
                       impress kind type change",
        },
    },
    Kind {
        key: "pdf",
        usual: Art::File(FileType::Pdf),
        text: RowText {
            title: "PDF icon",
            description: ".pdf files.",
            keywords: "file icons icon pdf portable document kind type change",
        },
    },
    Kind {
        key: "image",
        usual: Art::File(FileType::Image),
        text: RowText {
            title: "Picture icon",
            description: "Pictures that show no preview.",
            keywords: "file icons icon picture pictures image images photo png jpg kind type change",
        },
    },
    Kind {
        key: "design",
        usual: Art::File(FileType::Design(DesignFormat::Other)),
        text: RowText {
            title: "Design file icon",
            description: ".psd, .ai, .eps, .indd, .xcf, .kra and .ora design files.",
            keywords: "file icons icon design drawing layout layers psd ai eps postscript indd xcf gimp \
                       kra krita ora openraster kind type change",
        },
    },
    Kind {
        key: "video",
        usual: Art::File(FileType::Video),
        text: RowText {
            title: "Video icon",
            description: "Videos that show no preview.",
            keywords: "file icons icon video videos movie mp4 mkv kind type change",
        },
    },
    Kind {
        key: "audio",
        usual: Art::File(FileType::Audio),
        text: RowText {
            title: "Music icon",
            description: ".mp3, .flac, .ogg, .wav and other audio files.",
            keywords: "file icons icon music audio song mp3 flac kind type change",
        },
    },
    Kind {
        key: "code",
        usual: Art::File(FileType::Code(CodeFormat::Other)),
        text: RowText {
            title: "Code icon",
            description: "Source code, JSON, XML and similar files.",
            keywords: "file icons icon code source json xml yaml toml kind type change",
        },
    },
    Kind {
        key: "script",
        usual: Art::File(FileType::Script(ScriptFormat::Other)),
        text: RowText {
            title: "Script icon",
            description: "Shell, batch and PowerShell scripts, such as .sh, .bat and .ps1 files.",
            keywords: "file icons icon script scripts shell bash batch powershell sh bat ps1 terminal \
                       kind type change",
        },
    },
    Kind {
        key: "web",
        usual: Art::File(FileType::Web(WebFormat::Other)),
        text: RowText {
            title: "Web page icon",
            description: ".html and .htm pages, saved web pages and Internet shortcuts (.url).",
            keywords: "file icons icon web page pages html htm internet shortcut url browser globe \
                       kind type change",
        },
    },
    Kind {
        key: "program",
        usual: Art::File(FileType::Executable),
        text: RowText {
            title: "Program icon",
            description: ".exe files, AppImages and other programs.",
            keywords: "file icons icon program programs application app executable exe appimage kind \
                       type change",
        },
    },
    Kind {
        key: "package",
        usual: Art::File(FileType::Package),
        text: RowText {
            title: "Installer package icon",
            description: ".msi, .deb, .rpm, Flatpak and other installer packages.",
            keywords: "file icons icon installer package packages setup msi deb rpm flatpak snap apk \
                       kind type change",
        },
    },
    Kind {
        key: "archive",
        usual: Art::File(FileType::Archive(ArchiveFormat::Other)),
        text: RowText {
            title: "Archive icon",
            description: ".7z, .tar.gz, .rar and other archives except ZIP archives.",
            keywords: "file icons icon archive archives compressed 7z tar gz rar zipper kind type \
                       change",
        },
    },
    Kind {
        key: "disc-image",
        usual: Art::File(FileType::DiscImage(DiscFormat::Other)),
        text: RowText {
            title: "Disc image icon",
            description: ".iso and .img disc images and virtual disks.",
            keywords: "file icons icon disc disk image images iso img vhd qcow2 dmg cd dvd kind type \
                       change",
        },
    },
    Kind {
        key: "font",
        usual: Art::File(FileType::Font),
        text: RowText {
            title: "Font icon",
            description: ".ttf, .otf, .woff and other fonts.",
            keywords: "file icons icon font fonts typeface ttf otf woff kind type change",
        },
    },
    Kind {
        key: "ebook",
        usual: Art::File(FileType::Ebook),
        text: RowText {
            title: "E-book icon",
            description: ".epub, .mobi and other e-books and comic books.",
            keywords: "file icons icon ebook ebooks e-book book books epub mobi comic kind type \
                       change",
        },
    },
    Kind {
        key: "mail",
        usual: Art::File(FileType::Mail),
        text: RowText {
            title: "E-mail icon",
            description: ".eml and .msg messages and .mbox mailboxes.",
            keywords: "file icons icon email e-mail mail message messages eml msg mbox envelope kind \
                       type change",
        },
    },
    Kind {
        key: "calendar",
        usual: Art::File(FileType::Calendar),
        text: RowText {
            title: "Calendar icon",
            description: ".ics calendars and events.",
            keywords: "file icons icon calendar calendars event events ics ical kind type change",
        },
    },
    Kind {
        key: "contact",
        usual: Art::File(FileType::Contact),
        text: RowText {
            title: "Contact icon",
            description: ".vcf contacts.",
            keywords: "file icons icon contact contacts vcard vcf address card kind type change",
        },
    },
    Kind {
        key: "certificate",
        usual: Art::File(FileType::Certificate),
        text: RowText {
            title: "Certificate and key icon",
            description: ".crt, .pem and .p12 certificates, keys and signatures.",
            keywords: "file icons icon certificate certificates key keys signature crt pem p12 pfx \
                       gpg seal kind type change",
        },
    },
    Kind {
        key: "database",
        usual: Art::File(FileType::Database),
        text: RowText {
            title: "Database icon",
            description: ".db, .sqlite, .mdb and .odb databases.",
            keywords: "file icons icon database databases db sqlite mdb access base kind type change",
        },
    },
    Kind {
        key: "3d-model",
        usual: Art::File(FileType::Model3D),
        text: RowText {
            title: "3D model icon",
            description: ".stl, .obj, .3mf, .gltf and other 3D models.",
            keywords: "file icons icon 3d model models stl obj 3mf gltf blend cube print kind type \
                       change",
        },
    },
    Kind {
        key: "config",
        usual: Art::File(FileType::Config(ConfigFormat::Other)),
        text: RowText {
            title: "Settings file icon",
            description:
                ".ini, .conf and .cfg settings files, and system files such as .dll and .so libraries.",
            keywords: "file icons icon settings configuration config ini conf cfg system dll so \
                       library gear kind type change",
        },
    },
    Kind {
        key: "shortcut",
        usual: Art::File(FileType::Shortcut),
        text: RowText {
            title: "Shortcut icon",
            description: ".desktop launchers and Windows shortcuts (.lnk).",
            keywords: "file icons icon shortcut shortcuts launcher desktop lnk link kind type change",
        },
    },
];

const DIRECTORY_FILE_ICONS: RowText = RowText {
    title: "Keep custom folder icons in the folder",
    description: "A folder's icon chosen in its Properties is also saved in a hidden .directory file in \
                  the folder, as KDE's Dolphin does, so the icon stays with the folder and Dolphin shows \
                  it too. A folder whose .directory names an icon shows that icon; one chosen in \
                  OpenXplorer comes first. Windows keeps folder icons its own way, so this is off in \
                  Pure Windows mode.",
    keywords: "folder icon custom directory .directory dolphin kde desktop entry keep in folder portable",
};

const FORMAT_NAMES: RowText = RowText {
    title: "Show format names on file icons",
    description: "Icons name the file's format, such as PDF, XLS or ISO, at medium sizes and up. Off, \
                  every file shows its type's icon without a name, as Windows 11 does, so this is off \
                  in Pure Windows mode.",
    keywords: "file icons icon format name names label labels type pdf docx xlsx iso 7z \
               letters text windows",
};

const ENDINGS: RowText = RowText {
    title: "File name endings",
    description: "Give files whose names end a certain way, such as .iso or .tar.gz, an icon of their \
                  own. It takes the place of their type's icon.",
    keywords: "file icons icon ending endings suffix name type custom add iso tar gz",
};

/// The Icons group, folded away: what most people never change.
pub(super) fn group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new_folded(&ox_core::i18n::gettext("Icons"));
    // Before the rows' own followers, which draw file-type pictures.
    page.follow_preferences(follow_format_names);
    for kind in &KINDS {
        group.add_row(&kind_row(page, kind));
        if kind.key == "folder" {
            // Beside the folder icon, where a folder's own icon is
            // mentioned.
            group.add_row(&page.switch_row(
                DIRECTORY_FILE_ICONS,
                PreferenceBinding {
                    read: |preferences| preferences.directory_file_icons,
                    write: |on| PreferencesUpdate {
                        directory_file_icons: Some(on),
                        ..PreferencesUpdate::default()
                    },
                },
            ));
        }
    }
    // After the kinds' icons, whose pictures it changes (LOOK-015).
    group.add_row(&page.switch_row(
        FORMAT_NAMES,
        PreferenceBinding {
            read: |preferences| preferences.format_names_on_icons,
            write: |on| PreferencesUpdate {
                format_names_on_icons: Some(on),
                ..PreferencesUpdate::default()
            },
        },
    ));
    group.add_row(&endings_row(page));
    // Windows icon files, one more source of the same icons, after the
    // choices above, which win over them (LOOK-030).
    for row in super::appearance::icon_files_rows(page) {
        group.add_row(&row);
    }
    group
}

/// The row of `kind`: the icon its items show, Reset while another is
/// chosen, and Change....
fn kind_row(page: &SettingsPage, kind: &'static Kind) -> SettingRow {
    let row = SettingRow::new(kind.text);
    let shown = ShownIcon::new(kind.usual);
    let reset = parts::button(&ox_core::i18n::gettext("Reset"), ButtonStyle::Bordered);
    reset.connect_clicked(glib::clone!(
        #[weak]
        page,
        move |_| page.save_file_icon(kind.key.to_owned(), None)
    ));
    let change = chooser(
        page,
        &ox_core::i18n::gettext("Change…"),
        Rc::new(|| Some(kind.key.to_owned())),
    );
    page.follow_preferences(glib::clone!(
        #[weak]
        reset,
        #[strong]
        shown,
        move |preferences| {
            let chosen = preferences.file_icons.get(kind.key);
            shown.show(chosen.map(String::as_str));
            reset.set_visible(chosen.is_some());
        }
    ));
    row.add_control(&shown.widget, ControlName::OwnLabel);
    row.add_control(&reset, ControlName::OwnLabel);
    row.add_control(&change, ControlName::OwnLabel);
    row
}

/// "File name endings": a line for each ending with an icon of its own,
/// then a box to type another and Choose icon....
fn endings_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::new(ENDINGS);
    row.set_roomy_layout(RowLayout::ControlsBelow);
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .hexpand(true)
        .css_classes(["file-icon-endings"])
        .build();
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 4);
    column.append(&lines);
    let entry = gtk::Entry::builder()
        .placeholder_text(ox_core::i18n::gettext("Ending, such as .iso"))
        .width_chars(18)
        .valign(gtk::Align::Center)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::gettext(
        "File name ending",
    ))]);
    let typed = entry.downgrade();
    let add = chooser(
        page,
        &ox_core::i18n::gettext("Choose icon…"),
        Rc::new(move || typed.upgrade().and_then(|entry| file_name_ending(&entry.text()))),
    );
    add.set_sensitive(false);
    entry.connect_changed(glib::clone!(
        #[weak]
        add,
        move |entry| add.set_sensitive(file_name_ending(&entry.text()).is_some())
    ));
    let adding = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    adding.append(&entry);
    adding.append(&add);
    column.append(&adding);
    page.follow_preferences(glib::clone!(
        #[weak]
        page,
        #[weak]
        lines,
        #[weak]
        entry,
        move |preferences| {
            show_endings(&page, &lines, preferences);
            // An ending just given an icon has its own line now.
            if file_name_ending(&entry.text())
                .is_some_and(|ending| preferences.file_icons.contains_key(&ending))
            {
                entry.set_text("");
            }
        }
    ));
    row.add_control(&column, ControlName::OwnLabel);
    row
}

/// Fills `lines` with a line for each ending `preferences` give an icon:
/// the icon, the ending, Change... and Remove.
fn show_endings(page: &SettingsPage, lines: &gtk::Box, preferences: &Preferences) {
    while let Some(line) = lines.first_child() {
        lines.remove(&line);
    }
    let endings = preferences
        .file_icons
        .iter()
        .filter(|(ending, _)| ending.starts_with('.'));
    for (ending, icon) in endings {
        let line = gtk::Box::builder()
            .spacing(8)
            .css_classes(["file-icon-ending"])
            .build();
        let shown = ShownIcon::new(usual_art(ending));
        shown.show(Some(icon));
        line.append(&shown.widget);
        let name = gtk::Label::builder()
            .label(ending)
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["file-icon-ending-name"])
            .build();
        line.append(&name);
        let key = ending.clone();
        let change = chooser(
            page,
            &ox_core::i18n::gettext("Change…"),
            Rc::new(move || Some(key.clone())),
        );
        change.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::format_message(
            "Change the icon of {ending} files",
            &[("ending", ending)],
        ))]);
        line.append(&change);
        let remove = parts::button(&ox_core::i18n::gettext("Remove"), ButtonStyle::Bordered);
        remove.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::format_message(
            "Remove the icon of {ending} files",
            &[("ending", ending)],
        ))]);
        let key = ending.clone();
        remove.connect_clicked(glib::clone!(
            #[weak]
            page,
            move |_| page.save_file_icon(key.clone(), None)
        ));
        line.append(&remove);
        lines.append(&line);
    }
}

/// Follows "Show format names on file icons" before the page draws a
/// file-type picture, whether the window's follower (`view_style.rs`) ran
/// before this page's or not: the pictures read the setting as they are
/// drawn, and following it twice counts one change.
fn follow_format_names(preferences: &Preferences) {
    icons::follow_format_names(preferences.format_names_on_icons);
}

/// The art items of `kind`, a kind of the list or a file name ending, show
/// when no icon is chosen.
fn usual_art(kind: &str) -> Art {
    KINDS
        .iter()
        .find(|listed| listed.key == kind)
        .map_or_else(|| Art::usual_for_file_name(kind), |listed| listed.usual)
}

/// The icon a row shows: the app's art, or a picture of the user's.
#[derive(Clone)]
struct ShownIcon {
    widget: gtk::Box,
    art: ArtImage,
    picture: gtk::Image,
    usual: Art,
    /// Counts what the row was asked to show, so a picture that loads
    /// after the row moved on to another icon is dropped.
    shown: Rc<Cell<u32>>,
}

impl ShownIcon {
    fn new(usual: Art) -> Self {
        // An image named for what it shows, so screen readers tell the
        // icon chosen now.
        let widget = gtk::Box::builder()
            .valign(gtk::Align::Center)
            .css_classes(["file-icon-shown"])
            .accessible_role(gtk::AccessibleRole::Img)
            .build();
        let art = ArtImage::new(usual, ICON_SIZE);
        let picture = gtk::Image::builder()
            .pixel_size(ICON_SIZE)
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        widget.append(&art);
        widget.append(&picture);
        Self {
            widget,
            art,
            picture,
            usual,
            shown: Rc::default(),
        }
    }

    /// Shows the icon `fileIcons` holds as `icon`, or the usual art for
    /// `None` or an icon the app does not know.
    fn show(&self, icon: Option<&str>) {
        let chosen = icon.and_then(ChosenIcon::from_key);
        let name = match &chosen {
            Some(ChosenIcon::Picture(_)) => ox_core::i18n::gettext("A picture of yours"),
            Some(ChosenIcon::Art(art)) => art_name(*art),
            None => art_name(self.usual),
        };
        self.widget
            .update_property(&[gtk::accessible::Property::Label(&name)]);
        match chosen {
            Some(ChosenIcon::Picture(uri)) => {
                // The usual art until the picture is read, as the file list
                // reads it.
                self.show_art(self.usual);
                let asked = self.shown.get();
                let row = self.clone();
                glib::spawn_future_local(async move {
                    let texture = icon_texture(uri).await;
                    if let Some(texture) = texture.filter(|_| row.shown.get() == asked) {
                        row.picture.set_paintable(Some(&texture));
                        row.picture.set_visible(true);
                        row.art.set_visible(false);
                    }
                });
            }
            Some(ChosenIcon::Art(art)) => self.show_art(art.chosen_for(self.usual)),
            None => self.show_art(self.usual),
        }
    }

    fn show_art(&self, art: Art) {
        self.shown.set(self.shown.get().wrapping_add(1));
        self.art.set_art(art, ICON_SIZE);
        self.art.set_visible(true);
        self.picture.set_visible(false);
    }
}

/// The translated name of the app's picture `art`, as the chooser names it.
fn art_name(art: Art) -> String {
    ART_CHOICES
        .iter()
        .find(|choice| choice.art == art)
        .map(|choice| ox_core::i18n::gettext(choice.name))
        .unwrap_or_default()
}

/// A button called `label` whose popover offers the app's pictures and
/// Browse for a picture...; a choice is saved for the kind `kind` names
/// then, if any.
fn chooser(page: &SettingsPage, label: &str, kind: KindOf) -> gtk::MenuButton {
    // The bundled chevron, as the settings drop-downs show it: GTK's own
    // arrow comes from the desktop's icon theme.
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Label::new(Some(label)));
    content.append(&icons::image(Icon::ChevronDown16, CHEVRON_GLYPH));
    let button = gtk::MenuButton::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .css_classes([
            "setting-button",
            ButtonStyle::Bordered.css_class(),
            "file-icon-change",
        ])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .css_classes(["file-icon-chooser"])
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(5)
        .max_children_per_line(5)
        .homogeneous(true)
        .row_spacing(4)
        .column_spacing(4)
        .build();
    let mut choices = ChoiceTiles::new();
    for choice in ART_CHOICES {
        let name = ox_core::i18n::gettext(choice.name);
        let tile = gtk::Button::builder()
            .child(&ArtImage::new(choice.art, ICON_SIZE))
            .tooltip_text(&name)
            .css_classes(["file-icon-choice"])
            .build();
        tile.update_property(&[gtk::accessible::Property::Label(&name)]);
        let kind = Rc::clone(&kind);
        tile.connect_clicked(glib::clone!(
            #[weak]
            page,
            #[weak]
            popover,
            move |_| {
                popover.popdown();
                if let Some(kind) = kind() {
                    page.save_file_icon(kind, Some(choice.key.to_owned()));
                }
            }
        ));
        grid.append(&tile);
        choices.push((choice.key, choice.art, tile.downgrade()));
    }
    content.append(&grid);
    let browse = parts::button(
        &ox_core::i18n::gettext("Browse for a picture…"),
        ButtonStyle::Bordered,
    );
    browse.add_css_class("file-icon-browse");
    let browsing = Rc::clone(&kind);
    browse.connect_clicked(glib::clone!(
        #[weak]
        page,
        #[weak]
        popover,
        move |_| {
            popover.popdown();
            if let Some(kind) = browsing() {
                page.browse_for_file_icon(kind);
            }
        }
    ));
    content.append(&browse);
    popover.set_child(Some(&content));
    // The icon chosen now is marked each time the chooser opens, and the
    // pictures are drawn as "Show format names on file icons" says now.
    let marking = kind;
    popover.connect_show(glib::clone!(
        #[weak]
        page,
        move |_| {
            let preferences = page.context().settings_data().preferences;
            follow_format_names(&preferences);
            let kind = marking();
            let usual = kind.as_deref().map(usual_art);
            let chosen = kind.and_then(|kind| preferences.file_icons.get(&kind).cloned());
            show_choices(&choices, usual, chosen.as_deref());
        }
    ));
    button.set_popover(Some(&popover));
    button
}

/// The chooser's tiles, each the key `fileIcons` saves it under, its art
/// and its button.
type ChoiceTiles = Vec<(&'static str, Art, glib::WeakRef<gtk::Button>)>;

/// Draws the chooser's `choices` as items whose usual art is `usual` show
/// them now, and marks the one `fileIcons` holds as `chosen`.
fn show_choices(choices: &ChoiceTiles, usual: Option<Art>, chosen: Option<&str>) {
    for (key, art, tile) in choices
        .iter()
        .filter_map(|(key, art, tile)| Some((key, *art, tile.upgrade()?)))
    {
        if let Some(image) = tile.child().and_downcast::<ArtImage>() {
            image.set_art(usual.map_or(art, |usual| art.chosen_for(usual)), ICON_SIZE);
        }
        let is_chosen = chosen == Some(*key);
        if is_chosen {
            tile.add_css_class("chosen");
        } else {
            tile.remove_css_class("chosen");
        }
        // Screen readers tell the chosen one by its state.
        let pressed = if is_chosen {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        };
        tile.update_state(&[gtk::accessible::State::Pressed(pressed)]);
    }
}

thread_local! {
    /// How many icons were asked for each kind, so a picture still being
    /// read is not saved over an icon asked for after it.
    static ASKED: RefCell<HashMap<String, u32>> = RefCell::default();
}

/// Counts a new icon asked for `kind`, returning its number.
fn ask_for_icon(kind: &str) -> u32 {
    ASKED.with_borrow_mut(|asked| {
        let count = asked.entry(kind.to_owned()).or_default();
        *count = count.wrapping_add(1);
        *count
    })
}

impl SettingsPage {
    /// Gives the items of `kind` the icon `icon`, or their usual one with
    /// `None` or the kind's own picture
    /// ([`saved_choice`](crate::icons::file_icons::saved_choice)); every
    /// window draws its items again once it is saved.
    fn save_file_icon(&self, kind: String, icon: Option<String>) {
        let icon = icon.and_then(|icon| crate::icons::file_icons::saved_choice(&kind, &icon));
        ask_for_icon(&kind);
        let page = self.downgrade();
        let change: crate::settings_store::Change =
            Box::new(move |settings| settings.set_file_icon(&kind, icon.as_deref()).map(|_| ()));
        self.context().change_settings(change, move |result| {
            let (Err(error), Some(page)) = (result, page.upgrade()) else {
                return;
            };
            let message = ox_core::i18n::format_message(
                "The icon could not be saved: {error}",
                &[("error", &error.to_string())],
            );
            page.emit_by_name::<()>(MESSAGE, &[&message]);
        });
    }

    /// Asks for a picture of the user's and makes it the icon of `kind`.
    fn browse_for_file_icon(&self, kind: String) {
        let images = gtk::FileFilter::new();
        images.set_name(Some(&ox_core::i18n::gettext("Images")));
        images.add_mime_type("image/*");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&images);
        let dialog = gtk::FileDialog::builder()
            .title(ox_core::i18n::gettext("Choose an Icon"))
            .modal(true)
            .filters(&filters)
            .build();
        let window = self.root().and_downcast::<gtk::Window>();
        let page = self.downgrade();
        glib::spawn_future_local(async move {
            let Ok(chosen) = dialog.open_future(window.as_ref()).await else {
                return;
            };
            let Some(path) = chosen.path() else {
                return;
            };
            let uri = gio::File::for_path(path).uri().to_string();
            let saved = |page: &SettingsPage| {
                let icons = page.context().settings_data().preferences.file_icons;
                icons.get(&kind).cloned()
            };
            let Some(before) = page.upgrade().map(|page| saved(&page)) else {
                return;
            };
            let asked = ask_for_icon(&kind);
            // Only a picture the file list can show, read as it reads one.
            let readable = icon_texture(uri.clone()).await.is_some();
            // An icon asked for the kind while the picture was read wins,
            // here or saved by another window of the app.
            let current = ASKED.with_borrow(|asked| asked.get(&kind).copied());
            let Some(page) = page
                .upgrade()
                .filter(|page| current == Some(asked) && saved(page) == before)
            else {
                return;
            };
            if readable {
                page.save_file_icon(kind, Some(uri));
            } else {
                let message = ox_core::i18n::gettext("This picture cannot be used as an icon.");
                page.emit_by_name::<()>(MESSAGE, &[&message]);
            }
        });
    }
}
