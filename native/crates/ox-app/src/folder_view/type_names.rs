// SPDX-License-Identifier: AGPL-3.0-only
//! How the lists name file types (VIEW-087): Settings > "Type names".
//!
//! Every list asks its items ([`crate::folder_view::item::FileItem::type_name`]):
//! the Type column, Tiles and Content, the infotips, what a screen reader
//! hears of a row, and sorting and grouping by Type. Properties, the
//! Details pane, Quick preview and the dialogs about one file show the full
//! name, which the entry keeps.

use std::cell::Cell;

use ox_core::settings::TypeNames;

thread_local! {
    static SHOWN: Cell<TypeNames> = const { Cell::new(TypeNames::Short) };
}

/// Names types as `names` from now on; a list on screen follows with
/// [`crate::folder_view::model::FolderModel::follow_type_names`].
pub(crate) fn follow(names: TypeNames) {
    SHOWN.set(names);
}

/// How the lists name types now.
pub(crate) fn shown() -> TypeNames {
    SHOWN.get()
}
