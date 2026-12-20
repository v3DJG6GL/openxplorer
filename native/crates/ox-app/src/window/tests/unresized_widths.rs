// SPDX-License-Identifier: AGPL-3.0-only
//! Settings › Files & folders › Folder views › "Column widths in folders
//! you haven't resized" (VIEW-076): Fit window, the default, fills the
//! pane without scrolling sideways and shares it out again as the window
//! changes size, without measuring again; a width the user changes stops
//! it for the folder and is saved, while sorting, moving and hiding
//! columns do not; opening and F5 measure, a change on disk does not;
//! Fixed gives Windows' default widths and Fit contents the width most
//! texts fit in; "Size All Columns to Fit Window" and Ctrl+Shift+plus on
//! the number pad share the pane out once and save it; Reset Folders
//! makes a folder follow again.
//!
//! The drag comes from a real pointer on check.py's private display.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use ox_core::settings::{PreferencesUpdate, UnresizedColumnWidths};
use serde_json::json;

use super::file_ops_support::press_shortcut;
use crate::folder_view::column_widths;
use crate::folder_view::details::DetailsView;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{application, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::window_action::WindowAction;

/// Where the pointer first looks for the window.
const PROBE: (i32, i32) = (8, 8);

/// A fictional name far longer than every other in the folder.
const LONG_NAME: &str = "An extremely long name for a scanned letter about the example garden \
                         project, kept for the records of the fictional association, final.pdf";

/// A folder of thirty short names and one very long one.
fn fixture() -> Fixture {
    let fixture = Fixture::empty();
    for number in 0..30 {
        fixture.write(&format!("note {number:02}.txt"));
    }
    fixture.write(LONG_NAME);
    fixture
}

/// A window on the fixture, laid out, with the given preferences.
fn open(fixture: &Fixture) -> (TestWindow, DetailsView) {
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1200, 800);
    let details = test.window.folder_pane().details().clone();
    wait_for_frames(&test.window, 3);
    (test, details)
}

/// Whether the list scrolls sideways.
fn scrolls_sideways(details: &DetailsView) -> bool {
    let adjustment = details
        .column_view()
        .hadjustment()
        .expect("the list has a horizontal adjustment");
    adjustment.upper() > adjustment.page_size() + 0.5
}

/// The fixed width of each shown column but Name, in column order.
fn others(details: &DetailsView) -> Vec<(SortColumn, i32)> {
    details
        .column_order()
        .into_iter()
        .filter(|column| *column != SortColumn::Name)
        .filter_map(|column| Some((column, details.column(column)?)))
        .filter(|(_, view_column)| view_column.is_visible())
        .map(|(column, view_column)| (column, view_column.fixed_width()))
        .collect()
}

/// Whether the shown columns of `details` have the Fit-window layout of
/// a pane with room for them all: each but Name between its typical and
/// its widest width, and Name filling the room.
fn is_fitted_to_window(details: &DetailsView) -> bool {
    let name = details.column(SortColumn::Name).expect("a Name column");
    name.expands()
        && others(details).iter().all(|(column, width)| {
            details
                .measured_need(*column)
                .is_some_and(|need| (need.typical..=need.widest).contains(width))
        })
}

/// Chooses `widths` for folders nobody resized, as Settings saves it.
fn choose(test: &TestWindow, widths: UnresizedColumnWidths) {
    test.change_preferences(&PreferencesUpdate {
        unresized_column_widths: Some(widths),
        ..PreferencesUpdate::default()
    });
}

/// Drags the divider at the end of `column`'s title `dx` pixels with the
/// real pointer.
fn drag_divider(pointer: &mut Pointer, details: &DetailsView, column: SortColumn, dx: i32) {
    let header = details.header().expect("column titles");
    let title = details
        .titles_by_column()
        .title(column)
        .cloned()
        .expect("a title");
    let bounds = title.compute_bounds(&header).expect("a laid-out title");
    let at = (
        f64::from(bounds.x() + bounds.width()),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    let on_screen = screen_point(pointer, &header, at, PROBE);
    wait_for(Duration::from_millis(700));
    pointer.move_to(on_screen.0, on_screen.1);
    pointer.press(Button::Primary);
    pointer.move_to(on_screen.0 + dx / 2, on_screen.1);
    pointer.move_to(on_screen.0 + dx, on_screen.1);
    pointer.release(Button::Primary);
}

/// The widths saved for the folder at `uri`, if any.
fn saved_widths(test: &TestWindow, uri: &str) -> Option<ox_core::settings::ColumnWidths> {
    test.context
        .settings_data()
        .preferences
        .view_for(uri)
        .column_widths
        .filter(|widths| !widths.is_empty())
}

/// By default a folder nobody resized fits the window: each column but
/// Name as wide as most of its texts, Name the room left, and the list
/// does not scroll sideways, though one name is far longer than the
/// pane. Nothing is saved for the folder.
///
/// parity: VIEW-076
#[gtk::test]
fn fit_window_fills_the_pane_without_scrolling_sideways() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    assert_eq!(details.unresized_widths(), UnresizedColumnWidths::FitWindow);
    assert!(details.follows_unresized_widths());
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    wait_for_frames(&test.window, 3);
    assert!(!scrolls_sideways(&details), "the list fits the pane");
    let name = details.measured_need(SortColumn::Name).expect("Name measured");
    let long = column_widths::fixed_width(
        SortColumn::Name,
        Some(column_widths::fitted_width(
            SortColumn::Name,
            details.widest_content(SortColumn::Name),
        )),
    );
    assert!(
        name.wanted + 200 < long,
        "the one long name does not set Name's width: {} against {long}",
        name.wanted
    );
    assert_eq!(saved_widths(&test, &fixture.uri()), None);
}

