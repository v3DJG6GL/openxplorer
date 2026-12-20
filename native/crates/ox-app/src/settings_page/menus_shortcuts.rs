// SPDX-License-Identifier: AGPL-3.0-only
//! Menus & shortcuts: the command palette, the keyboard shortcuts, the
//! right-click menu and the app's own items in the tab, View, Sort, column
//! and "…" menus.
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
use ox_core::settings::{ContextMenu, MenuUpdate, PreferencesUpdate, StripPosition};

use super::bindings::{Choice, PreferenceBinding};
use super::group::SettingsGroup;
use super::pages::{Category, SettingsView, Subpage};
use super::parts;
use super::right_click_menu::{menu_preview, MenuPreview};
use super::row::{ControlName, SettingRow};
use super::search::RowText;
use super::section::{PageKind, SettingsSection};
use super::SettingsPage;
use crate::icons::Icon;
use crate::window::{MenuArrangement, WindowAction};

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

const CUSTOMIZE_RIGHT_CLICK_MENU: RowText = RowText {
    title: "Customize right-click menu",
    description: "Choose where each command goes: in the menu, in a submenu or hidden, and where the \
                  service actions and OpenXplorer's own commands go together.",
    keywords: "context menu right-click customize hide show remove commands submenu section order \
               primary actions cut copy rename share delete reset",
};

const USE_CUSTOM_MENU: RowText = RowText {
    title: "Use my right-click menu changes",
    description: "Off, the right-click menu is as Windows 11 and OpenXplorer put it. Your changes stay \
                  saved for when you turn this on.",
    keywords: "context menu right-click customize changes custom pure windows mode suspend",
};

const RIGHT_CLICK_MENU: RowText = RowText {
    title: "Right-click menu",
    description: "Windows 10 shows every command as familiar text. Windows 11 · Compact actions is \
                  Windows 11's short menu, with the rest under Show more options. Windows 11 · All \
                  commands has Windows 11's look with every command at once: Windows' own first, then \
                  a submenu for OpenXplorer's own and one for the service actions.",
    keywords: "context menu style windows 10 11 classic compact all commands every full layout \
               submenu",
};

const MENU_SEND_TO: RowText = RowText {
    title: "Send to",
    description: "Adds Send to to the Windows 11 · Compact actions menu, as Windows 11's own switch \
                  does. All commands and the classic menu always list it.",
    keywords: "file actions send to context menu right-click windows 11 customize menu",
};

const MENU_CREATE_SHORTCUT: RowText = RowText {
    title: "Create shortcut",
    description: "Adds Create shortcut to the Windows 11 · Compact actions menu, as Windows 11's own \
                  switch does. All commands and the classic menu always list it.",
    keywords: "file actions create shortcut link context menu right-click windows 11 customize menu",
};

const MENU_COPY_AS_PATH: RowText = RowText {
    title: "Copy as path",
    description: "Lists Copy as path in the Windows 11 · Compact actions menu, as Windows 11's own \
                  switch does. All commands and the classic menu always list it.",
    keywords: "file actions copy as path context menu right-click windows 11 customize menu",
};

const MENU_APP_EXTENSIONS_SUBMENU: RowText = RowText {
    title: "Show app extensions submenu",
    description: "Commands that apps add and that aren't in the main menu go in App extensions. Off, \
                  they are left out of the Windows 11 menus.",
    keywords: "app extensions submenu terminal editors share with context menu right-click windows \
               11 customize menu",
};

const MENU_APP_TERMINAL: RowText = RowText {
    title: "Open in Terminal",
    description: "On, in the main menu. Off, in App extensions.",
    keywords: "app extensions terminal console main menu submenu context menu right-click",
};

const MENU_APP_EDITORS: RowText = RowText {
    title: "Text and code editors",
    description: "Edit in and Open in for your text and code editors. On, in the main menu. Off, in \
                  App extensions.",
    keywords: "app extensions editors edit in open in text code main menu submenu context menu \
               right-click",
};

const MENU_APP_SHARE_WITH: RowText = RowText {
    title: "Share with",
    description: "Bluetooth device, Mail recipient and your phones. On, in the main menu. Off, in App \
                  extensions.",
    keywords: "app extensions share with bluetooth mail phone main menu submenu context menu \
               right-click",
};

const MENU_PRIMARY_INLINE: RowText = RowText {
    title: "Arrange primary actions inline",
    description: "Cut, Copy, Paste, Rename, Share and Delete as rows of the Windows 11 menus instead \
                  of a row of buttons.",
    keywords: "primary actions inline strip buttons icons rows cut copy paste rename share delete \
               context menu right-click windows 11",
};

