// SPDX-License-Identifier: AGPL-3.0-only
//! The controls under a preview (#40, #43): one bar that Quick preview
//! shows under the file, docked in the card and floating in Fill window.
//! The kind of file shown ([`Tools`]) and a small state feed it; it knows
//! nothing of where it is shown. Each control is 40 px, its plate 32, its
//! glyph 20 (a chevron 16), as `native/docs/ui-spec.md` has it.
//!
//! * A picture: its size, − / level ▾ / + and Fit ⇄ 1:1. A small picture
//!   opens at its own size; Fit enlarges it to the room (at most 4×).
//! * A document's pages (a PDF, or an office document drawn as one):
//!   ˄ [n] of m ˅, Two pages, − / level ▾ / + and Fit width ⇄ Fit page.
//! * Text and code: its lines, − / level ▾ / + and Wrap lines.
//! * A recording: ±10 s and Play, the position with the time played and
//!   left, Volume, a video's 1:1 ⇄ Fit and "…" ([`media`]). In Fill
//!   window the position goes on a row of its own above, with Play and
//!   ±10 s in the middle.
//! * ‹ "n of m" › at the right end: the steps through the files.
//!
//! A rule stands between any two groups, also before ‹ (owner,
//! 2026-12-21). The filmstrip's toggle is in the title bar, not here, as
//! it is about Quick preview's own layout (owner, 2026-12-21).
//!
//! The zoom controls only call the [`Zoom`]s they follow (VIEW-078,
//! [`super::preview_zoom`]), and show while one of them zooms what the
//! bar's kind of file shows: hidden with zooming off in Settings, as in
//! Pure Windows mode. Narrower bars drop the caption and the counter's
//! words and move ±10 s into "…" (below 720 px), then fold the times into
//! "…" too (below 480 px).
//!
//! The bar is one toolbar: its buttons are one Tab stop, ← → Home and End
//! go between them (§7); the position and the page field are Tab stops of
//! their own.

mod fit;
mod media;
mod pane_media;

#[cfg(test)]
pub(in crate::window) use fit::face_of;
pub(in crate::window) use fit::FitAction;
pub(super) use pane_media::PaneMediaBar;
#[cfg(test)]
pub(super) use pane_media::PaneMediaShown;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use ox_core::i18n::{format_message, gettext};

use super::menu_popover::{ItemCheck, MenuEntry, MenuItem, MenuPopover};
use super::preview_zoom::{percent_text, Zoom, ZoomKind};
use super::window_action::WindowAction;
use crate::icons::{self, Icon};

pub(super) use media::{clock_text, SKIP as SKIP_BY};

/// The glyphs of the panes' buttons, and of every chevron.
pub(super) const GLYPH: i32 = 16;

/// Told of Two pages and Fit page, as they change.
type LayoutChanged = Rc<dyn Fn(bool, bool)>;

/// Told whether a table's columns share the room's width.
type TableFitChanged = Rc<dyn Fn(bool)>;

/// Told of a move of the pages' buttons or field.
type PageMoved = Rc<dyn Fn(PageMove)>;

/// Told when "Copy picture" is chosen.
type CopyPicture = Rc<dyn Fn()>;

/// The glyphs of the bar's buttons, a chevron's aside.
const BAR_GLYPH: i32 = 20;

/// The least size of each control, a pointer's target.
const TARGET: i32 = 40;

/// The panes' smaller targets, in their pill and their media bar (owner,
/// 2026-12-21).
pub(super) const PANE_TARGET: i32 = 24;

/// The narrowest bar that shows ±10 s and the counter's words, and the
/// narrowest that shows the times and the caption (§3.2).
const WIDE: i32 = 720;
const MEDIUM: i32 = 480;

/// How close two zoom levels are to be the same.
const SAME: f64 = 0.01;

/// The class of a row of a small menu that has a divider above it.
pub(super) const AFTER_DIVIDER: &str = "after-divider";

/// The class of a slider while a click, not Tab, has brought it the
/// keyboard: the card's keys are not its own then.
pub(super) const CLICKED: &str = "clicked";

/// The classes of a small popup of the enlarged preview: the volume
/// flyout, "…" and "Open with". They draw it as the app's menus are drawn
/// (resources/skin/menus.css): a 3 px frame and compact rows of 28 px at
/// 100 % text with 12 px at the sides, and, as a compact submenu is, no
/// least width, only as wide as its longest row (`theme/fonts.rs`).
pub(super) const SMALL_MENU_CLASSES: [&str; 3] = ["ox-menu", "compact", "submenu"];

/// Which controls the bar shows, by the kind of file shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tools {
    /// None of the file's own: a folder, an archive, a font.
    None,
    Table,
    Picture,
    Document,
    Text,
    /// Audio.
    Media,
    Video,
}

impl Tools {
    /// What a zoom zooms for these controls.
    fn zoom_kind(self) -> Option<ZoomKind> {
        match self {
            Tools::Picture => Some(ZoomKind::Picture),
            Tools::Document => Some(ZoomKind::Pages),
            Tools::Text => Some(ZoomKind::Text),
            Tools::None | Tools::Table | Tools::Media | Tools::Video => None,
        }
    }

    /// Whether a recording shows.
    pub(super) fn plays(self) -> bool {
        matches!(self, Tools::Media | Tools::Video)
    }
}

/// How wide the bar is (§3.2): it drops controls as it narrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) enum Band {
    Small,
    Medium,
    #[default]
    Large,
}

impl Band {
    /// The band of a bar `width` pixels wide.
    pub(super) fn of_width(width: i32) -> Self {
        if width >= WIDE {
            Band::Large
        } else if width >= MEDIUM {
            Band::Medium
        } else {
            Band::Small
        }
    }
}

/// A move of the pages' buttons or field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PageMove {
    /// Back (negative) or on that many pages from the first in view.
    By(i32),
    /// To the page at this index, from 0.
    To(usize),
}

/// What the level menu chooses (the `quick-preview-level` action's
/// target).
const FIT: &str = "fit";
const ACTUAL: &str = "actual";
const FIT_WIDTH: &str = "fit-width";
const FIT_PAGE: &str = "fit-page";

/// The zoom controls and what they follow.
struct ZoomControls {
    /// − / level / +.
    group: gtk::Box,
    zoom_out: gtk::Button,
    level: gtk::MenuButton,
    level_label: gtk::Label,
    zoom_in: gtk::Button,
    /// Fit ⇄ 1:1 (a picture), Fit width ⇄ Fit page (pages), Fit contents ⇄
    /// Fit window (a table), and the rule between them and the zoom.
    fit_group: gtk::Box,
    fit_rule: gtk::Separator,
    fit: gtk::Button,
    /// The kind of file shown.
    tools: Cell<Tools>,
    /// The file shown is loading (#77).
    waiting: Cell<bool>,
    /// The zooms that may zoom what is shown.
    zooms: RefCell<Vec<Zoom>>,
    /// The picture's width as its file has it, for 1:1.
    natural_width: Cell<Option<f64>>,
    /// Pages are fitted to their height, not their width: kept across
    /// files, as Two pages is (owner, 2026-12-20).
    fit_page: Cell<bool>,
    /// Two pages side by side.
    two_pages: gtk::ToggleButton,
    /// Told when Two pages or Fit page changes.
    layout_changed: RefCell<Option<LayoutChanged>>,
    /// A table's columns share the room's width: kept across files, as Fit
    /// page is (owner, 2026-12-22); and who is told when it changes.
    table_fits_window: Cell<bool>,
    table_fit_changed: RefCell<Option<TableFitChanged>>,
}

impl std::fmt::Debug for ZoomControls {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ZoomControls")
            .field("tools", &self.tools)
            .field("fit_page", &self.fit_page)
            .finish_non_exhaustive()
    }
}

impl ZoomControls {
    /// − / level / + after `zoom_rule`, and a document's Two pages and the
    /// fit, nothing shown zoomed yet.
    fn new(zoom_rule: &gtk::Separator) -> Rc<Self> {
        let zoom_out = icon_button(Icon::Subtract, BAR_GLYPH, &gettext("Zoom out (Ctrl+Minus)"));
        let level_label = gtk::Label::new(Some(&percent_text(1.0)));
        let level = gtk::MenuButton::builder()
            .child(&super::drop_down_content(&level_label))
            .width_request(64)
            .height_request(TARGET)
            .valign(gtk::Align::Center)
            .direction(gtk::ArrowType::Up)
            .popover(&MenuPopover::new(Vec::new()))
            .css_classes(["flat", "preview-tool", "preview-level"])
            .build();
        let zoom_in = icon_button(Icon::Add, BAR_GLYPH, &gettext("Zoom in (Ctrl+Plus)"));
        let zoom_group = group(&[
            zoom_rule.upcast_ref(),
            zoom_out.upcast_ref(),
            level.upcast_ref(),
            zoom_in.upcast_ref(),
        ]);
        let fit = text_button("1:1", "");
        FitAction::ActualSize.show_on(&fit, BAR_GLYPH);
        let two_pages = icon_toggle(Icon::BookOpen, &gettext("Two pages"));
        // A document's Two pages comes before its fit (V1).
        let fit_rule = rule();
        let fit_group = group(&[fit_rule.upcast_ref(), two_pages.upcast_ref(), fit.upcast_ref()]);
        Rc::new(Self {
            group: zoom_group,
            zoom_out,
            level,
            level_label,
            zoom_in,
            fit_group,
            fit_rule,
            fit,
            tools: Cell::new(Tools::None),
            waiting: Cell::new(false),
            zooms: RefCell::default(),
            natural_width: Cell::new(None),
            fit_page: Cell::new(false),
            two_pages,
            layout_changed: RefCell::default(),
            table_fits_window: Cell::new(false),
            table_fit_changed: RefCell::default(),
        })
    }

