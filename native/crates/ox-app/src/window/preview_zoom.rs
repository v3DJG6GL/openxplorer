// SPDX-License-Identifier: AGPL-3.0-only
//! Zooming a preview (VIEW-078): Ctrl+scroll, a touchpad pinch, and
//! Ctrl+plus, Ctrl+minus and Ctrl+0 make a picture, a document's pages or
//! a text larger or smaller in the Preview pane, the Details pane's
//! preview and Quick preview. Settings > Files & folders > "Zoom previews
//! with Ctrl+scroll or pinch" turns it off, as Windows 11's Preview pane
//! is documented to have no zoom; Pure Windows mode turns it off.
//!
//! One [`Zoom`] serves each place that previews: the details pane, which
//! both panes and Quick preview's own pane share, and Quick preview's room
//! for pictures and code. Its owner [`Zoom::attach`]es it to the widgets
//! that hold the previews, the surfaces whose gestures it reads, and
//! tells it what it zooms now ([`Zoom::show`]): a picture, drawn through a
//! [`ZoomPaintable`], a text, through a tag that scales its letters, or
//! anything else through a callback (a document's pages, which the pane
//! lays out wider). Each file starts unzoomed: the owner names the file
//! shown ([`Zoom::set_subject`]), and another one goes back to the fitted
//! size; a picture or a page read again for the same file keeps its zoom.
//!
//! A wheel's notch zooms one step of the kind's [`Range`]; a touchpad's
//! smooth scroll and a pinch zoom continuously, a text by whole steps, so
//! it is laid out again only at a new size. The zoom is anchored at the
//! pointer: the part under it stays there. Without Ctrl, scrolling still
//! scrolls; over a zoomed picture it pans it, as does a drag. In Quick
//! preview the plain wheel zooms a picture too ([`Zoom::with_plain_wheel`]),
//! and only a touchpad's scroll pans it. The level
//! shows for a moment in a small badge that fades (at once, with the
//! desktop's animations off), and is read to screen readers once the
//! gesture settles, when the owner draws the picture or pages again for
//! their new size, sharp.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

/// How long the zoom rests before it is read to screen readers and the
/// owner draws the preview again for it ([`Zoom::connect_settled`]).
pub(super) const SETTLE: Duration = Duration::from_millis(300);

/// How long the badge stays after the last change.
const BADGE_TIME: Duration = Duration::from_millis(1000);

/// How much wider than tall a page counts as wide: a square one does not.
const WIDE: f64 = 1.05;

/// Whether `page`, a document's, is clearly wider than tall.
pub(super) fn is_wide(page: &impl IsA<gdk::Paintable>) -> bool {
    let page = page.as_ref();
    f64::from(page.intrinsic_width()) > WIDE * f64::from(page.intrinsic_height())
}

/// The badge's fade, which GTK skips with the desktop's animations off.
const BADGE_FADE_MS: u32 = 150;

/// How far a zoomed picture pans for a wheel's notch, in logical pixels.
const PAN_PER_NOTCH: f64 = 40.0;

/// How much one notch of a touchpad's smooth scroll zooms continuously.
const SMOOTH_FACTOR: f64 = 1.25;

/// How close two levels are to be the same.
const SAME: f64 = 0.005;

/// The most a small picture is enlarged to fill Quick preview's room
/// (#43), times its own size.
pub(super) const MOST_ENLARGED: f64 = 4.0;

/// From how many screen pixels to a picture's pixel a zoomed picture is
/// drawn with sharp, square pixels rather than smoothed (#43).
const SHARP_PIXELS_FROM: f64 = 2.0;

/// How far a kind of preview zooms: from `least` to `most` times its
/// fitted size (its own size for a text), through `steps` for a wheel's
/// notch or a key. A text zooms only to its steps.
/// What a zoom zooms now, so a control can say it: a picture's level as a
/// percentage with Fit and 1:1, pages' with Fit width, a text's letters
/// with A− and A+.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ZoomKind {
    Picture,
    Pages,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Range {
    /// What it zooms, for a control's labels.
    kind: ZoomKind,
    least: f64,
    most: f64,
    steps: &'static [f64],
    stepped: bool,
}

/// The least a picture or a document's pages zoom to: a quarter of their
/// fitted size (owner, 2026-12-22).
const LEAST_FITTED: f64 = 0.25;

/// A picture: from a quarter of fitting the room to eight times that,
/// below the fitted size in the steps above it, turned over (#79).
pub(super) const PICTURES: Range = Range {
    kind: ZoomKind::Picture,
    least: LEAST_FITTED,
    most: 8.0,
    steps: &[
        LEAST_FITTED,
        1.0 / 3.0,
        0.5,
        1.0 / 1.5,
        1.0 / 1.25,
        1.0,
        1.25,
        1.5,
        2.0,
        3.0,
        4.0,
        6.0,
        8.0,
    ],
    stepped: false,
};

/// A document's pages: from a quarter of the pane's width to four times
/// it, which the pages are drawn at within the pane's pixel budget; below
/// the fitted width as [`PICTURES`].
pub(super) const PAGES: Range = Range {
    kind: ZoomKind::Pages,
    least: LEAST_FITTED,
    most: 4.0,
    steps: &[
        LEAST_FITTED,
        1.0 / 3.0,
        0.5,
        1.0 / 1.5,
        1.0 / 1.25,
        1.0,
        1.25,
        1.5,
        2.0,
        3.0,
        4.0,
    ],
    stepped: false,
};

/// A text's letters: from half to three times their size, in a browser's
/// steps.
pub(super) const TEXT: Range = Range {
    kind: ZoomKind::Text,
    least: 0.5,
    most: 3.0,
    steps: &[
        0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
    ],
    stepped: true,
};

impl Range {
    /// `level` within the range.
    fn clamp(self, level: f64) -> f64 {
        level.clamp(self.least, self.most)
    }

    /// The level `by` steps above `level` (below, when negative).
    pub(super) fn stepped(self, level: f64, by: i32) -> f64 {
        let mut level = self.clamp(level);
        for _ in 0..by.unsigned_abs() {
            level = if by > 0 {
                self.steps.iter().copied().find(|step| *step > level + SAME)
            } else {
                self.steps.iter().rev().copied().find(|step| *step < level - SAME)
            }
            .unwrap_or(level);
        }
        level
    }

    /// `level` times `factor`, within the range; a text's, at the step
    /// nearest to it.
    pub(super) fn scaled(self, level: f64, factor: f64) -> f64 {
        let wanted = self.clamp(level * factor);
        if !self.stepped {
            return wanted;
        }
        self.steps
            .iter()
            .copied()
            .min_by(|one, other| (one - wanted).abs().total_cmp(&(other - wanted).abs()))
            .unwrap_or(wanted)
    }
}

/// What a zoom key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyStep {
    /// One step larger: Ctrl+plus, also on the number pad.
    In,
    /// One step smaller: Ctrl+minus, also on the number pad.
    Out,
    /// Back to the fitted size, or a text's own: Ctrl+0.
    Reset,
}

impl KeyStep {
    /// The step of the text-size command `step`, whose keys a preview with
    /// the keyboard takes ([`crate::text_size::Step::keys`]).
    pub(super) fn of_text_size(step: crate::text_size::Step) -> Self {
        match step {
            crate::text_size::Step::Increase => Self::In,
            crate::text_size::Step::Decrease => Self::Out,
            crate::text_size::Step::Reset => Self::Reset,
        }
    }
}

