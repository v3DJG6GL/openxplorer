// SPDX-License-Identifier: AGPL-3.0-only
//! The sidebar's context menus.
//!
//! A pin's (SIDE-014) ports `sidebarMenu` in `v2.0.0:desktop/ui/app.js`: Open,
//! Open in new tab, Dolphin's Open in new window (SIDE-015), Open in
//! Terminal, Open folder with…, the cache entry, Sign out of server… for
//! SMB, Edit… for a pin of the user's own (SIDE-011), Unpin from Quick
//! access, Previous versions and Properties; every item acts on the pin's
//! location, not on the folder shown. Without the app's own commands
//! (CMD-041) it has no Open folder with…, cache entry, Sign out or
//! Edit…. Drives and network locations have their
//! [`PlaceMenu`](crate::window::place_menus::PlaceMenu), saved searches
//! theirs. Home's and Gallery's offer Open in new tab and Open in
//! new window. This PC's and Network's ([`head_menu`]) list Windows
//! 11's items in its order, where the app has them: Expand or Collapse,
//! Open in new tab, Open in new window, Add a network location (This PC
//! only), Map network drive…, Disconnect network drive and, for This PC,
//! Properties. Every row's menu ends with Hide section, and a hidden
//! row's offers Show (SIDE-010). The empty space offers Add entry…
//! (SIDE-031), Show all entries and the icon sizes (SIDE-012). While the
//! pane is hidden, the Places button lists the places (SIDE-024).

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::location::{is_smb_location, is_smb_share_root, is_virtual_location, same_location};
use ox_core::settings::FolderTreeOptions;

use crate::i18n::message_id;
use crate::icons::{Art, Icon};
use crate::locations::Page;
use crate::window::cache_folder::cache_item;
use crate::window::command_bar::{disconnect_network_drive, NetworkDrive};
use crate::window::menu_popover::{ItemCheck, MenuEntry, MenuItem, MenuStyle};
use crate::window::place_menus::{facts_in, finish_menu, PlaceFacts, PlaceMenu};
use crate::window::saved_search::saved_search_menu;
use crate::window::window_action::WindowAction;
use crate::window::BrowserWindow;

use super::entries::{drive_menu, local_disk_menu, RowLevel, RowTarget, Section, SidebarEntry};
use super::{HiddenRow, Sidebar};

/// Where a pin's classic menu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum PinMenuAt {
    /// A pin's row in the navigation pane, whose menu starts with Expand.
    NavigationPane,
    /// A Quick access tile on Home, whose menu starts with Open, in bold.
    Home,
}

/// The classic menu of the pin that opens `uri` ("Show more options"),
/// in the order of Windows 11's classic menu of a pinned folder (owner's
/// check, 2026-12-20): in the navigation pane Expand, greyed out as a pin
/// has nothing to expand, on Home Open, the default, in bold; Open in new tab, Open in new window, Open in Terminal, Unpin from Quick
/// access, Restore previous versions, Copy as path, Copy (not on a share's
/// root), Paste (only while there is something to paste, `facts.can_paste`),
/// New and Properties, with no Cut, Rename or Delete: those act on the
/// folder, in the file list. Windows' Give access to, Include in library,
/// Pin to Start and Send to are not here.
///
/// `facts.own_commands` says whether the app's own commands are listed:
/// Open in the navigation pane, Open folder with…, "Cache this folder for search" (as
/// `facts.caching` says, `None` where the folder cannot be cached), Sign
/// out of server… and, on a pin of the user's own (`editable`, SIDE-011;
/// a standard folder is not), Edit…. `templates` are the Templates
/// folder's entries for New.
pub(in crate::window) fn pin_menu(
    uri: &str,
    at: PinMenuAt,
    facts: PlaceFacts,
    editable: bool,
    templates: Vec<MenuEntry>,
) -> Vec<MenuEntry> {
    let own = facts.own_commands;
    let target = |label, glyph, action| location_item(uri, label, glyph, action);
    let mut entries = pin_menu_start(uri, at, own);
    entries.extend([
        target(
            message_id("Open in new tab"),
            Icon::OpenInNewTab,
            WindowAction::OpenTab,
        )
        .into(),
        target(
            message_id("Open in new window"),
            Icon::OpenInNewWindow,
            WindowAction::OpenWindow,
        )
        .into(),
        target(
            message_id("Open in Terminal"),
            Icon::WindowConsole,
            WindowAction::OpenInTerminalOf,
        )
        .into(),
    ]);
    if own {
        entries.push(
            target(
                message_id("Open folder with…"),
                Icon::Apps,
                WindowAction::OpenWithOf,
            )
            .into(),
        );
    }
    if let Some(caching) = facts.caching.filter(|_| own) {
        entries.push(cache_item(uri, caching).into());
    }
    if own && is_smb_location(uri) {
        entries.push(
            target(
                message_id("Sign out of server…"),
                Icon::ArrowEject,
                WindowAction::SignOut,
            )
            .into(),
        );
    }
    entries.push(MenuEntry::Divider);
    if editable && own {
        entries.push(edit_pin_item(uri).into());
    }
    entries.extend([
        target(
            message_id("Unpin from Quick access"),
            Icon::Unpin,
            WindowAction::Unpin,
        )
        .into(),
        target(
            message_id("Restore previous versions"),
            Icon::History,
            WindowAction::PreviousVersionsOf,
        )
        .into(),
        target(
            message_id("Copy as path"),
            Icon::CopyAsPath,
            WindowAction::CopyPathOf,
        )
        .into(),
        MenuEntry::Divider,
    ]);
    entries.extend(
        copy_paste_items(uri, facts.can_paste)
            .into_iter()
            .map(MenuEntry::from),
    );
    entries.extend([
        new_in_item(uri, templates).into(),
        MenuEntry::Divider,
        target(message_id("Properties"), Icon::Wrench, WindowAction::PropertiesOf).into(),
    ]);
    entries
}

