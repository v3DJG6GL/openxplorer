// SPDX-License-Identifier: AGPL-3.0-only
//! The panes' view pill (#43): a small bar at the bottom right of the
//! Preview and Details panes' preview of a picture, a document's pages or
//! a text, with Settings' "Show controls on previews in the panes"
//! (`previewPaneControls`; off in Pure Windows mode, as Windows' panes
//! have no such bar). Each part shows only while its own setting is on:
//!
//! * a document's ˄ n/m ˅, without ˄ and ˅ for one page;
//! * − · level · +, with "Zoom previews with Ctrl+scroll or pinch"
//!   (`previewZoom`); a document's leaves out the level. While something is
//!   zoomed, Fit stands first in the pill, whose right end stays where it
//!   is, so − and + never move under the pointer;
//! * the Expand button ([`super::enlarge`]), with "Show an enlarge button
//!   on previews in the panes" (`previewPaneEnlarge`).
//!
//! Below [`NARROW`] px only the level and Expand stay. While the pill
//! shows the level, the zoom's badge does not. With no part of its own to
//! show, the Expand button keeps its place at the preview's top right, or
//! over an archive's list at the bottom right.
//! The pill is a toolbar named for its kind, one Tab stop with ← → Home
//! and End between its buttons (§7). It shows while the pointer is over
//! the pill's own place and [`NEAR`] px around it, not over the rest of the
//! preview, or the keyboard is in it (owner, 2026-12-21), and fades 1 s
//! after the pointer leaves (§6): in over 200 ms, out over 300 ms, at once
//! with motion reduced (`details-pane.css`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::i18n::{format_message, gettext};

use super::DetailsPane;
use crate::icons::Icon;
use crate::window::preview_controls::{
    connect_roving, enable_zoom_out, group, icon_button, rule, set_tip, settle_roving, text_button,
    toolbar_name, FitAction, PagesInView, Tools, GLYPH, PANE_TARGET,
};
use crate::window::preview_zoom::{percent_text, Zoom, ZoomKind};
use crate::window::widget_tree::{show_bar, toggle_class};

/// How long the pill stays once the pointer has left it (§6).
const HIDE_AFTER: Duration = Duration::from_secs(1);

/// How far around its own place the pointer shows the pill, in pixels.
const NEAR: f32 = 12.0;

/// The narrowest preview whose pill has more than the level and Expand.
const NARROW: i32 = 200;

/// The narrowest preview whose pill has a document's page buttons too.
const PAGES_LEAST: i32 = 240;

/// The CSS class of the pill, which the pane leaves out of its size.
pub(super) const CORNER_CLASS: &str = "preview-corner";

/// The width kept for the level, in letters, so − stays where it is as the
/// level changes: "100 %".
const LEVEL_LETTERS: i32 = 5;

/// The pill over one of the pane's previews, with the Expand button in it.
#[derive(Debug, Clone)]
pub(super) struct PanePill {
    /// The pill, laid over the preview.
    corner: gtk::Box,
    pages: gtk::Box,
    up: gtk::Button,
    page: gtk::Label,
    down: gtk::Button,
    pages_rule: gtk::Separator,
    fit: gtk::Button,
    fit_rule: gtk::Separator,
    zoom: gtk::Box,
    zoom_out: gtk::Button,
    level: gtk::Label,
    zoom_in: gtk::Button,
    expand_rule: gtk::Separator,
    expand: gtk::Button,
    /// What it last showed controls for. Another starts the Tab stop at
    /// the first.
    shown_for: Rc<Cell<Option<ShownFor>>>,
    fade: Rc<PillFade>,
}

/// What a pill shows controls for: its kind, and whether it has more
/// than Expand.
type ShownFor = (Option<ZoomKind>, bool);

/// What a pill shows.
#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts the pill is drawn from"
)]
struct PillView {
    /// Its parts: the pane's controls are on and its preview shows.
    controls: bool,
    /// The Expand button.
    expand: bool,
    /// The preview is a list, whose top says where one is in it: Expand
    /// alone is at the bottom too.
    lists: bool,
    /// What the zoom zooms, and whether zooming is on.
    kind: Option<ZoomKind>,
    zooms: bool,
    level: f64,
    /// A step out is left, so − is enabled.
    can_zoom_out: bool,
    /// How much of a picture's own size it shows fitted, once known.
    fitted_share: Option<f64>,
    /// Fitted, a picture fills the preview's height, not its width.
    fills_height: bool,
    /// All of a document's pages are wide.
    pages_wide: bool,
    /// A document's page in view and its pages.
    page: Option<(usize, usize)>,
    /// The preview's width, 0 before its first layout.
    width: i32,
}