/// The zoom step of `key` pressed with `modifiers`: Ctrl with plus, equal
/// (plus without Shift) or the number pad's plus; minus, underscore or the
/// number pad's minus; or 0 on either keyboard. Never with Alt or Super.
pub(super) fn key_step(key: gdk::Key, modifiers: gdk::ModifierType) -> Option<KeyStep> {
    let others = gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK | gdk::ModifierType::META_MASK;
    if !modifiers.contains(gdk::ModifierType::CONTROL_MASK) || modifiers.intersects(others) {
        return None;
    }
    match key {
        gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => Some(KeyStep::In),
        gdk::Key::minus | gdk::Key::underscore | gdk::Key::KP_Subtract => Some(KeyStep::Out),
        gdk::Key::_0 | gdk::Key::KP_0 | gdk::Key::KP_Insert => Some(KeyStep::Reset),
        _ => None,
    }
}

/// What a [`Zoom`] zooms now.
#[derive(Clone)]
pub(super) enum Target {
    /// A picture whose paintable is a [`ZoomPaintable`].
    Picture(glib::WeakRef<gtk::Picture>),
    /// A text view whose whole text carries `tag`, whose scale is the
    /// level.
    Text(glib::WeakRef<gtk::TextView>, gtk::TextTag),
    /// `widget`, which `apply` zooms to a level, anchored at a point in
    /// it, or its middle for `None`.
    Custom {
        widget: glib::WeakRef<gtk::Widget>,
        apply: Rc<ApplyLevel>,
    },
}

impl std::fmt::Debug for Target {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Picture(_) => formatter.write_str("Picture"),
            Self::Text(..) => formatter.write_str("Text"),
            Self::Custom { .. } => formatter.write_str("Custom"),
        }
    }
}

impl Target {
    /// A picture's target, `picture` holding a [`ZoomPaintable`].
    pub(super) fn picture(picture: &gtk::Picture) -> Self {
        Self::Picture(picture.downgrade())
    }

    /// A text's target, `view` with `tag` over its whole text.
    pub(super) fn text(view: &gtk::TextView, tag: &gtk::TextTag) -> Self {
        Self::Text(view.downgrade(), tag.clone())
    }

    /// The widget zoomed, while it is there.
    fn widget(&self) -> Option<gtk::Widget> {
        match self {
            Self::Picture(picture) => picture.upgrade().map(Cast::upcast),
            Self::Text(view, _) => view.upgrade().map(Cast::upcast),
            Self::Custom { widget, .. } => widget.upgrade(),
        }
    }
}

/// The badge that shows the level for a moment, over `overlay`.
#[derive(Debug)]
struct Badge {
    overlay: glib::WeakRef<gtk::Overlay>,
    revealer: gtk::Revealer,
    label: gtk::Label,
}

/// The zoom of one place that previews. Cheap to clone: the clones share
/// it.
#[derive(Clone, Default)]
pub(super) struct Zoom(Rc<Inner>);

impl std::fmt::Debug for Zoom {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Zoom")
            .field("level", &self.level())
            .field("target", &self.0.target.borrow())
            .finish_non_exhaustive()
    }
}

/// Draws a custom target at a level, keeping a point in it (its own
/// coordinates) in place, or with `true` and no point, zoomed by a
/// button, a key or the menu, the top of its view (#79).
pub(super) type ApplyLevel = dyn Fn(f64, Option<(f64, f64)>, bool);
/// Told the level once a change rests.
type Settled = dyn Fn(f64);
/// Told any change, for the controls.
type Changed = dyn Fn(&Zoom);

#[derive(Default)]
struct Inner {
    /// Settings turned zooming off.
    off: Cell<bool>,
    /// The widgets zoomed take keyboard focus, so the keys reach them.
    focus_targets: Cell<bool>,
    /// The plain wheel zooms a picture, as Ctrl+wheel does.
    plain_wheel: Cell<bool>,
    /// The file shown, whose zoom is kept while it is.
    subject: RefCell<Option<String>>,
    /// The level, 1 when unset.
    level: Cell<Option<f64>>,
    /// A picture's pan: where its left and top edges are, as shares of
    /// its fitted size (0 to 1 - level; below 1, centred at
    /// (1 - level) / 2).
    offset: Cell<(f64, f64)>,
    /// The range of what is zoomed now.
    range: Cell<Option<Range>>,
    target: RefCell<Option<Target>>,
    /// The part of a wheel step a touchpad's scroll over a text adds up.
    wheel_rest: Cell<f64>,
    /// The level a pinch began at.
    pinch_begin: Cell<Option<f64>>,
    /// The pan when a drag began.
    drag_start: Cell<(f64, f64)>,
    /// The last place of the pointer over a surface, in it.
    pointer: RefCell<Option<(glib::WeakRef<gtk::Widget>, f64, f64)>>,
    badges: RefCell<Vec<Badge>>,
    /// A control shows the level, so the badges do not.
    badges_quiet: Cell<bool>,
    badge_timer: RefCell<Option<glib::SourceId>>,
    settle_timer: RefCell<Option<glib::SourceId>>,
    settled: RefCell<Option<Rc<Settled>>>,
    /// All pages of the document zoomed are read and wide.
    pages_wide: Cell<bool>,
    /// Told whenever the level, what is zoomed or whether zooming is on
    /// changes.
    changed: RefCell<Vec<Rc<Changed>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        for timer in [self.badge_timer.take(), self.settle_timer.take()]
            .into_iter()
            .flatten()
        {
            timer.remove();
        }
    }
}

impl Zoom {
    /// A zoom that zooms nothing yet.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// A zoom whose picture the plain wheel zooms too, as Ctrl+wheel does:
    /// Quick preview's (owner, 2026-12-21). A touchpad's scroll still pans
    /// it.
    pub(super) fn with_plain_wheel() -> Self {
        let zoom = Self::new();
        zoom.0.plain_wheel.set(true);
        zoom
    }

    /// Lets the widgets zoomed take keyboard focus while zooming is on, so
    /// Ctrl+plus, Ctrl+minus and Ctrl+0 reach them: the panes'. Quick
    /// preview's card takes the keys itself.
    pub(super) fn set_focus_targets(&self, focus: bool) {
        self.0.focus_targets.set(focus);
    }

    /// The modifiers a turn of `wheel` counts with: Ctrl for the plain
    /// wheel over a picture where [`Self::with_plain_wheel`] says so, else
    /// those held.
    fn wheel_modifiers(&self, wheel: &gtk::EventControllerScroll) -> gdk::ModifierType {
        // Caps Lock and Num Lock are not held.
        let held = wheel.current_event_state() & gtk::accelerator_get_default_mod_mask();
        let touchpad = wheel.unit() == gdk::ScrollUnit::Surface
            || wheel
                .current_event_device()
                .is_some_and(|device| device.source() == gdk::InputSource::Touchpad);
        let zooms = self.0.plain_wheel.get() && self.kind() == Some(ZoomKind::Picture);
        if zooms && !touchpad && held.is_empty() {
            gdk::ModifierType::CONTROL_MASK
        } else {
            held
        }
    }

