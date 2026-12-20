// SPDX-License-Identifier: AGPL-3.0-only
//! Where each command of the right-click menu goes (CMD-046): its source,
//! its group, and its place in each style.
//!
//! Every command the menus can list beyond the fixed ones (Open,
//! Properties, View, …) is a [`MenuCommand`]. Its source says whose it is:
//! Windows' own, an app extension (Open in Terminal, the editors, Share
//! with), the service actions, or the app's own. A menu is built as
//! plain rows by `entries.rs`, then [`arrange`] puts each row where its
//! command's placement says, for the style:
//!
//! * Windows 11 · Compact actions follows Windows 11's own switches
//!   (Settings › Personalization › Context menu since KB5127936): its File
//!   actions, App extensions › and "Show more options";
//! * Windows 11 · All commands keeps Windows' commands flat, then each other
//!   source in a submenu of its own (layout B), then Properties;
//! * the classic menu stays as Windows lists it.
//!
//! A new command is one more [`MenuCommand`] with its key, group and
//! actions; [`arrange`] places it with the others of its source, with no
//! code of its own.

use std::collections::BTreeMap;

use ox_core::settings::{MenuPreferences, MenuUpdate, Placement, Preferences, SourcePlacement};

use super::entries::ContextMenu;
use crate::icons::Icon;
use crate::window::menu_popover::{ItemAvailability, MenuAction, MenuEntry, MenuItem};
use crate::window::window_action::WindowAction;

/// How a menu is laid out: the Settings choice "Right-click menu".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arrangement {
    /// Windows 10 · Classic, or Windows 11's classic menu ("Show more
    /// options", Shift+right-click): every command, as Windows lists them.
    Classic,
    /// Windows 11 · Compact actions: Windows 11's menu, with the strip.
    Compact,
    /// Windows 11 · All commands: Windows 11's look with every command.
    AllCommands,
}

/// Whose a command is, which decides the submenu and section it goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Source {
    /// Windows 11 File Explorer's own commands.
    Windows,
    /// Commands apps add, which Windows 11 lists in the main menu or in
    /// App extensions ›.
    Apps,
    /// The service actions, installed programs' and scripts' commands.
    Services,
    /// the app's own commands, which Windows doesn't have.
    OpenXplorer,
}

impl Source {
    /// The sources after Windows', in the order their sections follow
    /// Windows' commands: App extensions › last, as Windows 11 lists it.
    pub(crate) const OTHERS: [Source; 3] = [Source::Services, Source::OpenXplorer, Source::Apps];

    /// The submenu that holds the source's commands, such as
    /// `OpenXplorer ›`, with the glyph and action of its row.
    fn submenu(self, children: Vec<MenuEntry>) -> MenuItem {
        match self {
            Source::Windows | Source::Apps => MenuItem::submenu(
                ox_core::i18n::gettext_static("App extensions"),
                Icon::Apps,
                WindowAction::CustomizeMenu,
                children,
            ),
            Source::Services => MenuItem::submenu(
                ox_core::i18n::gettext_static("Service actions"),
                Icon::Apps,
                WindowAction::ManageServiceActions,
                children,
            ),
            Source::OpenXplorer => {
                MenuItem::submenu("OpenXplorer", Icon::Apps, WindowAction::CustomizeMenu, children)
                    .with_application_icon(Some(crate::config::APP_ID))
            }
        }
    }

    /// Where the source's commands go in `arrangement` unless the user
    /// chose: Windows 11 · All commands puts each source in its own
    /// submenu; Compact actions keeps the app's commands where Windows
    /// 11's menu has room for them, and the service actions in their
    /// submenu, as before.
    pub(crate) fn default_placement(self, arrangement: Arrangement) -> SourcePlacement {
        match (self, arrangement) {
            (Source::OpenXplorer, Arrangement::Compact) | (Source::Windows | Source::Apps, _) => {
                SourcePlacement::Mixed
            }
            _ => SourcePlacement::Submenu,
        }
    }
}

/// The group a command is listed in, in the menus and in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Group {
    /// Cut, Copy, Rename, Share and Delete: the strip, or rows.
    Primary,
    /// Windows' commands to open and keep items.
    Open,
    /// Windows 11's File actions, each a switch of its own.
    FileActions,
    /// What apps add.
    Apps,
    /// The service actions.
    Services,
    /// the app's own.
    Own,
}

