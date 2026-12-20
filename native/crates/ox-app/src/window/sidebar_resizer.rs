// SPDX-License-Identifier: AGPL-3.0-only
//! The sidebar resizer as a keyboard and screen-reader control.
//!
//! Ports `#sidebar-resizer` and the keys of `setupSidebarResize` in
//! `v2.0.0:desktop/ui/app.js`. The pointer drags the handle of the workspace's
//! `GtkPaned`, with no tooltip, as Windows' pane divider has none; saving
//! a dragged width is [`super::preferences`]'. A double-click on the
//! handle fits the sidebar to its rows ([`super::sidebar::Sidebar::width_for_contents`])
//! and saves the width, as a double-click on a column divider fits the
//! column, while Settings' "Double-click a pane's edge to fit it to its
//! contents" is on; off, as in Windows 11, where it does nothing, the
//! second press is a press like the first. The paned's own drag claims
//! every press on its handle, which cancels a click gesture's count
//! before a second press, so the presses are counted above the paned,
//! before its drag sees them, and the second press of a double-click
//! goes no further: the paned never starts a drag with it, so a shake of
//! the hand cannot move the edge away again.
//! GTK gives that handle a generic role it cannot change, so a separator
//! of no width beside it (`sidebar_resizer` in `window.ui`) stands for it:
//! it is the Tab stop between the sidebar and the files, named "Resize
//! sidebar" with the separator role and the width and its limits as its
//! value, and lights the handle while it has focus. Left and Right change
//! the width by 10 pixels (40 with Shift) and Home returns it to 210;
//! every change is saved. F8, GTK's key to the pane handle, focuses the
//! separator too, so both ways to the resizer move and save it alike.

use std::cell::Cell;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::preferences::{sidebar_widths, Preference};
use super::BrowserWindow;
use crate::resizer_control::ResizerControl;

/// How far an arrow key moves the resizer, and with Shift held.
const KEY_STEP: i32 = 10;
const SHIFT_KEY_STEP: i32 = 40;

/// The latest press of a series on the pane handle, as GTK's click
/// gesture counts a double-click (`gtk_gesture_click_begin`): when it
/// came, from which device and whether that is a mouse, and where on the
/// surface the series started. A button held down and moved past the
/// drag threshold ends the series (`gtk_gesture_click_update`).
///
/// The same as `TitlePress` of the Details column dividers
/// (`folder_view/details/column_fit.rs` on the column-divider branch),
/// kept apart only while the two changes land separately: once both
/// have, they should become one shared helper.
#[derive(Debug, Clone, Copy, PartialEq)]
struct HandlePress {
    time: u32,
    /// The device, by its address: a press from another one starts a new
    /// series.
    device: usize,
    /// Only a mouse's presses must stay within the double-click distance.
    mouse: bool,
    x: f64,
    y: f64,
}

impl HandlePress {
    /// Whether `press` continues the series this press belongs to: from
    /// the same device, within `interval` milliseconds of it and, for a
    /// mouse, less than `distance` pixels from where the series started.
    /// GTK checks the distance only for a mouse, so a finger or pen
    /// double-tap may land further apart.
    fn continued_by(&self, press: &Self, interval: u32, distance: f64) -> bool {
        let near = || (press.x - self.x).abs() < distance && (press.y - self.y).abs() < distance;
        self.device == press.device
            && press.time.wrapping_sub(self.time) <= interval
            && (!press.mouse || near())
    }

    /// Whether the pointer or finger at (`x`, `y`) on the surface, held
    /// down since a press of this series, has moved `threshold` pixels or
    /// more from where the series started: GTK then stops counting, for
    /// any device (`gtk-dnd-drag-threshold`).
    fn moved_past(&self, x: f64, y: f64, threshold: f64) -> bool {
        (x - self.x).abs() >= threshold || (y - self.y).abs() >= threshold
    }
}

/// The handle `GtkPaned` draws between its children.
pub(super) fn paned_handle(paned: &gtk::Paned) -> Option<gtk::Widget> {
    let start = paned.start_child();
    let end = paned.end_child();
    std::iter::successors(paned.first_child(), WidgetExt::next_sibling)
        .find(|child| Some(child) != start.as_ref() && Some(child) != end.as_ref())
}

