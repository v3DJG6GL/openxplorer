// SPDX-License-Identifier: AGPL-3.0-only
//! The quick preview's host: a dimmed layer over the window's content,
//! under its title bar, as the in-window dialogs' layer
//! ([`crate::dialog::DialogLayer`]), with the preview's card on it (#40,
//! the "Peek sheet"): the room under the title bar less [`MARGIN_X`] at
//! each side and [`MARGIN_Y`] above and below, on a light smoke. Fill
//! window ([`QuickPreviewLayer::set_fills`]) makes the card edge to edge,
//! with square corners, in the window's colour.
//!
//! It comes in over 167 ms on Fluent's decelerate curve (the CSS) and goes
//! in [`EXIT`], or at once with reduced motion: GTK's animations off, or
//! GTK's own "reduced motion" where the GTK version has it. Entering and
//! leaving Fill window, the card glides between its two frames over
//! [`MORPH`] ([`Glide`], #43), at once with reduced motion.
//!
//! While the card is shown, the content under the layer takes neither
//! clicks nor keyboard focus.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// The room the layer keeps beside the card, in logical pixels.
pub(super) const MARGIN_X: i32 = 32;

/// The room the layer keeps above and below the card.
pub(super) const MARGIN_Y: i32 = 24;

/// How long the card takes to go: faster than it came (Fluent's M01).
pub(super) const EXIT: Duration = Duration::from_millis(83);

/// How long the card glides between its frames as it fills the window
/// or leaves it (#43).
const MORPH: Duration = Duration::from_millis(280);

/// A rectangle being placed: x, y, width and height.
pub(super) type Rect = (f64, f64, f64, f64);

/// A widget's rectangle gliding to where it is placed next, on a
/// decelerate curve, while its parent lays it out each frame: the card
/// between its frames, and the floating controls as they grow, shrink and
/// settle (#43).
#[derive(Debug, Default)]
pub(super) struct Glide {
    from: Cell<Option<Rect>>,
    to: Cell<Option<Rect>>,
    drawn: Cell<Option<Rect>>,
    /// When it set off, by the frame clock, in microseconds.
    start: Cell<i64>,
    /// Lays the parent out each frame while it moves.
    tick: RefCell<Option<gtk::TickCallbackId>>,
}

impl Glide {
    /// Where to put the widget now, laid out by `parent`, on its way to
    /// `target` over `duration`; at once when `instant` or the first time.
    pub(super) fn place(
        &self,
        parent: &impl IsA<gtk::Widget>,
        target: Rect,
        duration: Duration,
        instant: bool,
    ) -> Rect {
        let parent = parent.as_ref();
        let now = parent.frame_clock().map(|clock| clock.frame_time());
        let (Some(now), Some(drawn), false) = (now, self.drawn.get(), instant) else {
            self.stop();
            self.to.set(Some(target));
            self.drawn.set(Some(target));
            return target;
        };
        if self.to.get() != Some(target) {
            self.from.set(Some(drawn));
            self.to.set(Some(target));
            self.start.set(now);
            if self.tick.borrow().is_none() {
                let tick = parent.add_tick_callback(|parent, _| {
                    parent.queue_allocate();
                    glib::ControlFlow::Continue
                });
                self.tick.replace(Some(tick));
            }
        }
        let Some(from) = self.from.get() else {
            self.drawn.set(Some(target));
            return target;
        };
        #[expect(clippy::cast_precision_loss, reason = "a fraction of a short time")]
        let progress = ((now - self.start.get()) as f64 / duration.as_micros().max(1) as f64).clamp(0.0, 1.0);
        if progress >= 1.0 {
            self.stop();
            self.drawn.set(Some(target));
            return target;
        }
        // Fluent's decelerate curve, near enough.
        let eased = 1.0 - (1.0 - progress).powi(3);
        let between = |a: f64, b: f64| a + (b - a) * eased;
        let rect = (
            between(from.0, target.0),
            between(from.1, target.1),
            between(from.2, target.2),
            between(from.3, target.3),
        );
        self.drawn.set(Some(rect));
        rect
    }

    /// Where the widget is drawn now.
    pub(super) fn drawn(&self) -> Option<Rect> {
        self.drawn.get()
    }

    /// Whether it is still on its way.
    pub(super) fn is_moving(&self) -> bool {
        self.tick.borrow().is_some()
    }

    /// Stops where it is going: the next place is taken at once.
    pub(super) fn stop(&self) {
        self.from.set(None);
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
    }

    /// Forgets where it was, as the widget goes.
    pub(super) fn forget(&self) {
        self.stop();
        self.drawn.set(None);
        self.to.set(None);
    }
}

/// `rect` in whole pixels.
pub(super) fn whole(rect: Rect) -> gtk::Allocation {
    #[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
    let round = |value: f64| value.round() as i32;
    gtk::Allocation::new(
        round(rect.0),
        round(rect.1),
        round(rect.2).max(1),
        round(rect.3).max(1),
    )
}