impl Group {
    /// The source of the group's commands.
    pub(crate) const fn source(self) -> Source {
        match self {
            Group::Primary | Group::Open | Group::FileActions => Source::Windows,
            Group::Apps => Source::Apps,
            Group::Services => Source::Services,
            Group::Own => Source::OpenXplorer,
        }
    }
}

/// One command of the menus beyond the fixed ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum MenuCommand {
    Cut,
    Copy,
    Rename,
    Share,
    Delete,
    OpenInNewTab,
    OpenInNewWindow,
    OpenWith,
    OpenFileLocation,
    PinToQuickAccess,
    Favorites,
    CompressTo,
    PreviousVersions,
    SendTo,
    CreateShortcut,
    CopyAsPath,
    Terminal,
    Editors,
    ShareWith,
    ServiceActions,
    ExtractHere,
    CompareFiles,
    ShowTarget,
    Duplicate,
    NewFolderWithSelection,
    CalculateFolderSize,
    AnalyzeDiskUsage,
    CacheForSearch,
    PinThisFolder,
    RenameItems,
    BulkRename,
    SignOut,
    Tags,
    OpenAsAdministrator,
}

/// A command's facts: its key, group, and the actions its rows run.
struct Facts {
    key: &'static str,
    group: Group,
    actions: &'static [WindowAction],
}

impl MenuCommand {
    /// Every command, in the order Settings lists them.
    pub(crate) const ALL: [MenuCommand; 34] = [
        MenuCommand::Cut,
        MenuCommand::Copy,
        MenuCommand::Rename,
        MenuCommand::Share,
        MenuCommand::Delete,
        MenuCommand::OpenInNewTab,
        MenuCommand::OpenInNewWindow,
        MenuCommand::OpenWith,
        MenuCommand::OpenFileLocation,
        MenuCommand::PinToQuickAccess,
        MenuCommand::Favorites,
        MenuCommand::CompressTo,
        MenuCommand::PreviousVersions,
        MenuCommand::SendTo,
        MenuCommand::CreateShortcut,
        MenuCommand::CopyAsPath,
        MenuCommand::Terminal,
        MenuCommand::Editors,
        MenuCommand::ShareWith,
        MenuCommand::ServiceActions,
        MenuCommand::ExtractHere,
        MenuCommand::CompareFiles,
        MenuCommand::ShowTarget,
        MenuCommand::Duplicate,
        MenuCommand::NewFolderWithSelection,
        MenuCommand::CalculateFolderSize,
        MenuCommand::AnalyzeDiskUsage,
        MenuCommand::CacheForSearch,
        MenuCommand::PinThisFolder,
        MenuCommand::RenameItems,
        MenuCommand::BulkRename,
        MenuCommand::SignOut,
        MenuCommand::Tags,
        MenuCommand::OpenAsAdministrator,
    ];