impl PanePill {
    /// A pill holding `expand`, its parts hidden until shown.
    pub(super) fn new(expand: &gtk::Button) -> Self {
        // The bar's buttons, a pill's size, leaving the keyboard where it
        // was when clicked.
        let in_pill = |button: gtk::Button| {
            button.set_size_request(-1, PANE_TARGET);
            if button.child().is_some_and(|child| child.is::<gtk::Image>()) {
                button.set_size_request(PANE_TARGET, PANE_TARGET);
            }
            button.set_focus_on_click(false);
            button.add_css_class("pill-tool");
            button
        };
        let button = |icon: Icon, tip: &str| in_pill(icon_button(icon, GLYPH, tip));
        let up = button(Icon::ChevronUp16, &gettext("Previous page (Page Up)"));
        let down = button(Icon::ChevronDown16, &gettext("Next page (Page Down)"));
        let page = gtk::Label::builder().css_classes(["pill-text"]).build();
        let pages = group(&[up.upcast_ref(), page.upcast_ref(), down.upcast_ref()]);
        let zoom_out = button(Icon::Subtract, &gettext("Zoom out (Ctrl+Minus)"));
        let level = gtk::Label::builder()
            .css_classes(["pill-text"])
            .width_chars(LEVEL_LETTERS)
            .build();
        let zoom_in = button(Icon::Add, &gettext("Zoom in (Ctrl+Plus)"));
        let fit = in_pill(text_button("1:1", ""));
        fit.set_size_request(PANE_TARGET, PANE_TARGET);
        let zoom = group(&[zoom_out.upcast_ref(), level.upcast_ref(), zoom_in.upcast_ref()]);
        let (fit_rule, pages_rule, expand_rule) = (rule(), rule(), rule());
        expand.set_focus_on_click(false);
        let corner = gtk::Box::builder()
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_top(8)
            .margin_bottom(8)
            .margin_end(8)
            .visible(false)
            .css_classes([CORNER_CLASS])
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        for widget in [
            fit.upcast_ref::<gtk::Widget>(),
            fit_rule.upcast_ref(),
            pages.upcast_ref(),
            pages_rule.upcast_ref(),
            zoom.upcast_ref(),
            expand_rule.upcast_ref(),
            expand.upcast_ref(),
        ] {
            corner.append(widget);
        }
        connect_roving(&corner);
        show_bar(&corner, false);
        let fade = PillFade::of(&corner);
        Self {
            corner,
            pages,
            up,
            page,
            down,
            pages_rule,
            fit,
            fit_rule,
            zoom,
            zoom_out,
            level,
            zoom_in,
            expand_rule,
            expand: expand.clone(),
            shown_for: Rc::default(),
            fade,
        }
    }

    /// The pill, to lay over a preview.
    pub(super) fn corner(&self) -> &gtk::Box {
        &self.corner
    }

    /// The Expand button in it.
    pub(super) fn expand(&self) -> &gtk::Button {
        &self.expand
    }

    /// Shows the pill while `pointer`, where it is in `pane`, is over the
    /// pill's place or [`NEAR`] it, which a faded pill keeps, or the
    /// keyboard is in it; else it fades [`HIDE_AFTER`] after the pointer or
    /// the keyboard left (§6).
    fn follow_pointer(&self, pane: &DetailsPane, pointer: Option<(f64, f64)>) {
        let near = pointer.is_some_and(|(x, y)| {
            #[expect(clippy::cast_possible_truncation, reason = "points in a pane are small")]
            let point = gtk::graphene::Point::new(x as f32, y as f32);
            self.corner.is_mapped()
                && self
                    .corner
                    .compute_bounds(pane)
                    .is_some_and(|place| place.inset_r(-NEAR, -NEAR).contains_point(&point))
        });
        if self.fade.near.replace(near) == near {
            return;
        }
        if near {
            self.fade.show();
        } else {
            self.fade.wait_to_hide();
        }
    }

