// SPDX-License-Identifier: AGPL-3.0-only
//! Which details columns show, and in what order (VIEW-033, VIEW-034).
//!
//! The header's menu shows and hides columns, as in Dolphin and Windows
//! Explorer, and titles are dragged to move their columns. Name stays
//! first unless Choose Details moved it down, as Windows lets it; Folder
//! path follows it in a search, and Original location and Date deleted in
//! the Recycle Bin, wherever it is. Only a Name that is not first is listed
//! among the chosen columns (and saved as `name`), so the columns saved
//! for a Name in front are the keys they always were. The view reports
//! the order the user dragged the columns into ([`COLUMNS_CHOSEN`]) so the
//! window can save it with the shown columns.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::settings::DEFAULT_DETAILS_COLUMNS;

use super::{DetailsView, COLUMNS_CHOSEN};
use crate::folder_view::sorting::SortColumn;

/// The columns a new installation shows after Name.
pub(super) fn default_chosen() -> Vec<SortColumn> {
    chosen_from_keys(DEFAULT_DETAILS_COLUMNS)
}

/// The choosable columns among the column `keys`, and Name where it is
/// not first, in their order.
pub(crate) fn chosen_from_keys(keys: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<SortColumn> {
    let columns = keys
        .into_iter()
        .filter_map(|key| SortColumn::from_key(key.as_ref()));
    let chosen = columns.filter(|column| listable(*column)).collect();
    without_leading_name(chosen)
}

/// The keys of `columns`, in their order, as settings save them.
pub(crate) fn keys_of(columns: &[SortColumn]) -> Vec<String> {
    columns.iter().map(|column| column.as_str().to_owned()).collect()
}

/// Whether the user can list `column`: Name or a choosable column.
fn listable(column: SortColumn) -> bool {
    column == SortColumn::Name || SortColumn::CHOOSABLE.contains(&column)
}

/// `chosen` without Name when it comes first, where Name goes anyway.
pub(crate) fn without_leading_name(mut chosen: Vec<SortColumn>) -> Vec<SortColumn> {
    if chosen.first() == Some(&SortColumn::Name) {
        chosen.remove(0);
    }
    chosen
}

/// The columns a listing always shows right after Name: Folder path in a
/// search, Original location and Date deleted in the Recycle Bin, as
/// Windows File Explorer shows them.
pub(crate) const FOLLOWING_NAME: [SortColumn; 3] = [
    SortColumn::FolderPath,
    SortColumn::OriginalLocation,
    SortColumn::Deleted,
];

/// The columns a view lists after Name and the columns a new installation
/// shows, before the user moves any, as Windows 11's Choose Details lists
/// the others for a general folder: Date created, then the app's own
/// columns. Choosable columns it does not name follow, in their order.
const LISTED_AFTER: [SortColumn; 5] = [
    SortColumn::Created,
    SortColumn::Extension,
    SortColumn::Owner,
    SortColumn::Permissions,
    SortColumn::Tags,
];

/// Every column the user can show, Name included, in the order a view
/// lists them before the user moves any: Name and the columns a new
/// installation shows (Date modified, Type and Size), then
/// [`LISTED_AFTER`] and the other choosable columns.
fn first_list() -> Vec<SortColumn> {
    let mut list = with_name(&default_chosen());
    let rest = LISTED_AFTER.into_iter().chain(SortColumn::CHOOSABLE);
    for column in rest {
        if !list.contains(&column) {
            list.push(column);
        }
    }
    list
}

/// `chosen` with Name written out: first, unless `chosen` places it.
fn with_name(chosen: &[SortColumn]) -> Vec<SortColumn> {
    let mut columns = chosen.to_vec();
    if !columns.contains(&SortColumn::Name) {
        columns.insert(0, SortColumn::Name);
    }
    columns
}

/// `list` made whole: its columns the user can list (Name and the
/// choosable ones), each once, with each column of [`first_list`] it
/// lacks right after the nearest column before it there that `list` has,
/// or first when none does.
fn whole_list(list: &[SortColumn]) -> Vec<SortColumn> {
    let mut whole: Vec<SortColumn> = Vec::new();
    for column in list.iter().filter(|column| listable(**column)) {
        if !whole.contains(column) {
            whole.push(*column);
        }
    }
    let first = first_list();
    for (index, column) in first.iter().enumerate() {
        if whole.contains(column) {
            continue;
        }
        whole.insert(place_after_nearest(&first, index, &whole), *column);
    }
    whole
}

/// Where in `placed` the column at `index` of `order` goes: right after
/// the nearest column before it in `order` that `placed` has, or first
/// when none does.
fn place_after_nearest(order: &[SortColumn], index: usize, placed: &[SortColumn]) -> usize {
    let before = order[..index]
        .iter()
        .rev()
        .find_map(|earlier| placed.iter().position(|column| column == earlier));
    before.map_or(0, |at| at + 1)
}

/// The view's list of every column (see [`DetailsView::column_list`])
/// once `shown` (Name written out) shows: the places `list` gives the
/// shown columns take them in their new order, and every other column
/// keeps its place. Hiding a column leaves the list as it was; moving one
/// moves it in the list.
fn listed_as_shown(list: &[SortColumn], shown: &[SortColumn]) -> Vec<SortColumn> {
    let mut list = whole_list(list);
    let shown: Vec<SortColumn> = shown
        .iter()
        .copied()
        .filter(|column| list.contains(column))
        .collect();
    let places: Vec<usize> = (0..list.len()).filter(|at| shown.contains(&list[*at])).collect();
    for (at, column) in places.into_iter().zip(shown) {
        list[at] = column;
    }
    list
}

/// `chosen` with `column` shown again where `list`, the view's list of
/// every column ([`DetailsView::column_list`]), puts it: right after the
/// nearest column before it there that shows, Name included, or first,
/// before Name, when none does.
pub(crate) fn shown_in_list(
    chosen: &[SortColumn],
    column: SortColumn,
    list: &[SortColumn],
) -> Vec<SortColumn> {
    let list = whole_list(list);
    let mut shown = with_name(chosen);
    let at = match list.iter().position(|listed| *listed == column) {
        None => shown.len(),
        Some(index) => place_after_nearest(&list, index, &shown),
    };
    shown.insert(at, column);
    without_leading_name(shown)
}

/// The columns of a saved list of every column, by their `keys`.
fn list_from_keys(keys: &[String]) -> Vec<SortColumn> {
    keys.iter().filter_map(|key| SortColumn::from_key(key)).collect()
}

/// Every column in the order the view lays them out: Name (first unless
/// `chosen` places it) with the listings' own columns after it, the
/// `chosen` ones, then the hidden ones.
fn column_layout(chosen: &[SortColumn]) -> Vec<SortColumn> {
    let mut layout = Vec::new();
    if !chosen.contains(&SortColumn::Name) {
        layout.push(SortColumn::Name);
        layout.extend(FOLLOWING_NAME);
    }
    for column in chosen {
        layout.push(*column);
        if *column == SortColumn::Name {
            layout.extend(FOLLOWING_NAME);
        }
    }
    let rest = SortColumn::ALL
        .into_iter()
        .filter(|column| !layout.contains(column));
    layout.extend(rest.collect::<Vec<_>>());
    layout
}

impl DetailsView {
    /// The columns shown, in their order, Name among them only where
    /// Choose Details moved it down.
    pub(crate) fn chosen_columns(&self) -> Vec<SortColumn> {
        self.imp().chosen.borrow().clone()
    }

    /// Shows the `chosen` columns in that order, after Name unless they
    /// place it, and hides the other choosable ones. A layout handed over
    /// without a list of every column, unlike the one shown, lists the
    /// other columns in their first order ([`Self::column_list`]).
    #[cfg_attr(not(test), expect(dead_code, reason = "the tests hand layouts over"))]
    pub(crate) fn show_chosen_columns(&self, chosen: Vec<SortColumn>) {
        let chosen = without_leading_name(chosen);
        if *self.imp().chosen.borrow() == chosen {
            return;
        }
        self.imp().column_list.borrow_mut().clear();
        self.lay_out_chosen(chosen);
    }

    /// Shows a saved layout: the `columns` keys, as
    /// [`Self::show_chosen_columns`] does, with the saved list of every
    /// column, `list` (keys too), or, for a layout saved without one, the
    /// first list with the shown columns in their order.
    pub(crate) fn show_saved_columns(&self, columns: &[String], list: Option<&[String]>) {
        let chosen = chosen_from_keys(columns);
        self.imp()
            .column_list
            .replace(list.map(list_from_keys).unwrap_or_default());
        if *self.imp().chosen.borrow() != chosen {
            self.lay_out_chosen(chosen);
        }
    }

    /// The list of every column to save with the shown ones, as keys:
    /// `None` while it is the first list with the shown columns in their
    /// order, as a layout saved without one reads.
    pub(crate) fn column_list_to_save(&self) -> Option<Vec<String>> {
        let list = self.column_list();
        let first = listed_as_shown(&[], &with_name(&self.imp().chosen.borrow()));
        (list != first).then(|| keys_of(&list))
    }

    /// Shows the `chosen` columns as [`Self::show_chosen_columns`] does,
    /// as the user chose them in the titles' menu or Choose Details: the
    /// list of every column ([`Self::column_list`]) takes the shown ones
    /// in their new order, and the others keep their places, so the
    /// titles' menu shows a column hidden there again.
    pub(crate) fn choose_columns(&self, chosen: Vec<SortColumn>) {
        let chosen = without_leading_name(chosen);
        let list = listed_as_shown(&self.column_list(), &with_name(&chosen));
        self.imp().column_list.replace(list);
        if *self.imp().chosen.borrow() != chosen {
            self.lay_out_chosen(chosen);
        }
    }

    /// Every column the user can show, Name included, in the view's
    /// order, as Windows File Explorer keeps one list for a folder: the
    /// shown columns in their order, and each hidden one where it was
    /// when it was hidden, or, never shown, where the first list
    /// ([`first_list`]) puts it.
    pub(crate) fn column_list(&self) -> Vec<SortColumn> {
        let shown = with_name(&self.imp().chosen.borrow());
        listed_as_shown(&self.imp().column_list.borrow(), &shown)
    }

    /// Keeps `chosen` and shows the columns for it.
    fn lay_out_chosen(&self, chosen: Vec<SortColumn>) {
        self.arrange_columns_as(chosen);
        self.show_fitting_columns();
    }

    /// Shows the chosen columns again after which columns a listing has
    /// changed, as the Tags column does with Settings' "Colour tags".
    pub(crate) fn show_listed_columns(&self) {
        self.arrange_columns();
        self.show_fitting_columns();
    }

    /// Calls `on_chosen` with the shown columns' new order after the user
    /// dragged a title.
    pub(crate) fn connect_columns_chosen(
        &self,
        on_chosen: impl Fn(Vec<SortColumn>) + 'static,
    ) -> glib::SignalHandlerId {
        self.connect_closure(
            COLUMNS_CHOSEN,
            false,
            glib::closure_local!(move |view: DetailsView| on_chosen(view.chosen_columns())),
        )
    }

    /// The columns in the order the view lays them out now.
    pub(crate) fn column_order(&self) -> Vec<SortColumn> {
        let columns = self.column_view().columns();
        let ids = columns.iter::<gtk::ColumnViewColumn>().filter_map(Result::ok);
        ids.filter_map(|column| SortColumn::from_key(&column.id()?))
            .collect()
    }

    /// Puts the columns in the order of [`column_layout`].
    pub(super) fn arrange_columns(&self) {
        let imp = self.imp();
        let was_arranging = imp.arranging.replace(true);
        let layout = column_layout(&imp.chosen.borrow());
        for (position, column) in (0_u32..).zip(layout) {
            let Some(view_column) = self.column(column) else {
                continue;
            };
            let current = self.column_order().iter().position(|shown| *shown == column);
            if current != Some(position as usize) {
                self.column_view().insert_column(position, &view_column);
            }
        }
        imp.arranging.set(was_arranging);
    }

    /// Follows the user dragging titles: the new order of the chosen
    /// columns is kept and reported, and Name returns to the front.
    pub(super) fn follow_column_drags(&self) {
        let columns = self.column_view().columns();
        columns.connect_items_changed(glib::clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _, _| {
                if view.imp().arranging.get() {
                    return;
                }
                // GTK moves a column by removing and inserting it: the
                // order is read once both happened.
                glib::idle_add_local_once(glib::clone!(
                    #[weak]
                    view,
                    move || view.column_dragged()
                ));
            }
        ));
    }

    /// A title was dragged: keeps the chosen columns in their new order.
    /// A Name Choose Details placed keeps its place among them.
    fn column_dragged(&self) {
        let chosen = self.chosen_columns();
        let order = self.column_order();
        let dragged: Vec<SortColumn> = order
            .into_iter()
            .filter(|column| chosen.contains(column))
            .collect();
        let dragged = without_leading_name(dragged);
        // The dragged order stays in the list, unlike Windows' drag,
        // which a hidden column's coming back undoes (ui-spec §1.2).
        let list = listed_as_shown(&self.column_list(), &with_name(&dragged));
        self.imp().column_list.replace(list);
        self.arrange_columns_as(dragged.clone());
        if dragged != chosen {
            self.emit_by_name::<()>(COLUMNS_CHOSEN, &[]);
        }
    }

    /// Keeps `chosen` and lays the columns out for it.
    fn arrange_columns_as(&self, chosen: Vec<SortColumn>) {
        self.imp().chosen.replace(chosen);
        self.arrange_columns();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder_view::cells::CellOwners;
    use crate::folder_view::model::FolderModel;

    /// `list` with only the `columns` in it.
    fn only(list: &[SortColumn], columns: &[SortColumn]) -> Vec<SortColumn> {
        list.iter()
            .copied()
            .filter(|column| columns.contains(column))
            .collect()
    }

    /// The view's list of every column starts as Windows' Choose Details
    /// list, the shown columns first; showing columns in a new order
    /// moves them in it and leaves the hidden ones where they were; a
    /// column shown again goes right after the nearest column before it
    /// in the list that shows, or first, before Name.
    ///
    /// parity: VIEW-033
    #[test]
    fn a_hidden_column_is_remembered_where_it_was() {
        use SortColumn::{Created, Extension, Modified, Name, Owner, Permissions, Size, Tags, Type};
        let first = [
            Name,
            Modified,
            Type,
            Size,
            Created,
            Extension,
            Owner,
            Permissions,
            Tags,
        ];
        let mut expected = with_name(&default_chosen());
        let rest: Vec<SortColumn> = first
            .into_iter()
            .filter(|column| !expected.contains(column))
            .collect();
        expected.extend(rest);
        assert_eq!(first_list(), expected);
        assert_eq!(whole_list(&[]), first_list());
        assert_eq!(
            only(&whole_list(&first[..8]), &first),
            first,
            "a column a saved list lacks goes in after the one before it"
        );

        let moved = listed_as_shown(&first, &[Name, Size, Modified, Type]);
        assert_eq!(
            only(&moved, &first),
            [
                Name,
                Size,
                Modified,
                Type,
                Created,
                Extension,
                Owner,
                Permissions,
                Tags
            ]
        );
        assert_eq!(
            only(&listed_as_shown(&first, &[Name, Type, Size]), &first),
            first,
            "hiding keeps the list"
        );
        assert_eq!(
            only(&listed_as_shown(&first, &[Name, Size, Type]), &first[..4]),
            [Name, Modified, Size, Type],
            "a hidden column keeps its place while the others move"
        );

        assert_eq!(shown_in_list(&[Size], Type, &first), [Type, Size]);
        assert_eq!(shown_in_list(&[Size], Created, &first), [Size, Created]);
        let list = [Size, Name, Modified, Type];
        assert_eq!(
            shown_in_list(&[Modified], Size, &list),
            [Size, Name, Modified],
            "first, before Name"
        );
    }

    /// The view keeps one list of every column while it keeps its layout,
    /// saves it when it is not the first list with the shown columns in
    /// their order, and shows a saved one again, as after a restart; a
    /// layout saved without one, as by older releases, lists the other
    /// columns in their first order.
    ///
    /// parity: VIEW-033
    #[gtk::test]
    fn the_view_remembers_where_the_user_hid_a_column() {
        use SortColumn::{Created, Modified, Name, Size, Type};
        let view = DetailsView::new(&FolderModel::new(), &CellOwners::new());
        assert_eq!(view.column_list(), first_list());
        assert_eq!(view.column_list_to_save(), None);
        view.show_chosen_columns(vec![Size, Modified, Type]);
        view.choose_columns(vec![Size, Type]);
        let five = [Name, Size, Modified, Type, Created];
        assert_eq!(only(&view.column_list(), &five), five);
        let saved = view.column_list_to_save().expect("a list unlike the first");
        assert_eq!(only(&list_from_keys(&saved), &five), five);

        let keys = ["size".to_owned(), "type".to_owned()];
        let restarted = DetailsView::new(&FolderModel::new(), &CellOwners::new());
        restarted.show_saved_columns(&keys, Some(&saved));
        assert_eq!(restarted.chosen_columns(), [Size, Type]);
        assert_eq!(restarted.column_list(), view.column_list());
        restarted.show_saved_columns(&keys, None);
        let four = [Name, Modified, Size, Type];
        assert_eq!(
            only(&restarted.column_list(), &four),
            four,
            "saved without a list"
        );

        view.show_chosen_columns(vec![Type, Size]);
        assert_eq!(
            only(&view.column_list(), &four),
            [Name, Modified, Type, Size],
            "another layout"
        );
    }

    /// A new view lays its columns out with the listings' own after Name:
    /// in the Recycle Bin, Original location and Date deleted come before
    /// Date modified, as in Windows 11, not in the order they were made.
    ///
    /// parity: VIEW-062
    #[gtk::test]
    fn a_new_view_puts_the_listings_own_columns_after_name() {
        let view = DetailsView::new(&FolderModel::new(), &CellOwners::new());

        assert_eq!(
            view.column_order()[..6],
            [
                SortColumn::Name,
                SortColumn::FolderPath,
                SortColumn::OriginalLocation,
                SortColumn::Deleted,
                SortColumn::Modified,
                SortColumn::Type,
            ]
        );
    }

    /// A dragged column keeps its new place, Name stays first, and the
    /// view reports the new order.
    ///
    /// parity: VIEW-034
    #[gtk::test]
    fn dragged_columns_keep_their_order_behind_name() {
        let view = DetailsView::new(&FolderModel::new(), &CellOwners::new());
        let reported = std::rc::Rc::new(std::cell::RefCell::new(None));
        let sink = std::rc::Rc::clone(&reported);
        view.connect_columns_chosen(move |chosen| {
            sink.replace(Some(chosen));
        });
        let size = view.column(SortColumn::Size).expect("a Size column");

        // As GTK does when a title is dropped at the front.
        view.column_view().insert_column(0, &size);
        crate::test_support::harness::wait_until("the drag to be read", || reported.borrow().is_some());

        let expected = [SortColumn::Size, SortColumn::Modified, SortColumn::Type];
        assert_eq!(reported.borrow().as_deref(), Some(&expected[..]));
        assert_eq!(
            view.column_order()[..5],
            [
                SortColumn::Name,
                SortColumn::FolderPath,
                SortColumn::OriginalLocation,
                SortColumn::Deleted,
                SortColumn::Size
            ]
        );
    }

    /// A drag moves the column in the view's list of every column, so a
    /// column hidden after it shows again in the dragged order rather
    /// than Choose Details' first one, unlike Windows (the owner's
    /// decision, 2026-12-20; ui-spec §1.2).
    ///
    /// parity: VIEW-033, VIEW-034
    #[gtk::test]
    fn a_column_hidden_after_a_drag_comes_back_in_the_dragged_order() {
        let view = DetailsView::new(&FolderModel::new(), &CellOwners::new());
        let reported = std::rc::Rc::new(std::cell::Cell::new(false));
        let sink = std::rc::Rc::clone(&reported);
        view.connect_columns_chosen(move |_| sink.set(true));
        let size = view.column(SortColumn::Size).expect("a Size column");
        view.column_view().insert_column(0, &size);
        crate::test_support::harness::wait_until("the drag to be read", || reported.get());
        let dragged = view.chosen_columns();
        assert_eq!(dragged.first(), Some(&SortColumn::Size));

        let mut hidden = dragged.clone();
        hidden.retain(|column| *column != SortColumn::Modified);
        view.choose_columns(hidden);
        let shown = shown_in_list(&view.chosen_columns(), SortColumn::Modified, &view.column_list());
        view.choose_columns(shown);
        assert_eq!(view.chosen_columns(), dragged);
    }
}
