// SPDX-License-Identifier: AGPL-3.0-only
//! The header of a narrow card or window: the file's name keeps
//! [`NAME_LEAST`] pixels, for which the header gives up, one after the
//! other, the words "Open with", that button, the two list toggles and
//! Details; what it gave up is in its "…", placed before Fill window.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use ox_core::i18n::{gettext, gettext_static};

use super::{open_with_rows, BrowserWindow, QuickPreview};
use crate::icons::Icon;
use crate::window::menu_popover::{ItemCheck, MenuEntry, MenuItem, MenuPopover};
use crate::window::window_action::WindowAction;

/// The least width of the file's name and "n of m" beside it.
const NAME_LEAST: i32 = 160;

/// The border of a card that does not fill the window
/// (quick-preview.css).
const CARD_BORDER: i32 = 1;

/// What "…" runs (the `quick-preview-more` action's target): a toggle, or
/// Open with's application after [`APP`], none for the chooser.
const APP: &str = "open-with:";
const ONLY_PREVIEWABLE: &str = "only-previewable";
const FILMSTRIP: &str = "filmstrip";
const DETAILS: &str = "details";

/// How much the header gave up, each with the ones before it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Fold {
    /// Nothing.
    #[default]
    Whole,
    /// The words "Open with", for an icon.
    Words,
    /// Open with.
    OpenWith,
    /// "Show only files with a preview" and "Show filmstrip".
    ListToggles,
    /// Details.
    Details,
}

impl Fold {
    /// Each step, from the widest header to the narrowest.
    const ALL: [Self; 5] = [
        Self::Whole,
        Self::Words,
        Self::OpenWith,
        Self::ListToggles,
        Self::Details,
    ];
}

/// What the header holds, which its fold is worked out from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Holds {
    /// The item can be opened with an application.
    pub(super) open_with: bool,
    /// There are several files, with their two toggles.
    pub(super) several: bool,
    /// The card fills the window, "n of m" beside the name.
    pub(super) fills: bool,
    /// The card's width.
    pub(super) width: i32,
}

/// The header's parts that fold, and how they are folded.
#[derive(Debug)]
pub(super) struct HeaderFold {
    /// "…".
    pub(super) more: gtk::MenuButton,
    /// Open with's words, and the icon in their place.
    open_with_words: gtk::Label,
    open_with_icon: gtk::Image,
    pub(super) holds: Cell<Holds>,
    /// What the header was last folded for, and how.
    folded: RefCell<Option<Holds>>,
    fold: Cell<Fold>,
}

impl HeaderFold {
    /// The fold of a header whose Open with says `open_with_words` or
    /// shows `open_with_icon`.
    pub(super) fn new(open_with_words: gtk::Label, open_with_icon: gtk::Image) -> Self {
        let more = gtk::MenuButton::builder()
            .child(&crate::icons::image(Icon::MoreHorizontal, super::GLYPH))
            .width_request(super::TARGET)
            .height_request(super::TARGET)
            .valign(gtk::Align::Center)
            .visible(false)
            .popover(&MenuPopover::new(Vec::new()))
            .tooltip_text(gettext("See more"))
            .css_classes(["flat", "quick-preview-icon-button"])
            .build();
        crate::accessible_names::name_menu_button(&more, &gettext("See more"));
        Self {
            more,
            open_with_words,
            open_with_icon,
            holds: Cell::default(),
            folded: RefCell::default(),
            fold: Cell::default(),
        }
    }
}

impl QuickPreview {
    /// Shows the header folded as far as `fold`, with what it holds.
    fn fold_header(&self, fold: Fold) {
        let header = &self.header_fold;
        let Holds {
            open_with, several, ..
        } = header.holds.get();
        header.fold.set(fold);
        header.open_with_words.set_visible(fold < Fold::Words);
        header.open_with_icon.set_visible(fold >= Fold::Words);
        self.open_with
            .set_tooltip_text((fold >= Fold::Words).then(|| gettext("Open with")).as_deref());
        self.open_with.set_visible(open_with && fold < Fold::OpenWith);
        for toggle in [&self.only_previewable, &self.strip_toggle] {
            toggle.set_visible(several && fold < Fold::ListToggles);
        }
        self.details.set_visible(fold < Fold::Details);
        header.more.set_visible(
            (open_with && fold >= Fold::OpenWith)
                || (several && fold >= Fold::ListToggles)
                || fold >= Fold::Details,
        );
    }

    /// The width a card `width` wide leaves the file's name: the header's
    /// other parts take their natural widths before a long name gets more.
    fn name_room(&self, width: i32) -> i32 {
        let natural = |widget: &gtk::Widget| widget.measure(gtk::Orientation::Horizontal, -1).1;
        let words = self.subtitle.parent().map_or(0, |words| {
            natural(&words) - words.margin_start() - words.margin_end()
        });
        let place = if self.place_label.is_visible() {
            natural(self.place_label.upcast_ref()) + super::NAME_SPACING
        } else {
            0
        };
        let borders = if self.layer.fills() { 0 } else { 2 * CARD_BORDER };
        width - borders - (natural(self.header.upcast_ref()) - words) - place
    }