    /// Shows what `view` says; whether it shows the zoom's level.
    fn show(&self, view: PillView) -> bool {
        self.expand.set_visible(view.expand);
        let fits = |least: i32| view.width == 0 || view.width >= least;
        let narrow = !fits(NARROW);
        let pages =
            view.controls && fits(PAGES_LEAST) && view.kind == Some(ZoomKind::Pages) && view.page.is_some();
        let zoom = view.controls && view.zooms && view.kind.is_some();
        let level_shown = zoom && (narrow || view.kind != Some(ZoomKind::Pages));
        let buttons = zoom && !narrow;
        self.pages.set_visible(pages);
        if let Some((n, m)) = view.page.filter(|_| pages) {
            let in_view = PagesInView::new((n, m), false);
            let (n, m) = (n.to_string(), m.to_string());
            self.page
                .set_text(&format_message("{n}/{m}", &[("n", &n), ("m", &m)]));
            self.page
                .update_property(&[gtk::accessible::Property::Label(&in_view.spoken())]);
            in_view.show_buttons(&self.up, &self.down);
        }
        self.pages_rule.set_visible(pages && zoom);
        self.zoom.set_visible(zoom);
        for widget in [
            self.zoom_out.upcast_ref::<gtk::Widget>(),
            self.zoom_in.upcast_ref(),
        ] {
            widget.set_visible(buttons);
        }
        // Fit does nothing while nothing is zoomed (owner).
        let fit = buttons && !fitted(view.level);
        // Fit goes with the keyboard in it: the next button has it then.
        let had_keyboard = self.fit.has_focus();
        self.fit.set_visible(fit);
        self.fit_rule.set_visible(fit && pages);
        self.level.set_visible(level_shown);
        if let Some(kind) = view.kind.filter(|_| zoom) {
            self.level
                .set_text(&level_text(kind, view.level, view.fitted_share));
            self.name_for(kind, &view);
            enable_zoom_out(&self.zoom_out, &self.zoom_in, view.can_zoom_out);
        }
        let parts = pages || zoom;
        self.expand_rule.set_visible(parts && view.expand);
        // A pill at the bottom; Expand alone keeps the top right, but over
        // a list.
        let at_bottom = parts || view.lists;
        toggle_class(&self.corner, "preview-pill", at_bottom);
        self.corner.set_valign(if at_bottom {
            gtk::Align::End
        } else {
            gtk::Align::Start
        });
        self.corner.set_visible(parts || view.expand);
        self.corner
            .update_property(&[gtk::accessible::Property::Label(&pill_name(
                view.kind.filter(|_| parts),
            ))]);
        let shown_for = Some((view.kind, parts));
        settle_roving(&self.corner, self.shown_for.replace(shown_for) != shown_for);
        if had_keyboard && !fit {
            self.zoom_out.grab_focus();
        }
        level_shown
    }

    /// Names the zoom buttons for what they zoom: a text's are its size's.
    fn name_for(&self, kind: ZoomKind, view: &PillView) {
        let (out, into) = if kind == ZoomKind::Text {
            (
                gettext("Smaller text (Ctrl+Minus)"),
                gettext("Larger text (Ctrl+Plus)"),
            )
        } else {
            (gettext("Zoom out (Ctrl+Minus)"), gettext("Zoom in (Ctrl+Plus)"))
        };
        set_tip(&self.zoom_out, &out);
        set_tip(&self.zoom_in, &into);
        let action = match kind {
            ZoomKind::Text => FitAction::TextSize,
            ZoomKind::Pages => FitAction::Width {
                wide: view.pages_wide,
            },
            ZoomKind::Picture => FitAction::Whole {
                fills_height: view.fills_height,
            },
        };
        action.show_on(&self.fit, GLYPH);
    }
}

/// What shows or fades a pill: the pointer over its place and the keyboard
/// in it.
#[derive(Debug)]
struct PillFade {
    corner: glib::WeakRef<gtk::Box>,
    /// The pointer is over the pill's place ([`PanePill::follow_pointer`]).
    near: Cell<bool>,
    keyboard: glib::WeakRef<gtk::EventControllerFocus>,
    /// The wait before it fades.
    wait: RefCell<Option<glib::SourceId>>,
}