/// The rows a pin's classic menu starts with: in the navigation pane
/// Expand, greyed out as a pin's row has no expander, then Open with the
/// app's own commands (`own`); on Home Open, Windows' default command
/// there, in bold.
fn pin_menu_start(uri: &str, at: PinMenuAt, own: bool) -> Vec<MenuEntry> {
    let target = |label, glyph, action| location_item(uri, label, glyph, action);
    let open = || target(message_id("Open"), Icon::Folder, WindowAction::GoTo);
    match at {
        PinMenuAt::NavigationPane => {
            let expand =
                target(message_id("Expand"), Icon::ChevronRight16, WindowAction::GoTo).disabled_when(true);
            std::iter::once(expand)
                .chain(own.then(open))
                .map(MenuEntry::from)
                .collect()
        }
        PinMenuAt::Home => vec![open().emphasised().into()],
    }
}

/// The item that runs `action` on the location `uri`, labelled with the
/// message id `label`, translated here.
pub(in crate::window) fn location_item(
    uri: &str,
    label: &str,
    glyph: Icon,
    action: WindowAction,
) -> MenuItem {
    MenuItem::with_text_target(&ox_core::i18n::gettext(label), glyph, action, uri)
}

/// Copy, acting on the folder at `uri` (not on a share's root), and
/// Paste into it, only while `can_paste`: a pin's and a folder row's, as
/// Windows 11's pinned folders have them.
fn copy_paste_items(uri: &str, can_paste: bool) -> Vec<MenuItem> {
    let copy = (!is_smb_share_root(uri))
        .then(|| location_item(uri, message_id("Copy"), Icon::Copy, WindowAction::CopyFolder));
    let paste = can_paste.then(|| {
        location_item(
            uri,
            message_id("Paste"),
            Icon::ClipboardPaste,
            WindowAction::PasteIntoFolder,
        )
    });
    copy.into_iter().chain(paste).collect()
}

/// New, the command bar's New menu with the Templates folder's
/// `templates`, run in the folder at `uri`.
pub(in crate::window) fn new_in_item(uri: &str, templates: Vec<MenuEntry>) -> MenuItem {
    MenuItem::submenu(
        ox_core::i18n::gettext_static("New"),
        Icon::Add,
        WindowAction::NewIn,
        crate::window::place_commands::new_menu_in(uri, crate::window::command_bar::new_menu(templates)),
    )
}

/// The Templates folder's entries for New as `window` last read them,
/// reading the folder again for the next menu.
pub(in crate::window) fn window_templates(window: Option<&BrowserWindow>) -> Vec<MenuEntry> {
    window
        .map(|window| {
            window.refresh_template_menu();
            window.template_menu_entries()
        })
        .unwrap_or_default()
}

/// The app's own "Edit…" of the pin of `uri` (SIDE-011): its label and
/// location. Only a pin of the user's own has it, and only while the menus
/// list the app's own commands (CMD-041), so Pure Windows mode hides it.
pub(in crate::window) fn edit_pin_item(uri: &str) -> MenuItem {
    MenuItem::with_text_target(
        &ox_core::i18n::gettext("Edit…"),
        Icon::Rename,
        WindowAction::EditPin,
        uri,
    )
}

/// Compress to, for the folder at `uri`: ZIP File, 7z File, TAR File and
/// Additional options, as Windows 11 offers them on a pinned folder; with
/// `opens_dialog` (Settings' "Compress to opens the Create archive
/// dialog"), one item that opens the dialog, which offers every format.
pub(in crate::window) fn compress_to_item(uri: &str, opens_dialog: bool) -> MenuItem {
    if opens_dialog {
        return MenuItem::with_text_target(
            ox_core::i18n::gettext_static("Compress to…"),
            Icon::FolderZip,
            WindowAction::CompressToOf,
            uri,
        );
    }
    // Its rows are text alone, as Windows 11 draws them.
    let target = |label: &str, glyph: Icon, action: WindowAction| -> MenuItem {
        MenuItem::with_text_target(&ox_core::i18n::gettext(label), glyph, action, uri).without_glyph()
    };
    MenuItem::submenu(
        ox_core::i18n::gettext_static("Compress to…"),
        Icon::FolderZip,
        WindowAction::CompressToOf,
        vec![
            target("ZIP File", Icon::FolderZip, WindowAction::CompressToZipOf).into(),
            target("7z File", Icon::FolderZip, WindowAction::CompressToSevenZipOf).into(),
            target("TAR File", Icon::FolderZip, WindowAction::CompressToTarOf).into(),
            target("Additional options", Icon::FolderZip, WindowAction::CompressToOf).into(),
        ],
    )
}

