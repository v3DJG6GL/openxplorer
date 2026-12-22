// SPDX-License-Identifier: AGPL-3.0-only
//! What an archive holds, as Quick preview, the Preview pane and the
//! Details pane list it (#93): the folders and files of one folder, with a
//! line above them that says which one and leads back.
//!
//! * One click on a folder opens it in place; the second click of a
//!   double-click is ignored, so nothing opens by accident. A click on a
//!   file does nothing, and no click takes the keyboard from where it is.
//! * Every folder is listed from what was read once
//!   ([`ox_core::archive::ArchiveContents`]): opening one reads nothing,
//!   writes nothing and asks no password (ARC-003, ARC-004).
//! * Each folder opened keeps a list of its own until one goes up from it,
//!   so Up comes back to the same place, with the folder one came from in
//!   view.
//! * The width decides the columns ([`Columns`]): name, date and size from
//!   [`LEAST_FOR_DATES`] px, name and size from [`LEAST_FOR_SIZES`], below
//!   it the name alone. The list is at most [`WIDEST`] px wide, in the
//!   middle of the room, whose edge its scrollbar keeps.
//! * Tab stops at the line above, then at the list, where the arrows, Home,
//!   End and the pages move from row to row and Enter opens a folder.
//!   Backspace and Alt+↑ go up ([`ArchiveList::key`]).
//!
//! | Module | Responsibility |
//! |---|---|
//! | [`line`] | Up, the way to the folder shown and the count |
//! | [`reading`] | Reading the archive, or why it has no list |
//! | [`row`] | One folder or file |

mod line;
mod reading;
mod row;

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use ox_core::archive::{clean_member_name, ArchiveContents, ArchiveEntry, ArchiveListing};
use ox_core::format::{column_date_text, DateStyle};
use ox_core::i18n::gettext;

pub(in crate::window) use reading::{read_archive, Unlisted};

use self::line::Line;
pub(in crate::window) use self::row::ArchiveRow;
use super::details_pane::DetailsPane;
use super::folder_pane::EMPTY_NOTE;
use crate::archive_view::{listing_notice, parent_prefix};
use crate::folder_view::details::column_text::item_count_text;
use crate::icons::{self, Icon};

/// The narrowest list with dates and column titles, and with sizes, in
/// pixels.
const LEAST_FOR_DATES: i32 = 560;
const LEAST_FOR_SIZES: i32 = 240;

/// The widest list, so that dates and sizes stay near their names.
const WIDEST: i32 = 960;

/// The columns a list of some width has room for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Columns {
    dates: bool,
    sizes: bool,
    /// In a pane, whose text and sizes are smaller.
    compact: bool,
    /// The width of the date column, the room before a date included.
    date_width: i32,
}

impl Columns {
    /// The columns of a list in a room `width` pixels wide, its dates
    /// `date_width`.
    fn of(width: i32, compact: bool, date_width: i32) -> Self {
        Self {
            dates: width >= LEAST_FOR_DATES,
            sizes: width >= LEAST_FOR_SIZES,
            compact,
            date_width,
        }
    }

    /// The width of the size column, which without sizes keeps the
    /// folders' arrow.
    fn size_width(self) -> i32 {
        match (self.sizes, self.dates && !self.compact) {
            (true, true) => 96,
            (true, false) => 72,
            (false, _) => 16,
        }
    }
}

/// The least width of the date column, and the room before a date in it. A
/// date on a 12-hour clock is wider than the least.
const DATE_WIDTH: i32 = 150;
const DATE_INDENT: i32 = 16;

/// Something the list shows a row of.
#[derive(Debug, Clone)]
enum Item {
    /// A folder or file of the archive.
    Member(ArchiveEntry),
    /// What the list leaves out, at its end.
    Note(String),
}

/// One folder opened, with its list, kept while a folder in it is shown.
#[derive(Debug, Clone)]
struct Page {
    /// The folder: empty for the archive's top, else ending with `/`.
    prefix: String,
    /// What the stack shows for it.
    shown: gtk::Widget,
    /// Its rows; an empty folder has none.
    list: Option<gtk::ListView>,
    entries: Rc<Vec<ArchiveEntry>>,
    count: usize,
}