/// A window that gets narrower or wider shares the measured widths out
/// again without measuring the columns again, and still does not scroll
/// sideways.
///
/// parity: VIEW-076
#[gtk::test]
fn a_resized_window_shares_the_widths_out_again_without_measuring() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let passes = details.measure_passes();
    let wide = details.column_view().width();

    test.window.set_default_size(900, 800);
    wait_until("the pane to narrow", || {
        details.column_view().width() < wide - 200
    });
    wait_for_frames(&test.window, 3);
    wait_until("the columns to fit the narrower window", || {
        !scrolls_sideways(&details)
            && details
                .column(SortColumn::Name)
                .is_some_and(|name| name.expands())
    });

    test.window.set_default_size(1200, 800);
    wait_until("the pane to widen", || details.column_view().width() >= wide);
    wait_until("the columns to fit the window again", || {
        is_fitted_to_window(&details)
    });
    wait_for_frames(&test.window, 3);
    assert!(!scrolls_sideways(&details));
    assert_eq!(details.measure_passes(), passes, "nothing was measured again");
}

/// A drag on a divider is the user's width: the folder stops following
/// and keeps it, saved for the folder, and a resized window leaves it.
///
/// parity: VIEW-076, VIEW-028
#[gtk::test]
fn a_dragged_divider_stops_following_and_is_saved() {
    let fixture = fixture();
    let mut pointer = Pointer::connect();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let before = modified.fixed_width();

    drag_divider(&mut pointer, &details, SortColumn::Modified, 40);

    wait_until("the drag to widen Date modified", || {
        (modified.fixed_width() - (before + 40)).abs() <= 1
    });
    wait_until("the folder to stop following", || {
        !details.follows_unresized_widths()
    });
    wait_until("the widths to be saved for the folder", || {
        saved_widths(&test, &fixture.uri()).is_some_and(|widths| {
            widths
                .modified
                .is_some_and(|width| (i64::from(width) - i64::from(before + 40)).abs() <= 1)
        })
    });
    let dragged = modified.fixed_width();
    test.window.set_default_size(900, 800);
    wait_for_frames(&test.window, 6);
    assert_eq!(modified.fixed_width(), dragged, "the user's width stays");
    pointer.move_to(720, 500);
}

/// Sorting, moving a column and hiding one are no width changes: the
/// folder keeps following, saves no widths, and the columns shown share
/// the pane out again.
///
/// parity: VIEW-076
#[gtk::test]
fn sorting_moving_and_hiding_columns_keep_following() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));

    test.activate("sort", Some("size"));
    let place_of = |column| details.column_order().iter().position(|shown| *shown == column);
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let type_place = place_of(SortColumn::Type).expect("a Type column");
    details
        .column_view()
        .insert_column(u32::try_from(type_place).expect("a small place"), &modified);
    wait_until("Date modified to follow Type", || {
        place_of(SortColumn::Modified) > place_of(SortColumn::Type)
    });
    test.activate("details-column", Some("type"));
    let kind = details.column(SortColumn::Type).expect("a Type column");
    wait_until("Type to hide", || !kind.is_visible());
    wait_for(Duration::from_millis(700));
    wait_for_frames(&test.window, 3);

    assert!(details.follows_unresized_widths());
    wait_until("the columns shown to fit the window", || {
        is_fitted_to_window(&details)
    });
    assert!(!scrolls_sideways(&details));
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "no widths saved");
    let style = test.context.settings_data().preferences.view_for(&fixture.uri());
    assert_eq!(style.sort, "size", "the sort was saved");
}

/// F5 measures the columns again; a listing after a change on disk does
/// not.
///
/// parity: VIEW-076
#[gtk::test]
fn f5_measures_again_and_a_change_on_disk_does_not() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let passes = details.measure_passes();

    fixture.write("added later.txt");
    wait_until("the change on disk to be listed", || {
        test.names().iter().any(|name| name.starts_with("added later"))
    });
    test.wait_for_listing("the listing again");
    wait_for_frames(&test.window, 3);
    assert_eq!(
        details.measure_passes(),
        passes,
        "a change on disk measures nothing"
    );

    test.activate("refresh", None);
    test.wait_for_listing("the refresh");
    wait_until("F5 to measure again", || details.measure_passes() > passes);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
}

/// Fixed gives every column its default width, Name Windows' 256 pixels,
/// as Windows does; Fit contents gives each the width most of its texts
/// fit in, Name too, so the one long name does not widen Name.
///
/// parity: VIEW-076
#[gtk::test]
fn fixed_gives_the_defaults_and_fit_contents_most_texts_widths() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    let scale = test.window.skin().text_size().scale();
    let name = details.column(SortColumn::Name).expect("a Name column");
    let kind = details.column(SortColumn::Type).expect("a Type column");

    choose(&test, UnresizedColumnWidths::Fixed);
    wait_until("Name at Windows' width", || {
        name.fixed_width()
            == column_widths::fixed_width(
                SortColumn::Name,
                Some(column_widths::scaled_width(
                    column_widths::WINDOWS_NAME_WIDTH,
                    scale,
                )),
            )
    });
    assert!(!name.expands());
    assert_eq!(
        kind.fixed_width(),
        column_widths::fixed_width(
            SortColumn::Type,
            column_widths::scaled_default_width(SortColumn::Type, scale)
        )
    );

    choose(&test, UnresizedColumnWidths::FitContents);
    wait_until("Name to be measured", || {
        details.measured_need(SortColumn::Name).is_some()
    });
    let name_need = details.measured_need(SortColumn::Name).expect("Name measured");
    wait_until("Name as wide as most names", || {
        name.fixed_width() == name_need.wanted
    });
    assert!(!name.expands());
    let type_need = details.measured_need(SortColumn::Type).expect("Type measured");
    assert_eq!(kind.fixed_width(), type_need.wanted);
    assert!(details.follows_unresized_widths());
    assert_eq!(saved_widths(&test, &fixture.uri()), None);
}

