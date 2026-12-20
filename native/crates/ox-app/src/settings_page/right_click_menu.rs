// SPDX-License-Identifier: AGPL-3.0-only
//! The Customize right-click menu page (CMD-047): where each command of
//! the right-click menu goes, and where the commands of each source go
//! together.
//!
//! Settings > Menus & shortcuts > "Customize right-click menu" opens it.
//! Each command is listed in its group, as the menus group them, with a
//! drop-down: Windows' own commands are "In the menu" or "Hidden" (Cut,
//! Copy, Rename, Share and Delete "Shown" or "Hidden"), the others can
//! also go "In a submenu" of their source. The service actions' and the
//! app's own commands go "In a submenu", "In their own section" or "Mixed
//! in" with Windows'. A search field narrows the list, each group has a
//! Reset, and Reset all puts back every choice. The App extensions follow
//! Windows' own switches on the Menus & shortcuts page instead.
//!
//! The choices are `menuPlacements` and `menuSources`, except in Windows
//! 11 · Compact actions, where Send to, Create shortcut and Copy as path
//! are Windows' own switches. The classic menu is flat, so there each
//! command is "Shown" or "Hidden" and the sources' rows are hidden. While
//! "Use my right-click menu changes" (`useCustomMenu`) is off, as Pure
//! Windows mode turns it, the page says so, hides the sources' rows and
//! changes nothing; the choices stay saved.
//!
//! A preview shows the menu as the choices lay it out, for a file, a
//! folder, blank space or a drive, built by the menu's own code and drawn
//! with its own rows (`window::right_click_menu_preview`), with its number
//! of rows. A wide window keeps it in a column beside the list that stays
//! while the list scrolls; a narrow one folds it into a section above the
//! list. Menus & shortcuts shows one too, beside Windows' switches.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use ox_core::settings::{MenuUpdate, Placement, Preferences, SourcePlacement};

use super::bindings::Choice;
use super::group::SettingsGroup;
use super::menus_shortcuts::menu_update;
use super::parts;
use super::row::{ControlName, PageWidth, SettingRow};
use super::search::{RowText, SearchQuery};
use super::section::{PageKind, SettingsSection};
use super::SettingsPage;
use crate::window::{
    compact_leaves_out, right_click_menu_preview, windows_switch, MenuArrangement, MenuCommand, MenuGroup,
    MenuSource, PreviewSubject, RightClickLayout,
};

/// The page's line under its title.
const LEAD: &str = crate::i18n::message_id(
    "Choose where each command of the right-click menu goes. Reset puts back where Windows 11 and \
     OpenXplorer put it.",
);

/// What the page says while Pure Windows mode turned the changes off.
const OFF_IN_WINDOWS_MODE: &str =
    crate::i18n::message_id("Your right-click menu changes are turned off in Pure Windows mode");

/// What the page says while the user turned the changes off.
const OFF: &str = crate::i18n::message_id(
    "Your right-click menu changes are turned off. Turn on \u{201c}Use my right-click menu \
     changes\u{201d} to use and change them.",
);

/// The choices of Windows' own commands.
const WINDOWS_CHOICES: [Choice<Placement>; 2] = [
    Choice {
        value: Placement::Menu,
        label: crate::i18n::message_id("In the menu"),
    },
    Choice {
        value: Placement::Hidden,
        label: crate::i18n::message_id("Hidden"),
    },
];

/// The choices of the primary actions, the strip's buttons, and of the
/// service actions and the app's own commands in the flat classic menu.
const SHOWN_OR_HIDDEN: [Choice<Placement>; 2] = [
    Choice {
        value: Placement::Menu,
        label: crate::i18n::message_id("Shown"),
    },
    Choice {
        value: Placement::Hidden,
        label: crate::i18n::message_id("Hidden"),
    },
];

/// The choices of the other sources' commands.
const PLACEMENTS: [Choice<Placement>; 3] = [
    Choice {
        value: Placement::Menu,
        label: crate::i18n::message_id("In the menu"),
    },
    Choice {
        value: Placement::Submenu,
        label: crate::i18n::message_id("In a submenu"),
    },
    Choice {
        value: Placement::Hidden,
        label: crate::i18n::message_id("Hidden"),
    },
];