/// Where the keyboard is in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keyboard {
    Elsewhere,
    InLine,
    InRows,
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use ox_core::archive::ArchiveContents;

    use super::{Columns, Line, Page};

    /// Private state of [`super::ArchiveList`].
    #[derive(Debug, Default)]
    pub(crate) struct ArchiveList {
        pub(super) contents: OnceCell<ArchiveContents>,
        /// When the archive listed was last changed and its size, if
        /// known.
        pub(super) as_of: Cell<(Option<i64>, Option<u64>)>,
        /// Holds the line, the column titles and the folder shown.
        pub(super) column: OnceCell<gtk::Box>,
        pub(super) line: OnceCell<Line>,
        pub(super) titles: OnceCell<gtk::Box>,
        pub(super) stack: OnceCell<gtk::Stack>,
        /// The folders opened, from the top one kept to the one shown.
        pub(super) pages: RefCell<Vec<Page>>,
        pub(super) columns: Cell<Columns>,
        /// The width the columns, the line and the margins are for.
        pub(super) fitted: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ArchiveList {
        const NAME: &'static str = "OxArchiveList";
        type Type = super::ArchiveList;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("archive-list");
        }
    }

    impl ObjectImpl for ArchiveList {
        fn dispose(&self) {
            if let Some(column) = self.column.get() {
                column.unparent();
            }
        }
    }

    impl WidgetImpl for ArchiveList {
        /// It takes the room it is given, however narrow.
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let natural = self
                .column
                .get()
                .filter(|_| orientation == gtk::Orientation::Vertical)
                .map_or(0, |column| column.measure(orientation, -1).0);
            (0, natural, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            if let Some(column) = self.column.get() {
                let least = column.measure(gtk::Orientation::Horizontal, -1).0;
                column.allocate(width.max(least), height, baseline, None);
            }
            if width != self.fitted.get() {
                // Not while it is being laid out.
                let list = self.obj().downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(list) = list.upgrade() {
                        list.fit(list.width());
                    }
                });
            }
        }

        fn grab_focus(&self) -> bool {
            self.obj().focus_rows(None)
        }
    }
}

