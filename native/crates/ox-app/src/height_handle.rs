// SPDX-License-Identifier: AGPL-3.0-only
//! A handle along the lower edge of something the user makes taller or
//! shorter: the divider under the details pane's preview
//! (`window/details_pane/preview_divider.rs`) and the lower edge of the
//! right-click menu's preview card in Settings
//! (`settings_page/menu_preview.rs`).
//!
//! The handle is a [`ResizerControl`] that runs across. Its lower edge
//! follows a drag of the pointer; Up and Down move it 10 pixels, 40 with
//! Shift; End makes it as tall as it may be; a double-click or Home gives
//! back the height its owner chooses by itself. It shows the `ns-resize`
//! pointer, and the classes `dragging` and `keyboard-focus` while it is
//! dragged or has the keyboard's focus. What the height means, its
//! limits and when it is saved are the owner's: a [`HeightTarget`].

use std::rc::Rc;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use crate::resizer_control::ResizerControl;

/// How far an arrow key moves the handle, and with Shift held, as the
/// column resizers' keys do.
const KEY_STEP: i32 = 10;
const SHIFT_KEY_STEP: i32 = 40;

/// What a handle makes taller or shorter.
pub(crate) trait HeightTarget {
    /// The height shown now.
    fn shown_height(&self) -> i32;
    /// The tallest it may be now, which End gives it.
    fn tallest_height(&self) -> i32;
    /// Whether the user gave it a height of its own: until then a press
    /// that does not move leaves it as it is.
    fn has_own_height(&self) -> bool;
    /// Makes it `height` pixels tall, within its limits, for now.
    fn choose_height(&self, height: i32);
    /// A drag that changed the height ended: the owner may save it.
    fn drag_ended(&self);
    /// A key changed the height: the owner may save it once the keys
    /// rest.
    fn key_moved(&self);
    /// Gives back the height the owner chooses by itself (a double-click,
    /// Home).
    fn reset_height(&self);
    /// The handle took the keyboard's focus: the owner may announce the
    /// height.
    fn focus_entered(&self) {}
}

/// What a key asks of the handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyMove {
    /// This tall, before the limits.
    To(i32),
    /// The height the owner chooses by itself.
    Automatic,
}

/// What `key` asks of the handle when what it resizes is `height` pixels
/// tall and may be at most `tallest`; `None` for a key it does not take.
pub(crate) fn move_for_key(key: gdk::Key, shift: bool, height: i32, tallest: i32) -> Option<KeyMove> {
    let step = if shift { SHIFT_KEY_STEP } else { KEY_STEP };
    match key {
        gdk::Key::Up | gdk::Key::KP_Up => Some(KeyMove::To(height - step)),
        gdk::Key::Down | gdk::Key::KP_Down => Some(KeyMove::To(height + step)),
        gdk::Key::Home | gdk::Key::KP_Home => Some(KeyMove::Automatic),
        gdk::Key::End | gdk::Key::KP_End => Some(KeyMove::To(tallest)),
        _ => None,
    }
}

/// Moves `target` for `key` on its handle; false for a key the handle
/// does not take, which goes on to the window.
pub(crate) fn move_by_key(target: &dyn HeightTarget, key: gdk::Key, shift: bool) -> bool {
    let Some(wanted) = move_for_key(key, shift, target.shown_height(), target.tallest_height()) else {
        return false;
    };
    match wanted {
        KeyMove::To(height) => {
            target.choose_height(height);
            target.key_moved();
        }
        KeyMove::Automatic => target.reset_height(),
    }
    true
}

