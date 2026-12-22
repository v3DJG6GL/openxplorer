// SPDX-License-Identifier: AGPL-3.0-only
//! Fill window's bars (#43): the card's header (the title bar) and its
//! controls float over the preview, and show only while they are wanted
//! (the owner's rules of 2026-12-20).
//!
//! * The controls show while the pointer is in their band, from 12 px
//!   above them to the bottom, or the keyboard is in them (focus drawn,
//!   not a button merely clicked), or a popup of theirs is open, and fade
//!   3 s after it leaves, for every kind of file. Moving the pointer
//!   elsewhere never brings them back.
//! * As the card fills the window, and as it opens so, all three bars
//!   show, pinned or not; those not pinned fade after the same 3 s,
//!   unless the pointer or the keyboard is on them.
//! * The title bar shows likewise once the pointer has rested 300 ms in
//!   the top 74 px, and the filmstrip's pill (#42), 8 px above the
//!   controls, once it has rested 300 ms on the pill or 12 px around it;
//!   passing through shows neither. The keyboard in either shows it at
//!   once.
//! * Each has a pin on its top-right corner, a 20 px round button 4 px
//!   outside it that takes no width: pinned, it never fades. The title
//!   bar starts pinned; the pins are saved, for every window and after a
//!   restart (`QuickPreviewOptions`).
//! * The controls sit centred at their own width. While in use (the
//!   pointer in their band, the keyboard in them, or a step in the last
//!   1.5 s) their right end stays put, so ‹ and › never move under the
//!   pointer: they grow only leftward and never shrink; left alone they
//!   settle, centred, at their own width. They glide there over 220 ms
//!   ([`super::layer::Glide`]), at once with reduced motion.
//! * Pinned while the controls are not, the filmstrip takes their place
//!   at the bottom while they are hidden, and glides back above them as
//!   they show (owner, 2026-12-21). It never moves from under the
//!   pointer: on it at the bottom, the controls do not show, only from the
//!   edge below it or from beside it; on it above them, they stay.
//! * While a video plays, the pointer hides after 3 s at rest.
//!
//! Everything shown has the whole window, under the bars. Pages, text and
//! code keep room inside what scrolls for the controls and the pinned
//! title bar, so their ends can be read. While a video's controls are
//! away, a 2 px line along the bottom shows how much of it has played.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use ox_core::i18n::gettext;
use ox_core::settings::{PreferencesUpdate, QuickPreviewOptions};

use super::layer::{self, Glide};
use super::{
    BrowserWindow, QuickPreview, Shows, Tools, CONTROLS_HEIGHT, MARGIN, PAGE_GAP, PAGE_MARGIN, STRIP_WIDTH,
};
use crate::icons::{self, Icon};
use crate::window::archive_list::ArchiveList;
use crate::window::details_pane::{lay_out_text, PageRoom};
use crate::window::single_click::held_now;
use crate::window::widget_tree::show_bar;

/// How long a bar stays after the pointer leaves its band, and the
/// pointer at rest over a playing video.
pub(super) const HIDE_AFTER: Duration = Duration::from_secs(3);

/// How long the pointer rests in the top band before the title bar
/// shows.
const REST: Duration = Duration::from_millis(300);

/// The top band, from the window's top.
const TOP_BAND: f64 = 74.0;

/// How far above the controls their band starts, and how far around the
/// filmstrip's pill its band reaches.
const ABOVE_CONTROLS: f64 = 12.0;
const AROUND_STRIP: f64 = 12.0;

/// The filmstrip pill's distance above the controls (§5).
const ABOVE_STRIP: i32 = 8;

/// How long after a step the controls keep their right end.
const AFTER_STEP: Duration = Duration::from_millis(1500);

/// The bars' distance from the window's edges.
const EDGE: i32 = 12;

/// The narrowest floating controls with any of the file's own (§3.1).
const LEAST_WIDTH: i32 = 296;

/// A pin's size, and how far it stands outside its bar's corner.
const PIN: i32 = 20;
const PIN_OUT: i32 = 4;

/// How long a file's own controls may take to be whole, their caption and
/// level said, before their right end is one to keep.
const SETTLED: Duration = Duration::from_millis(500);

/// How long the controls glide to a new width or place.
const GLIDE: Duration = Duration::from_millis(220);

/// How long a bar fades (resources/skin/quick-preview.css).
const FADE: Duration = Duration::from_millis(300);

