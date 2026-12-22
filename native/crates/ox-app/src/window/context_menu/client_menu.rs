// SPDX-License-Identifier: AGPL-3.0-only
//! The sync client's own submenu in the folder views' context menus
//! (DEV-018): its row and where it goes. The window asks the client for
//! it (`src/window/cloud_menu.rs`); this builds the row from its answer.
//!
//! The row is named as the client names its menu (`CONTEXT_MENU_TITLE`,
//! such as "Nextcloud") and holds the client's items, in its order and
//! with its texts, grayed where it grays them. Until the client answers,
//! the row is a grayed "<client>…"; once it answers, the submenu takes its
//! place. A client that offers nothing, or does not answer, leaves the row
//! grayed, saying so to screen readers: a menu that is open never gains or
//! loses a row, which would move the rows below it. Where the menu
//! lists "Always keep on this device" and "Free up space" (DEV-017), the
//! client's own rows for those, and the line saying which one is chosen,
//! are left out of its submenu, so each command is listed once.

use ox_core::cloud_files::client_menu::OfferedItem;

use crate::icons::Icon;
use crate::window::menu_popover::{MenuAction, MenuEntry, MenuItem};
use crate::window::window_action::WindowAction;

use super::layout::MenuCommand;
use super::runs;

/// The client's commands that DEV-017's "Always keep on this device" and
/// "Free up space" stand for, and its line saying which one is chosen.
const PIN_COMMANDS: [&str; 3] = ["MAKE_AVAILABLE_LOCALLY", "MAKE_ONLINE_ONLY", "CURRENT_PIN"];

/// Why the client's row is grayed while it has not answered yet.
const WAITING: &str = crate::i18n::message_id("Waiting for the sync client");

/// Why the client's row is grayed when it offers nothing.
const OFFERS_NOTHING: &str = crate::i18n::message_id("The sync client offers nothing here");

/// Why the client's row is grayed when it did not answer.
const NO_ANSWER: &str = crate::i18n::message_id("The sync client did not answer");

/// Why the client's row is grayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Grayed {
    /// It has not answered yet.
    Waiting,
    /// It answered with nothing that can be listed.
    OffersNothing,
    /// It did not answer in time, does not know the question, or went.
    NoAnswer,
}

/// Where a menu takes the client's row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum Place {
    /// An item's menu: after "Free up space", else where the item's own
    /// cloud commands would be.
    Item,
    /// The folder's menu: in the group of Open in Terminal and the
    /// folder's applications, where Windows puts programs' own commands.
    Background,
}

/// Whether `item` is the client's row.
pub(in crate::window) fn is_client_row(item: &MenuItem) -> bool {
    item.action == MenuAction::Window(WindowAction::SyncClientMenu)
}

/// Whether `entries` list "Always keep on this device" or "Free up space"
/// (DEV-017), which the client's own rows for them would repeat.
pub(in crate::window) fn lists_pin_commands(entries: &[MenuEntry]) -> bool {
    entries
        .iter()
        .any(|entry| runs(entry, WindowAction::KeepOnDevice) || runs(entry, WindowAction::FreeUpSpace))
}

/// The grayed row that stands for the client's submenu until it answers,
/// or for good when it offers nothing or does not: "<client>…", saying
/// why it is grayed.
pub(in crate::window) fn grayed_row(title: &str, why: Grayed) -> MenuEntry {
    let reason = match why {
        Grayed::Waiting => WAITING,
        Grayed::OffersNothing => OFFERS_NOTHING,
        Grayed::NoAnswer => NO_ANSWER,
    };
    // A name cut short already ends with one.
    let label = if title.ends_with('…') {
        title.to_owned()
    } else {
        format!("{title}…")
    };
    MenuItem::new(&label, Icon::Cloud, WindowAction::SyncClientMenu)
        .with_glyph_look(MenuCommand::SyncClient.glyph_look())
        .disabled_because(true, ox_core::i18n::gettext_static(reason))
        .into()
}

/// The target of the item at `index` of the client's menu drawn as number
/// `menu`.
pub(in crate::window) fn command_target(menu: u64, index: usize) -> String {
    format!("{menu}:{index}")
}

/// The menu number and item index a target of [`command_target`] names.
pub(in crate::window) fn parse_command_target(target: &str) -> Option<(u64, usize)> {
    let (menu, index) = target.split_once(':')?;
    Some((menu.parse().ok()?, index.parse().ok()?))
}

