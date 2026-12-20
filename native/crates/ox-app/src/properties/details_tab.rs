// SPDX-License-Identifier: AGPL-3.0-only
//! The Details tab of a file, laid out as Windows 11's (PROP-034).
//!
//! A sunken list under a Property and Value header: blue headings with a
//! thin line after them (Description, Origin, Image, ...), and under each
//! the property's name and value ([`super::details_rows`]). The values are
//! read only.
//!
//! The list moves with the arrow keys, Home, End, Page Up and Page Down;
//! each row reads as "Camera model: …" to a screen reader. Ctrl+C copies
//! the value of the row with the cursor, and Enter, F2 or a click in a
//! value lets its text be selected and copied, as clicking a value does in
//! Windows; Escape goes back to the list.
//!
//! The File rows come from the item's properties as soon as they are read.
//! Among them, a file a cloud client keeps names its "Availability status"
//! and "Sharing status" as the Status column does (DEV-017), from what its
//! client last said and its attribute, asking the client when it has said
//! nothing yet, and again once it connects; they follow what the client
//! says while the window shows, and Settings' `classicSyncStatusColumn`.
//! A picture's, video's or audio file's own rows are read the first time
//! the tab is shown, in a reader process ([`crate::media_details`]) that
//! the window stops when it closes; a reader that fails or takes too long
//! leaves the File rows alone.
//!
//! Windows' "Remove Properties and Personal Information" is left out: see
//! PROP-035 in `native/parity/features.toml`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use ox_core::cloud_files::sync::Shown;
use ox_core::cloud_files::Pin;
use ox_core::location::LocationContext;

use super::details_rows::{detail_sections, DetailSection, DetailValue};
use super::metadata::{folder_pin_of, ItemProperties};
use super::window::PropertiesWindow;
use crate::app_context::AppContext;
use crate::cloud_sync::{self, Changes};
use crate::icons::{self, Icon};
use crate::media_details::{read_in_reader, MediaDetails, MediaKind, ReaderProcess};

/// The list's height, as Windows' Details list fills its tab.
const LIST_HEIGHT: i32 = 120;
/// The size of a Rating star.
const STAR_SIZE: i32 = 14;

/// The Details tab of one file.
#[derive(Clone)]
pub(super) struct DetailsPanel {
    inner: Rc<Inner>,
}

struct Inner {
    page: gtk::Box,
    rows: gtk::ListBox,
    locations: LocationContext,
    properties: RefCell<Option<ItemProperties>>,
    media: RefCell<Option<MediaDetails>>,
    kind: Cell<Option<MediaKind>>,
    shown: Cell<bool>,
    reading: Cell<bool>,
    process: ReaderProcess,
    /// Each property row and the text its value copies as.
    values: RefCell<Vec<(gtk::ListBoxRow, String)>>,
    /// Items a client syncs without virtual files name their sync state
    /// (`classicSyncStatusColumn`), as Settings says now.
    classic: Cell<bool>,
    /// The item's sync state shown, if any (DEV-017).
    sync: Cell<Option<Shown>>,
    /// Whether the tab hears what the clients say.
    subscribed: Cell<bool>,
    /// The client asked for the item's status, by socket, and the item's
    /// real path, until it answers or goes.
    asked: RefCell<Option<(PathBuf, PathBuf)>>,
    /// Counts the reads of the item's attribute: only the latest one's
    /// state shows, whichever ends first.
    rereads: Cell<u64>,
}

impl Inner {
    /// The text the value of `row` copies as.
    fn value_text(&self, row: &gtk::ListBoxRow) -> Option<String> {
        self.values
            .borrow()
            .iter()
            .find(|(kept, _)| kept == row)
            .map(|(_, text)| text.clone())
    }
}