/// The floating title bar's height.
const TITLE_HEIGHT: i32 = 50;

/// The progress line's height, and the least of the Details strip's.
const PROGRESS_HEIGHT: i32 = 2;
const LEAST_DETAILS: i32 = 200;

/// A band the pointer rests in before its bar shows: the title bar's and
/// the filmstrip's.
#[derive(Debug, Default)]
pub(super) struct RestingBand {
    /// The pointer is in the band, and has rested there.
    inside: Cell<bool>,
    rested: Cell<bool>,
    /// The waits before the pointer counts as resting, and before the bar
    /// fades once it left.
    rest_wait: RefCell<Option<glib::SourceId>>,
    hide_wait: RefCell<Option<glib::SourceId>>,
}

impl RestingBand {
    /// Whether the pointer wants the bar: it rested in the band, or left
    /// it less than [`HIDE_AFTER`] ago.
    fn wants(&self) -> bool {
        self.rested.get() || self.hide_wait.borrow().is_some()
    }

    /// Stops both waits, the pointer out of the band.
    fn stop(&self) {
        for wait in [&self.rest_wait, &self.hide_wait] {
            if let Some(source) = wait.take() {
                source.remove();
            }
        }
        self.inside.set(false);
        self.rested.set(false);
    }
}

/// Which of [`Chrome`]'s resting bands a wait is for.
type PickBand = fn(&Chrome) -> &RestingBand;

