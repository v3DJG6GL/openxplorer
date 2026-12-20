// SPDX-License-Identifier: AGPL-3.0-only
//! The controls under a preview (#40): one bar that Quick preview shows
//! under the file now, and that the Preview and Details panes can share
//! later (#43). The kind of file shown ([`Tools`]) and a small state feed
//! it; it knows nothing of where it is shown.
//!
//! * A picture: − / percentage / + / Fit / 1:1.
//! * A document's pages: Fit width and "Page n of m".
//! * Text and code: A− / size / A+ and Wrap lines.
//! * A recording: play or pause, the position, the time and the volume
//!   (`gtk::MediaControls`).
//! * ‹ "n of m" › at the right end, to step through the files.
//!
//! The zoom controls only call the [`Zoom`]s they follow (VIEW-078,
//! [`super::preview_zoom`]), and show while one of them zooms what the
//! bar's kind of file shows: hidden with zooming off in Settings, as in
//! Pure Windows mode.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use ox_core::i18n::gettext;

use super::preview_zoom::{Zoom, ZoomKind};
use crate::icons::{self, Icon};

/// The previous and next buttons' glyphs.
const GLYPH: i32 = 16;

/// The least size of each button, a pointer's target.
const TARGET: i32 = 32;

/// Which controls the bar shows, by the kind of file shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tools {
    /// None of the file's own: a folder, a table, an archive, a font, a
    /// video (GTK's player has its own).
    None,
    Picture,
    Document,
    Text,
    Media,
}

impl Tools {
    /// What a zoom zooms for these controls.
    fn zoom_kind(self) -> Option<ZoomKind> {
        match self {
            Tools::Picture => Some(ZoomKind::Picture),
            Tools::Document => Some(ZoomKind::Pages),
            Tools::Text => Some(ZoomKind::Text),
            Tools::None | Tools::Media => None,
        }
    }
}

/// The zoom controls and what they follow.
#[derive(Debug)]
struct ZoomControls {
    /// − / level / + / Fit / 1:1, a picture's.
    picture: gtk::Box,
    picture_level: gtk::Label,
    actual: gtk::Button,
    /// Fit width, a document's.
    fit_width: gtk::Button,
    /// A− / level / A+, a text's.
    text_size: gtk::Box,
    text_level: gtk::Label,
    /// The kind of file shown.
    tools: Cell<Tools>,
    /// The zooms that may zoom what is shown.
    zooms: RefCell<Vec<Zoom>>,
    /// The picture's width as its file has it, for 1:1.
    natural_width: Cell<Option<f64>>,
}

impl ZoomControls {
    /// The zoom that zooms what the bar's kind of file shows, if any.
    fn active(&self) -> Option<Zoom> {
        let kind = self.tools.get().zoom_kind()?;
        self.zooms
            .borrow()
            .iter()
            .find(|zoom| zoom.applies() && zoom.kind() == Some(kind))
            .cloned()
    }

    /// Shows the controls of the zoom that applies, its level and whether
    /// 1:1 can be had.
    fn refresh(&self) {
        let active = self.active();
        let kind = active.as_ref().and_then(Zoom::kind);
        self.picture.set_visible(kind == Some(ZoomKind::Picture));
        self.fit_width.set_visible(kind == Some(ZoomKind::Pages));
        self.text_size.set_visible(kind == Some(ZoomKind::Text));
        let Some(zoom) = active else {
            return;
        };
        let actual = self
            .natural_width
            .get()
            .and_then(|width| zoom.actual_size_level(width));
        // 1:1 needs the picture's own width; until it is laid out the
        // level of it is not known, and the button asks again then.
        self.actual.set_sensitive(self.natural_width.get().is_some());
        // A picture's level is said of its own size, as viewers say it,
        // once that is known; else of the fitted size. A text's, of its
        // own size.
        let level = match (kind, actual) {
            (Some(ZoomKind::Picture), Some(actual)) if actual > 0.0 => zoom.level() / actual,
            _ => zoom.level(),
        };
        let text = percent(level);
        for label in [&self.picture_level, &self.text_level] {
            if label.text() != text {
                label.set_text(&text);
            }
        }
    }
}

