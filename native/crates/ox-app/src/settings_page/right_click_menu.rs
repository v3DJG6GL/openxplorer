// SPDX-License-Identifier: AGPL-3.0-only
//! "Customize the right-click menu" on the Menus & shortcuts page
//! (CMD-047, CMD-046): where each command of the right-click menu goes, and
//! where the commands of each source go together.
//!
//! One card has the switch that turns the user's changes on, and the
//! list's own search, its All, Files and Folders filter and Reset all. Then
//! each command is a row of its group, with its glyph, the items it is for
//! and "Changed" once it is not where it goes by default. Windows' own
//! commands and the primary actions are switches, on in the menu and off
//! hidden; the service actions' and the app's own commands go in the
//! "Menu", in a "Submenu" of their source or are "Hidden", as segments. "Where
//! each source goes" puts the commands of those two sources in a submenu,
//! in a section or among Windows'. Each group has a Reset group.
//!
//! While a sync client is connected, "Cloud storage" lists its commands
//! and "Where each source goes" has a row of its own for each client,
//! named as the client names itself (CMD-048); with none, neither shows,
//! and the choices stay saved.
//!
//! The choices are `menuPlacements` and `menuSources`, except Windows'
//! own switches: the App extensions, and in Windows 11 · Compact actions
//! Send to, Create shortcut and Copy as path. The classic menu is flat, so
//! there every command is a switch and the sources' rows are hidden. While
//! "Use my right-click menu changes" (`useCustomMenu`) is off, as Pure
//! Windows mode turns it, the choices are paused: the rows show the
//! default places, Windows' own switches keep working, and the choices
//! stay saved.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::i18n::gettext;
use ox_core::settings::{
    windows_mode, MenuPreferences, MenuUpdate, Placement, Preferences, PreferencesUpdate, SourcePlacement,
    WindowsMode,
};

use super::bindings::Choice;
use super::group::SettingsGroup;
use super::menus_shortcuts::{in_a_box, menu_switch_row, menu_update};
use super::parts;
use super::preview_highlight::PreviewHighlight;
use super::radio_cards::RadioCards;
use super::row::{ControlName, SettingRow};
use super::search::{RowText, SearchQuery};
use super::section::SettingsSection;
use super::windows_mode::{lock_while_on, OFF_IN_WINDOWS_MODE};
use super::SettingsPage;
use crate::cloud_sync;
use crate::i18n::message_id;
use crate::window::{
    cloud_key, compact_leaves_out, windows_switch, CommandItems, MenuArrangement, MenuCommand, MenuGroup,
    MenuPart, MenuSource, RightClickLayout,
};

const USE_CUSTOM_MENU: RowText = RowText {
    title: "Use my right-click menu changes",
    description: "Off, OpenXplorer's own placements are paused and every command goes back to its default \
                  place. Windows' own switches keep working. Your changes stay saved for when you turn \
                  this on.",
    keywords: "context menu right-click customize changes custom pure windows mode suspend primary \
               actions reset hide show remove commands submenu section order",
};

const MENU_APP_EXTENSIONS_SUBMENU: RowText = RowText {
    title: "Show app extensions submenu",
    description: "Off, apps set to the submenu are hidden. Windows: on.",
    keywords: "app extensions submenu terminal editors share with context menu right-click windows \
               11 customize menu",
};

/// The choices of the other sources' commands.
const PLACEMENTS: [Choice<Placement>; 3] = [
    Choice {
        value: Placement::Menu,
        label: crate::i18n::message_id("Menu"),
    },
    Choice {
        value: Placement::Submenu,
        label: crate::i18n::message_id("Submenu"),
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
        label: crate::i18n::message_id("Submenu"),
    },
    Choice {
        value: SourcePlacement::Section,
        label: crate::i18n::message_id("Section"),
    },
    Choice {
        value: SourcePlacement::Mixed,
        label: crate::i18n::message_id("Mixed"),
    },
];

/// A list of the page: its heading, the line under it, and the commands of
/// the menus' groups it lists.
struct ListText {
    title: &'static str,
    description: &'static str,
    groups: &'static [MenuGroup],
}

/// The lists, in the menus' order. The service actions are with the apps'
/// commands, as other programs add both.
const LISTS: [ListText; 6] = [
    ListText {
        title: message_id("Primary actions"),
        description: message_id("The menu's icon row. Off, the menu leaves the command out."),
        groups: &[MenuGroup::Primary],
    },
    ListText {
        title: message_id("Open and pin"),
        description: message_id("Where the Open commands go. Windows shows these the same way for everyone."),
        groups: &[MenuGroup::Open],
    },
    ListText {
        title: message_id("File actions"),
        description: message_id(
            "Windows 11 has these switches in Settings \u{203a} Personalization \u{203a} Context menu.",
        ),
        groups: &[MenuGroup::FileActions],
    },
    // Shown while a client is connected, which [`show_clients`] names.
    ListText {
        title: message_id("Cloud storage"),
        description: "",
        groups: &[MenuGroup::Cloud],
    },
    ListText {
        title: message_id("App extensions"),
        description: message_id(
            "Commands that other apps and scripts add. Windows puts each app in the menu, its switch on, \
             or in the App extensions submenu. All commands follows these switches too.",
        ),
        groups: &[MenuGroup::Apps, MenuGroup::Services],
    },
    ListText {
        title: message_id("OpenXplorer's own commands"),
        description: message_id(
            "Commands Windows doesn't have. OpenXplorer \u{203a} keeps them one click away.",
        ),
        groups: &[MenuGroup::Own],
    },
];