/// The sidebar width a key asks for from `width`, before the limits, Home
/// asking for `default`; `None` for a key the resizer does not take.
fn width_for_key(key: gdk::Key, shift: bool, width: i32, default: i32) -> Option<i32> {
    let step = if shift { SHIFT_KEY_STEP } else { KEY_STEP };
    match key {
        gdk::Key::Left | gdk::Key::KP_Left => Some(width - step),
        gdk::Key::Right | gdk::Key::KP_Right => Some(width + step),
        gdk::Key::Home | gdk::Key::KP_Home => Some(default),
        _ => None,
    }
}

/// Ends the series of presses in `last_press` once `event`, a move of a
/// button or finger held down, is on the window's own surface past the
/// drag threshold from where the series started.
fn forget_dragged_series(handle: &gtk::Widget, event: &gdk::Event, last_press: &Cell<Option<HandlePress>>) {
    let Some(series) = last_press.get() else {
        return;
    };
    let on_window = handle
        .native()
        .is_some_and(|native| event.surface() == native.surface());
    let Some((x, y)) = event.position().filter(|_| on_window) else {
        return;
    };
    let threshold = f64::from(handle.settings().gtk_dnd_drag_threshold());
    if series.moved_past(x, y, threshold) {
        last_press.set(None);
    }
}

/// Where `event` happened, as a position in `widget`; `None` for an event
/// on another surface, such as a menu's popover parented to a widget in
/// the window, whose positions are not the window's.
fn point_in(event: &gdk::Event, widget: &gtk::Widget) -> Option<(f64, f64)> {
    let native = widget.native()?;
    if event.surface() != native.surface() {
        return None;
    }
    let (x, y) = event.position()?;
    // Events come in the surface's coordinates; the native widget starts
    // inside the surface, past any shadow.
    let (shadow_x, shadow_y) = native.surface_transform();
    #[expect(clippy::cast_possible_truncation, reason = "pointer positions are small")]
    let in_native = gtk::graphene::Point::new((x - shadow_x) as f32, (y - shadow_y) as f32);
    let point = native.compute_point(widget, &in_native)?;
    Some((f64::from(point.x()), f64::from(point.y())))
}