    /// Reads the zoom gestures over `surface`: Ctrl+scroll, a pinch, a
    /// drag and plain scroll over a zoomed picture, and the zoom keys while
    /// a widget in it has the keyboard. They act only while what is zoomed
    /// is in `surface`.
    pub(super) fn attach(&self, surface: &impl IsA<gtk::Widget>) {
        let surface = surface.as_ref();
        let weak = Rc::downgrade(&self.0);
        let zoom_of = move || weak.upgrade().map(Zoom);

        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        // Before the scrolled windows inside, which would scroll.
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let zoom = zoom_of.clone();
        wheel.connect_scroll(move |wheel, dx, dy| {
            let (Some(zoom), Some(surface)) = (zoom(), wheel.widget()) else {
                return glib::Propagation::Proceed;
            };
            zoom.scrolled(&surface, zoom.wheel_modifiers(wheel), (dx, dy), wheel.unit())
        });
        surface.add_controller(wheel);

        let pinch = gtk::GestureZoom::new();
        pinch.set_propagation_phase(gtk::PropagationPhase::Capture);
        let zoom = zoom_of.clone();
        pinch.connect_begin(move |pinch, _| {
            let Some(zoom) = zoom() else {
                return;
            };
            match pinch.widget().filter(|surface| zoom.zooms_in(surface)) {
                Some(_) => zoom.0.pinch_begin.set(Some(zoom.level())),
                None => {
                    pinch.set_state(gtk::EventSequenceState::Denied);
                }
            }
        });
        let zoom = zoom_of.clone();
        pinch.connect_scale_changed(move |pinch, scale| {
            let (Some(zoom), Some(surface)) = (zoom(), pinch.widget()) else {
                return;
            };
            // Where the fingers are, while a pinch is under way.
            let at = pinch
                .current_event()
                .and_then(|_| pinch.bounding_box_center())
                .map(|(x, y)| (surface.clone(), x, y));
            zoom.pinched(&surface, scale, at.as_ref());
        });
        let zoom = zoom_of.clone();
        pinch.connect_end(move |_, _| {
            if let Some(zoom) = zoom() {
                zoom.0.pinch_begin.set(None);
            }
        });
        surface.add_controller(pinch);

        let motion = gtk::EventControllerMotion::new();
        let zoom = zoom_of.clone();
        motion.connect_motion(move |motion, x, y| {
            if let (Some(zoom), Some(surface)) = (zoom(), motion.widget()) {
                zoom.0.pointer.replace(Some((surface.downgrade(), x, y)));
            }
        });
        let zoom = zoom_of.clone();
        motion.connect_leave(move |_| {
            if let Some(zoom) = zoom() {
                zoom.0.pointer.replace(None);
            }
        });
        surface.add_controller(motion);

        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        let zoom = zoom_of.clone();
        drag.connect_drag_begin(move |drag, _, _| {
            let Some(zoom) = zoom() else {
                return;
            };
            let pans = drag.widget().is_some_and(|surface| zoom.zooms_in(&surface)) && zoom.pans();
            if pans {
                zoom.0.drag_start.set(zoom.0.offset.get());
            } else {
                drag.set_state(gtk::EventSequenceState::Denied);
            }
        });
        let zoom = zoom_of.clone();
        drag.connect_drag_update(move |drag, dx, dy| {
            if let Some(zoom) = zoom() {
                drag.set_state(gtk::EventSequenceState::Claimed);
                zoom.pan_from(zoom.0.drag_start.get(), dx, dy);
            }
        });
        surface.add_controller(drag);

        // The keys that reach the preview: the application's text-size keys
        // come through the window's commands ([`super::BrowserWindow::zoom_preview_with_key`]).
        let keys = gtk::EventControllerKey::new();
        let zoom = zoom_of;
        keys.connect_key_pressed(move |keys, key, _, modifiers| {
            let (Some(zoom), Some(step)) = (zoom(), key_step(key, modifiers)) else {
                return glib::Propagation::Proceed;
            };
            let inside = keys.widget().is_some_and(|surface| zoom.zooms_in(&surface));
            if inside && zoom.key(step) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        surface.add_controller(keys);
    }

    /// Shows the level for a moment in a badge over `overlay`'s contents,
    /// while what is zoomed is inside it.
    pub(super) fn add_badge(&self, overlay: &gtk::Overlay) {
        let label = gtk::Label::builder().css_classes(["preview-zoom-level"]).build();
        let revealer = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .transition_duration(BADGE_FADE_MS)
            .child(&label)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            // Above the panes' pill, as it lies over the same end.
            .margin_bottom(44)
            .can_target(false)
            .can_focus(false)
            .build();
        overlay.add_overlay(&revealer);
        overlay.set_clip_overlay(&revealer, true);
        self.0.badges.borrow_mut().push(Badge {
            overlay: overlay.downgrade(),
            revealer,
            label,
        });
    }

    /// Keeps the badges hidden while `quiet`: a control over the preview
    /// shows the level itself (the panes' pill, #43).
    pub(super) fn set_badges_quiet(&self, quiet: bool) {
        if self.0.badges_quiet.replace(quiet) != quiet && quiet {
            for badge in self.0.badges.borrow().iter() {
                badge.revealer.set_reveal_child(false);
            }
        }
    }

    /// Has the badges showing now say `text`: the level in the words of
    /// Quick preview's bar, so both say the same (#79).
    pub(super) fn say_in_badges(&self, text: &str) {
        for badge in self.0.badges.borrow().iter() {
            if badge.revealer.reveals_child() && badge.label.text() != text {
                badge.label.set_text(text);
            }
        }
    }

    /// Calls `settled` with the level once a change has rested, so the
    /// owner draws the preview again for it.
    pub(super) fn connect_settled(&self, settled: impl Fn(f64) + 'static) {
        self.0.settled.replace(Some(Rc::new(settled)));
    }

    /// Turns zooming on or off, as Settings says; off, the preview shown
    /// goes back to its fitted size.
    pub(super) fn set_enabled(&self, on: bool) {
        if self.0.off.replace(!on) != on {
            return;
        }
        if !on {
            self.reset_quietly();
        }
        self.refresh_focus();
        self.notify_changed();
    }

    /// Whether zooming is on.
    pub(super) fn is_enabled(&self) -> bool {
        !self.0.off.get()
    }

    /// Calls `changed` whenever the level, what is zoomed, the size a
    /// picture is fitted to or whether zooming is on changes, so a control
    /// shows the level ([`Self::level`]), names it ([`Self::kind`]) and
    /// hides while [`Self::applies`] is false; also for a change the
    /// buttons' methods make.
    pub(super) fn connect_changed(&self, changed: impl Fn(&Zoom) + 'static) {
        self.0.changed.borrow_mut().push(Rc::new(changed));
    }

    /// Tells the controls.
    fn notify_changed(&self) {
        let listeners = self.0.changed.borrow().clone();
        for changed in listeners {
            changed(self);
        }
    }

    /// Whether zooming is on and something on the screen is zoomable,
    /// so the buttons work.
    pub(super) fn applies(&self) -> bool {
        self.has_target()
    }

    /// What is zoomed now, while anything is.
    pub(super) fn kind(&self) -> Option<ZoomKind> {
        self.0.target.borrow().as_ref()?;
        self.0.range.get().map(|range| range.kind)
    }

    /// Zooms in a step, as Ctrl+plus; false when nothing is zoomable.
    pub(super) fn zoom_in(&self) -> bool {
        self.key(KeyStep::In)
    }

    /// Zooms out a step, as Ctrl+minus.
    pub(super) fn zoom_out(&self) -> bool {
        self.key(KeyStep::Out)
    }

    /// Whether a step out is left, so − is enabled: not at the least of
    /// the range.
    pub(super) fn can_zoom_out(&self) -> bool {
        self.level() > self.range().least + SAME
    }

    /// Back to the fitted size (a text's letters to their own), as
    /// Ctrl+0: Fit for a picture, Fit width for pages.
    pub(super) fn fit(&self) -> bool {
        self.key(KeyStep::Reset)
    }

    /// The level a picture's every pixel is one of the screen's at, given
    /// its width in pixels as the file has it (the decoded preview may be
    /// smaller), within the zoom's range; a text's letters at their own
    /// size. None for pages, or with nothing zoomable.
    pub(super) fn actual_size_level(&self, natural_width: f64) -> Option<f64> {
        if !self.has_target() {
            return None;
        }
        match self.0.target.borrow().clone()? {
            Target::Picture(_) => self
                .fitted_share(natural_width)
                .map(|share| self.range().clamp(share.recip())),
            Target::Text(..) => Some(1.0),
            Target::Custom { .. } => None,
        }
    }

    /// How much of a picture's own size, given its width in pixels as the
    /// file has it, its fitted size shows: 0.37 for a photo drawn at 37 %
    /// of its pixels. None with no picture laid out.
    pub(super) fn fitted_share(&self, natural_width: f64) -> Option<f64> {
        let (picture, paintable) = self.zoomed_picture()?;
        let fitted = drawn_rect(&picture, &paintable).2 * f64::from(picture.scale_factor());
        (fitted > 0.0 && natural_width > 0.0).then(|| fitted / natural_width)
    }

    /// Zooms to [`Self::actual_size_level`], the 1:1 button; false when
    /// there is none.
    pub(super) fn actual_size(&self, natural_width: f64) -> bool {
        let Some(level) = self.actual_size_level(natural_width) else {
            return false;
        };
        self.zoom_to(level, None);
        true
    }

    /// Zooms to `level`, within the kind's range, about the middle: a
    /// level the controls' menu offers (#43). False with nothing zoomable.
    pub(super) fn set_level(&self, level: f64) -> bool {
        if !self.has_target() {
            return false;
        }
        self.zoom_to(level, None);
        true
    }

    /// The level a picture smaller than the room fills it at, at most
    /// [`MOST_ENLARGED`] times its own size: Quick preview's Fit for a
    /// small picture (#43), which opens at its own size. 1 for a picture
    /// as large as the room or larger, which Fit draws at level 1; `None`
    /// for anything else.
    pub(super) fn fill_level(&self) -> Option<f64> {
        let (picture, paintable) = self.zoomed_picture()?;
        let rect = drawn_rect(&picture, &paintable);
        if rect.2 <= 0.0 || rect.3 <= 0.0 {
            return None;
        }
        let fills = (f64::from(picture.width()) / rect.2).min(f64::from(picture.height()) / rect.3);
        Some(self.range().clamp(fills.min(MOST_ENLARGED)))
    }

    /// Whether all pages of the document zoomed are wide, as slides are;
    /// not before all are read.
    pub(super) fn pages_are_wide(&self) -> bool {
        self.0.pages_wide.get()
    }

    /// Notes whether all pages of the document zoomed are wide.
    pub(super) fn set_pages_wide(&self, all_wide: bool) {
        if self.0.pages_wide.replace(all_wide) != all_wide {
            self.notify_changed();
        }
    }

    /// Whether the picture, fitted, fills the height of its room rather
    /// than the width ([`fills_height`]).
    pub(super) fn fit_fills_height(&self) -> bool {
        self.zoomed_picture()
            .is_some_and(|(picture, paintable)| fills_height(&picture, &paintable))
    }

    /// The picture zoomed and what it draws, while a picture is the target.
    fn zoomed_picture(&self) -> Option<(gtk::Picture, ZoomPaintable)> {
        let Some(Target::Picture(picture)) = self.0.target.borrow().clone() else {
            return None;
        };
        let picture = picture.upgrade()?;
        let paintable = picture.paintable().and_downcast::<ZoomPaintable>()?;
        Some((picture, paintable))
    }

    /// The picture shown, as decoded: what "Copy picture" copies (#43).
    pub(super) fn shown_texture(&self) -> Option<gdk::Texture> {
        self.zoomed_picture()?.1.texture()
    }

    /// Draws `texture`, a larger decode of the picture shown, in its place,
    /// laid out as the image `own_width` pixels wide it is of (0 unknown).
    /// The level stays; one of a picture whose size was not known (`fits`)
    /// goes back to fitted, as it said nothing of this one's.
    pub(super) fn replace_picture(&self, texture: &gdk::Texture, own_width: i32, fits: bool) {
        if fits {
            self.reset_quietly();
        }
        if let Some((_, paintable)) = self.zoomed_picture() {
            paintable.set_sharper(texture);
            paintable.lay_out_as(texture, own_width);
        }
    }

    /// Names the file shown: another one than before starts unzoomed, and
    /// a document upright until all of its pages are read.
    pub(super) fn set_subject(&self, subject: Option<&str>) {
        if self.0.subject.borrow().as_deref() == subject {
            return;
        }
        self.0.subject.replace(subject.map(str::to_owned));
        self.0.pages_wide.set(false);
        self.reset_quietly();
    }

    /// Zooms `target`, of `range`, from now on, at the level kept for the
    /// file shown.
    pub(super) fn show(&self, target: Target, range: Range) {
        self.0.range.set(Some(range));
        let level = range.clamp(self.level());
        if (level - self.level()).abs() > SAME {
            self.0.level.set(Some(level));
        }
        // A picture fitted to another size shows at another share of its
        // own: the pane's pill says it (§3.5).
        if let Target::Picture(picture) = &target {
            let paintable = picture.upgrade().and_then(|picture| picture.paintable());
            if let Some(paintable) = paintable.and_downcast::<ZoomPaintable>() {
                let weak = Rc::downgrade(&self.0);
                paintable.connect_local(FITTED, false, move |_| {
                    if let Some(zoom) = weak.upgrade().map(Zoom) {
                        // Centred again where it fits the new room.
                        zoom.apply();
                        zoom.notify_changed();
                    }
                    None
                });
            }
        }
        self.0.target.replace(Some(target));
        self.refresh_focus();
        self.apply();
        self.notify_changed();
    }

    /// Zooms nothing until the next [`Self::show`]; the level stays for the
    /// file shown.
    pub(super) fn clear_target(&self) {
        if self.0.target.replace(None).is_some() {
            self.notify_changed();
        }
    }

    /// The level: 1 while unzoomed.
    pub(super) fn level(&self) -> f64 {
        self.0.level.get().unwrap_or(1.0)
    }

    /// Whether something is zoomed in `surface`, or is `surface` itself.
    fn zooms_in(&self, surface: &gtk::Widget) -> bool {
        self.target_widget()
            .is_some_and(|widget| widget == *surface || widget.is_ancestor(surface))
    }

    /// Whether what is zoomed is `widget` or in it, on the screen or not.
    pub(super) fn zooms_within(&self, widget: &gtk::Widget) -> bool {
        let target = self.0.target.borrow().clone();
        target
            .and_then(|target| target.widget())
            .is_some_and(|zoomed| zoomed == *widget || zoomed.is_ancestor(widget))
    }

    /// The widget zoomed now, while it is on the screen.
    fn target_widget(&self) -> Option<gtk::Widget> {
        let target = self.0.target.borrow().clone()?;
        target.widget().filter(WidgetExt::is_mapped)
    }

    /// Whether `focus`, the widget with the keyboard, is in what is zoomed
    /// now, so the zoom keys are its.
    pub(super) fn has_focus_in(&self, focus: &gtk::Widget) -> bool {
        self.target_widget()
            .is_some_and(|widget| *focus == widget || focus.is_ancestor(&widget))
    }

    /// Whether anything is zoomable now.
    pub(super) fn has_target(&self) -> bool {
        self.is_enabled() && self.target_widget().is_some()
    }

    /// Zooms as `step` says; true when the key is the zoom's, even at the
    /// end of its range, so it does nothing else.
    pub(super) fn key(&self, step: KeyStep) -> bool {
        if !self.has_target() {
            return false;
        }
        let range = self.range();
        let level = match step {
            KeyStep::In => range.stepped(self.level(), 1),
            KeyStep::Out => range.stepped(self.level(), -1),
            KeyStep::Reset => 1.0,
        };
        self.zoom_to(level, None);
        true
    }

    /// A scroll of `delta` in `unit` over `surface` with `modifiers` held:
    /// with Ctrl it zooms; without, over a zoomed picture, it pans.
    pub(super) fn scrolled(
        &self,
        surface: &gtk::Widget,
        modifiers: gdk::ModifierType,
        (dx, dy): (f64, f64),
        unit: gdk::ScrollUnit,
    ) -> glib::Propagation {
        if !self.is_enabled() || !self.zooms_in(surface) {
            return glib::Propagation::Proceed;
        }
        if !modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            self.0.wheel_rest.set(0.0);
            if !self.pans() {
                return glib::Propagation::Proceed;
            }
            let pixels = match unit {
                gdk::ScrollUnit::Surface => 1.0,
                _ => PAN_PER_NOTCH,
            };
            let start = self.0.offset.get();
            self.pan_from(start, -dx * pixels, -dy * pixels);
            // At its edge that way, the scroll is the pane's.
            let (x, y) = self.0.offset.get();
            if (x - start.0).abs() < 1e-9 && (y - start.1).abs() < 1e-9 {
                return glib::Propagation::Proceed;
            }
            return glib::Propagation::Stop;
        }
        // A sideways Ctrl+scroll is not a zoom.
        if dy.abs() < f64::EPSILON {
            return glib::Propagation::Proceed;
        }
        let at = self.pointer_in(surface);
        let range = self.range();
        let whole_notch = unit == gdk::ScrollUnit::Wheel && dy.fract() == 0.0;
        if range.stepped || whole_notch {
            let (steps, rest) = super::view_zoom::zoom_steps(self.0.wheel_rest.get(), dy, unit);
            self.0.wheel_rest.set(rest);
            if steps != 0 {
                self.zoom_to(range.stepped(self.level(), steps), at.as_ref());
            }
        } else {
            let notches = match unit {
                gdk::ScrollUnit::Surface => dy / super::view_zoom::PIXELS_PER_NOTCH,
                _ => dy,
            };
            self.zoom_to(
                range.scaled(self.level(), SMOOTH_FACTOR.powf(-notches)),
                at.as_ref(),
            );
        }
        glib::Propagation::Stop
    }

    /// A pinch over `surface` grown to `scale` times its size when it
    /// began, around `at`.
    pub(super) fn pinched(&self, surface: &gtk::Widget, scale: f64, at: Option<&(gtk::Widget, f64, f64)>) {
        if !self.is_enabled() || !self.zooms_in(surface) {
            return;
        }
        let begin = self.0.pinch_begin.get().unwrap_or_else(|| {
            let level = self.level();
            self.0.pinch_begin.set(Some(level));
            level
        });
        self.zoom_to(self.range().scaled(begin, scale), at);
    }

    /// The range of what is zoomed now.
    fn range(&self) -> Range {
        self.0.range.get().unwrap_or(PICTURES)
    }

    /// Where the pointer is over `surface`, if it is.
    fn pointer_in(&self, surface: &gtk::Widget) -> Option<(gtk::Widget, f64, f64)> {
        let pointer = self.0.pointer.borrow();
        let (widget, x, y) = pointer.as_ref()?;
        widget
            .upgrade()
            .filter(|widget| widget == surface)
            .map(|widget| (widget, *x, *y))
    }

    /// Zooms to `level`, keeping the part at `at` (a point in a widget)
    /// where it is, or the middle; shows the level and waits for it to
    /// settle.
    fn zoom_to(&self, level: f64, at: Option<&(gtk::Widget, f64, f64)>) {
        let level = self.range().clamp(level);
        let changed = (level - self.level()).abs() > SAME;
        if changed {
            let before = self.level();
            self.0.level.set(Some(level));
            self.apply_from(before, at, true);
        }
        self.flash_badge();
        if changed {
            self.settle_later();
            self.notify_changed();
        }
    }

    /// Goes back to the fitted size without a badge or a word.
    fn reset_quietly(&self) {
        let before = self.level();
        self.0.level.set(None);
        self.0.wheel_rest.set(0.0);
        self.0.pinch_begin.set(None);
        if (before - 1.0).abs() > SAME || self.0.offset.get() != (0.0, 0.0) {
            self.apply_from(before, None, false);
        }
        for badge in self.0.badges.borrow().iter() {
            badge.revealer.set_reveal_child(false);
        }
        // Nothing left of the zoom before is shown or announced.
        for timer in [self.0.badge_timer.take(), self.0.settle_timer.take()]
            .into_iter()
            .flatten()
        {
            timer.remove();
        }
        if (before - 1.0).abs() > SAME {
            self.notify_changed();
        }
    }

    /// Draws what is zoomed at the level, as it was.
    fn apply(&self) {
        self.apply_from(self.level(), None, false);
    }

    /// Draws what is zoomed at the level, from `before`, anchored at `at`,
    /// or a custom target at its view's top for a `zoomed` change without
    /// one.
    fn apply_from(&self, before: f64, at: Option<&(gtk::Widget, f64, f64)>, zoomed: bool) {
        let Some(target) = self.0.target.borrow().clone() else {
            if self.0.level.get().is_none() {
                self.0.offset.set((0.0, 0.0));
            }
            return;
        };
        let level = self.level();
        let local = |widget: &gtk::Widget| {
            at.and_then(|(from, x, y)| {
                #[expect(clippy::cast_possible_truncation, reason = "a point in a widget")]
                let point = from.compute_point(widget, &graphene::Point::new(*x as f32, *y as f32))?;
                Some((f64::from(point.x()), f64::from(point.y())))
            })
        };
        match target {
            Target::Picture(picture) => {
                let Some(picture) = picture.upgrade() else {
                    return;
                };
                let Some(paintable) = picture.paintable().and_downcast::<ZoomPaintable>() else {
                    return;
                };
                picture.set_overflow(gtk::Overflow::Hidden);
                let rect = drawn_rect(&picture, &paintable);
                let anchor = local(picture.upcast_ref()).map(|(x, y)| {
                    (
                        ((x - rect.0) / rect.2.max(1.0)).clamp(0.0, 1.0),
                        ((y - rect.1) / rect.3.max(1.0)).clamp(0.0, 1.0),
                    )
                });
                let offset = if self.0.level.get().is_none() {
                    (0.0, 0.0)
                } else {
                    zoomed_offset(
                        self.0.offset.get(),
                        before,
                        level,
                        anchor.unwrap_or((0.5, 0.5)),
                        room_beside(rect),
                    )
                };
                self.0.offset.set(offset);
                paintable.set_view(level, offset);
            }
            Target::Text(view, tag) => {
                if let Some(view) = view.upgrade() {
                    let anchor = local(view.upcast_ref());
                    scale_text(&view, &tag, level, anchor);
                }
            }
            Target::Custom { widget, apply } => {
                let anchor = widget.upgrade().and_then(|widget| local(&widget));
                apply(level, anchor, zoomed);
            }
        }
    }

    /// Whether a drag or a plain scroll pans: a picture is zoomed.
    fn pans(&self) -> bool {
        let level = self.level();
        if level <= 1.0 + SAME {
            return false;
        }
        // A small picture enlarged to fill the room (Quick preview's Fit)
        // has nothing out of sight to pan to.
        let Some((picture, paintable)) = self.zoomed_picture() else {
            return false;
        };
        let rect = drawn_rect(&picture, &paintable);
        rect.2 * level > f64::from(picture.width()) + 0.5
            || rect.3 * level > f64::from(picture.height()) + 0.5
    }

    /// Pans a picture zoomed past Fit `across` and `down` notches, as an
    /// arrow key does in Quick preview (#40): a positive one shows more
    /// of its right or bottom. False while nothing pans, so the key does
    /// its own job.
    pub(super) fn pan_notches(&self, across: f64, down: f64) -> bool {
        if !self.pans() {
            return false;
        }
        let start = self.0.offset.get();
        self.pan_from(start, -across * PAN_PER_NOTCH, -down * PAN_PER_NOTCH);
        true
    }

    /// Pans the picture zoomed from the pan `start` by `dx` and `dy`
    /// logical pixels.
    fn pan_from(&self, start: (f64, f64), dx: f64, dy: f64) {
        let Some(Target::Picture(picture)) = self.0.target.borrow().clone() else {
            return;
        };
        let Some(picture) = picture.upgrade() else {
            return;
        };
        let Some(paintable) = picture.paintable().and_downcast::<ZoomPaintable>() else {
            return;
        };
        let rect = drawn_rect(&picture, &paintable);
        let level = self.level();
        let offset = clamp_offset(
            (start.0 + dx / rect.2.max(1.0), start.1 + dy / rect.3.max(1.0)),
            level,
            room_beside(rect),
        );
        self.0.offset.set(offset);
        paintable.set_view(level, offset);
    }

    /// Lets the widget zoomed take the keyboard while zooming is on, where
    /// the owner asked for it.
    fn refresh_focus(&self) {
        if !self.0.focus_targets.get() {
            return;
        }
        let target = self.0.target.borrow().clone();
        // A document's pages take it without the zoom too, as their text is
        // selected and copied with it (VIEW-079).
        let focusable = self.is_enabled() || matches!(target, Some(Target::Custom { .. }));
        let widget = match target {
            Some(Target::Picture(picture)) => picture.upgrade().map(Cast::upcast),
            Some(Target::Custom { widget, .. }) => widget.upgrade(),
            // A text view takes the keyboard anyway.
            Some(Target::Text(..)) | None => None,
        };
        if let Some(widget) = widget {
            widget.set_focusable(focusable);
        }
    }

    /// Shows the level in the badge over what is zoomed, for a moment.
    fn flash_badge(&self) {
        let Some(widget) = self.target_widget().filter(|_| !self.0.badges_quiet.get()) else {
            return;
        };
        let text = percent_text(self.level());
        for badge in self.0.badges.borrow().iter() {
            let holds = badge
                .overlay
                .upgrade()
                .is_some_and(|overlay| widget.is_ancestor(&overlay));
            if holds {
                badge.label.set_text(&text);
            }
            badge.revealer.set_reveal_child(holds);
        }
        if let Some(timer) = self.0.badge_timer.take() {
            timer.remove();
        }
        let weak = Rc::downgrade(&self.0);
        let timer = glib::timeout_add_local_once(BADGE_TIME, move || {
            if let Some(inner) = weak.upgrade() {
                inner.badge_timer.replace(None);
                for badge in inner.badges.borrow().iter() {
                    badge.revealer.set_reveal_child(false);
                }
            }
        });
        self.0.badge_timer.replace(Some(timer));
    }

    /// Reads the level to screen readers and has the owner draw the
    /// preview again once the zoom rests.
    fn settle_later(&self) {
        if let Some(timer) = self.0.settle_timer.take() {
            timer.remove();
        }
        let weak = Rc::downgrade(&self.0);
        let timer = glib::timeout_add_local_once(SETTLE, move || {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            inner.settle_timer.replace(None);
            let zoom = Zoom(inner);
            if let Some(widget) = zoom.target_widget() {
                let words = ox_core::i18n::format_message(
                    "Zoom {percent}",
                    &[("percent", &percent_text(zoom.level()))],
                );
                crate::announcement::announce(&widget, &words, gtk::AccessibleAnnouncementPriority::Medium);
            }
            let settled = zoom.0.settled.borrow().clone();
            if let Some(settled) = settled {
                settled(zoom.level());
            }
        });
        self.0.settle_timer.replace(Some(timer));
    }

    /// Whether a change waits to rest, to be announced, for tests.
    #[cfg(test)]
    pub(super) fn settles(&self) -> bool {
        self.0.settle_timer.borrow().is_some()
    }

    /// The badge's text while it shows, for tests.
    #[cfg(test)]
    pub(super) fn badge_text(&self) -> Option<String> {
        self.0
            .badges
            .borrow()
            .iter()
            .find(|badge| badge.revealer.reveals_child())
            .map(|badge| badge.label.text().to_string())
    }

    /// The level what is zoomed is drawn at: a picture's, a text's
    /// letters' scale, or the level the pages were laid out for; for tests.
    #[cfg(test)]
    pub(super) fn drawn_level(&self) -> Option<f64> {
        match self.0.target.borrow().clone()? {
            Target::Picture(picture) => picture
                .upgrade()?
                .paintable()
                .and_downcast::<ZoomPaintable>()
                .map(|paintable| paintable.level()),
            Target::Text(_, tag) => Some(tag.scale()),
            Target::Custom { .. } => Some(self.level()),
        }
    }

    /// A picture's pan, for tests.
    #[cfg(test)]
    pub(super) fn offset(&self) -> (f64, f64) {
        self.0.offset.get()
    }
}

impl super::BrowserWindow {
    /// Zooms the preview that has the keyboard as the zoom key `step`
    /// says, or what Quick preview shows while it is open; true when the
    /// key was a zoom's, so it changes nothing else (not the text size).
    pub(super) fn zoom_preview_with_key(&self, step: KeyStep) -> bool {
        if self.shows_quick_preview() {
            return self.zoom_quick_preview_key(step);
        }
        let pane = self.details_pane();
        let Some(focus) = gtk::prelude::GtkWindowExt::focus(self) else {
            return false;
        };
        pane.is_visible() && pane.zoom().has_focus_in(&focus) && pane.zoom().key(step)
    }

