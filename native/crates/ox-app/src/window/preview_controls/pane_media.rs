// SPDX-License-Identifier: AGPL-3.0-only
//! The panes' compact media bar (#43): the Preview and Details panes play
//! a recording with Quick preview's own controls ([`MediaControls`]) in
//! one row, ▶ · the time played · the position · the time left · Volume ·
//! "…", back and forward 10 seconds in "…". Narrower than 296 px the
//! position runs on a row of its own above ▶ · "0:42 / 2:18" · Volume ·
//! "…", and below 200 px the times move into "…" (§3.2). It is one Tab
//! stop, with ← → Home and End between its buttons (§7). Settings' "Show
//! controls on previews in the panes" (`previewPaneControls`) gives it;
//! off, as in Pure Windows mode, the panes keep the desktop's player
//! controls.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use ox_core::i18n::gettext;

use super::media::MediaControls;
use super::Band;

/// The narrowest bar that keeps its controls on one row.
const ONE_ROW_LEAST: i32 = 296;

/// The narrowest bar on two rows that keeps the times beside Play.
const TIMES_LEAST: i32 = 200;

/// The compact bar of a recording in a pane.
#[derive(Debug)]
pub(in crate::window) struct PaneMediaBar {
    widget: gtk::Box,
    /// The position, while the bar has two rows.
    seek_row: gtk::Box,
    /// Play, the position on one row or the times on two, and Volume and
    /// "…" at the end.
    row: gtk::Box,
    /// Keeps Volume and "…" at the end while the position is above.
    spacer: gtk::Box,
    media: Rc<MediaControls>,
    /// The bar has one row, and has the times; `None` before it is first
    /// laid out.
    laid_out: Cell<Option<(bool, bool)>>,
}

impl PaneMediaBar {
    /// A bar driving `stream`.
    pub(in crate::window) fn new(stream: &impl IsA<gtk::MediaStream>) -> Rc<Self> {
        let media = MediaControls::new(super::GLYPH);
        // No 1:1 in a pane, and no rules: one compact group.
        media.video_fit.set_visible(false);
        media.seek_rule.set_visible(false);
        media.tail_rule.set_visible(false);
        media.more_rule.set_visible(false);
        for tool in [
            media.play.upcast_ref::<gtk::Widget>(),
            media.volume.upcast_ref(),
            media.more.upcast_ref(),
        ] {
            tool.set_size_request(super::PANE_TARGET, super::PANE_TARGET);
        }
        let spacer = gtk::Box::builder().hexpand(true).visible(false).build();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        for widget in [
            media.transport.upcast_ref::<gtk::Widget>(),
            media.seek.upcast_ref(),
            media.times.upcast_ref(),
            spacer.upcast_ref(),
            media.tail.upcast_ref(),
        ] {
            row.append(widget);
        }
        let seek_row = gtk::Box::builder().visible(false).build();
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["preview-controls", "pane-media"])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        widget.update_property(&[gtk::accessible::Property::Label(&gettext("Playback controls"))]);
        widget.append(&seek_row);
        widget.append(&row);
        super::connect_roving(&widget);
        media.show_stream(Some(stream.upcast_ref()));
        let bar = Rc::new(Self {
            widget,
            seek_row,
            row,
            spacer,
            media,
            laid_out: Cell::new(None),
        });
        bar.fit(ONE_ROW_LEAST);
        bar
    }

    /// The bar.
    pub(in crate::window) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Lays the bar out for its width as allocated, on one row or two.
    pub(in crate::window) fn fit_width(&self) {
        let width = self.widget.width();
        if width > 0 {
            self.fit(width);
        }
    }

    /// Lays the bar out for `width`.
    fn fit(&self, width: i32) {
        let one_row = width >= ONE_ROW_LEAST;
        let laid_out = (one_row, one_row || width >= TIMES_LEAST);
        if self.laid_out.replace(Some(laid_out)) == Some(laid_out) {
            return;
        }
        let media = &self.media;
        let seek: &gtk::Widget = media.seek.upcast_ref();
        if let Some(parent) = seek.parent().and_downcast::<gtk::Box>() {
            parent.remove(seek);
        }
        if one_row {
            self.row.insert_child_after(seek, Some(&media.transport));
        } else {
            self.seek_row.append(seek);
        }
        self.seek_row.set_visible(!one_row);
        self.spacer.set_visible(!one_row);
        // ±10 s always in "…"; on two rows the times as one beside Play,
        // or in "…" too below 200 px.
        media.show_band(if one_row { Band::Medium } else { Band::Small });
        media.fold_times_inline(!one_row && laid_out.1);
        super::settle_roving(&self.widget, false);
    }

    /// The bar's rows, Play, times and "…"'s rows, for tests.
    #[cfg(test)]
    pub(in crate::window) fn shown(&self) -> PaneMediaShown {
        let media = &self.media;
        let (one_row, _) = self.laid_out.get().unwrap_or((true, true));
        PaneMediaShown {
            widget: self.widget.clone(),
            one_row,
            play: media.play.clone(),
            times: media.elapsed.is_visible() && media.remaining.is_visible(),
            inline_times: media.times.is_visible().then(|| media.times.text().to_string()),
            more_rows: media.more_rows(),
            stops: super::tool_stops(&self.widget),
        }
    }
}

/// What the panes' compact bar shows, for tests.
#[cfg(test)]
#[derive(Debug)]
pub(in crate::window) struct PaneMediaShown {
    pub(in crate::window) widget: gtk::Box,
    pub(in crate::window) one_row: bool,
    pub(in crate::window) play: gtk::Button,
    /// The time played and the time left show in the bar.
    pub(in crate::window) times: bool,
    /// The times as one beside Play, "0:42 / 2:18", while they show.
    pub(in crate::window) inline_times: Option<String>,
    /// The buttons ← and → go through, and the Tab stop among them.
    pub(in crate::window) stops: (Vec<gtk::Button>, Vec<gtk::Button>),
    pub(in crate::window) more_rows: Vec<String>,
}
