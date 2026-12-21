// SPDX-License-Identifier: AGPL-3.0-only
//! Fill window's bars (#43): the card's header (the title bar) and its
//! controls float over the preview, and show only while they are wanted
//! (the owner's rules of 2026-12-20).
//!
//! * The controls show while the pointer is in their band, from 12 px
//!   above them to the bottom, or the keyboard is in them (focus drawn,
//!   not a button merely clicked), or a popup of theirs is open, and fade
//!   3 s after it leaves, for every kind of file. Moving the pointer
//!   elsewhere never brings them back. Entering Fill window shows them
//!   for those 3 s.
//! * The title bar shows likewise once the pointer has rested 300 ms in
//!   the top 74 px.
//! * Each has a pin on its top-right corner, a 20 px round button 4 px
//!   outside it that takes no width: pinned, it never fades. The title
//!   bar starts pinned; both pins are kept until the window closes.
//! * The controls sit centred at their own width. While in use (the
//!   pointer in their band, the keyboard in them, or a step in the last
//!   1.5 s) their right end stays put, so ‹ and › never move under the
//!   pointer: they grow only leftward and never shrink; left alone they
//!   settle, centred, at their own width. They glide there over 220 ms
//!   ([`super::layer::Glide`]), at once with reduced motion.
//! * While a video plays, the pointer hides after 3 s at rest.
//!
//! Pages, text and code keep room under the controls and the pinned
//! title bar, so their ends can be read.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use ox_core::i18n::gettext;

use super::layer::{self, Glide};
use super::{BrowserWindow, QuickPreview, Shows, CONTROLS_HEIGHT, HEADER_HEIGHT};
use crate::icons::{self, Icon};

/// How long a bar stays after the pointer leaves its band, and the
/// pointer at rest over a playing video.
pub(super) const HIDE_AFTER: Duration = Duration::from_secs(3);

/// How long the pointer rests in the top band before the title bar
/// shows.
const REST: Duration = Duration::from_millis(300);

/// The top band, from the window's top.
const TOP_BAND: f64 = 74.0;

/// How far above the controls their band starts.
const ABOVE_CONTROLS: f64 = 12.0;

/// How long after a step the controls keep their right end.
const AFTER_STEP: Duration = Duration::from_millis(1500);

/// The bars' distance from the window's edges.
const EDGE: i32 = 12;

/// The narrowest floating controls (§3.1).
const LEAST_WIDTH: i32 = 296;

/// A pin's size, and how far it stands outside its bar's corner.
const PIN: i32 = 20;
const PIN_OUT: i32 = 4;

/// How long the controls glide to a new width or place.
const GLIDE: Duration = Duration::from_millis(220);

/// The room pages and text keep under the controls, over their height.
const BELOW_TEXT: i32 = 24;

/// The bars' state in Fill window.
#[derive(Debug)]
pub(super) struct Chrome {
    /// "Keep the controls shown".
    pub(super) controls_pin: gtk::ToggleButton,
    /// "Keep the title bar shown", on at first.
    pub(super) title_pin: gtk::ToggleButton,
    /// The pointer is in the controls' band, in the top band, and has
    /// rested there.
    in_bottom: Cell<bool>,
    in_top: Cell<bool>,
    top_rested: Cell<bool>,
    /// The waits before the controls and the title bar fade, before the
    /// pointer counts as resting in the top band, before the pointer
    /// hides, and before a step stops keeping the controls' right end.
    controls_wait: RefCell<Option<glib::SourceId>>,
    title_wait: RefCell<Option<glib::SourceId>>,
    rest_wait: RefCell<Option<glib::SourceId>>,
    pointer_wait: RefCell<Option<glib::SourceId>>,
    step_wait: RefCell<Option<glib::SourceId>>,
    /// When the user last stepped to another item.
    last_step: Cell<Option<Instant>>,
    /// Where the controls go, and where they are drawn now.
    controls_place: Cell<Option<(i32, i32, i32, i32)>>,
    controls_glide: Glide,
}