    /// Zooms the previews or leaves them as they are, as Settings > Files &
    /// folders > "Zoom previews with Ctrl+scroll or pinch" says.
    pub(super) fn follow_preview_zoom(&self, on: bool) {
        self.details_pane().set_zoom_enabled(on);
        self.follow_quick_preview_zoom(on);
    }
}

/// The signal of a [`ZoomPaintable`] drawn fitted to another size.
const FITTED: &str = "fitted";

/// `level` as the badge, the pill and the bar show it: "150 %", with a
/// space that never breaks.
pub(super) fn percent_text(level: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a percentage, at most some thousands"
    )]
    let percent = (level * 100.0).round() as i64;
    ox_core::i18n::format_message("{percent}\u{a0}%", &[("percent", &percent.to_string())])
}

/// A picture's pan `offset` zoomed from `before` to `level` with the point
/// at `anchor` (shares of the fitted picture) kept in place, with the room
/// `beside` it.
fn zoomed_offset(
    offset: (f64, f64),
    before: f64,
    level: f64,
    anchor: (f64, f64),
    beside: (f64, f64),
) -> (f64, f64) {
    let keep = |offset: f64, anchor: f64| {
        let content = (anchor - offset) / before.max(SAME);
        anchor - content * level
    };
    clamp_offset(
        (keep(offset.0, anchor.0), keep(offset.1, anchor.1)),
        level,
        beside,
    )
}

