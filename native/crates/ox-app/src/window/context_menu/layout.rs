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
//!   source in a submenu of its own (layout B), then Properties; Windows'
//!   per-app switches put other apps' commands beside those submenus;
//! * the classic menu stays as Windows lists it.
//!
//! A new command is one more [`MenuCommand`] with its key, group and
//! actions; [`arrange`] places it with the others of its source, with no
//! code of its own.

use std::collections::BTreeMap;

use ox_core::settings::{MenuPreferences, MenuUpdate, Placement, Preferences, SourcePlacement};

use super::entries::ContextMenu;
use crate::icons::Icon;
use crate::window::menu_popover::{GlyphLook, ItemAvailability, MenuAction, MenuEntry, MenuItem};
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

impl Arrangement {
    /// The arrangement Settings › Right-click menu chose: the classic
    /// menu for Windows 10, else Compact actions or All commands.
    pub(crate) fn chosen(preferences: &Preferences) -> Self {
        match (preferences.context_menu, preferences.menu.all_commands) {
            (ox_core::settings::ContextMenu::Win10, _) => Arrangement::Classic,
            (_, true) => Arrangement::AllCommands,
            (_, false) => Arrangement::Compact,
        }
    }
}

/// Whose a command is, which decides the submenu and section it goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Source {
    /// Windows 11 File Explorer's own commands.
    Windows,
    /// Commands apps add, which Windows 11 lists in the main menu or in
    /// App extensions ›.
    Apps,
    /// A sync client's: its own commands and Windows' "Always keep on this
    /// device" and "Free up space" (CMD-048).
    Cloud,
    /// The service actions, installed programs' and scripts' commands.
    Services,
    /// the app's own commands, which Windows doesn't have.
    OpenXplorer,
}

impl Source {
    /// The sources after Windows', in the order their sections follow
    /// Windows' commands: App extensions › last, as Windows 11 lists it.
    pub(crate) const OTHERS: [Source; 4] =
        [Source::Cloud, Source::Services, Source::OpenXplorer, Source::Apps];

    /// The sources whose commands Settings › Customize right-click menu
    /// places together (CMD-047): App extensions follow Windows' own
    /// switches instead.
    pub(crate) const CHOSEN: [Source; 2] = [Source::Services, Source::OpenXplorer];

    /// The key a source's choice is stored under (`menuSources`).
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Source::Windows => "windows",
            Source::Apps => "apps",
            Source::Cloud => "cloud",
            Source::Services => "services",
            Source::OpenXplorer => "openxplorer",
        }
    }

    /// The source whose choice is stored as `key`.
    fn from_key(key: &str) -> Option<Self> {
        Self::CHOSEN.into_iter().find(|source| source.key() == key)
    }

    /// The submenu that holds the source's commands, such as
    /// `OpenXplorer ›`, with the glyph and action of its row; a sync
    /// client's is named `cloud_title`, as the client names its own.
    fn submenu(self, children: Vec<MenuEntry>, cloud_title: &str) -> MenuItem {
        match self {
            // The cloud looks as the client's own row does.
            Source::Cloud => {
                MenuItem::submenu(cloud_title, Icon::Cloud, WindowAction::CustomizeMenu, children)
                    .with_glyph_look(MenuCommand::SyncClient.glyph_look())
            }
            Source::Windows | Source::Apps => MenuItem::submenu(
                ox_core::i18n::gettext_static("App extensions"),
                Icon::Apps,
                WindowAction::CustomizeMenu,
                children,
            )
            .for_command(Source::Apps.key()),
            Source::Services => MenuItem::submenu(
                ox_core::i18n::gettext_static("Service actions"),
                Icon::Flash,
                WindowAction::ManageServiceActions,
                children,
            ),
            Source::OpenXplorer => MenuItem::submenu(
                "OpenXplorer",
                Icon::Sparkle,
                WindowAction::CustomizeMenu,
                children,
            ),
        }
    }

    /// Where the source's commands go in `arrangement` unless the user
    /// chose: Windows 11 · All commands puts each source in its own
    /// submenu; Compact actions keeps the app's commands where Windows
    /// 11's menu has room for them, and the service actions in their
    /// submenu, as before, and a sync client's where Windows 11 lists
    /// them, in a section of their own while Windows' "Keep cloud storage
    /// actions in their own section" of `menu` is on.
    pub(crate) fn default_placement(
        self,
        arrangement: Arrangement,
        menu: &MenuPreferences,
    ) -> SourcePlacement {
        match (self, arrangement) {
            (Source::Cloud, Arrangement::AllCommands) => SourcePlacement::Submenu,
            (Source::Cloud, _) if menu.cloud_section => SourcePlacement::Section,
            (Source::Cloud, _) => SourcePlacement::Mixed,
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
    /// Cut, Copy, Paste (on a folder), Rename, Share and Delete: the
    /// strip, or rows.
    Primary,
    /// Windows' commands to open and keep items.
    Open,
    /// Windows 11's File actions, each a switch of its own.
    FileActions,
    /// What apps add.
    Apps,
    /// A sync client's commands (CMD-048).
    Cloud,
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
            Group::Cloud => Source::Cloud,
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
    Paste,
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
    RotateImage,
    SyncClient,
    KeepOnDevice,
    FreeUpSpace,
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
    TerminalHere,
    FolderApps,
    FolderVersions,
}

/// The items a command's row is listed for, which Settings shows under its
/// name and filters its list by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandItems {
    /// Files only.
    Files,
    /// Folders only, a drive's and the blank space of one among them.
    Folders,
    /// Files and folders.
    Both,
}