/// A pin: a small round button, its pin filled in the accent while on.
fn pin(on_tip: &str, off_tip: &str, active: bool) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .width_request(PIN)
        .height_request(PIN)
        .active(active)
        .focus_on_click(false)
        .visible(false)
        .css_classes(["quick-preview-pin"])
        .build();
    let (on_tip, off_tip) = (on_tip.to_owned(), off_tip.to_owned());
    let show = move |button: &gtk::ToggleButton| {
        let (icon, tip) = if button.is_active() {
            (Icon::Pin12Filled, &off_tip)
        } else {
            (Icon::Pin12, &on_tip)
        };
        button.set_child(Some(&icons::image(icon, 12)));
        button.set_tooltip_text(Some(tip));
        button.update_property(&[gtk::accessible::Property::Label(&on_tip)]);
        button.update_state(&[gtk::accessible::State::Pressed(if button.is_active() {
            gtk::AccessibleTristate::True
        } else {
            gtk::AccessibleTristate::False
        })]);
    };
    show(&button);
    button.connect_toggled(show);
    button
}

impl Chrome {
    pub(super) fn new() -> Self {
        Self {
            controls_pin: pin(
                &gettext("Keep the controls shown"),
                &gettext("Let the controls hide"),
                false,
            ),
            title_pin: pin(
                &gettext("Keep the title bar shown"),
                &gettext("Let the title bar hide"),
                true,
            ),
            in_bottom: Cell::new(false),
            in_top: Cell::new(false),
            top_rested: Cell::new(false),
            controls_wait: RefCell::default(),
            title_wait: RefCell::default(),
            rest_wait: RefCell::default(),
            pointer_wait: RefCell::default(),
            step_wait: RefCell::default(),
            last_step: Cell::new(None),
            controls_place: Cell::new(None),
            controls_glide: Glide::default(),
        }
    }

    /// Stops every wait, as the card closes or leaves Fill window.
    pub(super) fn stop_waiting(&self) {
        for wait in [
            &self.controls_wait,
            &self.title_wait,
            &self.rest_wait,
            &self.pointer_wait,
            &self.step_wait,
        ] {
            if let Some(source) = wait.take() {
                source.remove();
            }
        }
        self.in_bottom.set(false);
        self.in_top.set(false);
        self.top_rested.set(false);
        self.last_step.set(None);
        self.controls_glide.forget();
        self.controls_place.set(None);
    }

    /// Notes a step to another item: the controls keep their right end a
    /// while.
    pub(super) fn note_step(&self) {
        self.last_step.set(Some(Instant::now()));
    }

    /// Whether a step was in the last [`AFTER_STEP`].
    fn stepped_lately(&self) -> bool {
        self.last_step
            .get()
            .is_some_and(|step| step.elapsed() < AFTER_STEP)
    }
}

/// Whether the keyboard is in `widget`, its focus drawn: a button merely
/// clicked, which keeps the focus, does not count (owner, 2026-12-20).
fn keyboard_in(window: &BrowserWindow, widget: &impl IsA<gtk::Widget>) -> bool {
    let widget = widget.as_ref();
    window.gets_focus_visible()
        && GtkWindowExt::focus(window).is_some_and(|focus| focus == *widget || focus.is_ancestor(widget))
}

/// Shows a floating bar, or lets it fade; faded, it takes no clicks.
fn show_bar(widget: &impl IsA<gtk::Widget>, shown: bool) {
    let widget = widget.as_ref();
    crate::window::widget_tree::toggle_class(widget, "idle", !shown);
    widget.set_can_target(shown);
}