/// Has `handle` resize `target`: its drags, measured in `anchor`, which
/// does not move as the handle does, its double-click, its keys and its
/// focus. Returns the drag, for owners that group other gestures with it.
#[expect(
    clippy::too_many_lines,
    reason = "one handler per gesture and key, which read best together"
)]
pub(crate) fn install(
    handle: &ResizerControl,
    anchor: &impl IsA<gtk::Widget>,
    target: &Rc<dyn HeightTarget>,
) -> gtk::GestureDrag {
    handle.set_horizontal();
    handle.set_cursor_from_name(Some("ns-resize"));
    let anchor = anchor.upcast_ref::<gtk::Widget>().clone();
    let drag = gtk::GestureDrag::new();
    drag.connect_drag_begin(glib::clone!(
        #[weak]
        handle,
        #[weak]
        anchor,
        #[strong]
        target,
        move |gesture, x, y| {
            gesture.set_state(gtk::EventSequenceState::Claimed);
            if handle.is_resetting() {
                return;
            }
            let start = anchor_y(&handle, &anchor, x, y).unwrap_or_default();
            handle.set_drag(Some((start, target.shown_height())));
            handle.add_css_class("dragging");
        }
    ));
    drag.connect_drag_update(glib::clone!(
        #[weak]
        handle,
        #[weak]
        anchor,
        #[strong]
        target,
        move |gesture, dx, dy| {
            let Some((start, height)) = handle.drag() else {
                return;
            };
            let Some((x, y)) = gesture.start_point() else {
                return;
            };
            // The handle has moved with the edge since the drag began:
            // the pointer is read in the anchor instead.
            let Some(now) = anchor_y(&handle, &anchor, x + dx, y + dy) else {
                return;
            };
            #[expect(clippy::cast_possible_truncation, reason = "heights on screen are small")]
            let moved = (now - start).round() as i32;
            if moved != 0 || target.has_own_height() {
                target.choose_height(height + moved);
            }
        }
    ));
    for ended in ["drag-end", "cancel"] {
        drag.connect_local(
            ended,
            false,
            glib::clone!(
                #[weak]
                handle,
                #[strong]
                target,
                #[upgrade_or]
                None,
                move |_| {
                    handle.set_resetting(false);
                    handle.remove_css_class("dragging");
                    if handle.take_drag().is_some() {
                        target.drag_ended();
                    }
                    None
                }
            ),
        );
    }
    handle.add_controller(drag.clone());
    let reset = gtk::GestureClick::new();
    reset.connect_pressed(glib::clone!(
        #[weak]
        handle,
        #[strong]
        target,
        move |gesture, presses, _, _| {
            if presses == 2 {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                // The second press begins a drag too, before or after
                // this: a few pixels' shake must not give a height again.
                handle.set_resetting(true);
                handle.set_drag(None);
                handle.remove_css_class("dragging");
                target.reset_height();
            }
        }
    ));
    handle.add_controller(reset.clone());
    // With the drag, which claims the press, so the double-click is still
    // seen.
    reset.group_with(&drag);
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[strong]
        target,
        move |_, key, _, modifiers| {
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            if move_by_key(&*target, key, shift) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    handle.add_controller(keys);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_enter(glib::clone!(
        #[weak]
        handle,
        #[strong]
        target,
        move |_| {
            handle.add_css_class("keyboard-focus");
            target.focus_entered();
        }
    ));
    focus.connect_leave(glib::clone!(
        #[weak]
        handle,
        move |_| handle.remove_css_class("keyboard-focus")
    ));
    handle.add_controller(focus);
    handle.connect_value_requested(glib::clone!(
        #[strong]
        target,
        move |height| {
            #[expect(clippy::cast_possible_truncation, reason = "heights on screen are small")]
            target.choose_height(height.round() as i32);
            target.drag_ended();
        }
    ));
    drag
}

/// The height in `anchor` of the point `x`, `y` of `handle`.
#[expect(clippy::cast_possible_truncation, reason = "points on screen are small")]
fn anchor_y(handle: &ResizerControl, anchor: &gtk::Widget, x: f64, y: f64) -> Option<f64> {
    let point = gtk::graphene::Point::new(x as f32, y as f32);
    let point = handle.compute_point(anchor, &point)?;
    Some(f64::from(point.y()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// parity: PROP-040
    #[test]
    fn the_keys_move_the_handle_10_pixels_40_with_shift() {
        let tallest = 400;
        assert_eq!(
            move_for_key(gdk::Key::Down, false, 220, tallest),
            Some(KeyMove::To(230))
        );
        assert_eq!(
            move_for_key(gdk::Key::Up, false, 220, tallest),
            Some(KeyMove::To(210))
        );
        assert_eq!(
            move_for_key(gdk::Key::Down, true, 220, tallest),
            Some(KeyMove::To(260))
        );
        assert_eq!(
            move_for_key(gdk::Key::Up, true, 220, tallest),
            Some(KeyMove::To(180))
        );
        assert_eq!(
            move_for_key(gdk::Key::Home, false, 220, tallest),
            Some(KeyMove::Automatic)
        );
        assert_eq!(
            move_for_key(gdk::Key::End, false, 220, tallest),
            Some(KeyMove::To(400))
        );
        assert_eq!(move_for_key(gdk::Key::Left, false, 220, tallest), None);
        assert_eq!(move_for_key(gdk::Key::a, false, 220, tallest), None);
    }
}
