// SPDX-License-Identifier: AGPL-3.0-only
//! The bar's controls of a recording (#43), in place of GTK's
//! `gtk::MediaControls`: Play or Pause, back and forward 10 seconds, the
//! position with the time played and the time left (or the length), the
//! volume in a small popup, a video's 1:1 ⇄ Fit and "…" with Copy
//! timestamp. They drive the recording's `gtk::MediaStream` alone; the
//! card lays them out ([`super::PreviewControls`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use ox_core::i18n::{format_message, gettext};

use crate::icons::{self, Icon};

use super::{
    icon_button, more_button, rule, set_tip, small_menu, small_menu_row, small_popup, text_button, Band,
    AFTER_DIVIDER, TRANSPORT_GLYPH,
};

/// How far ← and → on the position move, in seconds (§7).
const SEEK_KEY_STEP: f64 = 5.0;

/// How far back and forward 10 seconds go, in microseconds.
pub(in crate::window) const SKIP: i64 = 10_000_000;

/// How much ↑ and ↓ on the volume change it.
const VOLUME_STEP: f64 = 0.05;

/// The volume slider's width (§3.2).
const VOLUME_WIDTH: i32 = 190;

/// A recording's time as a clock: `m:ss`, or `h:mm:ss` from an hour.
pub(in crate::window) fn clock_text(micros: i64) -> String {
    let seconds = micros.max(0) / 1_000_000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// The time left of a recording `length` long at `now`, in the whole
/// seconds [`clock_text`] shows, so the time played and the time left
/// always make the length.
fn time_left(now: i64, length: i64) -> i64 {
    (length / 1_000_000 - now.max(0) / 1_000_000).max(0) * 1_000_000
}

/// A recording's "…" and its rows: the times, ±10 s, the filmstrip's
/// toggle and Copy timestamp.
fn more_menu() -> (gtk::MenuButton, MoreRows) {
    let more = more_button();
    let (list, popover) = small_menu();
    more.set_popover(Some(&popover));
    let times = small_menu_row("");
    // The times are read, not chosen.
    times.set_activatable(false);
    let more_rows = MoreRows {
        times,
        back: small_menu_row(&gettext("Back 10 seconds")),
        forward: small_menu_row(&gettext("Forward 10 seconds")),
        filmstrip: small_menu_row(&gettext("Show filmstrip")),
        copy: small_menu_row(&gettext("Copy timestamp")),
        list,
    };
    for (row, name) in [
        (&more_rows.times, TIMES_ROW),
        (&more_rows.back, BACK_ROW),
        (&more_rows.forward, FORWARD_ROW),
        (&more_rows.filmstrip, FILMSTRIP_ROW),
        (&more_rows.copy, ""),
    ] {
        row.set_widget_name(name);
        more_rows.list.append(row);
    }
    (more, more_rows)
}

/// The names of "…"'s rows that show only in a narrower bar.
const TIMES_ROW: &str = "times";
const BACK_ROW: &str = "back";
const FORWARD_ROW: &str = "forward";
const FILMSTRIP_ROW: &str = "filmstrip";

/// Whether "…"'s row `name` shows in a bar of `band`: the times only
/// below 480 px, unless the bar has them `inline`, ±10 s below 720 px,
/// the filmstrip's toggle below 480 px while `filmstrip` offers it (§3.2's
/// drop order), the rest always.
fn in_more(name: &str, band: Band, inline: bool, filmstrip: bool) -> bool {
    match name {
        TIMES_ROW => band == Band::Small && !inline,
        BACK_ROW | FORWARD_ROW => band != Band::Large,
        FILMSTRIP_ROW => band == Band::Small && filmstrip,
        _ => true,
    }
}

/// Told when 1:1 ⇄ Fit is chosen, with whether 1:1 is.
type VideoFitChosen = Rc<dyn Fn(bool)>;

/// The controls of a recording, and the stream they drive.
pub(super) struct MediaControls {
    /// Play / Pause, back and forward 10 seconds.
    pub(super) transport: gtk::Box,
    pub(super) play: gtk::Button,
    pub(super) back: gtk::Button,
    pub(super) forward: gtk::Button,
    /// The time played, the position and the time left: one row under
    /// the card, the position over the two times in Fill window.
    pub(super) seek: gtk::Grid,
    pub(super) seek_rule: gtk::Separator,
    pub(super) elapsed: gtk::Label,
    pub(super) position: gtk::Scale,
    pub(super) remaining: gtk::Button,
    /// The times as one, "0:42 / 2:18", beside Play in the panes' bar on
    /// two rows (§3.2), while `times_inline` says so.
    pub(super) times: gtk::Label,
    times_inline: Rc<Cell<bool>>,
    /// Volume, a video's 1:1 ⇄ Fit and "…".
    pub(super) tail: gtk::Box,
    pub(super) tail_rule: gtk::Separator,
    pub(super) volume: gtk::MenuButton,
    volume_slider: gtk::Scale,
    volume_value: gtk::Label,
    mute: gtk::Button,
    pub(super) video_fit: gtk::Button,
    pub(super) more: gtk::MenuButton,
    /// "…"'s rows: the times folded into one (a narrow bar), ±10 s moved
    /// in (a bar below 720 px) and Copy timestamp (§3.2).
    more_rows: MoreRows,
    /// How wide the bar is: what shows in it, and what moves into "…".
    band: Rc<Cell<Band>>,
    /// The recording shown, and the handlers of its changes.
    stream: RefCell<Option<gtk::MediaStream>>,
    handlers: RefCell<Vec<glib::SignalHandlerId>>,
    /// The position or the volume is being set from the stream, not by
    /// the user.
    syncing: Cell<bool>,
    /// The time left shows, rather than the length.
    shows_remaining: Cell<bool>,
    /// A video shows at its own size (1:1), not fitted.
    actual_size: Cell<bool>,
    /// Told when 1:1 ⇄ Fit is chosen, with whether 1:1 is.
    video_fit_chosen: RefCell<Option<VideoFitChosen>>,
    /// "…" offers the filmstrip's toggle, and is told when it is chosen.
    offers_filmstrip: Rc<Cell<bool>>,
    filmstrip_chosen: RefCell<Option<Rc<dyn Fn()>>>,
}

/// The rows of a recording's "…".
#[derive(Debug)]
struct MoreRows {
    list: gtk::ListBox,
    times: gtk::ListBoxRow,
    back: gtk::ListBoxRow,
    forward: gtk::ListBoxRow,
    filmstrip: gtk::ListBoxRow,
    copy: gtk::ListBoxRow,
}

impl std::fmt::Debug for MediaControls {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MediaControls")
            .field("stream", &self.stream)
            .field("actual_size", &self.actual_size)
            .finish_non_exhaustive()
    }
}