    const fn facts(self) -> Facts {
        use WindowAction as A;
        let (key, group, actions): (_, _, &'static [WindowAction]) = match self {
            MenuCommand::Cut => ("cut", Group::Primary, &[A::Cut]),
            MenuCommand::Copy => ("copy", Group::Primary, &[A::Copy]),
            MenuCommand::Rename => ("rename", Group::Primary, &[A::Rename]),
            MenuCommand::Share => ("share", Group::Primary, &[A::Share]),
            MenuCommand::Delete => ("delete", Group::Primary, &[A::Trash]),
            MenuCommand::OpenInNewTab => ("openInNewTab", Group::Open, &[A::OpenTab, A::OpenSelectionInTabs]),
            MenuCommand::OpenInNewWindow => ("openInNewWindow", Group::Open, &[A::OpenWindow]),
            MenuCommand::OpenWith => ("openWith", Group::Open, &[A::OpenWith, A::OpenWithApp]),
            MenuCommand::OpenFileLocation => (
                "openFileLocation",
                Group::Open,
                &[
                    A::OpenFileLocation,
                    A::OpenFileLocationInTab,
                    A::OpenFileLocationInWindow,
                ],
            ),
            MenuCommand::PinToQuickAccess => ("pinToQuickAccess", Group::Open, &[A::PinSelected]),
            MenuCommand::Favorites => (
                "favorites",
                Group::Open,
                &[A::AddToFavorites, A::RemoveFromFavorites],
            ),
            MenuCommand::CompressTo => ("compressTo", Group::Open, &[A::CompressTo]),
            MenuCommand::PreviousVersions => ("previousVersions", Group::Open, &[A::PreviousVersions]),
            MenuCommand::SendTo => ("sendTo", Group::FileActions, &[A::SendTo]),
            MenuCommand::CreateShortcut => ("createShortcut", Group::FileActions, &[A::CreateShortcut]),
            MenuCommand::CopyAsPath => ("copyAsPath", Group::FileActions, &[A::CopyPath]),
            MenuCommand::Terminal => ("terminal", Group::Apps, &[A::OpenInTerminal]),
            MenuCommand::Editors => ("editors", Group::Apps, &[A::OpenInEditor]),
            MenuCommand::ShareWith => ("shareWith", Group::Apps, &[]),
            MenuCommand::ServiceActions => ("serviceActions", Group::Services, &[A::ManageServiceActions]),
            MenuCommand::ExtractHere => ("extractHere", Group::Own, &[A::ExtractHere]),
            MenuCommand::CompareFiles => ("compareFiles", Group::Own, &[A::CompareFiles]),
            MenuCommand::ShowTarget => ("showTarget", Group::Own, &[A::ShowTarget]),
            MenuCommand::Duplicate => ("duplicate", Group::Own, &[A::Duplicate]),
            MenuCommand::NewFolderWithSelection => {
                ("newFolderWithSelection", Group::Own, &[A::NewFolderWithSelection])
            }
            MenuCommand::CalculateFolderSize => (
                "calculateFolderSize",
                Group::Own,
                &[A::CalculateFolderSize, A::CalculateFolderSizes],
            ),
            MenuCommand::AnalyzeDiskUsage => (
                "analyzeDiskUsage",
                Group::Own,
                &[A::AnalyzeDiskUsageOf, A::AnalyseDiskUsage],
            ),
            MenuCommand::CacheForSearch => {
                ("cacheForSearch", Group::Own, &[A::CacheFolderOf, A::CacheFolder])
            }
            MenuCommand::PinThisFolder => ("pinThisFolder", Group::Own, &[A::PinFolder]),
            MenuCommand::RenameItems => ("renameItems", Group::Own, &[A::RenameItems]),
            MenuCommand::BulkRename => ("bulkRename", Group::Own, &[A::BulkRename]),
            MenuCommand::SignOut => ("signOut", Group::Own, &[A::SignOut]),
            MenuCommand::Tags => ("tags", Group::Own, &[A::ToggleColourTag]),
            MenuCommand::OpenAsAdministrator => {
                ("openAsAdministrator", Group::Own, &[A::OpenAsAdministrator])
            }
        };
        Facts { key, group, actions }
    }

    /// The key Settings stores the command's choice under.
    pub(crate) const fn key(self) -> &'static str {
        self.facts().key
    }

    /// The group it is listed in.
    pub(crate) const fn group(self) -> Group {
        self.facts().group
    }

    /// Whose it is.
    pub(crate) const fn source(self) -> Source {
        self.group().source()
    }

    /// The command stored as `key`.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.key() == key)
    }

    /// The command a menu row is: named by its key, or known by its
    /// action. `None` for a fixed row, such as Open or Properties.
    pub(crate) fn of(item: &MenuItem) -> Option<Self> {
        if let Some(key) = item.command_key {
            return Self::from_key(key);
        }
        let MenuAction::Window(action) = item.action else {
            return None;
        };
        Self::ALL
            .into_iter()
            .find(|command| command.facts().actions.contains(&action))
    }
}

/// What a menu's layout depends on: its style and the switches of
/// Settings › Menus & shortcuts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuLayout {
    /// The style it is built in.
    pub(crate) arrangement: Arrangement,
    /// The menu's settings: Windows' own switches.
    pub(crate) menu: MenuPreferences,
    /// The places the user chose for single commands, by command.
    pub(crate) placements: BTreeMap<MenuCommand, Placement>,
    /// The places the user chose for whole sources, by source.
    pub(crate) sources: BTreeMap<Source, SourcePlacement>,
}

impl MenuLayout {
    /// The layout of a menu in `arrangement` with no choices of the
    /// user's: the app's defaults.
    pub(crate) fn new(arrangement: Arrangement) -> Self {
        Self {
            arrangement,
            menu: MenuPreferences::default(),
            placements: BTreeMap::new(),
            sources: BTreeMap::new(),
        }
    }