/// `level` as a percentage: "125%".
fn percent(level: f64) -> String {
    #[expect(clippy::cast_possible_truncation, reason = "a zoom's percentage")]
    let percent = (level * 100.0).round() as i64;
    format!("{percent}%")
}

/// The bar's widgets.
#[derive(Debug)]
pub(super) struct PreviewControls {
    bar: gtk::Box,
    zoom: Rc<ZoomControls>,
    document: gtk::Box,
    page: gtk::Label,
    text: gtk::Box,
    wrap: gtk::ToggleButton,
    media: gtk::MediaControls,
    previous: gtk::Button,
    position: gtk::Label,
    next: gtk::Button,
}

/// GTK's controls of a recording, hidden until one shows, its volume
/// flyout drawn as the app's small menus are.
fn media_controls() -> gtk::MediaControls {
    let media = gtk::MediaControls::builder()
        .hexpand(true)
        .visible(false)
        .css_classes(["preview-media"])
        .build();
    for popover in super::widget_tree::descendants::<gtk::Popover>(&media) {
        for class in SMALL_MENU_CLASSES {
            popover.add_css_class(class);
        }
    }
    media
}

/// The "Wrap lines" toggle of text and code.
fn wrap_toggle() -> gtk::ToggleButton {
    gtk::ToggleButton::builder()
        .label(gettext("Wrap lines"))
        .tooltip_text(gettext("Wrap lines"))
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "preview-tool"])
        .build()
}

/// Appends `widgets` to `row`, in order.
fn append_all(row: &gtk::Box, widgets: &[&gtk::Widget]) {
    for widget in widgets {
        row.append(*widget);
    }
}

/// Has `button` call `act` on the zoom that applies, if any.
fn press(controls: &Rc<ZoomControls>, button: &gtk::Button, act: fn(&Zoom, &ZoomControls) -> bool) {
    let controls = Rc::downgrade(controls);
    button.connect_clicked(move |_| {
        if let Some(controls) = controls.upgrade() {
            if let Some(zoom) = controls.active() {
                act(&zoom, &controls);
            }
        }
    });
}

/// A flat button labelled `label`, with the tooltip and accessible name
/// `name`.
fn text_button(label: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .tooltip_text(name)
        .width_request(TARGET)
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "preview-tool"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// A flat button showing `icon`, with the tooltip and accessible name
/// `name`.
fn icon_button(icon: Icon, name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&icons::image(icon, GLYPH))
        .tooltip_text(name)
        .width_request(TARGET)
        .height_request(TARGET)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "preview-tool"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// The classes of a small popup of the enlarged preview: the volume
/// flyout and "Open with". They draw it as the app's menus are drawn
/// (resources/skin/menus.css): a 3 px frame and compact rows of 28 px at
/// 100 % text with 12 px at the sides, and, as a compact submenu is, no
/// least width, only as wide as its longest row (`theme/fonts.rs`).
pub(super) const SMALL_MENU_CLASSES: [&str; 3] = ["ox-menu", "compact", "submenu"];

/// The bar's accessible name while it shows `tools`.
fn toolbar_name(tools: Tools) -> String {
    match tools {
        Tools::Media => gettext("Playback controls"),
        Tools::Picture => gettext("Picture controls"),
        Tools::Document => gettext("Page controls"),
        Tools::Text => gettext("Text controls"),
        Tools::None => gettext("Preview controls"),
    }
}

/// A hidden row of controls.
fn group() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(4)
        .valign(gtk::Align::Center)
        .visible(false)
        .build()
}

/// A label for a level or a count.
fn level_label() -> gtk::Label {
    gtk::Label::builder()
        .width_chars(5)
        .css_classes(["preview-level"])
        .build()
}

