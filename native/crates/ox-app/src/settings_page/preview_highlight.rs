// SPDX-License-Identifier: AGPL-3.0-only
//! Highlights in the right-click menu's preview what a setting places
//! (CMD-047), while the pointer or the keyboard is on the setting: a
//! command's row or button, a group's or a source's for its heading or
//! row, a submenu's row for the commands in it, and the rows and buttons
//! that the menu's other switches add or move.
//!
//! The page's settings say what they place ([`PreviewHighlight::follow`]),
//! and the preview hands over each menu it draws, so a command moved by
//! the setting under the pointer is highlighted in its new place at once.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::window::{MenuPart, StillMenu};

/// How often a row just drawn is looked at until it has its place.
const A_FRAME: Duration = Duration::from_millis(16);

/// What says which setting is meant, the first before the second.
#[derive(Debug, Clone, Copy)]
enum Input {
    Pointer,
    Keyboard,
}

/// What the preview highlights, shared by the preview and the settings.
#[derive(Clone, Default)]
pub(super) struct PreviewHighlight(Rc<State>);

#[derive(Default)]
struct State {
    /// What the setting each [`Input`] is on places.
    parts: RefCell<[Option<MenuPart>; 2]>,
    /// The menu the preview draws.
    menu: RefCell<Option<StillMenu>>,
}

impl PreviewHighlight {
    /// Highlights `part` while the pointer, or the focus the keyboard
    /// moved, is on or in `setting`.
    pub(super) fn follow(&self, setting: &impl IsA<gtk::Widget>, part: MenuPart) {
        let part = Rc::new(part);
        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter(glib::clone!(
            #[strong(rename_to = highlight)]
            self,
            #[strong]
            part,
            move |_, _, _| highlight.enter(Input::Pointer, &part)
        ));
        motion.connect_leave(glib::clone!(
            #[strong(rename_to = highlight)]
            self,
            #[strong]
            part,
            move |_| highlight.leave(Input::Pointer, &part)
        ));
        setting.add_controller(motion);
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[strong(rename_to = highlight)]
            self,
            #[strong]
            part,
            move |focus| {
                // A click moves the focus too, and its highlight ends as
                // the pointer leaves.
                let window = focus.widget().and_then(|setting| setting.root());
                let window = window.and_downcast::<gtk::Window>();
                if window.is_some_and(|window| window.gets_focus_visible()) {
                    highlight.enter(Input::Keyboard, &part);
                }
            }
        ));
        focus.connect_leave(glib::clone!(
            #[strong(rename_to = highlight)]
            self,
            move |_| highlight.leave(Input::Keyboard, &part)
        ));
        setting.add_controller(focus);
    }

    fn enter(&self, input: Input, part: &MenuPart) {
        self.0.parts.borrow_mut()[input as usize] = Some(part.clone());
        self.show();
    }

    /// `input` left the setting of `part`; nothing changes when it is on
    /// another already.
    fn leave(&self, input: Input, part: &MenuPart) {
        self.0.parts.borrow_mut()[input as usize].take_if(|shown| shown == part);
        self.show();
    }

    /// Takes the `menu` the preview draws from now on.
    pub(super) fn show_in(&self, menu: StillMenu) {
        self.0.menu.replace(Some(menu));
        self.show();
    }

    /// Highlights what the pointer's setting places, else the keyboard's.
    fn show(&self) {
        let parts = self.0.parts.borrow();
        let first = self
            .0
            .menu
            .borrow()
            .as_ref()
            .and_then(|menu| menu.highlight(parts.iter().flatten().next()));
        let Some(row) = first.filter(|row| !bring_into_view(row)) else {
            return;
        };
        let row = row.downgrade();
        glib::timeout_add_local(A_FRAME, move || {
            if row.upgrade().is_none_or(|row| bring_into_view(&row)) {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
}

/// Scrolls the preview, in its column or its card, so that `row` is in
/// view, where it is not. Returns false while a row just drawn has no
/// place yet.
fn bring_into_view(row: &gtk::Widget) -> bool {
    if !row.is_mapped() {
        // In a closed card.
        return true;
    }
    if row.height() == 0 {
        return false;
    }
    // Past the box that scrolls a wide menu sideways alone.
    let scroller = std::iter::successors(row.parent(), WidgetExt::parent)
        .filter_map(|parent| parent.downcast::<gtk::ScrolledWindow>().ok())
        .find(|scroller| scroller.vscrollbar_policy() != gtk::PolicyType::Never);
    if let Some(scroller) = scroller {
        if let Some(bounds) = row.compute_bounds(&scroller) {
            let adjustment = scroller.vadjustment();
            let top = adjustment.value() + f64::from(bounds.y());
            adjustment.clamp_page(top, top + f64::from(bounds.height()));
        }
    }
    true
}
