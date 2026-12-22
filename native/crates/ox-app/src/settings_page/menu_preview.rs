// SPDX-License-Identifier: AGPL-3.0-only
//! Settings' preview of the right-click menu (CMD-047): the menu as the
//! settings lay it out, for a file, a folder, blank space or a drive.
//!
//! The menu is built by its own code and drawn with its own rows
//! (`window::right_click_menu_preview`), with its number of rows and
//! whether it fits a small screen. Where the page has room, the preview is
//! a column beside the settings; elsewhere it is a card above them, whose
//! header opens it ([`super::preview_host`] places either), and whose
//! lower edge draws the menu smaller ([`super::preview_card_size`]). There
//! is one preview, which moves between the two.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use ox_core::i18n::gettext;
use ox_core::settings::Preferences;

use super::bindings::position_u32;
use super::parts;
use super::preview_card_size::{fit_menu, CardEdge, CardSize, SETTINGS_KEPT};
use super::preview_highlight::PreviewHighlight;
use super::radio_cards::RadioCards;
use super::SettingsPage;
use crate::height_handle::{self, HeightTarget};
use crate::i18n::message_id;
use crate::icons::{self, Icon};
use crate::resizer_control::ResizerControl;
use crate::scaled_bin::{scaled, ScaledBin};
use crate::window::{right_click_menu_preview, MenuArrangement, PreviewSubject};

/// The glyphs of the card's header and of the sample item.
const GLYPH: i32 = 16;
/// The header's chevron and the pill's mark.
const SMALL_GLYPH: i32 = 12;

/// The tallest menu that shows whole on a screen 768 pixels tall, in
/// pixels: a taller one scrolls there.
const TALLEST_ON_A_SMALL_SCREEN: i32 = 720;

/// One thing the preview shows the menu for.
struct Subject {
    kind: PreviewSubject,
    /// The switcher's option.
    option: &'static str,
    /// The sample item, and its icon.
    item: &'static str,
    icon: Icon,
    /// The menu's name for a screen reader.
    menu: &'static str,
    /// The line under "Preview" on the closed card.
    summary: &'static str,
}

const SUBJECTS: [Subject; 4] = [
    Subject {
        kind: PreviewSubject::File,
        option: message_id("File"),
        item: message_id("Packing list.docx"),
        icon: Icon::DocumentColor20,
        menu: message_id("Right-click menu of a file"),
        summary: message_id("{style}, file menu"),
    },
    Subject {
        kind: PreviewSubject::Folder,
        option: message_id("Folder"),
        item: message_id("Trips 2026"),
        icon: Icon::FileFolder,
        menu: message_id("Right-click menu of a folder"),
        summary: message_id("{style}, folder menu"),
    },
    Subject {
        kind: PreviewSubject::EmptySpace,
        option: message_id("Empty space"),
        item: message_id("Empty space in Trips 2026"),
        icon: Icon::RectangleLandscape,
        menu: message_id("Right-click menu of empty space"),
        summary: message_id("{style}, empty space menu"),
    },
    Subject {
        kind: PreviewSubject::Drive,
        option: message_id("Drive"),
        item: message_id("USB stick (E:)"),
        icon: Icon::HardDrive,
        menu: message_id("Right-click menu of a drive"),
        summary: message_id("{style}, drive menu"),
    },
];

/// The subject shown first: a folder, as the mockup shows.
const FIRST_SUBJECT: usize = 1;

/// The menu style's name on the closed card, as its segment says it.
fn style_name(preferences: &Preferences) -> String {
    gettext(super::menu_style::style_label(MenuArrangement::chosen(
        preferences,
    )))
}

/// The preview and the two places it can be in.
#[derive(Debug, Clone)]
pub(super) struct MenuPreview {
    /// The switcher, the sample item, the menu and what is said of it.
    pub(super) body: gtk::Box,
    /// The column beside the settings, which scrolls on its own in a short
    /// window.
    pub(super) column: gtk::ScrolledWindow,
    /// Where the body goes in the column.
    column_slot: gtk::Box,
    /// The card above the settings.
    pub(super) card: gtk::Box,
    /// The card's header, which opens and closes it.
    pub(super) header: gtk::Button,
    /// The card's chevron.
    chevron: gtk::Image,
    /// What the open card shows under its header, scrolling on its own.
    pub(super) contents: gtk::ScrolledWindow,
    /// Where the body goes in the card.
    card_slot: gtk::Box,
    /// The menu, drawn smaller in a shorter card.
    scaled: ScaledBin,
    /// The card's lower edge, which makes it shorter or taller.
    edge: ResizerControl,
    /// The card's sizes and the menu height the user chose.
    size: Rc<CardSize>,
}