/// Where a source's commands go together.
const SOURCE_CHOICES: [Choice<SourcePlacement>; 3] = [
    Choice {
        value: SourcePlacement::Submenu,
        label: crate::i18n::message_id("In a submenu"),
    },
    Choice {
        value: SourcePlacement::Section,
        label: crate::i18n::message_id("In their own section"),
    },
    Choice {
        value: SourcePlacement::Mixed,
        label: crate::i18n::message_id("Mixed in"),
    },
];

/// The groups the page lists, with their headings, in the menus' order.
const GROUPS: [(MenuGroup, &str); 5] = [
    (MenuGroup::Primary, crate::i18n::message_id("Primary actions")),
    (MenuGroup::Open, crate::i18n::message_id("Open and pin")),
    (MenuGroup::FileActions, crate::i18n::message_id("File actions")),
    (MenuGroup::Services, crate::i18n::message_id("Service actions")),
    (
        MenuGroup::Own,
        crate::i18n::message_id("OpenXplorer's own commands"),
    ),
];

/// The preview's subjects, with the switcher's labels and the menu's
/// name for a screen reader.
const SUBJECTS: [(PreviewSubject, &str, &str); 4] = [
    (
        PreviewSubject::File,
        crate::i18n::message_id("File"),
        crate::i18n::message_id("Right-click menu of a file"),
    ),
    (
        PreviewSubject::Folder,
        crate::i18n::message_id("Folder"),
        crate::i18n::message_id("Right-click menu of a folder"),
    ),
    (
        PreviewSubject::EmptySpace,
        crate::i18n::message_id("Empty space"),
        crate::i18n::message_id("Right-click menu of empty space"),
    ),
    (
        PreviewSubject::Drive,
        crate::i18n::message_id("Drive"),
        crate::i18n::message_id("Right-click menu of a drive"),
    ),
];

/// The most rows a menu shows in full on a small screen, 768 pixels
/// high: more, and it scrolls there.
const ROWS_ON_A_SMALL_SCREEN: usize = 22;

/// The preview of the menu, and where it sits for the window's width.
#[derive(Clone)]
pub(super) struct MenuPreview {
    /// The switcher, the menu's picture and its number of rows.
    pub(super) column: gtk::Box,
    /// Its place in a wide window: a column beside the page, which
    /// scrolls on its own in a short window.
    side: gtk::ScrolledWindow,
    /// The column's box, which holds the preview there.
    side_box: gtk::Box,
    /// Its place in a narrow window: a folded section above the list.
    pub(super) expander: gtk::Expander,
}

impl MenuPreview {
    /// The column beside the page, empty in a narrow window.
    pub(super) fn side(&self) -> &gtk::ScrolledWindow {
        &self.side
    }

    /// Puts the preview beside the list for a `width` with room, else
    /// above it.
    pub(super) fn fit_to_width(&self, width: PageWidth) {
        let narrow = width == PageWidth::Narrow;
        // A folded expander holds its child without parenting it.
        let in_expander = self.expander.child().as_ref() == Some(self.column.upcast_ref());
        let in_side = self.column.parent().as_ref() == Some(self.side_box.upcast_ref());
        if narrow && !in_expander {
            if in_side {
                self.side_box.remove(&self.column);
            }
            self.expander.set_child(Some(&self.column));
        } else if !narrow && !in_side {
            if in_expander {
                self.expander.set_child(None::<&gtk::Widget>);
            }
            self.side_box.append(&self.column);
        }
        self.side.set_visible(!narrow);
        self.expander.set_visible(narrow);
    }
}