impl MediaControls {
    /// The controls, hidden until a recording shows.
    pub(super) fn new() -> Rc<Self> {
        let play = icon_button(Icon::Play20, TRANSPORT_GLYPH, &gettext("Play (K)"));
        let back = icon_button(Icon::SkipBack10, TRANSPORT_GLYPH, &gettext("Back 10 seconds (J)"));
        let forward = icon_button(
            Icon::SkipForward10,
            TRANSPORT_GLYPH,
            &gettext("Forward 10 seconds (L)"),
        );
        let transport = super::group(&[back.upcast_ref(), play.upcast_ref(), forward.upcast_ref()]);
        transport.add_css_class("preview-transport");

        let elapsed = gtk::Label::builder()
            .label("0:00")
            .valign(gtk::Align::Center)
            .css_classes(["preview-time"])
            .build();
        let position = gtk::Scale::builder()
            .orientation(gtk::Orientation::Horizontal)
            .adjustment(&gtk::Adjustment::new(0.0, 0.0, 1.0, SEEK_KEY_STEP, 10.0, 0.0))
            .draw_value(false)
            .hexpand(true)
            .width_request(120)
            .css_classes(["preview-seek"])
            .build();
        position.update_property(&[gtk::accessible::Property::Label(&gettext("Playback position"))]);
        let remaining = gtk::Button::builder()
            .label("0:00")
            .valign(gtk::Align::Center)
            .tooltip_text(gettext("Show total length"))
            .css_classes(["flat", "preview-time", "preview-tool"])
            .build();
        let times = gtk::Label::builder()
            .valign(gtk::Align::Center)
            .visible(false)
            .css_classes(["preview-time"])
            .build();
        let seek_rule = rule();
        let seek = gtk::Grid::builder()
            .column_spacing(8)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .css_classes(["preview-seek-group"])
            .build();
        seek.attach(&seek_rule, 0, 0, 1, 1);
        seek.attach(&elapsed, 1, 0, 1, 1);
        seek.attach(&position, 2, 0, 1, 1);
        seek.attach(&remaining, 3, 0, 1, 1);

        let (volume, volume_slider, volume_value, mute) = volume_button();
        let video_fit = text_button("1:1", &gettext("Actual size (Ctrl+1)"));
        let (more, more_rows) = more_menu();
        let tail_rule = rule();
        let tail = super::group(&[
            tail_rule.upcast_ref(),
            volume.upcast_ref(),
            video_fit.upcast_ref(),
            more.upcast_ref(),
        ]);

        let controls = Rc::new(Self {
            transport,
            play,
            back,
            forward,
            seek,
            seek_rule,
            elapsed,
            position,
            remaining,
            times,
            times_inline: Rc::default(),
            tail,
            tail_rule,
            volume,
            volume_slider,
            volume_value,
            mute,
            video_fit,
            more,
            more_rows,
            band: Rc::default(),
            stream: RefCell::default(),
            handlers: RefCell::default(),
            syncing: Cell::new(false),
            shows_remaining: Cell::new(true),
            actual_size: Cell::new(false),
            video_fit_chosen: RefCell::default(),
            offers_filmstrip: Rc::default(),
            filmstrip_chosen: RefCell::default(),
        });
        controls.filter_more();
        controls.connect();
        controls
    }