impl MenuPreview {
    /// The preview, drawn again whenever the preferences change, with
    /// what `highlight` says highlighted.
    pub(super) fn new(page: &SettingsPage, highlight: &PreviewHighlight) -> Self {
        let summary = parts::wrapped_label("", "setting-description");
        let (body, scaled) = preview_body(page, &summary, highlight);
        let (column, column_slot) = preview_column();
        let chevron = icons::image(Icon::ChevronDown16, SMALL_GLYPH);
        let header = card_header(&summary, &chevron);
        let card_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let inside = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["menu-preview-inside"])
            .build();
        inside.append(&card_slot);
        inside.append(&note(
            "Hover to look; nothing runs. The list below is the same menu for keyboards and screen readers.",
        ));
        let contents = gtk::ScrolledWindow::builder()
            .propagate_natural_height(true)
            .vexpand(true)
            .child(&inside)
            .build();
        let frame = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .overflow(gtk::Overflow::Hidden)
            .vexpand(true)
            .css_classes(["menu-preview-card"])
            .build();
        frame.append(&header);
        frame.append(&contents);
        let edge = ResizerControl::new(&gettext("Resize preview"));
        edge.set_valign(gtk::Align::End);
        edge.set_focusable(true);
        edge.add_css_class("menu-preview-handle");
        let framed = gtk::Overlay::builder().child(&frame).build();
        framed.add_overlay(&edge);
        // The page's colour around the card hides the settings that scroll
        // under it.
        let card = gtk::Box::builder()
            .css_classes(["menu-preview-band"])
            .orientation(gtk::Orientation::Vertical)
            .build();
        card.append(&framed);
        let size = Rc::new(CardSize::default());
        let card_edge = CardEdge {
            size: Rc::clone(&size),
            scaled: scaled.downgrade(),
            card: card.downgrade(),
            handle: edge.downgrade(),
            page: page.downgrade(),
        };
        height_handle::install(&edge, page, &(Rc::new(card_edge.clone()) as Rc<dyn HeightTarget>));
        page.follow_preferences(glib::clone!(
            #[weak]
            edge,
            #[strong]
            size,
            move |preferences| {
                if size.follow(preferences.menu_preview_height, &edge) {
                    card_edge.announce();
                    if let Some(card) = card_edge.card.upgrade() {
                        card.queue_resize();
                    }
                }
            }
        ));
        let preview = Self {
            body,
            column,
            column_slot,
            card,
            header: header.clone(),
            chevron,
            contents,
            card_slot,
            scaled,
            edge,
            size,
        };
        preview.set_open(false);
        header.connect_clicked(glib::clone!(
            #[strong]
            preview,
            move |_| preview.set_open(!preview.is_open())
        ));
        preview
    }

    /// Puts the preview into the column, or into the card.
    pub(super) fn show_in_column(&self, in_column: bool) {
        let slot = if in_column {
            &self.column_slot
        } else {
            &self.card_slot
        };
        if self.body.parent().as_ref() == Some(slot.upcast_ref()) {
            return;
        }
        if let Some(parent) = self.body.parent().and_downcast::<gtk::Box>() {
            parent.remove(&self.body);
        }
        slot.append(&self.body);
    }

    /// Whether the card shows the menu.
    pub(super) fn is_open(&self) -> bool {
        self.contents.get_visible()
    }

    /// Opens or closes the card.
    pub(super) fn set_open(&self, open: bool) {
        self.contents.set_visible(open);
        self.edge.set_visible(open);
        let glyph = if open {
            Icon::ChevronUp16
        } else {
            Icon::ChevronDown16
        };
        icons::set_icon(&self.chevron, glyph, SMALL_GLYPH);
        self.header
            .update_state(&[gtk::accessible::State::Expanded(Some(open))]);
    }
}

