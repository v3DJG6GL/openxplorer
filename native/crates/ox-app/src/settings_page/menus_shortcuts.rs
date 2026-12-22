// SPDX-License-Identifier: AGPL-3.0-only
//! Menus & shortcuts: the right-click menu (`menu_style.rs`), the list
//! that customizes it (`right_click_menu.rs`) and its preview
//! (`menu_preview.rs`), the command palette, the keyboard shortcuts and the
//! app's own items in the tab, View, Sort, column and "…" menus.
//!
//! These rows were the second half of the Appearance page's Layout group
//! (`menuPreferenceControls` in `v2.0.0:desktop/ui/app.js`, SET-005); they
//! have a page of their own so that what the app looks like and what its
//! menus and keys do are found in different places. Every row keeps its
//! title, so the settings search and Pure Windows mode
//! (`ox_core::settings::windows_mode`) still find it.
//!
//! The groups are built in the page's order; a new row is one more
//! `group.add_row(...)` line in its group's function.

use gtk::glib;
use gtk::prelude::*;
use ox_core::i18n::gettext;
use ox_core::settings::{MenuPreferences, MenuUpdate, PreferencesUpdate};

use super::bindings::PreferenceBinding;
use super::group::SettingsGroup;
use super::menu_preview::MenuPreview;
use super::pages::{Category, SettingsView, Subpage};
use super::parts;
use super::preview_highlight::PreviewHighlight;
use super::row::{ControlName, SettingRow};
use super::search::RowText;
use super::section::{PageKind, SettingsSection};
use super::windows_mode::{lock_while_on, notice, OFF_IN_WINDOWS_MODE, ON_IN_WINDOWS_MODE};
use super::{menu_style, right_click_menu, SettingsPage};
use crate::window::{
    ButtonStyle, MenuCommand, MenuGroup, MenuPart, MenuSource, WindowAction, MORE_OPTIONS_ROWS,
};

const CUSTOMIZE_KEYBOARD_SHORTCUTS: RowText = RowText {
    title: "Customize keyboard shortcuts",
    description: "Choose the keys that run each command, or clear a command's keys. The Menu key, \
                  Shift+F10 and the navigation pane's number pad keys stay as in Windows.",
    keywords: "keyboard shortcuts keys rebind remap change assign hotkeys accelerators custom reset",
};

const USE_CUSTOM_KEYBOARD_SHORTCUTS: RowText = RowText {
    title: "Use custom keyboard shortcuts",
    description: "Off, every command has its own keys again, as in Windows. The keys you chose stay \
                  saved for when you turn this on.",
    keywords: "keyboard shortcuts keys rebind remap custom pure windows mode suspend",
};

const MENU_PRIMARY_INLINE: RowText = RowText {
    title: "Arrange primary actions inline",
    description: "Cut, Copy, Rename, Share and Delete as rows instead of the icon row. Windows: off.",
    keywords: "primary actions inline strip buttons icons rows cut copy paste rename share delete \
               context menu right-click windows 11",
};

const MENU_SHOW_MORE_OPTIONS: RowText = RowText {
    title: "Show more options",
    description: "Adds Show more options, which opens the classic menu. Shift+right-click opens it \
                  either way. Windows: off.",
    keywords: "show more options classic menu legacy context menu right-click windows 11 shift",
};

const MENU_PROPERTIES_AT_BOTTOM: RowText = RowText {
    title: "Move Properties to the bottom of the context menu",
    description: "Windows: off. OpenXplorer: on.",
    keywords: "properties bottom last context menu right-click windows 11 order",
};

/// Windows' own switch, named as Windows names it (CMD-048).
const MENU_CLOUD_SECTION: RowText = RowText {
    title: "Keep cloud storage actions in their own section",
    description: "The sync client, such as Nextcloud, gets its own section instead of sitting with \
                  Windows' commands. Windows' default isn't documented.",
    keywords: "keep cloud storage actions in their own section sync client nextcloud opencloud \
               owncloud onedrive always keep on this device free up space context menu \
               right-click windows 11",
};

