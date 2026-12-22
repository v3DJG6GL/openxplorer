// SPDX-License-Identifier: AGPL-3.0-only
//! The first two rows of the "Right-click menu" group on Menus &
//! shortcuts: the menu's style and where its strip of buttons goes, both
//! as segments (CMD-008, CMD-046).

use gtk::prelude::*;
use ox_core::i18n::gettext;
use ox_core::settings::{is_locked, ContextMenu, MenuUpdate, Preferences, PreferencesUpdate, StripPosition};

use super::bindings::{choice_labels, Choice, PreferenceBinding};
use super::radio_cards::RadioCards;
use super::row::{pill, ControlName, SettingRow};
use super::search::RowText;
use super::SettingsPage;
use crate::i18n::message_id;
use crate::window::MenuArrangement;

const RIGHT_CLICK_MENU: RowText = RowText {
    title: "Right-click menu",
    description: "Windows 11 shows the compact actions with Show more options; Windows 10 shows the \
                  classic menu at once; All commands shows everything in Windows 11's look. Windows 11 \
                  is the default.",
    keywords: "context menu style windows 10 11 classic compact all commands every full layout \
               submenu",
};

const MENU_BUTTONS: RowText = RowText {
    title: "Buttons in the right-click menu",
    description: "Where the Cut, Copy, Rename and Delete buttons appear. Pointer puts them at the top of \
                  a menu that opens downward and at the bottom of one that opens upward, as Windows does.",
    keywords: "context menu right-click strip buttons icons cut copy rename share delete paste top \
               bottom near pointer position windows 11 compact",
};

/// The right-click menu styles, as `menuPreferenceControls` offers them,
/// then Windows 11's look with every command.
const MENU_STYLES: [Choice<MenuArrangement>; 3] = [
    Choice {
        value: MenuArrangement::Classic,
        label: message_id("Windows 10"),
    },
    Choice {
        value: MenuArrangement::Compact,
        label: message_id("Windows 11"),
    },
    Choice {
        value: MenuArrangement::AllCommands,
        label: message_id("All commands"),
    },
];

/// The label of the menu style `arrangement`'s segment.
pub(super) fn style_label(arrangement: MenuArrangement) -> &'static str {
    let choice = MENU_STYLES.iter().find(|choice| choice.value == arrangement);
    choice.map_or("", |choice| choice.label)
}

/// Where the menu's buttons go, the pointer's side first, as Windows 11
/// draws them.
const STRIP_POSITIONS: [Choice<StripPosition>; 3] = [
    Choice {
        value: StripPosition::Pointer,
        label: message_id("Pointer"),
    },
    Choice {
        value: StripPosition::Top,
        label: message_id("Top"),
    },
    Choice {
        value: StripPosition::Bottom,
        label: message_id("Bottom"),
    },
];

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

/// "Right-click menu": the menu's style, as segments. The folder views'
/// context menus follow the choice when they open (CMD-008,
/// `src/window/context_menu.rs`).
pub(super) fn style_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::flowing(RIGHT_CLICK_MENU);
    let locked = pill();
    locked.set_text(&gettext("Windows 11 in Pure Windows mode"));
    row.add_control(&locked, ControlName::OwnLabel);
    let segments = RadioCards::segments(&choice_labels(&MENU_STYLES));
    page.bind_choices(&segments, &MENU_STYLES, MenuArrangement::chosen, |_, style| {
        menu_style_update(style)
    });
    row.add_control(&segments, ControlName::RowTitle);
    page.follow_preferences(move |preferences| {
        let is_locked = is_locked(preferences, &["contextMenu", "allCommandsMenu"]);
        locked.set_visible(is_locked);
        segments.set_sensitive(!is_locked);
    });
    row
}

/// "Buttons in the right-click menu": where the strip of buttons sits.
/// Every menu with one reads it when it opens (`src/window/menu_popover`).
/// The row says why while the menu has no buttons to place.
pub(super) fn buttons_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::flowing(MENU_BUTTONS);
    let segments = page.preference_segments(
        &STRIP_POSITIONS,
        PreferenceBinding {
            read: |preferences| preferences.strip_position,
            write: |position| PreferencesUpdate {
                strip_position: Some(position),
                ..PreferencesUpdate::default()
            },
        },
    );
    row.add_control(&segments, ControlName::RowTitle);
    let described = row.downgrade();
    page.follow_preferences(move |preferences| {
        let Some(row) = described.upgrade() else {
            return;
        };
        let (description, can_choose) = buttons_state(preferences);
        row.set_description(&gettext(description));
        segments.set_sensitive(can_choose);
    });
    row
}

/// What the Buttons row says, and whether the buttons' place can be
/// chosen: not in a menu without buttons, nor in Pure Windows mode.
fn buttons_state(preferences: &Preferences) -> (&'static str, bool) {
    if MenuArrangement::chosen(preferences) == MenuArrangement::Classic {
        let text = message_id("The classic menu has no buttons; its commands are rows.");
        return (text, false);
    }
    if preferences.menu.primary_inline {
        let text = message_id("The buttons are rows now: Arrange primary actions inline is on.");
        return (text, false);
    }
    if is_locked(preferences, &["menuStripPosition"]) {
        let text = message_id("Near the pointer in Pure Windows mode, as in Windows.");
        return (text, false);
    }
    (MENU_BUTTONS.description, true)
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
        assert_eq!(MENU_STYLES[0].label, "Windows 10");
        assert_eq!(MENU_STYLES[2].label, "All commands");
        for choice in MENU_STYLES {
            let mut preferences = Preferences::default();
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
        assert_eq!(STRIP_POSITIONS[0].label, "Pointer");
    }

    /// The buttons' place can be chosen only while the menu has buttons,
    /// and the row says why when it has none.
    ///
    /// parity: CMD-008
    #[test]
    fn the_buttons_row_says_why_its_menu_has_no_buttons() {
        let mut preferences = Preferences::default();
        preferences.apply(&menu_style_update(MenuArrangement::Compact));
        assert_eq!(buttons_state(&preferences), (MENU_BUTTONS.description, true));
        preferences.menu.primary_inline = true;
        assert!(!buttons_state(&preferences).1);
        preferences.apply(&menu_style_update(MenuArrangement::Classic));
        let (text, can_choose) = buttons_state(&preferences);
        assert!(text.starts_with("The classic menu has no buttons"), "{text}");
        assert!(!can_choose);
    }
}