impl PillFade {
    /// The fading of `corner`, which the keyboard in it shows.
    fn of(corner: &gtk::Box) -> Rc<Self> {
        let keyboard = gtk::EventControllerFocus::new();
        corner.add_controller(keyboard.clone());
        let fade = Rc::new(Self {
            corner: corner.downgrade(),
            near: Cell::default(),
            keyboard: keyboard.downgrade(),
            wait: RefCell::default(),
        });
        let shown = Rc::downgrade(&fade);
        keyboard.connect_enter(move |_| {
            if let Some(fade) = shown.upgrade() {
                fade.show();
            }
        });
        let left = Rc::downgrade(&fade);
        keyboard.connect_leave(move |_| {
            if let Some(fade) = left.upgrade() {
                fade.wait_to_hide();
            }
        });
        fade
    }

    /// Shows the pill.
    fn show(&self) {
        if let Some(wait) = self.wait.take() {
            wait.remove();
        }
        if let Some(corner) = self.corner.upgrade() {
            fade_pill(&corner, true);
        }
    }

    /// Lets the pill fade [`HIDE_AFTER`] from now, unless by then the
    /// pointer is over its place again or the keyboard is in it.
    fn wait_to_hide(self: &Rc<Self>) {
        if let Some(wait) = self.wait.take() {
            wait.remove();
        }
        let fade = Rc::downgrade(self);
        let wait = glib::timeout_add_local_once(HIDE_AFTER, move || {
            let Some(fade) = fade.upgrade() else {
                return;
            };
            fade.wait.replace(None);
            let held = fade.near.get() || fade.keyboard.upgrade().is_some_and(|keys| keys.contains_focus());
            if let Some(corner) = fade.corner.upgrade().filter(|_| !held) {
                fade_pill(&corner, false);
            }
        });
        self.wait.replace(Some(wait));
    }
}

/// Shows the pill `corner` or lets it fade, at once with motion reduced.
fn fade_pill(corner: &gtk::Box, shown: bool) {
    toggle_class(
        corner,
        "still",
        crate::window::quick_preview::reduces_motion(corner),
    );
    show_bar(corner, shown);
}