impl MenuPreview {
    /// The menu's scale and the card's height in a page `page_height`
    /// pixels tall, the card `width` wide: the whole menu at its own size,
    /// or as the user or a low window draws it smaller.
    pub(super) fn card_fit(&self, width: i32, page_height: i32) -> (f64, i32) {
        let (minimum, natural, ..) = self.card.measure(gtk::Orientation::Vertical, width);
        if !self.is_open() {
            return (self.scaled.scale(), natural.max(minimum));
        }
        let menu = self
            .scaled
            .first_child()
            .map_or(0, |menu| menu.measure(gtk::Orientation::Vertical, -1).1);
        let rest = natural - scaled(menu, self.scaled.scale());
        let room = (page_height > 0).then(|| (page_height - SETTINGS_KEPT).max(minimum));
        self.size.remember_layout(rest, room);
        let (scale, height) = fit_menu(menu, rest, self.size.own(), room);
        (scale, height.max(minimum))
    }

    /// The menu's scale now.
    pub(super) fn menu_scale(&self) -> f64 {
        self.scaled.scale()
    }

    /// Draws the menu at `scale` of its size: smaller in a short card, at
    /// its own size in the column.
    pub(super) fn set_menu_scale(&self, scale: f64) {
        self.scaled.set_scale(scale);
    }

    /// The drawn menu, without the switcher's drop-down, for tests.
    #[cfg(test)]
    pub(super) fn picture(&self) -> gtk::Widget {
        self.scaled.clone().upcast()
    }

    /// The card's lower edge, for tests.
    #[cfg(test)]
    pub(super) fn edge(&self) -> &ResizerControl {
        &self.edge
    }
}

/// A muted line of the preview.
fn note(text: &str) -> gtk::Label {
    parts::wrapped_label(&gettext(text), "setting-description")
}

/// The column beside the settings, and where the preview goes in it.
fn preview_column() -> (gtk::ScrolledWindow, gtk::Box) {
    let title = gtk::Label::builder()
        .label(gettext("Preview"))
        .xalign(0.0)
        .accessible_role(gtk::AccessibleRole::Heading)
        .css_classes(["menu-preview-title"])
        .build();
    let slot = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["menu-preview-slot"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["menu-preview-inside"])
        .build();
    content.append(&title);
    content.append(&note(
        "Your menu, drawn from these settings. Hover to look; nothing runs.",
    ));
    content.append(&slot);
    content.append(&note(
        "The list on the left is the same menu for keyboards and screen readers. This picture stays in \
         place while the settings scroll.",
    ));
    let column = gtk::ScrolledWindow::builder()
        .css_classes(["menu-preview-column"])
        .child(&content)
        .build();
    (column, slot)
}

/// The card's header, one button: a menu glyph, "Preview" over the
/// `summary` line, and the `chevron`.
fn card_header(summary: &gtk::Label, chevron: &gtk::Image) -> gtk::Button {
    let title = parts::wrapped_label(&gettext("Preview"), "menu-preview-name");
    let texts = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    texts.append(&title);
    texts.append(summary);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.append(&icons::image(Icon::AppsListDetail, GLYPH));
    content.append(&texts);
    content.append(chevron);
    let header = gtk::Button::builder()
        .child(&content)
        .css_classes(["menu-preview-header"])
        .build();
    header.update_relation(&[
        gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()]),
        gtk::accessible::Relation::DescribedBy(&[summary.upcast_ref()]),
    ]);
    header
}