    /// The zoom that zooms what the bar's kind of file shows, if any.
    fn active(&self) -> Option<Zoom> {
        let kind = self.tools.get().zoom_kind()?;
        self.zooms
            .borrow()
            .iter()
            .find(|zoom| zoom.applies() && zoom.kind() == Some(kind))
            .cloned()
    }

    /// The level a picture shows at its own size, once known.
    fn actual_level(&self, zoom: &Zoom) -> Option<f64> {
        self.natural_width
            .get()
            .and_then(|width| zoom.actual_size_level(width))
            .filter(|level| *level > 0.0)
    }

    /// Whether a picture shows fitted: as large as the room allows, a
    /// small one enlarged to it; also until it is laid out.
    fn picture_fits(zoom: &Zoom) -> bool {
        zoom.fill_level()
            .is_none_or(|fill| (zoom.level() - fill).abs() < SAME)
    }

    /// The level's words: "Fit", "Fit width", "Fit page" or "150 %".
    fn level_text(&self, zoom: &Zoom) -> String {
        let level = zoom.level();
        match zoom.kind() {
            Some(ZoomKind::Picture) if Self::picture_fits(zoom) => gettext("Fit"),
            // Said of the picture's own size, as viewers say it.
            Some(ZoomKind::Picture) => {
                percent_text(self.actual_level(zoom).map_or(level, |actual| level / actual))
            }
            Some(ZoomKind::Pages) if (level - 1.0).abs() < SAME => Self::fit_name(self.fit_page.get()),
            _ => percent_text(level),
        }
    }

    /// "Fit page" or "Fit width".
    fn fit_name(page: bool) -> String {
        if page {
            gettext("Fit page")
        } else {
            gettext("Fit width")
        }
    }

    /// The tips of − and + for `kind`, and the level's words, `text`.
    fn show_level(&self, kind: ZoomKind, text: &str) {
        let (out_tip, in_tip) = if kind == ZoomKind::Text {
            (
                gettext("Smaller text (Ctrl+Minus)"),
                gettext("Larger text (Ctrl+Plus)"),
            )
        } else {
            (gettext("Zoom out (Ctrl+Minus)"), gettext("Zoom in (Ctrl+Plus)"))
        };
        set_tip(&self.zoom_out, &out_tip);
        set_tip(&self.zoom_in, &in_tip);
        if self.level_label.label() != text {
            self.level_label.set_label(text);
            let name = format_message("Zoom level, {level}", &[("level", text)]);
            crate::accessible_names::name_menu_button(&self.level, &name);
        }
    }

    /// The level's words a file of `kind` starts at: "Fit", "Fit width"
    /// or "Fit page", or "100 %".
    fn first_level_text(&self, kind: ZoomKind) -> String {
        match kind {
            ZoomKind::Picture => gettext("Fit"),
            ZoomKind::Pages => Self::fit_name(self.fit_page.get()),
            ZoomKind::Text => percent_text(1.0),
        }
    }

    /// Shows the controls of the zoom that applies, its level and what
    /// Fit does next; while the file loads, those of its kind at their
    /// first level, if zooming is on (#77).
    fn refresh(&self) {
        let active = self.active();
        let unread = self
            .tools
            .get()
            .zoom_kind()
            .filter(|_| active.is_none() && self.waiting.get())
            .filter(|_| self.zooms.borrow().iter().any(Zoom::is_enabled));
        let kind = active.as_ref().and_then(Zoom::kind).or(unread);
        self.group.set_visible(kind.is_some());
        self.fit_rule.set_visible(kind.is_some());
        let is_table = self.tools.get() == Tools::Table;
        self.fit_group
            .set_visible(is_table || matches!(kind, Some(ZoomKind::Picture | ZoomKind::Pages)));
        if is_table {
            let action = if self.table_fits_window.get() {
                FitAction::Contents
            } else {
                FitAction::Window
            };
            action.show_on(&self.fit, BAR_GLYPH);
            self.fit.set_sensitive(true);
            return;
        }
        let Some(zoom) = active else {
            if let Some(kind) = unread {
                self.show_level(kind, &self.first_level_text(kind));
                let action = match kind {
                    ZoomKind::Picture => FitAction::ActualSize,
                    _ if self.fit_page.get() => FitAction::Width { wide: false },
                    _ => FitAction::Page { wide: false },
                };
                action.show_on(&self.fit, BAR_GLYPH);
            }
            return;
        };
        enable_zoom_out(&self.zoom_out, &self.zoom_in, zoom.can_zoom_out());
        let text = self.level_text(&zoom);
        // The badge over the preview says the same.
        if self.group.is_mapped() {
            zoom.say_in_badges(&text);
        }
        self.show_level(kind.unwrap_or(ZoomKind::Picture), &text);
        let action = match kind {
            Some(ZoomKind::Picture) if Self::picture_fits(&zoom) => FitAction::ActualSize,
            Some(ZoomKind::Picture) => FitAction::Whole {
                fills_height: zoom.fit_fills_height(),
            },
            // Fitted, it turns to the other fit; zoomed, back to this one.
            _ if self.fit_page.get() != ((zoom.level() - 1.0).abs() < SAME) => FitAction::Page {
                wide: zoom.pages_are_wide(),
            },
            _ => FitAction::Width {
                wide: zoom.pages_are_wide(),
            },
        };
        action.show_on(&self.fit, BAR_GLYPH);
        self.fit
            .set_sensitive(action != FitAction::ActualSize || self.natural_width.get().is_some());
    }

    /// Fit, as the Fit button does: a picture fitted goes to its own size
    /// and back; pages and a table as [`Self::fit_key`].
    fn fit_pressed(&self) {
        let picture_fits = self
            .active()
            .is_some_and(|zoom| zoom.kind() == Some(ZoomKind::Picture) && Self::picture_fits(&zoom));
        if picture_fits {
            self.actual_size();
        } else {
            self.fit_key();
        }
    }

    /// Ctrl+0: a picture fitted (a small one enlarged to the room); pages
    /// zoomed back to their fit, or fitted turned to the other fit (Fit
    /// width ⇄ Fit page, as Edge does); a text at its own size; a table's
    /// columns turned to their other fit. Whether anything is zoomable.
    fn fit_key(&self) -> bool {
        if self.tools.get() == Tools::Table {
            self.set_table_fits_window(!self.table_fits_window.get());
            return true;
        }
        let Some(zoom) = self.active() else {
            return false;
        };
        match zoom.kind() {
            Some(ZoomKind::Picture) => {
                zoom.set_level(zoom.fill_level().unwrap_or(1.0));
            }
            Some(ZoomKind::Pages) if (zoom.level() - 1.0).abs() < SAME => {
                self.set_fit_page(!self.fit_page.get());
            }
            _ => {
                zoom.fit();
            }
        }
        self.refresh();
        true
    }

    /// Ctrl+1: a picture at its own size, a text at its own. Whether
    /// anything is zoomable.
    fn actual_size(&self) -> bool {
        let Some(zoom) = self.active() else {
            return false;
        };
        match zoom.kind() {
            Some(ZoomKind::Picture) => {
                if let Some(width) = self.natural_width.get() {
                    zoom.actual_size(width);
                }
            }
            Some(ZoomKind::Text) => {
                zoom.fit();
            }
            _ => return false,
        }
        self.refresh();
        true
    }

    /// Fits pages to their height (`page`) or their width, at the fitted
    /// level.
    fn set_fit_page(&self, page: bool) {
        self.fit_page.set(page);
        if let Some(zoom) = self.active() {
            zoom.set_level(1.0);
        }
        self.tell_layout();
        self.refresh();
    }

    /// Has a table's columns share the room's width, or be as wide as
    /// their contents, and tells the card.
    fn set_table_fits_window(&self, fits: bool) {
        if self.table_fits_window.replace(fits) == fits {
            return;
        }
        self.refresh();
        let changed = self.table_fit_changed.borrow().clone();
        if let Some(changed) = changed {
            changed(fits);
        }
    }

    /// Tells the card the pages' layout.
    fn tell_layout(&self) {
        let changed = self.layout_changed.borrow().clone();
        if let Some(changed) = changed {
            changed(self.two_pages.is_active(), self.fit_page.get());
        }
    }

    /// Zooms as the level menu's `value` says.
    fn choose(&self, value: &str) {
        let Some(zoom) = self.active() else {
            return;
        };
        match value {
            FIT => {
                zoom.set_level(zoom.fill_level().unwrap_or(1.0));
            }
            ACTUAL => {
                self.actual_size();
            }
            FIT_WIDTH | FIT_PAGE => self.set_fit_page(value == FIT_PAGE),
            number => {
                let Ok(level) = number.parse::<f64>() else {
                    return;
                };
                // A picture's percentages are of its own size.
                let base = if zoom.kind() == Some(ZoomKind::Picture) {
                    self.actual_level(&zoom).unwrap_or(1.0)
                } else {
                    1.0
                };
                zoom.set_level(level * base);
            }
        }
        self.refresh();
    }