impl DetailsPane {
    /// Has the pills' buttons page and zoom, and follow the zoom and the
    /// pages. Called once, as the pane is built.
    pub(super) fn connect_pills(&self) {
        let Some((column, page)) = self.imp().pills.borrow().clone() else {
            return;
        };
        for pill in [&column, &page] {
            let pane = self.downgrade();
            let zoom = move |step: fn(&Zoom) -> bool| {
                let pane = pane.clone();
                move |_: &gtk::Button| {
                    if let Some(pane) = pane.upgrade() {
                        step(&pane.imp().zoom);
                    }
                }
            };
            pill.zoom_out.connect_clicked(zoom(Zoom::zoom_out));
            pill.zoom_in.connect_clicked(zoom(Zoom::zoom_in));
            pill.fit.connect_clicked(zoom(Zoom::fit));
            for (button, by) in [(&pill.up, -1), (&pill.down, 1)] {
                let pane = self.downgrade();
                button.connect_clicked(move |_| {
                    if let Some(pane) = pane.upgrade() {
                        pane.step_document_page(by);
                    }
                });
            }
        }
        let motion = gtk::EventControllerMotion::new();
        // Before a page or a player takes the pointer's moves for itself.
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        motion.connect_enter(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_, x, y| pane.show_pills_near(Some((x, y)))
        ));
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_, x, y| pane.show_pills_near(Some((x, y)))
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            move |_| pane.show_pills_near(None)
        ));
        self.add_controller(motion);
        // Over the picture itself, not Windows' bands around it.
        let over = column.corner.clone();
        self.imp().preview_room.connect_get_child_position(glib::clone!(
            #[weak(rename_to = pane)]
            self,
            #[upgrade_or]
            None,
            move |room, child| {
                (child == &over)
                    .then(|| pane.picture_place(room, child))
                    .flatten()
            }
        ));
        let pane = self.downgrade();
        self.imp().zoom.connect_changed(move |_| {
            if let Some(pane) = pane.upgrade() {
                pane.show_pills();
            }
        });
        let pane = self.downgrade();
        self.connect_document_scrolled(move || {
            if let Some(pane) = pane.upgrade() {
                pane.show_pills();
            }
        });
    }

    /// Shows the pills near `pointer`, where it is in the pane, if it is.
    fn show_pills_near(&self, pointer: Option<(f64, f64)>) {
        if let Some((column, page)) = self.imp().pills.borrow().clone() {
            column.follow_pointer(self, pointer);
            page.follow_pointer(self, pointer);
        }
    }

    /// Where in `room` the column's picture lies, for the pill `pill` to
    /// keep inside it; none for anything else, or for a picture smaller
    /// than the pill.
    fn picture_place(&self, room: &gtk::Overlay, pill: &gtk::Widget) -> Option<gtk::Allocation> {
        let area = &self.imp().preview_area;
        if !(area.is_visible() && area.has_css_class("has-picture")) {
            return None;
        }
        let place = area.center_widget()?.compute_bounds(room)?;
        #[expect(clippy::cast_possible_truncation, reason = "a place in a pane")]
        let [x, y, width, height] =
            [place.x(), place.y(), place.width(), place.height()].map(|side| side.round() as i32);
        let wanted = pill.preferred_size().1;
        (width >= wanted.width() && height >= wanted.height())
            .then(|| gtk::Allocation::new(x, y, width, height))
    }

    /// Shows the pane's own controls over its preview, or not (Settings'
    /// "Show controls on previews in the panes"); true when that changed.
    pub(in crate::window) fn set_pane_controls(&self, on: bool) -> bool {
        let changed = self.imp().pane_controls.replace(on) != on;
        if changed {
            self.show_pills();
        }
        changed
    }

    /// Whether the pane has its own controls ([`Self::set_pane_controls`]).
    pub(super) fn has_pane_controls(&self) -> bool {
        self.imp().pane_controls.get()
    }

    /// Follows the pane's new `width`, once its layout is done: the pills
    /// below [`PAGES_LEAST`] and [`NARROW`] px, and the compact media
    /// bar's rows.
    pub(super) fn follow_width_later(&self, width: i32) {
        let imp = self.imp();
        let before = imp.laid_out_width.replace(width);
        let crossed = [NARROW, PAGES_LEAST]
            .into_iter()
            .any(|least| (before < least) != (width < least));
        if !crossed && imp.media_bar.borrow().is_none() {
            return;
        }
        let pane = self.downgrade();
        gtk::glib::idle_add_local_once(move || {
            let Some(pane) = pane.upgrade() else {
                return;
            };
            if crossed {
                pane.show_pills();
            }
            let bar = pane.imp().media_bar.borrow().clone();
            if let Some(bar) = bar {
                bar.fit_width();
            }
        });
    }

    /// Goes a page back (`by` -1) or on (1) in the document shown.
    fn step_document_page(&self, by: isize) {
        if let Some((page, count)) = self.document_page() {
            let last = crate::window::preview_controls::reachable_pages(count);
            let index = (page - 1).saturating_add_signed(by).min(last.saturating_sub(1));
            self.show_document_page(index);
        }
    }

    /// Shows each pill as the preview it lies over, the settings and the
    /// pane's width say, and keeps the zoom's badge away while a pill
    /// shows the level.
    pub(super) fn show_pills(&self) {
        let imp = self.imp();
        let Some((column, page)) = imp.pills.borrow().clone() else {
            return;
        };
        let rows_only = imp.rows_only.get();
        let expand = self.enlarged_item().is_some() && !rows_only;
        let on_page = imp.pages.visible_child_name().as_deref() == Some(super::contents::PREVIEW_PAGE);
        let zoom = &imp.zoom;
        let mut view = PillView {
            controls: false,
            expand: false,
            lists: self.archive_is_shown(),
            kind: zoom.kind(),
            zooms: zoom.is_enabled(),
            level: zoom.level(),
            can_zoom_out: zoom.can_zoom_out(),
            fitted_share: Some(imp.own_width.get())
                .filter(|width| *width > 0 && zoom.kind() == Some(ZoomKind::Picture))
                .and_then(|width| zoom.fitted_share(f64::from(width))),
            fills_height: zoom.fit_fills_height(),
            pages_wide: zoom.pages_are_wide(),
            page: self.document_page(),
            width: imp.laid_out_width.get(),
        };
        let mut quiet = false;
        for (pill, here) in [(&column, !on_page), (&page, on_page)] {
            view.controls = imp.pane_controls.get() && !rows_only && here;
            view.expand = expand && here;
            quiet |= pill.show(view);
        }
        zoom.set_badges_quiet(quiet);
    }

    /// The pill shown, if any, for tests.
    #[cfg(test)]
    pub(in crate::window) fn shown_pill(&self) -> Option<ShownPill> {
        let (column, page) = self.imp().pills.borrow().clone()?;
        let pill = [column, page]
            .into_iter()
            .find(|pill| pill.corner.is_visible() && pill.corner.has_css_class("preview-pill"))?;
        let shown = |widget: &gtk::Widget| {
            widget.is_visible() && widget.parent().is_some_and(|parent| parent.is_visible())
        };
        let buttons = [
            &pill.fit,
            &pill.up,
            &pill.down,
            &pill.zoom_out,
            &pill.zoom_in,
            &pill.expand,
        ]
        .into_iter()
        .filter(|button| shown(button.upcast_ref()))
        .cloned()
        .collect();
        Some(ShownPill {
            stops: crate::window::preview_controls::tool_stops(&pill.corner),
            corner: pill.corner.clone(),
            buttons,
            page: shown(pill.page.upcast_ref()).then(|| pill.page.text().to_string()),
            level: shown(pill.level.upcast_ref()).then(|| pill.level.text().to_string()),
        })
    }
}