/// The filter's options: every command, or those for files or folders.
const FILTERS: [(Option<CommandItems>, &str); 3] = [
    (None, message_id("All")),
    (Some(CommandItems::Files), message_id("Files")),
    (Some(CommandItems::Folders), message_id("Folders")),
];

/// The row of one command.
struct CommandRow {
    command: MenuCommand,
    row: SettingRow,
    control: gtk::Widget,
    /// For a command with one row in the flat classic menu and another in
    /// Windows 11's, whether this is the classic menu's.
    classic: Option<bool>,
    /// Whether the menu style chosen has the row.
    in_style: Cell<bool>,
}

/// One of [`LISTS`] on the page.
struct CommandList {
    group: SettingsGroup,
    groups: &'static [MenuGroup],
    rows: Vec<CommandRow>,
    /// "Show app extensions submenu", in the App extensions' list.
    submenu_switch: Option<SettingRow>,
    reset: gtk::Button,
}

/// The parts of the page that follow the preferences and the list's own
/// search.
struct CustomizeList {
    lists: Vec<CommandList>,
    sources: SettingsGroup,
    /// The rows of "Where each source goes" that are always there.
    source_rows: Vec<SettingRow>,
    /// The sync clients connected, by name (CMD-048).
    clients: RefCell<Vec<String>>,
    /// Highlights in the preview what the rows place.
    highlight: PreviewHighlight,
    /// The clients asked for a menu for the preview, by socket: each once.
    asked: RefCell<Vec<PathBuf>>,
    /// Whether the sources' rows apply: the changes are on and the menu is
    /// not the flat classic one.
    sources_apply: Cell<bool>,
    /// Whether Windows' switches of the app extensions apply: not in the
    /// flat classic menu, which lists every app's commands.
    apps_apply: Cell<bool>,
    reset_sources: gtk::Button,
    reset_all: gtk::Button,
    search: gtk::SearchEntry,
    filter: RadioCards,
    /// "No command matches …".
    no_match: gtk::Label,
}

/// Adds the list to `section`, and returns the group that heads it. What a
/// row or a group places is highlighted in the preview by `highlight`.
pub(super) fn append_to(
    page: &SettingsPage,
    section: &SettingsSection,
    highlight: &PreviewHighlight,
) -> SettingsGroup {
    let head = SettingsGroup::new(&gettext("Customize the right-click menu"));
    head.set_description(&gettext(
        "Put each command in the menu, in a submenu, or hide it. One list covers files, folders and empty \
         space.",
    ));
    head.add_row(&use_custom_menu_row(page));
    let (toolbar, search, reset_all, filter) = toolbar();
    head.add_plain_row(&toolbar);
    section.append_group(&head);

    let lists: Vec<CommandList> = LISTS
        .iter()
        .map(|text| command_list(page, text, highlight))
        .collect();
    for list in &lists {
        section.append_group(&list.group);
    }
    let (sources, reset_sources) = sources_group(page, highlight);
    section.append_group(&sources);
    let source_rows = sources.rows();
    let no_match = parts::wrapped_label("", "settings-paragraph");
    no_match.set_accessible_role(gtk::AccessibleRole::Status);
    section.append_text(&in_a_box(&no_match));

    let list = Rc::new(CustomizeList {
        lists,
        sources,
        source_rows,
        clients: RefCell::new(Vec::new()),
        highlight: highlight.clone(),
        asked: RefCell::new(Vec::new()),
        sources_apply: Cell::new(true),
        apps_apply: Cell::new(true),
        reset_sources,
        reset_all,
        search,
        filter,
        no_match,
    });
    connect_list(page, &list, &toolbar);
    show_clients(page, &list);
    let weak_page = page.downgrade();
    let weak_list = Rc::downgrade(&list);
    head.connect_map(move |_| {
        if let (Some(page), Some(list)) = (weak_page.upgrade(), weak_list.upgrade()) {
            ask_clients(&page, &list);
        }
    });
    let shown = head.downgrade();
    let page = page.downgrade();
    let weak_list = Rc::downgrade(&list);
    cloud_sync::subscribe(move |changes| {
        let (Some(page), Some(list), Some(shown)) = (page.upgrade(), weak_list.upgrade(), shown.upgrade())
        else {
            return false;
        };
        // The preview draws the client's part too.
        if changes.roots {
            show_clients(&page, &list);
            if shown.is_mapped() {
                ask_clients(&page, &list);
            }
            page.show_current_preferences();
        }
        true
    });
    head
}

