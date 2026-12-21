// SPDX-License-Identifier: AGPL-3.0-only
//! The pane's way into the enlarged preview (#40): the Preview and Details
//! panes' preview opens in Quick preview ([`super::super::quick_preview`])
//! on the item the pane shows, as Settings' "Click the pane's preview to
//! enlarge it" allows. Windows 11's panes cannot enlarge, so Pure Windows
//! mode turns it off (`previewPaneEnlarge` in `WINDOWS_SETTINGS`).
//!
//! * An Expand button sits in the preview's top-right corner, or in the
//!   pane's pill at its bottom right ([`super::pill`]). It shows while the
//!   pointer is over the preview or the keyboard is in it, and is always
//!   in the Tab order.
//! * A single click on a picture, a document's page or thumbnail, or a
//!   font's, opens it, unless the pointer moved past the drag threshold
//!   between the press and the release. The pointer is a zoom-in cursor
//!   over them.
//! * A click on a recording's player plays or pauses it, as Dolphin's
//!   Information panel does, only with the setting on, as Windows' panes
//!   do neither; a double-click opens it enlarged, where it goes on
//!   playing.
//! * A click in a text or code preview places the caret and selects, as
//!   always: those open through the button alone.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use ox_core::i18n::gettext;

use super::content::keys;
use super::DetailsPane;
use crate::folder_view::item::FileItem;
use crate::icons::{self, Icon};
use crate::window::preview_zoom::ZoomPaintable;

/// The Expand button's accessible name and tooltip.
pub(in crate::window) const EXPAND_LABEL: &str = crate::i18n::message_id("Open enlarged preview");

/// The Expand button's glyph.
const EXPAND_GLYPH: i32 = 16;

/// The CSS class of the Expand buttons.
const EXPAND_CLASS: &str = "preview-expand";

/// The CSS classes of the pictures a single click enlarges: the Details
/// pane's picture or thumbnail, the Preview pane's picture, and a
/// document's pages.
const ENLARGING_PICTURES: [&str; 3] = ["detail-picture", "preview-picture", "preview-page"];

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

/// What a click on the pane's preview lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    /// A picture, a page or a thumbnail: a single click enlarges it.
    Picture,
    /// A recording's player: a click plays or pauses, a double-click
    /// enlarges.
    Player,
    /// Anything else: a control, text, the Details rows.
    Other,
}