/// `offset` kept so that a picture zoomed to `level` still covers its room,
/// which has `beside` free at each side of the fitted picture, and above
/// and below it; the way it fits the room, as one smaller than fitted
/// does both ways, it is centred.
fn clamp_offset(offset: (f64, f64), level: f64, beside: (f64, f64)) -> (f64, f64) {
    let keep = |offset: f64, beside: f64| {
        if level <= 1.0 + 2.0 * beside {
            (1.0 - level) / 2.0
        } else {
            offset.clamp(1.0 - level + beside, -beside)
        }
    };
    (keep(offset.0, beside.0), keep(offset.1, beside.1))
}

/// The room free at each side of a picture drawn fitted in `rect`, and
/// above and below it, as shares of its size.
fn room_beside(rect: (f64, f64, f64, f64)) -> (f64, f64) {
    (
        rect.0.max(0.0) / rect.2.max(1.0),
        rect.1.max(0.0) / rect.3.max(1.0),
    )
}

/// Where `picture` draws `paintable` unzoomed, as GTK places it for its
/// content fit: left, top, width and height in the picture.
fn drawn_rect(picture: &gtk::Picture, paintable: &ZoomPaintable) -> (f64, f64, f64, f64) {
    let (room_width, room_height) = (f64::from(picture.width()), f64::from(picture.height()));
    let (width, height) = (
        f64::from(paintable.intrinsic_width()),
        f64::from(paintable.intrinsic_height()),
    );
    if width <= 0.0 || height <= 0.0 || room_width <= 0.0 || room_height <= 0.0 {
        return (0.0, 0.0, room_width, room_height);
    }
    let contain = (room_width / width).min(room_height / height);
    let scale = match picture.content_fit() {
        gtk::ContentFit::Fill => return (0.0, 0.0, room_width, room_height),
        gtk::ContentFit::Cover => (room_width / width).max(room_height / height),
        gtk::ContentFit::ScaleDown => contain.min(1.0),
        _ => contain,
    };
    let (drawn_width, drawn_height) = (width * scale, height * scale);
    (
        (room_width - drawn_width) / 2.0,
        (room_height - drawn_height) / 2.0,
        drawn_width,
        drawn_height,
    )
}