/// Asks each connected client that has not answered a menu yet, once, for
/// its menu for its folder, so the preview draws its commands, in the menu
/// or in its submenu as chosen, before any right-click asked it (CMD-048);
/// the preview is drawn again when the answer comes. It only asks for the
/// list: nothing runs, and a client that does not answer leaves its row
/// grayed.
fn ask_clients(page: &SettingsPage, list: &CustomizeList) {
    for client in cloud_sync::connected_clients() {
        if client.last_items.is_some() || list.asked.borrow().contains(&client.socket) {
            continue;
        }
        let page = page.downgrade();
        let answered = move |_| {
            if let Some(page) = page.upgrade() {
                page.show_current_preferences();
            }
        };
        if cloud_sync::ask_menu(&client.socket, std::slice::from_ref(&client.root), answered).is_some() {
            list.asked.borrow_mut().push(client.socket);
        }
    }
}

/// Shows the sync clients connected now (CMD-048): "Cloud storage" names
/// them, its client's row takes their names, and "Where each source goes"
/// has a row for each, before the others, in the menus' order.
fn show_clients(page: &SettingsPage, list: &CustomizeList) {
    let titles: Vec<String> = cloud_sync::connected_clients()
        .into_iter()
        .map(|client| client.title)
        .collect();
    if *list.clients.borrow() == titles {
        return;
    }
    let names = titles.join(", ");
    for commands in list
        .lists
        .iter()
        .filter(|commands| commands.groups == [MenuGroup::Cloud])
    {
        commands.group.set_description(&ox_core::i18n::format_message(
            "Commands of {client}, and Windows' commands for the files it keeps on this device or online.",
            &[("client", &names)],
        ));
        for row in commands
            .rows
            .iter()
            .filter(|row| row.command == MenuCommand::SyncClient)
        {
            row.row.set_title(&names);
        }
    }
    list.sources.remove_rows();
    for (index, title) in titles.iter().enumerate() {
        let row = cloud_source_row(page, title);
        list.sources.add_row(&row);
        // The preview draws the first client's commands alone.
        if index == 0 {
            list.highlight
                .follow(&row, MenuPart::of_source(MenuSource::Cloud));
        }
    }
    for row in &list.source_rows {
        list.sources.add_row(row);
    }
    list.clients.replace(titles);
    filter(page, list);
}

/// The row of "Where each source goes" for the sync client named `title`
/// (CMD-048), titled with its name.
fn cloud_source_row(page: &SettingsPage, title: &str) -> SettingRow {
    let row = SettingRow::flowing(RowText {
        title: message_id("Sync client"),
        description: "",
        keywords: "sync client cloud storage nextcloud opencloud owncloud",
    });
    row.set_title(title);
    row.set_icon(MenuCommand::SyncClient);
    let key = cloud_key(title);
    let read_key = key.clone();
    let choice = page.bound_segments(
        &SOURCE_CHOICES,
        move |preferences| source_choice(preferences, &read_key, MenuSource::Cloud),
        move |preferences, choice| place_source(preferences, &key, MenuSource::Cloud, choice),
    );
    row.add_control(&choice, ControlName::RowTitle);
    row
}

/// Wires the list's search, filter and Reset all, and shows the
/// preferences in it.
fn connect_list(page: &SettingsPage, list: &Rc<CustomizeList>, toolbar: &gtk::Box) {
    let filter_again = glib::clone!(
        #[weak]
        page,
        #[strong]
        list,
        move || filter(&page, &list)
    );
    list.search.connect_changed({
        let filter_again = filter_again.clone();
        move |_| filter_again()
    });
    list.filter.connect_selected_notify(move |_| filter_again());
    list.reset_all.connect_clicked(glib::clone!(
        #[weak]
        page,
        move |_| page.change_preferences(|preferences| menu_update(reset_everything(preferences)))
    ));
    // The settings search looks through every command, whatever the
    // list's own search left, and its results have no toolbar.
    page.imp().search_entry.connect_changed(glib::clone!(
        #[strong]
        list,
        #[weak]
        toolbar,
        move |entry| {
            let is_searching = !entry.text().is_empty();
            toolbar.set_visible(!is_searching);
            if is_searching {
                list.search.set_text("");
                list.filter.set_selected(0);
            }
        }
    ));
    page.follow_preferences(glib::clone!(
        #[weak]
        page,
        #[strong]
        list,
        move |preferences| show_preferences(&page, &list, preferences)
    ));
}

/// "Use my right-click menu changes".
fn use_custom_menu_row(page: &SettingsPage) -> SettingRow {
    let row = menu_switch_row(
        page,
        USE_CUSTOM_MENU,
        |menu| menu.use_custom_menu,
        |on| MenuUpdate {
            use_custom_menu: Some(on),
            ..MenuUpdate::default()
        },
    );
    lock_while_on(page, &row, "useCustomMenu", OFF_IN_WINDOWS_MODE);
    row
}

/// The least width of the list's search field on the line of its filter
/// and Reset all.
const SEARCH_LEAST_WIDTH: i32 = 140;

