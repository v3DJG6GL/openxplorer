// SPDX-License-Identifier: AGPL-3.0-only
//! Settings > Files & folders > "Type names" (VIEW-087) in a real window:
//! the lists follow it at once, and Properties and the Details pane keep
//! the full names.

use gtk::prelude::*;
use ox_core::settings::{PreferencesUpdate, TypeNames};

use super::view_styles::change_preferences;
use crate::folder_view::cells::RowTooltip;
use crate::folder_view::item::FileItem;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{
    descendants, shown_texts, wait_for_frames, wait_until, Fixture, TestWindow,
};

const FULL_GZIP: &str = "Tar Archive (gzip-compressed)";
const FULL_XZ: &str = "Tar Archive (XZ-compressed)";

/// A folder of two tar archives and two documents.
fn archives_and_documents() -> Fixture {
    let fixture = Fixture::empty();
    for name in ["Album.tar.gz", "Backup.tar.xz", "Letter.docx", "Notes.txt"] {
        fixture.write(name);
    }
    fixture
}

fn name_types(test: &TestWindow, names: TypeNames) {
    change_preferences(
        test,
        &PreferencesUpdate {
            type_names: Some(names),
            ..PreferencesUpdate::default()
        },
    );
}

/// The Type column's texts, top to bottom.
fn types(test: &TestWindow) -> Vec<String> {
    test.window
        .folder_pane()
        .details()
        .cell_texts(SortColumn::Type, 10)
}

fn sorted(mut texts: Vec<String>) -> Vec<String> {
    texts.sort();
    texts
}

/// The items listed, top to bottom.
fn items(test: &TestWindow) -> Vec<FileItem> {
    test.window
        .folder_pane()
        .model()
        .sorted()
        .with_items(<[FileItem]>::to_vec)
}

/// The titles of the groups in Details, top to bottom.
fn groups(test: &TestWindow) -> Vec<String> {
    wait_for_frames(&test.window, 3);
    let column_view = test.window.folder_pane().details().column_view().clone();
    let mut titles: Vec<(f32, String)> = descendants::<gtk::Label>(&column_view)
        .into_iter()
        .filter(|label| label.has_css_class("group-title") && label.is_mapped())
        .filter_map(|label| {
            let top = label.compute_bounds(&column_view)?.y();
            Some((top, label.text().to_string()))
        })
        .collect();
    titles.sort_by(|a, b| a.0.total_cmp(&b.0));
    titles.into_iter().map(|(_, title)| title).collect()
}

/// The lists say "Tar Archive" and "Word Document" by default; Windows'
/// names show at once in the Type column, the row a screen reader hears
/// and the infotip, with the same items, so nothing was listed again.
/// Short names come back as fast.
///
/// parity: VIEW-087
#[gtk::test]
fn the_type_names_change_in_an_open_folder() {
    let fixture = archives_and_documents();
    let test = TestWindow::open(&fixture.uri());
    let short = ["Tar Archive", "Tar Archive", "Word Document", "Text Document"];
    let full = [FULL_GZIP, FULL_XZ, "Microsoft Word Document", "Text Document"];
    let listed = items(&test);
    let described = || {
        let details = test.window.folder_pane().details();
        let rows = details.bound_row_descriptions();
        let album = rows
            .into_iter()
            .find(|(name, _)| name.as_deref() == Some("Album.tar.gz"));
        album.expect("the archive's row").1
    };
    let tooltip = || RowTooltip::Name.text(&listed[0]).expect("an infotip");
    let shows = |expected: [&str; 4]| {
        assert_eq!(types(&test), expected);
        assert!(
            described().contains(&format!("Type: {}", expected[0])),
            "{}",
            described()
        );
        assert!(
            tooltip()
                .lines()
                .any(|line| line == format!("Type: {}", expected[0])),
            "{}",
            tooltip()
        );
        let cells: Vec<String> = shown_texts(test.window.folder_pane().details().column_view())
            .into_iter()
            .filter(|(cell, text)| {
                cell.is_mapped() && (text.contains("Archive") || text.contains("Document"))
            })
            .map(|(_, text)| text)
            .collect();
        assert_eq!(
            sorted(cells),
            sorted(expected.map(str::to_owned).to_vec()),
            "the cells drawn"
        );
    };

    wait_for_frames(&test.window, 3);
    shows(short);
    name_types(&test, TypeNames::Windows);
    wait_until("Windows' names", || types(&test) == full);
    wait_for_frames(&test.window, 3);
    shows(full);
    name_types(&test, TypeNames::Short);
    wait_until("short names again", || types(&test) == short);
    wait_for_frames(&test.window, 3);
    shows(short);
    assert_eq!(items(&test), listed, "the folder was not listed again");
}