glib::wrapper! {
    /// What an archive holds, folder by folder.
    pub(crate) struct ArchiveList(ObjectSubclass<imp::ArchiveList>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ArchiveList {
    /// Lists `contents` from the folder `folder` (empty for the top), in a
    /// room about `width` pixels wide; `compact` in a pane.
    pub(in crate::window) fn new(contents: ArchiveContents, folder: &str, width: i32, compact: bool) -> Self {
        let list: Self = glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .property("overflow", gtk::Overflow::Hidden)
            .build();
        if compact {
            list.add_css_class("compact");
        }
        let line = Line::new(&archive_name(contents.archive_uri()));
        let weak = list.downgrade();
        line.connect_opened(move |prefix| {
            if let Some(list) = weak.upgrade() {
                list.show_folder(&prefix);
            }
        });
        let stack = gtk::Stack::builder()
            .hhomogeneous(false)
            .vhomogeneous(false)
            .transition_type(gtk::StackTransitionType::None)
            .vexpand(true)
            .build();
        stack.add_controller(list.clicks());
        let columns = Columns::of(width, compact, date_width(&stack));
        let titles = column_titles(Columns::of(LEAST_FOR_DATES, compact, columns.date_width));
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(line.widget());
        column.append(&titles);
        column.append(&stack);
        column.set_parent(&list);
        let imp = list.imp();
        imp.columns.set(columns);
        imp.contents.set(contents).expect("set once");
        imp.line.set(line).expect("set once");
        imp.titles.set(titles).expect("set once");
        imp.stack.set(stack).expect("set once");
        imp.column.set(column).expect("set once");
        list.show_folder(folder);
        list.fit(width);
        // Only a shown list knows its font.
        list.connect_map(|list| list.fit(list.imp().fitted.get()));
        list
    }

    fn line(&self) -> &Line {
        self.imp().line.get().expect("built with the list")
    }

    fn stack(&self) -> &gtk::Stack {
        self.imp().stack.get().expect("built with the list")
    }

    fn titles(&self) -> &gtk::Box {
        self.imp().titles.get().expect("built with the list")
    }

    /// What it lists, for another preview of the same archive.
    pub(in crate::window) fn contents(&self) -> &ArchiveContents {
        self.imp().contents.get().expect("built with the list")
    }

    /// When the archive was last changed and its size as it was listed,
    /// which tell one changed on disk since: one replaced with the same
    /// time has another size.
    pub(in crate::window) fn as_of(&self) -> (Option<i64>, Option<u64>) {
        self.imp().as_of.get()
    }

    pub(in crate::window) fn set_as_of(&self, version: (Option<i64>, Option<u64>)) {
        self.imp().as_of.set(version);
    }

    /// The folder shown: empty for the archive's top, else ending with `/`.
    pub(in crate::window) fn folder(&self) -> String {
        self.shown_page().map_or_else(String::new, |page| page.prefix)
    }

    fn shown_page(&self) -> Option<Page> {
        self.imp().pages.borrow().last().cloned()
    }

    /// The archive's name, for tests.
    #[cfg(test)]
    pub(in crate::window) fn name(&self) -> String {
        archive_name(self.contents().archive_uri())
    }

    /// Opens the folder `folder`, for tests.
    #[cfg(test)]
    pub(in crate::window) fn open_for_test(&self, folder: &str) {
        self.show_folder(folder);
    }

    /// The line above the rows as it shows, for tests: whether «, then the
    /// names of the way, then the count.
    #[cfg(test)]
    pub(in crate::window) fn shown_line(&self) -> (bool, Vec<String>, String) {
        self.line().shown()
    }

    /// The rows shown, for tests.
    #[cfg(test)]
    pub(in crate::window) fn shown_rows(&self) -> Vec<ArchiveRow> {
        super::widget_tree::descendants::<ArchiveRow>(self.stack())
            .into_iter()
            .filter(WidgetExt::is_mapped)
            .collect()
    }

    /// Goes to the folder above; at the top nothing happens.
    pub(in crate::window) fn go_up(&self) {
        let folder = self.folder();
        if !folder.is_empty() {
            self.show_folder(&parent_prefix(&folder));
        }
    }

    /// Whether `key` with `modifiers` goes up a folder: Backspace, Alt+↑.
    pub(in crate::window) fn is_up_key(key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        let held = modifiers
            & (gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK);
        match key {
            gdk::Key::BackSpace => held.is_empty(),
            gdk::Key::Up | gdk::Key::KP_Up => held == gdk::ModifierType::ALT_MASK,
            _ => false,
        }
    }

    /// Whether the keyboard is on the line or on a row.
    pub(in crate::window) fn has_keyboard(&self) -> bool {
        self.keyboard() != Keyboard::Elsewhere
    }

    /// Whether the keyboard is on the line above the rows.
    pub(in crate::window) fn has_keyboard_in_line(&self) -> bool {
        self.keyboard() == Keyboard::InLine
    }

    /// Whether the row with the keyboard, if one has it, takes `key`: the
    /// keys that move from row to row, and on a folder Enter.
    pub(in crate::window) fn row_takes(&self, key: gdk::Key) -> bool {
        if self.keyboard() != Keyboard::InRows {
            return false;
        }
        match key {
            gdk::Key::Up
            | gdk::Key::Down
            | gdk::Key::Home
            | gdk::Key::End
            | gdk::Key::Page_Up
            | gdk::Key::Page_Down
            | gdk::Key::KP_Up
            | gdk::Key::KP_Down
            | gdk::Key::KP_Home
            | gdk::Key::KP_End
            | gdk::Key::KP_Page_Up
            | gdk::Key::KP_Page_Down => true,
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => self
                .root()
                .and_then(|root| root.focus())
                .and_then(|focus| row_of(&focus))
                .is_some_and(|row| row.folder().is_some()),
            _ => false,
        }
    }

    fn keyboard(&self) -> Keyboard {
        let Some(focus) = self.root().and_then(|root| root.focus()) else {
            return Keyboard::Elsewhere;
        };
        if focus.is_ancestor(self.line().widget()) {
            Keyboard::InLine
        } else if focus.is_ancestor(self.stack()) {
            Keyboard::InRows
        } else {
            Keyboard::Elsewhere
        }
    }

    /// Shows the folder `prefix`. Going up, the folder one came from is in
    /// view, and has the keyboard if a row had it; going into a folder, the
    /// first row has it then. The keyboard elsewhere stays there.
    fn show_folder(&self, prefix: &str) {
        let keyboard = self.keyboard();
        let before = self.shown_page().map(|page| page.prefix);
        let Some(page) = self.page_of(prefix) else {
            return;
        };
        self.stack().set_visible_child(&page.shown);
        // The lists of the folders inside it go; this one is where it was.
        {
            let mut pages = self.imp().pages.borrow_mut();
            while let Some(left) = pages.pop_if(|kept| !prefix.starts_with(&kept.prefix)) {
                self.stack().remove(&left.shown);
            }
            if pages.last().is_none_or(|kept| kept.prefix != prefix) {
                pages.push(page.clone());
            }
        }
        self.show_line(&page);
        let from = before.and_then(|before| {
            let inside = before.strip_prefix(prefix)?.split_once('/')?.0;
            let member = format!("{prefix}{inside}/");
            page.entries.iter().position(|entry| entry.member == member)
        });
        if let (Some(list), Some(from)) = (&page.list, from) {
            list.scroll_to(position(from), gtk::ListScrollFlags::NONE, None);
        }
        match keyboard {
            Keyboard::Elsewhere => {}
            Keyboard::InLine if self.line().grab_focus() => {}
            Keyboard::InLine | Keyboard::InRows => {
                self.focus_rows(from);
            }
        }
        if self.is_mapped() {
            let said = format!("{}, {}", self.folder_name(prefix), count_text(page.count));
            crate::announcement::announce(self, &said, gtk::AccessibleAnnouncementPriority::Medium);
        }
    }

    /// Puts the keyboard on the row `from`, else the first; in an empty
    /// folder on Up. Whether something took it.
    fn focus_rows(&self, from: Option<usize>) -> bool {
        match self.shown_page().and_then(|page| page.list) {
            Some(list) => {
                list.scroll_to(position(from.unwrap_or(0)), gtk::ListScrollFlags::FOCUS, None);
                list.grab_focus()
            }
            None => self.line().grab_focus(),
        }
    }

    /// The page of the folder `prefix`: the one kept, else a new one.
    fn page_of(&self, prefix: &str) -> Option<Page> {
        let kept = self
            .imp()
            .pages
            .borrow()
            .iter()
            .find(|page| page.prefix == prefix)
            .cloned();
        if kept.is_some() {
            return kept;
        }
        let listing = self.contents().folder(prefix).ok()?;
        let notice = listing_notice(&listing);
        let ArchiveListing {
            entries, item_count, ..
        } = listing;
        let entries = Rc::new(entries);
        let (shown, list): (gtk::Widget, _) = if entries.is_empty() {
            (empty_folder(&notice), None)
        } else {
            let list = self.rows(&entries, &notice);
            list.update_property(&[gtk::accessible::Property::Label(&self.folder_name(prefix))]);
            let scroller = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&list)
                .build();
            (scroller.upcast(), Some(list))
        };
        self.stack().add_child(&shown);
        let page = Page {
            prefix: prefix.to_owned(),
            shown,
            list,
            entries,
            count: item_count,
        };
        set_side_margins(page.list.as_ref(), side_width(self.imp().fitted.get()));
        Some(page)
    }

    /// The list of `entries`, with `notice` at its end, if any.
    fn rows(&self, entries: &[ArchiveEntry], notice: &str) -> gtk::ListView {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let items: Vec<glib::BoxedAnyObject> = entries
            .iter()
            .cloned()
            .map(Item::Member)
            .chain((!notice.is_empty()).then(|| Item::Note(notice.to_owned())))
            .map(glib::BoxedAnyObject::new)
            .collect();
        store.extend_from_slice(&items);
        let factory = gtk::SignalListItemFactory::new();
        let weak = self.downgrade();
        factory.connect_bind(move |_, item| {
            let (Some(list), Some(item)) = (weak.upgrade(), item.downcast_ref::<gtk::ListItem>()) else {
                return;
            };
            let Some(shown) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            item.set_selectable(false);
            let shown = shown.borrow::<Item>();
            match &*shown {
                Item::Member(entry) => {
                    let row = item.child().and_downcast::<ArchiveRow>().unwrap_or_default();
                    let label = row.show(entry, list.imp().columns.get());
                    item.set_activatable(row.folder().is_some());
                    item.set_accessible_label(&label);
                    item.set_child(Some(&row));
                }
                Item::Note(words) => {
                    item.set_activatable(false);
                    item.set_accessible_label(words);
                    item.set_child(Some(&note(words)));
                }
            }
        });
        let view = gtk::ListView::new(Some(gtk::NoSelection::new(Some(store))), Some(factory));
        view.set_tab_behavior(gtk::ListTabBehavior::Item);
        // Enter alone: clicks are the list's own ([`Self::clicks`]).
        let weak = self.downgrade();
        view.connect_activate(move |view, at| {
            let Some(list) = weak.upgrade() else {
                return;
            };
            let folder = view
                .model()
                .and_then(|model| model.item(at))
                .and_downcast::<glib::BoxedAnyObject>()
                .and_then(|item| match &*item.borrow::<Item>() {
                    Item::Member(entry) => row::folder_of(entry),
                    Item::Note(_) => None,
                });
            if let Some(folder) = folder {
                list.show_folder(&folder);
            }
        });
        view
    }

    /// The clicks on the rows of every folder shown: the first press of a
    /// run opens the folder it is released on. One gesture for all folders
    /// counts the clicks on, so that the second click of a double-click,
    /// which lands in the folder just opened, opens nothing there. The rows
    /// never see a click, so it neither moves the keyboard nor counts for
    /// them.
    fn clicks(&self) -> gtk::GestureClick {
        let click = gtk::GestureClick::builder()
            .button(gdk::BUTTON_PRIMARY)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let pressed: Rc<Cell<Option<String>>> = Rc::default();
        // The folder of the row at a point; the outer `None` beside the rows.
        let folder_at = |click: &gtk::GestureClick, x: f64, y: f64| {
            let picked = click.widget()?.pick(x, y, gtk::PickFlags::DEFAULT)?;
            std::iter::successors(Some(picked.clone()), WidgetExt::parent)
                .any(|widget| widget.css_name() == "row")
                .then(|| row_of(&picked).and_then(|row| row.folder()))
        };
        let press = Rc::clone(&pressed);
        click.connect_pressed(move |click, presses, x, y| {
            // The scrollbar and the room beside the rows take their own.
            let Some(folder) = folder_at(click, x, y) else {
                return;
            };
            click.set_state(gtk::EventSequenceState::Claimed);
            press.set(folder.filter(|_| presses == 1));
        });
        let weak = self.downgrade();
        click.connect_released(move |click, _, x, y| {
            let Some(folder) = pressed.take() else {
                return;
            };
            let released_on = folder_at(click, x, y).flatten();
            if let Some(list) = weak.upgrade().filter(|_| released_on.as_ref() == Some(&folder)) {
                list.show_folder(&folder);
            }
        });
        click
    }

    /// Says in the line above where the folder of `page` is and how many
    /// items it has, and shows the column titles over its rows.
    fn show_line(&self, page: &Page) {
        let locked = self.contents().is_password_protected();
        self.line().show(&page.prefix, page.count, locked);
        let width = self.imp().fitted.get();
        self.line().fit(inner_width(width), self.room(width));
        self.show_titles(page);
    }

    fn show_titles(&self, page: &Page) {
        self.titles()
            .set_visible(self.imp().columns.get().dates && page.list.is_some());
    }

    /// The name of the folder `prefix`, the archive's for its top.
    fn folder_name(&self, prefix: &str) -> String {
        match prefix.trim_end_matches('/') {
            "" => archive_name(self.contents().archive_uri()),
            folder => clean_member_name(folder.rsplit('/').next().unwrap_or(folder)),
        }
    }

    /// The width that decides what a list `width` wide has room for: in a
    /// pane the pane's, whose edge takes a pixel of it.
    fn room(&self, width: i32) -> i32 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a pane is a few hundred pixels wide"
        )]
        self.ancestor(DetailsPane::static_type())
            .and_then(|pane| pane.compute_bounds(&pane))
            .map_or(width, |bounds| bounds.width().round() as i32)
    }

    /// Fits the columns, the line and the margins to a room `width` wide.
    fn fit(&self, width: i32) {
        let imp = self.imp();
        if width <= 0 {
            return;
        }
        imp.fitted.set(width);
        let inner = inner_width(width);
        let side = side_width(width);
        let room = self.room(width);
        let columns = Columns::of(room, imp.columns.get().compact, date_width(self.stack()));
        if imp.columns.replace(columns) != columns {
            for row in super::widget_tree::descendants::<ArchiveRow>(self.stack()) {
                row.set_columns(columns);
            }
            if let Some(date) = self
                .titles()
                .observe_children()
                .item(1)
                .and_downcast::<gtk::Widget>()
            {
                date.set_width_request(columns.date_width);
            }
        }
        for part in [
            self.line().widget().upcast_ref::<gtk::Widget>(),
            self.titles().upcast_ref(),
        ] {
            set_side_margins(Some(part), side);
        }
        for page in imp.pages.borrow().iter() {
            set_side_margins(page.list.as_ref(), side);
        }
        self.line().fit(inner, room);
        if let Some(page) = self.shown_page() {
            self.show_titles(&page);
        }
    }
}