impl DetailsPanel {
    /// An empty Details tab, filled by [`Self::show_properties`].
    pub(super) fn new(locations: LocationContext, classic: bool) -> Self {
        let page = super::window::page();
        page.add_css_class("properties-details");
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .activate_on_single_click(false)
            .css_classes(["details-rows"])
            .build();
        rows.update_property(&[gtk::accessible::Property::Label(&ox_core::i18n::pgettext(
            "properties tab",
            "Details",
        ))]);
        let scroller = gtk::ScrolledWindow::builder()
            .child(&rows)
            .min_content_height(LIST_HEIGHT)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&column_titles());
        column.append(&scroller);
        let frame = gtk::Frame::builder()
            .child(&column)
            .css_classes(["properties-list-frame", "details-frame"])
            .build();
        page.append(&frame);
        let panel = Self {
            inner: Rc::new(Inner {
                page,
                rows,
                locations,
                properties: RefCell::default(),
                media: RefCell::default(),
                kind: Cell::new(None),
                shown: Cell::new(false),
                reading: Cell::new(false),
                process: ReaderProcess::default(),
                values: RefCell::default(),
                classic: Cell::new(classic),
                sync: Cell::new(None),
                subscribed: Cell::new(false),
                asked: RefCell::default(),
                rereads: Cell::new(0),
            }),
        };
        panel.connect_keys();
        panel.inner.rows.connect_row_activated(|_, row| edit_value(row));
        panel
    }

    /// The tab's page.
    pub(super) fn page(&self) -> &gtk::Box {
        &self.inner.page
    }

    /// Stops the reader when `window` closes, and names the item's sync
    /// state as Settings' `classicSyncStatusColumn` changes in `app` until
    /// then, as the Details pane does.
    pub(super) fn follow_window(&self, window: &PropertiesWindow, app: &AppContext) {
        let process = self.inner.process.clone();
        let panel = Rc::downgrade(&self.inner);
        let handler = app.connect_places_changed(glib::clone!(
            #[weak]
            app,
            move || {
                let Some(inner) = panel.upgrade() else { return };
                inner.classic.set(classic_sync_status(&app));
                DetailsPanel { inner }.show_sync_again();
            }
        ));
        let handler = Cell::new(Some(handler));
        let app = app.downgrade();
        window.connect_closed_once(move || {
            process.stop();
            if let (Some(app), Some(handler)) = (app.upgrade(), handler.take()) {
                app.disconnect(handler);
            }
        });
    }

    /// Shows the File rows of `properties`, and reads the media rows if
    /// the tab is shown.
    pub(super) fn show_properties(&self, properties: &ItemProperties) {
        let kind = properties
            .entry
            .content_type
            .as_deref()
            .and_then(MediaKind::for_content_type);
        self.inner.kind.set(kind);
        self.inner.properties.replace(Some(properties.clone()));
        // An attribute read for the item before is older than these.
        self.inner.rereads.set(self.inner.rereads.get() + 1);
        self.inner.sync.set(sync_of(properties, self.inner.classic.get()));
        self.follow_cloud_client(properties);
        self.ask_cloud_client();
        self.fill();
        self.read_media();
    }

    /// Has the tab hear what the clients say, once, for any item on this
    /// computer: a client that starts later may sync its folder, without
    /// virtual files too. The listener goes with the tab
    /// ([`cloud_sync::subscribe`]).
    fn follow_cloud_client(&self, properties: &ItemProperties) {
        let inner = &self.inner;
        if inner.subscribed.get() || properties.cloud.is_none() {
            return;
        }
        inner.subscribed.set(true);
        cloud_sync::subscribe(Rc::downgrade(&self.inner), |inner, changes| {
            DetailsPanel { inner }.follow_cloud_changes(changes);
        });
    }

    /// Follows what the clients said of the item: names its new state,
    /// and reads its attribute again, off the GTK thread, once its client
    /// says its sync changed, as a download or Free up space changes it;
    /// asks a client that (re)connected for the item's status.
    fn follow_cloud_changes(&self, changes: &Changes) {
        let inner = &self.inner;
        let Some((real, has_attribute)) = inner.properties.borrow().as_ref().and_then(|properties| {
            let real = properties.cloud.as_ref()?.real.clone();
            Some((real, properties.entry.meta.cloud.is_some()))
        }) else {
            return;
        };
        if changes.statuses.contains(&real) {
            inner.asked.replace(None);
        }
        if changes.roots {
            self.ask_cloud_client();
        }
        if has_attribute && changes.changed.contains(&real) {
            self.reread_cloud_state(real);
        } else if changes.roots || changes.statuses.contains(&real) {
            self.show_sync_again();
        }
    }

    /// Reads the item's attribute at its real path `real` again off the
    /// GTK thread, and its folder's choice where it inherits that, which
    /// may have changed too, then names its state; a later read wins.
    fn reread_cloud_state(&self, real: PathBuf) {
        let inner = &self.inner;
        let generation = inner.rereads.get() + 1;
        inner.rereads.set(generation);
        let panel = Rc::downgrade(inner);
        glib::spawn_future_local(async move {
            let Ok((state, folder_pin)) = gtk::gio::spawn_blocking(move || {
                let state = ox_core::cloud_files::read_state(&real);
                let folder_pin = (state.pin == Pin::Inherited)
                    .then(|| folder_pin_of(real.parent()?))
                    .flatten();
                (state, folder_pin)
            })
            .await
            else {
                return;
            };
            let Some(inner) = panel.upgrade() else { return };
            if inner.rereads.get() != generation {
                return;
            }
            if let Some(properties) = inner.properties.borrow_mut().as_mut() {
                properties.entry.meta.cloud = Some(state);
                if let Some(cloud) = properties.cloud.as_mut() {
                    cloud.folder_pin = folder_pin;
                }
            }
            DetailsPanel { inner }.show_sync_again();
        });
    }

    /// Asks the client that syncs the item for its status, when it has
    /// said nothing of it yet (the item was never listed while it ran),
    /// which has it push the item's later changes too; once per client
    /// connection, until it answers.
    fn ask_cloud_client(&self) {
        let inner = &self.inner;
        let Some(real) = inner
            .properties
            .borrow()
            .as_ref()
            .and_then(|properties| Some(properties.cloud.as_ref()?.real.clone()))
        else {
            return;
        };
        let Some(socket) = cloud_sync::owner_of(&real) else {
            // Its client went: one that comes back is asked again.
            inner.asked.replace(None);
            return;
        };
        if cloud_sync::reported_by(&socket, &real).is_some() {
            return;
        }
        let asking = Some((socket, real));
        if *inner.asked.borrow() == asking {
            return;
        }
        if let Some((socket, real)) = &asking {
            cloud_sync::send_to(
                socket,
                cloud_sync::RETRIEVE_FILE_STATUS,
                std::slice::from_ref(real),
            );
        }
        inner.asked.replace(asking);
    }

    /// Names the item's sync state again, when it changed.
    fn show_sync_again(&self) {
        let inner = &self.inner;
        let sync = inner
            .properties
            .borrow()
            .as_ref()
            .and_then(|properties| sync_of(properties, inner.classic.get()));
        if inner.sync.replace(sync) != sync {
            self.fill();
        }
    }

    /// The tab was shown: its media rows are read the first time.
    pub(super) fn shown(&self) {
        self.inner.shown.set(true);
        self.read_media();
    }

    fn read_media(&self) {
        let inner = &self.inner;
        let Some(kind) = inner.kind.get() else {
            return;
        };
        // Read once, when the tab is shown and the item is known.
        let Some((uri, size)) = inner
            .properties
            .borrow()
            .as_ref()
            .map(|properties| (properties.entry.uri.clone(), properties.entry.size))
        else {
            return;
        };
        if !inner.shown.get() || inner.reading.replace(true) {
            return;
        }
        let panel = Rc::downgrade(&self.inner);
        glib::spawn_future_local(async move {
            let process = match panel.upgrade() {
                Some(inner) => inner.process.clone(),
                None => return,
            };
            let media = read_in_reader(&uri, kind, size, &process).await;
            if let Some(inner) = panel.upgrade().filter(|_| media.is_some()) {
                inner.media.replace(media);
                DetailsPanel { inner }.fill();
            }
        });
    }

    /// Fills the list from what is known, keeping the selected row.
    fn fill(&self) {
        let inner = &self.inner;
        let Some(properties) = inner.properties.borrow().clone() else {
            return;
        };
        let sections = detail_sections(
            &properties,
            inner.kind.get(),
            inner.media.borrow().as_ref(),
            &inner.locations,
            inner.sync.get(),
        );
        let had_focus = inner.rows.focus_child().is_some();
        let selected = inner.rows.selected_row().map(|row| row.widget_name().to_string());
        let cursor = inner.rows.focus_child().map(|row| row.widget_name().to_string());
        while let Some(child) = inner.rows.first_child() {
            inner.rows.remove(&child);
        }
        let mut values = Vec::new();
        for section in &sections {
            inner.rows.append(&heading_row(section));
            for row in &section.rows {
                let widget = property_row(&row.name, &row.value);
                inner.rows.append(&widget);
                values.push((widget, row.value.text()));
            }
        }
        inner.values.replace(values);
        // As in Windows, no row is selected until the user picks one.
        if let Some(row) = selected.and_then(|name| find_row(&inner.rows, &name)) {
            inner.rows.select_row(Some(&row));
        }
        if let Some(row) = cursor
            .and_then(|name| find_row(&inner.rows, &name))
            .filter(|_| had_focus)
        {
            row.grab_focus();
        }
    }

    /// Ctrl+C copies the cursor's value; F2 lets its text be selected.
    fn connect_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        let panel = Rc::downgrade(&self.inner);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let Some(inner) = panel.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let rows = &inner.rows;
            // The row with the keyboard cursor, selected or not.
            let Some(row) = rows
                .focus_child()
                .and_downcast::<gtk::ListBoxRow>()
                .filter(WidgetExt::is_focus)
            else {
                return glib::Propagation::Proceed;
            };
            let copy = modifiers.contains(gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gdk::Key::c | gdk::Key::C | gdk::Key::Insert);
            if copy {
                if let Some(text) = inner.value_text(&row) {
                    rows.clipboard().set_text(&text);
                }
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::F2 && modifiers.is_empty() {
                edit_value(&row);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.inner.rows.add_controller(keys);
    }
}