/// The pill shown, for tests.
#[cfg(test)]
#[derive(Debug)]
pub(in crate::window) struct ShownPill {
    pub(in crate::window) corner: gtk::Box,
    /// The buttons ← and → go through, and the Tab stop among them.
    pub(in crate::window) stops: (Vec<gtk::Button>, Vec<gtk::Button>),
    /// Its buttons that show, in their order.
    pub(in crate::window) buttons: Vec<gtk::Button>,
    /// "n/m", while it shows.
    pub(in crate::window) page: Option<String>,
    /// The level, while it shows.
    pub(in crate::window) level: Option<String>,
}

/// The pill's accessible name for what it zooms (§7): "Picture
/// controls", "Page controls" or "Text controls", as the card's bar.
fn pill_name(kind: Option<ZoomKind>) -> String {
    toolbar_name(match kind {
        Some(ZoomKind::Picture) => Tools::Picture,
        Some(ZoomKind::Pages) => Tools::Document,
        Some(ZoomKind::Text) => Tools::Text,
        None => Tools::None,
    })
}

/// The level as the pill says it: unzoomed, a picture's Fit and a
/// document's Fit width; a picture zoomed the share of its own pixels it
/// shows, such as "37%" (§3.5), once `fitted_share` is known; else the
/// zoom's badge's percentage of the fitted size (a text's letters of
/// their own).
fn level_text(kind: ZoomKind, level: f64, fitted_share: Option<f64>) -> String {
    match (kind, fitted_share) {
        (ZoomKind::Picture, _) if fitted(level) => gettext("Fit"),
        (ZoomKind::Pages, _) if fitted(level) => gettext("Fit width"),
        (ZoomKind::Picture, Some(share)) => percent_text(level * share),
        _ => percent_text(level),
    }
}

/// Whether `level` is the fitted size, nothing zoomed.
fn fitted(level: f64) -> bool {
    (level - 1.0).abs() < 0.001
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pill is named as the card's bar is for the same kind.
    #[test]
    fn the_pill_is_named_for_what_it_zooms() {
        assert_eq!(pill_name(Some(ZoomKind::Picture)), "Picture controls");
        assert_eq!(pill_name(Some(ZoomKind::Pages)), "Page controls");
        assert_eq!(pill_name(Some(ZoomKind::Text)), "Text controls");
        assert_eq!(pill_name(None), "Preview controls");
    }

    /// An unzoomed picture reads "Fit", its share known or not, and a
    /// zoomed one the share of its own pixels it shows.
    #[test]
    fn an_unzoomed_picture_reads_fit() {
        assert_eq!(level_text(ZoomKind::Picture, 1.0, Some(0.17)), "Fit");
        assert_eq!(level_text(ZoomKind::Picture, 1.0, None), "Fit");
        assert_eq!(level_text(ZoomKind::Picture, 2.0, Some(0.2)), percent_text(0.4));
        assert_eq!(level_text(ZoomKind::Pages, 1.0, None), "Fit width");
        assert_eq!(level_text(ZoomKind::Text, 1.0, None), percent_text(1.0));
    }
}