    /// The level menu's items, the current one checked (§3.4).
    fn menu(&self) -> Vec<MenuEntry> {
        let Some(zoom) = self.active() else {
            return Vec::new();
        };
        let level = zoom.level();
        let item = |label: String, value: &str, current: bool, key: Option<&'static str>| {
            let item =
                MenuItem::with_text_target(&label, Icon::Checkmark, WindowAction::QuickPreviewLevel, value)
                    .without_glyph();
            let item = match key {
                Some(key) => item.with_shortcut(key),
                None => item,
            };
            MenuEntry::Item(MenuItem {
                check: ItemCheck::Fixed(current),
                ..item
            })
        };
        let percent_item = |share: f64, base: f64, key: Option<&'static str>| {
            item(
                percent_text(share),
                &share.to_string(),
                (level - share * base).abs() < SAME,
                key,
            )
        };
        match zoom.kind() {
            Some(ZoomKind::Picture) => {
                let actual = self.actual_level(&zoom);
                let fits = Self::picture_fits(&zoom);
                let mut entries = vec![
                    item(gettext("Fit"), FIT, fits, Some("Ctrl+0")),
                    item(
                        gettext("Actual size"),
                        ACTUAL,
                        !fits && actual.is_some_and(|actual| (level - actual).abs() < SAME),
                        Some("Ctrl+1"),
                    ),
                ];
                if let Some(actual) = actual {
                    entries.extend([2.0, 4.0].map(|share| percent_item(share, actual, None)));
                }
                entries
            }
            Some(ZoomKind::Pages) => {
                let fitted = (level - 1.0).abs() < SAME;
                let page = self.fit_page.get();
                let mut entries = vec![
                    item(Self::fit_name(false), FIT_WIDTH, fitted && !page, Some("Ctrl+0")),
                    item(Self::fit_name(true), FIT_PAGE, fitted && page, None),
                ];
                entries.extend([1.5, 2.0, 3.0, 4.0].map(|share| percent_item(share, 1.0, None)));
                entries
            }
            _ => [0.75, 1.0, 1.25, 1.5, 2.0]
                .map(|share| {
                    let key = ((share - 1.0_f64).abs() < SAME).then_some("Ctrl+0");
                    percent_item(share, 1.0, key)
                })
                .into(),
        }
    }
}

/// A tooltip's words without its key in brackets: the accessible name.
fn without_key(tip: &str) -> String {
    match tip.rfind(" (") {
        Some(at) if tip.ends_with(')') => tip[..at].to_owned(),
        _ => tip.to_owned(),
    }
}

/// Gives `widget` the tooltip `tip`, and its words without the key as its
/// accessible name.
pub(super) fn set_tip(widget: &impl IsA<gtk::Widget>, tip: &str) {
    let widget = widget.as_ref();
    if widget.tooltip_text().as_deref() == Some(tip) {
        return;
    }
    widget.set_tooltip_text(Some(tip));
    widget.update_property(&[gtk::accessible::Property::Label(&without_key(tip))]);
}

/// A flat text button, with the tooltip `tip`.
pub(super) fn text_button(label: &str, tip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .width_request(TARGET)
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "preview-tool", "preview-text-tool"])
        .build();
    set_tip(&button, tip);
    button
}

/// A flat button showing `icon` at `size`, with the tooltip `tip`.
pub(super) fn icon_button(icon: Icon, size: i32, tip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&icons::image(icon, size))
        .width_request(TARGET)
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "preview-tool"])
        .build();
    set_tip(&button, tip);
    button
}

/// A flat toggle showing `icon`, pressed while on, with the tooltip `tip`.
fn icon_toggle(icon: Icon, tip: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .child(&icons::image(icon, BAR_GLYPH))
        .width_request(TARGET)
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "preview-tool"])
        .build();
    set_tip(&button, tip);
    button
}

/// The 1 × 20 px rule between two groups of controls.
pub(super) fn rule() -> gtk::Separator {
    gtk::Separator::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .css_classes(["preview-rule"])
        .build()
}

/// A row of `widgets`.
pub(super) fn group(widgets: &[&gtk::Widget]) -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk::Align::Center)
        .build();
    for widget in widgets {
        row.append(*widget);
    }
    row
}

/// A small popup holding `child`, drawn as the app's menus
/// ([`SMALL_MENU_CLASSES`]); its button says which way it opens.
pub(super) fn small_popup(child: &impl IsA<gtk::Widget>) -> gtk::Popover {
    let popover = gtk::Popover::builder().has_arrow(false).child(child).build();
    for class in SMALL_MENU_CLASSES {
        popover.add_css_class(class);
    }
    popover
}

/// A flat button showing `icon` at `size` whose `popup` opens above it,
/// as every popup of the bar does: a menu button's own direction places
/// its popup, whatever the popup's position says.
fn popup_button(icon: Icon, size: i32, tip: &str, popup: &gtk::Popover) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .child(&icons::image(icon, size))
        .width_request(TARGET)
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .direction(gtk::ArrowType::Up)
        .popover(popup)
        .css_classes(["flat", "preview-tool"])
        .build();
    set_tip(&button, tip);
    button
}

/// "…", a See more button at `size` with its `popup`.
fn more_button(size: i32, popup: &gtk::Popover) -> gtk::MenuButton {
    popup_button(Icon::MoreHorizontal, size, &gettext("See more"), popup)
}

/// A small menu of rows, the look of "Open with" and "…": its list and
/// its popup. No mark or glyph column:
/// the rows' words start at the menu's side (owner, 2026-12-20).
pub(super) fn small_menu() -> (gtk::ListBox, gtk::Popover) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .activate_on_single_click(true)
        .accessible_role(gtk::AccessibleRole::Menu)
        .build();
    // A divider is the header of the row after it, as in the app's
    // menus, so the keyboard never lands on it.
    list.set_header_func(|row, _| {
        let divider = row
            .has_css_class(AFTER_DIVIDER)
            .then(|| gtk::Separator::new(gtk::Orientation::Horizontal));
        row.set_header(divider.as_ref());
    });
    let popover = small_popup(&list);
    (list, popover)
}

/// A row of a [`small_menu`] saying `label`.
pub(super) fn small_menu_row(label: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::builder()
        .child(&gtk::Label::builder().label(label).xalign(0.0).build())
        .accessible_role(gtk::AccessibleRole::MenuItem)
        .build();
    row.update_property(&[gtk::accessible::Property::Label(label)]);
    row
}

/// The bar's right end, in every kind's bar: a rule, then ‹ "n of m" ›.
struct ItemControls {
    items: gtk::Box,
    rule: gtk::Separator,
    previous: gtk::Button,
    position: gtk::Label,
    next: gtk::Button,
}

impl ItemControls {
    /// The steps through the files.
    fn new() -> Self {
        let rule = rule();
        let previous = icon_button(Icon::ChevronLeft16, GLYPH, &gettext("Previous (←)"));
        let position = gtk::Label::builder().css_classes(["preview-position"]).build();
        // As wide as the widest count, so the arrows never move (owner,
        // 2026-12-20).
        let widest = format_message("{n} of {m}", &[("n", "888"), ("m", "888")]);
        position.set_width_chars(i32::try_from(widest.chars().count()).unwrap_or(10));
        let next = icon_button(Icon::ChevronRight16, GLYPH, &gettext("Next (→)"));
        let items = group(&[
            rule.upcast_ref(),
            previous.upcast_ref(),
            position.upcast_ref(),
            next.upcast_ref(),
        ]);
        Self {
            items,
            rule,
            previous,
            position,
            next,
        }
    }
}

/// A picture's "…" with Copy picture, and where its chosen hook goes.
fn picture_more() -> (gtk::Box, Rc<RefCell<Option<CopyPicture>>>) {
    let (menu, popup) = small_menu();
    menu.append(&small_menu_row(&gettext("Copy picture")));
    let more = more_button(BAR_GLYPH, &popup);
    let copy_picture: Rc<RefCell<Option<CopyPicture>>> = Rc::default();
    let copy = Rc::clone(&copy_picture);
    menu.connect_row_activated(move |_, _| {
        popup.popdown();
        let copy = copy.borrow().clone();
        if let Some(copy) = copy {
            copy();
        }
    });
    (group(&[rule().upcast_ref(), more.upcast_ref()]), copy_picture)
}

/// The buttons of `bar` that show, in their order: the toolbar's stops
/// for ← → Home and End. A menu button's own button stands for it.
fn tool_buttons(bar: &gtk::Box) -> Vec<gtk::Button> {
    let bar: &gtk::Widget = bar.upcast_ref();
    let shown = |button: &gtk::Button| {
        let mut widget: gtk::Widget = button.clone().upcast();
        loop {
            if !widget.is_visible() || widget.is::<gtk::Popover>() {
                return false;
            }
            match widget.parent() {
                Some(parent) if &parent == bar => return button.is_sensitive(),
                Some(parent) => widget = parent,
                None => return false,
            }
        }
    };
    super::widget_tree::descendants::<gtk::Button>(bar)
        .into_iter()
        .filter(|button| shown(button))
        .collect()
}

