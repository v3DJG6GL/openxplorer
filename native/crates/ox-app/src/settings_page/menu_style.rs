// SPDX-License-Identifier: AGPL-3.0-only
//! The first two rows of the "Right-click menu" group on Menus &
//! shortcuts: the menu's style, chosen on cards that draw each one, and
//! where its strip of buttons goes, as segments (CMD-008, CMD-046).

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::i18n::gettext;
use ox_core::settings::{ContextMenu, MenuUpdate, Preferences, PreferencesUpdate, StripPosition};

use super::bindings::{choice_labels, Choice, PreferenceBinding};
use super::parts;
use super::radio_cards::{choose_by_card, RadioCards, RADIO_CLASS};
use super::row::{pill, ControlName, RowLayout, SettingRow};
use super::search::RowText;
use super::windows_mode::is_locked;
use super::wrap_layout::{flow_children_of, Flow};
use super::SettingsPage;
use crate::i18n::message_id;
use crate::window::MenuArrangement;

const RIGHT_CLICK_MENU: RowText = RowText {
    title: "Right-click menu",
    description: "How the menu looks, and whether every command shows at once.",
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
        label: message_id("Windows 10 · Classic"),
    },
    Choice {
        value: MenuArrangement::Compact,
        label: message_id("Windows 11 · Compact actions (default)"),
    },
    Choice {
        value: MenuArrangement::AllCommands,
        label: message_id("Windows 11 · All commands"),
    },
];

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

/// How the cards share the row: side by side while each has 176 pixels,
/// the last line's as wide together as the row.
const CARD_FLOW: Flow = Flow {
    gap: 8,
    basis: Some(176),
    one_line: false,
};

/// The size of a card's drawing of its menu, inside its frame.
const DRAWING: (i32, i32) = (70, 54);

/// What the card of `style` says under its name.
fn style_description(style: MenuArrangement) -> &'static str {
    match style {
        MenuArrangement::Classic => message_id("Every command, in the Windows 10 look."),
        MenuArrangement::Compact => {
            message_id("Windows 11's short menu. The rest is hidden or under Show more options.")
        }
        MenuArrangement::AllCommands => message_id("Windows 11's look with every command at once."),
    }
}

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

/// "Right-click menu": the menu's style, on a card each. The folder
/// views' context menus follow the choice when they open (CMD-008,
/// `src/window/context_menu.rs`).
pub(super) fn style_row(page: &SettingsPage) -> SettingRow {
    let row = SettingRow::described(RIGHT_CLICK_MENU);
    let locked = pill();
    locked.set_text(&gettext("Windows 11 · Compact actions in Pure Windows mode"));
    row.add_control(&locked, ControlName::OwnLabel);
    let cards = style_cards();
    page.bind_choices(&cards, &MENU_STYLES, MenuArrangement::chosen, |_, style| {
        menu_style_update(style)
    });
    row.add_control(&cards, ControlName::RowTitle);
    row.set_roomy_layout(RowLayout::ControlsBelow);
    page.follow_preferences(move |preferences| {
        let is_locked = is_locked(preferences, &["contextMenu", "allCommandsMenu"]);
        locked.set_visible(is_locked);
        cards.set_sensitive(!is_locked);
    });
    row
}

/// The three cards, one group of radio buttons and one Tab stop.
fn style_cards() -> RadioCards {
    let cards = gtk::Box::builder()
        .hexpand(true)
        .css_classes(["style-cards"])
        .build();
    flow_children_of(&cards, CARD_FLOW);
    let mut radios: Vec<gtk::CheckButton> = Vec::new();
    for (choice, name) in MENU_STYLES.iter().zip(choice_labels(&MENU_STYLES)) {
        let radio = style_radio(&name, &gettext(style_description(choice.value)));
        radio.set_group(radios.first());
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .hexpand(true)
            .css_classes(["style-card"])
            .build();
        card.append(&StyleDrawing::new(choice.value));
        card.append(&radio);
        choose_by_card(&card, &card, &radio);
        cards.append(&card);
        radios.push(radio);
    }
    let cards = RadioCards::new(&cards, radios);
    cards.set_hexpand(true);
    cards
}