/// The preview: a switcher of what the menu is for, the menu's picture
/// and its number of rows, drawn again whenever the preferences change.
pub(super) fn menu_preview(page: &SettingsPage) -> MenuPreview {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["menu-preview-column"])
        .build();
    let switcher = gtk::Box::builder()
        .css_classes(["linked"])
        .accessible_role(gtk::AccessibleRole::Group)
        .build();
    switcher.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::gettext(
        "Show the menu of",
    ))]);
    let picture = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let count = parts::wrapped_label("", "setting-description");
    let subject = Rc::new(Cell::new(PreviewSubject::File));
    let draw = Rc::new(glib::clone!(
        #[weak]
        picture,
        #[weak]
        count,
        #[strong]
        subject,
        move |preferences: &Preferences| {
            while let Some(child) = picture.first_child() {
                picture.remove(&child);
            }
            let (_, _, name) = SUBJECTS
                .into_iter()
                .find(|(shown, _, _)| *shown == subject.get())
                .expect("every subject is listed");
            let (menu, rows) =
                right_click_menu_preview(preferences, subject.get(), &ox_core::i18n::gettext(name));
            picture.append(&menu);
            let mut text = ox_core::i18n::ngettext("{count} row", "{count} rows", rows as u64)
                .replace("{count}", &rows.to_string());
            if rows > ROWS_ON_A_SMALL_SCREEN {
                text = format!("{text} · {}", ox_core::i18n::gettext("scrolls on small screens"));
            }
            count.set_text(&text);
        }
    ));
    let mut first: Option<gtk::ToggleButton> = None;
    for (shown, label, _) in SUBJECTS {
        let button = gtk::ToggleButton::with_label(&ox_core::i18n::gettext(label));
        button.set_group(first.as_ref());
        button.set_active(first.is_none());
        button.connect_toggled(glib::clone!(
            #[weak]
            page,
            #[strong]
            subject,
            #[strong]
            draw,
            move |button| {
                if button.is_active() {
                    subject.set(shown);
                    draw(&page.context().settings_data().preferences);
                }
            }
        ));
        switcher.append(&button);
        first.get_or_insert(button);
    }
    column.append(&switcher);
    column.append(&picture);
    column.append(&count);
    page.follow_preferences(move |preferences| draw(preferences));

    let side_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .width_request(320)
        .margin_top(24)
        .margin_end(24)
        .margin_start(12)
        .build();
    side_box.append(&parts::wrapped_label(
        &ox_core::i18n::gettext("Preview"),
        "setting-title",
    ));
    // Scrolling on its own, so a long menu does not set how short the
    // window can be.
    let side = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&side_box)
        .build();
    let expander = gtk::Expander::builder()
        .label(ox_core::i18n::gettext("Preview"))
        .margin_bottom(12)
        .build();
    MenuPreview {
        column,
        side,
        side_box,
        expander,
    }
}

/// The page's parts that follow the preferences.
struct MenuPage {
    section: SettingsSection,
    notice: parts::OffNotice,
    search: gtk::SearchEntry,
    sources: SettingsGroup,
    /// Whether the sources' rows apply: the changes are on and the menu
    /// is not the flat classic one.
    sources_apply: Cell<bool>,
    reset_all: gtk::Button,
    /// Every choice, made insensitive while the changes are off.
    choices: Vec<gtk::MenuButton>,
    /// The rows of the service actions and the app's own commands, each
    /// with whether it is the classic menu's: one of each command's two
    /// is offered, for the style chosen.
    by_style: Vec<(SettingRow, bool)>,
}