impl BrowserWindow {
    /// Makes the card fill the window, edge to edge on a heavy smoke, its
    /// header and controls floating over the preview, or sit inside its
    /// margins again; a recording's frames follow its size.
    pub(super) fn fill_with_quick_preview(&self, fills: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let (icon, tip) = if fills {
            (Icon::FullScreenMinimize, gettext("Exit fill window (F)"))
        } else {
            (Icon::FullScreenMaximize, gettext("Fill window (F)"))
        };
        preview.fill.set_child(Some(&icons::image(icon, super::GLYPH)));
        preview.fill.set_tooltip_text(Some(&tip));
        preview.layer.set_fills(fills);
        preview.chrome.stop_waiting();
        // A pointer hidden over a playing video shows again at once.
        self.show_quick_pointer();
        let bar = preview.controls.widget();
        let header = &preview.header;
        let floats = bar.parent().as_ref() == Some(preview.stage.upcast_ref());
        let card = preview.layer.card().and_downcast::<gtk::Box>();
        if fills && !floats {
            if let Some(card) = &card {
                card.remove(bar);
                card.remove(header);
            }
            header.set_valign(gtk::Align::Start);
            header.add_css_class("floating");
            preview.stage.add_overlay(header);
            preview.stage.add_overlay(bar);
            preview.stage.add_overlay(&preview.chrome.title_pin);
            preview.stage.add_overlay(&preview.chrome.controls_pin);
        } else if !fills && floats {
            for pin in [&preview.chrome.title_pin, &preview.chrome.controls_pin] {
                preview.stage.remove_overlay(pin);
            }
            preview.stage.remove_overlay(bar);
            preview.stage.remove_overlay(header);
            header.set_valign(gtk::Align::Fill);
            header.remove_css_class("floating");
            if let Some(card) = &card {
                card.prepend(header);
                card.insert_child_after(bar, Some(&preview.neighbours));
            }
        }
        preview.controls.set_floating(fills);
        for pin in [&preview.chrome.title_pin, &preview.chrome.controls_pin] {
            pin.set_visible(fills);
        }
        preview.place_label.set_visible(fills);
        self.show_quick_header_lines();
        if fills {
            // Shown as it fills the window, then left to fade.
            self.wait_to_hide_quick_controls();
        }
        self.keep_room_under_quick_bars();
        preview.fit_player(self.scale_factor().max(1));
        self.refresh_quick_chrome();
    }

    /// Shows or fades each floating bar as the rules of the module say,
    /// and lays them out again; docked, every bar shows.
    pub(super) fn refresh_quick_chrome(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let bar = preview.controls.widget();
        let chrome = &preview.chrome;
        if !preview.layer.fills() {
            show_bar(bar, true);
            show_bar(&preview.header, true);
            return;
        }
        let controls = chrome.controls_pin.is_active()
            || chrome.in_bottom.get()
            || keyboard_in(self, bar)
            || keyboard_in(self, &chrome.controls_pin)
            || preview.controls.has_open_popup()
            || chrome.controls_wait.borrow().is_some();
        let title = chrome.title_pin.is_active()
            || chrome.top_rested.get()
            || keyboard_in(self, &preview.header)
            || keyboard_in(self, &chrome.title_pin)
            || preview.open_with.is_active()
            || chrome.title_wait.borrow().is_some();
        show_bar(bar, controls);
        show_bar(&chrome.controls_pin, controls);
        show_bar(&preview.header, title);
        show_bar(&chrome.title_pin, title);
        preview.stage.queue_allocate();
    }

