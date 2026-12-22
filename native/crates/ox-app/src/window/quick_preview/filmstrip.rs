// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview's filmstrip (#42): one row of the items ← and → go
//! through, as Photos' and Gwenview's filmstrips show them, docked under
//! the card's controls and floating as a pill above them in Fill window
//! ([`super::fill`]). Settings' "Show a filmstrip in Quick preview"
//! (`quickPreviewFilmstrip`) shows it; the title bar's toggle and Ctrl+B write
//! that setting. Pure Windows mode turns it off.
//!
//! * The items are the card's scope ([`Scope`]): the whole list, or the
//!   selected items it was opened on, and with Settings' "Show only files
//!   with a preview in Quick preview" (`quickPreviewOnlyPreviewable`)
//!   only the files it can show more of than their icon, and the one
//!   shown. The same filtered model is what ← and →, ‹ and › and "n of m"
//!   go through, so the three never disagree.
//! * Each 56 px tile shows its file's thumbnail, cropped to the square,
//!   with the file's type icon at its bottom left; a folder, or a file
//!   without a thumbnail, shows its icon. A video or a song carries a
//!   play mark in the middle, a file kept online only a cloud. Thumbnails
//!   are asked as the folder views ask them ([`PreviewPolicy`]), at the
//!   icon view's size where that covers a tile ([`Thumbnails`]), once a
//!   tile has stayed bound a moment: a file kept online only, or one on
//!   the network with network previews off, is never read.
//! * The plain wheel over the row goes through the items as ← and → do,
//!   a notch down to the next one, and a touchpad's swipe up or down a
//!   step for each notch's worth (owner, 2026-12-22, #80). The row
//!   scrolls without changing the file shown: sideways with a touchpad or
//!   a tilting wheel, with Ctrl or Shift and the wheel over it, and by
//!   dragging, the pointer a grabbing hand and nothing gliding while it
//!   drags. A press that moves more than 4 px, any way, is never a click.
//!   A click on a tile, Space on one, Alt+← and Alt+→, and ‹ and › show
//!   that file and bring its tile to the middle, gliding over 200 ms, at
//!   once with reduced motion; Enter on a tile opens its file and closes
//!   Quick preview (§9). Tiles cannot be dragged out.
//! * The row keeps its place while the pointer is on it, as Fill window's
//!   controls do ([`super::fill`]): a click never moves it, so a second
//!   one lands on the same tile, and the wheel and the keys scroll it only
//!   as far as the tile shown needs to be in view. The tile comes to the
//!   middle once the pointer has left (owner, 2026-12-22). A finger is no
//!   pointer: the row follows it as before.
//! * While there are more tiles than fit, a thin scroll bar under them
//!   always shows where in the row one is (owner, 2026-12-22). Dragged or
//!   clicked it scrolls the row and shows nothing new; the pointer on it is
//!   on the row. It is no Tab stop.
//! * The current tile has an accent ring; the others are a little faded
//!   until pointed at. Grouped, a new group starts after a gap and a line,
//!   and its first tile's tooltip names it.
//! * It is one Tab stop, a list named "Filmstrip" and described by where
//!   its items are; each tile is named by its file and described by its
//!   type and size. ← → Home and End go between the tiles without showing
//!   them.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use ox_core::entry::Entry;
use ox_core::i18n::gettext;

use super::layer::{self, Glide};
use super::{item_has_preview, BrowserWindow, QuickPreview, SETTLE};
use crate::folder_view::details::GroupTitle;
use crate::folder_view::item::FileItem;
use crate::icons::{self, ArtImage, Icon};
use crate::thumbnails::{self, OnScreen, PreviewPolicy};
use crate::window::widget_tree::show_while_it_overflows;

/// A tile's edge (§5).
const TILE: i32 = 56;

/// The least view icon whose thumbnails cover a tile: a 4:3 photo's short
/// side at least the tile's edge.
const COVERS: i32 = TILE * 4 / 3;

/// How the tiles' thumbnails are asked: by the folder views' rules, and
/// at the size the folder's icon view asks them, if it shows icons.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Thumbnails {
    pub(super) previews: PreviewPolicy,
    /// The icon view's icon edge, in logical pixels.
    pub(super) view_icon: Option<i32>,
}

impl Thumbnails {
    /// The device pixels a tile's thumbnail is asked at, `scale` device
    /// pixels to one: the icon view's, where its thumbnails cover a tile,
    /// so the one it keeps (by address and size) shows at once (§5); else
    /// twice the tile's, sharp when cropped to the square.
    fn pixels(self, scale: i32) -> i32 {
        match self.view_icon.filter(|icon| *icon >= COVERS) {
            Some(icon) => icon * scale,
            None => 2 * TILE * scale,
        }
    }
}

/// The docked filmstrip's height without its scroll bar: a 1 px line over
/// 8 px, a tile and 8 px.
const HEIGHT: i32 = 73;

/// The scroll bar's height (resources/skin/quick-preview.css), and how much
/// of it is below the room under the tiles.
const BAR: i32 = 12;
const BAR_ROOM: i32 = 8;

/// The icon of a tile without a thumbnail, and the type icon on one with.
const ICON: i32 = 32;
const BADGE: i32 = 26;

/// The play mark's and the cloud's glyphs.
const MARK: i32 = 12;

/// How far a press moves before it drags the row rather than clicks.
const SLOP: f64 = 4.0;

/// How far one notch of the wheel scrolls the row: a tile and its gap.
const NOTCH: f64 = 60.0;

/// How far from the row's ends a tile is in view, inside its 6 px: with its
/// ring clear of the 24 px fades (resources/skin/quick-preview.css).
const FADES: f64 = 24.0;

/// How long the row glides to centre a tile.
const GLIDE: Duration = Duration::from_millis(200);

/// The shortest card that has room for the filmstrip under its controls,
/// and the shortest window that has room for its pill in Fill window (§4).
pub(super) const TALL_CARD: i32 = 560;
pub(super) const TALL_LAYER: i32 = 480;

/// The pill's widest, in Fill window.
pub(super) const MOST_WIDTH: i32 = 960;

/// How many frames the row waits for a tile to be laid out before it
/// scrolls to it without gliding.
const LAYOUT_FRAMES: u8 = 3;

/// Which items Quick preview goes through: the whole list or the selected
/// items it was opened on, with "Show only files with a preview" those of
/// them it can show more of than their icon, and always the one shown.
#[derive(Debug, Default)]
pub(super) struct Scope {
    /// The selected items it was opened on, by address.
    pub(super) steps: Option<HashSet<String>>,
    /// Only files with a preview.
    pub(super) only_previewable: bool,
    /// The item shown, by address.
    pub(super) shown: Option<String>,
}