/// The list's search, its filter and Reset all.
fn toolbar() -> (gtk::Box, gtk::SearchEntry, gtk::Button, RadioCards) {
    let (toolbar, search, reset_all) = parts::search_toolbar(&gettext("Search commands"));
    let show = parts::wrapped_label(&gettext("Show"), "setting-description");
    show.set_hexpand(false);
    let labels = FILTERS.map(|(_, label)| gettext(label));
    let filter = RadioCards::segments(&labels);
    filter.update_relation(&[gtk::accessible::Relation::LabelledBy(&[show.upcast_ref()])]);
    let shown = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    shown.append(&show);
    shown.append(&filter);
    toolbar.insert_child_after(&shown, Some(&search));
    filter.set_valign(gtk::Align::Center);
    reset_all.set_label(&gettext("Reset all"));
    toolbar.set_margin_bottom(0);
    // The search shrinks to 140 px before Reset all leaves the line, so
    // search, filter and Reset all share one line beside the preview's
    // column, as on the board.
    parts::flow_toolbar(&toolbar, SEARCH_LEAST_WIDTH);
    toolbar.add_css_class("menu-commands-toolbar");
    (toolbar, search, reset_all, filter)
}

/// "Reset group" of the group titled `title`, at the right of its heading.
fn reset_button(group: &SettingsGroup, title: &'static str) -> gtk::Button {
    let reset = parts::button(&gettext("Reset group"), crate::window::ButtonStyle::Bordered);
    reset.add_css_class("reset-group");
    reset.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::format_message(
        "Reset {group}",
        &[("group", &gettext(title))],
    ))]);
    group.add_heading_action(&reset);
    reset
}

/// The group of `text`: a row for each of its commands.
fn command_list(page: &SettingsPage, text: &'static ListText, highlight: &PreviewHighlight) -> CommandList {
    let group = SettingsGroup::new(&gettext(text.title));
    if !text.description.is_empty() {
        group.set_description(&gettext(text.description));
    }
    let is_listed = |command: MenuCommand| text.groups.contains(&command.group());
    highlight.follow(&group.heading(), MenuPart::commands(is_listed));
    let reset = reset_button(&group, text.title);
    reset.connect_clicked(glib::clone!(
        #[weak]
        page,
        move |_| page.change_preferences(|preferences| menu_update(reset_groups(preferences, text.groups)))
    ));
    let submenu_switch = text.groups.contains(&MenuGroup::Apps).then(|| {
        menu_switch_row(
            page,
            MENU_APP_EXTENSIONS_SUBMENU,
            |menu| menu.app_extensions_submenu,
            |on| MenuUpdate {
                app_extensions_submenu: Some(on),
                ..MenuUpdate::default()
            },
        )
    });
    if let Some(row) = &submenu_switch {
        group.add_row(row);
        highlight.follow(row, MenuPart::AppExtensions);
    }
    let commands = MenuCommand::ALL.into_iter().filter(|command| is_listed(*command));
    let rows: Vec<CommandRow> = commands.flat_map(|command| command_rows(page, command)).collect();
    for command_row in &rows {
        group.add_row(&command_row.row);
        highlight.follow(&command_row.row, MenuPart::Commands(vec![command_row.command]));
    }
    CommandList {
        group,
        groups: text.groups,
        rows,
        submenu_switch,
        reset,
    }
}

/// The rows of `command`: a switch, or for a command with a submenu of
/// its source the three places as segments, and a switch in the classic
/// menu, which is flat.
fn command_rows(page: &SettingsPage, command: MenuCommand) -> Vec<CommandRow> {
    let row = |control: gtk::Widget, classic| {
        let row = SettingRow::flowing(RowText {
            title: command.label(),
            description: "",
            keywords: keywords(command),
        });
        row.set_icon(command);
        row.set_tag(&gettext(match command.items() {
            CommandItems::Files => message_id("Files"),
            CommandItems::Folders => message_id("Folders"),
            CommandItems::Both => message_id("Files and folders"),
        }));
        row.add_control(&control, ControlName::RowTitle);
        CommandRow {
            command,
            row,
            control,
            classic,
            in_style: Cell::new(true),
        }
    };
    match command.group() {
        MenuGroup::Primary | MenuGroup::Open | MenuGroup::FileActions => {
            vec![row(command_switch(page, command).upcast(), None)]
        }
        MenuGroup::Apps => vec![row(app_switch(page, command.key()).upcast(), None)],
        MenuGroup::Cloud | MenuGroup::Services | MenuGroup::Own => {
            let places = page.bound_segments(
                &PLACEMENTS,
                move |preferences| shown_placement(preferences, command),
                move |preferences, placement| place_command(preferences, command, placement),
            );
            vec![
                row(places.upcast(), Some(false)),
                row(command_switch(page, command).upcast(), Some(true)),
            ]
        }
    }
}