/// "Size All Columns to Fit Window" is the app's own item of the titles'
/// menu, after "Size All Columns to Fit", while Settings show more items
/// in the Sort and column menus; Pure Windows mode leaves it out and
/// gives folders nobody resized Windows' fixed widths. Ctrl+Shift+plus
/// on the number pad runs it, one of the app's extra keys.
///
/// parity: VIEW-076, CMD-032
#[gtk::test]
fn the_fit_window_item_is_the_apps_own_and_has_ctrl_shift_keypad_plus() {
    let app = application();
    assert_eq!(
        app.accels_for_action(&WindowAction::FitColumnsToWindow.detailed_name()),
        ["<Shift><Control>KP_Add"]
    );
    let runs: Vec<String> = app
        .actions_for_accel("<Primary><Shift>KP_Add")
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(runs, ["win.fit-columns-to-window"]);
    assert_eq!(
        app.accels_for_action(&WindowAction::FitAllColumns.detailed_name()),
        ["<Control>KP_Add"],
        "Ctrl+plus on the number pad stays Windows' Size All Columns to Fit"
    );

    let fixture = fixture();
    let (test, details) = open(&fixture);
    let header = details.header().expect("column titles");
    let labels = |test: &TestWindow| {
        let menu = test.window.show_column_menu(&header, 20.0, 4.0);
        let labels: Vec<String> = menu.items().iter().map(|item| item.label.clone()).collect();
        menu.popdown();
        labels
    };
    assert_eq!(
        labels(&test)[..3],
        [
            "Size Column to Fit",
            "Size All Columns to Fit",
            "Size All Columns to Fit Window"
        ]
    );

    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    assert!(!labels(&test)
        .iter()
        .any(|label| label == "Size All Columns to Fit Window"));
    assert_eq!(details.unresized_widths(), UnresizedColumnWidths::Fixed);
    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_off(&preferences));
    assert_eq!(details.unresized_widths(), UnresizedColumnWidths::FitWindow);
    test.change_preferences(&PreferencesUpdate {
        more_sort_and_column_items: Some(false),
        ..PreferencesUpdate::default()
    });
    assert!(!labels(&test)
        .iter()
        .any(|label| label == "Size All Columns to Fit Window"));
}

/// In a folder the user resized, Ctrl+Shift+plus on the number pad
/// shares the pane out as Fit window does, at once, and saves the widths
/// for the folder, as any width change of the user's; the folder keeps
/// them.
///
/// parity: VIEW-076
#[gtk::test]
fn ctrl_shift_keypad_plus_fits_the_columns_to_the_window_and_saves_them() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    test.activate("fit-all-columns", None);
    wait_until("Size All Columns to Fit to be saved", || {
        !details.follows_unresized_widths() && saved_widths(&test, &fixture.uri()).is_some()
    });
    let name = details.column(SortColumn::Name).expect("a Name column");
    assert!(!name.expands());
    wait_until("the long name to widen the list", || scrolls_sideways(&details));

    press_shortcut(
        &test,
        gdk::Key::KP_Add,
        gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK,
    );

    assert!(is_fitted_to_window(&details), "shared out at once");
    wait_until("the list to fit the pane", || !scrolls_sideways(&details));
    wait_for(Duration::from_millis(700));
    assert!(!details.follows_unresized_widths(), "the folder keeps its widths");
    let saved = saved_widths(&test, &fixture.uri()).expect("widths saved");
    assert_eq!(saved.name, None, "Name fills the room");
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let need = details
        .measured_need(SortColumn::Modified)
        .expect("Date modified measured");
    assert!((need.typical..=need.widest).contains(&modified.fixed_width()));
    assert!(saved.modified.is_some());
}

/// Reset Folders makes a folder the user resized follow the setting
/// again.
///
/// parity: VIEW-076, VIEW-020
#[gtk::test]
fn reset_folders_makes_a_resized_folder_follow_again() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    test.activate("fit-all-columns", None);
    wait_until("the widths to be saved", || {
        !details.follows_unresized_widths() && saved_widths(&test, &fixture.uri()).is_some()
    });

    test.context
        .reset_folder_views(|result| result.expect("Reset Folders saves"));

    wait_until("the folder to follow again", || {
        details.follows_unresized_widths()
    });
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    assert_eq!(saved_widths(&test, &fixture.uri()), None);
}

/// A settings file from before the setting, with Windows' Name width
/// chosen, gives folders nobody resized Windows' fixed widths.
///
/// parity: VIEW-076
#[gtk::test]
fn windows_name_width_chosen_before_keeps_windows_fixed_widths() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    let update =
        PreferencesUpdate::from_json(&json!({"nameColumnWindowsWidth": true})).expect("a preferences object");
    test.change_preferences(&update);
    assert_eq!(details.unresized_widths(), UnresizedColumnWidths::Fixed);
    let name = details.column(SortColumn::Name).expect("a Name column");
    assert!(!name.expands(), "Name at Windows' width");
}

/// A fixture holding twenty notes and a folder "Inner" of five.
fn two_folders() -> Fixture {
    let fixture = Fixture::empty();
    for number in 0..20 {
        fixture.write(&format!("note {number:02}.txt"));
    }
    std::fs::create_dir(fixture.path("Inner")).expect("a folder in the fixture");
    for number in 0..5 {
        std::fs::write(fixture.path("Inner").join(format!("x{number}.txt")), b"x").expect("a file");
    }
    fixture
}

/// A divider dragged just before going back: the drag is saved for the
/// folder it was made in, before the window leaves it, and the folder
/// gone back to still follows the setting and gets no widths.
///
/// parity: VIEW-076, VIEW-028
#[gtk::test]
fn a_drag_just_before_going_back_stays_with_its_folder() {
    let fixture = two_folders();
    let inner = fixture.uri_of("Inner");
    let mut pointer = Pointer::connect();
    let (test, details) = open(&fixture);
    test.window.navigate(&inner).expect("Inner");
    test.wait_for_listing("Inner");
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let before = modified.fixed_width();

    drag_divider(&mut pointer, &details, SortColumn::Modified, 60);
    wait_until("the drag", || (modified.fixed_width() - (before + 60)).abs() <= 1);
    // At once, well within the time a drag takes to settle.
    test.activate("back", None);
    test.wait_for_listing("the folder gone back to");

    wait_for(Duration::from_millis(1_000));
    wait_for_frames(&test.window, 3);
    assert!(
        details.follows_unresized_widths(),
        "the folder gone back to follows"
    );
    assert!(is_fitted_to_window(&details));
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved there");
    let kept = saved_widths(&test, &inner).and_then(|widths| widths.modified);
    assert!(
        kept.is_some_and(|width| (i64::from(width) - i64::from(before + 60)).abs() <= 1),
        "the drag is saved for Inner: {kept:?}"
    );
    pointer.move_to(720, 500);
}