/// The bars' state in Fill window.
#[derive(Debug)]
pub(super) struct Chrome {
    /// "Keep the controls shown".
    pub(super) controls_pin: gtk::ToggleButton,
    /// "Keep the title bar shown", on at first.
    pub(super) title_pin: gtk::ToggleButton,
    /// "Keep the filmstrip shown" (#42).
    pub(super) strip_pin: gtk::ToggleButton,
    /// The pointer is in the controls' band.
    in_bottom: Cell<bool>,
    /// The top band and the filmstrip's.
    top: RestingBand,
    strip: RestingBand,
    /// The waits before the controls fade, before the pointer hides, and
    /// before a step stops keeping the controls' right end.
    controls_wait: RefCell<Option<glib::SourceId>>,
    pointer_wait: RefCell<Option<glib::SourceId>>,
    step_wait: RefCell<Option<glib::SourceId>>,
    /// When the user last stepped to another item.
    last_step: Cell<Option<Instant>>,
    /// Where the controls go, and where they are drawn now.
    controls_place: Cell<Option<(i32, i32, i32, i32)>>,
    controls_glide: Glide,
    /// When a file's own controls were first placed since the card opened:
    /// they have a right end to keep [`SETTLED`] after it. Before that only
    /// ‹ n of m › shows while the file is read, then the caption and the
    /// level come, even with the pointer resting there.
    controls_since: Cell<Option<Instant>>,
    /// The controls show.
    controls_shown: Cell<bool>,
    /// Where the filmstrip's pill goes, whether that is the hidden
    /// controls' place, and where it is drawn now.
    strip_place: Cell<Option<(i32, i32, i32, i32)>>,
    strip_low: Cell<bool>,
    strip_glide: Glide,
    /// How far above the window's bottom the pill ends over the controls,
    /// which it keeps under the pointer.
    strip_rise: Cell<Option<i32>>,
    /// The wait while the pill fades at the hidden controls' place, before
    /// it goes back above them unseen.
    strip_fade: RefCell<Option<glib::SourceId>>,
    /// The pins and the pages' layout are being set as saved, not by the
    /// user.
    follows_saved: Cell<bool>,
    /// How many saves of them are still under way: what an earlier one
    /// saved is not taken back over a later choice.
    saving: Cell<u32>,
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
            strip_pin: pin(
                &gettext("Keep the filmstrip shown"),
                &gettext("Let the filmstrip hide"),
                false,
            ),
            in_bottom: Cell::new(false),
            top: RestingBand::default(),
            strip: RestingBand::default(),
            controls_wait: RefCell::default(),
            pointer_wait: RefCell::default(),
            step_wait: RefCell::default(),
            last_step: Cell::new(None),
            controls_place: Cell::new(None),
            controls_glide: Glide::default(),
            controls_since: Cell::new(None),
            controls_shown: Cell::new(false),
            strip_place: Cell::new(None),
            strip_low: Cell::new(false),
            strip_glide: Glide::default(),
            strip_rise: Cell::new(None),
            strip_fade: RefCell::default(),
            follows_saved: Cell::new(false),
            saving: Cell::new(0),
        }
    }

    /// Stops every wait, as the card closes or leaves Fill window.
    pub(super) fn stop_waiting(&self) {
        for wait in [
            &self.controls_wait,
            &self.pointer_wait,
            &self.step_wait,
            &self.strip_fade,
        ] {
            if let Some(source) = wait.take() {
                source.remove();
            }
        }
        self.top.stop();
        self.strip.stop();
        self.in_bottom.set(false);
        self.last_step.set(None);
        self.controls_glide.forget();
        self.controls_place.set(None);
        self.controls_since.set(None);
        self.strip_place.set(None);
        self.strip_low.set(false);
        self.strip_glide.forget();
        self.strip_rise.set(None);
    }

    /// Whether the pointer on the pinned filmstrip keeps the controls
    /// under it.
    fn strip_holds_controls(&self) -> bool {
        self.strip_pin.is_active() && self.strip.inside.get() && self.controls_shown.get()
    }

    /// Whether the filmstrip belongs at the hidden controls' place. Under
    /// the pointer it stays where it is; unpinned there, it stays until it
    /// has faded.
    fn strip_goes_low(&self, controls: bool) -> bool {
        let pinned = self.strip_pin.is_active() && !self.strip.inside.get();
        !controls && (pinned || self.strip_low.get())
    }

    /// Whether `point` is on the filmstrip at the controls' place, or
    /// above it, on the way there: that shows no controls.
    fn over_low_strip(&self, point: (f64, f64)) -> bool {
        self.strip_low.get()
            && self.strip_place.get().is_some_and(|(x, y, width, height)| {
                (f64::from(x)..f64::from(x + width + PIN_OUT)).contains(&point.0)
                    && point.1 < f64::from(y + height)
            })
    }

    /// The pins: the controls', the title bar's and the filmstrip's.
    pub(super) fn pins(&self) -> [&gtk::ToggleButton; 3] {
        [&self.controls_pin, &self.title_pin, &self.strip_pin]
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

impl BrowserWindow {
    /// Saves the pins, Two pages, Fit page, a table's fit, Wrap lines and how
    /// Markdown shows as the user left them.
    pub(super) fn save_quick_preview_options(&self) {
        let Some(preview) = self
            .quick_preview()
            .filter(|preview| !preview.chrome.follows_saved.get())
        else {
            return;
        };
        let [controls_pinned, title_bar_pinned, filmstrip_pinned] =
            preview.chrome.pins().map(ToggleButtonExt::is_active);
        let (two_pages, fit_page) = preview.controls.page_layout();
        let update = PreferencesUpdate {
            quick_preview_options: Some(QuickPreviewOptions {
                controls_pinned,
                title_bar_pinned,
                filmstrip_pinned,
                two_pages,
                fit_page,
                markdown_source: !preview.controls.formats_markdown(),
                table_fits_window: preview.controls.table_fits_window(),
                wrap_lines: preview.state.borrow().wrap,
            }),
            ..PreferencesUpdate::default()
        };
        let saving = &preview.chrome.saving;
        saving.set(saving.get() + 1);
        let failed = self.preference_failure_reply();
        let window = self.downgrade();
        self.context().update_preferences(update, move |result| {
            if let Some(window) = window.upgrade() {
                let saved = window.context().settings_data().preferences.quick_preview_options;
                if let Some(preview) = window.quick_preview() {
                    let saving = &preview.chrome.saving;
                    saving.set(saving.get().saturating_sub(1));
                }
                if result.is_ok() {
                    window.follow_quick_preview_options(saved);
                }
            }
            failed(result);
        });
    }

    /// Sets the pins, Two pages, Fit page, a table's fit, Wrap lines and how
    /// Markdown shows as saved, by any window.
    pub(super) fn follow_quick_preview_options(&self, saved: QuickPreviewOptions) {
        let Some(preview) = self
            .quick_preview()
            .filter(|preview| preview.chrome.saving.get() == 0)
        else {
            return;
        };
        preview.chrome.follows_saved.set(true);
        let pinned = [
            saved.controls_pinned,
            saved.title_bar_pinned,
            saved.filmstrip_pinned,
        ];
        for (pin, pinned) in preview.chrome.pins().into_iter().zip(pinned) {
            pin.set_active(pinned);
        }
        preview.controls.set_page_layout(saved.two_pages, saved.fit_page);
        preview.controls.set_table_fits_window(saved.table_fits_window);
        preview.state.borrow_mut().wrap = saved.wrap_lines;
        self.wrap_quick_preview_lines();
        if preview.controls.set_formats_markdown(!saved.markdown_source) {
            self.show_quick_markdown_again();
        }
        preview.chrome.follows_saved.set(false);
    }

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
        let strip = preview.filmstrip.widget();
        let floats = bar.parent().as_ref() == Some(preview.stage.upcast_ref());
        let card = preview.layer.card().and_downcast::<gtk::Box>();
        let pins = preview.chrome.pins();
        if fills && !floats {
            if let Some(card) = &card {
                card.remove(bar);
                card.remove(header);
                card.remove(strip);
            }
            header.set_valign(gtk::Align::Start);
            header.add_css_class("floating");
            strip.add_css_class("floating");
            preview.stage.add_overlay(header);
            preview.stage.add_overlay(bar);
            let [controls_pin, title_pin, strip_pin] = pins;
            preview.stage.add_overlay(controls_pin);
            preview.stage.add_overlay(title_pin);
            // Placed after the controls, which it sits above, and drawn over
            // them and their pin as it glides to their place.
            preview.stage.add_overlay(strip);
            preview.stage.add_overlay(strip_pin);
        } else if !fills && floats {
            for pin in pins {
                preview.stage.remove_overlay(pin);
            }
            preview.stage.remove_overlay(strip);
            preview.stage.remove_overlay(bar);
            preview.stage.remove_overlay(header);
            header.set_valign(gtk::Align::Fill);
            header.remove_css_class("floating");
            strip.remove_css_class("floating");
            if let Some(card) = &card {
                card.prepend(header);
                card.append(bar);
                card.append(strip);
            }
        }
        preview.controls.set_floating(fills);
        for pin in [&preview.chrome.title_pin, &preview.chrome.controls_pin] {
            pin.set_visible(fills);
        }
        preview.place_label.set_visible(fills);
        self.show_quick_header_lines();
        self.show_quick_bars_at_first();
        self.show_quick_filmstrip();
        self.keep_room_under_quick_bars();
        self.place_quick_details();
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
        let strip = preview.filmstrip.widget();
        let chrome = &preview.chrome;
        if !preview.layer.fills() {
            show_bar(bar, true);
            show_bar(&preview.header, true);
            show_bar(strip, true);
            preview.progress.set_visible(false);
            return;
        }
        let controls = chrome.controls_pin.is_active()
            || chrome.in_bottom.get()
            || keyboard_in(self, bar)
            || keyboard_in(self, &chrome.controls_pin)
            || (strip.is_visible() && chrome.strip_holds_controls())
            || preview.controls.has_open_popup()
            || chrome.controls_wait.borrow().is_some();
        let title = chrome.title_pin.is_active()
            || chrome.top.wants()
            || keyboard_in(self, &preview.header)
            || keyboard_in(self, &chrome.title_pin)
            || preview.open_with.is_active()
            || preview.header_fold.more.is_active();
        let filmstrip = chrome.strip_pin.is_active()
            || chrome.strip.wants()
            || keyboard_in(self, strip)
            || keyboard_in(self, &chrome.strip_pin);
        chrome.controls_shown.set(controls);
        chrome
            .strip_low
            .set(strip.is_visible() && chrome.strip_goes_low(controls));
        if !strip.is_visible() {
            // Not placed any more, it would never arrive.
            chrome.strip_glide.forget();
        }
        self.lift_faded_strip_later(chrome.strip_low.get() && !filmstrip);
        show_bar(bar, controls);
        show_bar(&chrome.controls_pin, controls);
        show_bar(&preview.header, title);
        show_bar(&chrome.title_pin, title);
        show_bar(strip, filmstrip);
        show_bar(&chrome.strip_pin, filmstrip);
        let is_video = preview.controls.shown_tools() == Tools::Video;
        preview.progress.set_visible(is_video && !controls);
        preview.stage.queue_allocate();
    }

    /// While the pill `fades` at the hidden controls' place, waits until
    /// it is gone, then puts it above them unseen, where it shows next.
    fn lift_faded_strip_later(&self, fades: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let waits = &preview.chrome.strip_fade;
        if !fades {
            if let Some(wait) = waits.take() {
                wait.remove();
            }
        } else if waits.borrow().is_none() {
            let window = self.downgrade();
            waits.replace(Some(glib::timeout_add_local_once(FADE, move || {
                let Some(window) = window.upgrade() else {
                    return;
                };
                if let Some(preview) = window.quick_preview() {
                    preview.chrome.strip_fade.replace(None);
                    preview.chrome.strip_low.set(false);
                    preview.chrome.strip_glide.forget();
                }
                window.refresh_quick_chrome();
            })));
        }
    }

    /// Shows every bar as the card starts to fill the window, or opens
    /// so, then leaves those not pinned to fade.
    pub(super) fn show_quick_bars_at_first(&self) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        if preview.layer.fills() {
            self.wait_to_hide_quick_controls();
            self.wait_in_resting_band(|chrome| &chrome.top, false);
            self.wait_in_resting_band(|chrome| &chrome.strip, false);
        }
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
            window.find_quick_pointer();
            window.refresh_quick_chrome();
        });
        if let Some(before) = preview.chrome.controls_wait.replace(Some(wait)) {
            before.remove();
        }
    }

    /// The pointer moved to (`x`, `y`) on the layer: into or out of a
    /// bar's band; over a playing video it shows again.
    pub(in crate::window) fn quick_pointer_moved(&self, x: f64, y: f64) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        preview.layer.set_cursor(None);
        if preview.layer.fills() {
            self.note_quick_pointer(x, y);
            self.hide_quick_pointer_later();
        }
    }

    /// Finds the pointer where it rests as the bars first shown are to
    /// fade: it need not have moved since the card filled the window. A
    /// bar under it stays.
    fn find_quick_pointer(&self) {
        let Some(preview) = self.quick_preview().filter(|preview| preview.layer.fills()) else {
            return;
        };
        let resting = held_now(preview.layer.upcast_ref())
            .and_then(|(_, point)| point)
            .filter(|(x, y)| preview.layer.contains(*x, *y));
        let Some((x, y)) = resting else {
            return;
        };
        self.note_quick_pointer(x, y);
        for band in [&preview.chrome.top, &preview.chrome.strip] {
            // A bar still hidden waits until the pointer has rested.
            if !band.wants() {
                continue;
            }
            if let Some(rest) = band.rest_wait.take() {
                rest.remove();
                band.rested.set(true);
            }
        }
    }

    /// Notes which bars' bands the point (`x`, `y`) of the layer is in.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a point in the window, well inside f32"
    )]
    fn note_quick_pointer(&self, x: f64, y: f64) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let point = preview
            .layer
            .compute_point(&preview.stage, &gtk::graphene::Point::new(x as f32, y as f32))
            .map_or((x, y), |point| (f64::from(point.x()), f64::from(point.y())));
        let chrome = &preview.chrome;
        let controls_top = chrome.controls_place.get().map_or_else(
            || f64::from(preview.stage.height() - CONTROLS_HEIGHT - EDGE),
            |(_, top, _, _)| f64::from(top),
        );
        let in_strip = preview.filmstrip.widget().is_visible()
            && chrome.strip_place.get().is_some_and(|(x, y, width, height)| {
                let (x, y) = (f64::from(x) - AROUND_STRIP, f64::from(y) - AROUND_STRIP);
                let (width, height) = (
                    f64::from(width) + 2.0 * AROUND_STRIP,
                    f64::from(height) + 2.0 * AROUND_STRIP,
                );
                (x..x + width).contains(&point.0) && (y..y + height).contains(&point.1)
            });
        self.pointer_in_quick_bands(
            point.1 >= controls_top - ABOVE_CONTROLS && !chrome.over_low_strip(point),
            point.1 < TOP_BAND,
            in_strip,
        );
    }

    /// The pointer left the layer: out of every band.
    pub(in crate::window) fn quick_pointer_left(&self) {
        self.pointer_in_quick_bands(false, false, false);
    }

    /// Notes whether the pointer is in the controls' band, the top band
    /// and the filmstrip's, starting the waits as it comes and goes.
    fn pointer_in_quick_bands(&self, bottom: bool, top: bool, strip: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let left_controls = preview.chrome.in_bottom.replace(bottom) && !bottom;
        if left_controls || (preview.chrome.strip_holds_controls() && !strip) {
            self.wait_to_hide_quick_controls();
        }
        self.pointer_in_resting_band(|chrome| &chrome.top, top);
        self.pointer_in_resting_band(|chrome| &chrome.strip, strip);
        self.refresh_quick_chrome();
    }

    /// Notes whether the pointer is `inside` the band `pick` names: once
    /// it rests there [`REST`], its bar shows; once it leaves, its bar
    /// shows [`HIDE_AFTER`] more.
    fn pointer_in_resting_band(&self, pick: PickBand, inside: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let band = pick(&preview.chrome);
        if band.inside.replace(inside) == inside {
            return;
        }
        if !inside {
            if let Some(rest) = band.rest_wait.take() {
                rest.remove();
            }
            if !band.rested.replace(false) {
                return;
            }
        }
        self.wait_in_resting_band(pick, inside);
    }

    /// Waits [`REST`] for the pointer to have rested in the band `pick`
    /// names, or, not `inside`, [`HIDE_AFTER`] before its bar fades.
    fn wait_in_resting_band(&self, pick: PickBand, inside: bool) {
        let Some(preview) = self.quick_preview() else {
            return;
        };
        let band = pick(&preview.chrome);
        let (wait, after) = if inside {
            (&band.rest_wait, REST)
        } else {
            (&band.hide_wait, HIDE_AFTER)
        };
        let window = self.downgrade();
        let source = glib::timeout_add_local_once(after, move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if let Some(preview) = window.quick_preview() {
                let band = pick(&preview.chrome);
                if inside {
                    band.rest_wait.replace(None);
                    band.rested.set(true);
                } else {
                    band.hide_wait.replace(None);
                }
            }
            window.refresh_quick_chrome();
        });
        if let Some(before) = wait.replace(Some(source)) {
            before.remove();
        }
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
            && !preview.chrome.top.inside.get()
            && !preview.chrome.strip.inside.get()
            && state.shows == Some(Shows::Player)
            && preview.controls.shown_tools() == Tools::Video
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
            // On the controls' corner while they glide, too.
            let drawn = layer::whole(chrome.controls_glide.drawn()?);
            return Some(gtk::Allocation::new(
                drawn.x() + drawn.width() - PIN + PIN_OUT,
                drawn.y() - PIN_OUT,
                PIN,
                PIN,
            ));
        }
        if child == preview.filmstrip.widget().upcast_ref::<gtk::Widget>() {
            return Some(self.place_quick_filmstrip(stage));
        }
        if child == chrome.strip_pin.upcast_ref::<gtk::Widget>() {
            let (x, _, width, _) = chrome.strip_place.get()?;
            let y = layer::whole(chrome.strip_glide.drawn()?).y();
            return Some(gtk::Allocation::new(
                x + width - PIN + PIN_OUT,
                y - PIN_OUT,
                PIN,
                PIN,
            ));
        }
        if child == preview.progress.upcast_ref::<gtk::Widget>() {
            return Some(preview.progress_place(stage));
        }
        if child == preview.strip.upcast_ref::<gtk::Widget>() {
            // In a narrow card, its own size at the right.
            return preview.layer.fills().then(|| preview.details_place(stage));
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
        let (least, natural) = preview.controls.width_wanted();
        let wanted = match preview.controls.shown_tools() {
            // Only ‹ n of m ›, or a table's fit before it: no wider than that.
            Tools::None | Tools::Table => natural,
            // A recording's position runs as wide as the panel may be (§3.2).
            tools if tools.plays() => super::FLOATING_MOST,
            _ => natural.max(LEAST_WIDTH),
        };
        let mut width = wanted.min(room).max(least);
        let in_use = chrome.in_bottom.get() || keyboard_in(self, bar) || chrome.stepped_lately();
        if chrome.controls_since.get().is_none() && preview.controls.shown_tools() != Tools::None {
            chrome.controls_since.set(Some(Instant::now()));
        }
        let settled = chrome.last_step.get().is_some()
            || chrome
                .controls_since
                .get()
                .is_some_and(|since| since.elapsed() >= SETTLED);
        let place = chrome.controls_place.get().filter(|_| in_use && settled);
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

    /// The filmstrip's pill: centred, as wide as its tiles but at most
    /// [`MOST_WIDTH`](super::filmstrip::MOST_WIDTH) and the window less
    /// its edges, 8 px above where the controls go, or in their place
    /// while they are hidden and it is pinned; under the pointer it stays.
    fn place_quick_filmstrip(&self, stage: &gtk::Overlay) -> gtk::Allocation {
        let preview = self.quick_preview().expect("the card is placing its filmstrip");
        let chrome = &preview.chrome;
        let strip = preview.filmstrip.widget();
        let room = (stage.width() - 2 * EDGE).clamp(1, super::filmstrip::MOST_WIDTH);
        let (least, natural, _, _) = strip.measure(gtk::Orientation::Horizontal, -1);
        let width = natural.min(room).max(least);
        let height = strip.measure(gtk::Orientation::Vertical, width).1;
        let controls_top = chrome
            .controls_place
            .get()
            .map_or(stage.height() - CONTROLS_HEIGHT - EDGE, |(_, top, _, _)| top);
        // Above the controls of another height, once the pointer leaves it.
        let low = chrome.strip_low.get();
        let kept = chrome.strip_rise.get().filter(|_| chrome.strip.inside.get());
        let rise = kept.unwrap_or(stage.height() - controls_top + ABOVE_STRIP);
        chrome.strip_rise.set((!low).then_some(rise));
        let top = stage.height() - height - if low { EDGE } else { rise };
        let x = (stage.width() - width) / 2;
        chrome.strip_place.set(Some((x, top, width, height)));
        // Up and down alone: its width follows its tiles at once.
        let target = (0.0, f64::from(top), 0.0, 0.0);
        let instant = layer::reduces_motion(stage);
        let drawn = layer::whole(chrome.strip_glide.place(stage, target, GLIDE, instant));
        gtk::Allocation::new(x, drawn.y(), width, height)
    }

    /// Keeps room under the floating bars ([`QuickPreview::keep_room_under_bars`]).
    pub(super) fn keep_room_under_quick_bars(&self) {
        if let Some(preview) = self.quick_preview() {
            preview.keep_room_under_bars();
        }
    }
}