/// More words the settings search finds an app extension's row by.
fn keywords(command: MenuCommand) -> &'static str {
    match command {
        MenuCommand::Terminal => "app extensions terminal console main menu submenu context menu right-click",
        MenuCommand::Editors => {
            "app extensions editors edit in open in text code main menu submenu context menu right-click"
        }
        MenuCommand::ShareWith => {
            "app extensions share with bluetooth mail phone main menu submenu context menu right-click"
        }
        MenuCommand::SendTo | MenuCommand::CreateShortcut | MenuCommand::CopyAsPath => {
            "file actions context menu right-click windows 11 customize menu"
        }
        MenuCommand::RotateImage => {
            "file actions rotate right rotate left turn picture photo image context menu right-click"
        }
        MenuCommand::SyncClient | MenuCommand::KeepOnDevice | MenuCommand::FreeUpSpace => {
            "cloud storage sync client nextcloud opencloud owncloud onedrive files on demand online only \
             offline pin context menu right-click"
        }
        _ => "",
    }
}

/// The switch of `command`: on in the menu, off hidden.
fn command_switch(page: &SettingsPage, command: MenuCommand) -> gtk::Switch {
    page.bound_switch(
        move |preferences| shown_placement(preferences, command) != Placement::Hidden,
        move |preferences, on| {
            let placement = if on { Placement::Menu } else { Placement::Hidden };
            place_command(preferences, command, placement)
        },
    )
}

/// Windows' per-app switch of the app extension `key`: on, its commands
/// are in the main menu, off in App extensions.
fn app_switch(page: &SettingsPage, key: &'static str) -> gtk::Switch {
    page.bound_switch(
        move |preferences| preferences.menu.app_in_main_menu(key),
        move |preferences, on| {
            let mut apps = preferences.menu.main_menu_apps.clone();
            apps.retain(|app| app != key);
            if on {
                apps.push(key.to_owned());
            }
            menu_update(MenuUpdate {
                main_menu_apps: Some(apps),
                ..MenuUpdate::default()
            })
        },
    )
}

/// "Where each source goes": the service actions' and the app's own
/// commands together, and its Reset group.
fn sources_group(page: &SettingsPage, highlight: &PreviewHighlight) -> (SettingsGroup, gtk::Button) {
    const TITLE: &str = message_id("Where each source goes");
    let group = SettingsGroup::new(&gettext(TITLE));
    group.set_description(&gettext(
        "The commands each source adds, together in a submenu or a section, or mixed in with Windows' commands.",
    ));
    let is_placed = |command: MenuCommand| {
        let source = command.source();
        source == MenuSource::Cloud || MenuSource::CHOSEN.contains(&source)
    };
    highlight.follow(&group.heading(), MenuPart::commands(is_placed));
    let reset = reset_button(&group, TITLE);
    reset.connect_clicked(glib::clone!(
        #[weak]
        page,
        move |_| {
            page.save_preferences(menu_update(MenuUpdate {
                sources: Some(BTreeMap::new()),
                ..MenuUpdate::default()
            }));
        }
    ));
    for source in MenuSource::CHOSEN {
        let row = SettingRow::flowing(RowText {
            title: source_title(source),
            description: "",
            keywords: "",
        });
        let choice = page.bound_segments(
            &SOURCE_CHOICES,
            move |preferences| source_choice(preferences, source.key(), source),
            move |preferences, choice| place_source(preferences, source.key(), source, choice),
        );
        row.add_control(&choice, ControlName::RowTitle);
        group.add_row(&row);
        highlight.follow(&row, MenuPart::of_source(source));
    }
    (group, reset)
}

/// The title of `source`'s row.
fn source_title(source: MenuSource) -> &'static str {
    match source {
        MenuSource::Services => message_id("Service actions"),
        _ => message_id("OpenXplorer's own commands"),
    }
}

/// Where `command` goes by default in `arrangement`: where the menu puts
/// it with `preferences` as they are, Windows' switches and where each
/// source goes among them (the sync client's as the preview's client has
/// it), but no command's own place; in Compact actions, behind Show more
/// options when its menu leaves it out ([`compact_leaves_out`]).
fn default_placement(
    preferences: &Preferences,
    command: MenuCommand,
    arrangement: MenuArrangement,
) -> Placement {
    let mut layout = RightClickLayout::from_preferences(preferences, arrangement);
    if let Some(client) = cloud_sync::connected_clients().into_iter().next() {
        layout = layout.for_client(preferences, &client.title);
    }
    layout.placements.clear();
    let listed = arrangement != MenuArrangement::Compact || !compact_leaves_out(preferences, command);
    layout.placement(command, listed)
}

/// Whether `command` is one of Windows' File actions in Compact actions,
/// the style `arrangement`, where Windows' own switch of it alone says.
fn by_windows_switch(command: MenuCommand, arrangement: MenuArrangement) -> bool {
    arrangement == MenuArrangement::Compact && windows_switch(command).is_some()
}

/// Saves `choice` as the user's choice of `key` in `choices`, or forgets
/// it when it is `default`, the default in the style shown, where it is
/// chosen: the user sees no change there, and every style shows its own
/// default again. A choice counts in every style and the defaults differ
/// by style, so keeping it would change the other styles unseen, and
/// turning a choice over and back would not undo it. A choice made in
/// another style goes too when the default is chosen here.
fn remember<T: Copy + PartialEq>(choices: &mut BTreeMap<String, T>, key: &str, choice: T, default: T) {
    if choice == default {
        choices.remove(key);
    } else {
        choices.insert(key.to_owned(), choice);
    }
}