/// The Customize right-click menu page, and its preview of the menu.
pub(super) fn build(page: &SettingsPage) -> (SettingsSection, MenuPreview) {
    let section = SettingsSection::new(
        &ox_core::i18n::gettext("Customize right-click menu"),
        ox_core::i18n::gettext_static(LEAD),
        PageKind::Subpage,
    );
    let preview = menu_preview(page);
    section.append_text(&preview.expander);
    let notice = parts::OffNotice::new();
    section.append_text(&notice.note);
    let (toolbar, search, reset_all) = parts::search_toolbar(&ox_core::i18n::gettext("Search commands"));
    section.append_text(&toolbar);

    let mut choices = Vec::new();
    let mut by_style = Vec::new();
    let sources = SettingsGroup::new(&ox_core::i18n::gettext("Where each source goes"));
    for source in MenuSource::CHOSEN {
        let choice = source_choice(page, source);
        sources.add_row(&choice_row(source_title(source), &choice));
        choices.push(choice);
    }
    section.append_group(&sources);
    for (group, title) in GROUPS {
        let settings_group = SettingsGroup::new(&ox_core::i18n::gettext(title));
        let reset = parts::button(
            &ox_core::i18n::gettext("Reset"),
            crate::window::ButtonStyle::Bordered,
        );
        reset.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::format_message(
            "Reset {group}",
            &[("group", &ox_core::i18n::gettext(title))],
        ))]);
        reset.connect_clicked(glib::clone!(
            #[weak]
            page,
            move |_| reset_group(&page, group)
        ));
        settings_group.add_heading_action(&reset);
        for command in MenuCommand::ALL
            .into_iter()
            .filter(|command| command.group() == group)
        {
            let lists: &[(&'static [Choice<Placement>], Option<bool>)] = match group {
                MenuGroup::Primary => &[(&SHOWN_OR_HIDDEN, None)],
                MenuGroup::Open | MenuGroup::FileActions => &[(&WINDOWS_CHOICES, None)],
                _ => &[(&PLACEMENTS, Some(false)), (&SHOWN_OR_HIDDEN, Some(true))],
            };
            for (list, classic) in lists {
                let choice = command_choice(page, command, list);
                let row = choice_row(command.label(), &choice);
                settings_group.add_row(&row);
                by_style.extend(classic.map(|classic| (row, classic)));
                choices.push(choice);
            }
        }
        section.append_group(&settings_group);
    }

    let shown = Rc::new(MenuPage {
        section: section.clone(),
        notice,
        search: search.clone(),
        sources,
        sources_apply: Cell::new(true),
        reset_all: reset_all.clone(),
        choices,
        by_style,
    });
    reset_all.connect_clicked(glib::clone!(
        #[weak]
        page,
        move |_| {
            page.save_preferences(menu_update(MenuUpdate {
                placements: Some(BTreeMap::new()),
                sources: Some(BTreeMap::new()),
                ..MenuUpdate::default()
            }));
        }
    ));
    search.connect_search_changed(glib::clone!(
        #[strong]
        shown,
        move |_| filter(&shown)
    ));
    page.follow_preferences(glib::clone!(
        #[strong]
        shown,
        move |preferences| show_preferences(&shown, preferences)
    ));
    (section, preview)
}

/// A row named `title` with the drop-down `choice`.
fn choice_row(title: &'static str, choice: &gtk::MenuButton) -> SettingRow {
    let row = SettingRow::new(RowText {
        title,
        description: "",
        keywords: "",
    });
    row.add_control(choice, ControlName::RowTitle);
    row
}

/// The title of `source`'s row.
fn source_title(source: MenuSource) -> &'static str {
    match source {
        MenuSource::Services => crate::i18n::message_id("Service actions"),
        _ => crate::i18n::message_id("OpenXplorer's own commands"),
    }
}

/// Where `command` goes by default in `arrangement`, with Windows'
/// switches as `preferences` set them: in Compact actions, behind Show
/// more options when its menu leaves it out ([`compact_leaves_out`]).
fn default_placement(
    preferences: &Preferences,
    command: MenuCommand,
    arrangement: MenuArrangement,
) -> Placement {
    let layout = RightClickLayout {
        menu: preferences.menu.clone(),
        ..RightClickLayout::new(arrangement)
    };
    let listed = arrangement != MenuArrangement::Compact || !compact_leaves_out(preferences, command);
    layout.placement(command, listed)
}

/// Whether `command` is one of Windows' File actions in Compact actions,
/// the style `arrangement`, where Windows' own switch of it alone says.
fn by_windows_switch(command: MenuCommand, arrangement: MenuArrangement) -> bool {
    arrangement == MenuArrangement::Compact && windows_switch(command).is_some()
}

/// Saves `choice` as the user's choice of `key` in `choices`, or forgets
/// it when it is the default in every style, `defaults`: the defaults
/// differ by style, so a choice that is one style's default is still a
/// change in another.
fn remember<T: Copy + PartialEq>(
    choices: &mut BTreeMap<String, T>,
    key: &str,
    choice: T,
    defaults: impl IntoIterator<Item = T>,
) {
    if defaults.into_iter().all(|default| default == choice) {
        choices.remove(key);
    } else {
        choices.insert(key.to_owned(), choice);
    }
}