const MENU_SHOW_MORE_OPTIONS: RowText = RowText {
    title: "Show more options",
    description: "Ends the Windows 11 · Compact actions menu with Show more options, which opens the \
                  classic menu. Shift+right-click opens it either way.",
    keywords: "show more options classic menu legacy context menu right-click windows 11 shift",
};

const MENU_PROPERTIES_AT_BOTTOM: RowText = RowText {
    title: "Move Properties to the bottom of the context menu",
    description: "Properties comes last in the Windows 11 menus, before Customize menu. All commands \
                  always has it there.",
    keywords: "properties bottom last context menu right-click windows 11 order",
};

const MENU_BUTTONS: RowText = RowText {
    title: "Buttons in the right-click menu",
    description: "Where the Cut, Copy, Rename and Delete buttons appear in the right-click menu. \
                  Near the pointer puts them at the top of a menu that opens downward and at the \
                  bottom of one that opens upward, as Windows does.",
    keywords: "context menu right-click strip buttons icons cut copy rename share delete paste top \
               bottom pointer position windows 11 compact",
};

const SHIFT_F10_CLASSIC: RowText = RowText {
    title: "Shift+F10 opens the classic menu",
    description: "When on, Shift+F10 opens the Windows 10 menu. When off, it opens the same menu \
                  as a right-click and the Menu key, as in Windows 11.",
    keywords: "shift f10 keyboard key context menu right-click classic windows 10 11 compact \
               show more options",
};

const OWN_MENU_COMMANDS: RowText = RowText {
    title: "Show OpenXplorer's own commands in menus",
    description: "Adds commands Windows doesn't have to the right-click menus and See more (…), such as \
                  Duplicate, Extract here, Calculate folder size, Cache this folder for search, Safely \
                  remove and Select items matching…. Off, the menus list only Windows 11's commands. \
                  Their keyboard shortcuts still work.",
    keywords: "context menu right-click see more extra own commands duplicate extract here compare \
               show target calculate folder size cache search sign out safely remove disks select \
               items matching rename items windows",
};

const SERVICE_ACTIONS: RowText = RowText {
    title: "Service actions",
    description: "Choose which installed programs and scripts the right-click menu offers under \
                  Service actions, or add your own. The classic menu's Configure service actions… \
                  opens the same list.",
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

/// The change that chooses the right-click menu style `arrangement`:
/// the stored `contextMenu`, and for Windows 11 whether it lists every
/// command (`allCommandsMenu`, CMD-046), a key of its own as the 1.x app
/// shares `contextMenu`.
fn menu_style_update(arrangement: MenuArrangement) -> PreferencesUpdate {
    PreferencesUpdate {
        context_menu: Some(if arrangement == MenuArrangement::Classic {
            ContextMenu::Win10
        } else {
            ContextMenu::Win11
        }),
        menu: MenuUpdate {
            all_commands: Some(arrangement == MenuArrangement::AllCommands),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    }
}

/// The right-click menu styles, as `menuPreferenceControls` offers them,
/// then Windows 11's look with every command.
const MENU_STYLES: [Choice<MenuArrangement>; 3] = [
    Choice {
        value: MenuArrangement::Classic,
        label: crate::i18n::message_id("Windows 10 · Classic"),
    },
    Choice {
        value: MenuArrangement::Compact,
        label: crate::i18n::message_id("Windows 11 · Compact actions (default)"),
    },
    Choice {
        value: MenuArrangement::AllCommands,
        label: crate::i18n::message_id("Windows 11 · All commands"),
    },
];

/// The settings change that saves `menu`, a change to the menu's
/// settings.
pub(super) fn menu_update(menu: MenuUpdate) -> PreferencesUpdate {
    PreferencesUpdate {
        menu,
        ..PreferencesUpdate::default()
    }
}

/// A row of Windows' per-app switch for the app extension `key`: on, its
/// commands are in the main menu, off in App extensions ›.
fn app_extension_row(page: &SettingsPage, text: RowText, key: &'static str) -> SettingRow {
    let row = SettingRow::new(text);
    let switch = page.bound_switch(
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
    );
    row.add_control(&switch, ControlName::RowTitle);
    row
}

/// Where the compact menu's buttons go, the pointer's side first, as
/// Windows 11 draws them.
const STRIP_POSITIONS: [Choice<StripPosition>; 3] = [
    Choice {
        value: StripPosition::Pointer,
        label: crate::i18n::message_id("Near the pointer (default)"),
    },
    Choice {
        value: StripPosition::Top,
        label: crate::i18n::message_id("Always at the top"),
    },
    Choice {
        value: StripPosition::Bottom,
        label: crate::i18n::message_id("Always at the bottom"),
    },
];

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
    let row = SettingRow::new(LINUX_FILE_MANAGER_COMMANDS);
    let binding = PreferenceBinding {
        read: |preferences| preferences.linux_file_manager_commands,
        write: |on| PreferencesUpdate {
            linux_file_manager_commands: Some(on),
            ..PreferencesUpdate::default()
        },
    };
    row.add_control(&page.preference_switch(binding), ControlName::RowTitle);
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

/// "Right-click menu": the menu's style.
fn right_click_menu_row(page: &SettingsPage) -> SettingRow {
    let menu = SettingRow::new(RIGHT_CLICK_MENU);
    let binding = PreferenceBinding {
        read: MenuArrangement::chosen,
        write: menu_style_update,
    };
    menu.add_control(
        &page.preference_choice(&MENU_STYLES, binding),
        ControlName::RowTitle,
    );
    // The folder views' context menus follow the choice when they open
    // (CMD-008, src/window/context_menu.rs).
    menu
}

/// "Buttons in the right-click menu": where the compact menu's strip sits.
/// Every compact menu reads it when it opens (`src/window/menu_popover`).
fn menu_buttons_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::new(MENU_BUTTONS);
    let binding = PreferenceBinding {
        read: |preferences| preferences.strip_position,
        write: |position| PreferencesUpdate {
            strip_position: Some(position),
            ..PreferencesUpdate::default()
        },
    };
    row.add_control(
        &page.preference_choice(&STRIP_POSITIONS, binding),
        ControlName::RowTitle,
    );
    row
}

/// "Shift+F10 opens the classic menu": the switch saves the choice, which
/// the keyboard menus read when Shift+F10 opens one
/// (`src/window/context_menu.rs`).
fn shift_f10_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::new(SHIFT_F10_CLASSIC);
    let switch = page.preference_switch(PreferenceBinding {
        read: |preferences| preferences.shift_f10_classic,
        write: |on| PreferencesUpdate {
            shift_f10_classic: Some(on),
            ..PreferencesUpdate::default()
        },
    });
    row.add_control(&switch, ControlName::RowTitle);
    row
}