/// The switcher of what the menu is for, the sample item, the menu's
/// number of rows and whether it fits a small screen, and the menu;
/// `summary` says in a line what it shows, and `highlight` highlights in
/// it what a setting places.
fn preview_body(
    page: &SettingsPage,
    summary: &gtk::Label,
    highlight: &PreviewHighlight,
) -> (gtk::Box, ScaledBin) {
    let ask = note("Show the menu for");
    let options = SUBJECTS.map(|subject| gettext(subject.option));
    let switcher = RadioCards::segments(&options);
    switcher.add_css_class("menu-preview-switcher");
    switcher.update_relation(&[gtk::accessible::Relation::LabelledBy(&[ask.upcast_ref()])]);
    let item_icon = icons::image(SUBJECTS[FIRST_SUBJECT].icon, GLYPH);
    let item_name = parts::wrapped_label("", "menu-preview-item");
    let item = gtk::Box::builder()
        .spacing(8)
        .css_classes(["menu-preview-sample"])
        .build();
    item.append(&item_icon);
    item.append(&item_name);
    let count = parts::wrapped_label("", "menu-preview-count");
    let fit = FitPill::new();
    let picture = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let scaled = ScaledBin::new(&picture);
    // The room for the menu's shadow stays outside the scaling, so the
    // menu's edge stays in line with the text above it at every scale.
    let room = gtk::Box::builder().css_classes(["menu-preview-picture"]).build();
    room.append(&scaled);
    // A menu wider than a very narrow page scrolls sideways alone, and
    // takes no keyboard, as the picture takes none. Not `focusable(false)`:
    // GTK's scrolled window would still claim Tab, and go nowhere.
    let sideways = gtk::ScrolledWindow::builder()
        .can_focus(false)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .css_classes(["menu-preview-sideways"])
        .child(&room)
        .build();

    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&ask);
    body.append(&switcher);
    body.append(&item);
    body.append(&count);
    body.append(&fit.pill);
    body.append(&sideways);

    let chosen = Rc::new(Cell::new(FIRST_SUBJECT));
    let measure = glib::clone!(
        #[weak]
        picture,
        #[strong]
        fit,
        move || {
            let menu = picture.first_child();
            let height = menu.map_or(0, |menu| menu.measure(gtk::Orientation::Vertical, -1).1);
            fit.show(height <= TALLEST_ON_A_SMALL_SCREEN);
        }
    );
    let draw = glib::clone!(
        #[weak]
        picture,
        #[weak]
        summary,
        #[strong]
        chosen,
        #[strong]
        measure,
        #[strong]
        highlight,
        move |preferences: &Preferences| {
            let subject = &SUBJECTS[chosen.get()];
            while let Some(child) = picture.first_child() {
                picture.remove(&child);
            }
            let drawn = right_click_menu_preview(preferences, subject.kind, &gettext(subject.menu));
            picture.append(&drawn.menu.picture);
            highlight.show_in(drawn.menu);
            icons::set_icon(&item_icon, subject.icon, GLYPH);
            item_name.set_text(&gettext(subject.item));
            count.set_text(&rows_text(drawn.rows, drawn.has_strip));
            summary.set_text(&ox_core::i18n::format_message(
                subject.summary,
                &[("style", &style_name(preferences))],
            ));
            measure();
        }
    );
    // The skin's sizes are known once the preview shows.
    body.connect_map(move |_| measure());
    switcher.set_selected(position_u32(FIRST_SUBJECT));
    switcher.connect_selected_notify(glib::clone!(
        #[weak]
        page,
        #[strong]
        draw,
        move |switcher| {
            chosen.set(switcher.selected() as usize);
            draw(&page.context().settings_data().preferences);
        }
    ));
    page.follow_preferences(draw);
    (body, scaled)
}

/// "16 rows and the icon row".
fn rows_text(rows: usize, has_strip: bool) -> String {
    let count = rows as u64;
    let text = if has_strip {
        ox_core::i18n::ngettext(
            "{count} row and the icon row",
            "{count} rows and the icon row",
            count,
        )
    } else {
        ox_core::i18n::ngettext("{count} row", "{count} rows", count)
    };
    text.replace("{count}", &rows.to_string())
}

/// Whether the menu shows whole on a small screen, in a pill.
#[derive(Debug, Clone)]
struct FitPill {
    pill: gtk::Box,
    mark: gtk::Image,
    text: gtk::Label,
}

impl FitPill {
    fn new() -> Self {
        let mark = icons::image(Icon::Checkmark, SMALL_GLYPH);
        let text = gtk::Label::builder().wrap(true).xalign(0.0).build();
        let pill = gtk::Box::builder()
            .spacing(6)
            .halign(gtk::Align::Start)
            .css_classes(["settings-pill", "menu-preview-fit"])
            .build();
        pill.append(&mark);
        pill.append(&text);
        Self { pill, mark, text }
    }

    fn show(&self, fits: bool) {
        let (glyph, text) = if fits {
            (Icon::Checkmark, message_id("Fits a 768 px tall screen"))
        } else {
            (Icon::Info, message_id("Scrolls on a 768 px tall screen"))
        };
        icons::set_icon(&self.mark, glyph, SMALL_GLYPH);
        self.text.set_text(&gettext(text));
        if fits {
            self.pill.remove_css_class("caution");
        } else {
            self.pill.add_css_class("caution");
        }
    }
}
