// SPDX-License-Identifier: AGPL-3.0-only
//! The right-click menu's own settings beside its style
//! (`preferences.contextMenu`): the third style, "Windows 11 · All
//! commands" (CMD-046), and the switches Windows 11 itself offers in
//! Settings › Personalization › Context menu since KB5127936.
//!
//! They are stored flat in `preferences`, one key each, only when they
//! differ from the app's default:
//!
//! ```json
//! "allCommandsMenu": true, "menuCopyAsPath": false, "menuMainMenuApps": ["terminal"]
//! ```
//!
//! Each Windows switch has its line in
//! [`WINDOWS_SETTINGS`](super::WINDOWS_SETTINGS) with Windows' own value,
//! so Pure Windows mode gives the menu Windows 11 has after KB5127936: an
//! App extensions submenu, no Show more options, Properties where Windows
//! lists it. Windows doesn't document the defaults of its File actions
//! (Send to, Create shortcut, Copy as path); they are taken to be off.

use serde::Serialize;
use serde_json::{Map, Value};

/// The app extensions of the menus, by the key [`MenuPreferences::main_menu_apps`]
/// stores: a folder's Open in Terminal, the text and code editors' "Edit
/// in" and "Open in", and Share with. Windows puts each app that adds
/// commands in the main menu or in its App extensions submenu.
pub const APP_EXTENSIONS: [&str; 3] = ["terminal", "editors", "shareWith"];

/// The longest key a menu list keeps, such as `"shareWith"`.
const MAX_MENU_KEY: usize = 48;

/// The most keys a menu list keeps.
const MAX_MENU_KEYS: usize = 64;

/// Where a command of the right-click menu goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    /// A row of the menu itself.
    Menu,
    /// A row of its source's submenu, such as the app's submenu.
    Submenu,
    /// Left out; its keys still work.
    Hidden,
}

impl Placement {
    /// Every placement, in the order Settings offers them.
    pub const ALL: [Placement; 3] = [Placement::Menu, Placement::Submenu, Placement::Hidden];

    /// The value stored in `settings.json`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Placement::Menu => "menu",
            Placement::Submenu => "submenu",
            Placement::Hidden => "hidden",
        }
    }

    /// The placement stored as `key`, or `None` for anything else.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|placement| placement.as_str() == key)
    }
}

/// Where the commands of one source go together: the app's own, the
/// service actions, a sync client's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SourcePlacement {
    /// In one submenu named after the source, as Windows 11 groups an
    /// app's commands ("Apps with more than one verb are grouped into a
    /// flyout").
    Submenu,
    /// As rows of their own section, between dividers.
    Section,
    /// As rows among Windows' commands.
    Mixed,
}

impl SourcePlacement {
    /// Every choice, in the order Settings offers them.
    pub const ALL: [SourcePlacement; 3] = [
        SourcePlacement::Submenu,
        SourcePlacement::Section,
        SourcePlacement::Mixed,
    ];

    /// The value stored in `settings.json`.
    pub const fn as_str(self) -> &'static str {
        match self {
            SourcePlacement::Submenu => "submenu",
            SourcePlacement::Section => "section",
            SourcePlacement::Mixed => "mixed",
        }
    }

    /// The choice stored as `key`, or `None` for anything else.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.as_str() == key)
    }
}