/// The width of a column of dates in the font of `widget`, from a date as
/// long as they get.
fn date_width(widget: &impl IsA<gtk::Widget>) -> i32 {
    let long = glib::DateTime::from_local(2026, 12, 28, 22, 58, 0.0);
    let text = column_date_text(long.ok().map(|date| date.to_unix()), DateStyle::Absolute);
    let (width, _) = widget.create_pango_layout(Some(&text)).pixel_size();
    DATE_WIDTH.max(DATE_INDENT + width)
}

/// How wide the list is in a room `width` wide, and how much of the room is
/// left at each side of it.
fn inner_width(width: i32) -> i32 {
    width.min(WIDEST)
}

fn side_width(width: i32) -> i32 {
    (width - inner_width(width)) / 2
}

/// Keeps `side` pixels free at both sides of `widget`.
fn set_side_margins(widget: Option<&impl IsA<gtk::Widget>>, side: i32) {
    if let Some(widget) = widget {
        widget.as_ref().set_margin_start(side);
        widget.as_ref().set_margin_end(side);
    }
}

/// The row `widget` is in, or holds as a list's own row does.
fn row_of(widget: &gtk::Widget) -> Option<ArchiveRow> {
    widget
        .clone()
        .downcast::<ArchiveRow>()
        .ok()
        .or_else(|| widget.ancestor(ArchiveRow::static_type()).and_downcast())
        .or_else(|| widget.first_child().and_downcast())
}