/// The drop-down of `command`, with the options `list`: where it goes
/// now, and the choice that saves where it goes. Choosing where it goes
/// by default in every style forgets the choice; in Compact actions, a File action's
/// choice is Windows' switch of it.
fn command_choice(
    page: &SettingsPage,
    command: MenuCommand,
    list: &'static [Choice<Placement>],
) -> gtk::MenuButton {
    page.bound_choice(
        list,
        move |preferences| {
            let arrangement = MenuArrangement::chosen(preferences);
            if by_windows_switch(command, arrangement) {
                return RightClickLayout::from_preferences(preferences, arrangement).placement(command, true);
            }
            let chosen = preferences.menu.placements.get(command.key()).copied();
            chosen.unwrap_or_else(|| default_placement(preferences, command, arrangement))
        },
        move |preferences, placement| {
            let mut placements = preferences.menu.placements.clone();
            let compact_switch = windows_switch(command)
                .filter(|_| by_windows_switch(command, MenuArrangement::chosen(preferences)));
            if let Some((_, switch)) = compact_switch {
                // The switch alone says, as in Windows 11.
                placements.remove(command.key());
                return menu_update(MenuUpdate {
                    placements: Some(placements),
                    ..switch(placement == Placement::Menu)
                });
            }
            // The styles whose menu reads the choice.
            let defaults = MenuArrangement::ALL
                .into_iter()
                .filter(|arrangement| !by_windows_switch(command, *arrangement))
                .map(|arrangement| default_placement(preferences, command, arrangement));
            remember(&mut placements, command.key(), placement, defaults);
            menu_update(MenuUpdate {
                placements: Some(placements),
                ..MenuUpdate::default()
            })
        },
    )
}

/// The drop-down of where `source`'s commands go together.
fn source_choice(page: &SettingsPage, source: MenuSource) -> gtk::MenuButton {
    page.bound_choice(
        &SOURCE_CHOICES,
        move |preferences| {
            let chosen = preferences.menu.sources.get(source.key()).copied();
            chosen.unwrap_or_else(|| source.default_placement(MenuArrangement::chosen(preferences)))
        },
        move |preferences, choice| {
            let mut sources = preferences.menu.sources.clone();
            // The classic menu has no sources' places.
            let defaults = [MenuArrangement::Compact, MenuArrangement::AllCommands]
                .map(|arrangement| source.default_placement(arrangement));
            remember(&mut sources, source.key(), choice, defaults);
            menu_update(MenuUpdate {
                sources: Some(sources),
                ..MenuUpdate::default()
            })
        },
    )
}

/// Forgets the choices of `group`'s commands. Where their source goes
/// stays: "Where each source goes" sets it, and Reset all forgets it.
fn reset_group(page: &SettingsPage, group: MenuGroup) {
    let preferences = page.context().settings_data().preferences;
    let mut placements = preferences.menu.placements;
    for command in MenuCommand::ALL
        .into_iter()
        .filter(|command| command.group() == group)
    {
        placements.remove(command.key());
    }
    page.save_preferences(menu_update(MenuUpdate {
        placements: Some(placements),
        ..MenuUpdate::default()
    }));
}

/// Shows `preferences` on the page: the notice and grayed choices while
/// the changes are off; the rows of the style chosen; the sources' rows
/// only while they apply.
fn show_preferences(page: &MenuPage, preferences: &Preferences) {
    let on = preferences.menu.use_custom_menu;
    let classic = MenuArrangement::chosen(preferences) == MenuArrangement::Classic;
    page.notice.show(on, preferences, OFF, OFF_IN_WINDOWS_MODE);
    page.sources_apply.set(on && !classic);
    for (row, for_classic) in &page.by_style {
        row.set_offered(*for_classic == classic);
    }
    for choice in &page.choices {
        choice.set_sensitive(on);
    }
    page.reset_all.set_sensitive(
        on && !(preferences.menu.placements.is_empty() && preferences.menu.sources.is_empty()),
    );
    filter(page);
}

/// Shows the commands the search finds, and each group that has one; the
/// sources' rows only while they apply.
fn filter(page: &MenuPage) {
    page.section.apply_query(&SearchQuery::parse(&page.search.text()));
    if !page.sources_apply.get() {
        page.sources.set_visible(false);
    }
}