/// The right-click menu's settings beside its style, flattened into
/// `preferences`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one of Windows' own on/off switches, stored on its own"
)]
pub struct MenuPreferences {
    /// "Windows 11 · All commands" (CMD-046): with the Windows 11 style
    /// (`contextMenu` `"win11"`), the menu lists every command at once,
    /// Windows' flat and each other source in a submenu of its own, with
    /// no Show more options. Off by default, and in Pure Windows mode, as
    /// Windows has no such menu. A key of its own, as the 1.x app shares
    /// `contextMenu`. Stored only when on.
    #[serde(rename = "allCommandsMenu", skip_serializing_if = "std::ops::Not::not")]
    pub all_commands: bool,
    /// Windows' File actions switch "Send to": Send to › in the Windows 11
    /// menu. Off by default, as Windows' default is taken to be; stored
    /// only when on.
    #[serde(rename = "menuSendTo", skip_serializing_if = "std::ops::Not::not")]
    pub send_to: bool,
    /// Windows' File actions switch "Create shortcut". Off by default;
    /// stored only when on.
    #[serde(rename = "menuCreateShortcut", skip_serializing_if = "std::ops::Not::not")]
    pub create_shortcut: bool,
    /// Windows' File actions switch "Copy as path". On by default, as the
    /// Windows 11 menu listed it before KB5127936 (the owner's choice);
    /// off in Pure Windows mode. Stored only when off.
    #[serde(rename = "menuCopyAsPath", skip_serializing_if = "is_true")]
    pub copy_as_path: bool,
    /// Windows' "Show app extensions submenu": the app extensions not in
    /// the main menu ([`Self::main_menu_apps`]) are in App extensions ›;
    /// off, they are left out. On by default, as in Windows; stored only
    /// when off.
    #[serde(rename = "menuAppExtensionsSubmenu", skip_serializing_if = "is_true")]
    pub app_extensions_submenu: bool,
    /// The app extensions ([`APP_EXTENSIONS`]) in the main menu, as Windows'
    /// per-app switches turn them on; the others go in App extensions ›.
    /// Every one by default, as the menu listed them before; none in Pure
    /// Windows mode, as Windows puts them all in the submenu. Stored only
    /// when it differs from that.
    #[serde(rename = "menuMainMenuApps", skip_serializing_if = "is_every_app")]
    pub main_menu_apps: Vec<String>,
    /// Windows' "Arrange primary actions inline": Cut, Copy, Paste,
    /// Rename, Share and Delete as rows instead of the strip of buttons.
    /// Off by default, as in Windows; stored only when on.
    #[serde(rename = "menuPrimaryInline", skip_serializing_if = "std::ops::Not::not")]
    pub primary_inline: bool,
    /// Windows' "Show more options": the Windows 11 menu ends with Show
    /// more options, which opens the classic menu (Shift+right-click
    /// opens it either way). On by default, the owner's choice, as the
    /// menu had it before; Windows has it off since KB5127936. Stored only
    /// when off.
    #[serde(rename = "menuShowMoreOptions", skip_serializing_if = "is_true")]
    pub show_more_options: bool,
    /// Windows' "Move Properties to the bottom of the context menu". On by
    /// default, the owner's choice; off in Windows. Stored only when off.
    #[serde(rename = "menuPropertiesAtBottom", skip_serializing_if = "is_true")]
    pub properties_at_bottom: bool,
}

impl Default for MenuPreferences {
    fn default() -> Self {
        Self {
            all_commands: false,
            send_to: false,
            create_shortcut: false,
            copy_as_path: true,
            app_extensions_submenu: true,
            main_menu_apps: every_app(),
            primary_inline: false,
            show_more_options: true,
            properties_at_bottom: true,
        }
    }
}

impl MenuPreferences {
    /// Whether the app extension `key` is in the main menu.
    pub fn app_in_main_menu(&self, key: &str) -> bool {
        self.main_menu_apps.iter().any(|app| app == key)
    }

    /// Applies the values `update` carries.
    pub(super) fn apply(&mut self, update: &MenuUpdate) {
        let flags = [
            (&mut self.all_commands, update.all_commands),
            (&mut self.send_to, update.send_to),
            (&mut self.create_shortcut, update.create_shortcut),
            (&mut self.copy_as_path, update.copy_as_path),
            (&mut self.app_extensions_submenu, update.app_extensions_submenu),
            (&mut self.primary_inline, update.primary_inline),
            (&mut self.show_more_options, update.show_more_options),
            (&mut self.properties_at_bottom, update.properties_at_bottom),
        ];
        for (slot, value) in flags {
            if let Some(value) = value {
                *slot = value;
            }
        }
        if let Some(apps) = &update.main_menu_apps {
            self.main_menu_apps = canonical_keys(apps);
        }
    }
}

/// A change of [`MenuPreferences`]: each value it carries replaces the
/// stored one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuUpdate {
    /// See [`MenuPreferences::all_commands`].
    pub all_commands: Option<bool>,
    /// See [`MenuPreferences::send_to`].
    pub send_to: Option<bool>,
    /// See [`MenuPreferences::create_shortcut`].
    pub create_shortcut: Option<bool>,
    /// See [`MenuPreferences::copy_as_path`].
    pub copy_as_path: Option<bool>,
    /// See [`MenuPreferences::app_extensions_submenu`].
    pub app_extensions_submenu: Option<bool>,
    /// See [`MenuPreferences::main_menu_apps`]; keys that do not read as
    /// such are dropped.
    pub main_menu_apps: Option<Vec<String>>,
    /// See [`MenuPreferences::primary_inline`].
    pub primary_inline: Option<bool>,
    /// See [`MenuPreferences::show_more_options`].
    pub show_more_options: Option<bool>,
    /// See [`MenuPreferences::properties_at_bottom`].
    pub properties_at_bottom: Option<bool>,
}