impl Scope {
    /// Whether the item `entry` is one Quick preview goes through.
    pub(super) fn holds(&self, entry: &Entry) -> bool {
        self.steps.as_ref().is_none_or(|steps| steps.contains(&entry.uri))
            && (!self.only_previewable
                || self.shown.as_deref() == Some(entry.uri.as_str())
                || item_has_preview(entry))
    }
}

/// A tile: its picture or icon, the type icon, the play mark and the
/// cloud, and the file it shows.
struct Tile {
    list_item: glib::WeakRef<gtk::ListItem>,
    /// The line before a new group's first tile.
    divider: gtk::Separator,
    frame: gtk::Overlay,
    icon: ArtImage,
    picture: gtk::Picture,
    badge: ArtImage,
    play: gtk::Box,
    cloud: gtk::Box,
    /// The file shown, and the read of its thumbnail.
    uri: RefCell<Option<String>>,
    task: RefCell<Option<glib::JoinHandle<()>>>,
}

/// The round play mark in the middle of a video's or a song's tile.
fn play_mark() -> gtk::Box {
    let chip = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .visible(false)
        .can_target(false)
        .css_classes(["quick-preview-tile-play"])
        .build();
    let glyph = icons::image(Icon::Play12Filled, MARK);
    glyph.set_hexpand(true);
    glyph.set_halign(gtk::Align::Center);
    chip.append(&glyph);
    chip
}

impl Tile {
    fn new(list_item: &gtk::ListItem) -> Self {
        let icon = ArtImage::new(crate::icons::Art::Folder, ICON);
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .can_shrink(true)
            .visible(false)
            .build();
        let badge = ArtImage::new(crate::icons::Art::Folder, BADGE);
        badge.set_halign(gtk::Align::Start);
        badge.set_valign(gtk::Align::End);
        badge.set_visible(false);
        badge.add_css_class("quick-preview-tile-badge");
        let frame = gtk::Overlay::builder()
            .width_request(TILE)
            .height_request(TILE)
            .overflow(gtk::Overflow::Hidden)
            .css_classes(["quick-preview-tile"])
            .child(&icon)
            .build();
        let play = play_mark();
        let cloud = crate::online_only::cloud_chip(false);
        cloud.set_visible(false);
        for over in [
            picture.upcast_ref::<gtk::Widget>(),
            badge.upcast_ref(),
            play.upcast_ref(),
            cloud.upcast_ref(),
        ] {
            frame.add_overlay(over);
        }
        let divider = gtk::Separator::builder()
            .orientation(gtk::Orientation::Vertical)
            .visible(false)
            .css_classes(["quick-preview-filmstrip-divider"])
            .build();
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .build();
        row.append(&divider);
        row.append(&frame);
        // A click leaves the keyboard where it was, as on the bars'
        // buttons, so Space goes on closing the card (#59). Its list item,
        // GTK's own widget, is still being made until it is mapped.
        row.connect_map(|row| {
            if let Some(item) = row.parent() {
                item.set_focus_on_click(false);
            }
        });
        list_item.set_child(Some(&row));
        // The row's own click never selects: the strip says which tile is
        // current, and a click shows its file ([`Filmstrip::connect_drag`]).
        list_item.set_selectable(false);
        Self {
            list_item: list_item.downgrade(),
            divider,
            frame,
            icon,
            picture,
            badge,
            play,
            cloud,
            uri: RefCell::default(),
            task: RefCell::default(),
        }
    }

    /// Stops reading the thumbnail of the file shown.
    fn let_go(&self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        self.uri.replace(None);
    }

    /// Shows `texture`, the file's thumbnail, with its type icon.
    fn show_thumbnail(&self, texture: &gtk::gdk::Texture, item: &FileItem) {
        self.picture.set_paintable(Some(texture));
        self.picture.set_visible(true);
        self.icon.set_visible(false);
        self.badge.set_art(item.art(), BADGE);
        self.badge.set_visible(true);
    }
}

/// The tile's description: its type and size, "Folder", or "Available
/// when online".
fn tile_description(entry: &Entry) -> String {
    if entry.is_dir {
        gettext("Folder")
    } else if crate::online_only::is_online_only(entry) {
        gettext("Available when online")
    } else {
        format!(
            "{} · {}",
            entry.type_label,
            ox_core::format::size_text(entry.size)
        )
    }
}

/// How a tile was chosen (§5, §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    /// A click: its file shows.
    Click,
    /// Space: its file shows, the keyboard staying on its tile.
    Space,
    /// Enter: its file opens and Quick preview closes.
    Enter,
}

/// A tile the row is to scroll to.
#[derive(Debug, Clone, Copy)]
struct Coming {
    index: u32,
    /// To the row's middle, or only as far as it needs to be in view.
    to_middle: bool,
    glides: bool,
    /// The frames it waited for the tile's place.
    waited: u8,
}

/// Told of a tile chosen, by its place in the strip, and how.
type Chosen = Rc<dyn Fn(u32, Choice)>;

/// Told of a step the wheel over the row takes: 1 to the next item, -1 to
/// the one before.
type Stepped = Rc<dyn Fn(i32)>;

/// The filmstrip: its row, its model and its tiles.
pub(super) struct Filmstrip {
    /// The row with its fades: docked under the controls, or the pill.
    root: gtk::Overlay,
    list: gtk::ListView,
    /// Where in the row one is, while it scrolls.
    bar: gtk::Scrollbar,
    /// The card's scope ([`Scope`]) over the folder's items.
    model: gtk::FilterListModel,
    filter: gtk::CustomFilter,
    selection: gtk::SingleSelection,
    scope: Rc<RefCell<Scope>>,
    tiles: Rc<RefCell<Vec<Rc<Tile>>>>,
    /// How the thumbnails are asked, and the groups' names.
    thumbnails: Rc<Cell<Thumbnails>>,
    group_title: Rc<RefCell<Option<GroupTitle>>>,
    chosen: Rc<RefCell<Option<Chosen>>>,
    stepped: Rc<RefCell<Option<Stepped>>>,
    /// The part of a step a touchpad's swipe over the row adds up.
    wheel_rest: Rc<Cell<f64>>,
    /// A press is dragging the row.
    dragging: Rc<Cell<bool>>,
    /// The tile to scroll to.
    coming: Rc<Cell<Option<Coming>>>,
    /// The pointer is on the row, and the tile shown is to come to the
    /// middle once it has left.
    under_pointer: Rc<Cell<bool>>,
    centres_later: Cell<bool>,
    /// Where the row glides to, and the tick that moves it.
    glide: Rc<Glide>,
    aim: Rc<Cell<Option<f64>>>,
    tick: Rc<RefCell<Option<gtk::TickCallbackId>>>,
    /// The item shown has a preview.
    shown_previewable: Cell<bool>,
}