/// Told of the card's width and height and the layer's, as they change.
#[derive(Default)]
pub(super) struct CardSized(RefCell<Option<CardSizedHook>>);

/// The function [`CardSized`] holds.
type CardSizedHook = Box<dyn Fn(i32, i32, i32, i32)>;

impl std::fmt::Debug for CardSized {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CardSized")
    }
}

/// The card's size on a layer `width` × `height`: all of it but the
/// margins, or all of it while it fills the window.
pub(super) fn card_size(width: i32, height: i32, fills: bool) -> (i32, i32) {
    if fills {
        return (width.max(1), height.max(1));
    }
    ((width - 2 * MARGIN_X).max(1), (height - 2 * MARGIN_Y).max(1))
}

/// The layer's class while motion is reduced ([`reduces_motion`]).
const STILL: &str = "still";

/// Whether the desktop asks for reduced motion: GTK's animations off, or
/// GTK's own "reduced motion" (`gtk-interface-reduced-motion`, GTK 4.22
/// and later) set to reduce.
pub(in crate::window) fn reduces_motion(widget: &impl IsA<gtk::Widget>) -> bool {
    const REDUCED_MOTION: &str = "gtk-interface-reduced-motion";
    let settings = widget.settings();
    if !settings.is_gtk_enable_animations() {
        return true;
    }
    if settings.find_property(REDUCED_MOTION).is_none() {
        return false;
    }
    let value = settings.property_value(REDUCED_MOTION);
    // GTK_REDUCED_MOTION_REDUCE is 1.
    glib::EnumValue::from_value(&value).is_some_and(|(_, chosen)| chosen.value() == 1)
}

mod imp {
    use std::cell::{Cell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    /// Private state of [`super::QuickPreviewLayer`].
    #[derive(Debug, Default)]
    pub(crate) struct QuickPreviewLayer {
        /// The content under the layer, which must not take focus while
        /// the card is shown.
        pub(super) content: glib::WeakRef<gtk::Widget>,
        /// The card.
        pub(super) card: RefCell<Option<gtk::Widget>>,
        /// The card fills the window (Fill window).
        pub(super) fills: Cell<bool>,
        /// The card is shown; false as soon as it starts to go.
        pub(super) shown: Cell<bool>,
        /// Which of the two entrance names the next showing takes, so
        /// GTK starts the animation afresh.
        pub(super) second_entrance: Cell<bool>,
        /// The wait for the exit to end before the layer hides.
        pub(super) leaving: RefCell<Option<glib::SourceId>>,
        /// The card gliding between its frames (Fill window).
        pub(super) glide: super::Glide,
        /// The card glides now: it entered or left Fill window.
        pub(super) morphing: Cell<bool>,
        /// Told of the card's size and the layer's, and the sizes told last.
        pub(super) card_sized: super::CardSized,
        pub(super) sized: Cell<(i32, i32, i32, i32)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for QuickPreviewLayer {
        const NAME: &'static str = "OxQuickPreviewLayer";
        type Type = super::QuickPreviewLayer;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("ox-quick-preview");
            klass.set_accessible_role(gtk::AccessibleRole::Dialog);
        }
    }

    impl ObjectImpl for QuickPreviewLayer {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_visible(false);
        }

        fn dispose(&self) {
            if let Some(leaving) = self.leaving.take() {
                leaving.remove();
            }
            self.glide.forget();
            if let Some(card) = self.card.take() {
                card.unparent();
            }
        }
    }

    impl WidgetImpl for QuickPreviewLayer {
        /// The layer never asks for room: it lies over the window's
        /// content and takes the size of it.
        fn measure(&self, _orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        /// Centres the card at [`super::card_size`].
        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let Some(card) = self.card.borrow().clone() else {
                return;
            };
            let (wanted_width, wanted_height) = super::card_size(width, height, self.fills.get());
            let minimum_width = card.measure(gtk::Orientation::Horizontal, -1).0;
            let card_width = wanted_width.max(minimum_width.min(width));
            let minimum_height = card.measure(gtk::Orientation::Vertical, card_width).0;
            let card_height = wanted_height.max(minimum_height.min(height));
            let sized = (card_width, card_height, width, height);
            if self.sized.replace(sized) != sized {
                if let Some(card_sized) = self.card_sized.0.borrow().as_ref() {
                    card_sized(card_width, card_height, width, height);
                }
            }
            let target = (
                f64::from((width - card_width) / 2),
                f64::from((height - card_height) / 2),
                f64::from(card_width),
                f64::from(card_height),
            );
            let obj = self.obj();
            let instant = !self.morphing.get();
            let rect = self.glide.place(&*obj, target, super::MORPH, instant);
            if !self.glide.is_moving() {
                self.morphing.set(false);
            }
            card.size_allocate(&super::whole(rect), -1);
        }
    }
}

