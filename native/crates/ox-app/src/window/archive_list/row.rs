// SPDX-License-Identifier: AGPL-3.0-only
//! One folder or file of an archive's list: its icon, name, lock, date and
//! size, or a folder's arrow in the size's place.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::archive::{clean_member_name, ArchiveEntry, ArchiveEntryKind};
use ox_core::format::{column_date_text, column_size_text, DateStyle};
use ox_core::i18n::gettext;

use super::Columns;
use crate::archive_view::archive_art;
use crate::icons::{self, Icon};

/// The size of the row's icon and of its lock, in pixels.
const ICON: i32 = 20;
const LOCK: i32 = 14;

mod imp {
    use std::cell::RefCell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::icons::{Art, ArtImage};

    /// Private state of [`super::ArchiveRow`].
    #[derive(Debug)]
    pub(crate) struct ArchiveRow {
        pub(super) icon: ArtImage,
        pub(super) name: gtk::Label,
        pub(super) lock: gtk::Image,
        pub(super) date: gtk::Label,
        /// Holds the size, or a folder's arrow.
        pub(super) end: gtk::Box,
        pub(super) size: gtk::Label,
        pub(super) arrow: gtk::Box,
        /// The folder it stands for, as [`super::folder_of`] has it.
        pub(super) folder: RefCell<Option<String>>,
    }

    impl Default for ArchiveRow {
        fn default() -> Self {
            Self {
                icon: ArtImage::new(Art::Folder, super::ICON),
                name: gtk::Label::builder()
                    .xalign(0.0)
                    .hexpand(true)
                    .single_line_mode(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .css_classes(["archive-name"])
                    .build(),
                lock: super::icons::image(super::Icon::LockClosed16, super::LOCK),
                date: gtk::Label::builder()
                    .xalign(0.0)
                    .css_classes(["archive-column"])
                    .build(),
                // As wide as the column, though what it holds fills it.
                end: gtk::Box::builder().hexpand(false).build(),
                size: gtk::Label::builder().xalign(1.0).hexpand(true).build(),
                arrow: gtk::Box::builder()
                    .halign(gtk::Align::End)
                    .valign(gtk::Align::Center)
                    .hexpand(true)
                    .css_classes(["archive-chevron"])
                    .build(),
                folder: RefCell::default(),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ArchiveRow {
        const NAME: &'static str = "OxArchiveRow";
        type Type = super::ArchiveRow;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for ArchiveRow {
        fn constructed(&self) {
            self.parent_constructed();
            let row = self.obj();
            row.add_css_class("archive-member");
            self.lock.set_tooltip_text(Some(&super::gettext(super::LOCKED)));
            self.lock.add_css_class("archive-lock");
            self.end.append(&self.size);
            self.end.append(&self.arrow);
            self.end.add_css_class("archive-end");
            for part in [
                self.icon.upcast_ref::<gtk::Widget>(),
                self.name.upcast_ref(),
                self.lock.upcast_ref(),
                self.date.upcast_ref(),
                self.end.upcast_ref(),
            ] {
                row.append(part);
            }
        }
    }

    impl WidgetImpl for ArchiveRow {}
    impl BoxImpl for ArchiveRow {}
}

glib::wrapper! {
    /// A row of an archive's list.
    pub(crate) struct ArchiveRow(ObjectSubclass<imp::ArchiveRow>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Default for ArchiveRow {
    fn default() -> Self {
        glib::Object::new()
    }
}

/// Said of a file whose data is encrypted, and of an archive that has one.
pub(super) const LOCKED: &str = crate::i18n::message_id("Password protected");

/// The folder `entry` opens, ending with `/`; none for a file.
pub(super) fn folder_of(entry: &ArchiveEntry) -> Option<String> {
    (entry.kind == ArchiveEntryKind::Folder).then(|| entry.member.clone())
}

impl ArchiveRow {
    /// Shows `entry` with `columns`, and says it as screen readers hear it:
    /// its name, size, date and lock.
    pub(super) fn show(&self, entry: &ArchiveEntry, columns: Columns) -> String {
        let imp = self.imp();
        let name = clean_member_name(&entry.name);
        let size = match entry.kind {
            ArchiveEntryKind::Folder => None,
            ArchiveEntryKind::File { size, .. } => Some(column_size_text(Some(size))),
        };
        let locked = size.is_some() && entry.is_encrypted;
        let date = entry
            .modified
            .map(|modified| column_date_text(Some(modified), DateStyle::Absolute));
        imp.icon.set_art(archive_art(entry), ICON);
        imp.name.set_text(&name);
        imp.lock.set_visible(locked);
        imp.date.set_text(date.as_deref().unwrap_or_default());
        imp.size.set_text(size.as_deref().unwrap_or_default());
        imp.folder.replace(folder_of(entry));
        let tip = [Some(name.as_str()), size.as_deref()];
        self.set_tooltip_text(Some(&tip.into_iter().flatten().collect::<Vec<_>>().join("\n")));
        self.set_columns(columns);
        let kind = size.unwrap_or_else(|| gettext("Folder"));
        [Some(name), Some(kind), date, locked.then(|| gettext(LOCKED))]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Shows `columns` of the entry.
    pub(super) fn set_columns(&self, columns: Columns) {
        let imp = self.imp();
        let is_folder = imp.folder.borrow().is_some();
        imp.date.set_visible(columns.dates);
        imp.date.set_width_request(columns.date_width);
        imp.size.set_visible(columns.sizes && !is_folder);
        imp.arrow.set_visible(is_folder);
        imp.end.set_visible(columns.sizes || is_folder);
        imp.end.set_width_request(columns.size_width());
    }

    /// The folder it stands for, ending with `/`; none for a file.
    pub(super) fn folder(&self) -> Option<String> {
        self.imp().folder.borrow().clone()
    }

    /// Its texts shown, for tests: the name, the date and the size.
    #[cfg(test)]
    pub(in crate::window) fn texts(&self) -> [String; 3] {
        let imp = self.imp();
        [&imp.name, &imp.date, &imp.size].map(|label| {
            if label.is_visible() {
                label.text().to_string()
            } else {
                String::new()
            }
        })
    }

    /// Whether its lock and its arrow show, for tests.
    #[cfg(test)]
    pub(in crate::window) fn marks(&self) -> (bool, bool) {
        (self.imp().lock.is_visible(), self.imp().arrow.is_visible())
    }
}