impl BrowserWindow {
    /// Titles the pane handle and makes the separator beside it the named,
    /// focusable resizer that the arrow keys and Home move.
    pub(super) fn install_sidebar_resizer(&self) {
        let workspace = self.workspace();
        let Some(handle) = paned_handle(workspace) else {
            return;
        };
        handle.add_css_class("sidebar-resizer");
        // The separator speaks for the handle, so screen readers meet the
        // resizer once.
        handle.update_state(&[gtk::accessible::State::Hidden(true)]);
        let resizer = self.sidebar_resizer();
        resizer.set_label(&ox_core::i18n::gettext("Resize sidebar"));
        resizer.connect_value_requested(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |width| {
                #[expect(clippy::cast_possible_truncation, reason = "sidebar widths are small")]
                window.resize_sidebar_to(width.round() as i32);
            }
        ));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, modifiers| {
                let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                if window.resize_sidebar_by_key(key, shift) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        resizer.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak]
            handle,
            move |_| handle.add_css_class("keyboard-focus")
        ));
        focus.connect_leave(glib::clone!(
            #[weak]
            handle,
            move |_| handle.remove_css_class("keyboard-focus")
        ));
        resizer.add_controller(focus);
        workspace.connect_cycle_handle_focus(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            false,
            move |paned, _| {
                paned.stop_signal_emission_by_name("cycle-handle-focus");
                window.sidebar_resizer().grab_focus()
            }
        ));
        workspace.connect_position_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.announce_sidebar_width()
        ));
        self.announce_sidebar_width();
        self.fit_sidebar_on_double_click(&handle);
    }

    /// A double-click on the pane handle fits the sidebar to its rows and
    /// saves the width, while the setting is on. A plain controller above
    /// the paned counts the presses, not a click gesture: the paned's drag
    /// claims each press on its handle, which cancelled a gesture's count,
    /// so it never reached two.
    fn fit_sidebar_on_double_click(&self, handle: &gtk::Widget) {
        let Some(above) = self.workspace().parent() else {
            return;
        };
        let presses = gtk::EventControllerLegacy::new();
        presses.set_propagation_phase(gtk::PropagationPhase::Capture);
        let last_press = Cell::new(None);
        presses.connect_event(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            handle,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, event| window.handle_press(&handle, event, &last_press)
        ));
        above.add_controller(presses);
    }

    /// A press seen before the paned's own drag. Presses on the handle
    /// are counted as GTK's click gesture on it would count them; a press
    /// anywhere else ends the series. The second press of a double-click
    /// on the handle fits the sidebar and goes no further; any other
    /// press goes on, so a first press on the handle starts the paned's
    /// drag. A press held and moved past the drag threshold ends the
    /// series, as it ends GTK's. With the setting off nothing is counted
    /// or stopped.
    fn handle_press(
        &self,
        handle: &gtk::Widget,
        event: &gdk::Event,
        last_press: &Cell<Option<HandlePress>>,
    ) -> glib::Propagation {
        let held_and_moved = match event.event_type() {
            gdk::EventType::MotionNotify => event.modifier_state().contains(gdk::ModifierType::BUTTON1_MASK),
            gdk::EventType::TouchUpdate => true,
            _ => false,
        };
        if held_and_moved {
            forget_dragged_series(handle, event, last_press);
            return glib::Propagation::Proceed;
        }
        // GTK's click gesture takes the primary button and touches only,
        // and lets other buttons pass without counting them.
        let is_press = match event.event_type() {
            gdk::EventType::ButtonPress => event
                .downcast_ref::<gdk::ButtonEvent>()
                .is_some_and(|press| press.button() == gdk::BUTTON_PRIMARY),
            gdk::EventType::TouchBegin => true,
            _ => false,
        };
        // Read only for a press: the controller sees every event, motion
        // included.
        let fits = || {
            self.context()
                .settings_data()
                .preferences
                .pane_edge_double_click_fits
        };
        if !is_press || !fits() {
            return glib::Propagation::Proceed;
        }
        // The handle is where the paned starts its drag: with a wide
        // handle, its own bounds, which follow a right-to-left layout.
        let on_handle =
            handle.is_drawable() && point_in(event, handle).is_some_and(|(x, y)| handle.contains(x, y));
        let position = event.position().filter(|_| on_handle);
        let Some((surface_x, surface_y)) = position else {
            last_press.set(None);
            return glib::Propagation::Proceed;
        };
        let device = event.device();
        let press = HandlePress {
            time: event.time(),
            device: device.as_ref().map_or(0, |device| device.as_ptr() as usize),
            mouse: device.is_some_and(|device| device.source() == gdk::InputSource::Mouse),
            x: surface_x,
            y: surface_y,
        };
        let settings = handle.settings();
        let interval = u32::try_from(settings.gtk_double_click_time()).unwrap_or_default();
        let distance = f64::from(settings.gtk_double_click_distance());
        let earlier = last_press
            .take()
            .filter(|earlier| earlier.continued_by(&press, interval, distance));
        // The series keeps the place it started at, as GTK's does.
        last_press.set(Some(earlier.map_or(press, |earlier| HandlePress {
            x: earlier.x,
            y: earlier.y,
            ..press
        })));
        if earlier.is_none() {
            return glib::Propagation::Proceed;
        }
        let Some(width) = self.sidebar().width_for_contents() else {
            return glib::Propagation::Proceed;
        };
        // The double-click is done: a press right after it starts a new
        // series, and the paned's drag.
        last_press.set(None);
        self.resize_sidebar_to(width);
        glib::Propagation::Stop
    }

    /// The resizer's keyboard and screen-reader side.
    pub(super) fn sidebar_resizer(&self) -> &ResizerControl {
        &self.imp().sidebar_resizer
    }

    /// Moves the sidebar for `key`, within its limits, and saves the new
    /// width; false for a key the resizer does not take.
    pub(super) fn resize_sidebar_by_key(&self, key: gdk::Key, shift: bool) -> bool {
        let default = self.default_sidebar_width();
        let Some(wanted) = width_for_key(key, shift, self.workspace().position(), default) else {
            return false;
        };
        self.resize_sidebar_to(wanted);
        true
    }

    /// Makes the sidebar `wanted` pixels wide, within its limits, and saves
    /// the width.
    fn resize_sidebar_to(&self, wanted: i32) {
        let width = wanted.clamp(*sidebar_widths().start(), self.widest_sidebar());
        self.workspace().set_position(width);
        self.save_preference(Preference::SidebarWidth(width));
    }

    /// Tells screen readers the sidebar width and its limits
    /// (`aria-valuemin`, `aria-valuemax`, `aria-valuenow`).
    fn announce_sidebar_width(&self) {
        let width = self.workspace().position();
        self.sidebar_resizer()
            .set_values(*sidebar_widths().start(), self.widest_sidebar(), width);
    }

    /// The widest the sidebar may be now: the window's limit, else the
    /// widest saved width.
    fn widest_sidebar(&self) -> i32 {
        self.sidebar_limit().unwrap_or(*sidebar_widths().end())
    }

    /// The pane handle, for tests.
    #[cfg(test)]
    pub(super) fn sidebar_handle(&self) -> gtk::Widget {
        paned_handle(self.workspace()).expect("the workspace has a handle")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::preferences::DEFAULT_SIDEBAR_WIDTH;

    /// Presses on the handle continue a double-click as GTK's click
    /// gesture counts them: from the same device, within the double-click
    /// time of the press before, and for a mouse within the double-click
    /// distance of the first press; a finger or pen double-tap may land
    /// further apart. A press held and moved past the drag threshold ends
    /// the series.
    ///
    /// parity: SIDE-023
    #[test]
    fn presses_continue_a_double_click_as_gtk_counts_them() {
        let first = HandlePress {
            time: 1_000,
            device: 1,
            mouse: true,
            x: 100.0,
            y: 300.0,
        };
        let at = |time, y: f64, device, mouse| HandlePress {
            time,
            device,
            mouse,
            x: 100.0,
            y,
        };
        assert!(first.continued_by(&at(1_200, 303.0, 1, true), 400, 5.0));
        assert!(
            !first.continued_by(&at(1_200, 307.0, 1, true), 400, 5.0),
            "a mouse 7 px away"
        );
        assert!(
            !first.continued_by(&at(1_500, 300.0, 1, true), 400, 5.0),
            "too late"
        );
        assert!(
            !first.continued_by(&at(1_200, 300.0, 2, true), 400, 5.0),
            "another device"
        );
        let tap = HandlePress {
            mouse: false,
            ..first
        };
        assert!(
            tap.continued_by(&at(1_200, 307.0, 1, false), 400, 5.0),
            "a finger 7 px away still double-taps"
        );
        // Held and moved: within the drag threshold the series goes on,
        // past it in either direction it ends.
        assert!(!first.moved_past(107.0, 306.0, 8.0));
        assert!(first.moved_past(108.0, 300.0, 8.0));
        assert!(first.moved_past(100.0, 292.0, 8.0));
    }

    /// parity: SIDE-023, ACC-006
    #[test]
    fn arrows_move_the_resizer_10_pixels_shift_40_and_home_resets_it() {
        assert_eq!(
            width_for_key(gdk::Key::Left, false, 250, DEFAULT_SIDEBAR_WIDTH),
            Some(240)
        );
        assert_eq!(
            width_for_key(gdk::Key::Right, false, 250, DEFAULT_SIDEBAR_WIDTH),
            Some(260)
        );
        assert_eq!(
            width_for_key(gdk::Key::Left, true, 250, DEFAULT_SIDEBAR_WIDTH),
            Some(210)
        );
        assert_eq!(
            width_for_key(gdk::Key::Right, true, 250, DEFAULT_SIDEBAR_WIDTH),
            Some(290)
        );
        assert_eq!(
            width_for_key(gdk::Key::Home, false, 400, DEFAULT_SIDEBAR_WIDTH),
            Some(210)
        );
        assert_eq!(
            width_for_key(gdk::Key::Up, false, 250, DEFAULT_SIDEBAR_WIDTH),
            None
        );
    }
}
