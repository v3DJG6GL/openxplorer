// SPDX-License-Identifier: AGPL-3.0-only
//! The Details and Preview panes following the pointer (PROP-010), as
//! Dolphin's Information panel does with "Show item on hover": unless
//! Settings turns it off, the pane describes the item the pointer rests
//! on, and the selection again once the pointer rests off the items
//! (`details_pane/hover.rs` waits for it to rest). Nothing follows the
//! pointer while a button is held, as while a rubber band or a drag
//! goes on, nor in a hidden pane. The pane's menu saves its options here.

use gtk::prelude::*;
use gtk::{gdk, glib};
use ox_core::settings::{DetailsPaneOptions, PaneHoverDelay};

use super::actions::text_action;
use super::gestures::HELD_REGULAR_BUTTONS;
use super::preferences::Preference;
use super::window_action::WindowAction;
use super::BrowserWindow;

impl BrowserWindow {
    /// Follows the pointer over the items of `view` for the details pane.
    pub(super) fn attach_details_hover(&self, view: &gtk::Widget) {
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            view,
            move |motion, x, y| window.pointer_over_items(&view, Some((x, y)), holds_button(motion))
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            view,
            move |motion| window.pointer_over_items(&view, None, holds_button(motion))
        ));
        view.add_controller(motion);
        // A press or a release is not a move: the item under it is taken
        // as seen, so the motion GTK reports there once a click, a
        // rubber band or a drag ends is not followed.
        let buttons = gtk::EventControllerLegacy::new();
        buttons.set_propagation_phase(gtk::PropagationPhase::Capture);
        buttons.connect_event(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            view,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, event| {
                if matches!(
                    event.event_type(),
                    gdk::EventType::ButtonPress | gdk::EventType::ButtonRelease
                ) {
                    window.pointer_over_items(&view, view_point(&view, event), true);
                }
                glib::Propagation::Proceed
            }
        ));
        view.add_controller(buttons);
    }

    /// The pointer is at `point` in `view`, or has left it, with a
    /// button `held` or not: the details pane describes the item under it
    /// once it rests there, while the pane follows the pointer. The
    /// status bar does not, as Windows Explorer's does not.
    pub(super) fn pointer_over_items(&self, view: &gtk::Widget, point: Option<(f64, f64)>, held: bool) {
        // Hover descriptions belong to the active pane only.
        if self.side_holding(view) != Some(self.active_side()) {
            return;
        }
        let pane = self.details_pane();
        let pane_model = self.folder_pane();
        let item = point
            .and_then(|(x, y)| pane_model.owners().position_at(view, x, y))
            .and_then(|position| pane_model.model().item(position));
        self.hover_folder(item.as_ref().map(crate::folder_view::item::FileItem::entry));
        if pane.hover_delay() == PaneHoverDelay::Off {
            return;
        }
        // A hidden pane catches up with the selection when it is shown.
        let shown = pane.is_visible();
        if !shown {
            pane.forget_hover();
        }
        // A rubber band or a drag: the selection it makes is shown, and
        // the item the button is let go over is not followed.
        pane.pointer_over(item, point, shown && !held);
    }

    /// Saves the delay the pane's menu chose, which Settings shows too,
    /// and has the pane follow it at once.
    pub(super) fn pane_hover_delay_changed(&self, delay: PaneHoverDelay) {
        if self.details_pane().set_hover_delay(delay) {
            self.update_details_pane();
        }
        self.save_preference(Preference::PaneHoverDelay(delay));
    }

    /// Adds `win.details-pane-option`, which the pane's menu runs, and
    /// `win.preview-text`, which the text menu runs: of a document's pages, a
    /// text or code in the panes or Quick preview, and Quick preview's table.
    pub(super) fn install_details_pane_actions(&self) {
        let option = text_action(WindowAction::DetailsPaneOption, |window, name| {
            window.details_pane().toggle_option(name);
        });
        let text = text_action(WindowAction::PreviewText, |window, name| {
            // Quick preview's table, text or code, else the pane's text or
            // pages.
            if !window.run_quick_text_choice(name) {
                window.text_pane().run_text_choice(name);
            }
        });
        self.add_action_entries([option, text]);
    }

    /// Saves the options chosen in the details pane's menu and redraws the
    /// pane with them.
    pub(super) fn details_options_changed(&self, options: DetailsPaneOptions) {
        self.save_preference(Preference::DetailsPaneOptions(options));
        self.update_details_pane();
    }
}

/// Where `event` happened in `view`.
fn view_point(view: &gtk::Widget, event: &gdk::Event) -> Option<(f64, f64)> {
    let (x, y) = event.position()?;
    let native = view.native()?;
    let (left, top) = native.surface_transform();
    #[expect(clippy::cast_possible_truncation, reason = "pointer positions are small")]
    let point = gtk::graphene::Point::new((x - left) as f32, (y - top) as f32);
    let point = native.compute_point(view, &point)?;
    Some((f64::from(point.x()), f64::from(point.y())))
}

/// Whether a mouse button is held during `motion`'s event.
fn holds_button(motion: &gtk::EventControllerMotion) -> bool {
    motion.current_event_state().intersects(HELD_REGULAR_BUTTONS)
}