/// Whether `app`'s Settings name the sync state of items a client syncs
/// without virtual files (`classicSyncStatusColumn`, off in Pure Windows
/// mode).
pub(super) fn classic_sync_status(app: &AppContext) -> bool {
    app.settings_data().preferences.classic_sync_status_column
}

/// What the Status column would show of the item `properties` describe
/// (DEV-017): its attribute's state, with its folder's choice where it
/// inherits that, and what its client last said; `None` when that is
/// nothing, and for an item with no attribute, which a client syncs
/// without virtual files, unless `classic` (`classicSyncStatusColumn`).
fn sync_of(properties: &ItemProperties, classic: bool) -> Option<Shown> {
    let cloud = properties.cloud.as_ref()?;
    let mut state = properties.entry.meta.cloud;
    if let (Some(state), Some(folder)) = (state.as_mut(), cloud.folder_pin) {
        if state.pin == Pin::Inherited {
            state.pin = folder;
        }
    }
    if state.is_none() && !classic {
        return None;
    }
    let shown = Shown::of(state, properties.entry.is_dir, cloud_sync::reported(&cloud.real));
    (!shown.is_empty()).then_some(shown)
}

/// "Property" and "Value" above the list, hidden from screen readers:
/// each row names its property.
fn column_titles() -> gtk::Box {
    let titles = gtk::Box::builder().css_classes(["details-columns"]).build();
    let property = gtk::Label::builder()
        .label(ox_core::i18n::gettext("Property"))
        .xalign(0.0)
        .css_classes(["details-name"])
        .build();
    let rule = gtk::Separator::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["details-column-rule"])
        .build();
    let value = gtk::Label::builder()
        .label(ox_core::i18n::gettext("Value"))
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["details-value-title"])
        .build();
    titles.append(&property);
    titles.append(&rule);
    titles.append(&value);
    titles.set_accessible_role(gtk::AccessibleRole::Presentation);
    titles
}

