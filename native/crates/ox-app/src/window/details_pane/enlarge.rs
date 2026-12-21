// SPDX-License-Identifier: AGPL-3.0-only
//! The pane's way into the enlarged preview (#40): a button on the
//! Preview and Details panes' preview opens Quick preview
//! ([`super::super::quick_preview`]) on the item the pane shows, with
//! Settings' "Show an enlarge button on previews in the panes". Windows 11's
//! panes have none, so Pure Windows mode turns it off
//! (`previewPaneEnlarge` in `WINDOWS_SETTINGS`).
//!
//! * The button sits in the pane's pill at the preview's bottom right
//!   ([`super::pill`]), or alone in its top-right corner. It shows while
//!   the pointer is over its place or the keyboard is in it, and is always
//!   in the Tab order.
//! * A click on the preview itself opens nothing (owner, 2026-12-21).
//! * A click on a recording over the app's own controls ("Show controls on
//!   previews in the panes", `previewPaneControls`) plays or pauses it, as
//!   Dolphin's Information panel does; Windows' panes do not.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use ox_core::i18n::gettext;

use super::content::keys;
use super::DetailsPane;
use crate::folder_view::item::FileItem;
use crate::icons::{self, Icon};
use crate::window::preview_controls::{set_tip, GLYPH};
use crate::window::preview_zoom::ZoomPaintable;

/// The CSS class of the Expand buttons.
const EXPAND_CLASS: &str = "preview-expand";

/// The enlarged preview's Details rows, top to bottom (V1's Details).
const STRIP_ROWS: [&str; 11] = [
    keys::TYPE,
    keys::DIMENSIONS,
    keys::LENGTH,
    FRAME_SIZE,
    "Contributing artists",
    "Album",
    PAGES,
    keys::SIZE,
    "Date taken",
    keys::MODIFIED,
    keys::LOCATION,
];

/// The rows only the enlarged preview's strip has: a video's size and a
/// document's pages.
pub(in crate::window) const FRAME_SIZE: &str = crate::i18n::message_id("Frame size");
pub(in crate::window) const PAGES: &str = crate::i18n::message_id("Pages");

/// How the enlarged preview's strip shows the folder a file is in: by its
/// names alone, as the address bar has them, on a value that keeps the
/// address in its tooltip and for Copy; the strip names the value with the
/// address for screen readers. A middle click pastes the names: GTK
/// unselects a label whose primary selection is replaced.
#[derive(Debug, Clone, Default)]
pub(in crate::window) struct FolderLine {
    /// The names, "Pictures › Trips 2026".
    pub(in crate::window) names: String,
    /// The folder's address as Copy path gives it.
    pub(in crate::window) copied: String,
}

impl FolderLine {
    /// Shows the names in `value`, which has the folder's address.
    pub(super) fn show_in(&self, value: &gtk::Label) {
        value.set_tooltip_text(Some(&value.text()));
        value.set_label(&self.names);
        let copied = self.copied.clone();
        value.connect_copy_clipboard(move |value| {
            // In place of the label's own, which copies the names.
            value.stop_signal_emission_by_name("copy-clipboard");
            if value.selection_bounds().is_some() {
                value.clipboard().set_text(&copied);
            }
        });
    }
}