const SHIFT_F10_CLASSIC: RowText = RowText {
    title: "Shift+F10 opens the classic menu",
    description: "When on, Shift+F10 opens the Windows 10 menu. When off, it opens the same menu \
                  as a right-click and the Menu key.",
    keywords: "shift f10 keyboard key context menu right-click classic windows 10 11 compact \
               show more options",
};

const OWN_MENU_COMMANDS: RowText = RowText {
    title: "Show OpenXplorer's own commands in menus",
    description: "Adds commands Windows doesn't have, such as Duplicate, Calculate folder size and Cache \
                  this folder for search. Off, the menus list only Windows 11's commands.",
    keywords: "context menu right-click see more extra own commands duplicate extract here compare \
               show target calculate folder size cache search sign out safely remove disks select \
               items matching rename items windows",
};

const SERVICE_ACTIONS: RowText = RowText {
    title: "Service actions",
    description: "Choose which installed programs and scripts the right-click menu offers under Service \
                  actions, or add your own.",
    keywords: "service actions service menus scripts nautilus kde programs commands \
               configure enable trust add action right-click context menu",
};

const F6_LIKE_WINDOWS: RowText = RowText {
    title: "F6 moves like Windows",
    description: "When on, F6 moves only between the tabs, the navigation pane, the file list, the \
                  Details pane and the status bar, as in Windows 11, and Tab reaches the address bar, \
                  search box and command bar. When off, F6 visits those three too.",
    keywords: "f6 shift+f6 keyboard focus panes regions cycle windows 11 address bar search box \
               command bar tab",
};

const EXTRA_KEYBOARD_SHORTCUTS: RowText = RowText {
    title: "Keep OpenXplorer's extra keyboard shortcuts",
    description: "Keys Windows doesn't have, like Ctrl+Q to quit, F9 for the navigation pane, Alt+1 to \
                  Alt+9 for tabs and Ctrl+Shift+T for the last closed tab, and a middle-click on the \
                  address bar to go to the selected text. Off: they do nothing, as in Windows. Ctrl+, \
                  always opens Settings.",
    keywords: "extra keyboard shortcuts keys hotkeys ctrl+q quit f7 f9 folder tree navigation pane \
               shift+f4 terminal ctrl+shift+f search tool ctrl+shift+t closed tab alt+1 alt+0 ctrl+[ \
               ctrl+] next previous tab ctrl+alt+c copy path ctrl+alt+n new folder ctrl+? ctrl+h \
               hidden middle-click address bar windows",
};

const COMMAND_PALETTE: RowText = RowText {
    title: "Command palette",
    description: "Ctrl+Shift+P, or Command palette… in See more (…), opens a search over commands, \
                  recent folders, Quick access and typed paths, which Windows doesn't have. Off: no key \
                  and no menu item, as in Windows.",
    keywords: "command palette ctrl+shift+p run command quick open go to folder fuzzy search recent \
               locations quick access path keyboard windows",
};

const MORE_TAB_MENU_ITEMS: RowText = RowText {
    title: "Show more items in the tab menu",
    description: "Adds Move tab to new window, Move tab to window… and Open windows… to the menu you \
                  get when you right-click a tab. Off, the tab menu looks like Windows 11's.",
    keywords: "tab menu right-click move tab new window open windows extra more items windows",
};

const FOLDER_TREE_AND_TERMINAL_IN_VIEW_MENU: RowText = RowText {
    title: "Show Folder tree and Terminal in the View menu",
    description: "The View menu lists Folder tree, a tree of folders under the navigation pane, \
                  and Terminal, which opens a terminal in the folder shown. Off: it lists neither, \
                  as in Windows.",
    keywords: "view menu folder tree terminal console panel items extra more windows",
};