/// Where the menu puts `command` now: where the user chose, unless the
/// changes are paused, else its default place in the style chosen. In
/// Compact actions, a File action is where Windows' switch of it says.
fn shown_placement(preferences: &Preferences, command: MenuCommand) -> Placement {
    let arrangement = MenuArrangement::chosen(preferences);
    if by_windows_switch(command, arrangement) {
        return RightClickLayout::from_preferences(preferences, arrangement).placement(command, true);
    }
    let chosen = preferences.menu.placements.get(command.key()).copied();
    chosen
        .filter(|_| preferences.menu.use_custom_menu)
        .unwrap_or_else(|| default_placement(preferences, command, arrangement))
}

/// The change that puts `command` at `placement`. Choosing where it goes
/// by default in the style shown forgets the choice; in Compact actions, a
/// File action's choice is Windows' switch of it.
fn place_command(preferences: &Preferences, command: MenuCommand, placement: Placement) -> PreferencesUpdate {
    let mut placements = preferences.menu.placements.clone();
    let compact_switch =
        windows_switch(command).filter(|_| by_windows_switch(command, MenuArrangement::chosen(preferences)));
    if let Some((_, switch)) = compact_switch {
        // The switch alone says, as in Windows 11.
        placements.remove(command.key());
        return menu_update(MenuUpdate {
            placements: Some(placements),
            ..switch(placement == Placement::Menu)
        });
    }
    let default = default_placement(preferences, command, MenuArrangement::chosen(preferences));
    remember(&mut placements, command.key(), placement, default);
    menu_update(MenuUpdate {
        placements: Some(placements),
        ..MenuUpdate::default()
    })
}

/// Where the commands of `source`, stored as `key`, go together now: where
/// the user chose, else by default in the style chosen.
fn source_choice(preferences: &Preferences, key: &str, source: MenuSource) -> SourcePlacement {
    let chosen = preferences.menu.sources.get(key).copied();
    chosen
        .unwrap_or_else(|| source.default_placement(MenuArrangement::chosen(preferences), &preferences.menu))
}

/// The change that puts the commands of `source`, stored as `key`, at
/// `choice` together.
fn place_source(
    preferences: &Preferences,
    key: &str,
    source: MenuSource,
    choice: SourcePlacement,
) -> PreferencesUpdate {
    let mut sources = preferences.menu.sources.clone();
    // The sources' rows are offered only in a style with their places, so
    // the style shown is Compact actions or All commands here.
    let default = source.default_placement(MenuArrangement::chosen(preferences), &preferences.menu);
    remember(&mut sources, key, choice, default);
    menu_update(MenuUpdate {
        sources: Some(sources),
        ..MenuUpdate::default()
    })
}

/// The menu's settings a reset goes back to: the app's own, or Windows'
/// while Pure Windows mode is on.
fn defaults(preferences: &Preferences) -> MenuPreferences {
    let mut defaults = Preferences::default();
    if windows_mode(preferences) != WindowsMode::Off {
        defaults.apply(&ox_core::settings::turn_on(&Preferences::default()));
    }
    defaults.menu
}

/// The change that puts the commands of `groups` back where they go by
/// default, Windows' own switches of them too. Where their source goes
/// stays: "Where each source goes" has a Reset group of its own.
fn reset_groups(preferences: &Preferences, groups: &[MenuGroup]) -> MenuUpdate {
    let defaults = defaults(preferences);
    let mut placements = preferences.menu.placements.clone();
    for command in MenuCommand::ALL {
        if groups.contains(&command.group()) {
            placements.remove(command.key());
        }
    }
    let file_actions = groups.contains(&MenuGroup::FileActions);
    let apps = groups.contains(&MenuGroup::Apps);
    MenuUpdate {
        placements: Some(placements),
        send_to: file_actions.then_some(defaults.send_to),
        create_shortcut: file_actions.then_some(defaults.create_shortcut),
        copy_as_path: file_actions.then_some(defaults.copy_as_path),
        app_extensions_submenu: apps.then_some(defaults.app_extensions_submenu),
        main_menu_apps: apps.then_some(defaults.main_menu_apps),
        ..MenuUpdate::default()
    }
}

/// The change of Reset all: every command and source back at its default
/// place, and Windows' own switches, the Additional options among them.
fn reset_everything(preferences: &Preferences) -> MenuUpdate {
    let defaults = defaults(preferences);
    let every_group: Vec<MenuGroup> = LISTS.iter().flat_map(|list| list.groups).copied().collect();
    MenuUpdate {
        placements: Some(BTreeMap::new()),
        sources: Some(BTreeMap::new()),
        primary_inline: Some(defaults.primary_inline),
        show_more_options: Some(defaults.show_more_options),
        properties_at_bottom: Some(defaults.properties_at_bottom),
        cloud_section: Some(defaults.cloud_section),
        ..reset_groups(preferences, &every_group)
    }
}

/// Whether `update` would change the menu's settings.
fn would_change(preferences: &Preferences, update: MenuUpdate) -> bool {
    let mut after = preferences.clone();
    after.apply(&menu_update(update));
    after.menu != preferences.menu
}