/// The own-commands switch (`ownMenuCommands`): it saves the
/// choice, which every right-click menu reads when it opens and "…" reads
/// when it is drawn again (`src/window/context_menu.rs`,
/// `src/window/place_menus.rs`).
fn own_menu_commands_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::new(OWN_MENU_COMMANDS);
    let switch = page.preference_switch(PreferenceBinding {
        read: |preferences| preferences.own_menu_commands,
        write: |on| PreferencesUpdate {
            own_menu_commands: Some(on),
            ..PreferencesUpdate::default()
        },
    });
    row.add_control(&switch, ControlName::RowTitle);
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
fn service_actions_row() -> SettingRow {
    let row = SettingRow::new(SERVICE_ACTIONS);
    let configure = parts::button_with_glyph(&ox_core::i18n::gettext("Configure…"), Icon::Settings);
    WindowAction::ManageServiceActions.assign_to(&configure);
    row.add_control(&configure, ControlName::OwnLabel);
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

/// The Menus & shortcuts page, and its preview of the right-click menu.
pub(super) fn build(page: &SettingsPage) -> (SettingsSection, MenuPreview) {
    let category = Category::MenusAndShortcuts;
    let menus = SettingsSection::new(category.title(), category.lead(), PageKind::Category);
    menus.append_group(&command_palette_group(page));
    menus.append_group(&keyboard_shortcuts_group(page));
    // The menu that the style and Windows' switches below give, beside
    // them, as on the Customize right-click menu page (CMD-047).
    let preview = menu_preview(page);
    menus.append_text(&preview.expander);
    menus.append_group(&right_click_menu_group(page));
    menus.append_group(&file_actions_group(page));
    menus.append_group(&app_extensions_group(page));
    menus.append_group(&additional_options_group(page));
    menus.append_group(&other_menus_group(page));
    (menus, preview)
}

/// The command palette's switch (`commandPalette`), which the application
/// gives to Ctrl+Shift+P and "…" reads when it is drawn again
/// (`src/window/command_palette.rs`).
fn command_palette_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::gettext("Command palette"));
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
    let group = SettingsGroup::new(&ox_core::i18n::gettext("Keyboard shortcuts"));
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
/// own commands, the commands of other Linux file managers and the
/// service actions.
fn right_click_menu_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::gettext("Right-click menu"));
    group.add_row(&right_click_menu_row(page));
    group.add_row(&subpage_row(
        page,
        CUSTOMIZE_RIGHT_CLICK_MENU,
        Subpage::RightClickMenu,
    ));
    group.add_row(&page.switch_row(
        USE_CUSTOM_MENU,
        PreferenceBinding {
            read: |preferences| preferences.menu.use_custom_menu,
            write: |on| {
                menu_update(MenuUpdate {
                    use_custom_menu: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group.add_row(&menu_buttons_row(page));
    group.add_row(&shift_f10_row(page));
    group.add_row(&own_menu_commands_row(page));
    group.add_row(&linux_commands_row(page));
    group.add_row(&service_actions_row());
    group
}

/// Windows 11's File actions switches, with Windows' labels (Settings ›
/// Personalization › Context menu): the commands the Windows 11 ·
/// Compact actions menu adds (CMD-046).
fn file_actions_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::gettext("File actions"));
    group.add_row(&page.switch_row(
        MENU_SEND_TO,
        PreferenceBinding {
            read: |preferences| preferences.menu.send_to,
            write: |on| {
                menu_update(MenuUpdate {
                    send_to: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group.add_row(&page.switch_row(
        MENU_CREATE_SHORTCUT,
        PreferenceBinding {
            read: |preferences| preferences.menu.create_shortcut,
            write: |on| {
                menu_update(MenuUpdate {
                    create_shortcut: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group.add_row(&page.switch_row(
        MENU_COPY_AS_PATH,
        PreferenceBinding {
            read: |preferences| preferences.menu.copy_as_path,
            write: |on| {
                menu_update(MenuUpdate {
                    copy_as_path: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group
}

/// Windows 11's App extensions: its submenu, and one switch per app
/// that puts the app's commands in the main menu (CMD-046).
fn app_extensions_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::gettext("App extensions"));
    group.add_row(&page.switch_row(
        MENU_APP_EXTENSIONS_SUBMENU,
        PreferenceBinding {
            read: |preferences| preferences.menu.app_extensions_submenu,
            write: |on| {
                menu_update(MenuUpdate {
                    app_extensions_submenu: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group.add_row(&app_extension_row(page, MENU_APP_TERMINAL, "terminal"));
    group.add_row(&app_extension_row(page, MENU_APP_EDITORS, "editors"));
    group.add_row(&app_extension_row(page, MENU_APP_SHARE_WITH, "shareWith"));
    group
}

/// Windows 11's Additional options, with Windows' labels (CMD-046).
fn additional_options_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::gettext("Additional options"));
    group.add_row(&page.switch_row(
        MENU_PRIMARY_INLINE,
        PreferenceBinding {
            read: |preferences| preferences.menu.primary_inline,
            write: |on| {
                menu_update(MenuUpdate {
                    primary_inline: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group.add_row(&page.switch_row(
        MENU_SHOW_MORE_OPTIONS,
        PreferenceBinding {
            read: |preferences| preferences.menu.show_more_options,
            write: |on| {
                menu_update(MenuUpdate {
                    show_more_options: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group.add_row(&page.switch_row(
        MENU_PROPERTIES_AT_BOTTOM,
        PreferenceBinding {
            read: |preferences| preferences.menu.properties_at_bottom,
            write: |on| {
                menu_update(MenuUpdate {
                    properties_at_bottom: Some(on),
                    ..MenuUpdate::default()
                })
            },
        },
    ));
    group
}

/// The app's own items in the tab, View, Sort, column and "…" menus.
fn other_menus_group(page: &SettingsPage) -> SettingsGroup {
    let group = SettingsGroup::new(&ox_core::i18n::gettext("Toolbar and other menus"));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The Python app's two styles come first, classic first, then All
    /// commands, stored as Windows 11 and a key of its own.
    ///
    /// parity: CMD-046
    #[test]
    fn the_menu_styles_are_the_python_choices_classic_first_then_all_commands() {
        let stored = MENU_STYLES.map(|choice| menu_style_update(choice.value).context_menu);
        assert_eq!(stored[..2], ContextMenu::ALL.map(Some));
        assert_eq!(stored[2], Some(ContextMenu::Win11));
        assert_eq!(MENU_STYLES[0].label, "Windows 10 · Classic");
        assert_eq!(MENU_STYLES[2].label, "Windows 11 · All commands");
        for choice in MENU_STYLES {
            let mut preferences = ox_core::settings::Preferences::default();
            preferences.apply(&menu_style_update(choice.value));
            assert_eq!(MenuArrangement::chosen(&preferences), choice.value);
        }
    }

    /// parity: CMD-008
    #[test]
    fn the_strip_positions_offer_the_pointers_side_first_as_the_default() {
        let values = STRIP_POSITIONS.map(|choice| choice.value);
        assert_eq!(values, StripPosition::ALL);
        assert_eq!(StripPosition::default(), StripPosition::Pointer);
        assert_eq!(STRIP_POSITIONS[0].label, "Near the pointer (default)");
    }
}