    /// Folds the header as little as leaves the name [`NAME_LEAST`]
    /// pixels, in a card `width` wide; at `None`, the width it had.
    pub(super) fn fit_header(&self, width: Option<i32>) {
        let mut holds = self.header_fold.holds.get();
        holds.fills = self.layer.fills();
        holds.width = width.unwrap_or(holds.width);
        self.header_fold.holds.set(holds);
        if self.header_fold.folded.replace(Some(holds)) == Some(holds) {
            return;
        }
        let root = self.header.root();
        let focus = root.as_ref().and_then(RootExt::focus);
        for fold in Fold::ALL {
            self.fold_header(fold);
            // Before the card's first layout nothing is folded.
            if holds.width == 0 || self.name_room(holds.width) >= NAME_LEAST {
                break;
            }
        }
        // A button hidden while the widths were worked out gives up the
        // keyboard.
        if let (Some(root), Some(focus)) = (root, focus) {
            if focus.is_visible() && focus.is_ancestor(&self.header) {
                root.set_focus(Some(&focus));
            }
        }
    }

    /// What "…" offers: what the header gave up.
    fn more_entries(&self) -> Vec<MenuEntry> {
        let (holds, fold) = (self.header_fold.holds.get(), self.header_fold.fold.get());
        let item = |label: &str, value: &str| {
            MenuItem::with_text_target(label, Icon::Checkmark, WindowAction::QuickPreviewMore, value)
                .without_glyph()
        };
        let mut entries = Vec::new();
        if holds.open_with && fold >= Fold::OpenWith {
            let choices = self.state.borrow().item.as_ref().map(open_with_rows);
            let mut applications: Vec<MenuEntry> = Vec::new();
            for choice in choices.unwrap_or_default() {
                if choice.is_none() && !applications.is_empty() {
                    applications.push(MenuEntry::Divider);
                }
                let id = choice.as_ref().map_or("", |app| app.id.as_str());
                let label = super::open_with_label(choice.as_ref());
                applications.push(item(&label, &format!("{APP}{id}")).into());
            }
            entries.push(
                MenuItem {
                    submenu: applications,
                    ..item(&gettext("Open with"), APP)
                }
                .into(),
            );
            if fold >= Fold::Details || (holds.several && fold >= Fold::ListToggles) {
                entries.push(MenuEntry::Divider);
            }
        }
        let toggle = |label: &str, value: &str, toggle: &gtk::ToggleButton| {
            MenuItem {
                check: ItemCheck::Fixed(toggle.is_active()),
                ..item(label, value)
            }
            .disabled_because(
                !toggle.is_sensitive(),
                gettext_static("Show filmstrip (needs a taller window)"),
            )
        };
        if holds.several && fold >= Fold::ListToggles {
            let label = gettext("Show only files with a preview");
            entries.push(toggle(&label, ONLY_PREVIEWABLE, &self.only_previewable).into());
            let filmstrip = toggle(&gettext("Show filmstrip"), FILMSTRIP, &self.strip_toggle);
            entries.push(filmstrip.with_shortcut("Ctrl+B").into());
        }
        if fold >= Fold::Details {
            entries.push(
                toggle(&gettext("Details"), DETAILS, &self.details)
                    .with_shortcut("I")
                    .into(),
            );
        }
        entries
    }
}

impl BrowserWindow {
    /// Has "…" list what the header gave up as it opens.
    pub(super) fn connect_quick_more(&self, preview: &QuickPreview) {
        preview.header_fold.more.set_create_popup_func(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |button| {
                let menu = button.popover().and_downcast::<MenuPopover>();
                if let (Some(menu), Some(preview)) = (menu, window.quick_preview()) {
                    menu.set_entries(preview.more_entries());
                }
            }
        ));
    }

    /// Runs `value`, chosen in "…".
    pub(super) fn choose_quick_more(&self, value: &str) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        match value {
            ONLY_PREVIEWABLE => self.toggle_quick_only_previewable(!preview.only_previewable.is_active()),
            FILMSTRIP => self.toggle_quick_filmstrip(),
            DETAILS => preview.details.set_active(!preview.details.is_active()),
            _ => {
                if let Some(app) = value.strip_prefix(APP) {
                    self.open_quick_previewed_with(Some(app).filter(|app| !app.is_empty()));
                }
            }
        }
    }

    /// The header's "…", for tests.
    #[cfg(test)]
    pub(in crate::window) fn quick_preview_more(&self) -> Option<gtk::MenuButton> {
        self.quick_preview()
            .map(|preview| preview.header_fold.more.clone())
    }

    /// The width the header has for the file's name, for tests.
    #[cfg(test)]
    pub(in crate::window) fn quick_preview_name_width(&self) -> i32 {
        self.quick_preview().map_or(0, |preview| preview.title.width())
    }
}