const MORE_SORT_AND_COLUMN_ITEMS: RowText = RowText {
    title: "Show more items in the Sort and column menus",
    description: "Sort lists Folders first, and Permissions and User group under More; the menu \
                  you get when you right-click the column titles lists File extension, Owner and \
                  Permissions. Off: these menus look like Windows 11's, folders always come first, \
                  and those columns are under More... while hidden.",
    keywords: "sort menu folders first more permissions user group owner column titles header \
               details columns extra items windows",
};

const LINUX_FILE_MANAGER_COMMANDS: RowText = RowText {
    title: "Commands from other Linux file managers",
    description: "Adds Open with to a folder's Windows 11 right-click menu and New folder with \
                  selection (Ctrl+Alt+N) to the classic one, as in GNOME Files, and Add action…, as \
                  in Thunar, to the Service actions dialog. Off, they are left out, as in Windows 11.",
    keywords: "new folder with selection ctrl alt n nautilus gnome files thunar custom actions add \
               action service actions extra more commands linux open with folder application app",
};

const SELECT_MATCHING_IN_MORE_MENU: RowText = RowText {
    title: "Show Select items matching… in the … menu",
    description: "Adds Select items matching…, which selects the items whose names match a pattern, \
                  to the command bar's … menu. Off, the … menu looks like Windows 11's.",
    keywords: "select items matching pattern wildcard more options menu command bar windows",
};

/// The settings change that saves `menu`, a change to the menu's
/// settings.
pub(super) fn menu_update(menu: MenuUpdate) -> PreferencesUpdate {
    PreferencesUpdate {
        menu,
        ..PreferencesUpdate::default()
    }
}

/// Settings' "Show Select items matching… in the … menu" switch.
fn select_matching_row(page: &SettingsPage) -> SettingRow {
    let binding = PreferenceBinding {
        read: |preferences| preferences.select_matching_in_more_menu,
        write: |on| PreferencesUpdate {
            select_matching_in_more_menu: Some(on),
            ..PreferencesUpdate::default()
        },
    };
    page.switch_row(SELECT_MATCHING_IN_MORE_MENU, binding)
}

/// "Commands from other Linux file managers": off by default, as Windows
/// 11 has none of its commands; each window reads it when a menu or the
/// Service actions dialog opens.
fn linux_commands_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::flowing(LINUX_FILE_MANAGER_COMMANDS);
    let binding = PreferenceBinding {
        read: |preferences| preferences.linux_file_manager_commands,
        write: |on| PreferencesUpdate {
            linux_file_manager_commands: Some(on),
            ..PreferencesUpdate::default()
        },
    };
    row.add_control(&page.preference_switch(binding), ControlName::RowTitle);
    lock_while_on(page, &row, "linuxFileManagerCommands", OFF_IN_WINDOWS_MODE);
    row
}

/// "Show Folder tree and Terminal in the View menu" and "Show more items
/// in the Sort and column menus": the app's own items beyond Windows 11's
/// View, Sort and column titles' menus.
fn menu_items_rows(page: &SettingsPage) -> [SettingRow; 2] {
    let rows = [
        (
            FOLDER_TREE_AND_TERMINAL_IN_VIEW_MENU,
            PreferenceBinding {
                read: |preferences| preferences.folder_tree_and_terminal_in_view_menu,
                write: |on| PreferencesUpdate {
                    folder_tree_and_terminal_in_view_menu: Some(on),
                    ..PreferencesUpdate::default()
                },
            },
        ),
        (
            MORE_SORT_AND_COLUMN_ITEMS,
            PreferenceBinding {
                read: |preferences| preferences.more_sort_and_column_items,
                write: |on| PreferencesUpdate {
                    more_sort_and_column_items: Some(on),
                    ..PreferencesUpdate::default()
                },
            },
        ),
    ];
    rows.map(|(text, binding)| {
        let row = SettingRow::new(text);
        row.add_control(&page.preference_switch(binding), ControlName::RowTitle);
        row
    })
}