/// A heading: its blue name and a thin line to the right edge.
fn heading_row(section: &DetailSection) -> gtk::ListBoxRow {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let label = gtk::Label::builder()
        .label(&section.heading)
        .xalign(0.0)
        .css_classes(["details-heading"])
        .build();
    let rule = gtk::Separator::builder()
        .orientation(gtk::Orientation::Horizontal)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .css_classes(["details-heading-rule"])
        .build();
    line.append(&label);
    line.append(&rule);
    let row = gtk::ListBoxRow::builder()
        .child(&line)
        .selectable(false)
        .activatable(false)
        .css_classes(["details-heading-row"])
        .build();
    row.update_property(&[gtk::accessible::Property::Label(&section.heading)]);
    row
}

/// A property's row: its name and its value, read as "Name: value".
fn property_row(name: &str, value: &DetailValue) -> gtk::ListBoxRow {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let name_label = gtk::Label::builder()
        .label(name)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["details-name"])
        .build();
    line.append(&name_label);
    let text = value.text();
    match value {
        DetailValue::Text(shown) => {
            let label = gtk::Label::builder()
                .label(shown)
                .xalign(0.0)
                .hexpand(true)
                .selectable(true)
                .focusable(false)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["details-value"])
                .build();
            if shown.chars().count() > 32 {
                label.set_tooltip_text(Some(shown));
            }
            follow_value_focus(&label);
            line.append(&label);
        }
        DetailValue::Stars(stars) => {
            let holder = gtk::Box::builder()
                .spacing(2)
                .hexpand(true)
                .css_classes(["details-value", "details-stars"])
                .build();
            for star in 0..5 {
                let glyph = if star < *stars {
                    Icon::StarFilled
                } else {
                    Icon::Star
                };
                let image = icons::image(glyph, STAR_SIZE);
                image.set_accessible_role(gtk::AccessibleRole::Presentation);
                holder.append(&image);
            }
            line.append(&holder);
        }
    }
    let label = ox_core::i18n::format_message("{name}: {value}", &[("name", name), ("value", &text)]);
    let row = gtk::ListBoxRow::builder().child(&line).name(name).build();
    row.update_property(&[gtk::accessible::Property::Label(&label)]);
    row
}