impl PreviewControls {
    /// The bar, with no controls of a file shown yet.
    pub(super) fn new() -> Self {
        let bar = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .css_classes(["preview-controls"])
            // A toolbar, named for what it controls ([`Self::show_tools`]).
            .accessible_role(gtk::AccessibleRole::Toolbar)
            .build();
        bar.update_property(&[gtk::accessible::Property::Label(&toolbar_name(Tools::None))]);

        let picture = group();
        let zoom_out = text_button("−", &gettext("Zoom out (Ctrl+Minus)"));
        let picture_level = level_label();
        let zoom_in = text_button("+", &gettext("Zoom in (Ctrl+Plus)"));
        let fit = text_button(&gettext("Fit"), &gettext("Fit to window (Ctrl+0)"));
        let actual = text_button("1:1", &gettext("Actual size"));
        append_all(
            &picture,
            &[
                zoom_out.upcast_ref(),
                picture_level.upcast_ref(),
                zoom_in.upcast_ref(),
                fit.upcast_ref(),
                actual.upcast_ref(),
            ],
        );

        let document = group();
        let fit_width = text_button(&gettext("Fit width"), &gettext("Fit width (Ctrl+0)"));
        fit_width.set_visible(false);
        let page = gtk::Label::builder().css_classes(["preview-level"]).build();
        document.append(&fit_width);
        document.append(&page);

        let text = group();
        let text_size = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(4)
            .visible(false)
            .build();
        let smaller = text_button("A−", &gettext("Smaller text (Ctrl+Minus)"));
        let text_level = level_label();
        let larger = text_button("A+", &gettext("Larger text (Ctrl+Plus)"));
        append_all(
            &text_size,
            &[smaller.upcast_ref(), text_level.upcast_ref(), larger.upcast_ref()],
        );
        let wrap = wrap_toggle();
        text.append(&text_size);
        text.append(&wrap);

        let media = media_controls();

        let spacer = gtk::Box::builder().hexpand(true).build();
        let previous = icon_button(Icon::ChevronLeft16, &gettext("Previous file (Left arrow)"));
        let position = gtk::Label::builder().css_classes(["preview-position"]).build();
        let next = icon_button(Icon::ChevronRight16, &gettext("Next file (Right arrow)"));

        for widget in [
            picture.upcast_ref::<gtk::Widget>(),
            document.upcast_ref(),
            text.upcast_ref(),
            media.upcast_ref(),
            spacer.upcast_ref(),
            previous.upcast_ref(),
            position.upcast_ref(),
            next.upcast_ref(),
        ] {
            bar.append(widget);
        }
        // A click leaves the keyboard where it was, so Space and Enter go
        // on doing the card's own job rather than press the button again;
        // Tab still reaches each one.
        for button in super::widget_tree::descendants::<gtk::Button>(&bar) {
            button.set_focus_on_click(false);
        }

        let zoom = Rc::new(ZoomControls {
            picture,
            picture_level,
            actual: actual.clone(),
            fit_width: fit_width.clone(),
            text_size,
            text_level,
            tools: Cell::new(Tools::None),
            zooms: RefCell::default(),
            natural_width: Cell::new(None),
        });
        press(&zoom, &zoom_in, |zoom, _| zoom.zoom_in());
        press(&zoom, &larger, |zoom, _| zoom.zoom_in());
        press(&zoom, &zoom_out, |zoom, _| zoom.zoom_out());
        press(&zoom, &smaller, |zoom, _| zoom.zoom_out());
        press(&zoom, &fit, |zoom, _| zoom.fit());
        press(&zoom, &fit_width, |zoom, _| zoom.fit());
        press(&zoom, &actual, |zoom, controls| {
            controls
                .natural_width
                .get()
                .is_some_and(|width| zoom.actual_size(width))
        });

        Self {
            bar,
            zoom,
            document,
            page,
            text,
            wrap,
            media,
            previous,
            position,
            next,
        }
    }