    /// Lets the controls show [`HIDE_AFTER`] more, then fade unless still
    /// wanted.
    fn wait_to_hide_quick_controls(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let window = self.downgrade();
        let wait = glib::timeout_add_local_once(HIDE_AFTER, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(preview) = window.quick_preview() {
                preview.chrome.controls_wait.replace(None);
            }
            window.refresh_quick_chrome();
        });
        if let Some(before) = preview.chrome.controls_wait.replace(Some(wait)) {
            before.remove();
        }
    }

    /// Lets the title bar show [`HIDE_AFTER`] more.
    fn wait_to_hide_quick_title(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let window = self.downgrade();
        let wait = glib::timeout_add_local_once(HIDE_AFTER, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(preview) = window.quick_preview() {
                preview.chrome.title_wait.replace(None);
            }
            window.refresh_quick_chrome();
        });
        if let Some(before) = preview.chrome.title_wait.replace(Some(wait)) {
            before.remove();
        }
    }

    /// The pointer moved to (`x`, `y`) on the layer: into or out of a
    /// bar's band; over a playing video it shows again.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a point in the window, well inside f32"
    )]
    pub(in crate::window) fn quick_pointer_moved(&self, x: f64, y: f64) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        preview.layer.set_cursor(None);
        if !preview.layer.fills() {
            return;
        }
        let point = preview
            .layer
            .compute_point(&preview.stage, &gtk::graphene::Point::new(x as f32, y as f32))
            .map_or((x, y), |point| (f64::from(point.x()), f64::from(point.y())));
        let chrome = &preview.chrome;
        let controls_top = chrome.controls_place.get().map_or_else(
            || f64::from(preview.stage.height() - CONTROLS_HEIGHT - EDGE),
            |(_, top, _, _)| f64::from(top),
        );
        self.pointer_in_quick_bands(point.1 >= controls_top - ABOVE_CONTROLS, point.1 < TOP_BAND);
        self.hide_quick_pointer_later();
    }

    /// The pointer left the layer: out of both bands.
    pub(in crate::window) fn quick_pointer_left(&self) {
        self.pointer_in_quick_bands(false, false);
    }

    /// Notes whether the pointer is in the controls' band and the top
    /// band, starting the waits as it comes and goes.
    fn pointer_in_quick_bands(&self, bottom: bool, top: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let chrome = &preview.chrome;
        if chrome.in_bottom.replace(bottom) && !bottom {
            self.wait_to_hide_quick_controls();
        }
        let was_top = chrome.in_top.replace(top);
        if top && !was_top {
            let window = self.downgrade();
            let rest = glib::timeout_add_local_once(REST, move || {
                let Some(window) = window.upgrade() else {
                    return;
                };
                if let Some(preview) = window.quick_preview() {
                    preview.chrome.rest_wait.replace(None);
                    preview.chrome.top_rested.set(true);
                }
                window.refresh_quick_chrome();
            });
            if let Some(before) = chrome.rest_wait.replace(Some(rest)) {
                before.remove();
            }
        } else if !top && was_top {
            if let Some(rest) = chrome.rest_wait.take() {
                rest.remove();
            }
            if chrome.top_rested.replace(false) {
                self.wait_to_hide_quick_title();
            }
        }
        self.refresh_quick_chrome();
    }

    /// Shows the pointer again at once, and stops waiting to hide it: on
    /// a pause, or out of Fill window.
    pub(in crate::window) fn show_quick_pointer(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        if let Some(wait) = preview.chrome.pointer_wait.take() {
            wait.remove();
        }
        preview.layer.set_cursor(None);
    }

    /// Whether the pointer may hide: over a playing video in Fill window,
    /// never while it rests in a floating bar's band.
    fn quick_pointer_may_hide(&self) -> bool {
        let Some(preview) = self.quick_preview() else {
            return false;
        };
        let state = preview.state.borrow();
        preview.layer.fills()
            && !preview.chrome.in_bottom.get()
            && !preview.chrome.in_top.get()
            && state.shows == Some(Shows::Player)
            && preview.controls.shown_tools() == super::Tools::Video
            && state.player.as_ref().is_some_and(MediaStreamExt::is_playing)
    }

    /// Hides the pointer over a playing video once it rests
    /// [`HIDE_AFTER`].
    fn hide_quick_pointer_later(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        if let Some(before) = preview.chrome.pointer_wait.take() {
            before.remove();
        }
        if !self.quick_pointer_may_hide() {
            return;
        }
        let window = self.downgrade();
        let wait = glib::timeout_add_local_once(HIDE_AFTER, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            let Some(preview) = window.quick_preview() else {
                return;
            };
            preview.chrome.pointer_wait.replace(None);
            if window.quick_pointer_may_hide() {
                preview.layer.set_cursor_from_name(Some("none"));
            }
        });
        preview.chrome.pointer_wait.replace(Some(wait));
    }

    /// A step to another item: the controls keep their right end a while,
    /// then settle.
    pub(super) fn note_quick_step(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        preview.chrome.note_step();
        let window = self.downgrade();
        let wait = glib::timeout_add_local_once(AFTER_STEP, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(preview) = window.quick_preview() {
                preview.chrome.step_wait.replace(None);
                preview.stage.queue_allocate();
            }
        });
        if let Some(before) = preview.chrome.step_wait.replace(Some(wait)) {
            before.remove();
        }
    }

    /// Where the stage puts `child` floating over the preview: the
    /// controls and the pins; the title bar takes its own place.
    pub(super) fn place_quick_chrome(
        &self,
        stage: &gtk::Overlay,
        child: &gtk::Widget,
    ) -> Option<gtk::Allocation> {
        let preview = self.quick_preview()?;
        let chrome = &preview.chrome;
        let bar = preview.controls.widget();
        if child == bar.upcast_ref::<gtk::Widget>() {
            return Some(self.place_quick_controls(stage, bar));
        }
        if child == chrome.controls_pin.upcast_ref::<gtk::Widget>() {
            let (x, y, width, _) = chrome.controls_place.get()?;
            return Some(gtk::Allocation::new(
                x + width - PIN + PIN_OUT,
                y - PIN_OUT,
                PIN,
                PIN,
            ));
        }
        if child == chrome.title_pin.upcast_ref::<gtk::Widget>() {
            let right = stage.width() - EDGE;
            return Some(gtk::Allocation::new(
                right - PIN + PIN_OUT,
                EDGE - PIN_OUT,
                PIN,
                PIN,
            ));
        }
        None
    }

    /// The floating controls' place: centred at their own width; while in
    /// use, their right end where it was, only ever wider.
    fn place_quick_controls(&self, stage: &gtk::Overlay, bar: &gtk::Box) -> gtk::Allocation {
        let preview = self.quick_preview().expect("the card is placing its controls");
        let chrome = &preview.chrome;
        let room = (stage.width() - 2 * EDGE).max(1);
        let (least, natural, _, _) = bar.measure(gtk::Orientation::Horizontal, -1);
        // A recording's position runs as wide as the panel may be (§3.2).
        let wanted = if preview.controls.shown_tools().plays() {
            super::FLOATING_MOST
        } else {
            natural
        };
        let mut width = wanted.max(LEAST_WIDTH.min(room)).min(room).max(least);
        let in_use = chrome.in_bottom.get() || keyboard_in(self, bar) || chrome.stepped_lately();
        let place = chrome.controls_place.get().filter(|_| in_use);
        let x = if let Some((x, _, before, _)) = place {
            let right = x + before;
            width = width.max(before).min(room).max(least);
            (right - width).max(EDGE)
        } else {
            (stage.width() - width) / 2
        };
        let height = bar.measure(gtk::Orientation::Vertical, width).1;
        let target = (x, stage.height() - height - EDGE, width, height);
        chrome.controls_place.set(Some(target));
        let target = (
            f64::from(target.0),
            f64::from(target.1),
            f64::from(target.2),
            f64::from(target.3),
        );
        let instant = layer::reduces_motion(stage);
        layer::whole(chrome.controls_glide.place(stage, target, GLIDE, instant))
    }

    /// Keeps room under the floating bars ([`QuickPreview::keep_room_under_bars`]).
    pub(super) fn keep_room_under_quick_bars(&self) {
        if let Some(preview) = self.quick_preview() {
            preview.keep_room_under_bars();
        }
    }
}