/// A tab shown again in a pane another tab used since (the window keeps
/// a few panes for many tabs) measures its own items again, not the
/// other tab's.
///
/// parity: VIEW-076, TAB-001
#[gtk::test]
fn a_tab_shown_again_in_a_reused_pane_measures_its_own_items() {
    let long = Fixture::empty();
    for number in 0..10 {
        long.write(&format!(
            "a much longer name for a fictional letter, so that Name is wide {number:02}.txt"
        ));
    }
    let shorts: Vec<Fixture> = (0..10)
        .map(|_| {
            let fixture = Fixture::empty();
            fixture.write("a.txt");
            fixture
        })
        .collect();
    let (test, _) = open(&long);
    choose(&test, UnresizedColumnWidths::FitContents);
    let name_width = |test: &TestWindow| {
        test.window
            .folder_pane()
            .details()
            .column(SortColumn::Name)
            .expect("a Name column")
            .fixed_width()
    };
    wait_until("Name to be measured", || {
        test.window
            .folder_pane()
            .details()
            .measured_need(SortColumn::Name)
            .is_some()
    });
    let long_name = name_width(&test);
    let first = test.window.imp().session.borrow().active_id().expect("a tab");
    for fixture in &shorts {
        test.window.add_tab(&fixture.uri()).expect("a short tab");
        test.wait_for_listing("a short tab");
        wait_for_frames(&test.window, 3);
    }
    assert!(name_width(&test) < long_name, "short names, a narrower Name");

    test.window.switch_tab(first);
    wait_until("Name to fit the long names again", || {
        name_width(&test) == long_name
    });
}

/// Search results are measured once found, so the Folder column, which a
/// search shows, fits the folders found.
///
/// parity: VIEW-076, SRCH-001
#[gtk::test]
fn search_results_are_measured_once_found() {
    let fixture = Fixture::empty();
    let deep = "Documents/A rather long folder name for the example/Another long folder name below it";
    std::fs::create_dir_all(fixture.path(deep)).expect("folders in the fixture");
    for number in 0..15 {
        std::fs::write(fixture.path(deep).join(format!("notes {number}.txt")), b"x").expect("a file");
    }
    fixture.write("notes top.txt");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1600, 800);
    let details = test.window.folder_pane().details().clone();
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let passes = details.measure_passes();

    test.search_for("notes");
    wait_until("the results", || test.names().len() == 16);
    wait_until("the results to be measured", || details.measure_passes() > passes);
    wait_until("the Folder column to be measured", || {
        details.measured_need(SortColumn::FolderPath).is_some()
    });
    let folder = details.measured_need(SortColumn::FolderPath).expect("measured");
    let widest = column_widths::fixed_width(
        SortColumn::FolderPath,
        Some(column_widths::fitted_width(
            SortColumn::FolderPath,
            details.widest_content(SortColumn::FolderPath),
        )),
    );
    assert!(
        (folder.widest - widest).abs() <= 2,
        "measured against the folders found: {} against {widest}",
        folder.widest
    );
}

/// At 200% text a folder that follows Fit window is measured again for
/// the larger text. The columns squeeze into the pane, each between its
/// narrowest and its widest text, Name at least its narrowest, without
/// scrolling sideways; in a pane too narrow even for that, the list
/// scrolls sideways only once every column is at its narrowest.
///
/// parity: VIEW-076, ACC-012
#[gtk::test]
fn large_text_measures_again_and_squeezes_before_scrolling() {
    let skin = crate::test_support::harness::skin();
    let _restore = TextSizeBack(skin.clone(), skin.text_size());
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let passes = details.measure_passes();
    let small = details.measured_need(SortColumn::Modified).expect("measured");

    skin.set_text_size(crate::text_size::TextSize::from_percent(200));
    wait_until("the larger text to be measured", || {
        details.measure_passes() > passes
            && details
                .measured_need(SortColumn::Modified)
                .is_some_and(|large| large.wanted > small.wanted)
    });
    // A pane with room for every column's narrowest and Name's, but not
    // for the widths they want.
    let shown_needs: Vec<_> = details
        .column_order()
        .into_iter()
        .filter(|column| {
            details
                .column(*column)
                .is_some_and(|view_column| view_column.is_visible())
        })
        .filter_map(|column| details.measured_need(column))
        .collect();
    let narrowest: i32 = shown_needs.iter().map(|need| need.narrowest).sum();
    let wanted: i32 = shown_needs.iter().map(|need| need.wanted).sum();
    assert!(narrowest < wanted, "the columns can squeeze");
    let target = narrowest.midpoint(wanted);
    let window_width = test.window.width() + target - details.column_view().width();
    test.window.set_default_size(window_width, 800);
    wait_for(Duration::from_millis(1_000));
    wait_for_frames(&test.window, 3);
    let room = details.column_view().width();
    assert!(
        (narrowest..wanted).contains(&room),
        "a pane of {room} for {narrowest} to {wanted} (window {window_width}, now {})",
        test.window.width()
    );
    let squeezed = || {
        others(&details).iter().all(|(column, width)| {
            details
                .measured_need(*column)
                .is_some_and(|need| (need.narrowest..=need.widest).contains(width))
        })
    };
    wait_until("the columns to squeeze into the pane", || {
        squeezed() && !scrolls_sideways(&details)
    });
    let name = details.column(SortColumn::Name).expect("a Name column");
    assert!(name.expands(), "Name takes the room left");
    let name_need = details.measured_need(SortColumn::Name).expect("measured");
    let room = details.column_view().width();
    let others_width: i32 = others(&details).iter().map(|(_, width)| width).sum();
    assert!(
        room - others_width >= name_need.narrowest,
        "Name keeps its narrowest: {} of {room}",
        room - others_width
    );

    let passes = details.measure_passes();
    test.window.set_default_size(700, 700);
    wait_until("the list to scroll sideways", || scrolls_sideways(&details));
    wait_until("every column at its narrowest", || {
        others(&details).iter().all(|(column, width)| {
            details
                .measured_need(*column)
                .is_some_and(|need| need.narrowest == *width)
        })
    });
    assert_eq!(name.fixed_width(), name_need.narrowest, "Name at its narrowest");
    assert_eq!(
        details.measure_passes(),
        passes,
        "a narrower window measures nothing"
    );
}