/// Whether `command` is not where it goes by default.
fn is_changed(preferences: &Preferences, defaults: &MenuPreferences, command: MenuCommand) -> bool {
    let arrangement = MenuArrangement::chosen(preferences);
    if command.group() == MenuGroup::Apps {
        let key = command.key();
        return preferences.menu.app_in_main_menu(key) != defaults.app_in_main_menu(key);
    }
    if by_windows_switch(command, arrangement) {
        return windows_switch(command).is_some_and(|(read, _)| read(&preferences.menu) != read(defaults));
    }
    shown_placement(preferences, command) != default_placement(preferences, command, arrangement)
}

/// Whether the user can place `command` now: Windows' own switches always
/// work, the choices while the changes are on, and the app's own commands
/// while the menus list them.
fn can_place(preferences: &Preferences, command: MenuCommand) -> bool {
    if command.group() == MenuGroup::Apps || by_windows_switch(command, MenuArrangement::chosen(preferences))
    {
        return true;
    }
    let is_listed = command.group() != MenuGroup::Own || preferences.own_menu_commands;
    preferences.menu.use_custom_menu && is_listed
}

/// What the pill of the list of `groups` says, and whether it is Windows'
/// own Settings' list.
fn pill(preferences: &Preferences, groups: &[MenuGroup]) -> (Option<&'static str>, bool) {
    if groups.contains(&MenuGroup::FileActions) || groups.contains(&MenuGroup::Apps) {
        return (Some(message_id("Also in Windows")), true);
    }
    let menu = &preferences.menu;
    let in_windows_mode = windows_mode(preferences) != WindowsMode::Off;
    let is_own = groups.contains(&MenuGroup::Own);
    let text = if is_own && !preferences.own_menu_commands {
        Some(if in_windows_mode {
            OFF_IN_WINDOWS_MODE
        } else {
            message_id("Hidden while own commands are off")
        })
    } else if menu.use_custom_menu {
        None
    } else if in_windows_mode && !is_own {
        Some(message_id("As in Windows in Pure Windows mode"))
    } else {
        Some(message_id("Paused"))
    };
    (text, false)
}

/// Shows `preferences` in the list: each group's pill, the rows of the
/// style chosen, paused and changed rows, the sources' rows and the app
/// extensions' switches only while they apply, and what can be reset.
fn show_preferences(page: &SettingsPage, list: &CustomizeList, preferences: &Preferences) {
    let classic = MenuArrangement::chosen(preferences) == MenuArrangement::Classic;
    let defaults = defaults(preferences);
    for commands in &list.lists {
        let (text, windows) = pill(preferences, commands.groups);
        commands.group.set_pill(text.map(gettext).as_deref(), windows);
        for row in &commands.rows {
            let in_style = row.classic.is_none_or(|for_classic| for_classic == classic)
                && !(classic && row.command.group() == MenuGroup::Apps);
            let enabled = can_place(preferences, row.command);
            row.in_style.set(in_style);
            row.control.set_sensitive(enabled);
            row.row.set_paused(!enabled);
            row.row
                .set_changed(enabled && is_changed(preferences, &defaults, row.command));
        }
        let reset = reset_groups(preferences, commands.groups);
        commands.reset.set_sensitive(would_change(preferences, reset));
    }
    list.sources_apply
        .set(preferences.menu.use_custom_menu && !classic);
    list.apps_apply.set(!classic);
    list.reset_sources
        .set_sensitive(!preferences.menu.sources.is_empty());
    list.reset_all
        .set_sensitive(would_change(preferences, reset_everything(preferences)));
    filter(page, list);
}