/// The radio button of a card: the style's `name` over its `description`,
/// both wrapped.
fn style_radio(name: &str, description: &str) -> gtk::CheckButton {
    let name_label = parts::wrapped_label(name, "style-name");
    let description_label = parts::wrapped_label(description, "setting-description");
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 0);
    texts.append(&name_label);
    texts.append(&description_label);
    let radio = gtk::CheckButton::builder()
        .child(&texts)
        .accessible_role(gtk::AccessibleRole::Radio)
        .css_classes([RADIO_CLASS])
        .build();
    // The ring is beside the name, not the middle of both texts.
    if let Some(ring) = radio.first_child() {
        ring.set_valign(gtk::Align::Start);
    }
    radio.update_relation(&[
        gtk::accessible::Relation::LabelledBy(&[name_label.upcast_ref()]),
        gtk::accessible::Relation::DescribedBy(&[description_label.upcast_ref()]),
    ]);
    radio
}

/// A bar of a card's drawing: its place, its size and whether it is
/// strong, as a button or the last row is, or faint, as a row is.
type Bar = (f32, f32, f32, f32, bool);

/// The bars that draw a menu of `style`, as the mockup draws them.
fn bars(style: MenuArrangement) -> Vec<Bar> {
    let strip = [10.0, 21.0, 32.0, 43.0, 54.0].map(|x| (x, 7.0, 7.0, 7.0, true));
    match style {
        MenuArrangement::Classic => (0u8..10)
            .map(|row| {
                let width = if row % 3 == 0 { 40.0 } else { 52.0 };
                (8.0, f32::from(row).mul_add(5.0, 4.0), width, 2.0, false)
            })
            .collect(),
        MenuArrangement::Compact => {
            let rows = [20.0, 27.0, 34.0, 41.0].map(|y| (10.0, y, 44.0, 2.0, false));
            let mut bars = [&strip[..], &rows[..]].concat();
            bars.push((10.0, 48.0, 30.0, 2.0, true));
            bars
        }
        MenuArrangement::AllCommands => {
            let rows = [19.0, 24.0, 29.0, 34.0, 39.0, 44.0, 49.0].map(|y| (10.0, y, 46.0, 2.0, false));
            // The arrows of its submenus.
            let arrows = [33.0, 43.0].map(|y| (60.0, y, 3.0, 3.0, true));
            [&strip[..], &rows[..], &arrows[..]].concat()
        }
    }
}

mod imp {
    use std::cell::OnceCell;

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{glib, graphene};

    use super::{Bar, DRAWING};

    /// Private state of [`super::StyleDrawing`].
    #[derive(Debug, Default)]
    pub(crate) struct StyleDrawing {
        pub(super) bars: OnceCell<Vec<Bar>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for StyleDrawing {
        const NAME: &'static str = "OxStyleDrawing";
        type Type = super::StyleDrawing;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for StyleDrawing {}

    impl WidgetImpl for StyleDrawing {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let size = if orientation == gtk::Orientation::Horizontal {
                DRAWING.0
            } else {
                DRAWING.1
            };
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let strong = self.obj().color();
            let faint = strong.with_alpha(strong.alpha() * 0.5);
            for (x, y, width, height, is_strong) in self.bars.get().into_iter().flatten() {
                let color = if *is_strong { &strong } else { &faint };
                snapshot.append_color(color, &graphene::Rect::new(*x, *y, *width, *height));
            }
        }
    }
}

glib::wrapper! {
    /// A card's small drawing of its menu, in the text's colour.
    pub(crate) struct StyleDrawing(ObjectSubclass<imp::StyleDrawing>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl StyleDrawing {
    fn new(style: MenuArrangement) -> Self {
        let drawing: Self = glib::Object::new();
        drawing
            .imp()
            .bars
            .set(bars(style))
            .expect("a new drawing has no bars yet");
        drawing.set_halign(gtk::Align::Start);
        drawing.add_css_class("style-drawing");
        if style == MenuArrangement::Classic {
            drawing.add_css_class("square");
        }
        drawing
    }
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
        assert_eq!(MENU_STYLES[0].label, "Windows 10 · Classic");
        assert_eq!(MENU_STYLES[2].label, "Windows 11 · All commands");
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