/// What This PC's and Network's menus show besides their fixed items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct HeadMenuState {
    /// Whether the section is collapsed: Expand, else Collapse.
    pub collapsed: bool,
    /// The connected network shares, for Disconnect network drive.
    pub network_drives: Vec<NetworkDrive>,
    /// Whether the desktop has a system information app for This PC's
    /// Properties to open, as "…" > Properties does.
    pub system_information: bool,
}

/// "Open in new tab" and "Open in new window" for `uri`.
fn open_elsewhere_items(uri: &str) -> Vec<MenuEntry> {
    vec![
        MenuItem::with_text_target(
            &ox_core::i18n::gettext("Open in new tab"),
            Icon::OpenInNewTab,
            WindowAction::OpenTab,
            uri,
        )
        .into(),
        MenuItem::with_text_target(
            &ox_core::i18n::gettext("Open in new window"),
            Icon::OpenInNewWindow,
            WindowAction::OpenWindow,
            uri,
        )
        .into(),
    ]
}

/// "Open in new tab" and "Open in new window" for `uri`.
/// The menu of This PC's or Network's row, which opens `uri`, laid out as
/// Windows 11's navigation pane lays it out. Windows' Pin to Quick access
/// and Pin to Start are left out: the app cannot pin a page and has no
/// Start menu. Rename and Delete, greyed out, go in the compact menu's
/// icon strip and "Show more options" ends it ([`Sidebar::menu_at`]).
/// Network has no Add a network location, as in Windows, and no
/// Properties, whose Windows twin is the Network and Sharing Center.
pub(super) fn head_menu(section: Section, uri: &str, state: &HeadMenuState) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    if let Some((key, _)) = section.hiding() {
        let (label, glyph) = if state.collapsed {
            (ox_core::i18n::gettext("Expand"), Icon::ChevronRight16)
        } else {
            (ox_core::i18n::gettext("Collapse"), Icon::ChevronDown16)
        };
        entries
            .push(MenuItem::with_text_target(&label, glyph, WindowAction::ToggleSidebarSection, key).into());
    }
    entries.extend(open_elsewhere_items(uri));
    if section == Section::ThisPc {
        entries.push(
            MenuItem::new(
                &ox_core::i18n::gettext("Add a network location"),
                Icon::AddNetworkLocation24,
                WindowAction::AddNetworkLocation,
            )
            .into(),
        );
    }
    entries.extend([
        MenuItem::new(
            &ox_core::i18n::gettext("Map network drive…"),
            Icon::MapNetworkDrive24,
            WindowAction::MapNetworkLocation,
        )
        .into(),
        disconnect_network_drive(&state.network_drives).into(),
    ]);
    // As "…" > Properties in This PC: left out, not greyed, without a
    // system information app (the user's decision, 2026-11-04).
    if section == Section::ThisPc && state.system_information {
        entries.push(
            MenuItem::new(
                &ox_core::i18n::gettext("Properties"),
                Icon::Wrench,
                WindowAction::SystemProperties,
            )
            .into(),
        );
    }
    entries
}

impl Sidebar {
    /// The menu of the row at `y` in the list, in the classic style: a
    /// pin's, a drive's or a network location's, This PC's or Network's;
    /// on empty space, "Add entry…" (SIDE-031); `None` for a row without
    /// one. For tests.
    #[cfg(test)]
    pub(in crate::window) fn menu_entries_at(&self, y: f64) -> Option<Vec<MenuEntry>> {
        self.menu_at(y, MenuStyle::Classic).map(|(entries, _)| entries)
    }