/// Grouped by type, every tar archive is in one group; Windows' names part
/// them at once, and the headings follow both ways, also when the list is
/// grouped by its sort key.
///
/// parity: VIEW-087, VIEW-022
#[gtk::test]
fn tar_archives_are_one_group_by_their_short_name() {
    let fixture = archives_and_documents();
    let test = TestWindow::open(&fixture.uri());
    let short = ["Tar Archive", "Text Document", "Word Document"];
    let full = ["Microsoft Word Document", FULL_GZIP, FULL_XZ, "Text Document"];
    test.activate("group-by", Some("type"));
    assert_eq!(groups(&test), short);
    let listed = items(&test).len();

    name_types(&test, TypeNames::Windows);
    wait_until("Windows' groups", || groups(&test) == full);
    name_types(&test, TypeNames::Short);
    wait_until("the short groups", || groups(&test) == short);
    assert_eq!(items(&test).len(), listed);
}

/// Sorted by Type, the archives are together and go by name; Windows'
/// names sort the folder again at once.
///
/// parity: VIEW-087, VIEW-015
#[gtk::test]
fn sorting_by_type_uses_the_names_shown() {
    let fixture = archives_and_documents();
    let test = TestWindow::open(&fixture.uri());
    test.activate("sort", Some("type"));
    let names = || -> Vec<String> {
        items(&test)
            .iter()
            .map(|item| item.entry().name.clone())
            .collect()
    };
    let short = ["Album.tar.gz", "Backup.tar.xz", "Notes.txt", "Letter.docx"];
    wait_until("the short order", || names() == short);
    name_types(&test, TypeNames::Windows);
    let full = ["Letter.docx", "Album.tar.gz", "Backup.tar.xz", "Notes.txt"];
    wait_until("Windows' order", || names() == full);
    // A file that arrives now takes its place by the name shown.
    fixture.write("Draft.docx");
    wait_until("the new file among the documents", || {
        names().first().is_some_and(|name| name == "Draft.docx") && names().len() == 5
    });
}

/// Tiles write the short name under the file's and tell a screen reader,
/// and follow the setting.
///
/// parity: VIEW-087, VIEW-071
#[gtk::test]
fn tiles_follow_the_type_names() {
    use crate::folder_view::cells::FileCell;

    let fixture = archives_and_documents();
    let test = TestWindow::open(&fixture.uri());
    test.activate("view", Some("tiles"));
    let kind = || {
        let view = test.window.folder_pane().view_widget();
        let cell = descendants::<FileCell>(&view)
            .into_iter()
            .find(|cell| cell.name() == "Album.tar")?;
        Some(cell.shown_item_lines()?.kind)
    };
    wait_until("the short name", || kind().as_deref() == Some("Tar Archive"));
    name_types(&test, TypeNames::Windows);
    wait_until("Windows' name", || kind().as_deref() == Some(FULL_GZIP));
}

/// The Details pane and Properties say how the archive is packed whatever
/// the lists call it.
///
/// parity: VIEW-087, PROP-009
#[gtk::test]
fn the_details_pane_and_properties_keep_the_full_name() {
    let fixture = archives_and_documents();
    let test = TestWindow::open(&fixture.uri());
    if !test.window.details_pane().is_visible() {
        test.activate("details-pane", None);
    }
    test.select_named("Album.tar.gz");
    let shows_full = |widget: &gtk::Widget| {
        descendants::<gtk::Label>(widget)
            .iter()
            .any(|label| label.text().contains(FULL_GZIP))
    };
    let pane = test.window.details_pane().clone().upcast::<gtk::Widget>();
    wait_until("the full name in the pane", || shows_full(&pane));
    assert_eq!(types(&test)[0], "Tar Archive");

    test.activate("properties", None);
    let properties = test.wait_for_properties("Album.tar Properties");
    wait_until("the full name in Properties", || {
        shows_full(properties.upcast_ref())
    });
}