    /// The layout `preferences` give a menu in `arrangement`.
    pub(crate) fn from_preferences(preferences: &Preferences, arrangement: Arrangement) -> Self {
        Self {
            menu: preferences.menu.clone(),
            ..Self::new(arrangement)
        }
    }

    /// Where `source`'s commands go together.
    pub(crate) fn source_placement(&self, source: Source) -> SourcePlacement {
        self.sources
            .get(&source)
            .copied()
            .unwrap_or_else(|| source.default_placement(self.arrangement))
    }

    /// Where `command` goes; `listed` when the style's own builder listed
    /// it, rather than the classic menu alone.
    pub(crate) fn placement(&self, command: MenuCommand, listed: bool) -> Placement {
        let compact = self.arrangement == Arrangement::Compact;
        // In Windows 11's menu, each File action is Windows' own switch
        // alone, whatever was chosen in another style.
        if let Some((read, _)) = windows_switch(command).filter(|_| compact) {
            return if read(&self.menu) {
                Placement::Menu
            } else {
                Placement::Hidden
            };
        }
        let chosen = self.placements.get(&command).copied();
        if chosen == Some(Placement::Hidden) {
            return Placement::Hidden;
        }
        match command.group() {
            Group::Primary | Group::Open | Group::FileActions => Placement::Menu,
            Group::Apps => {
                if self.menu.app_in_main_menu(command.key()) {
                    Placement::Menu
                } else if self.menu.app_extensions_submenu {
                    Placement::Submenu
                } else {
                    Placement::Hidden
                }
            }
            Group::Services | Group::Own => {
                if let Some(chosen) = chosen {
                    return chosen;
                }
                // Compact actions keeps what Windows 11's menu has room
                // for; the rest is behind Show more options.
                if compact && !listed {
                    return Placement::Hidden;
                }
                match self.source_placement(command.source()) {
                    SourcePlacement::Submenu => Placement::Submenu,
                    SourcePlacement::Section | SourcePlacement::Mixed => Placement::Menu,
                }
            }
        }
    }
}

/// The rows of one source beside Windows' commands: its own rows and its
/// submenu's.
#[derive(Default)]
struct SourceRows {
    rows: Vec<MenuEntry>,
    submenu: Vec<MenuEntry>,
}

/// Whether `item` runs `action`.
fn runs(item: &MenuItem, action: WindowAction) -> bool {
    item.action == MenuAction::Window(action)
}

/// "Customize menu", the last row of Windows 11's menu since KB5127936,
/// which opens Settings › Menus & shortcuts.
pub(crate) fn customize_menu_item() -> MenuItem {
    MenuItem::new(
        ox_core::i18n::gettext_static("Customize menu"),
        Icon::Settings,
        WindowAction::CustomizeMenu,
    )
}

/// One of Windows 11's own switches: how the menu's settings read it,
/// and the change that sets it.
pub(crate) type WindowsSwitch = (fn(&MenuPreferences) -> bool, fn(bool) -> MenuUpdate);

/// Windows 11's own switch of `command`, one of its File actions (Send
/// to, Create shortcut, Copy as path).
pub(crate) fn windows_switch(command: MenuCommand) -> Option<WindowsSwitch> {
    let switch: WindowsSwitch = match command {
        MenuCommand::SendTo => (
            |menu| menu.send_to,
            |on| MenuUpdate {
                send_to: Some(on),
                ..MenuUpdate::default()
            },
        ),
        MenuCommand::CreateShortcut => (
            |menu| menu.create_shortcut,
            |on| MenuUpdate {
                create_shortcut: Some(on),
                ..MenuUpdate::default()
            },
        ),
        MenuCommand::CopyAsPath => (
            |menu| menu.copy_as_path,
            |on| MenuUpdate {
                copy_as_path: Some(on),
                ..MenuUpdate::default()
            },
        ),
        _ => return None,
    };
    Some(switch)
}

/// Whether `item` is a Show more options row, of the file list's menus,
/// the navigation pane's or a place's.
fn is_more_options_row(item: &MenuItem) -> bool {
    [
        WindowAction::ShowMoreOptions,
        WindowAction::SidebarMoreOptions,
        WindowAction::PlaceMoreOptions,
    ]
    .into_iter()
    .any(|action| runs(item, action))
}