    /// Shows only the rows of "…" the bar's width and the filmstrip leave
    /// to it ([`in_more`]).
    fn filter_more(&self) {
        let (band, inline, filmstrip) = (
            Rc::clone(&self.band),
            Rc::clone(&self.times_inline),
            Rc::clone(&self.offers_filmstrip),
        );
        self.more_rows.list.set_filter_func(move |row| {
            in_more(
                row.widget_name().as_str(),
                band.get(),
                inline.get(),
                filmstrip.get(),
            )
        });
    }

    /// Has each control drive the stream shown.
    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.play.connect_clicked(move |_| {
            if let Some(controls) = weak.upgrade() {
                controls.play_or_pause();
            }
        });
        let weak = Rc::downgrade(self);
        self.back.connect_clicked(move |_| {
            if let Some(controls) = weak.upgrade() {
                controls.skip(-SKIP);
            }
        });
        let weak = Rc::downgrade(self);
        self.forward.connect_clicked(move |_| {
            if let Some(controls) = weak.upgrade() {
                controls.skip(SKIP);
            }
        });
        let weak = Rc::downgrade(self);
        self.position.connect_value_changed(move |scale| {
            let Some(controls) = weak.upgrade() else {
                return;
            };
            if controls.syncing.get() {
                return;
            }
            if let Some(stream) = controls.shown_stream().filter(MediaStreamExt::is_seekable) {
                #[expect(clippy::cast_possible_truncation, reason = "a time in microseconds")]
                stream.seek((scale.value() * 1_000_000.0).round() as i64);
            }
        });
        let weak = Rc::downgrade(self);
        self.remaining.connect_clicked(move |_| {
            if let Some(controls) = weak.upgrade() {
                controls.shows_remaining.set(!controls.shows_remaining.get());
                controls.show_time();
            }
        });
        let weak = Rc::downgrade(self);
        self.volume_slider.connect_value_changed(move |slider| {
            let Some(controls) = weak.upgrade() else {
                return;
            };
            if controls.syncing.get() {
                return;
            }
            if let Some(stream) = controls.shown_stream() {
                stream.set_volume(slider.value());
                if stream.is_muted() && slider.value() > 0.0 {
                    stream.set_muted(false);
                }
            }
        });
        let weak = Rc::downgrade(self);
        self.mute.connect_clicked(move |_| {
            if let Some(controls) = weak.upgrade() {
                controls.toggle_mute();
            }
        });
        let weak = Rc::downgrade(self);
        self.video_fit.connect_clicked(move |_| {
            if let Some(controls) = weak.upgrade() {
                controls.choose_actual_size(!controls.actual_size.get());
            }
        });
        note_clicks(&self.position);
        note_clicks(&self.volume_slider);
        self.connect_more();
    }

    /// "…": ±10 s when the bar has no room for them, and Copy timestamp,
    /// which copies the time played as `m:ss`.
    fn connect_more(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.more_rows.list.connect_row_activated(move |list, row| {
            if let Some(popover) = list
                .ancestor(gtk::Popover::static_type())
                .and_downcast::<gtk::Popover>()
            {
                popover.popdown();
            }
            let Some(controls) = weak.upgrade() else {
                return;
            };
            let rows = &controls.more_rows;
            if row == &rows.back {
                controls.skip(-SKIP);
            } else if row == &rows.forward {
                controls.skip(SKIP);
            } else if row == &rows.copy {
                controls.copy_timestamp();
            } else if row == &rows.filmstrip {
                let chosen = controls.filmstrip_chosen.borrow().clone();
                if let Some(chosen) = chosen {
                    chosen();
                }
            }
        });
    }

    /// Offers the filmstrip's toggle in "…" while the bar is narrow
    /// (`offered`), named `label`: "Show filmstrip" or "Hide filmstrip".
    pub(super) fn offer_filmstrip(&self, offered: bool, label: &str) {
        if let Some(text) = self.more_rows.filmstrip.child().and_downcast::<gtk::Label>() {
            if text.text() != label {
                text.set_text(label);
            }
        }
        if self.offers_filmstrip.replace(offered) != offered {
            self.more_rows.list.invalidate_filter();
            self.more_rows.list.invalidate_headers();
        }
    }

    /// Calls `chosen` when "…"'s filmstrip row is chosen.
    pub(super) fn connect_filmstrip(&self, chosen: impl Fn() + 'static) {
        self.filmstrip_chosen.replace(Some(Rc::new(chosen)));
    }

    /// Shows what a bar of `band` has room for: ±10 s from 720 px, else
    /// in "…"; the times from 480 px, else folded into one row of "…"
    /// (§3.2).
    pub(super) fn show_band(&self, band: Band) {
        let wide = band == Band::Large;
        self.back.set_visible(wide);
        self.forward.set_visible(wide);
        self.elapsed.set_visible(band > Band::Small);
        if self.band.replace(band) != band {
            let rows = &self.more_rows;
            super::super::widget_tree::toggle_class(&rows.copy, AFTER_DIVIDER, !wide);
            rows.list.invalidate_filter();
            rows.list.invalidate_headers();
        }
        self.show_time();
    }

    /// Keeps the times beside Play in a narrow bar, `inline`, rather than
    /// in "…": the panes' bar on two rows from 200 px (§3.2).
    pub(super) fn fold_times_inline(&self, inline: bool) {
        if self.times_inline.replace(inline) != inline {
            self.more_rows.list.invalidate_filter();
            self.more_rows.list.invalidate_headers();
        }
        self.show_time();
    }

    /// The stream shown, if any.
    pub(super) fn shown_stream(&self) -> Option<gtk::MediaStream> {
        self.stream.borrow().clone()
    }

    /// Shows `stream`'s state and drives it from now on, or lets go of the
    /// one before for `None`.
    pub(super) fn show_stream(self: &Rc<Self>, stream: Option<&gtk::MediaStream>) {
        let before = self.stream.replace(stream.cloned());
        if let Some(before) = before {
            for handler in self.handlers.take() {
                before.disconnect(handler);
            }
        }
        // Each recording opens fitted (owner, 2026-12-20).
        self.actual_size.set(false);
        self.show_video_fit();
        let Some(stream) = stream else {
            return;
        };
        let mut handlers = Vec::new();
        for property in [
            "playing",
            "timestamp",
            "duration",
            "seekable",
            "prepared",
            "ended",
        ] {
            let weak = Rc::downgrade(self);
            handlers.push(stream.connect_notify_local(Some(property), move |_, _| {
                if let Some(controls) = weak.upgrade() {
                    controls.show_state();
                }
            }));
        }
        for property in ["volume", "muted"] {
            let weak = Rc::downgrade(self);
            handlers.push(stream.connect_notify_local(Some(property), move |_, _| {
                if let Some(controls) = weak.upgrade() {
                    controls.show_volume();
                }
            }));
        }
        self.handlers.replace(handlers);
        self.show_state();
        self.show_volume();
    }

    /// Shows whether it plays, where and how long.
    fn show_state(&self) {
        let Some(stream) = self.shown_stream() else {
            return;
        };
        let playing = stream.is_playing();
        let (icon, tip) = if playing {
            (Icon::Pause20, gettext("Pause (K)"))
        } else {
            (Icon::Play20, gettext("Play (K)"))
        };
        if self.play.tooltip_text().as_deref() != Some(tip.as_str()) {
            self.play.set_child(Some(&icons::image(icon, TRANSPORT_GLYPH)));
            self.play.set_tooltip_text(Some(&tip));
            let name = if playing {
                gettext("Pause")
            } else {
                gettext("Play")
            };
            self.play
                .update_property(&[gtk::accessible::Property::Label(&name)]);
        }
        let duration = stream.duration();
        let seekable = stream.is_seekable() && duration > 0;
        self.position.set_sensitive(seekable);
        self.back.set_sensitive(seekable);
        self.forward.set_sensitive(seekable);
        #[expect(clippy::cast_precision_loss, reason = "a time in seconds")]
        let (now, length) = (
            stream.timestamp() as f64 / 1_000_000.0,
            duration as f64 / 1_000_000.0,
        );
        let adjustment = self.position.adjustment();
        self.syncing.set(true);
        if (adjustment.upper() - length.max(1.0)).abs() > f64::EPSILON {
            adjustment.set_upper(length.max(1.0));
            // Page Up and Page Down go 10 seconds or a tenth of it, which
            // is further (§7).
            adjustment.set_page_increment((length / 10.0).max(10.0));
        }
        if (adjustment.value() - now).abs() > f64::EPSILON {
            adjustment.set_value(now);
        }
        self.syncing.set(false);
        self.show_time();
    }

    /// The time played, and the time left or the length.
    fn show_time(&self) {
        let Some(stream) = self.shown_stream() else {
            return;
        };
        let (now, length) = (stream.timestamp(), stream.duration());
        let elapsed = clock_text(now);
        if self.elapsed.text() != elapsed {
            self.elapsed.set_text(&elapsed);
        }
        // An unknown length shows neither the length nor the time left,
        // and a narrow bar folds the times into "…".
        self.remaining
            .set_visible(length > 0 && self.band.get() > Band::Small);
        let (right, tip) = if self.shows_remaining.get() {
            (
                format!("−{}", clock_text(time_left(now, length))),
                gettext("Show total length"),
            )
        } else {
            (clock_text(length), gettext("Show time remaining"))
        };
        if self.remaining.label().as_deref() != Some(right.as_str()) {
            self.remaining.set_label(&right);
        }
        set_tip(&self.remaining, &tip);
        let folded = if length > 0 {
            format!("{elapsed} / {}", clock_text(length))
        } else {
            elapsed.clone()
        };
        self.times
            .set_visible(self.times_inline.get() && self.band.get() == Band::Small);
        if self.times.text() != folded {
            self.times.set_text(&folded);
        }
        if let Some(label) = self.more_rows.times.child().and_downcast::<gtk::Label>() {
            if label.text() != folded {
                label.set_text(&folded);
                self.more_rows
                    .times
                    .update_property(&[gtk::accessible::Property::Label(&folded)]);
            }
        }
        // Read as "0:42 of 2:18" (§7).
        let value = format_message(
            "{time} of {length}",
            &[("time", &elapsed), ("length", &clock_text(length))],
        );
        self.position
            .update_property(&[gtk::accessible::Property::ValueText(&value)]);
    }

    /// The volume and whether it is muted.
    fn show_volume(&self) {
        let Some(stream) = self.shown_stream() else {
            return;
        };
        let muted = stream.is_muted();
        let volume = stream.volume();
        self.syncing.set(true);
        if (self.volume_slider.value() - volume).abs() > f64::EPSILON {
            self.volume_slider.set_value(volume);
        }
        self.syncing.set(false);
        #[expect(clippy::cast_possible_truncation, reason = "a percentage")]
        let percent = (volume * 100.0).round() as i64;
        self.volume_value.set_text(&percent.to_string());
        self.volume_slider
            .update_property(&[gtk::accessible::Property::ValueText(&format!("{percent}%"))]);
        let icon = if muted || volume <= 0.0 {
            Icon::SpeakerMute
        } else {
            Icon::Speaker
        };
        self.volume.set_child(Some(&icons::image(icon, super::GLYPH)));
        let name = if muted {
            gettext("Volume, muted")
        } else {
            format_message("Volume, {percent}", &[("percent", &format!("{percent}%"))])
        };
        self.volume
            .update_property(&[gtk::accessible::Property::Label(&name)]);
        let (mute_icon, mute_tip) = if muted {
            (Icon::SpeakerMute, gettext("Unmute (M)"))
        } else {
            (Icon::Speaker, gettext("Mute (M)"))
        };
        self.mute.set_child(Some(&icons::image(mute_icon, super::GLYPH)));
        self.mute.set_tooltip_text(Some(&mute_tip));
        self.mute.update_property(&[gtk::accessible::Property::Label(
            &(if muted { gettext("Unmute") } else { gettext("Mute") }),
        )]);
    }

    /// Plays the recording, or pauses it (K).
    pub(super) fn play_or_pause(&self) {
        if let Some(stream) = self.shown_stream().filter(|stream| stream.error().is_none()) {
            stream.set_playing(!stream.is_playing());
        }
    }

    /// Mutes the recording, or lets it be heard again (M).
    pub(super) fn toggle_mute(&self) {
        if let Some(stream) = self.shown_stream() {
            stream.set_muted(!stream.is_muted());
        }
    }

    /// Seeks `by` microseconds, within the recording (J, L, Shift+← and
    /// Shift+→, ±10 s).
    pub(super) fn skip(&self, by: i64) {
        let Some(stream) = self.shown_stream().filter(MediaStreamExt::is_seekable) else {
            return;
        };
        let end = stream.duration();
        let mut to = (stream.timestamp() + by).max(0);
        if end > 0 {
            to = to.min(end);
        }
        stream.seek(to);
    }

    /// Copies the time played, as `m:ss`.
    fn copy_timestamp(&self) {
        if let Some(stream) = self.shown_stream() {
            self.more.clipboard().set_text(&clock_text(stream.timestamp()));
        }
    }

    /// Shows the video at its own size (Ctrl+1) or fitted (Ctrl+0), and
    /// tells the card.
    pub(super) fn choose_actual_size(&self, actual: bool) {
        self.actual_size.set(actual);
        self.show_video_fit();
        let chosen = self.video_fit_chosen.borrow().clone();
        if let Some(chosen) = chosen {
            chosen(actual);
        }
    }

    /// Whether the video shows at its own size.
    pub(super) fn shows_actual_size(&self) -> bool {
        self.actual_size.get()
    }

    /// The 1:1 ⇄ Fit button says what it does next.
    fn show_video_fit(&self) {
        let (label, tip) = if self.actual_size.get() {
            (gettext("Fit"), gettext("Fit to window (Ctrl+0)"))
        } else {
            ("1:1".to_owned(), gettext("Actual size (Ctrl+1)"))
        };
        self.video_fit.set_label(&label);
        set_tip(&self.video_fit, &tip);
    }

    /// Calls `chosen` when 1:1 ⇄ Fit is chosen, with whether 1:1 is.
    pub(super) fn connect_video_fit(&self, chosen: impl Fn(bool) + 'static) {
        self.video_fit_chosen.replace(Some(Rc::new(chosen)));
    }

    /// "…"'s rows that show: the folded times, ±10 s, Copy timestamp, as
    /// they read, for tests.
    #[cfg(test)]
    pub(super) fn more_rows(&self) -> Vec<String> {
        let rows = &self.more_rows;
        [
            &rows.times,
            &rows.back,
            &rows.forward,
            &rows.filmstrip,
            &rows.copy,
        ]
        .into_iter()
        .filter(|row| {
            in_more(
                row.widget_name().as_str(),
                self.band.get(),
                self.times_inline.get(),
                self.offers_filmstrip.get(),
            )
        })
        .filter_map(|row| row.child().and_downcast::<gtk::Label>())
        .map(|label| label.text().to_string())
        .collect()
    }

    /// The volume popup's slider.
    pub(super) fn volume_slider(&self) -> gtk::Scale {
        self.volume_slider.clone()
    }
}