impl DetailsPane {
    /// Adds the Expand buttons and the clicks on a player. Called once, as
    /// the pane is built.
    pub(super) fn install_enlarge(&self) {
        let imp = self.imp();
        // Over the column's preview: a picture, a thumbnail, a player, or
        // the Details pane's full preview.
        // Each in a pill, with the pane's own controls (`pill.rs`).
        let column = super::pill::PanePill::new(&expand_button());
        imp.preview_room.add_overlay(column.corner());
        // Over the Preview pane's page: a picture, pages or text.
        let page = super::pill::PanePill::new(&expand_button());
        page.corner().set_parent(self);
        for pill in [&column, &page] {
            pill.expand().connect_clicked(glib::clone!(
                #[weak(rename_to = pane)]
                self,
                move |button| pane.open_enlarged(button.upcast_ref())
            ));
        }
        imp.pills.replace(Some((column, page)));
        self.connect_pills();
        imp.pages.connect_visible_child_name_notify(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_| pane.show_expand_buttons()
        ));

        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_, _, x, y| pane.imp().press_at.set(Some((x, y)))
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_, _, x, y| pane.preview_released((x, y))
        ));
        imp.pages.add_controller(click);
    }

    /// Lets go of the pill laid over the page, as the pane goes.
    pub(super) fn stop_enlarge(&self) {
        if let Some((_, page)) = self.imp().pills.take() {
            page.corner().unparent();
        }
    }

    /// Shows the Expand button, or not (Settings' "Show an enlarge button
    /// on previews in the panes"); true when that changed.
    pub(in crate::window) fn set_enlarges(&self, enlarges: bool) -> bool {
        let changed = self.imp().enlarges.replace(enlarges) != enlarges;
        if changed {
            self.show_expand_buttons();
        }
        changed
    }

    /// Whether the preview enlarges ([`Self::set_enlarges`]), for tests.
    #[cfg(test)]
    pub(in crate::window) fn enlarges(&self) -> bool {
        self.imp().enlarges.get()
    }

    /// Takes the one file the pane describes, which its preview enlarges
    /// to, or `None` for a folder, several items or nothing.
    pub(in crate::window) fn set_enlargeable(&self, item: Option<FileItem>) {
        let imp = self.imp();
        if *imp.enlargeable.borrow() != item {
            imp.enlargeable.replace(item);
        }
        self.show_expand_buttons();
    }

    /// The file the preview enlarges to, while it may.
    pub(super) fn enlarged_item(&self) -> Option<FileItem> {
        let imp = self.imp();
        imp.enlarges
            .get()
            .then(|| imp.enlargeable.borrow().clone())
            .flatten()
    }

    /// Shows the Expand button over the preview shown, while the preview
    /// enlarges, with the pill it is in.
    fn show_expand_buttons(&self) {
        self.show_pills();
    }

    /// The Expand button shown, if any.
    pub(in crate::window) fn expand_button(&self) -> Option<gtk::Button> {
        let (column, page) = self.imp().pills.borrow().clone()?;
        [column, page]
            .into_iter()
            .map(|pill| pill.expand().clone())
            .find(|button| button.is_visible() && button.is_child_visible() && button.is_mapped())
    }

    /// Opens the item the pane shows enlarged, in the window's Quick
    /// preview; focus comes back to the Expand button once it closes.
    fn open_enlarged(&self, invoker: &gtk::Widget) {
        let Some(item) = self.enlarged_item() else {
            return;
        };
        let Some(window) = self.root().and_downcast::<super::super::BrowserWindow>() else {
            return;
        };
        let invoker = self.expand_button().map_or_else(|| invoker.clone(), Cast::upcast);
        window.open_quick_preview_of(&item, Some(&invoker));
    }

    /// Whether (`x`, `y`) of the pane's pages is on a recording over the
    /// app's own bar, not on the bar.
    fn is_on_player(&self, x: f64, y: f64) -> bool {
        let imp = self.imp();
        if !self.has_pane_controls() || imp.player.borrow().is_none() {
            return false;
        }
        let area = imp.preview_area.upcast_ref::<gtk::Widget>();
        let target = imp.pages.pick(x, y, gtk::PickFlags::DEFAULT);
        std::iter::successors(target, WidgetExt::parent)
            .take_while(|widget| !widget.has_css_class("pane-media"))
            .any(|widget| widget == *area)
    }

    /// A click on a recording plays or pauses it, unless the pointer moved
    /// past the drag threshold since the press.
    fn preview_released(&self, point: (f64, f64)) {
        let pressed = self.imp().press_at.take();
        let dragged = pressed.is_some_and(|from| is_past_drag_threshold(from, point));
        if !dragged && self.is_on_player(point.0, point.1) {
            self.toggle_playing();
        }
    }

    /// Plays the recording shown, or pauses it.
    fn toggle_playing(&self) {
        let player = self.imp().player.borrow().clone();
        if let Some(player) = player.filter(|player| player.error().is_none()) {
            player.set_playing(!player.is_playing());
        }
    }

    /// The player of the recording at `uri`, if the pane plays it now: the
    /// enlarged preview shows the same playback.
    pub(in crate::window) fn player_of(&self, uri: &str) -> Option<crate::media_player::PlayerStream> {
        let player = self.imp().player.borrow().clone()?;
        (player.source() == uri && player.error().is_none() && !player.is_stopped() && self.is_visible())
            .then_some(player)
    }

    /// The picture of the image at `uri` the pane shows now, as decoded
    /// for it, and how many pixels wide the image is (0 unknown), which
    /// the enlarged preview shows at once while it decodes its own.
    pub(in crate::window) fn picture_of(&self, uri: &str) -> Option<(gdk::Texture, i32)> {
        let texture = self.picture_drawn_of(uri)?;
        Some((texture, self.imp().own_width.get()))
    }

    /// Forgets how wide the image shown is, as when a thumbnailer made its
    /// picture, for tests.
    #[cfg(test)]
    pub(in crate::window) fn forget_own_width(&self) {
        self.imp().own_width.set(0);
    }

    /// The picture alone, for [`Self::picture_of`].
    fn picture_drawn_of(&self, uri: &str) -> Option<gdk::Texture> {
        if !self.is_visible() {
            return None;
        }
        let imp = self.imp();
        let in_column = imp.shown_media.borrow().as_ref().is_some_and(|media| {
            matches!(media, super::content::MediaPreview::Image { .. }) && media.is_of(uri)
        });
        if in_column && !imp.picture_outdated.get() {
            let shown = imp
                .preview_area
                .center_widget()
                .and_downcast::<gtk::Picture>()
                .filter(|picture| picture.has_css_class("detail-picture"));
            if let Some(texture) = shown
                .and_then(|picture| picture.paintable())
                .and_downcast::<ZoomPaintable>()
                .and_then(|paintable| paintable.texture())
            {
                return Some(texture);
            }
        }
        self.page_picture_of(uri)
    }

    /// Shows only the Details rows under a "Details" heading: no preview,
    /// name, Share, Properties or edge, as the enlarged preview's Details
    /// strip shows them (#40).
    pub(in crate::window) fn set_rows_only(&self, rows_only: bool) {
        let imp = self.imp();
        imp.rows_only.set(rows_only);
        // The stacked rows' space is their own (quick-preview.css).
        imp.properties.set_row_spacing(if rows_only { 0 } else { 8 });
        imp.width_handle.set_visible(!rows_only);
        imp.preview_room.set_visible(!rows_only);
        self.show_expand_buttons();
    }

    /// Shows `content`'s rows alone, with what the enlarged preview knows
    /// of the file, `facts`, said as its header says it, and its folder as
    /// `folder` has it.
    pub(in crate::window) fn describe_alone(
        &self,
        content: &super::content::PaneContent,
        facts: &[(&'static str, String)],
        folder: FolderLine,
    ) {
        self.imp().folder_line.replace(folder);
        self.imp().media_rows.replace(facts.to_vec());
        self.set_content(content);
    }

    /// The rows of the enlarged preview's Details strip: what it knows of
    /// the file, the file's own rows and what the reader found, of
    /// [`STRIP_ROWS`] and in their order.
    pub(super) fn strip_rows(&self) -> Vec<super::metadata::MetadataRow> {
        let imp = self.imp();
        let facts = imp.media_rows.borrow();
        let mut found: Vec<super::metadata::MetadataRow> = facts
            .iter()
            .map(|(key, value)| (*key, gettext(key), value.clone()))
            .collect();
        for property in imp.base_rows.borrow().iter() {
            let name = if property.key == keys::LOCATION {
                gettext("Folder")
            } else {
                property.name.clone()
            };
            found.push((property.key, name, property.value.clone()));
        }
        found.extend(imp.metadata.rows());
        let has = |key: &str| found.iter().any(|(known, ..)| *known == key);
        // A photo is dated by when it was taken; a recording is not dated.
        let undated = has("Date taken") || has(keys::LENGTH);
        STRIP_ROWS
            .iter()
            .filter(|key| !(undated && **key == keys::MODIFIED))
            .filter_map(|key| found.iter().find(|(known, ..)| known == key).cloned())
            .collect()
    }
}

/// An Expand button: the glyph, its tooltip and accessible name, for the
/// corner of what it lies over ([`super::pill`]).
fn expand_button() -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&icons::image(Icon::ArrowMaximize16, GLYPH))
        .visible(false)
        .css_classes(["flat", EXPAND_CLASS])
        .build();
    set_tip(&button, &gettext("Open enlarged preview (Space)"));
    button
}

/// Whether the pointer at `to` is past the desktop's drag threshold from
/// `from`, as GTK measures it.
fn is_past_drag_threshold(from: (f64, f64), to: (f64, f64)) -> bool {
    let threshold = gtk::Settings::default().map_or(8, |settings| settings.gtk_dnd_drag_threshold());
    let threshold = f64::from(threshold);
    (to.0 - from.0).abs() > threshold || (to.1 - from.1).abs() > threshold
}