/// The client's submenu, titled `title`, with `items`, the client's
/// answer drawn as number `menu`; each runs its own item. Without
/// `pin_commands` the client's pin rows are left out. `None` when it
/// offers nothing.
pub(in crate::window) fn offered_row(
    title: &str,
    items: &[OfferedItem],
    menu: u64,
    pin_commands: bool,
) -> Option<MenuEntry> {
    let entries: Vec<MenuEntry> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| pin_commands || !PIN_COMMANDS.contains(&item.command.as_str()))
        .map(|(index, item)| {
            MenuItem::with_text_target(
                &item.text,
                Icon::Cloud,
                WindowAction::SyncClientCommand,
                &command_target(menu, index),
            )
            .without_glyph()
            .disabled_when(!item.enabled)
            .into()
        })
        .collect();
    (!entries.is_empty()).then(|| {
        MenuItem::submenu(title, Icon::Cloud, WindowAction::SyncClientMenu, entries)
            .with_glyph_look(MenuCommand::SyncClient.glyph_look())
            .into()
    })
}

/// The client's `row` with `extras`, the commands of its source put in a
/// submenu, such as "Free up space" (CMD-048), after its own commands and
/// a divider: one submenu named `title`, as the client names it. A grayed
/// row waiting for the client's answer becomes that submenu with the
/// extras alone, which its answer fills in.
pub(in crate::window) fn with_extras(row: MenuItem, title: &str, extras: Vec<MenuEntry>) -> MenuItem {
    if extras.is_empty() {
        return row;
    }
    let mut children = row.submenu;
    if !children.is_empty() {
        children.push(MenuEntry::Divider);
    }
    children.extend(extras);
    MenuItem::submenu(title, Icon::Cloud, WindowAction::SyncClientMenu, children)
        .with_glyph_look(MenuCommand::SyncClient.glyph_look())
}

/// The commands of the client's `row` that are not its own: those
/// [`with_extras`] added.
pub(in crate::window) fn extras_of(row: &MenuItem) -> Vec<MenuEntry> {
    let extras: Vec<MenuEntry> = row
        .submenu
        .iter()
        .filter(|entry| !matches!(entry, MenuEntry::Item(item) if item.action == MenuAction::Window(WindowAction::SyncClientCommand)))
        .cloned()
        .collect();
    let first = extras
        .iter()
        .position(|entry| matches!(entry, MenuEntry::Item(_)))
        .unwrap_or(extras.len());
    extras[first..].to_vec()
}

/// The index after the last of `entries` that runs one of `actions`.
fn after_last(entries: &[MenuEntry], actions: &[WindowAction]) -> Option<usize> {
    entries
        .iter()
        .rposition(|entry| actions.iter().any(|action| runs(entry, *action)))
        .map(|at| at + 1)
}

/// The index of the first of `entries` that runs `action`.
fn before(entries: &[MenuEntry], action: WindowAction) -> Option<usize> {
    entries.iter().position(|entry| runs(entry, action))
}

/// Adds the row of the client named `title` to `entries` at `place`
/// ([`place_row`]): its submenu of `items`, its answer drawn as number
/// `menu` ([`offered_row`]), without its pin rows where `entries` list
/// "Always keep on this device" or "Free up space"; else, while it has
/// not answered, the grayed "<client>…". The right-click menu and
/// Settings' preview of it both add it so (CMD-048). Returns whether its
/// answer was drawn.
pub(in crate::window) fn add_client_row(
    entries: &mut Vec<MenuEntry>,
    title: &str,
    items: Option<&[OfferedItem]>,
    menu: u64,
    place: Place,
) -> bool {
    let offered = items.and_then(|items| offered_row(title, items, menu, !lists_pin_commands(entries)));
    let drawn = offered.is_some();
    place_row(
        entries,
        offered.unwrap_or_else(|| grayed_row(title, Grayed::Waiting)),
        place,
    );
    drawn
}