impl QuickPreview {
    /// Keeps room under the floating controls and the pinned title bar for
    /// pages, text, code, tables and archives, whose ends must be read;
    /// none docked.
    pub(super) fn keep_room_under_bars(&self) {
        let fills = self.layer.fills();
        let scrolls = matches!(
            self.state.borrow().shows,
            Some(Shows::Pane | Shows::Code | Shows::Table | Shows::Archive)
        );
        let bottom = if fills && scrolls {
            CONTROLS_HEIGHT + EDGE + BELOW_TEXT
        } else {
            0
        };
        let top = if fills && self.chrome.title_pin.is_active() {
            HEADER_HEIGHT + EDGE
        } else {
            0
        };
        if self.middle.margin_bottom() != bottom {
            self.middle.set_margin_bottom(bottom);
        }
        if self.middle.margin_top() != top {
            self.middle.set_margin_top(top);
        }
    }

    /// The pins, for tests: the controls' and the title bar's.
    #[cfg(test)]
    pub(super) fn pins(&self) -> (gtk::ToggleButton, gtk::ToggleButton) {
        (self.chrome.controls_pin.clone(), self.chrome.title_pin.clone())
    }

    /// Whether the floating controls are gliding, for tests.
    #[cfg(test)]
    pub(super) fn controls_glide(&self) -> bool {
        self.chrome.controls_glide.is_moving()
    }

    /// The pointer's name over the layer: `None` shown, `"none"` hidden,
    /// for tests.
    #[cfg(test)]
    pub(super) fn pointer_name(&self) -> Option<String> {
        self.layer
            .cursor()
            .and_then(|cursor| cursor.name())
            .map(|name| name.to_string())
    }

    /// Where the floating controls go, for tests.
    #[cfg(test)]
    pub(super) fn controls_place(&self) -> Option<(i32, i32, i32, i32)> {
        self.chrome.controls_place.get()
    }
}