    /// The menu of the row at `y` in `style`, as the file list's
    /// right-click menu is built: in the compact style the edit commands
    /// Windows 11 shows for the row go in the icon strip on top and
    /// "Show more options" ends the menu; in the classic style they are
    /// rows, drawn as the classic file menu draws its rows.
    pub(in crate::window) fn menu_at(
        &self,
        y: f64,
        style: MenuStyle,
    ) -> Option<(Vec<MenuEntry>, Vec<MenuItem>)> {
        let preferences = self
            .root()
            .and_downcast::<BrowserWindow>()
            .map(|window| window.context().settings_data().preferences);
        // Settings > Appearance > "Show more items in the navigation pane
        // menus"; off, the menus have Windows' items only.
        let more = preferences
            .as_ref()
            .is_none_or(|preferences| preferences.more_navigation_pane_menu_items);
        #[expect(clippy::cast_possible_truncation, reason = "pointer positions are small")]
        let Some(row) = self.list().row_at_y(y as i32) else {
            let hidden_sections = preferences
                .map(|preferences| preferences.hidden_sidebar_sections)
                .unwrap_or_default();
            let shown = |section: Section| {
                section
                    .hiding()
                    .is_none_or(|(key, _)| !hidden_sections.iter().any(|hidden| hidden == key))
            };
            let sections = ShownSections {
                this_pc: shown(Section::ThisPc),
                network: shown(Section::Network),
            };
            let mut menu = empty_space_menu(
                self.imp().anything_hidden.get(),
                self.folder_tree().options(),
                sections,
            );
            if !more {
                menu.truncate(WINDOWS_EMPTY_SPACE_ITEMS);
            }
            return Some((menu, Vec::new()));
        };
        let index = usize::try_from(row.index()).ok()?;
        let entries = self.imp().entries.borrow();
        let entry = entries.get(index)?;
        let hidden = self
            .imp()
            .hidden_rows
            .borrow()
            .get(index)
            .copied()
            .unwrap_or_default();
        let (mut menu, strip) = match hidden {
            HiddenRow::Place => return Some((show_place_menu(entry), Vec::new())),
            HiddenRow::Section => (Vec::new(), Vec::new()),
            HiddenRow::Shown => {
                let pinned = self.pinned_drive(entry);
                match entry.menu.as_ref().or(pinned.as_ref()) {
                    // A drive's menu is the same wherever it opens (This
                    // PC's tiles and its Quick access pin too), in Windows
                    // 11's order.
                    Some(place @ PlaceMenu::Drive { .. }) => place.styled(facts_in(place, self), style),
                    // A pinned folder's compact menu is Windows 11's own.
                    _ if entry.pinned && style == MenuStyle::Compact => match &entry.target {
                        RowTarget::Location(uri) => (self.compact_pin_menu(uri), self.edit_strip(entry)),
                        _ => (self.row_menu(entry).unwrap_or_default(), self.edit_strip(entry)),
                    },
                    _ => (self.row_menu(entry).unwrap_or_default(), self.edit_strip(entry)),
                }
            }
        };
        let strip = match style {
            MenuStyle::Compact => strip,
            // A pin's classic menu has its Copy and Paste in Windows'
            // place among its rows ([`pin_menu`]).
            MenuStyle::Classic if entry.pinned => Vec::new(),
            MenuStyle::Classic => {
                if !strip.is_empty() && !menu.is_empty() {
                    menu.push(MenuEntry::Divider);
                }
                menu.extend(strip.into_iter().map(MenuEntry::from));
                Vec::new()
            }
        };
        let hide = hide_place_item(entry).filter(|_| more);
        if let (Some(hide), HiddenRow::Shown) = (hide, hidden) {
            if !menu.is_empty() {
                menu.push(MenuEntry::Divider);
            }
            menu.push(hide);
        }
        // A pinned folder's compact menu is Windows 11's own; hiding the
        // section stays behind "Show more options".
        let pinned_compact = entry.pinned && style == MenuStyle::Compact && hidden == HiddenRow::Shown;
        // Without the app's own items, only This PC and Network keep
        // theirs, which Windows' "Show This PC" and "Show Network" undo.
        let windows_hides = matches!(entry.section, Section::ThisPc | Section::Network);
        let hiding = entry
            .section
            .hiding()
            .filter(|_| !pinned_compact && (more || windows_hides || hidden == HiddenRow::Section));
        if let Some((key, name)) = hiding {
            if !menu.is_empty() {
                menu.push(MenuEntry::Divider);
            }
            menu.push(section_item(key, name, hidden == HiddenRow::Section));
        }
        if menu.is_empty() && strip.is_empty() {
            return None;
        }
        let menu = match style {
            MenuStyle::Compact if hidden != HiddenRow::Shown => menu,
            _ => finish_menu(menu, style, WindowAction::SidebarMoreOptions),
        };
        Some((menu, strip))
    }

    /// The icon strip of the row `entry` in the compact style, as Windows
    /// 11's navigation pane shows one: This PC, Network, Home, Recent
    /// files, Recent locations and the Recycle Bin have Rename and Delete,
    /// greyed out as Windows greys This PC's, since none can be renamed
    /// or deleted; a folder, a pin among them, or a network location has
    /// Copy, acting on the row's location (not on a share's root), and
    /// Paste only while there is something to paste, as Windows 11's
    /// pinned folders have (owner's check of a local and an SMB pin,
    /// 2026-12-20). No row has Cut, Rename or Delete: a pin reads as the
    /// pin, and its folder is cut, renamed or deleted in the file list.
    fn edit_strip(&self, entry: &SidebarEntry) -> Vec<MenuItem> {
        let RowTarget::Location(uri) = &entry.target else {
            return Vec::new();
        };
        let fixed_place = entry.level == RowLevel::Group
            || matches!(entry.section, Section::Home | Section::RecentAndBin)
            || is_virtual_location(uri);
        if fixed_place {
            return vec![
                location_item(uri, "Rename", Icon::Rename, WindowAction::RenameFolder).disabled_when(true),
                location_item(uri, "Delete", Icon::Delete, WindowAction::TrashFolder).disabled_when(true),
            ];
        }
        let window = self.root().and_downcast::<BrowserWindow>();
        copy_paste_items(uri, window.is_some_and(|window| window.can_paste_into(uri)))
    }