impl MenuUpdate {
    /// Reads the menu's keys of an untrusted `preferences` object; a value
    /// of the wrong JSON type is dropped.
    pub(super) fn from_json(values: &Map<String, Value>) -> Self {
        let flag = |key: &str| values.get(key).and_then(Value::as_bool);
        Self {
            all_commands: flag("allCommandsMenu"),
            send_to: flag("menuSendTo"),
            create_shortcut: flag("menuCreateShortcut"),
            copy_as_path: flag("menuCopyAsPath"),
            app_extensions_submenu: flag("menuAppExtensionsSubmenu"),
            main_menu_apps: values.get("menuMainMenuApps").and_then(read_texts),
            primary_inline: flag("menuPrimaryInline"),
            show_more_options: flag("menuShowMoreOptions"),
            properties_at_bottom: flag("menuPropertiesAtBottom"),
        }
    }
}

/// Every app extension, the default of [`MenuPreferences::main_menu_apps`].
fn every_app() -> Vec<String> {
    APP_EXTENSIONS.iter().map(|&app| app.to_owned()).collect()
}

/// Whether `apps` is the default, every app extension in the main menu.
fn is_every_app(apps: &Vec<String>) -> bool {
    *apps == every_app()
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes the field by reference"
)]
fn is_true(value: &bool) -> bool {
    *value
}

/// Whether `key` may name a command or source of the menus: ASCII
/// letters and digits, at most [`MAX_MENU_KEY`].
pub fn is_menu_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= MAX_MENU_KEY && key.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The keys of `keys` that read as such, each once, at most
/// [`MAX_MENU_KEYS`]: the file may have been edited by hand. The known
/// apps come in [`APP_EXTENSIONS`]' order, so turning one off and on again
/// gives back the list as it was.
fn canonical_keys(keys: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for key in keys.iter().filter(|key| is_menu_key(key)) {
        if !kept.contains(key) && kept.len() < MAX_MENU_KEYS {
            kept.push(key.clone());
        }
    }
    kept.sort_by_key(|key| APP_EXTENSIONS.iter().position(|app| app == key));
    kept
}

/// The texts of a list, or `None` when `value` is not a list of texts.
fn read_texts(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|text| text.as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The defaults are the menu as it was: Copy as path, Show more
    /// options and every app in the main menu, Properties at the bottom;
    /// nothing of them is stored.
    ///
    /// parity: CMD-046
    #[test]
    fn the_defaults_are_stored_as_nothing() {
        let defaults = MenuPreferences::default();
        assert!(defaults.copy_as_path && defaults.show_more_options && defaults.properties_at_bottom);
        assert!(!defaults.all_commands && !defaults.send_to && !defaults.primary_inline);
        assert!(APP_EXTENSIONS.iter().all(|app| defaults.app_in_main_menu(app)));
        assert_eq!(serde_json::to_value(&defaults).unwrap(), json!({}));
        // An app turned off and on again comes back in its place, so the
        // list is every app again and stored as nothing.
        let mut menu = MenuPreferences::default();
        menu.apply(&MenuUpdate {
            main_menu_apps: Some(vec!["editors".into(), "shareWith".into(), "terminal".into()]),
            ..MenuUpdate::default()
        });
        assert_eq!(serde_json::to_value(&menu).unwrap(), json!({}));
    }

    /// Each key is read, stored when it differs and read back; values of
    /// the wrong type and keys that are no keys are dropped.
    ///
    /// parity: CMD-046
    #[test]
    fn the_switches_round_trip_and_bad_values_are_dropped() {
        let stored = json!({
            "allCommandsMenu": true, "menuSendTo": true, "menuCreateShortcut": "yes",
            "menuCopyAsPath": false, "menuAppExtensionsSubmenu": false,
            "menuMainMenuApps": ["terminal", "terminal", "no such key!", "editors"],
            "menuPrimaryInline": true, "menuShowMoreOptions": false, "menuPropertiesAtBottom": false
        });
        let update = MenuUpdate::from_json(stored.as_object().unwrap());
        assert_eq!(update.create_shortcut, None, "not a flag");
        let mut menu = MenuPreferences::default();
        menu.apply(&update);
        assert!(menu.all_commands && menu.send_to && !menu.create_shortcut);
        assert!(!menu.copy_as_path && !menu.app_extensions_submenu && menu.primary_inline);
        assert!(!menu.show_more_options && !menu.properties_at_bottom);
        assert_eq!(menu.main_menu_apps, ["terminal", "editors"]);
        let written = serde_json::to_value(&menu).unwrap();
        let mut again = MenuPreferences::default();
        again.apply(&MenuUpdate::from_json(written.as_object().unwrap()));
        assert_eq!(again, menu);
        assert_eq!(Placement::from_key("submenu"), Some(Placement::Submenu));
        assert_eq!(SourcePlacement::from_key("mixed"), Some(SourcePlacement::Mixed));
        assert_eq!(Placement::from_key("Menu"), None);
    }
}