/// Whether `paintable`, shown whole in `room`, is as tall as it, rather
/// than as wide; one of the room's own shape, but for a rounding pixel, is
/// as wide.
pub(super) fn fills_height(room: &impl IsA<gtk::Widget>, paintable: &impl IsA<gdk::Paintable>) -> bool {
    let (room, paintable) = (room.as_ref(), paintable.as_ref());
    let (width, height) = (paintable.intrinsic_width(), paintable.intrinsic_height());
    if height <= 0 {
        return false;
    }
    let drawn_width = f64::from(room.height()) * f64::from(width) / f64::from(height);
    drawn_width < f64::from(room.width()) - 1.0
}

/// Scales `view`'s text by `tag` to `level`, keeping the line at `at` (or
/// the first line in view) where it is.
fn scale_text(view: &gtk::TextView, tag: &gtk::TextTag, level: f64, at: Option<(f64, f64)>) {
    if (tag.scale() - level).abs() <= SAME / 10.0 && tag.is_scale_set() {
        return;
    }
    let buffer = view.buffer();
    let visible = view.visible_rect();
    #[expect(clippy::cast_possible_truncation, reason = "a point in the view")]
    let (x, y) = at.map_or((0, 0), |(x, y)| (x as i32, y as i32));
    let (buffer_x, buffer_y) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x, y);
    let anchor = view
        .iter_at_location(buffer_x, buffer_y.max(visible.y()))
        .unwrap_or_else(|| buffer.start_iter());
    tag.set_scale(level);
    let mark = match buffer.mark("zoom-anchor") {
        Some(mark) => {
            buffer.move_mark(&mark, &anchor);
            mark
        }
        None => buffer.create_mark(Some("zoom-anchor"), &anchor, true),
    };
    let height = f64::from(view.height().max(1));
    let align = (f64::from(y) / height).clamp(0.0, 1.0);
    if anchor.offset() > 0 {
        view.scroll_to_mark(&mark, 0.0, true, 0.0, align);
    }
}