    /// A pinned folder's compact menu, in Windows 11's order: Open in new
    /// tab, Open in new window, Unpin from Quick access, Compress to (ZIP
    /// File, 7z File, TAR File, Additional options), Copy as path, New (the command bar's New
    /// menu, run in the folder), Properties, then Open in Terminal. Pin to
    /// Start is Windows' own. A pin of the user's own has the app's own
    /// Edit… after Unpin from Quick access, while the menus list the app's
    /// own commands (CMD-041). "Show more options" follows
    /// ([`finish_menu`]).
    fn compact_pin_menu(&self, uri: &str) -> Vec<MenuEntry> {
        let window = self.root().and_downcast::<BrowserWindow>();
        let edit = window
            .as_ref()
            .filter(|window| window.own_menu_commands() && is_own_pin(window, uri))
            .map(|_| edit_pin_item(uri));
        let target = |label, glyph, action| location_item(uri, label, glyph, action);
        let opens_dialog = window
            .as_ref()
            .is_some_and(BrowserWindow::compress_to_opens_dialog);
        let compress = compress_to_item(uri, opens_dialog);
        let new = new_in_item(uri, window_templates(window.as_ref()));
        vec![
            target("Open in new tab", Icon::OpenInNewTab, WindowAction::OpenTab).into(),
            target(
                "Open in new window",
                Icon::OpenInNewWindow,
                WindowAction::OpenWindow,
            )
            .into(),
            target("Unpin from Quick access", Icon::Unpin, WindowAction::Unpin).into(),
        ]
        .into_iter()
        .chain(edit.map(MenuEntry::from))
        .chain([
            compress.into(),
            target("Copy as path", Icon::CopyAsPath, WindowAction::CopyPathOf).into(),
            new.into(),
            target("Properties", Icon::Wrench, WindowAction::PropertiesOf)
                .with_shortcut("Alt+Enter")
                .into(),
            MenuEntry::Divider,
            target(
                "Open in Terminal",
                Icon::WindowConsole,
                WindowAction::OpenInTerminalOf,
            )
            .into(),
        ])
        .collect()
    }

    /// The menu of `entry` itself: a saved search's, a pin's, or a drive's
    /// or a network location's; `None` for a row without one.
    fn row_menu(&self, entry: &SidebarEntry) -> Option<Vec<MenuEntry>> {
        let window = self.root().and_downcast::<BrowserWindow>();
        if let RowTarget::SavedSearch(search) = &entry.target {
            return Some(saved_search_menu(search));
        }
        if entry.pinned {
            let RowTarget::Location(uri) = &entry.target else {
                return None;
            };
            let facts = PlaceFacts {
                caching: window.as_ref().and_then(|window| window.caching_of(uri)),
                pinned: true,
                own_commands: window.as_ref().is_none_or(BrowserWindow::own_menu_commands),
                disk_usage: false,
                can_unmount: false,
                can_paste: window.as_ref().is_some_and(|window| window.can_paste_into(uri)),
                compress_dialog: window
                    .as_ref()
                    .is_some_and(BrowserWindow::compress_to_opens_dialog),
            };
            let editable = window.as_ref().is_some_and(|window| is_own_pin(window, uri));
            return Some(pin_menu(
                uri,
                PinMenuAt::NavigationPane,
                facts,
                editable,
                window_templates(window.as_ref()),
            ));
        }
        if entry.level == RowLevel::Group {
            if let RowTarget::Location(uri) = &entry.target {
                return Some(head_menu(
                    entry.section,
                    uri,
                    &self.head_menu_state(entry.section),
                ));
            }
        }
        // Home and Gallery open in a new tab or window, as every node of
        // Windows 11's navigation pane does.
        if entry.section == Section::Home && entry.menu.is_none() {
            if let RowTarget::Location(uri) = &entry.target {
                let mut entries = open_elsewhere_items(uri);
                // Home also pins the folder shown, as Windows 11's "Pin
                // current folder to Quick access" (checked on build
                // 26200); grayed on a page, which cannot be pinned.
                // Gallery's own Pin to Quick access is left out: the app
                // cannot pin a page.
                if entry.section == Section::Home && uri != ox_core::location::GALLERY_URI {
                    entries.push(
                        MenuItem::new(
                            &ox_core::i18n::gettext("Pin current folder to Quick access"),
                            Icon::Pin,
                            WindowAction::PinFolder,
                        )
                        .into(),
                    );
                }
                return Some(entries);
            }
        }
        let place = entry.menu.as_ref()?;
        let place_menu = place.styled(facts_in(place, self), MenuStyle::Classic).0;
        // A drive the system keeps mounted may have nothing to offer.
        (!place_menu.is_empty()).then_some(place_menu)
    }