/// Marks `slider` with [`CLICKED`](super::CLICKED) from a click on it until
/// the keyboard goes to another control, not another window.
fn note_clicks(slider: &gtk::Scale) {
    let click = gtk::GestureClick::builder()
        .button(0)
        // Before its own, which takes the keyboard.
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    click.connect_pressed(|click, _, _, _| {
        if let Some(slider) = click.widget() {
            slider.add_css_class(super::CLICKED);
        }
    });
    let keyboard = gtk::EventControllerFocus::new();
    keyboard.connect_leave(|keyboard| {
        let active = |slider: &gtk::Widget| {
            let window = slider.root().and_downcast::<gtk::Window>();
            window.is_some_and(|window| window.is_active())
        };
        if let Some(slider) = keyboard.widget().filter(active) {
            slider.remove_css_class(super::CLICKED);
        }
    });
    slider.add_controller(click);
    slider.add_controller(keyboard);
}

/// Volume: a button showing the speaker, whose small popup holds Mute,
/// a 190 px slider and the value (§3.2); its slider, value and Mute.
fn volume_button() -> (gtk::MenuButton, gtk::Scale, gtk::Label, gtk::Button) {
    let mute = icon_button(Icon::Speaker, super::GLYPH, &gettext("Mute (M)"));
    let slider = gtk::Scale::builder()
        .orientation(gtk::Orientation::Horizontal)
        .adjustment(&gtk::Adjustment::new(1.0, 0.0, 1.0, VOLUME_STEP, 0.1, 0.0))
        .draw_value(false)
        .width_request(VOLUME_WIDTH)
        .valign(gtk::Align::Center)
        .build();
    slider.update_property(&[gtk::accessible::Property::Label(&gettext("Volume"))]);
    let value = gtk::Label::builder()
        .width_request(24)
        .xalign(1.0)
        .css_classes(["preview-time"])
        .build();
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(4)
        .css_classes(["preview-volume"])
        .build();
    row.append(&mute);
    row.append(&slider);
    row.append(&value);
    let popover = small_popup(&row, gtk::PositionType::Top);
    let button = gtk::MenuButton::builder()
        .child(&icons::image(Icon::Speaker, super::GLYPH))
        .tooltip_text(gettext("Volume"))
        .valign(gtk::Align::Center)
        .popover(&popover)
        .css_classes(["flat", "preview-tool"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(&gettext("Volume"))]);
    (button, slider, value, mute)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording's time reads as a clock, from an hour with the hours.
    #[test]
    fn a_time_reads_as_a_clock() {
        assert_eq!(clock_text(0), "0:00");
        assert_eq!(clock_text(83_000_000), "1:23");
        assert_eq!(clock_text(3_723_000_000), "1:02:03");
        assert_eq!(clock_text(-5), "0:00");
    }

    /// The time played and the time left make the length, whatever part
    /// of a second has played.
    #[test]
    fn the_time_played_and_left_make_the_length() {
        let length = 138_000_000;
        for now in [0, 3_400_000, 41_999_999, 42_000_000, 137_500_000] {
            let shown = |micros: i64| micros / 1_000_000;
            assert_eq!(shown(now) + shown(time_left(now, length)), 138, "at {now}");
        }
        assert_eq!(time_left(140_000_000, length), 0, "never below 0");
    }
}