/// `entries`, a Windows 11 menu, ended as Windows 11 ends its menus since
/// KB5127936: its Show more options row, kept only while
/// `show_more_options` (Settings' switch of that name), then Customize
/// menu, in a group of their own at the bottom.
pub(crate) fn end_menu(entries: Vec<MenuEntry>, show_more_options: bool) -> Vec<MenuEntry> {
    let mut more = None;
    let mut groups: Vec<Vec<MenuEntry>> = Vec::new();
    for group in split(entries) {
        let mut kept = Vec::new();
        for item in group {
            if is_more_options_row(&item) {
                more = Some(item);
            } else {
                kept.push(item.into());
            }
        }
        groups.push(kept);
    }
    let mut last: Vec<MenuEntry> = more
        .filter(|_| show_more_options)
        .into_iter()
        .map(MenuEntry::from)
        .collect();
    last.push(customize_menu_item().into());
    groups.push(last);
    joined(groups)
}

/// The rows of `classic`, the classic menu of the same item, that
/// Windows 11 · Compact actions can add to `compact`: Send to and
/// Create shortcut, and the app's own commands, which are behind
/// Show more options until the user places them in the menu. Copy as
/// path is never added: its switch only takes it out where the compact
/// menu lists it, as Windows 11's does.
pub(crate) fn compact_candidates(compact: &ContextMenu, classic: &[MenuEntry]) -> Vec<MenuEntry> {
    let listed: Vec<MenuCommand> = compact
        .entries
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item(item) => MenuCommand::of(item),
            MenuEntry::Divider => None,
        })
        .collect();
    classic
        .iter()
        .filter(|entry| match entry {
            MenuEntry::Item(item) => MenuCommand::of(item).is_some_and(|command| {
                matches!(command.group(), Group::FileActions | Group::Own)
                    && command != MenuCommand::CopyAsPath
                    && !listed.contains(&command)
            }),
            MenuEntry::Divider => false,
        })
        .cloned()
        .collect()
}

/// `entries` split at their dividers into groups, the empty ones left
/// out.
fn split(entries: Vec<MenuEntry>) -> Vec<Vec<MenuItem>> {
    let mut groups: Vec<Vec<MenuItem>> = vec![Vec::new()];
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => groups.last_mut().expect("a group").push(item),
            MenuEntry::Divider => groups.push(Vec::new()),
        }
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// `groups` joined by dividers, the empty ones left out.
fn joined(groups: Vec<Vec<MenuEntry>>) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for group in groups.into_iter().filter(|group| !group.is_empty()) {
        if !entries.is_empty() {
            entries.push(MenuEntry::Divider);
        }
        entries.extend(group);
    }
    entries
}

/// `menu`, a menu of the Windows 11 or classic style, laid out as
/// `layout` says (CMD-046). `candidates` are rows the style's own
/// builder left out that the user may place in it
/// ([`compact_candidates`]).
pub(crate) fn arrange(menu: ContextMenu, candidates: Vec<MenuEntry>, layout: &MenuLayout) -> ContextMenu {
    if layout.arrangement == Arrangement::Classic {
        let entries = menu
            .entries
            .into_iter()
            .filter(|entry| match entry {
                MenuEntry::Item(item) => MenuCommand::of(item)
                    .is_none_or(|command| layout.placements.get(&command) != Some(&Placement::Hidden)),
                MenuEntry::Divider => true,
            })
            .collect();
        return ContextMenu {
            entries: joined(split(entries).into_iter().map(into_entries).collect()),
            strip: menu.strip,
        };
    }
    let all = layout.arrangement == Arrangement::AllCommands;
    let mut properties = None;
    let mut sources: BTreeMap<Source, SourceRows> = BTreeMap::new();
    let mut groups: Vec<Vec<MenuEntry>> = Vec::new();
    for group in split(menu.entries) {
        let mut kept = Vec::new();
        for item in group {
            if runs(&item, WindowAction::Properties) && (all || layout.menu.properties_at_bottom) {
                properties = Some(item);
                continue;
            }
            place(item, true, layout, &mut kept, &mut sources);
        }
        groups.push(kept);
    }
    // Rows only the classic menu had: Windows' File actions go with
    // Windows' commands, after Compress to and Copy as path.
    let mut added = Vec::new();
    for item in split(candidates).into_iter().flatten() {
        place(item, false, layout, &mut added, &mut sources);
    }
    if !added.is_empty() {
        let is_anchor = |entry: &MenuEntry| {
            matches!(entry, MenuEntry::Item(item)
                if matches!(MenuCommand::of(item), Some(MenuCommand::CompressTo | MenuCommand::CopyAsPath)))
        };
        let anchor = groups
            .iter()
            .enumerate()
            .find_map(|(at, group)| group.iter().rposition(is_anchor).map(|row| (at, row + 1)));
        match anchor {
            Some((at, row)) => {
                groups[at].splice(row..row, added);
            }
            None => groups.push(added),
        }
    }
    let mut strip = menu.strip;
    if layout.menu.primary_inline && !strip.is_empty() {
        let rows = strip
            .drain(..)
            .map(|item| {
                let availability = match item.availability {
                    ItemAvailability::ShownWhileEnabled => ItemAvailability::FollowsAction,
                    other => other,
                };
                MenuItem { availability, ..item }.into()
            })
            .collect();
        groups.insert(groups.len().min(1), rows);
    }
    for source in Source::OTHERS {
        let Some(SourceRows { mut rows, submenu }) = sources.remove(&source) else {
            continue;
        };
        if !submenu.is_empty() {
            rows.push(source.submenu(submenu).into());
        }
        groups.push(rows);
    }
    groups.push(properties.into_iter().map(MenuEntry::from).collect());
    ContextMenu {
        entries: end_menu(joined(groups), !all && layout.menu.show_more_options),
        strip,
    }
}