/// Puts the shared skin's text size back when a test ends, also when it
/// fails.
struct TextSizeBack(crate::theme::Skin, crate::text_size::TextSize);

impl Drop for TextSizeBack {
    fn drop(&mut self) {
        self.0.set_text_size(self.1);
    }
}

/// "Size All Columns to Fit Window" in a pane too narrow for Name's
/// narrowest leaves Name filling the room, with no width of its own
/// saved, so a wider window gives Name the room and leaves no gap.
///
/// parity: VIEW-076
#[gtk::test]
fn fit_window_in_a_narrow_pane_leaves_name_filling_once_wider() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let wide = details.column_view().width();
    test.window.set_default_size(600, 700);
    wait_until("the pane to narrow", || {
        details.column_view().width() < wide - 300
    });
    wait_for_frames(&test.window, 3);

    test.activate("fit-columns-to-window", None);
    let name = details.column(SortColumn::Name).expect("a Name column");
    assert!(name.expands(), "Name fills the room");
    wait_until("the widths to be saved", || {
        !details.follows_unresized_widths() && saved_widths(&test, &fixture.uri()).is_some()
    });
    let saved = saved_widths(&test, &fixture.uri()).expect("widths saved");
    assert_eq!(saved.name, None, "Name has no width of its own");

    test.window.set_default_size(1200, 800);
    let view = details.column_view().clone();
    let titles_end = || {
        let header = details.header().expect("column titles");
        std::iter::successors(header.first_child(), WidgetExt::next_sibling)
            .filter(WidgetExt::is_visible)
            .filter_map(|title| title.compute_bounds(&view))
            .map(|bounds| bounds.x() + bounds.width())
            .fold(0.0_f32, f32::max)
    };
    wait_until("the pane to widen", || view.width() >= wide);
    wait_for(Duration::from_millis(700));
    wait_for_frames(&test.window, 3);
    let room = view.width();
    let end = titles_end();
    assert!(
        (f64::from(end) - f64::from(room)).abs() <= 2.0,
        "the titles end at {end} in a pane of {room}: Name fills it"
    );
    assert!(name.expands());
}

/// A folder shaped like the owner's Documents (2026-12-20), with
/// fictional names: forty folders, whose type is "File folder", and
/// twenty-five files, many of them with long types (OpenDocument
/// Spreadsheet, Tar Archive (gzip-compressed), AppImage Application
/// Bundle, Compressed (zipped) Folder, Windows Installer Package) and
/// sizes up to 8 GB, sparse, so they take no room on the disk.
fn documents_fixture() -> Fixture {
    let fixture = Fixture::empty();
    let folders = [
        "Accounts",
        "Art projects",
        "Backups old",
        "Band rehearsals",
        "Bike tours",
        "Board games",
        "Car",
        "Club newsletter",
        "Cookbook drafts",
        "Courses",
        "Drawings",
        "Example garden",
        "Family tree",
        "Field notes",
        "Garden plans",
        "Holiday 2025",
        "Home network",
        "House",
        "Insurance",
        "Invoices",
        "Letters",
        "Maps",
        "Meeting minutes",
        "Music sheets",
        "Old phone",
        "Photo albums",
        "Plans",
        "Recipes",
        "Scans",
        "School",
        "Space Colony",
        "Strata",
        "test",
        "TESTFOLDER_DESELECTED",
        "tmp",
        "tts-bakeoff-20260920-0355",
        "tts-browser-addon",
        "urban-and-wild.example",
        "VectorCraft Templates",
        "Virtual Machines",
    ];
    for folder in folders {
        std::fs::create_dir(fixture.path(folder)).expect("fixture folder");
    }
    let files: [(&str, u64); 25] = [
        ("sync-client.log", 0),
        ("iframe-panel-config-2026-11-17.json", 0),
        ("windows-runner-setup.md", 0),
        ("desktop-entry.txt", 1_000),
        ("Untitled.odt", 2_000),
        ("Untitled 2.ods", 3_000),
        ("site-config.php", 4_000),
        ("2026.11.08_Router-addressbook.cdb", 5_000),
        ("notes.tar.gz", 7_000),
        ("cloud-old-x86_64.AppImage", 9_000),
        ("2025.12.27-29_migration_example_cluster_storage_plan.ods", 32_000),
        ("sync_0a1b2c3d4e5f.db-shm", 32_000),
        ("server_overview.ods", 35_000),
        ("speech-frontend-overview.pdf", 62_000),
        ("sync_0a1b2c3d4e5f.db-wal", 93_000),
        ("speech-frontend_0.1.130_x64_en-US.msi", 10_256_000),
        ("speech-frontend_0.1.131_x64_en-US.msi", 10_352_000),
        ("photo_archive_example_user__2026-11-18_export.zip", 26_320_000),
        ("share-tutorial-de.mp4", 37_711_000),
        ("theme_example_site.zip", 41_385_000),
        ("GIT.tar.gz", 59_384_000),
        ("cloud-master-9fe6cbb30c4146d5a1b2-x86_64.AppImage", 61_771_000),
        ("sync_0a1b2c3d4e5f.db", 63_668_000),
        ("old_BAK.zip", 5_564_019_000),
        ("2026.11.13_mail_profile_backup.zip", 8_490_653_000),
    ];
    for (name, size) in files {
        let file = std::fs::File::create(fixture.path(name)).expect("fixture file");
        file.set_len(size).expect("a sparse fixture file");
    }
    fixture
}