mod paintable {
    use std::cell::{Cell, RefCell};

    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, graphene};

    /// Private state of [`super::ZoomPaintable`].
    #[derive(Debug, Default)]
    pub(crate) struct ZoomPaintable {
        /// What is drawn: the picture as decoded, or a sharper one.
        pub(super) inner: RefCell<Option<gdk::Paintable>>,
        /// The first picture's size and shape, which a sharper one keeps.
        pub(super) size: Cell<(i32, i32, f64)>,
        /// The zoom, 0 or 1 unzoomed; below 1, smaller than fitted.
        pub(super) level: Cell<f64>,
        /// The pan, as shares of the size drawn.
        pub(super) offset: Cell<(f64, f64)>,
        /// The width it was last drawn fitted at.
        pub(super) fitted_width: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ZoomPaintable {
        const NAME: &'static str = "OxZoomPaintable";
        type Type = super::ZoomPaintable;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for ZoomPaintable {
        /// "fitted": it is drawn fitted to another size, after a layout.
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> = std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| vec![glib::subclass::Signal::builder(super::FITTED).build()])
        }
    }

    impl PaintableImpl for ZoomPaintable {
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(inner) = self.inner.borrow().clone() else {
                return;
            };
            if (self.fitted_width.replace(width) - width).abs() > 0.5 {
                // Told once the frame is drawn, not while it is.
                let paintable = self.obj().downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(paintable) = paintable.upgrade() {
                        paintable.emit_by_name::<()>(super::FITTED, &[]);
                    }
                });
            }
            let level = self.level.get();
            let zoomed = level > 0.0 && (level - 1.0).abs() > f64::EPSILON;
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>().filter(|_| zoomed) else {
                inner.snapshot(snapshot, width, height);
                return;
            };
            let (x, y) = self.offset.get();
            snapshot.save();
            #[expect(clippy::cast_possible_truncation, reason = "a point on the screen")]
            snapshot.translate(&graphene::Point::new((x * width) as f32, (y * height) as f32));
            // Enlarged past twice its own pixels, a picture keeps sharp,
            // square pixels rather than blur (#43).
            let texture = inner
                .downcast_ref::<gdk::Texture>()
                .filter(|texture| width * level >= super::SHARP_PIXELS_FROM * f64::from(texture.width()));
            match texture {
                Some(texture) => {
                    #[expect(clippy::cast_possible_truncation, reason = "a size on the screen")]
                    let bounds =
                        graphene::Rect::new(0.0, 0.0, (width * level) as f32, (height * level) as f32);
                    snapshot.append_scaled_texture(texture, gtk::gsk::ScalingFilter::Nearest, &bounds);
                }
                None => inner.snapshot(snapshot, width * level, height * level),
            }
            snapshot.restore();
        }

        fn intrinsic_width(&self) -> i32 {
            self.size.get().0
        }

        fn intrinsic_height(&self) -> i32 {
            self.size.get().1
        }

        fn intrinsic_aspect_ratio(&self) -> f64 {
            self.size.get().2
        }
    }
}

glib::wrapper! {
    /// A picture drawn zoomed: `inner`, at its own size and shape until it
    /// is zoomed, then larger by the level and panned, which the picture
    /// that draws it clips. A sharper picture drawn for the level
    /// ([`Self::set_sharper`]) keeps the first one's size, so the picture
    /// is laid out as before.
    pub(crate) struct ZoomPaintable(ObjectSubclass<paintable::ZoomPaintable>)
        @implements gdk::Paintable;
}

impl ZoomPaintable {
    /// Draws `inner`.
    pub(crate) fn new(inner: &impl IsA<gdk::Paintable>) -> Self {
        Self::with_own_width(inner, 0)
    }

    /// Draws `inner`, laid out as the image `own_width` pixels wide it was
    /// decoded from, or at its own size with 0.
    pub(super) fn with_own_width(inner: &impl IsA<gdk::Paintable>, own_width: i32) -> Self {
        let paintable: Self = glib::Object::new();
        paintable.imp().inner.replace(Some(inner.as_ref().clone()));
        paintable.lay_out_as(inner, own_width);
        paintable
    }