/// Makes `bar` one Tab stop, with ← → Home and End moving between its
/// buttons (§7): Quick preview's bar, the panes' pill and compact bar.
/// [`settle_roving`] keeps the stop as the buttons that show change.
pub(super) fn connect_roving(bar: &gtk::Box) {
    let keys = gtk::EventControllerKey::new();
    let weak = bar.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let held = gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK;
        match weak.upgrade() {
            Some(bar) if !modifiers.intersects(held) && rove_by_key(&bar, key) => {
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        }
    });
    bar.add_controller(keys);
    settle_roving(bar, true);
}

/// Enables − while a step out is left (`can`, #79); at the least level
/// the keyboard and the bar's Tab stop go on to +.
pub(super) fn enable_zoom_out(zoom_out: &gtk::Button, zoom_in: &gtk::Button, can: bool) {
    if !can && zoom_out.is_focusable() {
        zoom_in.set_focusable(true);
        if zoom_out.has_focus() {
            zoom_in.grab_focus();
        }
        zoom_out.set_focusable(false);
    }
    zoom_out.set_sensitive(can);
}

/// Settles `bar`'s Tab stop once the buttons that show change: the one
/// that was, or with `afresh` (other controls for another kind of file)
/// the first.
pub(super) fn settle_roving(bar: &gtk::Box, afresh: bool) {
    let first = afresh.then(|| tool_buttons(bar).into_iter().next()).flatten();
    rove_to(bar, first.as_ref());
}

/// `bar`'s buttons that ← → Home and End go through, and the one of them
/// that is a Tab stop, for tests.
#[cfg(test)]
pub(super) fn tool_stops(bar: &gtk::Box) -> (Vec<gtk::Button>, Vec<gtk::Button>) {
    let stops = super::widget_tree::descendants::<gtk::Button>(bar)
        .into_iter()
        .filter(|button| button.is_focusable() && button.ancestor(gtk::Popover::static_type()).is_none())
        .collect();
    (tool_buttons(bar), stops)
}

/// Keeps one button of `bar` a Tab stop: `to`, else the one that was,
/// else the first.
fn rove_to(bar: &gtk::Box, to: Option<&gtk::Button>) {
    let buttons = tool_buttons(bar);
    let stop = to
        .filter(|to| buttons.contains(to))
        .or_else(|| buttons.iter().find(|button| button.is_focusable()))
        .or_else(|| buttons.first())
        .cloned();
    for button in super::widget_tree::descendants::<gtk::Button>(bar) {
        if button.ancestor(gtk::Popover::static_type()).is_none() {
            button.set_focusable(Some(&button) == stop.as_ref());
        }
    }
}

/// Moves the keyboard between the buttons of `bar` for `key`: ← and →
/// to the one before or after, Home and End to the first and last.
/// Whether `key` was one of those, from one of its buttons.
fn rove_by_key(bar: &gtk::Box, key: gtk::gdk::Key) -> bool {
    use gtk::gdk::Key;
    let buttons = tool_buttons(bar);
    let Some(focus) = bar.root().and_then(|root| root.focus()) else {
        return false;
    };
    let Some(at) = buttons
        .iter()
        .position(|button| button.upcast_ref::<gtk::Widget>() == &focus)
    else {
        return false;
    };
    let last = buttons.len() - 1;
    let to = match key {
        Key::Left | Key::KP_Left => at.saturating_sub(1),
        Key::Right | Key::KP_Right => (at + 1).min(last),
        Key::Home | Key::KP_Home => 0,
        Key::End | Key::KP_End => last,
        _ => return false,
    };
    rove_to(bar, Some(&buttons[to]));
    buttons[to].grab_focus();
    true
}

/// The pages of a document in view: the one at the top, or with Two
/// pages the pair that holds it, 1-2, 3-4, whose odd last stands alone.
/// The bar's and the panes' pill's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PagesInView {
    first: usize,
    last: usize,
    count: usize,
    /// The last page that can be gone to: one laid out
    /// ([`crate::thumbnails::PDF_SHAPE_LIMIT`]).
    reachable: usize,
    /// They are shown two side by side.
    pairs: bool,
}

impl PagesInView {
    /// Page `n` of `m`, from 1, or its pair with `two_pages`.
    pub(super) fn new((n, m): (usize, usize), two_pages: bool) -> Self {
        let first = if two_pages { n - (n + 1) % 2 } else { n };
        let last = if two_pages { (first + 1).min(m) } else { n };
        Self {
            first,
            last,
            count: m,
            reachable: reachable_pages(m),
            pairs: two_pages,
        }
    }

    /// "3", or "3+4" for a pair.
    fn numbers(self) -> String {
        if self.first == self.last {
            self.first.to_string()
        } else {
            format!("{}+{}", self.first, self.last)
        }
    }

    /// The document's widest numbers: its last page's or whole pair's.
    fn widest(self) -> String {
        let pairs = self.pairs && self.count > 1;
        let whole = self.count - usize::from(pairs) * (self.count % 2);
        Self::new((whole, self.count), pairs).numbers()
    }

    /// What screen readers say: "Page 3 of 20", "Pages 3 and 4 of 20".
    pub(super) fn spoken(self) -> String {
        let (first, last, count) = (
            self.first.to_string(),
            self.last.to_string(),
            self.count.to_string(),
        );
        if self.first == self.last {
            format_message("Page {n} of {m}", &[("n", &first), ("m", &count)])
        } else {
            format_message(
                "Pages {first} and {last} of {count}",
                &[("first", &first), ("last", &last), ("count", &count)],
            )
        }
    }

    /// Shows ˄ and ˅ while there is another page to go to, and enables
    /// each while there is one before or after. Whether there is one.
    pub(super) fn show_buttons(self, up: &gtk::Button, down: &gtk::Button) -> bool {
        let (before, after) = (self.first > 1, self.last < self.reachable);
        up.set_sensitive(before);
        down.set_sensitive(after);
        up.set_visible(before || after);
        down.set_visible(before || after);
        before || after
    }
}

/// Of a document of `count` pages, how many can be gone to: those laid
/// out, at most [`crate::thumbnails::PDF_SHAPE_LIMIT`].
pub(super) fn reachable_pages(count: usize) -> usize {
    count.min(usize::try_from(crate::thumbnails::PDF_SHAPE_LIMIT).unwrap_or(usize::MAX))
}

/// A toolbar's accessible name while it shows `tools`: the bar's and the
/// panes' pill's.
pub(super) fn toolbar_name(tools: Tools) -> String {
    match tools {
        Tools::Media | Tools::Video => gettext("Playback controls"),
        Tools::Picture => gettext("Picture controls"),
        Tools::Document => gettext("Page controls"),
        Tools::Text => gettext("Text controls"),
        Tools::Table => gettext("Table controls"),
        Tools::None => gettext("Preview controls"),
    }
}

/// The pages' field: ˄ [n] of m ˅, or plain "n of m" while every page is
/// in view.
#[derive(Debug)]
struct PageField {
    group: gtk::Box,
    up: gtk::Button,
    entry: gtk::Entry,
    /// The pages in view, which the field says unless one is typed.
    numbers: Rc<RefCell<String>>,
    count: gtk::Label,
    down: gtk::Button,
    /// "1 of 1", "1+2 of 2".
    all: gtk::Label,
}

impl PageField {
    fn new() -> Self {
        let up = icon_button(Icon::ChevronUp16, GLYPH, &gettext("Previous page (Page Up)"));
        // As wide as its numbers need ([`Self::show`]).
        let entry = gtk::Entry::builder()
            .width_chars(0)
            .max_width_chars(0)
            .xalign(0.5)
            .input_purpose(gtk::InputPurpose::Digits)
            .valign(gtk::Align::Center)
            .css_classes(["preview-page-entry"])
            .build();
        entry.update_property(&[gtk::accessible::Property::Label(&gettext("Page"))]);
        let count = gtk::Label::builder().css_classes(["preview-page-count"]).build();
        let down = icon_button(Icon::ChevronDown16, GLYPH, &gettext("Next page (Page Down)"));
        // Where the other files' caption starts.
        let all = gtk::Label::builder()
            .margin_start(4)
            .css_classes(["preview-caption"])
            .build();
        let group = group(&[
            up.upcast_ref(),
            entry.upcast_ref(),
            count.upcast_ref(),
            down.upcast_ref(),
            all.upcast_ref(),
        ]);
        let field = Self {
            group,
            up,
            entry,
            numbers: Rc::default(),
            count,
            down,
            all,
        };
        field.show(None);
        field.connect_keyboard();
        field
    }