/// "Shift+F10 opens the classic menu": the switch saves the choice, which
/// the keyboard menus read when Shift+F10 opens one
/// (`src/window/context_menu.rs`).
fn shift_f10_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::flowing(SHIFT_F10_CLASSIC);
    let switch = page.preference_switch(PreferenceBinding {
        read: |preferences| preferences.shift_f10_classic,
        write: |on| PreferencesUpdate {
            shift_f10_classic: Some(on),
            ..PreferencesUpdate::default()
        },
    });
    row.add_control(&switch, ControlName::RowTitle);
    lock_while_on(page, &row, "shiftF10Classic", ON_IN_WINDOWS_MODE);
    row
}

/// The own-commands switch (`ownMenuCommands`): it saves the
/// choice, which every right-click menu reads when it opens and "…" reads
/// when it is drawn again (`src/window/context_menu.rs`,
/// `src/window/place_menus.rs`).
fn own_menu_commands_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::flowing(OWN_MENU_COMMANDS);
    let switch = page.preference_switch(PreferenceBinding {
        read: |preferences| preferences.own_menu_commands,
        write: |on| PreferencesUpdate {
            own_menu_commands: Some(on),
            ..PreferencesUpdate::default()
        },
    });
    row.add_control(&switch, ControlName::RowTitle);
    lock_while_on(page, &row, "ownMenuCommands", OFF_IN_WINDOWS_MODE);
    row
}

/// "Keep … extra keyboard shortcuts" (`extraKeyboardShortcuts`): the
/// switch saves the choice, which the application gives to its keys
/// (`src/window/extra_keys.rs`).
fn extra_keyboard_shortcuts_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::new(EXTRA_KEYBOARD_SHORTCUTS);
    let switch = page.preference_switch(PreferenceBinding {
        read: |preferences| preferences.extra_keyboard_shortcuts,
        write: |on| PreferencesUpdate {
            extra_keyboard_shortcuts: Some(on),
            ..PreferencesUpdate::default()
        },
    });
    row.add_control(&switch, ControlName::RowTitle);
    row
}

/// "Service actions": Configure… opens the window's Service actions
/// dialog (`src/window/service_actions.rs`), which the classic menu also
/// opens while it lists the app's own commands.
fn service_actions_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::flowing(SERVICE_ACTIONS);
    let configure = parts::button(&gettext("Configure…"), ButtonStyle::Bordered);
    WindowAction::ManageServiceActions.assign_to(&configure);
    row.add_control(&configure, ControlName::OwnLabel);
    // The mode pauses them with the menu's other changes.
    lock_while_on(page, &row, "useCustomMenu", OFF_IN_WINDOWS_MODE);
    row
}

/// "F6 moves like Windows": the switch saves the choice, which F6 reads
/// each time it moves the keyboard (`src/window/focus_regions.rs`).
fn f6_like_windows_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::new(F6_LIKE_WINDOWS);
    let switch = page.preference_switch(PreferenceBinding {
        read: |preferences| preferences.f6_like_windows,
        write: |on| PreferencesUpdate {
            f6_like_windows: Some(on),
            ..PreferencesUpdate::default()
        },
    });
    row.add_control(&switch, ControlName::RowTitle);
    row
}

/// What the page's builder gives [`super::building`] to place.
pub(super) struct MenusPage {
    /// The page's settings.
    pub(super) section: SettingsSection,
    /// The preview of the right-click menu (CMD-047).
    pub(super) preview: MenuPreview,
    /// Where the preview's card goes among the settings.
    pub(super) preview_place: gtk::Box,
    /// The head of the list the menus' "Customize menu" opens.
    pub(super) customize: SettingsGroup,
}