/// `group` as menu entries.
fn into_entries(group: Vec<MenuItem>) -> Vec<MenuEntry> {
    group.into_iter().map(MenuEntry::from).collect()
}

/// Puts `item` where its command goes: kept in `kept`, its own group,
/// or in its source's rows or submenu; nowhere when hidden. `listed` when
/// the style's own builder listed it. A source's submenu row, such as
/// Service actions ›, gives its rows to its source.
fn place(
    item: MenuItem,
    listed: bool,
    layout: &MenuLayout,
    kept: &mut Vec<MenuEntry>,
    sources: &mut BTreeMap<Source, SourceRows>,
) {
    let Some(command) = MenuCommand::of(&item) else {
        kept.push(item.into());
        return;
    };
    let source = command.source();
    let placement = layout.placement(command, listed);
    if placement == Placement::Hidden {
        return;
    }
    // The service actions come as their own submenu, and Configure
    // service actions… as a row of its own after it.
    if command == MenuCommand::ServiceActions {
        let rows = sources.entry(source).or_default();
        let mut children = if item.submenu.is_empty() {
            let configure = std::iter::once(MenuEntry::Divider).filter(|_| !rows.submenu.is_empty());
            configure.chain([item.into()]).collect()
        } else {
            item.submenu
        };
        match layout.source_placement(source) {
            SourcePlacement::Submenu => rows.submenu.append(&mut children),
            SourcePlacement::Section => rows.rows.append(&mut children),
            SourcePlacement::Mixed => kept.extend(
                children
                    .into_iter()
                    .filter(|entry| matches!(entry, MenuEntry::Item(_))),
            ),
        }
        return;
    }
    match (placement, source) {
        (Placement::Menu, Source::Windows | Source::Apps) => kept.push(item.into()),
        (Placement::Menu, _) if layout.source_placement(source) == SourcePlacement::Mixed => {
            kept.push(item.into());
        }
        (Placement::Menu, _) => sources.entry(source).or_default().rows.push(item.into()),
        (_, Source::Windows) => kept.push(item.into()),
        _ => sources.entry(source).or_default().submenu.push(item.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command has a key of its own that reads back, and every
    /// action names one command at most.
    ///
    /// parity: CMD-046
    #[test]
    fn every_command_has_its_own_key_and_actions() {
        for command in MenuCommand::ALL {
            assert_eq!(MenuCommand::from_key(command.key()), Some(command));
            assert!(ox_core::settings::is_menu_key(command.key()), "{command:?}");
            for action in command.facts().actions {
                let others = MenuCommand::ALL
                    .into_iter()
                    .filter(|other| *other != command && other.facts().actions.contains(action));
                assert_eq!(others.count(), 0, "{action:?}");
            }
        }
        let share_with =
            MenuItem::new("Share with", Icon::Share, WindowAction::SendTo).for_command("shareWith");
        assert_eq!(MenuCommand::of(&share_with), Some(MenuCommand::ShareWith));
        let send_to = MenuItem::new("Send to", Icon::Share, WindowAction::SendTo);
        assert_eq!(MenuCommand::of(&send_to), Some(MenuCommand::SendTo));
    }
}