/// `index` as a list's position.
fn position(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// The file name of the archive at `uri`.
fn archive_name(uri: &str) -> String {
    gio::File::for_uri(uri)
        .basename()
        .map_or_else(String::new, |name| clean_member_name(&name.to_string_lossy()))
}

/// "9 items".
fn count_text(count: usize) -> String {
    item_count_text(position(count))
}

/// The column titles over the rows of a list with `columns`, as wide as
/// the columns are.
fn column_titles(columns: Columns) -> gtk::Box {
    let title = |text: &str| gtk::Label::builder().label(text).xalign(0.0);
    let titles = gtk::Box::builder()
        .css_classes(["archive-titles"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    titles.append(&title(&gettext("Name")).hexpand(true).build());
    let date = title(&gettext("Date modified")).css_classes(["archive-column"]);
    titles.append(&date.width_request(columns.date_width).build());
    let size = title(&gettext("Size")).css_classes(["archive-column"]);
    titles.append(&size.width_request(columns.size_width()).build());
    titles
}

/// What the list leaves out: `words` after the information icon.
fn note(words: &str) -> gtk::Box {
    let note = gtk::Box::builder().css_classes(["archive-note"]).build();
    let icon = icons::image(Icon::Info16, 16);
    icon.set_valign(gtk::Align::Start);
    note.append(&icon);
    note.append(
        &gtk::Label::builder()
            .label(words)
            .wrap(true)
            .xalign(0.0)
            .hexpand(true)
            .build(),
    );
    note
}

/// The page of a folder with nothing to list, with `notice`, if any.
fn empty_folder(notice: &str) -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(
        &gtk::Label::builder()
            .label(gettext(EMPTY_NOTE))
            .wrap(true)
            .justify(gtk::Justification::Center)
            .css_classes(["archive-empty"])
            .build(),
    );
    if !notice.is_empty() {
        let note = note(notice);
        note.set_halign(gtk::Align::Center);
        page.append(&note);
    }
    page.upcast()
}