impl std::fmt::Debug for Filmstrip {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Filmstrip")
            .field("scope", &self.scope)
            .finish_non_exhaustive()
    }
}

impl Filmstrip {
    /// The filmstrip, hidden and empty until the card opens.
    pub(super) fn new() -> Self {
        let scope = Rc::new(RefCell::new(Scope::default()));
        let rules = Rc::clone(&scope);
        let filter = gtk::CustomFilter::new(move |object| {
            object
                .downcast_ref::<FileItem>()
                .is_some_and(|item| rules.borrow().holds(item.entry()))
        });
        let model = gtk::FilterListModel::new(None::<gtk::gio::ListModel>, Some(filter.clone()));
        model.set_incremental(false);
        let selection = gtk::SingleSelection::builder()
            .model(&model)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let list = gtk::ListView::builder()
            .orientation(gtk::Orientation::Horizontal)
            .model(&selection)
            .tab_behavior(gtk::ListTabBehavior::Item)
            .css_classes(["quick-preview-filmstrip-list"])
            .build();
        list.update_property(&[gtk::accessible::Property::Label(&gettext("Filmstrip"))]);
        // As wide as its tiles, which Fill window's pill is; without it a
        // scrolled row asks for next to nothing.
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .child(&list)
            .build();
        let root = gtk::Overlay::builder()
            .child(&scroller)
            .overflow(gtk::Overflow::Hidden)
            .visible(false)
            .css_classes(["quick-preview-filmstrip"])
            .build();
        // A fade at each end while the row scrolls on past it.
        let fades = [("start", gtk::Align::Start), ("end", gtk::Align::End)].map(|(class, halign)| {
            let fade = gtk::Box::builder()
                .halign(halign)
                .can_target(false)
                .visible(false)
                .css_classes(["quick-preview-filmstrip-fade", class])
                .build();
            root.add_overlay(&fade);
            fade
        });
        let adjustment = scroller.hadjustment();
        let show_fades = move |adjustment: &gtk::Adjustment| {
            let (value, page) = (adjustment.value(), adjustment.page_size());
            fades[0].set_visible(value > adjustment.lower() + 0.5);
            fades[1].set_visible(value + page < adjustment.upper() - 0.5);
        };
        adjustment.connect_value_changed(show_fades.clone());
        adjustment.connect_changed(show_fades);
        // Over the fades, in the room it adds under the tiles.
        let bar = gtk::Scrollbar::builder()
            .adjustment(&adjustment)
            .height_request(BAR)
            .valign(gtk::Align::End)
            .visible(false)
            // Screen readers hear "n of m".
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        root.add_overlay(&bar);
        show_while_it_overflows(&bar);
        bar.bind_property("visible", &scroller, "margin-bottom")
            .transform_to(|_, shown: bool| Some(if shown { BAR_ROOM } else { 0 }))
            .sync_create()
            .build();
        let strip = Self {
            root,
            list,
            bar,
            model,
            filter,
            selection,
            scope,
            tiles: Rc::default(),
            thumbnails: Rc::default(),
            group_title: Rc::default(),
            chosen: Rc::default(),
            stepped: Rc::default(),
            wheel_rest: Rc::default(),
            dragging: Rc::default(),
            coming: Rc::default(),
            under_pointer: Rc::default(),
            centres_later: Cell::default(),
            glide: Rc::default(),
            aim: Rc::default(),
            tick: Rc::default(),
            shown_previewable: Cell::new(true),
        };
        strip.list.set_factory(Some(&strip.factory()));
        strip.connect_choosing();
        strip.connect_drag(&scroller);
        strip.connect_wheel(&adjustment);
        strip
    }

    /// The factory of the tiles.
    fn factory(&self) -> gtk::SignalListItemFactory {
        let factory = gtk::SignalListItemFactory::new();
        let tiles = Rc::clone(&self.tiles);
        factory.connect_setup(move |_, object| {
            if let Some(list_item) = object.downcast_ref::<gtk::ListItem>() {
                tiles.borrow_mut().push(Rc::new(Tile::new(list_item)));
            }
        });
        let tiles = Rc::clone(&self.tiles);
        factory.connect_teardown(move |_, object| {
            tiles.borrow_mut().retain(|tile| {
                tile.list_item
                    .upgrade()
                    .is_some_and(|item| item.upcast_ref::<glib::Object>() != object)
            });
        });
        let (tiles, thumbnails, group_title, model) = (
            Rc::clone(&self.tiles),
            Rc::clone(&self.thumbnails),
            Rc::clone(&self.group_title),
            self.model.downgrade(),
        );
        factory.connect_bind(move |_, object| {
            let Some(list_item) = object.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let (Some(tile), Some(item), Some(model)) = (
                tile_of(&tiles, list_item),
                list_item.item().and_downcast::<FileItem>(),
                model.upgrade(),
            ) else {
                return;
            };
            let group = group_title.borrow().clone();
            bind_tile(&tile, list_item, &item, thumbnails.get(), group.as_ref(), &model);
        });
        let tiles = Rc::clone(&self.tiles);
        factory.connect_unbind(move |_, object| {
            if let Some(tile) = object
                .downcast_ref::<gtk::ListItem>()
                .and_then(|list_item| tile_of(&tiles, list_item))
            {
                tile.let_go();
            }
        });
        factory
    }