/// The Menus & shortcuts page: the right-click menu first, with its
/// preview and the list that customizes it, then the other menus and the
/// keys.
pub(super) fn build(page: &SettingsPage) -> MenusPage {
    let category = Category::MenusAndShortcuts;
    let menus = SettingsSection::new(category.title(), category.lead(), PageKind::Category);
    menus.append_text(&in_a_box(&notice(page)));
    let highlight = PreviewHighlight::default();
    let preview_place = gtk::Box::builder().margin_bottom(12).build();
    menus.append_text(&in_a_box(&preview_place));
    menus.append_group(&right_click_menu_group(page, &highlight));
    let customize = right_click_menu::append_to(page, &menus, &highlight);
    menus.append_group(&additional_options_group(page, &highlight));
    menus.append_group(&command_palette_group(page));
    menus.append_group(&keyboard_shortcuts_group(page));
    menus.append_group(&other_menus_group(page));
    MenusPage {
        section: menus,
        preview: MenuPreview::new(page, &highlight),
        preview_place,
        customize,
    }
}

/// `part` in a box of its own, which the settings search hides and shows
/// while the part shows or hides for its own reason.
pub(super) fn in_a_box(part: &impl IsA<gtk::Widget>) -> gtk::Box {
    let place = gtk::Box::new(gtk::Orientation::Vertical, 0);
    place.append(part);
    place
}

/// The command palette's switch (`commandPalette`), which the application
/// gives to Ctrl+Shift+P and "…" reads when it is drawn again
/// (`src/window/command_palette.rs`).
fn command_palette_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&gettext("Command palette"));
    let binding = PreferenceBinding {
        read: |preferences| preferences.command_palette,
        write: |on| PreferencesUpdate {
            command_palette: Some(on),
            ..PreferencesUpdate::default()
        },
    };
    group.add_row(&page.switch_row(COMMAND_PALETTE, binding));
    group
}

/// The row of `text` that opens `subpage`, such as "Customize keyboard
/// shortcuts" (`keyboard_shortcuts.rs`).
fn subpage_row(page: &SettingsPage, text: RowText, subpage: Subpage) -> SettingRow {
    let row = SettingRow::new(text);
    let open = parts::chevron_button(text.title);
    open.connect_clicked(glib::clone!(
        #[weak]
        page,
        move |_| page.show_view(SettingsView::Subpage(subpage))
    ));
    row.add_control(&open, ControlName::OwnLabel);
    row
}

/// The custom keys, whether they work, the app's extra keys and how F6
/// moves.
fn keyboard_shortcuts_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&gettext("Keyboard shortcuts"));
    group.add_row(&subpage_row(
        page,
        CUSTOMIZE_KEYBOARD_SHORTCUTS,
        Subpage::KeyboardShortcuts,
    ));
    let binding = PreferenceBinding {
        read: |preferences| preferences.use_custom_shortcuts,
        write: |on| PreferencesUpdate {
            use_custom_shortcuts: Some(on),
            ..PreferencesUpdate::default()
        },
    };
    group.add_row(&page.switch_row(USE_CUSTOM_KEYBOARD_SHORTCUTS, binding));
    group.add_row(&extra_keyboard_shortcuts_row(page));
    group.add_row(&f6_like_windows_row(page));
    group
}

/// The right-click menu's style, its buttons, Shift+F10's menu, the app's
/// own commands, the commands of other Linux file managers, the sync
/// client's menu and the service actions.
fn right_click_menu_group(page: &SettingsPage, highlight: &PreviewHighlight) -> SettingsGroup {
    let group = SettingsGroup::new(&gettext("Right-click menu"));
    let own = MenuPart::of_source(MenuSource::OpenXplorer);
    // Without Open with, which a file's menu has either way.
    let linux = MenuPart::Commands(vec![MenuCommand::NewFolderWithSelection]);
    let services = MenuPart::of_source(MenuSource::Services);
    add_rows(
        &group,
        highlight,
        [
            // The whole menu.
            (menu_style::style_row(page), None),
            (menu_style::buttons_row(page), Some(MenuPart::Strip)),
            // Which menu opens, not what is in it.
            (shift_f10_row(page), None),
            (own_menu_commands_row(page), Some(own)),
            (linux_commands_row(page), Some(linux)),
            (service_actions_row(page), Some(services)),
        ],
    );
    group
}