    /// Has the field's `entry` say `numbers`, selected while the keyboard
    /// is in it, for the next page typed.
    fn say(entry: &gtk::Entry, numbers: &str) {
        entry.set_text(numbers);
        if entry.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN) {
            entry.select_region(0, -1);
        }
    }

    /// Selects the field's words as the keyboard comes, so typing replaces
    /// them, and says the pages in view again once it goes.
    fn connect_keyboard(&self) {
        let keyboard = gtk::EventControllerFocus::new();
        let entry = self.entry.downgrade();
        keyboard.connect_enter(move |_| {
            // Once a click that brought it has put the cursor.
            let entry = entry.clone();
            gtk::glib::idle_add_local_once(move || {
                if let Some(entry) = entry.upgrade() {
                    entry.select_region(0, -1);
                }
            });
        });
        let (entry, numbers) = (self.entry.downgrade(), Rc::clone(&self.numbers));
        keyboard.connect_leave(move |_| {
            if let Some(entry) = entry.upgrade() {
                entry.set_text(&numbers.borrow());
            }
        });
        self.entry.add_controller(keyboard);
    }

    /// Shows the first page of a document still loading (#77): "1", and
    /// room for "of m" until the count is known.
    fn show_loading(&self) {
        self.group.set_visible(true);
        Self::say(&self.entry, "1");
        self.numbers.replace("1".to_owned());
        self.entry.set_visible(true);
        self.up.set_visible(true);
        self.down.set_visible(true);
        self.all.set_visible(false);
        let (width, _) = self
            .count
            .create_pango_layout(Some(&format_message("of {m}", &[("m", "00")])))
            .pixel_size();
        self.count.set_text("");
        self.count.set_visible(true);
        self.count.set_width_request(width);
    }

    /// Shows the pages in view, or nothing while they are not known.
    fn show(&self, pages: Option<PagesInView>) {
        self.group.set_visible(pages.is_some());
        self.count.set_width_request(-1);
        let numbers = pages.map(PagesInView::numbers).unwrap_or_default();
        // Not while the user types a page.
        if self.entry.text() == *self.numbers.borrow() {
            Self::say(&self.entry, &numbers);
        }
        self.numbers.replace(numbers.clone());
        let Some(pages) = pages else {
            return;
        };
        let count = pages.count.to_string();
        let others = pages.show_buttons(&self.up, &self.down);
        self.entry.set_visible(others);
        self.count.set_visible(others);
        self.all.set_visible(!others);
        self.count.set_text(&format_message("of {m}", &[("m", &count)]));
        self.all
            .set_text(&format_message("{n} of {m}", &[("n", &numbers), ("m", &count)]));
        let spoken = pages.spoken();
        self.all
            .update_property(&[gtk::accessible::Property::Label(&spoken)]);
        self.entry
            .update_property(&[gtk::accessible::Property::Description(&spoken)]);
        // So nothing moves from page to page, with a pixel for the cursor.
        if let Some(text) = self.entry.delegate() {
            let (width, _) = text.create_pango_layout(Some(&pages.widest())).pixel_size();
            text.set_width_request(width + 1);
        }
    }
}

/// The bar's widgets.
pub(super) struct PreviewControls {
    /// The bar: in Fill window a recording's position row, then the row.
    bar: gtk::Box,
    seek_row: gtk::Box,
    start: gtk::Box,
    centre: gtk::Box,
    end: gtk::Box,
    /// The picture's size, or the text's lines.
    caption: gtk::Label,
    zoom: Rc<ZoomControls>,
    pages: PageField,
    wrap_group: gtk::Box,
    wrap: gtk::ToggleButton,
    /// Pressed, a Markdown file shows formatted; left of "Wrap lines".
    markdown: gtk::ToggleButton,
    /// Whether Markdown files show formatted: what the user chose, also
    /// while the one shown is too large for it.
    formats_markdown: Rc<Cell<bool>>,
    /// The Markdown toggle is set by the app, not pressed.
    syncing_markdown: Rc<Cell<bool>>,
    /// A picture's "…": Copy picture.
    picture_more: gtk::Box,
    copy_picture: Rc<RefCell<Option<CopyPicture>>>,
    media: Rc<media::MediaControls>,
    /// The rule before the pages' zoom, once they stand before it: the
    /// page field is another group.
    zoom_rule: gtk::Separator,
    /// ‹ "n of m" ›, and the rule before them.
    items: gtk::Box,
    items_rule: gtk::Separator,
    previous: gtk::Button,
    position: gtk::Label,
    next: gtk::Button,
    /// It floats over the preview in Fill window.
    floating: Cell<bool>,
    band: Cell<Band>,
    /// The document's pages in view, once known.
    page: Cell<Option<PagesInView>>,
    /// Told when the pages' buttons or field move.
    page_moved: Rc<RefCell<Option<PageMoved>>>,
}

impl std::fmt::Debug for PreviewControls {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreviewControls")
            .field("tools", &self.zoom.tools)
            .field("floating", &self.floating)
            .field("band", &self.band)
            .finish_non_exhaustive()
    }
}

impl PreviewControls {
    /// The bar, with no controls of a file shown yet.
    pub(super) fn new() -> Self {
        let bar = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["preview-controls"])
            // A toolbar, named for what it controls ([`Self::show_tools`]).
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        bar.update_property(&[gtk::accessible::Property::Label(&toolbar_name(Tools::None))]);
        let seek_row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .visible(false)
            .css_classes(["preview-seek-row"])
            .build();
        let start = group(&[]);
        let centre = group(&[]);
        let end = group(&[]);
        let row = gtk::CenterBox::builder()
            .start_widget(&start)
            .center_widget(&centre)
            .end_widget(&end)
            .build();
        bar.append(&seek_row);
        bar.append(&row);