/// Puts the client's `row` into `entries` at `place`: in an item's menu
/// after "Free up space" (DEV-017), else before Restore previous versions
/// (the classic menu) or Compress to (the Windows 11 menu), where those
/// would be; in the folder's menu at the end of Open in Terminal's group;
/// else before Properties, else at the end.
pub(in crate::window) fn place_row(entries: &mut Vec<MenuEntry>, row: MenuEntry, place: Place) {
    let at = match place {
        Place::Item => after_last(entries, &[WindowAction::KeepOnDevice, WindowAction::FreeUpSpace])
            .or_else(|| before(entries, WindowAction::PreviousVersions))
            .or_else(|| before(entries, WindowAction::CompressTo)),
        Place::Background => before(entries, WindowAction::OpenInTerminal).map(|terminal| {
            entries[terminal..]
                .iter()
                .position(|entry| matches!(entry, MenuEntry::Divider))
                .map_or(entries.len(), |divider| terminal + divider)
        }),
    };
    let at = at
        .or_else(|| before(entries, WindowAction::Properties))
        .unwrap_or(entries.len());
    entries.insert(at, row);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(command: &str, enabled: bool, text: &str) -> OfferedItem {
        OfferedItem {
            command: command.into(),
            enabled,
            text: text.into(),
        }
    }

    fn entry(label: &str, action: WindowAction) -> MenuEntry {
        MenuItem::new(label, Icon::Document, action).into()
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

    /// The client's submenu has its items in its order, with its texts,
    /// grayed where it grays them, each naming its menu and its own index;
    /// its pin rows are left out where the menu lists DEV-017's commands,
    /// and a client that offers nothing gets no row. Until it answers the
    /// row is a grayed "<client>…".
    ///
    /// parity: DEV-018
    #[test]
    fn the_clients_submenu_holds_what_it_offered() {
        let items = [
            offered("CURRENT_PIN", false, "Currently available locally"),
            offered("SHARE", true, "Share options"),
            offered("LOCKED_FILE_OWNER", false, "Locked by Demo"),
            offered("MAKE_ONLINE_ONLY", true, "Free up local space"),
            offered("OPEN_PRIVATE_LINK", true, "Open in browser"),
        ];
        let Some(MenuEntry::Item(row)) = offered_row("ExampleCloud", &items, 7, false) else {
            panic!("a submenu row");
        };
        assert_eq!(row.label, "ExampleCloud");
        assert_eq!(row.action, MenuAction::Window(WindowAction::SyncClientMenu));
        assert_eq!(
            labels(&row.submenu),
            ["Share options", "Locked by Demo", "Open in browser"]
        );
        let targets: Vec<Option<String>> = row
            .submenu
            .iter()
            .map(|entry| match entry {
                MenuEntry::Item(item) => item
                    .target
                    .as_ref()
                    .and_then(|target| target.str().map(str::to_owned)),
                MenuEntry::Divider => None,
            })
            .collect();
        assert_eq!(
            targets,
            [
                Some("7:1".to_owned()),
                Some("7:2".to_owned()),
                Some("7:4".to_owned())
            ]
        );
        let grayed: Vec<bool> = row
            .submenu
            .iter()
            .map(|entry| matches!(entry, MenuEntry::Item(item) if item.availability == crate::window::menu_popover::ItemAvailability::Disabled))
            .collect();
        assert_eq!(grayed, [false, true, false]);
        let Some(MenuEntry::Item(all)) = offered_row("ExampleCloud", &items, 7, true) else {
            panic!("a submenu row");
        };
        assert_eq!(all.submenu.len(), 5, "without DEV-017's rows, the client's own");
        assert_eq!(offered_row("ExampleCloud", &[], 7, true), None);
        assert_eq!(offered_row("ExampleCloud", &items[3..4], 7, false), None);

        let reasons: Vec<Option<&str>> = [Grayed::Waiting, Grayed::OffersNothing, Grayed::NoAnswer]
            .into_iter()
            .map(|why| {
                let MenuEntry::Item(grayed) = grayed_row("ExampleCloud", why) else {
                    panic!("an item");
                };
                assert_eq!(grayed.label, "ExampleCloud…");
                assert!(is_client_row(&grayed));
                assert_eq!(
                    grayed.availability,
                    crate::window::menu_popover::ItemAvailability::Disabled
                );
                grayed.disabled_reason
            })
            .collect();
        assert_eq!(reasons, [Some(WAITING), Some(OFFERS_NOTHING), Some(NO_ANSWER)]);
        assert_eq!(
            parse_command_target(&command_target(u64::MAX, 31)),
            Some((u64::MAX, 31))
        );
        for odd in ["", "7", "7:", ":1", "x:1", "7:-1", "7:1:2"] {
            assert_eq!(parse_command_target(odd), None, "{odd:?}");
        }
    }

    /// An item's menu takes the row after "Free up space", else before
    /// Restore previous versions or Compress to; the folder's menu at the
    /// end of Open in Terminal's group; a menu with none of them before
    /// Properties.
    ///
    /// parity: DEV-018
    #[test]
    fn the_row_goes_where_programs_commands_go() {
        let row = grayed_row("ExampleCloud", Grayed::Waiting);
        let place = |mut entries: Vec<MenuEntry>, at: Place| {
            place_row(&mut entries, row.clone(), at);
            labels(&entries)
        };
        let item_menu = vec![
            entry("Copy as path", WindowAction::CopyPath),
            entry("Always keep on this device", WindowAction::KeepOnDevice),
            entry("Free up space", WindowAction::FreeUpSpace),
            entry("Restore previous versions", WindowAction::PreviousVersions),
        ];
        assert_eq!(
            place(item_menu.clone(), Place::Item),
            [
                "Copy as path",
                "Always keep on this device",
                "Free up space",
                "ExampleCloud…",
                "Restore previous versions"
            ]
        );
        assert_eq!(
            place(
                item_menu[..1].iter().chain(&item_menu[3..]).cloned().collect(),
                Place::Item
            ),
            ["Copy as path", "ExampleCloud…", "Restore previous versions"]
        );
        assert_eq!(
            place(
                vec![
                    entry("Open", WindowAction::Open),
                    entry("Compress to…", WindowAction::CompressTo),
                    entry("Properties", WindowAction::Properties),
                ],
                Place::Item
            ),
            ["Open", "ExampleCloud…", "Compress to…", "Properties"]
        );
        let background = vec![
            entry("View", WindowAction::ShowViewMenu),
            MenuEntry::Divider,
            entry("Open in Terminal", WindowAction::OpenInTerminal),
            entry("Open folder with…", WindowAction::OpenWith),
            MenuEntry::Divider,
            entry("Properties", WindowAction::Properties),
        ];
        assert_eq!(
            place(background.clone(), Place::Background),
            [
                "View",
                "-",
                "Open in Terminal",
                "Open folder with…",
                "ExampleCloud…",
                "-",
                "Properties"
            ]
        );
        assert_eq!(
            place(background[..4].to_vec(), Place::Background),
            [
                "View",
                "-",
                "Open in Terminal",
                "Open folder with…",
                "ExampleCloud…"
            ]
        );
        assert_eq!(
            place(
                vec![
                    entry("View", WindowAction::ShowViewMenu),
                    entry("Properties", WindowAction::Properties)
                ],
                Place::Background
            ),
            ["View", "ExampleCloud…", "Properties"]
        );
    }

    /// A menu lists DEV-017's pin commands, which the client's submenu
    /// then leaves out.
    ///
    /// parity: DEV-018
    #[test]
    fn the_pin_commands_are_listed_once() {
        assert!(lists_pin_commands(&[entry(
            "Free up space",
            WindowAction::FreeUpSpace
        )]));
        assert!(lists_pin_commands(&[entry(
            "Always keep on this device",
            WindowAction::KeepOnDevice
        )]));
        assert!(!lists_pin_commands(&[entry("Open", WindowAction::Open)]));
    }

    /// A client's name cut short keeps its one "…": on the grayed row,
    /// and on its submenu once the commands placed in it join, waiting or
    /// answered (CMD-048).
    ///
    /// parity: CMD-048
    #[test]
    fn a_name_cut_short_keeps_one_ellipsis() {
        let long = ox_core::cloud_files::client_menu::clean_text(&"Long".repeat(20), 12).expect("a name");
        assert_eq!(long, "LongLongLon\u{2026}");
        let MenuEntry::Item(grayed) = grayed_row(&long, Grayed::Waiting) else {
            panic!("an item");
        };
        assert_eq!(grayed.label, long);
        let extras = vec![entry("Free up space", WindowAction::FreeUpSpace)];
        assert_eq!(with_extras(grayed, &long, extras.clone()).label, long);
        let Some(MenuEntry::Item(answered)) =
            offered_row(&long, &[offered("SHARE", true, "Share options")], 1, false)
        else {
            panic!("a submenu row");
        };
        assert_eq!(with_extras(answered, &long, extras).label, long);
    }
}