    /// The drive menu of the drive that the Quick access pin `entry`
    /// opens, from the window's drives, shown in the pane or not: a pinned
    /// drive keeps a drive's menu, not a folder's, whose Cut, Rename and
    /// Delete would act on the whole drive.
    fn pinned_drive(&self, entry: &SidebarEntry) -> Option<PlaceMenu> {
        let RowTarget::Location(uri) = &entry.target else {
            return None;
        };
        if !entry.pinned {
            return None;
        }
        let window = self.root().and_downcast::<BrowserWindow>()?;
        let drives = window.places().drives;
        std::iter::once(local_disk_menu())
            .chain(drives.iter().map(drive_menu))
            .find(|place| matches!(place, PlaceMenu::Drive { uri: drive, .. } if same_location(drive, uri)))
    }

    /// What This PC's or Network's menu shows for `section` now.
    fn head_menu_state(&self, section: Section) -> HeadMenuState {
        let window = self.root().and_downcast::<BrowserWindow>();
        HeadMenuState {
            collapsed: self.is_collapsed(section),
            network_drives: window
                .as_ref()
                .map(BrowserWindow::network_drives)
                .unwrap_or_default(),
            // Only This PC asks GIO, which lists every application.
            system_information: section == Section::ThisPc
                && crate::integration::system_information().is_some(),
        }
    }

    /// The places as menu items, a divider between sections, for the
    /// Places button shown while the pane is hidden (SIDE-024).
    pub(in crate::window) fn places_menu(&self) -> Vec<MenuEntry> {
        let entries = self.imp().entries.borrow();
        let mut menu = Vec::new();
        let mut section = None;
        for entry in entries.iter() {
            let RowTarget::Location(uri) = &entry.target else {
                continue;
            };
            if section.is_some_and(|section| section != entry.section) {
                menu.push(MenuEntry::Divider);
            }
            section = Some(entry.section);
            let glyph = match entry.icon {
                Art::Glyph(icon) | Art::TintedGlyph(icon, _) => icon,
                Art::RemovableDrive(_) | Art::SystemDrive => Icon::HardDrive,
                Art::Folder
                | Art::StandardFolder(_)
                | Art::ZipFolder
                | Art::ZipDocument
                | Art::File(_)
                | Art::Network(_) => Icon::Folder,
            };
            menu.push(MenuItem::with_text_target(&entry.label, glyph, WindowAction::GoTo, uri).into());
        }
        menu
    }
}

/// Whether `uri` is a Quick access pin of the user's own, not a standard
/// folder (SIDE-011).
fn is_own_pin(window: &BrowserWindow, uri: &str) -> bool {
    window
        .places()
        .quick_access
        .iter()
        .any(|place| place.known_folder.is_none() && same_location(&place.uri, uri))
}

/// Whether This PC and Network are shown, for the empty space's menu.
#[derive(Debug, Clone, Copy)]
struct ShownSections {
    this_pc: bool,
    network: bool,
}

/// "Show This PC" or "Show Network": checked while the section is
/// `shown`, which it then hides, else shows (SIDE-010).
fn show_section_item(label: &str, glyph: Icon, section: Section, shown: bool) -> MenuEntry {
    let key = section.hiding().map_or("", |(key, _)| key);
    let action = if shown {
        WindowAction::HideSection
    } else {
        WindowAction::ShowSection
    };
    let item = MenuItem::with_text_target(label, glyph, action, key);
    MenuEntry::Item(MenuItem {
        check: ItemCheck::Fixed(shown),
        ..item
    })
}

/// How many items of [`empty_space_menu`] are Windows 11's: those up to
/// "Expand to current folder".
const WINDOWS_EMPTY_SPACE_ITEMS: usize = 4;

/// The menu of the sidebar's empty space, which starts as Windows 11's
/// does: "Show This PC" and "Show Network", checked while `sections`
/// shows them, "Show all folders", which shows the folder tree, and
/// "Expand to current folder", checked as the tree's `options` say
/// (SIDE-028); Windows' "Show libraries" is left out, as there are no
/// libraries. Then this app's own: "Add entry…" (SIDE-031), "Show all
/// entries" while `anything_hidden` (SIDE-010) and the icon sizes
/// (SIDE-012), which [`Sidebar::menu_at`] leaves out while Settings asks
/// for Windows' items only.
fn empty_space_menu(
    anything_hidden: bool,
    options: FolderTreeOptions,
    sections: ShownSections,
) -> Vec<MenuEntry> {
    let size = |label: &str, pixels: &str| {
        MenuItem::choice(label, Icon::Grid, WindowAction::SidebarIconSize, pixels).into()
    };
    let show_all = MenuItem::toggle(
        &ox_core::i18n::gettext("Show all entries"),
        Icon::Eye,
        WindowAction::SidebarShowAll,
    );
    vec![
        show_section_item(
            &ox_core::i18n::gettext("Show This PC"),
            Page::ThisPc.icon(),
            Section::ThisPc,
            sections.this_pc,
        ),
        show_section_item(
            &ox_core::i18n::gettext("Show Network"),
            Page::Network.icon(),
            Section::Network,
            sections.network,
        ),
        MenuItem::toggle(
            &ox_core::i18n::gettext("Show all folders"),
            Icon::Folder,
            WindowAction::FolderTree,
        )
        .into(),
        crate::window::folder_tree::expand_to_current_item(options),
        MenuEntry::Divider,
        MenuItem::new(
            &ox_core::i18n::gettext("Add entry…"),
            Icon::Add,
            WindowAction::AddPlace,
        )
        .into(),
        show_all.disabled_when(!anything_hidden).into(),
        MenuEntry::Divider,
        size(ox_core::i18n::gettext_static("Automatic icon size"), "0"),
        size(ox_core::i18n::gettext_static("Small icons"), "16"),
        size(ox_core::i18n::gettext_static("Medium icons"), "22"),
        size(ox_core::i18n::gettext_static("Large icons"), "32"),
        size(ox_core::i18n::gettext_static("Huge icons"), "48"),
    ]
}