        let caption = gtk::Label::builder()
            .visible(false)
            .margin_start(4)
            .margin_end(8)
            // The address of a link can be long.
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["preview-caption"])
            .build();

        let zoom_rule = rule();
        zoom_rule.set_visible(false);
        let zoom = ZoomControls::new(&zoom_rule);
        let (picture_more, copy_picture) = picture_more();

        let pages = PageField::new();
        let wrap = icon_toggle(Icon::TextWrap, &gettext("Wrap lines"));
        let markdown = icon_toggle(Icon::Markdown, "");
        markdown.set_visible(false);
        // Its tooltip says what it leads to, its name what being pressed
        // means.
        markdown.update_property(&[gtk::accessible::Property::Label(&gettext("Formatted"))]);
        let wrap_group = group(&[rule().upcast_ref(), markdown.upcast_ref(), wrap.upcast_ref()]);
        let media = media::MediaControls::new(BAR_GLYPH);

        let item_controls = ItemControls::new();
        let controls = Self {
            bar,
            seek_row,
            start,
            centre,
            end,
            caption,
            zoom,
            pages,
            wrap_group,
            wrap,
            markdown,
            formats_markdown: Rc::new(Cell::new(true)),
            syncing_markdown: Rc::default(),
            picture_more,
            copy_picture,
            media,
            zoom_rule,
            items: item_controls.items,
            items_rule: item_controls.rule,
            previous: item_controls.previous,
            position: item_controls.position,
            next: item_controls.next,
            floating: Cell::new(false),
            band: Cell::new(Band::Large),
            page: Cell::default(),
            page_moved: Rc::default(),
        };
        controls.lay_out();
        let zoom = controls.zoom.clone();
        controls.connect_zoom(
            &zoom.zoom_out,
            &zoom.zoom_in,
            &zoom.fit,
            &zoom.level,
            &zoom.two_pages,
        );
        controls.connect_pages();
        // A click leaves the keyboard where it was, so Space and Enter go
        // on doing the card's own job rather than press the button again;
        // Tab still reaches each one.
        for button in super::widget_tree::descendants::<gtk::Button>(&controls.bar) {
            button.set_focus_on_click(false);
        }
        for button in super::widget_tree::descendants::<gtk::MenuButton>(&controls.bar) {
            button.set_focus_on_click(false);
        }
        connect_roving(&controls.bar);
        controls.show_tools(Tools::None, None);
        controls
    }

    /// Has the zoom buttons call the zoom that applies.
    fn connect_zoom(
        &self,
        zoom_out: &gtk::Button,
        zoom_in: &gtk::Button,
        fit: &gtk::Button,
        level: &gtk::MenuButton,
        two_pages: &gtk::ToggleButton,
    ) {
        let press = |button: &gtk::Button, act: fn(&ZoomControls)| {
            let controls = Rc::downgrade(&self.zoom);
            button.connect_clicked(move |_| {
                if let Some(controls) = controls.upgrade() {
                    act(&controls);
                }
            });
        };
        press(zoom_in, |controls| {
            if let Some(zoom) = controls.active() {
                zoom.zoom_in();
            }
        });
        press(zoom_out, |controls| {
            if let Some(zoom) = controls.active() {
                zoom.zoom_out();
            }
        });
        press(fit, ZoomControls::fit_pressed);
        let controls = Rc::downgrade(&self.zoom);
        level.set_create_popup_func(move |button| {
            let Some(controls) = controls.upgrade() else {
                return;
            };
            if let Some(menu) = button.popover().and_downcast::<MenuPopover>() {
                menu.set_entries(controls.menu());
            }
        });
        let controls = Rc::downgrade(&self.zoom);
        two_pages.connect_toggled(move |_| {
            if let Some(controls) = controls.upgrade() {
                controls.tell_layout();
            }
        });
    }

    /// Has the pages' buttons and field move through the pages: ˄ and ˅
    /// a page, or two side by side; Enter in the field to its page.
    fn connect_pages(&self) {
        let two_pages = self.zoom.two_pages.downgrade();
        for (button, back) in [(&self.pages.up, true), (&self.pages.down, false)] {
            let two_pages = two_pages.clone();
            let page_moved = Rc::clone(&self.page_moved);
            button.connect_clicked(move |_| {
                let pair = two_pages.upgrade().is_some_and(|toggle| toggle.is_active());
                let step = if pair { 2 } else { 1 };
                let moved = page_moved.borrow().clone();
                if let Some(moved) = moved {
                    moved(PageMove::By(if back { -step } else { step }));
                }
            });
        }
        let page_moved = Rc::clone(&self.page_moved);
        let numbers = Rc::clone(&self.pages.numbers);
        self.pages.entry.connect_activate(move |entry| {
            // A page's number, or a pair's as the field says it: "3+4".
            let number = entry
                .text()
                .split('+')
                .next()
                .and_then(|number| number.trim().parse::<usize>().ok())
                .filter(|number| *number > 0);
            let moved = page_moved.borrow().clone();
            if let (Some(number), Some(moved)) = (number, moved) {
                moved(PageMove::To(number - 1));
            }
            PageField::say(entry, &numbers.borrow());
        });
    }

    /// Puts each group in its place: docked, one row; floating with a
    /// recording, its position on a row above, Play and ±10 s in the
    /// middle (§3.2).
    fn lay_out(&self) {
        let media = &self.media;
        let two_rows = self.floating.get() && self.zoom.tools.get().plays();
        for parent in [&self.start, &self.centre, &self.end, &self.seek_row] {
            super::widget_tree::remove_children(parent);
        }
        // The file's own controls at the start, the view's at the end,
        // then ‹ n of m › last in every bar, so the arrows never move
        // between kinds (§3.3). On two rows Volume, 1:1 and … go to the
        // start and ⟲10 ▶ ⟳10 to the middle (owner, 2026-12-20).
        let seek: &gtk::Widget = media.seek.upcast_ref();
        let start: &[&gtk::Widget] = if two_rows {
            self.seek_row.append(seek);
            self.centre.append(&media.transport);
            &[media.tail.upcast_ref()]
        } else {
            &[media.transport.upcast_ref(), seek, media.tail.upcast_ref()]
        };
        for widget in start
            .iter()
            .copied()
            .chain([self.caption.upcast_ref(), self.pages.group.upcast_ref()])
        {
            self.start.append(widget);
        }
        for widget in [
            self.zoom.group.upcast_ref::<gtk::Widget>(),
            self.zoom.fit_group.upcast_ref(),
            self.picture_more.upcast_ref(),
            self.wrap_group.upcast_ref(),
            self.items.upcast_ref(),
        ] {
            self.end.append(widget);
        }
        // On two rows the position runs across the top, the times under
        // its ends.
        let place = |widget: &gtk::Widget, column: i32, row: i32, width: i32| {
            if let Some(child) = media
                .seek
                .layout_manager()
                .map(|layout| layout.layout_child(widget))
                .and_downcast::<gtk::GridLayoutChild>()
            {
                child.set_column(column);
                child.set_row(row);
                child.set_column_span(width);
            }
        };
        if two_rows {
            place(media.position.upcast_ref(), 0, 0, 3);
            place(media.elapsed.upcast_ref(), 0, 1, 1);
            place(media.remaining.upcast_ref(), 2, 1, 1);
            media.remaining.set_halign(gtk::Align::End);
            media.elapsed.set_halign(gtk::Align::Start);
        } else {
            place(media.seek_rule.upcast_ref(), 0, 0, 1);
            place(media.elapsed.upcast_ref(), 1, 0, 1);
            place(media.position.upcast_ref(), 2, 0, 1);
            place(media.remaining.upcast_ref(), 3, 0, 1);
            media.remaining.set_halign(gtk::Align::Fill);
            media.elapsed.set_halign(gtk::Align::Fill);
        }
        // Docked, ▶ · ⟲10 · ⟳10 and the position takes the room left, as
        // nothing is centred; on two rows ⟲10 ▶ ⟳10 sit in the middle.
        let after_play: Option<&gtk::Widget> = two_rows.then(|| media.back.upcast_ref());
        media.transport.reorder_child_after(&media.play, after_play);
        super::widget_tree::toggle_class(&self.bar, "two-rows", two_rows);
        self.centre.set_visible(two_rows);
        self.seek_row.set_visible(two_rows);
        media.seek_rule.set_visible(!two_rows);
        media.tail_rule.set_visible(!two_rows);
        self.show_by_band();
    }

    /// Shows what the kind of file and the bar's width allow.
    fn show_by_band(&self) {
        let tools = self.zoom.tools.get();
        let band = self.band.get();
        let plays = tools.plays();
        let media = &self.media;
        media.transport.set_visible(plays);
        media.seek.set_visible(plays);
        media.tail.set_visible(plays);
        media.video_fit.set_visible(tools == Tools::Video);
        // ±10 s move into "…", then the times fold into it (§3.2).
        media.show_band(band);
        self.position
            .set_visible(band == Band::Large && !self.position.text().is_empty());
        self.caption
            .set_visible(band == Band::Large && !self.caption.text().is_empty());
        self.zoom.two_pages.set_visible(tools == Tools::Document);
        self.picture_more.set_visible(tools == Tools::Picture);
        self.wrap_group.set_visible(tools == Tools::Text);
        // A rule before ‹ whenever anything stands to its left.
        self.items_rule.set_visible(tools != Tools::None);
        super::widget_tree::toggle_class(&self.bar, "items-only", tools == Tools::None);
        settle_roving(&self.bar, false);
    }

    /// The bar, to put under the preview.
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.bar
    }

    /// The bar's least and natural width: its groups side by side. With
    /// nothing in the middle, not twice its wider side, as GTK's centre
    /// box asks to centre a middle it has not: the floating bar fits its
    /// contents (owner, 2026-12-20).
    pub(super) fn width_wanted(&self) -> (i32, i32) {
        let (least, natural, _, _) = self.bar.measure(gtk::Orientation::Horizontal, -1);
        if self.centre.is_visible() {
            return (least, natural);
        }
        let wanted = |side: &gtk::Box| side.measure(gtk::Orientation::Horizontal, -1).1;
        let (start, end) = (wanted(&self.start), wanted(&self.end));
        (least, (natural - 2 * start.max(end) + start + end).max(least))
    }

    /// Makes the zoom controls follow `zoom` too: they zoom it while it
    /// zooms what the bar's kind of file shows.
    pub(super) fn follow_zoom(&self, zoom: &Zoom) {
        self.zoom.zooms.borrow_mut().push(zoom.clone());
        let controls = Rc::downgrade(&self.zoom);
        zoom.connect_changed(move |_| {
            if let Some(controls) = controls.upgrade() {
                controls.refresh();
            }
        });
    }

    /// Shows the controls of `tools`; a recording's drive `stream`.
    pub(super) fn show_tools(&self, tools: Tools, stream: Option<&gtk::MediaStream>) {
        let before = self.zoom.tools.replace(tools);
        self.bar
            .update_property(&[gtk::accessible::Property::Label(&toolbar_name(tools))]);
        if tools != Tools::Picture {
            self.zoom.natural_width.set(None);
        }
        if tools != Tools::Document {
            self.set_page(None);
            self.zoom.two_pages.set_sensitive(false);
        }
        self.set_caption("");
        self.media.show_stream(stream.filter(|_| tools.plays()));
        if before.plays() == tools.plays() {
            self.show_by_band();
        } else {
            self.lay_out();
        }
        self.zoom.refresh();
    }

    /// Turns what acts on the content off while the file loads (#77), or
    /// on again: each control keeps its place and width; ‹ n of m › and
    /// a recording's volume stay on. A document says its first page, a
    /// recording that nothing has played.
    pub(super) fn set_loading(&self, loading: bool) {
        let media = &self.media;
        for widget in [
            self.pages.group.upcast_ref::<gtk::Widget>(),
            self.zoom.group.upcast_ref(),
            self.zoom.fit_group.upcast_ref(),
            self.picture_more.upcast_ref(),
            self.wrap_group.upcast_ref(),
            media.transport.upcast_ref(),
            media.seek.upcast_ref(),
            media.video_fit.upcast_ref(),
            media.more.upcast_ref(),
        ] {
            widget.set_sensitive(!loading);
        }
        self.zoom.waiting.set(loading);
        self.zoom.refresh();
        if !loading {
            if self.page.get().is_none() {
                self.pages.show(None);
            }
            return;
        }
        let tools = self.zoom.tools.get();
        self.page.set(None);
        if tools == Tools::Document {
            self.pages.show_loading();
        } else {
            self.pages.show(None);
        }
        // The line before the zoom comes with the count of pages.
        self.zoom_rule.set_visible(false);
        if tools.plays() {
            media.show_unloaded();
        }
        settle_roving(&self.bar, false);
    }

    /// Whether what acts on the content is off, for tests.
    #[cfg(test)]
    pub(super) fn is_loading(&self) -> bool {
        !self.zoom.group.is_sensitive()
    }

    /// Which controls the bar shows.
    pub(super) fn shown_tools(&self) -> Tools {
        self.zoom.tools.get()
    }

    /// Says `text` at the bar's left: a picture's size, a text's lines.
    pub(super) fn set_caption(&self, text: &str) {
        if self.caption.text() != text {
            self.caption.set_text(text);
        }
        self.show_by_band();
    }

    /// Takes the size of the picture shown: `own_width`, its width, for 1:1
    /// (0 unknown), and `size`, as its file has it, for the caption
    /// "4032 x 3024".
    pub(super) fn set_natural_size(&self, own_width: i32, size: Option<(i32, i32)>) {
        self.zoom
            .natural_width
            .set((own_width > 0).then(|| f64::from(own_width)));
        if let Some((width, height)) = size {
            self.set_caption(&crate::properties::dimensions_text(width, height));
        }
        self.zoom.refresh();
    }

    /// Whether the size of the picture shown is known.
    pub(super) fn knows_natural_size(&self) -> bool {
        self.zoom.natural_width.get().is_some()
    }

    /// Shows the zoom's level again: once a picture is laid out, its own
    /// size's level is known.
    pub(super) fn refresh_zoom(&self) {
        self.zoom.refresh();
    }

    /// Floats the bar over the preview (Fill window), or docks it.
    pub(super) fn set_floating(&self, floating: bool) {
        if self.floating.replace(floating) != floating {
            super::widget_tree::toggle_class(&self.bar, "floating", floating);
            self.lay_out();
        }
    }

    /// Drops the controls a bar `width` pixels wide has no room for.
    pub(super) fn set_width(&self, width: i32) {
        let band = Band::of_width(width);
        if self.band.replace(band) != band {
            self.show_by_band();
        }
    }

    /// How wide the bar is, as its controls see it, for tests.
    #[cfg(test)]
    pub(super) fn band(&self) -> Band {
        self.band.get()
    }

    /// Ctrl+0: Fit, as [`ZoomControls::fit_key`], or a video fitted.
    /// Whether it was the bar's.
    pub(super) fn fit_key(&self) -> bool {
        if self.zoom.tools.get() == Tools::Video {
            self.media.choose_actual_size(false);
            return true;
        }
        self.zoom.fit_key()
    }

    /// Whether a table's columns share the room's width: kept across files.
    pub(super) fn table_fits_window(&self) -> bool {
        self.zoom.table_fits_window.get()
    }

    /// Fits a table's columns as another window or the last run left them.
    pub(super) fn set_table_fits_window(&self, fits: bool) {
        self.zoom.set_table_fits_window(fits);
    }

    /// Calls `changed` whenever a table's columns are to share the room's
    /// width, or no longer.
    pub(super) fn connect_table_fit(&self, changed: impl Fn(bool) + 'static) {
        self.zoom.table_fit_changed.replace(Some(Rc::new(changed)));
    }

    /// Ctrl+1: actual size, of a picture, a text or a video. Whether it
    /// was the bar's.
    pub(super) fn actual_size_key(&self) -> bool {
        if self.zoom.tools.get() == Tools::Video {
            self.media.choose_actual_size(true);
            return true;
        }
        self.zoom.actual_size()
    }

    /// Zooms as the level menu's `value` says.
    pub(super) fn choose_level(&self, value: &str) {
        self.zoom.choose(value);
    }

    /// The level menu's items now, for tests.
    #[cfg(test)]
    pub(super) fn level_menu(&self) -> Vec<(String, bool)> {
        self.zoom
            .menu()
            .into_iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some((item.label.clone(), item.check == ItemCheck::Fixed(true))),
                MenuEntry::Divider => None,
            })
            .collect()
    }

    /// Two pages on, and pages fitted to their height: kept across files.
    pub(super) fn page_layout(&self) -> (bool, bool) {
        (self.zoom.two_pages.is_active(), self.zoom.fit_page.get())
    }

    /// Lays the pages out as another window or the last run left them.
    pub(super) fn set_page_layout(&self, two_pages: bool, fit_page: bool) {
        if self.page_layout() != (two_pages, fit_page) {
            self.zoom.fit_page.set(fit_page);
            self.zoom.two_pages.set_active(two_pages);
            self.zoom.tell_layout();
            self.zoom.refresh();
        }
    }

    /// Calls `changed` with Two pages and Fit page whenever either changes.
    pub(super) fn connect_page_layout(&self, changed: impl Fn(bool, bool) + 'static) {
        self.zoom.layout_changed.replace(Some(Rc::new(changed)));
    }

    /// Calls `moved` when the pages' buttons or field move.
    pub(super) fn connect_page_moved(&self, moved: impl Fn(PageMove) + 'static) {
        self.page_moved.replace(Some(Rc::new(moved)));
    }

    /// Says the document's page `n` of `m` in view, or its pair with Two
    /// pages, in the pages' field; `None` until they are known. Two pages
    /// can be pressed for a document of more than one page, and until this
    /// one's are known as for the document before.
    pub(super) fn set_page(&self, page: Option<(usize, usize)>) {
        let two_pages = self.zoom.two_pages.is_active();
        let pages = page.map(|page| PagesInView::new(page, two_pages));
        if self.page.replace(pages) != pages {
            self.pages.show(pages);
            self.zoom_rule.set_visible(pages.is_some());
            if let Some(pages) = pages {
                self.zoom.two_pages.set_sensitive(pages.count > 1);
            }
            settle_roving(&self.bar, false);
        }
    }

    /// The "Wrap lines" toggle.
    pub(super) fn wrap(&self) -> &gtk::ToggleButton {
        &self.wrap
    }

    /// Whether Markdown files show formatted, as the user chose.
    pub(super) fn formats_markdown(&self) -> bool {
        self.formats_markdown.get()
    }

    /// Has Markdown files show formatted or not, as saved; whether that
    /// changed.
    pub(super) fn set_formats_markdown(&self, formats: bool) -> bool {
        let changed = self.formats_markdown.replace(formats) != formats;
        if changed && self.markdown.is_sensitive() {
            self.press_markdown(formats);
        }
        changed
    }

    /// Shows the Markdown toggle for a Markdown file, or hides it.
    pub(super) fn show_markdown(&self, is_markdown: bool) {
        self.markdown.set_visible(is_markdown);
        self.markdown.set_sensitive(true);
        self.press_markdown(self.formats_markdown());
    }

    /// The Markdown file shown is too large to format: it shows as written,
    /// and the toggle is off.
    pub(super) fn refuse_markdown(&self) {
        self.press_markdown(false);
        self.markdown.set_sensitive(false);
        self.markdown
            .set_tooltip_text(Some(&gettext("Too large to format")));
    }

    /// Presses the Markdown toggle or lets it go, without asking for it.
    fn press_markdown(&self, pressed: bool) {
        self.syncing_markdown.set(true);
        self.markdown.set_active(pressed);
        self.syncing_markdown.set(false);
        let tip = if pressed {
            gettext("Source (M)")
        } else {
            gettext("Formatted (M)")
        };
        self.markdown.set_tooltip_text(Some(&tip));
    }

    /// Calls `changed` when the user asks for a Markdown file formatted, or
    /// as written.
    pub(super) fn connect_markdown(&self, changed: impl Fn() + 'static) {
        let formats = Rc::clone(&self.formats_markdown);
        let syncing = Rc::clone(&self.syncing_markdown);
        self.markdown.connect_toggled(move |toggle| {
            if !syncing.get() {
                formats.set(toggle.is_active());
                changed();
            }
        });
    }

    /// M: presses the Markdown toggle; whether it is there.
    pub(super) fn toggle_markdown(&self) -> bool {
        if !self.markdown.is_visible() || self.zoom.tools.get() != Tools::Text {
            return false;
        }
        if self.markdown.is_sensitive() {
            self.markdown.set_active(!self.markdown.is_active());
        }
        true
    }

    /// The Markdown toggle, for tests.
    #[cfg(test)]
    pub(super) fn markdown_toggle(&self) -> &gtk::ToggleButton {
        &self.markdown
    }

    /// The playing controls: Play, ±10 s, mute and the video's fit, which
    /// the card's keys press too.
    pub(super) fn play_or_pause(&self) {
        self.media.play_or_pause();
    }

    /// M: mutes the recording, or lets it be heard again.
    pub(super) fn toggle_mute(&self) {
        self.media.toggle_mute();
    }

    /// Seeks the recording `by` microseconds.
    pub(super) fn skip(&self, by: i64) {
        self.media.skip(by);
    }

    /// Whether the video shows at its own size.
    pub(super) fn shows_actual_size(&self) -> bool {
        self.media.shows_actual_size()
    }

    /// Has a video's Fit say that the video then fills the room's height,
    /// or its width.
    pub(super) fn set_video_fills_height(&self, fills_height: bool) {
        self.media.set_fit_fills_height(fills_height);
    }

    /// Calls `chosen` when the video's 1:1 ⇄ Fit is, with whether 1:1 is.
    pub(super) fn connect_video_fit(&self, chosen: impl Fn(bool) + 'static) {
        self.media.connect_video_fit(chosen);
    }

    /// Calls `copy` when a picture's "…" Copy picture is chosen.
    pub(super) fn connect_copy_picture(&self, copy: impl Fn() + 'static) {
        self.copy_picture.replace(Some(Rc::new(copy)));
    }

    /// Says "n of m" between ‹ and ›, for item `n` of `m`, or hides them
    /// for `None` and for a single item, as there is nothing to go to;
    /// each is enabled only where there is an item to go to.
    pub(super) fn set_position(&self, place: Option<(usize, usize)>) {
        let shown = place.is_some_and(|(_, count)| count > 1);
        self.items.set_visible(shown);
        if !shown {
            self.position.set_text("");
        }
        if let Some((n, m)) = place.filter(|_| shown) {
            self.position.set_text(&format_message(
                "{n} of {m}",
                &[("n", &n.to_string()), ("m", &m.to_string())],
            ));
            self.previous.set_sensitive(n > 1);
            self.next.set_sensitive(n < m);
        }
        self.show_by_band();
    }

    /// Names the items before and after in ‹'s and ›'s tooltips:
    /// "Previous: {name} (←)", or "Previous (←)" with none.
    pub(super) fn set_neighbour_names(&self, previous: Option<&str>, next: Option<&str>) {
        let tip = |name: Option<&str>, with: &str, without: &str| match name {
            Some(name) => format_message(with, &[("name", name)]),
            None => gettext(without),
        };
        set_tip(
            &self.previous,
            &tip(previous, "Previous: {name} (←)", "Previous (←)"),
        );
        set_tip(&self.next, &tip(next, "Next: {name} (→)", "Next (→)"));
    }

    /// Calls `step` with -1 for ‹ and 1 for ›.
    pub(super) fn connect_step(&self, step: impl Fn(i32) + 'static) {
        let step = Rc::new(step);
        let back = Rc::clone(&step);
        self.previous.connect_clicked(move |_| back(-1));
        self.next.connect_clicked(move |_| step(1));
    }

    /// Puts the keyboard on `button`, one of the bar's, which becomes its
    /// Tab stop. Whether it took it.
    pub(super) fn focus_tool(&self, button: &gtk::Button) -> bool {
        rove_to(&self.bar, Some(button));
        button.grab_focus()
    }

    /// Puts the keyboard on the bar's Tab stop.
    pub(super) fn focus_stop(&self) {
        let stop = tool_buttons(&self.bar).into_iter().find(WidgetExt::is_focusable);
        if let Some(stop) = stop {
            stop.grab_focus();
        }
    }

    /// ‹ and ›.
    pub(super) fn step_buttons(&self) -> (gtk::Button, gtk::Button) {
        (self.previous.clone(), self.next.clone())
    }

    /// The volume popup's slider.
    pub(super) fn volume_slider(&self) -> gtk::Scale {
        self.media.volume_slider()
    }

    /// Whether a popup of the bar is open: it never hides then.
    pub(super) fn has_open_popup(&self) -> bool {
        super::widget_tree::descendants::<gtk::MenuButton>(&self.bar)
            .iter()
            .any(gtk::MenuButton::is_active)
    }

    /// The bar's buttons that ← → Home and End go through, and the one of
    /// them that is a Tab stop, for tests.
    #[cfg(test)]
    pub(super) fn tool_stops(&self) -> (Vec<gtk::Button>, Vec<gtk::Button>) {
        tool_stops(&self.bar)
    }

    /// A picture's "…", while it shows, for tests.
    #[cfg(test)]
    pub(super) fn picture_more(&self) -> Option<gtk::MenuButton> {
        self.picture_more
            .is_visible()
            .then(|| {
                super::widget_tree::descendants::<gtk::MenuButton>(&self.picture_more)
                    .into_iter()
                    .next()
            })
            .flatten()
    }

    /// The picture's zoom buttons, −, +, and Fit ⇄ 1:1, while they show,
    /// and its level's words, for tests.
    #[cfg(test)]
    pub(super) fn picture_zoom(&self) -> Option<(Vec<gtk::Button>, String)> {
        if !self.zoom.group.is_visible() || self.zoom.tools.get() != Tools::Picture {
            return None;
        }
        Some((
            vec![
                self.zoom.zoom_out.clone(),
                self.zoom.zoom_in.clone(),
                self.zoom.fit.clone(),
            ],
            self.zoom.level_label.label().to_string(),
        ))
    }

    /// − and +, for tests.
    #[cfg(test)]
    pub(super) fn zoom_buttons(&self) -> (gtk::Button, gtk::Button) {
        (self.zoom.zoom_out.clone(), self.zoom.zoom_in.clone())
    }

    /// The words of the zoom's level button, and Fit, for tests.
    #[cfg(test)]
    pub(super) fn level_and_fit(&self) -> (gtk::Label, gtk::Button) {
        (self.zoom.level_label.clone(), self.zoom.fit.clone())
    }

    /// Whether any zoom control shows, for tests.
    #[cfg(test)]
    pub(super) fn shows_zoom(&self) -> bool {
        self.zoom.group.is_visible()
    }

    /// "n of m", for tests.
    #[cfg(test)]
    pub(super) fn position_text(&self) -> String {
        self.position.text().to_string()
    }

    /// The pages' ˄, field and ˅, and Two pages, for tests.
    #[cfg(test)]
    pub(super) fn page_controls(&self) -> (gtk::Button, gtk::Entry, gtk::Button, gtk::ToggleButton) {
        (
            self.pages.up.clone(),
            self.pages.entry.clone(),
            self.pages.down.clone(),
            self.zoom.two_pages.clone(),
        )
    }

    /// The pages in view and how many, as the bar says them, for tests:
    /// the field and its "of m", or the plain text.
    #[cfg(test)]
    pub(super) fn page_text(&self) -> String {
        let pages = &self.pages;
        if !pages.group.is_visible() {
            String::new()
        } else if pages.all.is_visible() {
            pages.all.text().to_string()
        } else {
            format!("{} {}", pages.entry.text(), pages.count.text())
        }
    }

    /// The caption, while it shows, for tests.
    #[cfg(test)]
    pub(super) fn caption_text(&self) -> Option<String> {
        self.caption.is_visible().then(|| self.caption.text().to_string())
    }

    /// The recording's controls: Play, back, forward, the position, the
    /// time left, Volume, 1:1 ⇄ Fit and "…", for tests.
    #[cfg(test)]
    pub(super) fn media_controls(&self) -> MediaWidgets {
        let media = &self.media;
        MediaWidgets {
            play: media.play.clone(),
            back: media.back.clone(),
            forward: media.forward.clone(),
            position: media.position.clone(),
            elapsed: media.elapsed.clone(),
            remaining: media.remaining.clone(),
            volume: media.volume.clone(),
            volume_slider: media.volume_slider(),
            video_fit: media.video_fit.clone(),
            more: media.more.clone(),
            two_rows: self.seek_row.is_visible(),
            centred: media.transport.parent().as_ref() == Some(self.centre.upcast_ref()),
            more_rows: media.more_rows(),
        }
    }
}