/// Shows the commands the list's search and filter find, and each group
/// that has one; the sources' rows only while they apply. Says so when
/// nothing matches.
fn filter(page: &SettingsPage, list: &CustomizeList) {
    let typed = list.search.text();
    let query = SearchQuery::parse(&typed);
    let (items, _) = FILTERS[list.filter.selected() as usize];
    let finds = |row: &SettingRow| query.find_in_parts(&[&row.name_words()], &[]).is_shown();
    let has_clients = !list.clients.borrow().is_empty();
    let mut any = false;
    for commands in &list.lists {
        let mut any_command = false;
        // Nothing of a sync client's while none is connected.
        if commands.groups.contains(&MenuGroup::Cloud) && !has_clients {
            for row in &commands.rows {
                row.row.set_offered(false);
            }
            commands.group.set_visible(false);
            continue;
        }
        for row in &commands.rows {
            let listed = row.command.items();
            let is_for = items.is_none_or(|items| listed == items || listed == CommandItems::Both);
            let shown = row.in_style.get() && is_for && finds(&row.row);
            row.row.set_offered(shown);
            any_command |= shown;
        }
        if let Some(row) = &commands.submenu_switch {
            let shown = list.apps_apply.get() && (any_command || finds(row));
            row.set_offered(shown);
            any_command |= shown;
        }
        commands.group.set_visible(any_command);
        any |= any_command;
    }
    let mut any_source = false;
    for row in list.sources.rows() {
        let shown = list.sources_apply.get() && finds(&row);
        row.set_offered(shown);
        any_source |= shown;
    }
    list.sources.set_visible(any_source);
    list.no_match.set_visible(!any && !any_source);
    list.no_match.set_text(&ox_core::i18n::format_message(
        "No command matches \u{201c}{query}\u{201d}. Check the spelling, or clear the search to see every \
         command.",
        &[("query", &typed)],
    ));
    page.search_again();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud_sync::fake_client::{FakeClient, MenuReply, MenuScript};
    use crate::test_support::harness::wait_until;

    /// For every source (a sync client's too), each of its places, both
    /// Windows 11 styles and each command of the source placed in the
    /// menu, in a submenu or hidden: the row shows the place chosen, keeps
    /// it, and the menu a right-click builds puts the command there.
    /// Before, the default the row compared with left out the source's
    /// place, so Submenu under Section or Mixed in All commands was taken
    /// for the default and forgotten, and the service actions followed
    /// their source's place alone. The client's name is longer than the
    /// preview shows, which read its choice under the cut name.
    ///
    /// parity: CMD-047, CMD-048
    #[gtk::test]
    fn every_place_of_every_command_is_where_the_menu_puts_it() {
        let title = "ExampleCloud Storage Sync";
        let runtime = tempfile::tempdir().expect("a runtime folder");
        let synced = tempfile::tempdir().expect("a synced folder");
        cloud_sync::use_runtime_dir_for_tests(Some(runtime.path()));
        let client = FakeClient::start_with_menu(
            runtime.path(),
            "example",
            vec![synced.path().to_path_buf()],
            |_| None,
            MenuScript {
                protocol: Some("1.1"),
                strings: vec![format!("STRING:CONTEXT_MENU_TITLE:{title}")],
                menu: MenuReply::Items(Box::new(|_: &[&str]| {
                    vec!["MENU_ITEM:SHARE::Share options".to_owned()]
                })),
                ..MenuScript::default()
            },
        );
        cloud_sync::connect(std::slice::from_ref(&client.socket));
        wait_until("the client", || {
            cloud_sync::connected_clients()
                .first()
                .is_some_and(|client| client.title == title)
        });
        // Its last answer, which the preview draws.
        let file = synced.path().join("Notes.txt");
        std::fs::write(&file, "").expect("a synced file");
        wait_until("the client's answer", || {
            let _ = cloud_sync::ask_menu(&client.socket, std::slice::from_ref(&file), |_| {});
            crate::test_support::harness::wait_for(std::time::Duration::from_millis(50));
            cloud_sync::connected_clients()[0].last_items.is_some()
        });

        let places = [Placement::Menu, Placement::Submenu, Placement::Hidden];
        let sources = [
            (MenuSource::Services, MenuSource::Services.key().to_owned()),
            (MenuSource::OpenXplorer, MenuSource::OpenXplorer.key().to_owned()),
            (MenuSource::Cloud, cloud_key(title)),
        ];
        let mut checked = Vec::new();
        for arrangement in [MenuArrangement::Compact, MenuArrangement::AllCommands] {
            for (source, key) in &sources {
                for choice in [
                    SourcePlacement::Submenu,
                    SourcePlacement::Section,
                    SourcePlacement::Mixed,
                ] {
                    let mut preferences = Preferences::default();
                    preferences.apply(&menu_update(MenuUpdate {
                        all_commands: Some(arrangement == MenuArrangement::AllCommands),
                        ..MenuUpdate::default()
                    }));
                    assert_eq!(MenuArrangement::chosen(&preferences), arrangement);
                    preferences.apply(&place_source(&preferences, key, *source, choice));
                    let commands = MenuCommand::ALL
                        .into_iter()
                        .filter(|command| command.group().source() == *source);
                    for command in commands {
                        let case = format!("{arrangement:?}, {source:?} {choice:?}, {command:?}");
                        for place in places {
                            let mut placed = preferences.clone();
                            placed.apply(&place_command(&placed, command, place));
                            assert_eq!(shown_placement(&placed, command), place, "{case} {place:?}");
                            let found: Vec<Placement> = crate::window::placed_in_preview(&placed, command)
                                .into_iter()
                                .flatten()
                                .collect();
                            // A command no sample menu has, such as Sign
                            // out of server…, is left out.
                            if place == Placement::Menu && found.is_empty() {
                                break;
                            }
                            let expected = if place == Placement::Hidden {
                                Vec::new()
                            } else {
                                vec![place]
                            };
                            let mut kinds = found.clone();
                            kinds.dedup();
                            assert_eq!(kinds, expected, "{case} {place:?}: {found:?}");
                            if place == Placement::Hidden {
                                checked.push(command);
                            }
                        }
                    }
                }
            }
        }
        for command in [
            MenuCommand::ServiceActions,
            MenuCommand::Duplicate,
            MenuCommand::SyncClient,
            MenuCommand::KeepOnDevice,
            MenuCommand::FreeUpSpace,
        ] {
            assert!(checked.contains(&command), "{command:?} in {checked:?}");
        }
        client.quit();
        cloud_sync::use_runtime_dir_for_tests(None);
    }
}