/// The menu of a hidden standard folder listed by "Show all entries".
fn show_place_menu(entry: &SidebarEntry) -> Vec<MenuEntry> {
    let RowTarget::Location(uri) = &entry.target else {
        return Vec::new();
    };
    vec![MenuItem::with_text_target(
        &ox_core::i18n::gettext("Show"),
        Icon::Eye,
        WindowAction::ShowPlace,
        uri,
    )
    .into()]
}

/// "Hide" for a place other than a pin or a standard folder, which are
/// unpinned instead, and other than the heads of This PC and Network.
fn hide_place_item(entry: &SidebarEntry) -> Option<MenuEntry> {
    let RowTarget::Location(uri) = &entry.target else {
        return None;
    };
    if entry.pinned || entry.level == RowLevel::Group {
        return None;
    }
    Some(
        MenuItem::with_text_target(
            &ox_core::i18n::gettext("Hide"),
            Icon::Eye,
            WindowAction::HidePlace,
            uri,
        )
        .into(),
    )
}

/// "Hide section" for a shown section, or "Show section" for a hidden
/// one, named `name` and saved as `key`.
fn section_item(key: &str, name: &str, hidden: bool) -> MenuEntry {
    let (pattern, action) = if hidden {
        (
            ox_core::i18n::gettext("Show section “{name}”"),
            WindowAction::ShowSection,
        )
    } else {
        (
            ox_core::i18n::gettext("Hide section “{name}”"),
            WindowAction::HideSection,
        )
    };
    let label = ox_core::i18n::format_message(&pattern, &[("name", name)]);
    MenuItem::with_text_target(&label, Icon::Eye, action, key).into()
}

#[cfg(test)]
mod tests {
    use gtk::prelude::ToVariant;
    use ox_core::search::Caching;

    use super::*;
    use crate::window::menu_popover::ItemAvailability;

    /// A pin's facts with `caching`, with the app's own commands.
    fn cached(caching: Option<Caching>) -> PlaceFacts {
        PlaceFacts {
            caching,
            ..PlaceFacts::default()
        }
    }

    fn labels(entries: &[MenuEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| match entry {
                MenuEntry::Item(item) => item.label.clone(),
                MenuEntry::Divider => "-".to_owned(),
            })
            .collect()
    }

    /// A pin's classic menu is Windows 11's (owner's check, 2026-12-20):
    /// a greyed Expand, then opening, Unpin, Restore previous versions,
    /// Copy as path, Copy, New and Properties, without Cut, Rename or
    /// Delete; the app's own items sit among the third parties' and Sign
    /// out of server… only on SMB, whose share root has no Copy.
    ///
    /// parity: SIDE-014, SIDE-015
    #[test]
    fn a_pin_menu_lists_the_python_items_and_sign_out_only_for_smb() {
        let local = labels(&pin_menu(
            "file:///home/user/Projects",
            PinMenuAt::NavigationPane,
            cached(Some(Caching::Disabled)),
            false,
            Vec::new(),
        ));
        let share = labels(&pin_menu(
            "smb://nas/share",
            PinMenuAt::NavigationPane,
            cached(Some(Caching::Disabled)),
            false,
            Vec::new(),
        ));

        assert_eq!(
            local,
            [
                "Expand",
                "Open",
                "Open in new tab",
                "Open in new window",
                "Open in Terminal",
                "Open folder with…",
                "Cache this folder for search",
                "-",
                "Unpin from Quick access",
                "Restore previous versions",
                "Copy as path",
                "-",
                "Copy",
                "New",
                "-",
                "Properties",
            ]
        );
        assert_eq!(share[7], "Sign out of server…");
        assert!(!share.contains(&"Copy".to_owned()), "a share's root has no Copy");
        assert_eq!(share.len(), local.len());
        let entries = pin_menu(
            "file:///home/user/Projects",
            PinMenuAt::NavigationPane,
            cached(None),
            false,
            Vec::new(),
        );
        let expand = entries.iter().find_map(|entry| match entry {
            MenuEntry::Item(item) if item.label == "Expand" => Some(item),
            _ => None,
        });
        assert!(
            expand.is_some_and(|item| item.availability == ItemAvailability::Disabled),
            "Expand is greyed out"
        );
    }