/// Adds `rows` to `group`, each with the part of the right-click menu it
/// places, which the preview highlights, and all of them for the heading.
fn add_rows<const ROWS: usize>(
    group: &SettingsGroup,
    highlight: &PreviewHighlight,
    rows: [(SettingRow, Option<MenuPart>); ROWS],
) {
    let mut parts = Vec::new();
    for (row, part) in rows {
        group.add_row(&row);
        if let Some(part) = part {
            highlight.follow(&row, part.clone());
            parts.push(part);
        }
    }
    highlight.follow(&group.heading(), MenuPart::Any(parts));
}

/// Windows 11's Additional options, with Windows' labels (CMD-046).
fn additional_options_group(page: &SettingsPage, highlight: &PreviewHighlight) -> SettingsGroup {
    let group = SettingsGroup::new(&gettext("Additional options"));
    group.set_pill(Some(&gettext("Also in Windows")), true);
    group.set_description(&gettext(
        "The same switches, with the same names, as Windows 11's Settings \u{203a} Personalization \u{203a} \
         Context menu.",
    ));
    let primary_inline = menu_switch_row(
        page,
        MENU_PRIMARY_INLINE,
        |menu| menu.primary_inline,
        |on| MenuUpdate {
            primary_inline: Some(on),
            ..MenuUpdate::default()
        },
    );
    let show_more_options = menu_switch_row(
        page,
        MENU_SHOW_MORE_OPTIONS,
        |menu| menu.show_more_options,
        |on| MenuUpdate {
            show_more_options: Some(on),
            ..MenuUpdate::default()
        },
    );
    let cloud_section = menu_switch_row(
        page,
        MENU_CLOUD_SECTION,
        |menu| menu.cloud_section,
        |on| MenuUpdate {
            cloud_section: Some(on),
            ..MenuUpdate::default()
        },
    );
    let properties_at_bottom = menu_switch_row(
        page,
        MENU_PROPERTIES_AT_BOTTOM,
        |menu| menu.properties_at_bottom,
        |on| MenuUpdate {
            properties_at_bottom: Some(on),
            ..MenuUpdate::default()
        },
    );
    let primary = MenuPart::commands(|command| command.group() == MenuGroup::Primary);
    let cloud = MenuPart::of_source(MenuSource::Cloud);
    let properties = MenuPart::Actions(&[WindowAction::Properties]);
    add_rows(
        &group,
        highlight,
        [
            (primary_inline, Some(primary)),
            (show_more_options, Some(MORE_OPTIONS_ROWS)),
            (cloud_section, Some(cloud)),
            (properties_at_bottom, Some(properties)),
        ],
    );
    group
}

/// The row of `text`, whose switch shows what `read` finds in the menu's
/// settings and saves the change `write` makes of it.
pub(super) fn menu_switch_row(
    page: &SettingsPage,
    text: RowText,
    read: fn(&MenuPreferences) -> bool,
    write: fn(bool) -> MenuUpdate,
) -> SettingRow {
    let row = SettingRow::flowing(text);
    let switch = page.bound_switch(
        move |preferences| read(&preferences.menu),
        move |_, on| menu_update(write(on)),
    );
    row.add_control(&switch, ControlName::RowTitle);
    row
}

/// The app's own items in the tab, View, Sort, column and "…" menus.
fn other_menus_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&gettext("Toolbar and other menus"));
    let binding = PreferenceBinding {
        read: |preferences| preferences.more_tab_menu_items,
        write: |on| PreferencesUpdate {
            more_tab_menu_items: Some(on),
            ..PreferencesUpdate::default()
        },
    };
    group.add_row(&page.switch_row(MORE_TAB_MENU_ITEMS, binding));
    for row in menu_items_rows(page) {
        group.add_row(&row);
    }
    group.add_row(&select_matching_row(page));
    group
}
