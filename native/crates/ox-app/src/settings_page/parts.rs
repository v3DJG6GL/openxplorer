// SPDX-License-Identifier: AGPL-3.0-only
//! The small pieces the category pages are built from: notes, paragraphs
//! and the compact controls of a row.
//!
//! Ports the buttons, checkboxes and help paragraphs of
//! `renderSettingsPage` in `v2.0.0:desktop/ui/app.js` in the look of the settings
//! mockup: a checkbox becomes a switch and a paragraph a short note; a
//! section's summary is a [`super::status_card::StatusCard`].
//! `resources/skin/settings.css` styles the classes named here.

use gtk::prelude::*;
use ox_core::settings::{windows_mode, Preferences, WindowsMode};

use super::wrap_layout::{flow_children_of, Flow};
use crate::icons::{self, Icon};
use crate::window::{children, ButtonStyle};

/// The glyph before a note.
const NOTE_GLYPH: i32 = 16;
/// The chevron of a row that opens a page.
const CHEVRON_GLYPH: i32 = 12;
/// The glyph inside a button, before its label.
const BUTTON_GLYPH: i32 = 16;

/// A short muted paragraph after a group, with `glyph` before it, for
/// what a row's one line cannot say.
pub(crate) fn note(glyph: Icon, text: &str) -> gtk::Box {
    let note = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    note.add_css_class("settings-note");
    let image = icons::image(glyph, NOTE_GLYPH);
    image.set_valign(gtk::Align::Start);
    note.append(&image);
    note.append(&wrapped_label(text, "note-text"));
    note
}

/// The note at the top of a page of the user's own changes, such as
/// their keyboard shortcuts, saying that the changes are turned off.
pub(crate) struct OffNotice {
    /// The note, hidden while the changes are on.
    pub(crate) note: gtk::Box,
    /// Its text.
    text: gtk::Label,
}

impl OffNotice {
    /// The note, hidden until [`Self::show`] says otherwise.
    pub(crate) fn new() -> Self {
        let note = note(Icon::Info, "");
        let text = children(&note)
            .find_map(|child| child.downcast::<gtk::Label>().ok())
            .expect("a note has its text");
        note.set_visible(false);
        Self { note, text }
    }

    /// Shows the note while the changes are off, `on` false: saying
    /// `in_windows_mode` while Pure Windows mode turned them off, else
    /// `off`. Both are message ids.
    pub(crate) fn show(
        &self,
        on: bool,
        preferences: &Preferences,
        off: &'static str,
        in_windows_mode: &'static str,
    ) {
        self.note.set_visible(!on);
        let text = if windows_mode(preferences) == WindowsMode::Off {
            off
        } else {
            in_windows_mode
        };
        self.text.set_text(ox_core::i18n::gettext_static(text));
    }
}

/// The search field, named `search_label`, and the Reset all button above
/// a page's list of commands, in their toolbar.
pub(crate) fn search_toolbar(search_label: &str) -> (gtk::Box, gtk::SearchEntry, gtk::Button) {
    let toolbar = gtk::Box::builder()
        .spacing(8)
        .margin_bottom(12)
        .css_classes(["shortcuts-toolbar"])
        .build();
    let search = gtk::SearchEntry::builder()
        .placeholder_text(search_label)
        .hexpand(true)
        .build();
    search.update_property(&[gtk::accessible::Property::Label(search_label)]);
    let reset_all = button_with_glyph(&ox_core::i18n::gettext("Reset all"), Icon::ArrowClockwise);
    toolbar.append(&search);
    toolbar.append(&reset_all);
    (toolbar, search, reset_all)
}

/// Lets the parts of `toolbar` go onto further lines in a narrow page, its
/// search field at least 200 pixels wide.
pub(crate) fn flow_toolbar(toolbar: &gtk::Box) {
    flow_toolbar_from(toolbar, 200);
}

/// [`flow_toolbar`] with the search field at least `search` pixels wide
/// before its neighbours go onto the next line.
pub(crate) fn flow_toolbar_from(toolbar: &gtk::Box, search: i32) {
    flow_children_of(
        toolbar,
        Flow {
            gap: 10,
            basis: Some(search),
            ..Flow::default()
        },
    );
}

/// A label that starts at the left and wraps, with `css_class`.
pub(crate) fn wrapped_label(text: &str, css_class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .hexpand(true)
        .css_classes([css_class])
        .build()
}

/// A folder's path on as many lines as it needs. A long name breaks
/// inside, rather than widening the page.
pub(crate) fn path_label(path: &str) -> gtk::Label {
    let label = wrapped_label(path, "setting-description");
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

/// A standalone button labelled `label`, in `style`.
pub(crate) fn button(label: &str, style: ButtonStyle) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .css_classes(["setting-button", style.css_class()])
        .build()
}

/// A bordered button with `glyph` before `label`, such as "Reset".
pub(crate) fn button_with_glyph(label: &str, glyph: Icon) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&icons::image(glyph, BUTTON_GLYPH));
    content.append(&gtk::Label::new(Some(label)));
    let button = gtk::Button::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .css_classes(["setting-button", ButtonStyle::Bordered.css_class()])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

/// A bordered button that opens a page of its own: `label` and a chevron,
/// such as "Manage…".
pub(crate) fn page_button(label: &str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&gtk::Label::new(Some(label)));
    content.append(&icons::image(Icon::ChevronRight16, CHEVRON_GLYPH));
    let button = gtk::Button::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .css_classes(["setting-button", ButtonStyle::Bordered.css_class()])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

/// A flat chevron at the end of a row that opens a page of its own, as the
/// mockup's `.iconbtn`; screen readers and the tooltip call it `name`.
pub(crate) fn chevron_button(name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&icons::image(Icon::ChevronRight16, CHEVRON_GLYPH))
        .tooltip_text(name)
        .valign(gtk::Align::Center)
        .css_classes(["page-chevron"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// An on/off switch, centred on its row. GTK draws on and off shapes in
/// it with icons from the desktop theme, which the app does not use
/// (`native/README.md`, Icons), so they stay hidden; which side the knob is
/// on shows the state, as in Windows 11.
pub(crate) fn switch() -> gtk::Switch {
    let switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
    for shape in children(&switch).filter(ObjectExt::is::<gtk::Image>) {
        shape.set_visible(false);
    }
    switch
}

/// A muted value at the right of a row, such as the app that opens
/// folders; a value too long for the row ends in "…".
pub(crate) fn value_label(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(1.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["setting-value"])
        .build()
}

/// A paragraph in the text colour, such as a step of a guide.
pub(crate) fn paragraph(text: &str) -> gtk::Label {
    wrapped_label(text, "settings-paragraph")
}

/// A bordered menu button with `glyph` before `label`, such as "Open
/// windows…"; its own chevron stays out, as the menu opens under it.
pub(crate) fn menu_button_with_glyph(label: &str, glyph: Icon) -> gtk::MenuButton {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(&icons::image(glyph, BUTTON_GLYPH));
    content.append(&gtk::Label::new(Some(label)));
    let button = gtk::MenuButton::builder()
        .child(&content)
        .valign(gtk::Align::Center)
        .css_classes(["setting-button", ButtonStyle::Bordered.css_class()])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    crate::accessible_names::describe_menu_button(&button, Some(label));
    button
}