impl DetailsPane {
    /// Adds the Expand buttons and the clicks on the preview. Called once,
    /// as the pane is built.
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
        // Each shows while the pointer is over its preview (§6).
        column.show_over(&*imp.preview_room);
        page.show_over(&*imp.pages);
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
            move |gesture, presses, x, y| pane.preview_pressed(gesture, presses, (x, y))
        ));
        click.connect_released(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_, presses, x, y| pane.preview_released(presses, (x, y))
        ));
        imp.pages.add_controller(click);
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_, x, y| pane.show_zoom_cursor(x, y)
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_| pane.imp().pages.set_cursor(None)
        ));
        imp.pages.add_controller(motion);
    }

    /// Lets go of the pill laid over the page, as the pane goes.
    pub(super) fn stop_enlarge(&self) {
        if let Some((_, page)) = self.imp().pills.take() {
            page.corner().unparent();
        }
    }

    /// Lets a click on the preview, and the Expand button, open it
    /// enlarged, or not (Settings' "Click the pane's preview to enlarge
    /// it"); true when that changed.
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

    /// What lies under (`x`, `y`) of the pane's pages.
    fn spot_at(&self, x: f64, y: f64) -> Spot {
        let pages = self.imp().pages.upcast_ref::<gtk::Widget>();
        let Some(target) = pages.pick(x, y, gtk::PickFlags::DEFAULT) else {
            return Spot::Other;
        };
        let lineage: Vec<gtk::Widget> = std::iter::successors(Some(target), WidgetExt::parent)
            .take_while(|widget| widget != pages)
            .collect();
        let is_control = |widget: &gtk::Widget| {
            widget.is::<gtk::Button>()
                || widget.is::<gtk::MediaControls>()
                || widget.has_css_class("pane-media")
                || widget.has_css_class(super::pill::CORNER_CLASS)
                || widget.is::<gtk::Scrollbar>()
                || widget.is::<gtk::TextView>()
                || widget.is::<crate::resizer_control::ResizerControl>()
                || widget.has_css_class(EXPAND_CLASS)
                // GtkVideo's own Play overlay, which plays it itself.
                || (widget.is::<gtk::Image>() && widget.has_css_class("osd"))
        };
        if lineage.iter().any(is_control) {
            return Spot::Other;
        }
        let in_preview_area = lineage
            .iter()
            .any(|widget| widget == self.imp().preview_area.upcast_ref::<gtk::Widget>());
        if in_preview_area && self.imp().player.borrow().is_some() {
            // A click plays or pauses it only with the enlarged preview on:
            // Windows' panes have neither, so Pure Windows mode turns both
            // off together.
            return if self.imp().enlarges.get() {
                Spot::Player
            } else {
                Spot::Other
            };
        }
        let on_picture = lineage.iter().any(|widget| {
            widget.is::<gtk::Picture>() && ENLARGING_PICTURES.iter().any(|class| widget.has_css_class(class))
        });
        if on_picture {
            Spot::Picture
        } else {
            Spot::Other
        }
    }

    /// The zoom-in cursor over what a single click enlarges.
    fn show_zoom_cursor(&self, x: f64, y: f64) {
        let enlarges = self.enlarged_item().is_some() && self.spot_at(x, y) == Spot::Picture;
        let pages = &self.imp().pages;
        let wanted = enlarges.then_some("zoom-in");
        let shown = pages.cursor().and_then(|cursor| cursor.name());
        if shown.as_deref() != wanted {
            pages.set_cursor_from_name(wanted);
        }
    }

    /// A press on the preview: noted, so that a release past the drag
    /// threshold opens nothing; a recording's second press of a
    /// double-click opens it enlarged.
    fn preview_pressed(&self, gesture: &gtk::GestureClick, presses: i32, point: (f64, f64)) {
        let imp = self.imp();
        if presses == 1 {
            imp.press_at.set(Some(point));
        }
        if presses == 2 && self.spot_at(point.0, point.1) == Spot::Player {
            // The first click played or paused it; the second puts that
            // back, so the recording goes on as it was, enlarged.
            self.toggle_playing();
            if self.enlarged_item().is_some() {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if let Some(invoker) = self.expand_button() {
                    self.open_enlarged(invoker.upcast_ref());
                } else {
                    self.open_enlarged(self.upcast_ref());
                }
            }
        }
    }

    /// A release on the preview: a single click enlarges a picture or a
    /// page, and plays or pauses a recording.
    fn preview_released(&self, presses: i32, point: (f64, f64)) {
        let pressed = self.imp().press_at.take();
        if presses != 1 || pressed.is_some_and(|from| is_past_drag_threshold(from, point)) {
            return;
        }
        match self.spot_at(point.0, point.1) {
            Spot::Player => self.toggle_playing(),
            Spot::Picture => {
                if let Some(invoker) = self.expand_button() {
                    self.open_enlarged(invoker.upcast_ref());
                } else {
                    self.open_enlarged(self.upcast_ref());
                }
            }
            Spot::Other => {}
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
    /// of the file, `facts`, said as its header says it.
    pub(in crate::window) fn describe_alone(
        &self,
        content: &super::content::PaneContent,
        facts: &[(&'static str, String)],
    ) {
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

/// An Expand button: the glyph, its tooltip and accessible name, a target
/// of 32 pixels, for the corner of what it lies over ([`super::pill`]).
fn expand_button() -> gtk::Button {
    let label = gettext(EXPAND_LABEL);
    let button = gtk::Button::builder()
        .child(&icons::image(Icon::ExpandUpRight, EXPAND_GLYPH))
        .tooltip_text(&label)
        .width_request(32)
        .height_request(32)
        .visible(false)
        .css_classes(["flat", EXPAND_CLASS])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&label)]);
    button
}

/// Whether the pointer at `to` is past the desktop's drag threshold from
/// `from`, as GTK measures it.
fn is_past_drag_threshold(from: (f64, f64), to: (f64, f64)) -> bool {
    let threshold = gtk::Settings::default().map_or(8, |settings| settings.gtk_dnd_drag_threshold());
    let threshold = f64::from(threshold);
    (to.0 - from.0).abs() > threshold || (to.1 - from.1).abs() > threshold
}