impl QuickPreview {
    /// Keeps the room around the contents: a picture a margin in the card
    /// and none in Fill window, a player none, and a text's, code's and
    /// pages' own room inside what scrolls, so they run to the card's
    /// edges and Fill window's, and yet are read to their ends past the
    /// floating controls, the pinned title bar and the pinned filmstrip.
    /// Words also keep clear of the Details strip lying over the preview,
    /// which would hide their lines' ends for good; a picture, a video and
    /// pages go on under it.
    pub(super) fn keep_room_under_bars(&self) {
        let fills = self.layer.fills();
        let Some(shows) = self.state.borrow().shows else {
            return;
        };
        let beside =
            if self.body.has_css_class("has-words") && self.details.is_active() && self.strip_is_over() {
                STRIP_WIDTH + if fills { EDGE } else { 0 }
            } else {
                0
            };
        for page in std::iter::successors(self.body.first_child(), WidgetExt::next_sibling) {
            page.set_margin_end(beside);
        }
        let mut strip = 0;
        let (covered, top, bottom) = if fills {
            let title = if self.chrome.title_pin.is_active() {
                TITLE_HEIGHT + EDGE
            } else {
                0
            };
            if self.chrome.strip_pin.is_active() && self.filmstrip.widget().is_visible() {
                strip = super::filmstrip::HEIGHT + ABOVE_STRIP;
            }
            (
                title,
                (title + EDGE).max(PAGE_MARGIN),
                CONTROLS_HEIGHT + 2 * EDGE + strip,
            )
        } else {
            (0, PAGE_MARGIN, PAGE_MARGIN)
        };
        let page_room = PageRoom {
            top,
            bottom,
            side: PAGE_MARGIN,
            gap: PAGE_GAP,
            covered,
        };
        self.pane.set_page_room(page_room);
        let code = crate::window::widget_tree::descendants::<gtk::TextView>(&self.room)
            .into_iter()
            .find(|view| view.has_css_class("quick-preview-code"));
        if let Some(code) = code {
            lay_out_text(&code, page_room);
        }
        // Around the rest: a list's and a specimen's room is their own,
        // inside what scrolls, so they too run under the bars. A list's
        // end is kept clear of them by its style (quick-preview.css).
        crate::window::widget_tree::toggle_class(&self.body, "under-strip", strip > 0);
        let scrolled = crate::window::widget_tree::descendants::<gtk::Widget>(&self.room)
            .into_iter()
            .find(|widget| widget.has_css_class("quick-preview-scrolled"));
        if let Some(scrolled) = scrolled {
            scrolled.set_margin_start(MARGIN);
            scrolled.set_margin_end(MARGIN);
            scrolled.set_margin_top(if fills { top } else { MARGIN });
            if shows == Shows::Font {
                scrolled.set_margin_bottom(if fills { bottom } else { MARGIN });
            }
        }
        // An archive's line above its list stays under the title bar.
        let list = crate::window::widget_tree::descendants::<ArchiveList>(&self.room).pop();
        if let Some(list) = list {
            list.set_margin_top(if fills { top } else { 0 });
        }
        let around = if shows == Shows::Picture && !fills {
            MARGIN
        } else {
            0
        };
        for set_margin in [
            gtk::Widget::set_margin_start,
            gtk::Widget::set_margin_end,
            gtk::Widget::set_margin_top,
            gtk::Widget::set_margin_bottom,
        ] {
            set_margin(self.room.upcast_ref(), around);
        }
    }