/// A command's facts: its key, its name in Settings, its group, and the
/// actions its rows run.
struct Facts {
    key: &'static str,
    label: &'static str,
    group: Group,
    actions: &'static [WindowAction],
}

impl MenuCommand {
    /// Every command, in the order Settings lists them.
    pub(crate) const ALL: [MenuCommand; 42] = [
        MenuCommand::Cut,
        MenuCommand::Copy,
        MenuCommand::Paste,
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
        MenuCommand::RotateImage,
        MenuCommand::SyncClient,
        MenuCommand::KeepOnDevice,
        MenuCommand::FreeUpSpace,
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
        MenuCommand::TerminalHere,
        MenuCommand::FolderApps,
        MenuCommand::FolderVersions,
    ];

    #[expect(
        clippy::too_many_lines,
        reason = "one entry per command, which reads best as one table"
    )]
    const fn facts(self) -> Facts {
        use crate::i18n::message_id as label;
        use WindowAction as A;
        let (key, label, group, actions): (_, _, _, &'static [WindowAction]) = match self {
            MenuCommand::Cut => ("cut", label("Cut"), Group::Primary, &[A::Cut]),
            MenuCommand::Copy => ("copy", label("Copy"), Group::Primary, &[A::Copy]),
            // A folder's Paste, which pastes into it; empty space's Paste
            // stays, as Windows has no switch for it.
            MenuCommand::Paste => ("paste", label("Paste"), Group::Primary, &[A::PasteInto]),
            MenuCommand::Rename => ("rename", label("Rename"), Group::Primary, &[A::Rename]),
            MenuCommand::Share => ("share", label("Share"), Group::Primary, &[A::Share]),
            MenuCommand::Delete => ("delete", label("Delete"), Group::Primary, &[A::Trash]),
            MenuCommand::OpenInNewTab => (
                "openInNewTab",
                label("Open in new tab"),
                Group::Open,
                &[A::OpenTab, A::OpenSelectionInTabs],
            ),
            MenuCommand::OpenInNewWindow => (
                "openInNewWindow",
                label("Open in new window"),
                Group::Open,
                &[A::OpenWindow],
            ),
            MenuCommand::OpenWith => (
                "openWith",
                label("Open with"),
                Group::Open,
                &[A::OpenWith, A::OpenWithApp],
            ),
            MenuCommand::OpenFileLocation => (
                "openFileLocation",
                label("Open file location"),
                Group::Open,
                &[
                    A::OpenFileLocation,
                    A::OpenFileLocationInTab,
                    A::OpenFileLocationInWindow,
                ],
            ),
            MenuCommand::PinToQuickAccess => (
                "pinToQuickAccess",
                label("Pin to Quick access"),
                Group::Open,
                &[A::PinSelected],
            ),
            MenuCommand::Favorites => (
                "favorites",
                label("Add to Favorites"),
                Group::Open,
                &[A::AddToFavorites, A::RemoveFromFavorites],
            ),
            MenuCommand::CompressTo => ("compressTo", label("Compress to"), Group::Open, &[A::CompressTo]),
            MenuCommand::PreviousVersions => (
                "previousVersions",
                label("Restore previous versions"),
                Group::Open,
                &[A::PreviousVersions],
            ),
            MenuCommand::SendTo => ("sendTo", label("Send to"), Group::FileActions, &[A::SendTo]),
            MenuCommand::CreateShortcut => (
                "createShortcut",
                label("Create shortcut"),
                Group::FileActions,
                &[A::CreateShortcut],
            ),
            MenuCommand::CopyAsPath => (
                "copyAsPath",
                label("Copy as path"),
                Group::FileActions,
                &[A::CopyPath],
            ),
            // Windows' two rows for a picture, Rotate right and Rotate left.
            MenuCommand::RotateImage => (
                "rotateImage",
                label("Rotate image"),
                Group::FileActions,
                &[A::RotateRight, A::RotateLeft],
            ),
            // Settings names its row after the client, such as "Nextcloud".
            MenuCommand::SyncClient => (
                "syncClient",
                label("Sync client"),
                Group::Cloud,
                &[A::SyncClientMenu, A::SyncClientCommand],
            ),
            MenuCommand::KeepOnDevice => (
                "keepOnDevice",
                label("Always keep on this device"),
                Group::Cloud,
                &[A::KeepOnDevice],
            ),
            MenuCommand::FreeUpSpace => (
                "freeUpSpace",
                label("Free up space"),
                Group::Cloud,
                &[A::FreeUpSpace],
            ),
            MenuCommand::Terminal => (
                "terminal",
                label("Open in Terminal"),
                Group::Apps,
                &[A::OpenInTerminal],
            ),
            MenuCommand::Editors => (
                "editors",
                label("Text and code editors"),
                Group::Apps,
                &[A::OpenInEditor],
            ),
            MenuCommand::ShareWith => ("shareWith", label("Share with"), Group::Apps, &[]),
            MenuCommand::ServiceActions => (
                "serviceActions",
                label("Service actions"),
                Group::Services,
                &[A::ManageServiceActions],
            ),
            MenuCommand::ExtractHere => (
                "extractHere",
                label("Extract here"),
                Group::Own,
                &[A::ExtractHere],
            ),
            MenuCommand::CompareFiles => (
                "compareFiles",
                label("Compare files"),
                Group::Own,
                &[A::CompareFiles],
            ),
            MenuCommand::ShowTarget => ("showTarget", label("Show target"), Group::Own, &[A::ShowTarget]),
            MenuCommand::Duplicate => ("duplicate", label("Duplicate"), Group::Own, &[A::Duplicate]),
            MenuCommand::NewFolderWithSelection => (
                "newFolderWithSelection",
                label("New folder with selection"),
                Group::Own,
                &[A::NewFolderWithSelection],
            ),
            MenuCommand::CalculateFolderSize => (
                "calculateFolderSize",
                label("Calculate folder size"),
                Group::Own,
                &[A::CalculateFolderSize, A::CalculateFolderSizes],
            ),
            MenuCommand::AnalyzeDiskUsage => (
                "analyzeDiskUsage",
                label("Analyze disk usage…"),
                Group::Own,
                &[A::AnalyzeDiskUsageOf, A::AnalyseDiskUsage],
            ),
            MenuCommand::CacheForSearch => (
                "cacheForSearch",
                label("Cache this folder for search"),
                Group::Own,
                &[A::CacheFolderOf, A::CacheFolder],
            ),
            MenuCommand::PinThisFolder => (
                "pinThisFolder",
                label("Pin this folder"),
                Group::Own,
                &[A::PinFolder],
            ),
            MenuCommand::RenameItems => (
                "renameItems",
                label("Rename items…"),
                Group::Own,
                &[A::RenameItems],
            ),
            MenuCommand::BulkRename => ("bulkRename", label("Bulk rename…"), Group::Own, &[A::BulkRename]),
            MenuCommand::SignOut => ("signOut", label("Sign out of server…"), Group::Own, &[A::SignOut]),
            MenuCommand::Tags => ("tags", label("Tags"), Group::Own, &[A::ToggleColourTag]),
            MenuCommand::OpenAsAdministrator => (
                "openAsAdministrator",
                label("Open as administrator…"),
                Group::Own,
                &[A::OpenAsAdministrator],
            ),
            // Rows Windows does not have, named by their key alone: a
            // file's Terminal entry, and blank space's apps and versions
            // of the folder shown.
            MenuCommand::TerminalHere => (
                "terminalHere",
                label("Open containing folder in Terminal"),
                Group::Own,
                &[],
            ),
            MenuCommand::FolderApps => ("folderApps", label("Open folder with…"), Group::Own, &[]),
            MenuCommand::FolderVersions => ("folderVersions", label("Previous versions"), Group::Own, &[]),
        };
        Facts {
            key,
            label,
            group,
            actions,
        }
    }

    /// The key Settings stores the command's choice under.
    pub(crate) const fn key(self) -> &'static str {
        self.facts().key
    }

    /// Its name in Settings' list, untranslated.
    pub(crate) const fn label(self) -> &'static str {
        self.facts().label
    }

    /// The group it is listed in.
    pub(crate) const fn group(self) -> Group {
        self.facts().group
    }

    /// How its glyph is drawn, in its menu row and in Settings' list: the
    /// sync client's cloud in the accent colour, the others as they are.
    pub(crate) const fn glyph_look(self) -> GlyphLook {
        GlyphLook {
            mirrored: false,
            accent: matches!(self, MenuCommand::SyncClient),
        }
    }

    /// Its glyph in Settings' list, the one its menu row has.
    pub(crate) const fn icon(self) -> Icon {
        match self {
            MenuCommand::Cut => Icon::Cut,
            MenuCommand::Copy => Icon::Copy,
            MenuCommand::Paste => Icon::ClipboardPaste,
            MenuCommand::Rename | MenuCommand::RenameItems | MenuCommand::BulkRename => Icon::Rename,
            MenuCommand::Share | MenuCommand::ShareWith | MenuCommand::SendTo => Icon::Share,
            MenuCommand::Delete => Icon::Delete,
            MenuCommand::OpenInNewTab => Icon::OpenInNewTab,
            MenuCommand::OpenInNewWindow => Icon::OpenInNewWindow,
            MenuCommand::OpenWith | MenuCommand::FolderApps => Icon::OpenWith,
            MenuCommand::OpenFileLocation => Icon::Folder,
            MenuCommand::PinToQuickAccess | MenuCommand::PinThisFolder => Icon::Pin,
            MenuCommand::Favorites => Icon::Star,
            MenuCommand::CompressTo => Icon::FolderZip,
            MenuCommand::PreviousVersions | MenuCommand::FolderVersions => Icon::History,
            MenuCommand::CreateShortcut => Icon::Link,
            MenuCommand::CopyAsPath => Icon::CopyAsPath,
            MenuCommand::RotateImage => Icon::RotateRight,
            MenuCommand::SyncClient => Icon::Cloud,
            MenuCommand::KeepOnDevice => Icon::CloudStatusPinned,
            MenuCommand::FreeUpSpace => Icon::CloudStatusOnline,
            MenuCommand::Terminal | MenuCommand::TerminalHere => Icon::WindowConsole,
            MenuCommand::Editors => Icon::Document,
            MenuCommand::ServiceActions => Icon::Flash,
            MenuCommand::ExtractHere => Icon::ExtractAll,
            MenuCommand::CompareFiles | MenuCommand::Duplicate => Icon::DocumentCopy,
            MenuCommand::ShowTarget => Icon::Open,
            MenuCommand::NewFolderWithSelection => Icon::FolderAdd,
            MenuCommand::CalculateFolderSize | MenuCommand::AnalyzeDiskUsage => Icon::HardDrive,
            MenuCommand::CacheForSearch => Icon::Search,
            MenuCommand::SignOut => Icon::ArrowEject,
            MenuCommand::Tags => Icon::Tag,
            MenuCommand::OpenAsAdministrator => Icon::ShieldLock,
        }
    }

    /// The items its row is listed for.
    pub(crate) const fn items(self) -> CommandItems {
        match self {
            MenuCommand::Favorites
            | MenuCommand::Share
            | MenuCommand::ShareWith
            | MenuCommand::ExtractHere
            | MenuCommand::CompareFiles
            | MenuCommand::RotateImage
            | MenuCommand::TerminalHere => CommandItems::Files,
            MenuCommand::Paste
            | MenuCommand::OpenInNewTab
            | MenuCommand::OpenInNewWindow
            | MenuCommand::PinToQuickAccess
            | MenuCommand::PinThisFolder
            | MenuCommand::Terminal
            | MenuCommand::CalculateFolderSize
            | MenuCommand::AnalyzeDiskUsage
            | MenuCommand::CacheForSearch
            | MenuCommand::FolderApps
            | MenuCommand::FolderVersions => CommandItems::Folders,
            _ => CommandItems::Both,
        }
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
    pub(in crate::window) fn of(item: &MenuItem) -> Option<Self> {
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

/// What a setting of Settings › Menus & shortcuts places in the
/// right-click menu, which its preview highlights (CMD-047).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuPart {
    /// The rows and buttons of these commands.
    Commands(Vec<MenuCommand>),
    /// The row `App extensions ›`.
    AppExtensions,
    /// The buttons of the strip, whatever they run.
    Strip,
    /// The menu's own rows that run one of these actions, for rows that
    /// are no command's.
    Actions(&'static [WindowAction]),
    /// All of these, for a group's heading.
    Any(Vec<MenuPart>),
}

impl MenuPart {
    /// The commands `is_part` picks.
    pub(crate) fn commands(is_part: impl Fn(MenuCommand) -> bool) -> Self {
        let commands = MenuCommand::ALL.into_iter().filter(|command| is_part(*command));
        Self::Commands(commands.collect())
    }

    /// The commands of `source`.
    pub(crate) fn of_source(source: Source) -> Self {
        Self::commands(|command| command.source() == source)
    }

    /// Whether `item`, a button of the strip where `in_strip`, is one of
    /// the part's, or the submenu one is in.
    pub(in crate::window) fn is_at(&self, item: &MenuItem, in_strip: bool) -> bool {
        let commands = match self {
            MenuPart::Commands(commands) => commands,
            MenuPart::AppExtensions => return item.command_key == Some(Source::Apps.key()),
            MenuPart::Strip => return in_strip,
            MenuPart::Actions(actions) => return actions.iter().any(|action| runs(item, *action)),
            MenuPart::Any(parts) => return parts.iter().any(|part| part.is_at(item, in_strip)),
        };
        // A service action is a row of its own in a section or mixed in.
        let command = MenuCommand::of(item)
            .or_else(|| runs(item, WindowAction::RunServiceAction).then_some(MenuCommand::ServiceActions));
        if command.is_some_and(|command| commands.contains(&command)) {
            return true;
        }
        // Of the commands, only the sync client's row has others in its
        // submenu: Send to › has rows of its own that run other
        // commands' actions.
        command.is_none_or(|command| command == MenuCommand::SyncClient)
            && item
                .submenu
                .iter()
                .any(|entry| matches!(entry, MenuEntry::Item(child) if self.is_at(child, false)))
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
    /// The sync client of the menu's items, by its name, such as
    /// "Nextcloud", which its submenu takes (CMD-048).
    pub(crate) cloud_title: String,
}

impl MenuLayout {
    /// The layout of a menu in `arrangement` with no choices of the
    /// user's: the app's defaults.
    #[cfg(test)]
    pub(crate) fn new(arrangement: Arrangement) -> Self {
        Self {
            arrangement,
            menu: MenuPreferences::default(),
            placements: BTreeMap::new(),
            sources: BTreeMap::new(),
            cloud_title: String::new(),
        }
    }

    /// The layout `preferences` give a menu in `arrangement`: Windows'
    /// switches, and the user's choices while "Use my right-click menu
    /// changes" is on (CMD-047).
    pub(crate) fn from_preferences(preferences: &Preferences, arrangement: Arrangement) -> Self {
        let menu = &preferences.menu;
        let (placements, sources) = if menu.use_custom_menu {
            let placements = menu
                .placements
                .iter()
                .filter_map(|(key, placement)| Some((MenuCommand::from_key(key)?, *placement)))
                .collect();
            let sources = menu
                .sources
                .iter()
                .filter_map(|(key, choice)| Some((Source::from_key(key)?, *choice)))
                .collect();
            (placements, sources)
        } else {
            (BTreeMap::new(), BTreeMap::new())
        };
        Self {
            arrangement,
            menu: menu.clone(),
            placements,
            sources,
            cloud_title: String::new(),
        }
    }

    /// The layout of a menu for items the sync client named `title`
    /// keeps: where the user put that client's commands together, while
    /// the changes are on (CMD-048).
    pub(crate) fn for_client(mut self, preferences: &Preferences, title: &str) -> Self {
        let chosen = preferences.menu.sources.get(&cloud_key(title)).copied();
        if let Some(choice) = chosen.filter(|_| preferences.menu.use_custom_menu) {
            self.sources.insert(Source::Cloud, choice);
        }
        title.clone_into(&mut self.cloud_title);
        self
    }

    /// Whether the user hid `command`.
    fn hides(&self, command: MenuCommand) -> bool {
        self.placements.get(&command) == Some(&Placement::Hidden)
    }

    /// Whether the menu item `item` stays: anything but a command the
    /// user hid.
    fn keeps(&self, item: &MenuItem) -> bool {
        MenuCommand::of(item).is_none_or(|command| !self.hides(command))
    }

    /// Where `source`'s commands go together.
    pub(crate) fn source_placement(&self, source: Source) -> SourcePlacement {
        self.sources
            .get(&source)
            .copied()
            .unwrap_or_else(|| source.default_placement(self.arrangement, &self.menu))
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
        if self.hides(command) {
            return Placement::Hidden;
        }
        // The classic menu is flat and keeps every row it has, as
        // [`arrange`] does.
        if self.arrangement == Arrangement::Classic {
            return Placement::Menu;
        }
        // The client's own commands come in its submenu, as the client
        // names it, unless the user chose.
        if command == MenuCommand::SyncClient {
            return chosen.unwrap_or(Placement::Submenu);
        }
        match command.group() {
            // A File action only the classic menu lists, such as Rotate
            // image, is behind Show more options in Compact actions until
            // the user places it.
            Group::FileActions if compact && !listed => chosen.unwrap_or(Placement::Hidden),
            Group::Primary | Group::Open | Group::FileActions => Placement::Menu,
            // Windows' per-app switches, in All commands too (the owner,
            // 2026-12-22).
            Group::Apps => {
                if self.menu.app_in_main_menu(command.key()) {
                    Placement::Menu
                } else if self.menu.app_extensions_submenu {
                    Placement::Submenu
                } else {
                    Placement::Hidden
                }
            }
            Group::Cloud | Group::Services | Group::Own => {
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

/// The key the place of the sync client named `title`'s commands is
/// stored under (`menuSources`, CMD-048), such as `cloudNextcloud`
/// ([`ox_core::settings::named_menu_key`]), so each client keeps its own
/// while it is not connected.
pub(crate) fn cloud_key(title: &str) -> String {
    ox_core::settings::named_menu_key(Source::Cloud.key(), title)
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

/// The Show more options rows, of the file list's menus, the navigation
/// pane's and a place's.
pub(crate) const MORE_OPTIONS_ROWS: MenuPart = MenuPart::Actions(&[
    WindowAction::ShowMoreOptions,
    WindowAction::SidebarMoreOptions,
    WindowAction::PlaceMoreOptions,
]);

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
            if MORE_OPTIONS_ROWS.is_at(&item, false) {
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
/// Windows 11 · Compact actions can add to `compact`: Send to, Create
/// shortcut, a picture's Rotate right and Rotate left, and the app's own
/// commands, which are behind Show more options until the user places
/// them in the menu. Copy as path is never added: its switch only takes it out where the compact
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
                MenuEntry::Item(item) => layout.keeps(item),
                MenuEntry::Divider => true,
            })
            .collect();
        return ContextMenu {
            entries: joined(split(entries).into_iter().map(into_entries).collect()),
            strip: menu.strip.into_iter().filter(|item| layout.keeps(item)).collect(),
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
        // All commands lists the app's own commands as a group of their
        // own: mixed in, they join Windows' commands before them.
        let only_mixed_in = !kept.is_empty()
            && kept.iter().all(|entry| {
                matches!(entry, MenuEntry::Item(item) if MenuCommand::of(item)
                    .is_some_and(|command| !matches!(command.source(), Source::Windows | Source::Apps)))
            });
        match groups.iter_mut().rev().find(|group| !group.is_empty()) {
            Some(before) if all && only_mixed_in => before.append(&mut kept),
            _ => groups.push(kept),
        }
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
    let mut strip: Vec<MenuItem> = menu.strip.into_iter().filter(|item| layout.keeps(item)).collect();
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
    add_sources(&mut groups, sources, layout);
    groups.push(properties.into_iter().map(MenuEntry::from).collect());
    ContextMenu {
        entries: end_menu(joined(groups), !all && layout.menu.show_more_options),
        strip,
    }
}

/// The rows of the sources beside Windows' commands, `sources`, added to
/// `groups` after them in [`Source::OTHERS`]' order: each source's rows
/// and its submenu, as `layout` places them.
fn add_sources(
    groups: &mut Vec<Vec<MenuEntry>>,
    mut sources: BTreeMap<Source, SourceRows>,
    layout: &MenuLayout,
) {
    let all = layout.arrangement == Arrangement::AllCommands;
    let mut submenus = Vec::new();
    for source in Source::OTHERS {
        let Some(SourceRows { mut rows, submenu }) = sources.remove(&source) else {
            continue;
        };
        // A sync client's commands put in a submenu join its own submenu,
        // wherever that is.
        let submenu = if source == Source::Cloud {
            let app_extensions = sources.get_mut(&Source::Apps).map(|apps| &mut apps.submenu);
            join_client_submenu(
                groups.iter_mut().chain([&mut rows]).chain(app_extensions),
                &layout.cloud_title,
                submenu,
            )
        } else {
            submenu
        };
        let in_a_submenu = layout.source_placement(source) == SourcePlacement::Submenu
            || (rows.is_empty() && !submenu.is_empty());
        if !submenu.is_empty() {
            rows.push(source.submenu(submenu, &layout.cloud_title).into());
        }
        // All commands lists the sources' submenus together, other apps'
        // commands in the menu with them, as its board does; a section
        // stays a group of its own.
        if all && (in_a_submenu || source == Source::Apps) {
            submenus.append(&mut rows);
        } else {
            groups.push(rows);
        }
    }
    groups.push(submenus);
}

/// `extras`, a sync client's commands put in a submenu, added to the
/// client's own submenu row among `groups`, after its own commands, as
/// the row its answer fills in keeps them ([`super::client_menu`]).
/// Returns `extras` when there is no such row, for a submenu of their
/// own.
fn join_client_submenu<'a>(
    groups: impl Iterator<Item = &'a mut Vec<MenuEntry>>,
    title: &str,
    extras: Vec<MenuEntry>,
) -> Vec<MenuEntry> {
    let row = groups
        .flat_map(|group| group.iter_mut())
        .find_map(|entry| match entry {
            MenuEntry::Item(item) if runs(item, WindowAction::SyncClientMenu) => Some(item),
            _ => None,
        });
    match row {
        Some(row) => {
            *row = super::client_menu::with_extras(row.clone(), title, extras);
            Vec::new()
        }
        None => extras,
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
    // The sync client's row: its submenu, or its commands as rows once it
    // answered (CMD-048). Mixed in, it stays where the menu put it, and
    // its submenu is in App extensions › in Compact actions, where Windows
    // 11 puts what other apps add.
    if runs(&item, WindowAction::SyncClientMenu) {
        let mixed = layout.source_placement(source) == SourcePlacement::Mixed;
        let in_app_extensions = mixed
            && placement == Placement::Submenu
            && layout.arrangement == Arrangement::Compact
            && layout.menu.app_extensions_submenu;
        let rows = if in_app_extensions {
            &mut sources.entry(Source::Apps).or_default().submenu
        } else if mixed {
            kept
        } else {
            &mut sources.entry(source).or_default().rows
        };
        if placement == Placement::Menu && !item.submenu.is_empty() {
            rows.extend(
                item.submenu
                    .into_iter()
                    .filter(|entry| matches!(entry, MenuEntry::Item(_))),
            );
        } else {
            rows.push(item.into());
        }
        return;
    }
    // The service actions come as their own submenu, and Configure
    // service actions… as a row of its own after it. In a submenu, they
    // go in Service actions ›; in the menu, they are its rows: mixed in
    // with Windows' commands, else a group of their own.
    if command == MenuCommand::ServiceActions {
        let mixed_in =
            placement == Placement::Menu && layout.source_placement(source) == SourcePlacement::Mixed;
        let rows = sources.entry(source).or_default();
        let into = match placement {
            Placement::Submenu => &mut rows.submenu,
            _ if mixed_in => kept,
            _ => &mut rows.rows,
        };
        let children: Vec<MenuEntry> = if item.submenu.is_empty() {
            let configure = std::iter::once(MenuEntry::Divider).filter(|_| !into.is_empty());
            configure.chain([item.into()]).collect()
        } else {
            item.submenu
        };
        into.extend(
            children
                .into_iter()
                .filter(|entry| !mixed_in || matches!(entry, MenuEntry::Item(_))),
        );
        return;
    }
    match (placement, source) {
        // All commands lists other apps' commands in the menu with the
        // other sources', before App extensions ›, as its board does; Open
        // in Terminal stays with Open.
        (Placement::Menu, Source::Apps)
            if layout.arrangement == Arrangement::AllCommands && command != MenuCommand::Terminal =>
        {
            sources.entry(source).or_default().rows.push(item.into());
        }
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

    /// A sync client's commands go together in its submenu in All
    /// commands, and mixed in with Windows' in Compact actions, in a section
    /// of their own there while Windows' cloud switch is on. Each client's
    /// choice is stored under a key of its name.
    ///
    /// parity: CMD-048
    #[test]
    fn a_sync_clients_commands_have_their_places() {
        let mut menu = ox_core::settings::MenuPreferences::default();
        let default = |arrangement, menu: &_| Source::Cloud.default_placement(arrangement, menu);
        assert_eq!(default(Arrangement::AllCommands, &menu), SourcePlacement::Submenu);
        assert_eq!(default(Arrangement::Compact, &menu), SourcePlacement::Mixed);
        menu.cloud_section = true;
        assert_eq!(default(Arrangement::Compact, &menu), SourcePlacement::Section);
        assert_eq!(cloud_key("ExampleCloud"), "cloudExampleCloud");
        // Every name its own key, none the source's own.
        let keys = [
            "ExampleCloud",
            "Example Cloud",
            "Example Cloud!",
            "\u{4e91}",
            "\u{76d8}",
            "",
            &"x".repeat(100),
            &"x".repeat(101),
        ]
        .map(cloud_key);
        for (at, key) in keys.iter().enumerate() {
            assert!(ox_core::settings::is_menu_key(key), "{key}");
            assert_ne!(key, Source::Cloud.key());
            assert!(!keys[at + 1..].contains(key), "{key} twice");
        }
        assert_eq!(MenuCommand::SyncClient.group(), Group::Cloud);
        assert_eq!(MenuCommand::KeepOnDevice.source(), Source::Cloud);
    }

    /// A setting's part of a menu is its commands' rows and the source's
    /// submenu they are in, not a submenu of Windows' that runs another
    /// command's action, and App extensions › by itself.
    ///
    /// parity: CMD-047
    #[test]
    fn a_settings_part_is_its_rows_and_the_submenu_they_are_in() {
        let row = |action| MenuItem::new("A row", Icon::Info, action);
        let part = |command| MenuPart::Commands(vec![command]);
        let own = Source::OpenXplorer.submenu(vec![row(WindowAction::Duplicate).into()], "");
        assert!(part(MenuCommand::Duplicate).is_at(&own, false));
        assert!(!part(MenuCommand::BulkRename).is_at(&own, false));
        assert!(!MenuPart::AppExtensions.is_at(&own, false));
        // The client's own submenu, itself in App extensions ›.
        let client = MenuItem::submenu(
            "ExampleCloud",
            Icon::Cloud,
            WindowAction::SyncClientMenu,
            vec![row(WindowAction::FreeUpSpace).into()],
        );
        assert!(part(MenuCommand::FreeUpSpace).is_at(&client, false));
        let apps = Source::Apps.submenu(vec![client.into()], "");
        assert!(part(MenuCommand::FreeUpSpace).is_at(&apps, false));
        assert!(MenuPart::AppExtensions.is_at(&apps, false));
        assert!(!part(MenuCommand::Terminal).is_at(&apps, false));
        let send_to = MenuItem::submenu(
            "Send to",
            Icon::Share,
            WindowAction::SendTo,
            vec![row(WindowAction::CompressTo).into()],
        );
        assert!(part(MenuCommand::SendTo).is_at(&send_to, false));
        assert!(!part(MenuCommand::CompressTo).is_at(&send_to, false));
        // A service action in a section or mixed in.
        let action = row(WindowAction::RunServiceAction);
        assert!(part(MenuCommand::ServiceActions).is_at(&action, false));
        assert!(!part(MenuCommand::Duplicate).is_at(&action, false));
        // A row that is no command's, and a button of the strip.
        let properties = row(WindowAction::Properties);
        let actions = MenuPart::Actions(&[WindowAction::Properties]);
        assert!(actions.is_at(&properties, false));
        assert!(!actions.is_at(&row(WindowAction::Cut), true));
        assert!(!MORE_OPTIONS_ROWS.is_at(&properties, false));
        assert!(MenuPart::Strip.is_at(&row(WindowAction::Cut), true));
        assert!(!MenuPart::Strip.is_at(&row(WindowAction::Cut), false));
        let either = MenuPart::Any(vec![MenuPart::Strip, actions]);
        assert!(either.is_at(&properties, false));
        assert!(!either.is_at(&row(WindowAction::Cut), false));
    }
}