/// Makes the column view about `room` pixels wide by resizing the
/// window, and gives back how wide it got: the panes beside it share
/// the window's width too.
fn give_room(test: &TestWindow, details: &DetailsView, room: i32) -> i32 {
    for _ in 0..4 {
        if details.column_view().width() == room {
            break;
        }
        let width = test.window.width() + room - details.column_view().width();
        test.window.set_default_size(width, 800);
        wait_for(Duration::from_millis(600));
        wait_for_frames(&test.window, 3);
    }
    details.column_view().width()
}

/// In a folder shaped like the owner's Documents, sorted by size, Name
/// gets room for most of its names before Type grows past the width
/// that shows its folders' "File folder"; Type grows towards its long
/// types only with room left after that, and never past its widest
/// type and padding; Size is as wide as its widest size or its title
/// needs, without room to spare before its figures, so no wide gap
/// stands between Type's texts and the sizes.
///
/// parity: VIEW-076
#[gtk::test]
fn name_gets_most_of_its_names_before_type_grows_in_a_documents_folder() {
    let fixture = documents_fixture();
    let (test, details) = open(&fixture);
    details.sort_by(crate::folder_view::sorting::SortOrder {
        column: SortColumn::Size,
        direction: crate::folder_view::sorting::SortDirection::Ascending,
    });
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let need = |column| details.measured_need(column).expect("measured");
    let (name, modified, kind, size) = (
        need(SortColumn::Name),
        need(SortColumn::Modified),
        need(SortColumn::Type),
        need(SortColumn::Size),
    );
    let folder_type = column_widths::fixed_width(
        SortColumn::Type,
        Some(column_widths::fitted_width(
            SortColumn::Type,
            f64::from(
                details
                    .column_view()
                    .create_pango_layout(Some("File folder"))
                    .pixel_size()
                    .0,
            ),
        )),
    );
    assert!(
        kind.typical <= folder_type.max(kind.narrowest),
        "Type's typical width shows \"File folder\": {kind:?}, {folder_type}"
    );
    assert!(
        kind.typical < kind.wanted,
        "the long types are a minority: {kind:?}"
    );
    let typical = modified.typical + kind.typical + size.typical;
    let width_of = |column| details.column(column).expect("a column").fixed_width();
    let name_width = |room: i32| {
        room - width_of(SortColumn::Modified) - width_of(SortColumn::Type) - width_of(SortColumn::Size)
    };

    // Room for the typical widths and Name's own, and about half of
    // what Type lacks for most of its types.
    let room = give_room(
        &test,
        &details,
        typical + name.wanted + (kind.wanted - kind.typical) / 2,
    );
    assert!(
        (typical + name.wanted + 10..typical + name.wanted + kind.wanted - kind.typical).contains(&room),
        "a pane of {room}"
    );
    wait_until("the columns to share the pane out again", || {
        width_of(SortColumn::Type) > kind.typical
    });
    assert!(!scrolls_sideways(&details));
    assert_eq!(name_width(room), name.wanted, "Name shows most names");
    assert!(
        width_of(SortColumn::Type) < kind.wanted,
        "Type grows only with the room left"
    );

    // Less room than Name wants: Type keeps its typical width.
    let room = give_room(&test, &details, typical + name.wanted - 40);
    assert!(
        (typical + name.narrowest..typical + name.wanted).contains(&room),
        "a pane of {room}"
    );
    wait_until("Type at its typical width", || {
        width_of(SortColumn::Type) == kind.typical
    });
    assert_eq!(name_width(room), room - typical);

    // Room for everything: Type stops at its widest type and padding,
    // Size at its widest size or its title.
    let lacking =
        (modified.widest - modified.typical) + (kind.widest - kind.typical) + (size.widest - size.typical);
    let room = give_room(&test, &details, typical + name.wanted + lacking + 50);
    assert!(room >= typical + name.wanted + lacking, "a pane of {room}");
    wait_until("Type at its widest", || width_of(SortColumn::Type) == kind.widest);
    let widest_type = details.widest_content(SortColumn::Type);
    assert!(
        f64::from(width_of(SortColumn::Type)) <= widest_type + f64::from(column_widths::SIZE_CELL_ROOM),
        "no room after Type's widest text and its padding: {} for {widest_type}",
        width_of(SortColumn::Type)
    );
    #[expect(clippy::cast_possible_truncation, reason = "a text's width")]
    let widest_size = details.widest_content(SortColumn::Size) as i32;
    let size_needs =
        column_widths::measured_size_width(widest_size).max(details.title_width(SortColumn::Size));
    assert_eq!(
        width_of(SortColumn::Size),
        size_needs,
        "Size holds its widest size or its title"
    );
    assert!(width_of(SortColumn::Size) <= widest_size + column_widths::SIZE_CELL_ROOM);
}