    /// Where the Details strip lies in Fill window: at the end of the lines,
    /// as in the card, under the title bar, down to the controls and the
    /// filmstrip over them.
    fn details_place(&self, stage: &gtk::Overlay) -> gtk::Allocation {
        let width = self.strip.measure(gtk::Orientation::Horizontal, -1).1;
        let chrome = &self.chrome;
        let controls_top = chrome
            .controls_place
            .get()
            .map_or(stage.height() - CONTROLS_HEIGHT - EDGE, |(_, top, _, _)| top);
        let strip = chrome
            .strip_place
            .get()
            .filter(|_| self.filmstrip.widget().is_visible());
        // As long while the filmstrip is at the hidden controls' place.
        let bottom = match strip {
            Some((_, _, _, height)) if chrome.strip_low.get() => controls_top - ABOVE_STRIP - height,
            Some((_, top, _, _)) => top,
            None => controls_top,
        };
        let top = TITLE_HEIGHT + 2 * EDGE;
        let height = (bottom - EDGE - top).max(LEAST_DETAILS);
        let left = if stage.direction() == gtk::TextDirection::Rtl {
            EDGE
        } else {
            stage.width() - EDGE - width
        };
        gtk::Allocation::new(left, top, width, height)
    }

    /// Where the progress line lies: along the bottom, as long as the
    /// share of the video played, from the side the position's slider
    /// starts at.
    fn progress_place(&self, stage: &gtk::Overlay) -> gtk::Allocation {
        let share = self.state.borrow().player.as_ref().map_or(0.0, |player| {
            #[expect(clippy::cast_precision_loss, reason = "microseconds of a recording")]
            let share = player.timestamp() as f64 / player.duration().max(1) as f64;
            share.clamp(0.0, 1.0)
        });
        #[expect(clippy::cast_possible_truncation, reason = "a width on the screen")]
        let width = (f64::from(stage.width()) * share).round() as i32;
        let left = if stage.direction() == gtk::TextDirection::Rtl {
            stage.width() - width
        } else {
            0
        };
        gtk::Allocation::new(left, stage.height() - PROGRESS_HEIGHT, width, PROGRESS_HEIGHT)
    }

    /// The progress line, for tests.
    #[cfg(test)]
    pub(super) fn progress_line(&self) -> gtk::Box {
        self.progress.clone()
    }

    /// The pins, for tests: the controls' and the title bar's.
    #[cfg(test)]
    pub(super) fn pins(&self) -> (gtk::ToggleButton, gtk::ToggleButton) {
        (self.chrome.controls_pin.clone(), self.chrome.title_pin.clone())
    }

    /// The filmstrip's pin and where its pill is, for tests.
    #[cfg(test)]
    pub(super) fn strip_pin(&self) -> (gtk::ToggleButton, Option<(i32, i32, i32, i32)>) {
        (self.chrome.strip_pin.clone(), self.chrome.strip_place.get())
    }

    /// Whether the filmstrip's pill is gliding, for tests.
    #[cfg(test)]
    pub(super) fn strip_glide(&self) -> bool {
        self.chrome.strip_glide.is_moving()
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