    /// Space on a tile shows its file, Enter opens it (§9). Before the
    /// list's own Enter, which a double click would share.
    fn connect_choosing(&self) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (tiles, chosen) = (Rc::clone(&self.tiles), Rc::clone(&self.chosen));
        keys.connect_key_pressed(move |controller, key, _, modifiers| {
            use gtk::gdk::Key;
            let choice = match key {
                Key::space | Key::KP_Space => Choice::Space,
                Key::Return | Key::KP_Enter | Key::ISO_Enter => Choice::Enter,
                _ => return glib::Propagation::Proceed,
            };
            // Caps Lock and Num Lock are not held.
            if modifiers.intersects(gtk::accelerator_get_default_mod_mask()) {
                return glib::Propagation::Proceed;
            }
            let focused = controller
                .widget()
                .and_then(|list| list.root())
                .and_then(|root| root.focus())
                .and_then(|focus| position_at(&tiles, &focus));
            let chosen = chosen.borrow().clone();
            match (focused, chosen) {
                (Some(position), Some(chosen)) => {
                    chosen(position, choice);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        self.list.add_controller(keys);
    }

    /// A press drags the row once it moves more than [`SLOP`], with a
    /// grabbing hand; one that does not is a click on its tile.
    fn connect_drag(&self, scroller: &gtk::ScrolledWindow) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(gtk::gdk::BUTTON_PRIMARY);
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let start = Rc::new(Cell::new(0.0));
        let adjustment = scroller.hadjustment();
        let (dragging, glide, tick) = (
            Rc::clone(&self.dragging),
            Rc::clone(&self.glide),
            Rc::clone(&self.tick),
        );
        let (from, list) = (Rc::clone(&start), self.list.downgrade());
        let held = adjustment.clone();
        let under_pointer = Rc::clone(&self.under_pointer);
        drag.connect_drag_begin(move |gesture, _, _| {
            // A finger's press, not a mouse's or a pen's.
            if gesture.current_sequence().is_some() {
                under_pointer.set(false);
            }
            from.set(held.value());
            dragging.set(false);
            stop_gliding(&glide, &tick);
        });
        let (dragging, from) = (Rc::clone(&self.dragging), Rc::clone(&start));
        drag.connect_drag_update(move |gesture, across, down| {
            // Any way the press moves counts, so a shaky click stays one.
            if !dragging.get() && across.hypot(down) <= SLOP {
                return;
            }
            if !dragging.replace(true) {
                // A drag is never a click: the tile under it keeps its file.
                gesture.set_state(gtk::EventSequenceState::Claimed);
                if let Some(list) = list.upgrade() {
                    list.set_cursor_from_name(Some("grabbing"));
                }
            }
            adjustment.set_value(from.get() - across);
        });
        let (dragging, tiles, chosen, list) = (
            Rc::clone(&self.dragging),
            Rc::clone(&self.tiles),
            Rc::clone(&self.chosen),
            self.list.downgrade(),
        );
        drag.connect_drag_end(move |gesture, _, _| {
            let Some(list) = list.upgrade() else {
                return;
            };
            if dragging.replace(false) {
                list.set_cursor(None);
                return;
            }
            let Some((x, y)) = gesture.start_point() else {
                return;
            };
            let clicked = list
                .pick(x, y, gtk::PickFlags::DEFAULT)
                .and_then(|widget| position_at(&tiles, &widget));
            let chosen = chosen.borrow().clone();
            if let (Some(position), Some(chosen)) = (clicked, chosen) {
                chosen(position, Choice::Click);
            }
        });
        self.list.add_controller(drag);
    }

    /// The plain wheel over the row steps through the items as ← and →
    /// do, a touchpad's swipe by whole notches (#80); with Ctrl or Shift
    /// it scrolls the row sideways (Gwenview #508393), and never zooms. A
    /// touchpad's or a tilting wheel's sideways scroll is the scroller's
    /// own.
    fn connect_wheel(&self, adjustment: &gtk::Adjustment) {
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let adjustment = adjustment.clone();
        let (glide, tick) = (Rc::clone(&self.glide), Rc::clone(&self.tick));
        let (stepped, rest) = (Rc::clone(&self.stepped), Rc::clone(&self.wheel_rest));
        let ended = Rc::clone(&rest);
        wheel.connect_scroll_end(move |_| ended.set(0.0));
        wheel.connect_scroll(move |controller, across, down| {
            let Some((steps, left)) = wheel_steps(rest.get(), (across, down), controller.unit()) else {
                rest.set(0.0);
                return glib::Propagation::Proceed;
            };
            // Caps Lock and Num Lock are not held.
            let held = controller.current_event_state() & gtk::accelerator_get_default_mod_mask();
            if held.is_empty() {
                rest.set(left);
                let stepped = stepped.borrow().clone();
                if let Some(stepped) = stepped {
                    for _ in 0..steps.unsigned_abs() {
                        stepped(steps.signum());
                    }
                }
                return glib::Propagation::Stop;
            }
            rest.set(0.0);
            stop_gliding(&glide, &tick);
            let step = if controller.unit() == gtk::gdk::ScrollUnit::Wheel {
                NOTCH
            } else {
                1.0
            };
            let most = adjustment.upper() - adjustment.page_size();
            adjustment.set_value((adjustment.value() + down * step).clamp(adjustment.lower(), most));
            glib::Propagation::Stop
        });
        self.root.add_controller(wheel);
    }

    /// The row with its fades, to dock under the controls or float.
    pub(super) fn widget(&self) -> &gtk::Overlay {
        &self.root
    }

    /// Its height docked, with its scroll bar while that shows.
    pub(super) fn height(&self) -> i32 {
        HEIGHT + if self.bar.is_visible() { BAR_ROOM } else { 0 }
    }

    /// Calls `changed` when its height changed.
    pub(super) fn connect_height(&self, changed: impl Fn() + 'static) {
        self.bar.connect_visible_notify(move |_| changed());
    }

    /// The items Quick preview goes through.
    pub(super) fn model(&self) -> &gtk::FilterListModel {
        &self.model
    }

    /// Calls `chosen` with a tile's place when it is clicked or chosen
    /// from the keyboard, and how.
    pub(super) fn connect_chosen(&self, chosen: impl Fn(u32, Choice) + 'static) {
        self.chosen.replace(Some(Rc::new(chosen)));
    }

    /// Calls `stepped` with 1 or -1 for each step the plain wheel over the
    /// row takes to the next or the previous item.
    pub(super) fn connect_stepped(&self, stepped: impl Fn(i32) + 'static) {
        self.stepped.replace(Some(Rc::new(stepped)));
    }

    /// Goes through `items`, the folder's items, by `scope`, its tiles'
    /// thumbnails asked as `thumbnails` says and its groups named by
    /// `group`; or through nothing for `None`, as the card closes.
    pub(super) fn follow(
        &self,
        items: Option<&gtk::MultiSelection>,
        scope: Scope,
        thumbnails: Thumbnails,
        group: Option<GroupTitle>,
    ) {
        self.thumbnails.set(thumbnails);
        self.group_title.replace(group);
        self.scope.replace(scope);
        self.centres_later.set(false);
        self.selection.set_selected(gtk::INVALID_LIST_POSITION);
        self.model.set_model(items);
        self.filter.changed(gtk::FilterChange::Different);
    }

    /// Notes the item shown, `uri`, which `previewable` says has a
    /// preview: only files with a preview leave out the one shown before
    /// once another shows, unless it had one too.
    pub(super) fn set_shown(&self, uri: &str, previewable: bool) {
        let before = {
            let mut scope = self.scope.borrow_mut();
            let before = scope.shown.replace(uri.to_owned());
            scope.only_previewable.then_some(before)
        };
        if let Some(before) = before {
            let was_previewable = self.shown_previewable.replace(previewable);
            if before.as_deref() != Some(uri) && (!was_previewable || !previewable) {
                self.filter.changed(gtk::FilterChange::Different);
            }
        } else {
            self.shown_previewable.set(previewable);
        }
    }

    /// Goes through only the files with a preview, or every item.
    pub(super) fn set_only_previewable(&self, only: bool) {
        if self.scope.borrow().only_previewable != only {
            self.scope.borrow_mut().only_previewable = only;
            self.filter.changed(if only {
                gtk::FilterChange::MoreStrict
            } else {
                gtk::FilterChange::LessStrict
            });
        }
    }

    /// How many items it would go through with every file, not only those
    /// with a preview.
    pub(super) fn unfiltered_count(&self) -> u32 {
        let Some(items) = self.model.model() else {
            return 0;
        };
        match &self.scope.borrow().steps {
            Some(steps) => u32::try_from(steps.len()).unwrap_or(u32::MAX),
            None => items.n_items(),
        }
    }

    /// Names where its items are: "Items in {folder}", "Selected items"
    /// or "Search results".
    pub(super) fn describe(&self, description: &str) {
        self.list
            .update_property(&[gtk::accessible::Property::Description(description)]);
    }

    /// Marks `index` current, or none, and brings its tile to the middle,
    /// gliding there when `glides` and motion is not reduced; with the
    /// pointer on the row, only into view until it has left.
    pub(super) fn show_current(&self, index: Option<u32>, glides: bool) {
        let index = index.unwrap_or(gtk::INVALID_LIST_POSITION);
        let is_new = self.selection.selected() != index;
        if is_new {
            self.selection.set_selected(index);
        }
        if !self.under_pointer.get() {
            self.scroll_to_current(true, glides);
        } else if is_new {
            self.centres_later.set(true);
            self.scroll_to_current(false, glides);
        }
    }

    /// Marks the tile at `position` current as a click shows its file:
    /// under the pointer the row stays where it is, also for a tile cut
    /// off at its end.
    fn note_click(&self, position: u32) {
        if self.under_pointer.get() {
            self.selection.set_selected(position);
            self.centres_later.set(true);
        }
    }

    /// The pointer came onto the row, or moves there: a glide to the
    /// middle waits until it has left.
    pub(super) fn pointer_came(&self) {
        if self.under_pointer.replace(true) {
            return;
        }
        if self.glide.is_moving() || self.coming.get().is_some_and(|coming| coming.glides) {
            stop_gliding(&self.glide, &self.tick);
            self.coming.set(None);
            self.centres_later.set(true);
        }
    }

    /// The pointer left the row, once a press on it is let go, or the row
    /// went away under it: the current tile comes to the middle if the
    /// pointer kept it from there.
    pub(super) fn pointer_left(&self) {
        self.under_pointer.set(false);
        if self.centres_later.get() {
            self.scroll_to_current(true, true);
        }
    }

    /// Brings the current tile to the middle again once the row is another
    /// width: in Fill window's pill, docked again, or as the window grows
    /// or shrinks.
    pub(super) fn keep_centred(&self) {
        if self.coming.get().is_none() {
            self.scroll_to_current(true, false);
        }
    }

    /// Scrolls to the current tile, if one is: `to_middle`, or only as far
    /// as it needs to be in view.
    fn scroll_to_current(&self, to_middle: bool, glides: bool) {
        let index = self.selection.selected();
        if index == gtk::INVALID_LIST_POSITION {
            return;
        }
        if to_middle {
            self.centres_later.set(false);
        }
        self.coming.set(Some(Coming {
            index,
            to_middle,
            glides: glides && !layer::reduces_motion(&self.list) && !self.dragging.get(),
            waited: 0,
        }));
        self.keep_ticking();
    }

    /// Runs a tick on the row while a tile waits to be scrolled to or the
    /// row glides.
    fn keep_ticking(&self) {
        if self.tick.borrow().is_some() {
            return;
        }
        let (coming, glide, aim, tick, tiles) = (
            Rc::clone(&self.coming),
            Rc::clone(&self.glide),
            Rc::clone(&self.aim),
            Rc::clone(&self.tick),
            Rc::clone(&self.tiles),
        );
        let id = self.list.add_tick_callback(move |list, _| {
            let adjustment = list.hadjustment();
            if let (Some(tile), Some(adjustment)) = (coming.get(), &adjustment) {
                match place_for(&tiles, list, adjustment, tile) {
                    Some(target) if tile.glides => {
                        coming.set(None);
                        // From where the row is now, which the user may
                        // have scrolled.
                        let here = (adjustment.value(), 0.0, 0.0, 0.0);
                        glide.forget();
                        glide.place(list, here, GLIDE, true);
                        glide.place(list, (target, 0.0, 0.0, 0.0), GLIDE, false);
                        aim.set(Some(target));
                    }
                    Some(target) => {
                        coming.set(None);
                        glide.forget();
                        adjustment.set_value(target);
                    }
                    None if tile.waited < LAYOUT_FRAMES => {
                        if tile.waited == 0 {
                            // Not laid out: GTK brings it into view first.
                            list.scroll_to(tile.index, gtk::ListScrollFlags::NONE, None);
                        }
                        coming.set(Some(Coming {
                            glides: false,
                            waited: tile.waited + 1,
                            ..tile
                        }));
                    }
                    None => coming.set(None),
                }
            }
            if glide.is_moving() {
                if let (Some(adjustment), Some(target)) = (&adjustment, aim.get()) {
                    let (value, ..) = glide.place(list, (target, 0.0, 0.0, 0.0), GLIDE, false);
                    adjustment.set_value(value);
                }
            }
            if coming.get().is_none() && !glide.is_moving() {
                tick.replace(None);
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        self.tick.replace(Some(id));
    }

    /// Whether the keyboard is in the row, on a tile or the list itself:
    /// the row then takes its own keys, and a step from it is not
    /// announced again.
    pub(super) fn has_keyboard(&self, window: &BrowserWindow) -> bool {
        GtkWindowExt::focus(window).is_some_and(|focus| {
            focus.is_ancestor(&self.list) || focus == *self.list.upcast_ref::<gtk::Widget>()
        })
    }

    /// Puts the keyboard on the current tile, as Tab comes in.
    pub(super) fn focus_current(&self) {
        let selected = self.selection.selected();
        if selected != gtk::INVALID_LIST_POSITION {
            self.focus_tile(selected);
        }
    }

    /// Puts the keyboard on the tile at `position`.
    fn focus_tile(&self, position: u32) {
        self.list.scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
    }

    /// The list, for the card's keys and tests.
    pub(super) fn list(&self) -> &gtk::ListView {
        &self.list
    }

    /// The tiles bound now, by their place: whether each shows a
    /// thumbnail, the type icon on it and the play mark, and its name and
    /// description, for tests.
    #[cfg(test)]
    pub(super) fn shown_tiles(&self) -> Vec<(u32, ShownTile)> {
        let mut shown: Vec<(u32, ShownTile)> = self
            .tiles
            .borrow()
            .iter()
            .filter_map(|tile| {
                let list_item = tile.list_item.upgrade()?;
                list_item.item()?;
                Some((
                    list_item.position(),
                    ShownTile {
                        thumbnail: tile.picture.is_visible(),
                        badge: tile.badge.is_visible(),
                        play: tile.play.is_visible(),
                        label: Some(list_item.accessible_label().to_string()),
                        description: Some(list_item.accessible_description().to_string()),
                        tile: tile.frame.clone(),
                    },
                ))
            })
            .collect();
        shown.sort_by_key(|(position, _)| *position);
        shown
    }

    /// The tile marked current, for tests.
    #[cfg(test)]
    pub(super) fn current(&self) -> Option<u32> {
        Some(self.selection.selected()).filter(|selected| *selected != gtk::INVALID_LIST_POSITION)
    }

    /// Whether the row is gliding, for tests.
    #[cfg(test)]
    pub(super) fn glides(&self) -> bool {
        self.glide.is_moving()
    }
}

/// A tile as it shows, for tests.
#[cfg(test)]
#[derive(Debug, Clone)]
pub(in crate::window) struct ShownTile {
    pub(in crate::window) thumbnail: bool,
    pub(in crate::window) badge: bool,
    pub(in crate::window) play: bool,
    pub(in crate::window) label: Option<String>,
    pub(in crate::window) description: Option<String>,
    pub(in crate::window) tile: gtk::Overlay,
}

/// The steps to the next items (to the ones before, below 0) that a
/// scroll of (`across`, `down`) in `unit` over the row adds to `pending`,
/// the part of a step a touchpad's swipe has added up, and the part left;
/// `None` for a scroll more sideways than up or down, which is the row's
/// own. A swipe that turns starts afresh.
fn wheel_steps(pending: f64, (across, down): (f64, f64), unit: gtk::gdk::ScrollUnit) -> Option<(i32, f64)> {
    if down.abs() <= across.abs() {
        return None;
    }
    // Counted as a zoom's notches are, up a positive step and its part.
    let pending = if pending * down > 0.0 { 0.0 } else { pending };
    let (steps, left) = crate::window::view_zoom::zoom_steps(pending, down, unit);
    Some((-steps, left))
}

/// Stops the row gliding, as the user scrolls it.
fn stop_gliding(glide: &Glide, tick: &RefCell<Option<gtk::TickCallbackId>>) {
    glide.forget();
    if let Some(tick) = tick.take() {
        tick.remove();
    }
}

/// The tile of `list_item`.
fn tile_of(tiles: &RefCell<Vec<Rc<Tile>>>, list_item: &gtk::ListItem) -> Option<Rc<Tile>> {
    tiles
        .borrow()
        .iter()
        .find(|tile| tile.list_item.upgrade().as_ref() == Some(list_item))
        .cloned()
}

/// The place of the tile that holds `widget`, if one does.
fn position_at(tiles: &RefCell<Vec<Rc<Tile>>>, widget: &gtk::Widget) -> Option<u32> {
    tiles.borrow().iter().find_map(|tile| {
        let row = tile.frame.parent()?;
        let list_item = tile.list_item.upgrade()?;
        list_item.item()?;
        // The list's own widget around the row takes the keyboard.
        let holder = row.parent();
        (widget == &row || holder.as_ref() == Some(widget) || widget.is_ancestor(&row))
            .then(|| list_item.position())
    })
}

/// Where the row scrolls to for `coming`'s tile, once the tile is laid
/// out.
fn place_for(
    tiles: &RefCell<Vec<Rc<Tile>>>,
    list: &gtk::ListView,
    adjustment: &gtk::Adjustment,
    coming: Coming,
) -> Option<f64> {
    let frame = tiles.borrow().iter().find_map(|tile| {
        let list_item = tile.list_item.upgrade()?;
        (list_item.item().is_some() && list_item.position() == coming.index && tile.frame.is_mapped())
            .then(|| tile.frame.clone())
    })?;
    let bounds = frame.compute_bounds(list)?;
    if bounds.width() < 1.0 {
        return None;
    }
    let (here, page) = (adjustment.value(), adjustment.page_size());
    let start = here + f64::from(bounds.x());
    let end = start + f64::from(bounds.width());
    let target = if coming.to_middle {
        (start + end - page) / 2.0
    } else {
        here.max(end + FADES - page).min(start - FADES)
    };
    let most = (adjustment.upper() - page).max(adjustment.lower());
    Some(target.clamp(adjustment.lower(), most))
}

/// Shows `item` in `tile`: its icon at once, its thumbnail from memory at
/// once or read once the tile has stayed bound [`SETTLE`]; the play mark,
/// the cloud, a new group's line, and its names.
fn bind_tile(
    tile: &Rc<Tile>,
    list_item: &gtk::ListItem,
    item: &FileItem,
    asked: Thumbnails,
    group: Option<&GroupTitle>,
    model: &gtk::FilterListModel,
) {
    tile.let_go();
    let entry = item.entry();
    tile.uri.replace(Some(entry.uri.clone()));
    tile.picture.set_paintable(None::<&gtk::gdk::Paintable>);
    tile.picture.set_visible(false);
    tile.badge.set_visible(false);
    tile.icon.set_art(item.art(), ICON);
    tile.icon.set_visible(true);
    let family = entry.content_type.as_deref().unwrap_or_default();
    tile.play
        .set_visible(!entry.is_dir && (family.starts_with("video/") || family.starts_with("audio/")));
    tile.cloud.set_visible(crate::online_only::is_online_only(entry));
    // A new group starts after a gap and a line; its first tile names it.
    let position = list_item.position();
    let group_name = group
        .filter(|_| model.section(position).0 == position)
        .and_then(|group| group(item));
    tile.divider.set_visible(group_name.is_some() && position > 0);
    let tooltip = match &group_name {
        Some(group) => format!("{}\n{group}", entry.name),
        None => entry.name.clone(),
    };
    tile.frame.set_tooltip_text(Some(&tooltip));
    list_item.set_accessible_label(&entry.name);
    list_item.set_accessible_description(&tile_description(entry));

    let pixels = asked.pixels(tile.frame.scale_factor().max(1));
    let frame = tile.frame.downgrade();
    let Some(request) = asked
        .previews
        .request(entry, pixels)
        .map(|request| thumbnails::PreviewRequest {
            on_screen: OnScreen::new(move || frame.upgrade().is_some_and(|frame| frame.is_mapped())),
            ..request
        })
    else {
        return;
    };
    if let Some(texture) = thumbnails::kept_preview(&request) {
        tile.show_thumbnail(&texture, item);
        return;
    }
    let (weak, item, uri) = (Rc::downgrade(tile), item.clone(), entry.uri.clone());
    let task = glib::spawn_future_local(async move {
        glib::timeout_future(SETTLE).await;
        let texture = thumbnails::preview(request).await;
        let (Some(tile), Some(texture)) = (weak.upgrade(), texture) else {
            return;
        };
        if tile.uri.borrow().as_deref() == Some(uri.as_str()) {
            tile.show_thumbnail(&texture, &item);
        }
    });
    tile.task.replace(Some(task));
}

impl BrowserWindow {
    /// Shows a tile's file as ‹ and › do, keeping the keyboard on the
    /// tile chosen with Space, which on the file shown closes the card as
    /// Space does elsewhere; Enter opens it and closes, as Enter on the
    /// file shown does (§9).
    pub(super) fn show_quick_tile(&self, position: u32, choice: Choice) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let index = position as usize;
        if choice == Choice::Click {
            preview.filmstrip.note_click(position);
        }
        if self.quick_preview_place().map(|(shown, _)| shown) != Some(index) {
            self.show_quick_preview_at(index);
        } else if choice == Choice::Space {
            self.quick_preview_space();
            return;
        }
        match choice {
            Choice::Click => {}
            Choice::Space => preview.filmstrip.focus_tile(position),
            Choice::Enter => self.open_quick_previewed(),
        }
    }

    /// Shows or hides the filmstrip as Settings, the card's height and the
    /// items have it, and its toggle in the title bar: docked under the controls
    /// in a card at least [`TALL_CARD`] tall, floating in Fill window at
    /// least [`TALL_LAYER`] tall, and only with several items.
    pub(super) fn show_quick_filmstrip(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let on = self.context().settings_data().preferences.quick_preview_filmstrip;
        let room = preview.controls_filmstrip_room();
        let several = preview.filmstrip.model.n_items() > 1;
        preview.show_strip_toggle(on, room);
        preview
            .filmstrip
            .root
            .set_visible(on && room && several && preview.layer.is_shown());
        preview
            .chrome
            .strip_pin
            .set_visible(preview.layer.fills() && preview.filmstrip.root.is_visible());
        self.refresh_quick_chrome();
    }

    /// Ctrl+B shows or hides the filmstrip, as Gwenview's; Ctrl+Home and
    /// Ctrl+End go to the first and the last item. Whether `key` was one
    /// of them.
    pub(super) fn quick_filmstrip_key(&self, key: gtk::gdk::Key) -> bool {
        use gtk::gdk::Key;
        match key.to_lower() {
            Key::b => self.toggle_quick_filmstrip(),
            Key::Home | Key::KP_Home => {
                if self.quick_preview_place().is_some_and(|(index, _)| index > 0) {
                    self.show_quick_preview_at(0);
                }
            }
            Key::End | Key::KP_End => {
                let place = self.quick_preview_place();
                if let Some((_, count)) = place.filter(|(index, count)| index + 1 < *count) {
                    self.show_quick_preview_at(count - 1);
                }
            }
            _ => return false,
        }
        true
    }

    /// Ctrl+B and the title bar's toggle: shows or hides the filmstrip, for this
    /// and every later card, and saves the choice.
    pub(super) fn toggle_quick_filmstrip(&self) {
        let on = !self.context().settings_data().preferences.quick_preview_filmstrip;
        let update = ox_core::settings::PreferencesUpdate {
            quick_preview_filmstrip: Some(on),
            ..ox_core::settings::PreferencesUpdate::default()
        };
        self.context()
            .update_preferences(update, self.preference_failure_reply());
        // Shown at once; the saved choice follows in every window.
        if let Some(preview) = self.quick_preview() {
            preview.show_strip_toggle(on, preview.controls_filmstrip_room());
        }
    }

    /// The title bar's "Show only files with a preview": goes through only
    /// those, or every file again, and saves the choice.
    pub(super) fn toggle_quick_only_previewable(&self, only: bool) {
        let update = ox_core::settings::PreferencesUpdate {
            quick_preview_only_previewable: Some(only),
            ..ox_core::settings::PreferencesUpdate::default()
        };
        self.context()
            .update_preferences(update, self.preference_failure_reply());
        self.follow_quick_only_previewable(only);
    }

    /// Goes through only the files with a preview, or every item: the
    /// file shown stays, "n of m" counts again and its tile comes to the
    /// middle.
    pub(super) fn follow_quick_only_previewable(&self, only: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        preview.show_only_previewable(only);
        preview.filmstrip.set_only_previewable(only);
        if preview.layer.is_shown() {
            self.show_quick_place();
        }
    }

    /// Follows Settings' filmstrip and "only files with a preview".
    pub(in crate::window) fn follow_quick_preview_preferences(
        &self,
        preferences: &ox_core::settings::Preferences,
    ) {
        self.follow_quick_only_previewable(preferences.quick_preview_only_previewable);
        self.show_quick_filmstrip();
    }

    /// Whether the filmstrip glides to another place in Fill window, for
    /// tests.
    #[cfg(test)]
    pub(in crate::window) fn quick_filmstrip_glides(&self) -> bool {
        self.quick_preview().is_some_and(QuickPreview::strip_glide)
    }

    /// The filmstrip's tiles, the current one and whether it glides, for
    /// tests.
    #[cfg(test)]
    pub(in crate::window) fn quick_filmstrip(&self) -> Option<QuickFilmstrip> {
        let preview = self.quick_preview()?;
        let strip = &preview.filmstrip;
        let (pin, place) = preview.strip_pin();
        Some(QuickFilmstrip {
            pin,
            place,
            shown: strip.root.is_visible(),
            docked: strip
                .root
                .parent()
                .is_some_and(|parent| parent != *preview.stage.upcast_ref::<gtk::Widget>()),
            tiles: strip.shown_tiles(),
            current: strip.current(),
            glides: strip.glides(),
            scrolled: strip.list.hadjustment().map_or(0.0, |row| row.value()),
            root: strip.root.clone(),
            bar: strip.bar.clone(),
            count: strip.model.n_items(),
        })
    }

    /// Puts the keyboard on the filmstrip's current tile, as Tab does,
    /// for tests.
    #[cfg(test)]
    pub(in crate::window) fn focus_quick_filmstrip(&self) {
        if let Some(preview) = self.quick_preview() {
            preview.filmstrip.list.grab_focus();
            preview.filmstrip.focus_current();
        }
    }
}

/// The filmstrip as it shows, for tests.
#[cfg(test)]
#[derive(Debug)]
pub(in crate::window) struct QuickFilmstrip {
    /// Fill window's "Keep the filmstrip shown", and where its pill is.
    pub(in crate::window) pin: gtk::ToggleButton,
    pub(in crate::window) place: Option<(i32, i32, i32, i32)>,
    pub(in crate::window) shown: bool,
    pub(in crate::window) docked: bool,
    pub(in crate::window) tiles: Vec<(u32, ShownTile)>,
    pub(in crate::window) current: Option<u32>,
    pub(in crate::window) glides: bool,
    /// How far the row is scrolled.
    pub(in crate::window) scrolled: f64,
    pub(in crate::window) root: gtk::Overlay,
    pub(in crate::window) bar: gtk::Scrollbar,
    pub(in crate::window) count: u32,
}

impl QuickPreview {
    /// Whether the card has room for the filmstrip now (§4).
    pub(super) fn controls_filmstrip_room(&self) -> bool {
        let (card_height, layer_height) = self.heights.get();
        if self.layer.fills() {
            layer_height >= TALL_LAYER
        } else {
            card_height >= TALL_CARD
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wheel over the row steps a notch at a time and a touchpad's
    /// swipe by each 50 px it adds up; a swipe more sideways than up or
    /// down is the row's, and one that turns starts afresh (#80).
    #[test]
    fn the_wheel_steps_and_a_sideways_swipe_scrolls() {
        use gtk::gdk::ScrollUnit::{Surface, Wheel};
        assert_eq!(
            wheel_steps(0.0, (0.0, 1.0), Wheel),
            Some((1, 0.0)),
            "a notch down: next"
        );
        assert_eq!(
            wheel_steps(0.0, (0.0, -1.0), Wheel),
            Some((-1, 0.0)),
            "up: the one before"
        );
        assert_eq!(wheel_steps(0.0, (0.0, 0.0), Wheel), None, "no scroll");
        assert_eq!(
            wheel_steps(0.0, (1.0, 0.0), Wheel),
            None,
            "a tilting wheel scrolls the row"
        );
        // A touchpad: a sideways swipe a little up or down scrolls the row.
        assert_eq!(wheel_steps(0.4, (-12.0, 3.0), Surface), None);
        assert_eq!(wheel_steps(0.0, (5.0, -5.0), Surface), None, "as much each way");
        // Down by 30 px and then 30 more: one step, 10 px of the next left.
        let (steps, left) = wheel_steps(0.0, (2.0, 30.0), Surface).expect("down");
        assert_eq!(steps, 0);
        let (steps, left) = wheel_steps(left, (0.0, 30.0), Surface).expect("down");
        assert_eq!(steps, 1);
        assert!((left + 0.2).abs() < 1e-9, "{left}");
        // Turned up, what went down is dropped: 40 px up is no step yet.
        let (steps, left) = wheel_steps(left, (0.0, -40.0), Surface).expect("up");
        assert_eq!(steps, 0);
        assert!((left - 0.8).abs() < 1e-9, "{left}");
        assert_eq!(
            wheel_steps(0.0, (0.0, 120.0), Surface).map(|(steps, _)| steps),
            Some(2)
        );
    }

    /// A tile asks its thumbnail at the icon view's size where that covers
    /// it, so the one the view keeps shows at once; else at twice its own.
    #[test]
    fn a_tile_asks_at_the_icon_views_size_where_it_covers() {
        let at = |view_icon| Thumbnails {
            previews: PreviewPolicy::default(),
            view_icon,
        };
        assert_eq!(at(Some(96)).pixels(1), 96, "Large icons");
        assert_eq!(at(Some(256)).pixels(2), 512, "Extra large icons, doubled");
        assert_eq!(at(Some(48)).pixels(1), 112, "Medium icons are too small");
        assert_eq!(at(None).pixels(2), 224, "no icon view");
    }

    fn entry(name: &str, content_type: &str, is_dir: bool) -> Entry {
        let mut entry = if is_dir {
            crate::test_support::folder_entry(name)
        } else {
            crate::test_support::file_entry(name)
        };
        entry.content_type = Some(content_type.to_owned());
        entry
    }

    /// The scope goes through every item, or the selected ones it was
    /// opened on; with only files with a preview, it leaves out folders,
    /// archives and files nothing reads, but never the item shown.
    ///
    /// parity: PROP-012
    #[gtk::test]
    fn the_scope_keeps_the_selection_and_the_files_with_a_preview() {
        let photo = entry("Harbor.jpg", "image/jpeg", false);
        let folder = entry("Drafts", "inode/directory", true);
        let archive = entry("Backup.zip", "application/zip", false);
        let unknown = entry("Data.bin", "application/octet-stream", false);
        let mut scope = Scope::default();
        for item in [&photo, &folder, &archive, &unknown] {
            assert!(scope.holds(item), "every item: {}", item.name);
        }

        scope.only_previewable = true;
        assert!(scope.holds(&photo), "a picture has a preview");
        for item in [&folder, &archive, &unknown] {
            assert!(!scope.holds(item), "left out: {}", item.name);
        }
        scope.shown = Some(archive.uri.clone());
        assert!(scope.holds(&archive), "the item shown stays");
        assert!(!scope.holds(&unknown));

        scope.only_previewable = false;
        scope.steps = Some(HashSet::from([photo.uri.clone(), unknown.uri.clone()]));
        assert!(scope.holds(&photo) && scope.holds(&unknown), "the selection");
        assert!(!scope.holds(&folder) && !scope.holds(&archive), "not selected");
        scope.only_previewable = true;
        assert!(scope.holds(&photo) && !scope.holds(&unknown), "both rules");
    }
}