/// Puts the keyboard in the value of `row`, all of it selected, so it can
/// be copied; a Rating has no text to select.
fn edit_value(row: &gtk::ListBoxRow) {
    let Some(label) = row
        .child()
        .and_then(|line| line.last_child())
        .and_downcast::<gtk::Label>()
    else {
        return;
    };
    label.set_focusable(true);
    label.grab_focus();
    label.select_region(0, -1);
}

/// A value takes the keyboard only while it is being selected: Escape
/// gives it back to the list, and so does leaving it.
fn follow_value_focus(label: &gtk::Label) {
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(|controller| {
        // Another window coming to the front leaves the value as it is;
        // only another widget of this window taking the keyboard ends it.
        let label = controller
            .widget()
            .and_downcast::<gtk::Label>()
            .filter(|label| !label.is_focus());
        if let Some(label) = label {
            label.select_region(0, 0);
            label.set_focusable(false);
        }
    });
    label.add_controller(focus);
    let escape = crate::modal::on_escape(|widget| {
        let row = widget.ancestor(gtk::ListBoxRow::static_type());
        match row {
            Some(row) if widget.is_focus() => {
                row.grab_focus();
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    label.add_controller(escape);
}

/// The property row named `name`.
fn find_row(rows: &gtk::ListBox, name: &str) -> Option<gtk::ListBoxRow> {
    let mut child = rows.first_child();
    while let Some(widget) = child {
        if let Some(row) = widget.downcast_ref::<gtk::ListBoxRow>() {
            if row.is_selectable() && row.widget_name() == name {
                return Some(row.clone());
            }
        }
        child = widget.next_sibling();
    }
    None
}

/// Selects the Details row named `name` in `window` and puts the keyboard
/// on it, scrolling it into view; false without such a row. The snapshot
/// hook's `row=` step uses it.
pub(crate) fn focus_detail_row(window: &PropertiesWindow, name: &str) -> bool {
    let Some(page) = window.tab_page(super::PropertiesTab::Details.page_name()) else {
        return false;
    };
    let Some(rows) = first_list(&page) else {
        return false;
    };
    let Some(row) = find_row(&rows, name) else {
        return false;
    };
    rows.select_row(Some(&row));
    row.grab_focus()
}

/// The first list inside `widget`.
fn first_list(widget: &gtk::Widget) -> Option<gtk::ListBox> {
    if let Some(list) = widget.downcast_ref::<gtk::ListBox>() {
        return Some(list.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(list) = first_list(&current) {
            return Some(list);
        }
        child = current.next_sibling();
    }
    None
}