glib::wrapper! {
    /// The dimmed layer the quick preview's card is shown on.
    pub(crate) struct QuickPreviewLayer(ObjectSubclass<imp::QuickPreviewLayer>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl QuickPreviewLayer {
    /// A layer over `overlay`'s content, above its other layers, showing
    /// `card` while it is shown.
    pub(super) fn install_over(overlay: &gtk::Overlay, card: &impl IsA<gtk::Widget>) -> Self {
        let layer: Self = glib::Object::new();
        if let Some(content) = overlay.child() {
            layer.imp().content.set(Some(&content));
        }
        card.set_parent(&layer);
        layer.imp().card.replace(Some(card.clone().upcast()));
        overlay.add_overlay(&layer);
        layer
    }

    /// The card.
    pub(in crate::window) fn card(&self) -> Option<gtk::Widget> {
        self.imp().card.borrow().clone()
    }

    /// Shows the layer and keeps the content under it from taking focus
    /// or clicks, or hides it and lets the content have them again. It
    /// comes in and goes with a short motion, unless the desktop reduces
    /// motion.
    pub(super) fn set_shown(&self, shown: bool) {
        let imp = self.imp();
        if let Some(content) = imp.content.upgrade() {
            content.set_can_focus(!shown);
            content.set_can_target(!shown);
        }
        imp.shown.set(shown);
        if let Some(leaving) = imp.leaving.take() {
            leaving.remove();
        }
        let still = reduces_motion(self);
        for class in ["entering-a", "entering-b", "leaving"] {
            self.remove_css_class(class);
        }
        // Read by the CSS of what moves inside the card too: the floating
        // controls' fade (resources/skin/quick-preview.css).
        if still {
            self.add_css_class(STILL);
        } else {
            self.remove_css_class(STILL);
        }
        self.set_can_target(true);
        if shown {
            if !still {
                let second = !imp.second_entrance.get();
                imp.second_entrance.set(second);
                self.add_css_class(if second { "entering-b" } else { "entering-a" });
            }
            self.set_visible(true);
            return;
        }
        if still || !self.is_visible() {
            self.set_visible(false);
            return;
        }
        // It goes: faded out over EXIT, then hidden. Clicks already pass
        // through it to the window.
        self.add_css_class("leaving");
        self.set_can_target(false);
        let layer = self.downgrade();
        let leaving = glib::timeout_add_local_once(EXIT, move || {
            if let Some(layer) = layer.upgrade() {
                layer.imp().leaving.replace(None);
                layer.remove_css_class("leaving");
                layer.set_can_target(true);
                layer.set_visible(false);
            }
        });
        imp.leaving.replace(Some(leaving));
    }

    /// Whether the layer is shown: not once it starts to go.
    pub(super) fn is_shown(&self) -> bool {
        self.imp().shown.get()
    }

    /// Whether the card glides between its frames now, for tests.
    #[cfg(test)]
    pub(in crate::window) fn glides(&self) -> bool {
        self.imp().morphing.get() || self.imp().glide.is_moving()
    }

    /// Makes the card fill the window, edge to edge with square corners on
    /// the window's colour, or sit inside its margins again.
    pub(super) fn set_fills(&self, fills: bool) {
        if self.imp().fills.replace(fills) == fills {
            return;
        }
        // The card glides between its frames, unless motion is reduced.
        self.imp()
            .morphing
            .set(self.is_visible() && !reduces_motion(self));
        crate::window::widget_tree::toggle_class(self, "fills", fills);
        self.queue_allocate();
    }

    /// Calls `sized` with the card's width and height and the layer's
    /// whenever they change: the controls drop what a narrow card has no
    /// room for, and a short card's header its second line (#43).
    pub(super) fn connect_card_sized(&self, sized: impl Fn(i32, i32, i32, i32) + 'static) {
        self.imp().card_sized.0.replace(Some(Box::new(sized)));
    }

    /// Whether the card fills the window.
    pub(super) fn fills(&self) -> bool {
        self.imp().fills.get()
    }

    /// Whether (`x`, `y`) on the layer is outside the card: on the dimmed
    /// part, a click on which closes the preview.
    pub(super) fn is_outside_card(&self, x: f64, y: f64) -> bool {
        let Some(card) = self.card() else {
            return true;
        };
        let Some(bounds) = card.compute_bounds(self) else {
            return true;
        };
        #[expect(clippy::cast_possible_truncation, reason = "a point on the window")]
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        !bounds.contains_point(&point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The card takes the room under the title bar less 32 pixels at each
    /// side and 24 above and below, and all of it while it fills the
    /// window.
    #[test]
    fn the_card_keeps_its_margins_unless_it_fills_the_window() {
        assert_eq!(card_size(1600, 1000, false), (1536, 952));
        assert_eq!(card_size(1600, 1000, true), (1600, 1000));
        assert_eq!(card_size(40, 30, false), (1, 1));
    }
}
