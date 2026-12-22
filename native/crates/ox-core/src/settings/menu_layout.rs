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
use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// The app extensions of the menus, by the key [`MenuPreferences::main_menu_apps`]
/// stores: a folder's Open in Terminal, the text and code editors' "Edit
/// in" and "Open in", and Share with. Windows puts each app that adds
/// commands in the main menu or in its App extensions submenu.
pub const APP_EXTENSIONS: [&str; 3] = ["terminal", "editors", "shareWith"];

/// The longest key a menu list keeps, such as `"shareWith"`.
pub const MAX_MENU_KEY: usize = 48;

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
    /// Windows 11 menu listed it before KB5127936; off in Pure Windows
    /// mode. Stored only when off.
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
    /// opens it either way). On by default, as the menu had it before (the
    /// owner, 2026-12-22: "keep it on"); Windows has it off since
    /// KB5127936. Stored only when off.
    #[serde(rename = "menuShowMoreOptions", skip_serializing_if = "is_true")]
    pub show_more_options: bool,
    /// Windows' "Move Properties to the bottom of the context menu". On by
    /// default; off in Windows. Stored only when off.
    #[serde(rename = "menuPropertiesAtBottom", skip_serializing_if = "is_true")]
    pub properties_at_bottom: bool,
    /// Windows' "Keep cloud storage actions in their own section": a sync
    /// client's commands ("Always keep on this device", "Free up space"
    /// and its own submenu) stand in a section of their own instead of
    /// among Windows' commands, where the user chose no place for them.
    /// Windows doesn't document its default; taken to be off, as in the
    /// approved mockup. Stored only when on.
    #[serde(rename = "menuCloudSection", skip_serializing_if = "std::ops::Not::not")]
    pub cloud_section: bool,
    /// "Use my right-click menu changes" (CMD-047): the choices of
    /// [`Self::placements`] and [`Self::sources`] apply. On by default;
    /// off in Pure Windows mode, as Windows has only its own switches, and
    /// the choices stay saved. While the mode holds it off, the menus offer
    /// no service actions either. Stored only when off.
    #[serde(rename = "useCustomMenu", skip_serializing_if = "is_true")]
    pub use_custom_menu: bool,
    /// Where the user put each command, by its key, such as
    /// `{"duplicate": "hidden"}`; a command not listed goes where its
    /// style puts it. Stored only when there is one.
    #[serde(rename = "menuPlacements", skip_serializing_if = "BTreeMap::is_empty")]
    pub placements: BTreeMap<String, Placement>,
    /// Where the user put each source's commands together, by its key,
    /// such as `{"services": "section"}`. Stored only when there is one.
    #[serde(rename = "menuSources", skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, SourcePlacement>,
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
            cloud_section: false,
            use_custom_menu: true,
            placements: BTreeMap::new(),
            sources: BTreeMap::new(),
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
            (&mut self.cloud_section, update.cloud_section),
            (&mut self.use_custom_menu, update.use_custom_menu),
        ];
        for (slot, value) in flags {
            if let Some(value) = value {
                *slot = value;
            }
        }
        if let Some(apps) = &update.main_menu_apps {
            self.main_menu_apps = canonical_keys(apps);
        }
        if let Some(placements) = &update.placements {
            self.placements = canonical_choices(placements);
        }
        if let Some(sources) = &update.sources {
            self.sources = canonical_choices(sources);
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
    /// See [`MenuPreferences::cloud_section`].
    pub cloud_section: Option<bool>,
    /// See [`MenuPreferences::use_custom_menu`].
    pub use_custom_menu: Option<bool>,
    /// See [`MenuPreferences::placements`]; entries that do not read as
    /// such are dropped.
    pub placements: Option<BTreeMap<String, Placement>>,
    /// See [`MenuPreferences::sources`]; entries that do not read as such
    /// are dropped.
    pub sources: Option<BTreeMap<String, SourcePlacement>>,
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
            cloud_section: flag("menuCloudSection"),
            use_custom_menu: flag("useCustomMenu"),
            placements: values
                .get("menuPlacements")
                .and_then(|value| read_choices(value, Placement::from_key)),
            sources: values
                .get("menuSources")
                .and_then(|value| read_choices(value, SourcePlacement::from_key)),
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

/// The key a source named `name` is stored under, starting with `prefix`,
/// such as `cloudNextcloud` for the sync client Nextcloud: `prefix` and
/// the name itself while it is letters and digits alone and fits
/// [`MAX_MENU_KEY`]; else `prefix`, its letters and digits, shortened,
/// `x` and a hash of the whole name, so two names never share a key, and
/// no name shares the prefix alone.
pub fn named_menu_key(prefix: &str, name: &str) -> String {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
    if plain && prefix.len() + name.len() <= MAX_MENU_KEY {
        return format!("{prefix}{name}");
    }
    let hash = blake3::hash(name.as_bytes()).to_hex();
    let hash = &hash.as_str()[..16];
    let room = MAX_MENU_KEY.saturating_sub(prefix.len() + 1 + hash.len());
    let letters: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(room)
        .collect();
    format!("{prefix}{letters}x{hash}")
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

/// The entries of `choices` whose key reads as a key, at most
/// [`MAX_MENU_KEYS`]: the file may have been edited by hand.
fn canonical_choices<T: Copy>(choices: &BTreeMap<String, T>) -> BTreeMap<String, T> {
    choices
        .iter()
        .filter(|(key, _)| is_menu_key(key))
        .take(MAX_MENU_KEYS)
        .map(|(key, choice)| (key.clone(), *choice))
        .collect()
}

/// The choices of an object, each read by `read`, or `None` when `value`
/// is not an object; an entry that does not read is dropped.
fn read_choices<T>(value: &Value, read: fn(&str) -> Option<T>) -> Option<BTreeMap<String, T>> {
    let object = value.as_object()?;
    Some(
        object
            .iter()
            .filter_map(|(key, choice)| Some((key.clone(), read(choice.as_str()?)?)))
            .collect(),
    )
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
        assert!(!defaults.cloud_section);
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
            "menuPrimaryInline": true, "menuShowMoreOptions": false, "menuPropertiesAtBottom": false,
            "menuCloudSection": true, "useCustomMenu": false,
            "menuPlacements": {"duplicate": "hidden", "cut": "nowhere", "bad key!": "menu", "tags": 3},
            "menuSources": {"services": "section", "openxplorer": "Mixed"}
        });
        let update = MenuUpdate::from_json(stored.as_object().unwrap());
        assert_eq!(update.create_shortcut, None, "not a flag");
        let mut menu = MenuPreferences::default();
        menu.apply(&update);
        assert!(menu.all_commands && menu.send_to && !menu.create_shortcut);
        assert!(!menu.copy_as_path && !menu.app_extensions_submenu && menu.primary_inline);
        assert!(!menu.show_more_options && !menu.properties_at_bottom && menu.cloud_section);
        assert_eq!(menu.main_menu_apps, ["terminal", "editors"]);
        assert!(!menu.use_custom_menu);
        assert_eq!(
            menu.placements,
            BTreeMap::from([("duplicate".to_owned(), Placement::Hidden)])
        );
        assert_eq!(
            menu.sources,
            BTreeMap::from([("services".to_owned(), SourcePlacement::Section)])
        );
        let written = serde_json::to_value(&menu).unwrap();
        let mut again = MenuPreferences::default();
        again.apply(&MenuUpdate::from_json(written.as_object().unwrap()));
        assert_eq!(again, menu);
        assert_eq!(Placement::from_key("submenu"), Some(Placement::Submenu));
        assert_eq!(SourcePlacement::from_key("mixed"), Some(SourcePlacement::Mixed));
        assert_eq!(Placement::from_key("Menu"), None);
    }
}