/// While folders show arrows, Name's title is 10 pixels wider (its
/// padding grows for them), and Fit window keeps Name at least as wide as
/// GTK draws it: in a pane with room for the others' typical widths and
/// Name's narrowest without arrows, but not with them, the others give
/// way and the list does not scroll sideways.
///
/// parity: VIEW-076, VIEW-035
#[gtk::test]
fn name_keeps_the_room_its_title_needs_with_folder_arrows() {
    let fixture = two_folders();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let without = details.measured_need(SortColumn::Name).expect("Name measured");
    let passes = details.measure_passes();

    test.window.folder_pane().model().set_expandable(true);

    wait_until("the arrows to measure the columns again", || {
        details.measure_passes() > passes && is_fitted_to_window(&details)
    });
    let name = details.measured_need(SortColumn::Name).expect("Name measured");
    let title = details
        .titles_by_column()
        .title(SortColumn::Name)
        .cloned()
        .expect("Name's title");
    wait_for_frames(&test.window, 3);
    let drawn = title.measure(gtk::Orientation::Horizontal, -1).0;
    assert!(
        name.narrowest >= drawn,
        "Name's narrowest {} holds its title's {drawn}",
        name.narrowest
    );
    assert_eq!(details.name_title_minimum(), drawn, "while Name fills the room");
    assert!(
        name.narrowest > without.narrowest,
        "the arrows widen Name: {} against {}",
        name.narrowest,
        without.narrowest
    );

    // Five pixels short of the others' typical widths beside Name's
    // narrowest with arrows, which is more than its narrowest without.
    let typical: i32 = others(&details)
        .iter()
        .filter_map(|(column, _)| details.measured_need(*column))
        .map(|need| need.typical)
        .sum();
    let band = typical + without.narrowest + 1..typical + name.narrowest;
    let mut room = give_room(&test, &details, typical + name.narrowest - 5);
    let mut width = test.window.width();
    for _ in 0..12 {
        if band.contains(&room) {
            break;
        }
        // The window keeps a default size asked for again: step it.
        width += if room < band.start { 3 } else { -3 };
        test.window.set_default_size(width, 800);
        wait_for(Duration::from_millis(400));
        wait_for_frames(&test.window, 3);
        room = details.column_view().width();
    }
    assert!(
        room - typical > without.narrowest && room - typical < name.narrowest,
        "a pane of {room} for {typical} and Name's {}",
        name.narrowest
    );
    wait_until("the others to give way", || {
        let taken: i32 = others(&details).iter().map(|(_, width)| width).sum();
        room - taken >= name.narrowest
    });
    wait_for_frames(&test.window, 3);
    assert!(!scrolls_sideways(&details), "the columns fit the pane");
    assert!(details
        .column(SortColumn::Name)
        .is_some_and(|name| name.expands()));
}

/// A folder of small files: Size is as wide as its widest size or its
/// title needs, not as a 9.5 GB size, in Fit window and after Size All
/// Columns to Fit Window, which saves it, also once the folder is opened
/// again. A larger file that comes later widens it, Name giving up the
/// room, without measuring the folder or saving a width.
///
/// parity: VIEW-076
#[gtk::test]
fn size_is_as_wide_as_its_sizes_and_widens_for_a_larger_one() {
    let fixture = two_folders();
    let inner = fixture.uri_of("Inner");
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let size = details.column(SortColumn::Size).expect("a Size column");
    #[expect(clippy::cast_possible_truncation, reason = "a text's width")]
    let widest = details.widest_content(SortColumn::Size) as i32;
    let fitted = column_widths::measured_size_width(widest);
    let need = details.measured_need(SortColumn::Size).expect("Size measured");
    assert_eq!(need.narrowest, need.widest, "every size shows whole");
    assert!(
        size.fixed_width() < details.size_narrowest(),
        "no room for a 9.5 GB size: {} against {}",
        size.fixed_width(),
        details.size_narrowest()
    );
    assert!(size.fixed_width() >= fitted, "the sizes fit");
    assert_eq!(details.size_floor(), fitted, "and Size may get no narrower");

    // A larger file after a change on disk: Size widens to it, Name gives
    // up the room, nothing is measured or saved.
    let passes = details.measure_passes();
    let large = std::fs::File::create(fixture.path("archive copy.zip")).expect("a fixture file");
    large.set_len(8_490_653_000).expect("a sparse fixture file");
    drop(large);
    wait_until("the larger file to be listed", || {
        test.names().iter().any(|name| name.starts_with("archive copy"))
    });
    let text = ox_core::format::column_size_text(Some(8_490_653_000));
    let needed = column_widths::measured_size_width(details.cell_text_layout(Some(&text)).pixel_size().0);
    wait_until("Size to widen to the larger size", || {
        size.fixed_width() >= needed
    });
    wait_for(Duration::from_millis(700));
    wait_for_frames(&test.window, 3);
    assert!(!scrolls_sideways(&details), "Name gave up the room");
    assert!(details.follows_unresized_widths());
    assert_eq!(details.measure_passes(), passes, "nothing measured again");
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved");
    std::fs::remove_file(fixture.path("archive copy.zip")).expect("the large file goes");

    // Size All Columns to Fit Window after F5: the sizes are small again.
    test.activate("refresh", None);
    test.wait_for_listing("the refresh");
    wait_until("the columns to fit the window", || {
        is_fitted_to_window(&details) && size.fixed_width() < needed
    });
    test.activate("fit-columns-to-window", None);
    wait_until("the widths to be saved", || {
        !details.follows_unresized_widths() && saved_widths(&test, &fixture.uri()).is_some()
    });
    let fitted = size.fixed_width();
    assert!(fitted < details.size_narrowest(), "no room for a 9.5 GB size");

    test.window.navigate(&inner).expect("Inner");
    test.wait_for_listing("Inner");
    test.activate("back", None);
    test.wait_for_listing("the folder again");
    wait_for(Duration::from_millis(700));
    wait_for_frames(&test.window, 3);
    assert!(!details.follows_unresized_widths());
    assert_eq!(size.fixed_width(), fitted, "the saved Size is kept");
}