/// A recording's controls, for tests.
#[cfg(test)]
#[derive(Debug)]
pub(super) struct MediaWidgets {
    pub(super) play: gtk::Button,
    pub(super) back: gtk::Button,
    pub(super) forward: gtk::Button,
    pub(super) position: gtk::Scale,
    pub(super) elapsed: gtk::Label,
    pub(super) remaining: gtk::Button,
    pub(super) volume: gtk::MenuButton,
    pub(super) volume_slider: gtk::Scale,
    pub(super) video_fit: gtk::Button,
    pub(super) more: gtk::MenuButton,
    /// The position is on a row of its own (Fill window).
    pub(super) two_rows: bool,
    /// "…"'s rows that show.
    pub(super) more_rows: Vec<String>,
    /// Play and ±10 s are in the middle (Fill window).
    pub(super) centred: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar drops controls as it narrows: ±10 s and the counter's words
    /// below 720 px, the times below 480 (§3.2).
    #[test]
    fn the_bar_narrows_in_three_bands() {
        assert_eq!(Band::of_width(1200), Band::Large);
        assert_eq!(Band::of_width(720), Band::Large);
        assert_eq!(Band::of_width(719), Band::Medium);
        assert_eq!(Band::of_width(480), Band::Medium);
        assert_eq!(Band::of_width(479), Band::Small);
        assert_eq!(Band::of_width(296), Band::Small);
    }

    /// A tooltip's key in brackets is left out of the accessible name.
    #[test]
    fn a_name_leaves_out_the_key() {
        assert_eq!(without_key("Play (K)"), "Play");
        assert_eq!(without_key("Previous: a (1).jpg (←)"), "Previous: a (1).jpg");
        assert_eq!(without_key("Volume"), "Volume");
    }

    /// The pages in view are said alone or as a pair, an odd last page
    /// alone, and to screen readers in words.
    #[test]
    fn pages_in_view_are_said_alone_or_as_a_pair() {
        let said = |page, two_pages| {
            let pages = PagesInView::new(page, two_pages);
            (pages.numbers(), pages.spoken())
        };
        let expected = |numbers: &str, spoken: &str| (numbers.to_owned(), spoken.to_owned());
        assert_eq!(said((3, 20), false), expected("3", "Page 3 of 20"));
        for page in [3, 4] {
            assert_eq!(said((page, 20), true), expected("3+4", "Pages 3 and 4 of 20"));
        }
        assert_eq!(said((21, 21), true), expected("21", "Page 21 of 21"));
        assert_eq!(said((1, 1), true), expected("1", "Page 1 of 1"));
    }
}