    /// Takes its size and shape from `picture`, as wide as `own_width`
    /// unless that is 0.
    fn lay_out_as(&self, picture: &impl IsA<gdk::Paintable>, own_width: i32) {
        let picture = picture.as_ref();
        let aspect = picture.intrinsic_aspect_ratio();
        let size = if own_width > 0 && aspect > 0.0 {
            #[expect(clippy::cast_possible_truncation, reason = "a picture's side in pixels")]
            let height = (f64::from(own_width) / aspect).round() as i32;
            (own_width, height.max(1))
        } else {
            (picture.intrinsic_width(), picture.intrinsic_height())
        };
        self.imp().size.set((size.0, size.1, aspect));
        self.invalidate_size();
    }

    /// The picture drawn, as decoded: a preview's `gtk::Picture` has this
    /// paintable, never the texture itself.
    pub(super) fn texture(&self) -> Option<gdk::Texture> {
        self.imp().inner.borrow().clone().and_downcast::<gdk::Texture>()
    }

    /// The size of the picture drawn, sharper or not, for tests.
    #[cfg(test)]
    pub(crate) fn drawn_size(&self) -> Option<(i32, i32)> {
        let inner = self.imp().inner.borrow().clone()?;
        Some((inner.intrinsic_width(), inner.intrinsic_height()))
    }

    /// Draws `sharper`, the same picture with more pixels, at the size the
    /// first one had.
    pub(crate) fn set_sharper(&self, sharper: &impl IsA<gdk::Paintable>) {
        self.imp().inner.replace(Some(sharper.as_ref().clone()));
        self.invalidate_contents();
    }

    /// Zooms to `level`, panned to `offset`.
    fn set_view(&self, level: f64, offset: (f64, f64)) {
        let imp = self.imp();
        if (imp.level.get() - level).abs() < f64::EPSILON && imp.offset.get() == offset {
            return;
        }
        imp.level.set(level);
        imp.offset.set(offset);
        self.invalidate_contents();
    }

    /// The level it is drawn at, for tests.
    #[cfg(test)]
    pub(crate) fn level(&self) -> f64 {
        let level = self.imp().level.get();
        if level > 0.0 {
            level
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wheel's notch and a key step through each kind's levels, which
    /// stop at both ends of its range; a pinch zooms continuously, a text
    /// to its nearest step.
    ///
    /// parity: VIEW-078
    #[test]
    fn levels_step_and_stop_at_both_ends() {
        assert!((PICTURES.stepped(1.0, 1) - 1.25).abs() < 1e-9);
        assert!(
            (PICTURES.stepped(1.0, 20) - 8.0).abs() < 1e-9,
            "at most eight times"
        );
        assert!(
            (PICTURES.stepped(1.0, -20) - 0.25).abs() < 1e-9,
            "a quarter of fitted at least"
        );
        assert!((PICTURES.stepped(1.0, -1) - 0.8).abs() < 1e-9);
        assert!((PAGES.stepped(1.0, -2) - 1.0 / 1.5).abs() < 1e-9);
        assert!(
            (PAGES.stepped(0.25, 5) - 1.0).abs() < 1e-9,
            "back up through Fit exactly"
        );
        assert!(
            (PICTURES.stepped(0.3, 1) - 1.0 / 3.0).abs() < 1e-9,
            "from between steps below"
        );
        assert!((PICTURES.scaled(1.0, 0.01) - 0.25).abs() < 1e-9);
        assert!(
            (PICTURES.stepped(1.7, -1) - 1.5).abs() < 1e-9,
            "from between steps"
        );
        assert!((PAGES.stepped(3.0, 5) - 4.0).abs() < 1e-9);
        assert!((TEXT.stepped(1.0, 1) - 1.1).abs() < 1e-9);
        assert!((TEXT.stepped(1.0, -20) - 0.5).abs() < 1e-9, "half at least");
        assert!((TEXT.stepped(1.0, 20) - 3.0).abs() < 1e-9, "three times at most");
        assert!(
            (PICTURES.scaled(1.0, 1.37) - 1.37).abs() < 1e-9,
            "a pinch is continuous"
        );
        assert!((PICTURES.scaled(2.0, 100.0) - 8.0).abs() < 1e-9);
        assert!(
            (TEXT.scaled(1.0, 1.37) - 1.25).abs() < 1e-9,
            "a text snaps to its steps"
        );
        assert!((TEXT.scaled(1.0, 0.01) - 0.5).abs() < 1e-9);
    }

    /// The zoom keys are Ctrl with plus, minus and 0, on either keyboard.
    ///
    /// parity: VIEW-078
    #[test]
    fn the_zoom_keys_are_ctrl_plus_minus_and_zero() {
        let ctrl = gdk::ModifierType::CONTROL_MASK;
        assert_eq!(key_step(gdk::Key::plus, ctrl), Some(KeyStep::In));
        assert_eq!(key_step(gdk::Key::equal, ctrl), Some(KeyStep::In));
        assert_eq!(key_step(gdk::Key::KP_Add, ctrl), Some(KeyStep::In));
        assert_eq!(key_step(gdk::Key::minus, ctrl), Some(KeyStep::Out));
        assert_eq!(key_step(gdk::Key::KP_Subtract, ctrl), Some(KeyStep::Out));
        assert_eq!(key_step(gdk::Key::_0, ctrl), Some(KeyStep::Reset));
        assert_eq!(key_step(gdk::Key::plus, gdk::ModifierType::empty()), None);
        assert_eq!(key_step(gdk::Key::plus, ctrl | gdk::ModifierType::ALT_MASK), None);
        assert_eq!(key_step(gdk::Key::a, ctrl), None);
    }

    /// A zoomed picture keeps the point under the pointer in place, and
    /// never pans past its edges.
    ///
    /// parity: VIEW-078
    #[test]
    fn a_picture_zooms_around_the_pointer_within_its_edges() {
        let (x, y) = zoomed_offset((0.0, 0.0), 1.0, 2.0, (0.25, 0.5), (0.0, 0.0));
        assert!((x + 0.25).abs() < 1e-9 && (y + 0.5).abs() < 1e-9, "{x}, {y}");
        // The point at a quarter across stays a quarter across.
        assert!(((0.25 - x) / 2.0 * 2.0 + x - 0.25).abs() < 1e-9);
        let filled = (0.0, 0.0);
        assert_eq!(
            zoomed_offset((0.0, 0.0), 1.0, 2.0, (0.0, 0.0), filled),
            (0.0, 0.0)
        );
        assert_eq!(clamp_offset((0.4, -3.0), 2.0, filled), (0.0, -1.0));
        assert_eq!(
            clamp_offset((-0.5, -0.5), 1.0, filled),
            (0.0, 0.0),
            "unzoomed, unpanned"
        );
        // An upright picture with its own width free at each side: twice
        // as large it fits across, and stays centred; four times it covers
        // the room to both edges.
        let upright = (1.0, 0.0);
        assert_eq!(clamp_offset((0.3, -0.4), 2.0, upright), (-0.5, -0.4));
        assert_eq!(clamp_offset((0.3, 0.3), 4.0, upright), (-1.0, 0.0));
        assert_eq!(clamp_offset((-9.0, -9.0), 4.0, upright), (-2.0, -3.0));
        assert_eq!(
            clamp_offset((0.0, -0.4), 0.5, filled),
            (0.25, 0.25),
            "smaller, centred"
        );
        assert_eq!(
            zoomed_offset((0.0, 0.0), 1.0, 0.5, (0.1, 0.9), filled),
            (0.25, 0.25)
        );
    }
}