/// A size shown far down a folder of more than 2,000 items, past the
/// items the columns are measured against, widens Size in Fit window,
/// and stays whole when the columns are measured again: after F5 and
/// after a text-size change.
///
/// parity: VIEW-076
#[gtk::test]
fn a_size_shown_past_the_measured_items_stays_whole_when_measured_again() {
    let skin = crate::test_support::harness::skin();
    let _restore = TextSizeBack(skin.clone(), skin.text_size());
    let fixture = Fixture::empty();
    for number in 0..2100 {
        fixture.write(&format!("note {number:04}.txt"));
    }
    let big: u64 = 5_000_000_000;
    let large = std::fs::File::create(fixture.path("zz large.iso")).expect("a fixture file");
    large.set_len(big).expect("a sparse fixture file");
    drop(large);
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let size = details.column(SortColumn::Size).expect("a Size column");
    let needed = || {
        let text = ox_core::format::column_size_text(Some(big));
        column_widths::measured_size_width(details.cell_text_layout(Some(&text)).pixel_size().0)
    };
    assert!(
        size.fixed_width() < needed(),
        "the large file is past the measured items"
    );
    let scroll_to_end = || {
        let count = details.column_view().model().expect("a model").n_items();
        details
            .column_view()
            .scroll_to(count - 1, None, gtk::ListScrollFlags::NONE, None);
    };
    scroll_to_end();
    wait_until("Size to widen for the large file", || {
        size.fixed_width() >= needed()
    });

    test.activate("refresh", None);
    test.wait_for_listing("the refresh");
    wait_for(Duration::from_millis(800));
    wait_for_frames(&test.window, 3);
    assert!(
        size.fixed_width() >= needed(),
        "F5 keeps the large size whole: {} for {}",
        size.fixed_width(),
        needed()
    );

    scroll_to_end();
    test.activate("text-larger", None);
    wait_for(Duration::from_millis(1_500));
    wait_for_frames(&test.window, 3);
    assert!(
        size.fixed_width() >= needed(),
        "larger text keeps the large size whole: {} for {}",
        size.fixed_width(),
        needed()
    );
    assert!(!scrolls_sideways(&details));
}

/// Fixed, Pure Windows mode's choice, keeps Size at its default, room
/// for a 9.5 GB size, and cuts a larger size short as Windows does
/// rather than widening by itself.
///
/// parity: VIEW-076, VIEW-028
#[gtk::test]
fn fixed_never_widens_size_by_itself() {
    let fixture = two_folders();
    let (test, details) = open(&fixture);
    choose(&test, UnresizedColumnWidths::Fixed);
    let size = details.column(SortColumn::Size).expect("a Size column");
    wait_until("Size at its default", || {
        size.fixed_width() >= details.size_narrowest()
    });
    assert_eq!(details.size_floor(), details.size_narrowest());
    let default = size.fixed_width();
    // Ten terabytes: "9,765,625,000 KB", wider than a 9.5 GB size.
    let big: u64 = 10_000_000_000_000;
    let text = ox_core::format::column_size_text(Some(big));
    let needed = column_widths::measured_size_width(details.cell_text_layout(Some(&text)).pixel_size().0);
    assert!(
        needed > default,
        "{text} needs {needed}, more than Size's {default}"
    );
    let large = std::fs::File::create(fixture.path("archive copy.zip")).expect("a fixture file");
    large.set_len(big).expect("a sparse fixture file");
    drop(large);
    wait_until("the larger file to be listed", || {
        test.names().iter().any(|name| name.starts_with("archive copy"))
    });
    wait_for(Duration::from_millis(700));
    wait_for_frames(&test.window, 3);
    assert_eq!(size.fixed_width(), default, "Size keeps Windows' width");
    assert_eq!(details.size_floor(), details.size_narrowest());
}

/// A folder whose widths the user gave it, Size narrow for its sizes,
/// opened again with a larger font: its sizes in that font are wider
/// than the saved Size, which widens to them once listed, without saving
/// a width (ACC-012).
///
/// parity: VIEW-028, ACC-012
#[gtk::test]
fn a_saved_narrow_size_widens_for_a_larger_font_when_opened_again() {
    let fixture = two_folders();
    // "48,829 KB": a Size much narrower than a 9.5 GB size.
    let big: u64 = 50_000_000;
    let large = std::fs::File::create(fixture.path("disc image.iso")).expect("a fixture file");
    large.set_len(big).expect("a sparse fixture file");
    drop(large);
    let inner = fixture.uri_of("Inner");
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    test.activate("fit-columns-to-window", None);
    wait_until("the widths to be saved", || {
        saved_widths(&test, &fixture.uri()).is_some_and(|widths| widths.size.is_some())
    });
    let saved = saved_widths(&test, &fixture.uri()).and_then(|widths| widths.size);
    let size = details.column(SortColumn::Size).expect("a Size column");
    assert!(
        size.fixed_width() < details.size_narrowest(),
        "a narrow Size saved"
    );

    test.window.navigate(&inner).expect("Inner");
    test.wait_for_listing("Inner");
    let larger = LargerFont::new("columnview { font-size: 22px; }");
    wait_for(Duration::from_millis(500));
    wait_for_frames(&test.window, 3);
    test.activate("back", None);
    test.wait_for_listing("the folder again");
    let text = ox_core::format::column_size_text(Some(big));
    let at_restore = column_widths::fixed_width(SortColumn::Size, saved);
    assert!(
        at_restore < column_widths::measured_size_width(details.cell_text_layout(Some(&text)).pixel_size().0),
        "the larger font needs more than the saved Size"
    );
    let needed = || column_widths::measured_size_width(details.cell_text_layout(Some(&text)).pixel_size().0);
    wait_until("Size to hold its largest size in the larger font", || {
        size.fixed_width() >= needed()
    });
    wait_for(Duration::from_millis(700));
    assert!(!details.follows_unresized_widths());
    assert_eq!(
        saved_widths(&test, &fixture.uri()).and_then(|widths| widths.size),
        saved,
        "the widening is not saved"
    );
    drop(larger);
}

/// A style sheet that draws the list's text larger while it lives.
struct LargerFont(gtk::CssProvider);

impl LargerFont {
    fn new(css: &str) -> Self {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(css);
        let display = gdk::Display::default().expect("a display");
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_USER);
        Self(provider)
    }
}

impl Drop for LargerFont {
    fn drop(&mut self) {
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_remove_provider_for_display(&display, &self.0);
        }
    }
}