    /// Paste shows only while there is something to paste; without the
    /// app's own commands (Pure Windows mode) the menu is Windows' alone,
    /// with no Open, Edit… or other item of the app's own.
    ///
    /// parity: SIDE-014, CMD-041, SIDE-011
    #[test]
    fn a_pin_menu_pastes_only_with_something_to_paste_and_windows_items_alone() {
        let uri = "file:///home/user/Projects";
        let pasting = PlaceFacts {
            can_paste: true,
            ..cached(Some(Caching::Disabled))
        };
        let with_paste = labels(&pin_menu(
            uri,
            PinMenuAt::NavigationPane,
            pasting,
            true,
            Vec::new(),
        ));
        let copy = with_paste.iter().position(|label| label == "Copy");
        assert_eq!(
            copy.map(|copy| with_paste[copy + 1].as_str()),
            Some("Paste"),
            "{with_paste:?}"
        );

        let windows = PlaceFacts {
            own_commands: false,
            ..cached(Some(Caching::Disabled))
        };
        assert_eq!(
            labels(&pin_menu(
                uri,
                PinMenuAt::NavigationPane,
                windows,
                true,
                Vec::new()
            )),
            [
                "Expand",
                "Open in new tab",
                "Open in new window",
                "Open in Terminal",
                "-",
                "Unpin from Quick access",
                "Restore previous versions",
                "Copy as path",
                "-",
                "Copy",
                "New",
                "-",
                "Properties",
            ]
        );
        let own = labels(&pin_menu(
            uri,
            PinMenuAt::NavigationPane,
            cached(None),
            true,
            Vec::new(),
        ));
        assert!(own.contains(&"Edit…".to_owned()), "{own:?}");
    }

    /// parity: SIDE-014
    #[test]
    fn every_pin_menu_item_acts_on_the_pin() {
        let uri = "smb://nas/share";

        let entries = pin_menu(
            uri,
            PinMenuAt::NavigationPane,
            cached(Some(Caching::Enabled)),
            true,
            Vec::new(),
        );

        let items: Vec<&MenuItem> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item),
                MenuEntry::Divider => None,
            })
            .collect();
        for item in items.iter().filter(|item| item.submenu.is_empty()) {
            assert_eq!(item.target, Some(uri.to_variant()), "{}", item.label);
        }
        // New's rows make their item in the pin's folder.
        let new = items.iter().find(|item| item.label == "New").expect("New");
        assert!(!new.submenu.is_empty(), "New is a submenu");
        let cache = items
            .iter()
            .find(|item| item.label == "Cache this folder for search")
            .expect("a share can be cached");
        assert_eq!(cache.check, ItemCheck::Fixed(true), "the cached pin is checked");
    }

    /// This PC's menu follows Windows 11's order; Properties opens the
    /// system information app where there is one, and Disconnect network
    /// drive lists the connected shares.
    ///
    /// parity: SIDE-033, NET-001
    #[test]
    fn this_pc_menu_lists_windows_items_with_properties_and_the_drives() {
        let state = HeadMenuState {
            collapsed: true,
            network_drives: vec![NetworkDrive {
                label: "Backup (S:)".to_owned(),
                uri: "smb://fileserver/backup".to_owned(),
            }],
            system_information: true,
        };

        let entries = head_menu(Section::ThisPc, "ox:pc", &state);

        assert_eq!(
            labels(&entries),
            [
                "Expand",
                "Open in new tab",
                "Open in new window",
                "Add a network location",
                "Map network drive…",
                "Disconnect network drive",
                "Properties",
            ]
        );
        let item = |label: &str| {
            entries
                .iter()
                .find_map(|entry| match entry {
                    MenuEntry::Item(item) if item.label == label => Some(item.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label}"))
        };
        assert_eq!(item("Expand").target, Some("thisPc".to_variant()));
        assert_eq!(item("Disconnect network drive").submenu.len(), 1);
        assert_eq!(
            item("Properties").action,
            crate::window::menu_popover::MenuAction::Window(WindowAction::SystemProperties)
        );
    }

    /// Network's menu has no Add a network location, as in Windows, and no
    /// Properties, whose Windows twin the app does not have.
    ///
    /// parity: SIDE-033, NET-001
    #[test]
    fn network_menu_has_no_add_a_network_location_or_properties() {
        let state = HeadMenuState {
            system_information: true,
            ..HeadMenuState::default()
        };

        let entries = labels(&head_menu(Section::Network, "network:///", &state));

        assert_eq!(
            entries,
            [
                "Collapse",
                "Open in new tab",
                "Open in new window",
                "Map network drive…",
                "Disconnect network drive",
            ]
        );
    }

    #[test]
    fn a_pin_that_cannot_be_indexed_has_no_cache_entry() {
        let entries = labels(&pin_menu(
            "mtp://phone/",
            PinMenuAt::NavigationPane,
            cached(None),
            false,
            Vec::new(),
        ));

        assert!(!entries.contains(&"Cache this folder for search".to_owned()));
    }
}