    /// The bar, to put under the preview.
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.bar
    }

    /// Makes the zoom controls follow `zoom` too: they zoom it while it
    /// zooms what the bar's kind of file shows.
    pub(super) fn follow_zoom(&self, zoom: &Zoom) {
        self.zoom.zooms.borrow_mut().push(zoom.clone());
        let controls = Rc::downgrade(&self.zoom);
        zoom.connect_changed(move |_| {
            if let Some(controls) = controls.upgrade() {
                controls.refresh();
            }
        });
    }

    /// Shows the controls of `tools`; a recording's are those of `stream`.
    pub(super) fn show_tools(&self, tools: Tools, stream: Option<&gtk::MediaStream>) {
        self.zoom.tools.set(tools);
        self.bar
            .update_property(&[gtk::accessible::Property::Label(&toolbar_name(tools))]);
        if tools != Tools::Picture {
            self.zoom.natural_width.set(None);
        }
        self.document.set_visible(tools == Tools::Document);
        self.text.set_visible(tools == Tools::Text);
        let stream = stream.filter(|_| tools == Tools::Media);
        self.media.set_visible(stream.is_some());
        self.media.set_media_stream(stream);
        if tools != Tools::Document {
            self.page.set_text("");
        }
        self.zoom.refresh();
    }

    /// Takes the width of the picture shown as its file has it, for 1:1.
    pub(super) fn set_natural_width(&self, width: Option<i32>) {
        self.zoom.natural_width.set(width.map(f64::from));
        self.zoom.refresh();
    }

    /// Shows the zoom's level again: once a picture is laid out, its own
    /// size's level is known.
    pub(super) fn refresh_zoom(&self) {
        self.zoom.refresh();
    }

    /// Says "Page n of m", for a document's page `n` of `m` drawn.
    pub(super) fn set_page(&self, page: Option<(usize, usize)>) {
        let text = page.map_or_else(String::new, |(n, m)| {
            ox_core::i18n::format_message("Page {n} of {m}", &[("n", &n.to_string()), ("m", &m.to_string())])
        });
        if self.page.text() != text {
            self.page.set_text(&text);
        }
    }

    /// The "Wrap lines" toggle.
    pub(super) fn wrap(&self) -> &gtk::ToggleButton {
        &self.wrap
    }

    /// Says "n of m" between ‹ and ›, for item `n` of `m`, or hides them
    /// for `None` and for a single item, as there is nothing to go to;
    /// each is enabled only where there is an item to go to.
    pub(super) fn set_position(&self, place: Option<(usize, usize)>) {
        let shown = place.is_some_and(|(_, count)| count > 1);
        self.previous.set_visible(shown);
        self.next.set_visible(shown);
        self.position.set_visible(shown);
        if !shown {
            self.position.set_text("");
        }
        if let Some((n, m)) = place.filter(|_| shown) {
            self.position.set_text(&ox_core::i18n::format_message(
                "{n} of {m}",
                &[("n", &n.to_string()), ("m", &m.to_string())],
            ));
            self.previous.set_sensitive(n > 1);
            self.next.set_sensitive(n < m);
        }
    }

    /// Calls `step` with -1 for ‹ and 1 for ›.
    pub(super) fn connect_step(&self, step: impl Fn(i32) + 'static) {
        let step = Rc::new(step);
        let back = Rc::clone(&step);
        self.previous.connect_clicked(move |_| back(-1));
        self.next.connect_clicked(move |_| step(1));
    }

    /// Which controls the bar shows, for tests.
    #[cfg(test)]
    pub(super) fn shown_tools(&self) -> Tools {
        self.zoom.tools.get()
    }

    /// The picture's zoom buttons, −, +, Fit and 1:1, while they show, and
    /// its level, for tests.
    #[cfg(test)]
    pub(super) fn picture_zoom(&self) -> Option<(Vec<gtk::Button>, String)> {
        let picture = &self.zoom.picture;
        if !picture.is_visible() {
            return None;
        }
        let buttons = std::iter::successors(picture.first_child(), WidgetExt::next_sibling)
            .filter_map(|child| child.downcast::<gtk::Button>().ok())
            .collect();
        Some((buttons, self.zoom.picture_level.text().to_string()))
    }

    /// Whether any zoom control shows, for tests.
    #[cfg(test)]
    pub(super) fn shows_zoom(&self) -> bool {
        self.zoom.picture.is_visible() || self.zoom.text_size.is_visible() || self.zoom.fit_width.is_visible()
    }

    /// "n of m", for tests.
    #[cfg(test)]
    pub(super) fn position_text(&self) -> String {
        self.position.text().to_string()
    }

    /// ‹ and ›.
    pub(super) fn step_buttons(&self) -> (gtk::Button, gtk::Button) {
        (self.previous.clone(), self.next.clone())
    }

    /// "Page n of m", for tests.
    #[cfg(test)]
    pub(super) fn page_text(&self) -> String {
        self.page.text().to_string()
    }
}
