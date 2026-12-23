// SPDX-License-Identifier: AGPL-3.0-only
//! Settings › Files & folders › Folder views › "Column widths in folders
//! you haven't resized" (VIEW-076): Fit window, the default, fills the
//! pane without scrolling sideways and shares it out again as the window
//! changes size, without measuring again; a width the user changes stops
//! it for the folder and is saved, while sorting, moving and hiding
//! columns do not; opening, F5 and showing or hiding hidden items
//! measure, a change on disk does not;
//! Fixed gives Windows' default widths and Fit contents the width most
//! texts fit in; "Size All Columns to Fit Window" and Ctrl+Shift+plus on
//! the number pad make a folder keep fitting the window, whatever the
//! setting, until a width is dragged; Reset Folders makes a folder
//! follow the setting again.
//!
//! The drag comes from a real pointer on check.py's private display.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use ox_core::settings::{PreferencesUpdate, UnresizedColumnWidths};
use serde_json::json;

use super::column_edge_double_click::{divider_point, drag_from};
use super::file_ops_support::press_shortcut;
use super::properties_width::TextSizeGuard;
use crate::folder_view::column_widths;
use crate::folder_view::details::DetailsView;
use crate::folder_view::sorting::{SortColumn, SortDirection, SortOrder};
use crate::test_support::harness::{
    application, descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow,
};
use crate::test_support::pointer::Pointer;
use crate::window::window_action::WindowAction;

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
    let at = divider_point(pointer, details, column, 0.0);
    drag_from(pointer, at, dx);
}

/// Lets the window lay out and save after a change.
fn settle(test: &TestWindow) {
    wait_for(Duration::from_millis(700));
    wait_for_frames(&test.window, 3);
}

/// Sorts `details` by `column`, ascending.
fn sort_ascending(details: &DetailsView, column: SortColumn) {
    details.sort_by(SortOrder {
        column,
        direction: SortDirection::Ascending,
    });
}

/// The width Extension's title needs, within Extension's limits.
fn extension_title(details: &DetailsView) -> i32 {
    column_widths::clamped_fixed_width(SortColumn::Extension, details.title_width(SortColumn::Extension))
}

/// Shows Extension among the chosen columns, as Settings and Reset
/// Folders show the chosen columns again.
fn show_extension(details: &DetailsView) {
    let mut chosen = details.chosen_columns();
    if !chosen.contains(&SortColumn::Extension) {
        chosen.push(SortColumn::Extension);
        details.show_chosen_columns(chosen);
    }
}

/// Where the last shown title ends, in `relative_to`.
fn titles_end(details: &DetailsView, relative_to: &impl IsA<gtk::Widget>) -> f32 {
    details
        .titles()
        .into_iter()
        .map(|(_, title)| title)
        .filter(WidgetExt::is_visible)
        .filter_map(|title| title.compute_bounds(relative_to))
        .map(|bounds| bounds.x() + bounds.width())
        .fold(0.0_f32, f32::max)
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

/// Whether the folder at `uri` is saved as one that keeps fitting the
/// window ("Size All Columns to Fit Window").
fn fits_window_saved(test: &TestWindow, uri: &str) -> bool {
    test.context
        .settings_data()
        .preferences
        .view_for(uri)
        .column_widths
        .is_some_and(|widths| widths.fit_window)
}

/// Gives the columns a pane `room` pixels narrower than now, and waits
/// until they are laid out in it; the room they got.
fn narrow_by(test: &TestWindow, details: &DetailsView, room: i32) -> i32 {
    give_room(test, details, details.column_view().width() - room)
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
    settle(&test);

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
/// lays the columns out as Fit window does, at once, and the folder keeps
/// fitting the window (the owner's decision 28c): a narrower window, too
/// narrow for the others' typical widths, and a wider one again share the
/// pane out each time. No pixel width is saved, only that the folder
/// fits the window, so it still does when opened again, in a new window
/// too, and the settings file a restart reads holds it.
///
/// parity: VIEW-076
#[gtk::test]
fn ctrl_shift_keypad_plus_keeps_the_columns_fitting_the_window() {
    let fixture = fixture();
    std::fs::create_dir(fixture.path("Inner")).expect("a folder in the fixture");
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let first = others(&details);
    let wide = details.column_view().width();
    test.activate("fit-all-columns", None);
    wait_until("Size All Columns to Fit to be saved", || {
        !details.follows_unresized_widths() && saved_widths(&test, &fixture.uri()).is_some()
    });
    wait_until("the long name to widen the list", || scrolls_sideways(&details));

    press_shortcut(
        &test,
        gdk::Key::KP_Add,
        gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK,
    );

    assert!(is_fitted_to_window(&details), "shared out at once");
    assert!(details.follows_unresized_widths() && details.keeps_fitting_window());
    assert_eq!(others(&details), first, "as in a folder nobody resized");
    wait_until("the list to fit the pane", || !scrolls_sideways(&details));
    wait_until("the folder to be saved as fitting the window", || {
        fits_window_saved(&test, &fixture.uri())
    });
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "no pixel width saved");

    // Narrower than the others' typical widths and Name's narrowest: the
    // others give up room rather than the list scrolling sideways.
    let name = details.measured_need(SortColumn::Name).expect("Name measured");
    let typical: i32 = others(&details)
        .iter()
        .filter_map(|(column, _)| details.measured_need(*column))
        .map(|need| need.typical)
        .sum();
    let squeezed = give_room(&test, &details, typical + name.narrowest - 40);
    wait_until("the narrower pane to be shared out again", || {
        let total: i32 = others(&details).iter().map(|(_, width)| width).sum();
        total < typical && !scrolls_sideways(&details)
    });
    assert!(squeezed < wide);
    give_room(&test, &details, wide);
    wait_until("the wider pane to be shared out as at first", || {
        others(&details) == first && is_fitted_to_window(&details)
    });
    assert!(details.keeps_fitting_window());
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "still no pixel width");

    test.window.navigate(&fixture.uri_of("Inner")).expect("Inner");
    test.wait_for_listing("Inner");
    test.activate("back", None);
    test.wait_for_listing("the folder again");
    wait_until("the folder opened again to fit the window", || {
        details.keeps_fitting_window() && is_fitted_to_window(&details) && others(&details) == first
    });
    let beside = test.open_beside(&fixture.uri());
    beside.window.set_default_size(1200, 800);
    let new_details = beside.window.folder_pane().details().clone();
    wait_until("a new window to fit the window too", || {
        new_details.keeps_fitting_window() && is_fitted_to_window(&new_details)
    });
    let restarted = ox_core::settings::Settings::open(test.settings_directory())
        .snapshot()
        .preferences;
    assert!(
        restarted
            .view_for(&fixture.uri())
            .column_widths
            .is_some_and(|widths| widths.fit_window && widths.is_empty()),
        "the settings file a restart reads"
    );
}

/// A divider dragged in a folder that keeps fitting the window ends it:
/// the dragged widths are saved as any, without the flag, and a
/// narrower window leaves them.
///
/// parity: VIEW-076, VIEW-028
#[gtk::test]
fn a_dragged_divider_ends_fitting_the_window() {
    let fixture = fixture();
    let mut pointer = Pointer::connect();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    test.activate("fit-columns-to-window", None);
    wait_until("the folder to be saved as fitting the window", || {
        fits_window_saved(&test, &fixture.uri())
    });
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let before = modified.fixed_width();

    drag_divider(&mut pointer, &details, SortColumn::Modified, 40);

    wait_until("the drag to widen Date modified", || {
        (modified.fixed_width() - (before + 40)).abs() <= 1
    });
    wait_until("the folder to stop fitting the window", || {
        !details.keeps_fitting_window() && !details.follows_unresized_widths()
    });
    wait_until("the dragged widths to be saved without the flag", || {
        !fits_window_saved(&test, &fixture.uri())
            && saved_widths(&test, &fixture.uri()).is_some_and(|widths| {
                widths
                    .modified
                    .is_some_and(|width| (i64::from(width) - i64::from(before + 40)).abs() <= 1)
            })
    });
    let dragged = modified.fixed_width();
    narrow_by(&test, &details, 300);
    assert_eq!(modified.fixed_width(), dragged, "the user's width stays");
    pointer.move_to(720, 500);
}

/// "Size All Columns to Fit Window" keeps a folder fitting the window
/// whatever Settings choose for folders nobody resized: with Fixed and
/// with Fit contents, a narrower pane is shared out again as Fit window
/// does, and sorting by Extension, whose title is wider than its texts,
/// gives its title room for the sort arrow. Reset Folders ends it: the
/// folder gets the setting's widths again.
///
/// parity: VIEW-076, VIEW-020
#[gtk::test]
fn the_command_keeps_fitting_the_window_under_any_setting_until_reset_folders() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let wide = details.column_view().width();
    let extension = details
        .column(SortColumn::Extension)
        .expect("an Extension column");
    for widths in [UnresizedColumnWidths::Fixed, UnresizedColumnWidths::FitContents] {
        choose(&test, widths);
        // Settings and Reset Folders show the chosen columns again.
        show_extension(&details);
        wait_until("the setting's widths", || {
            extension.is_visible() && !is_fitted_to_window(&details)
        });

        test.activate("fit-columns-to-window", None);
        assert!(is_fitted_to_window(&details), "{widths:?}: fitted at once");
        wait_until("the folder to be saved as fitting the window", || {
            fits_window_saved(&test, &fixture.uri())
        });
        let unsorted = extension_title(&details);
        sort_ascending(&details, SortColumn::Extension);
        wait_until("Extension's title to keep room for its arrow", || {
            extension_title(&details) > unsorted && extension.fixed_width() == extension_title(&details)
        });
        sort_ascending(&details, SortColumn::Name);
        // Narrower: the window leaves Extension out, as narrow windows do.
        narrow_by(&test, &details, 300);
        wait_until("the narrower pane to be shared out again", || {
            is_fitted_to_window(&details) && !scrolls_sideways(&details)
        });
        give_room(&test, &details, wide);
        assert!(details.keeps_fitting_window(), "{widths:?}");

        test.context
            .reset_folder_views(|result| result.expect("Reset Folders saves"));
        wait_until("the folder to follow the setting again", || {
            !details.keeps_fitting_window() && details.follows_unresized_widths()
        });
        wait_until("the setting's widths again", || !is_fitted_to_window(&details));
        assert!(!fits_window_saved(&test, &fixture.uri()), "{widths:?}");
    }
}

/// Pure Windows mode sets aside what "Size All Columns to Fit Window"
/// keeps, as Windows has no such command: the folder gets Fixed, the
/// mode's widths for folders nobody resized, and a narrower window
/// leaves them as they are. The flag stays saved, so turning the mode
/// off again makes the folder fit the window, and refit, again.
///
/// parity: VIEW-076
#[gtk::test]
fn pure_windows_mode_sets_fitting_the_window_aside_until_turned_off() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let first = others(&details);
    let wide = details.column_view().width();
    test.activate("fit-columns-to-window", None);
    wait_until("the folder to be saved as fitting the window", || {
        fits_window_saved(&test, &fixture.uri())
    });
    // The command's save comes first, so the settings the window follows
    // are the ones changed here.
    settle(&test);

    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    let name = details.column(SortColumn::Name).expect("a Name column");
    wait_until("Fixed's widths, Name at Windows' width", || {
        details.unresized_widths() == UnresizedColumnWidths::Fixed && !name.expands()
    });
    let fixed = others(&details);
    let name_width = name.fixed_width();
    narrow_by(&test, &details, 300);
    wait_for_frames(&test.window, 3);
    assert_eq!(others(&details), fixed, "a narrower window refits nothing");
    assert_eq!(name.fixed_width(), name_width);
    assert!(!name.expands());
    assert!(
        details.keeps_fitting_window(),
        "the flag is set aside, not cleared"
    );
    assert!(fits_window_saved(&test, &fixture.uri()), "and stays saved");
    give_room(&test, &details, wide);
    settle(&test);

    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_off(&preferences));
    wait_until("the folder to fit the window again", || {
        is_fitted_to_window(&details) && others(&details) == first && !scrolls_sideways(&details)
    });
    narrow_by(&test, &details, 300);
    wait_until("the narrower pane to be shared out again", || {
        is_fitted_to_window(&details) && !scrolls_sideways(&details)
    });
    give_room(&test, &details, wide);
    wait_until("the first layout again", || others(&details) == first);
    assert!(details.keeps_fitting_window());
}

/// In Pure Windows mode "Size All Columns to Fit Window" is no command:
/// the action is off, so neither its menu item nor a key the user gave it
/// runs it, and a folder whose widths the user dragged keeps them.
///
/// parity: VIEW-076
#[gtk::test]
fn the_fit_window_command_is_off_in_pure_windows_mode() {
    let fixture = fixture();
    let mut pointer = Pointer::connect();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let kind = details.column(SortColumn::Type).expect("a Type column");
    let before = kind.fixed_width();
    drag_divider(&mut pointer, &details, SortColumn::Type, 60);
    wait_until("Type's dragged width to be saved", || {
        saved_widths(&test, &fixture.uri())
            .and_then(|widths| widths.file_type)
            .is_some_and(|width| i64::from(width) > i64::from(before) + 30)
    });
    let saved_type = || saved_widths(&test, &fixture.uri()).and_then(|widths| widths.file_type);
    let dragged_and_saved = saved_type();
    pointer.move_to(720, 500);
    settle(&test);
    let action = WindowAction::FitColumnsToWindow.name();
    assert!(test.window.is_action_enabled(action));

    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    assert!(!test.window.is_action_enabled(action), "off in Pure Windows mode");
    let dragged = kind.fixed_width();
    let _ = WidgetExt::activate_action(&test.window, &format!("win.{action}"), None);
    settle(&test);
    assert_eq!(kind.fixed_width(), dragged, "the dragged width stays");
    assert!(!details.follows_unresized_widths() && !details.keeps_fitting_window());
    assert!(!fits_window_saved(&test, &fixture.uri()));
    assert_eq!(saved_type(), dragged_and_saved, "and stays saved");

    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_off(&preferences));
    assert!(
        test.window.is_action_enabled(action),
        "on again with the app's own items"
    );
}

/// Dates written another way take another width: a folder that follows
/// Fit window measures Date modified again and lays its columns out for
/// the new dates.
///
/// parity: VIEW-076, VIEW-004
#[gtk::test]
fn another_date_style_measures_the_dates_again() {
    use ox_core::format::DateStyle;

    let fixture = fixture();
    let (_test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let before = details
        .measured_need(SortColumn::Modified)
        .expect("Date modified measured");
    let other = if details.date_style() == DateStyle::Relative {
        DateStyle::Absolute
    } else {
        DateStyle::Relative
    };

    details.set_date_style(other);

    wait_until("Date modified to be measured for the new dates", || {
        details
            .measured_need(SortColumn::Modified)
            .is_some_and(|need| need.wanted != before.wanted)
            && is_fitted_to_window(&details)
    });
    let modified = details
        .column(SortColumn::Modified)
        .expect("a Date modified column");
    let need = details.measured_need(SortColumn::Modified).expect("measured");
    assert!((need.typical..=need.widest).contains(&modified.fixed_width()));
    assert!(details.follows_unresized_widths());
}

/// The column titles switched between the app's own style and Windows':
/// the sorted title, whose arrow the app's titles draw after the label
/// and Windows' above it, is measured again, so Extension, sorted by,
/// loses the arrow's room with Windows' titles and gets it back.
///
/// parity: VIEW-076
#[gtk::test]
fn switching_title_styles_measures_the_sorted_title_again() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    // Extension among the shared columns, so a settings change keeps it.
    let mut options = test.context.settings_data().preferences.view_options;
    options.details_columns.push("extension".to_owned());
    test.change_preferences(&PreferencesUpdate {
        view_options: Some(options),
        ..PreferencesUpdate::default()
    });
    let extension = details
        .column(SortColumn::Extension)
        .expect("an Extension column");
    wait_until("Extension to be shown and measured", || {
        extension.is_visible() && details.measured_need(SortColumn::Extension).is_some()
    });
    let unsorted = extension_title(&details);
    sort_ascending(&details, SortColumn::Extension);
    wait_until("Extension to keep room for its arrow", || {
        extension_title(&details) > unsorted && extension.fixed_width() == extension_title(&details)
    });
    let with_arrow = extension_title(&details);
    settle(&test);

    let style = |style| {
        test.change_preferences(&PreferencesUpdate {
            column_header_style: Some(style),
            ..PreferencesUpdate::default()
        });
    };
    style(ox_core::settings::ColumnHeaderStyle::Windows);
    wait_until("Extension to give the arrow's room back", || {
        extension_title(&details) < with_arrow && extension.fixed_width() == extension_title(&details)
    });
    style(ox_core::settings::ColumnHeaderStyle::OpenXplorer);
    wait_until("Extension to get the arrow's room again", || {
        extension_title(&details) == with_arrow && extension.fixed_width() == with_arrow
    });
    assert!(details.follows_unresized_widths());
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

/// The width Fit window gives `column`, a column of paths: as wide as
/// most of its paths, and up to its longest with the room left beside the
/// other columns once every name shows whole.
fn path_width(details: &DetailsView, column: SortColumn) -> i32 {
    let need = details.measured_need(column).expect("measured");
    let name = details.measured_need(SortColumn::Name).expect("Name measured");
    let rest: i32 = others(details)
        .iter()
        .filter(|(other, _)| *other != column)
        .map(|(_, width)| width)
        .sum();
    let left = details.column_view().width() - name.widest - rest;
    left.clamp(need.wanted, need.widest)
}

/// A search whose results are all in one short folder but one, deep in
/// a tree: in a wide pane the Folder column grows towards that one long
/// path with the room no name needs, and in a narrower one gives it back.
/// Name shows every name whole both times, and the list does not scroll
/// sideways.
///
/// parity: VIEW-076, SRCH-001
#[gtk::test]
fn one_long_path_among_search_results_does_not_take_names_room() {
    let fixture = Fixture::empty();
    std::fs::create_dir(fixture.path("Letters")).expect("a folder in the fixture");
    for number in 0..18 {
        std::fs::write(
            fixture.path("Letters").join(format!("notes {number:02}.txt")),
            b"x",
        )
        .expect("a file");
    }
    let deep = "Archive/An unusually long folder name for the example association/\
                Minutes of the meetings of the fictional garden project/Drafts kept for later";
    std::fs::create_dir_all(fixture.path(deep)).expect("folders in the fixture");
    std::fs::write(fixture.path(deep).join("notes deep.txt"), b"x").expect("a file");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1600, 800);
    let details = test.window.folder_pane().details().clone();
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));

    test.search_for("notes");
    wait_until("the results", || test.names().len() == 19);
    wait_until("the Folder column to be measured and laid out", || {
        details.measured_need(SortColumn::FolderPath).is_some() && is_fitted_to_window(&details)
    });
    let need = details.measured_need(SortColumn::FolderPath).expect("measured");
    let folder = details.column(SortColumn::FolderPath).expect("a Folder column");
    assert!(
        need.wanted < need.widest,
        "the long path is far wider than the others: {} against {}",
        need.wanted,
        need.widest
    );
    settle(&test);
    let wide = folder.fixed_width();
    assert_eq!(wide, path_width(&details, SortColumn::FolderPath));
    assert!(wide > need.wanted, "the room no name needs: {wide}");
    let name = details.column(SortColumn::Name).expect("a Name column");
    assert!(name.expands(), "Name takes the rest");
    assert!(!scrolls_sideways(&details));

    let names = details.measured_need(SortColumn::Name).expect("measured").widest;
    let taken: i32 = others(&details).iter().map(|(_, width)| width).sum();
    let room = give_room(&test, &details, taken - wide + need.wanted + names + 40);
    wait_until("the names to keep their room", || {
        folder.fixed_width() == path_width(&details, SortColumn::FolderPath) && is_fitted_to_window(&details)
    });
    let narrow: i32 = others(&details).iter().map(|(_, width)| width).sum();
    assert!(
        folder.fixed_width() < wide && room - narrow >= names,
        "{narrow} of {room}"
    );
    assert!(!scrolls_sideways(&details));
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
    let _restore = TextSizeGuard(skin.text_size());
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
    let room = give_room(&test, &details, narrowest.midpoint(wanted));
    assert!(
        (narrowest..wanted).contains(&room),
        "a pane of {room} for {narrowest} to {wanted} (window {})",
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

/// "Size All Columns to Fit Window" in a pane too narrow for Name's
/// narrowest leaves Name filling the room, with no width saved, so a
/// wider window gives Name the room and leaves no gap.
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
    wait_until("the folder to be saved as fitting the window", || {
        fits_window_saved(&test, &fixture.uri())
    });
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "no width saved");

    test.window.set_default_size(1200, 800);
    let view = details.column_view().clone();
    wait_until("the pane to widen", || view.width() >= wide);
    settle(&test);
    let room = view.width();
    let end = titles_end(&details, &view);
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

/// In a folder shaped like the owner's Documents, sorted by size, no
/// column after Name is cut while Name has more than its typical width,
/// the median of its names: a pane with room for that and every type
/// shows Type at its widest type and padding, no wider; a narrower one
/// takes the room from Name first, down to its median, then from Type.
/// Size is as wide as its widest size or its title needs, without room
/// to spare before its figures, so no wide gap stands between Type's
/// texts and the sizes.
///
/// parity: VIEW-076
#[gtk::test]
fn the_others_show_their_texts_before_name_grows_past_its_median_in_a_documents_folder() {
    let fixture = documents_fixture();
    let (test, details) = open(&fixture);
    sort_ascending(&details, SortColumn::Size);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let need = |column| details.measured_need(column).expect("measured");
    let (name, modified, kind, size) = (
        need(SortColumn::Name),
        need(SortColumn::Modified),
        need(SortColumn::Type),
        need(SortColumn::Size),
    );
    assert!(
        kind.typical < kind.widest,
        "the long types are a minority: {kind:?}"
    );
    let full = modified.widest + kind.widest + size.widest;
    let width_of = |column| details.column(column).expect("a column").fixed_width();
    let name_width = |room: i32| {
        room - width_of(SortColumn::Modified) - width_of(SortColumn::Type) - width_of(SortColumn::Size)
    };

    // Room for Name's median and every type: Type shows its widest.
    let room = give_room(&test, &details, full + name.typical + 40);
    assert!(room >= full + name.typical, "a pane of {room}");
    wait_until("Type at its widest", || width_of(SortColumn::Type) == kind.widest);
    assert!(!scrolls_sideways(&details));
    assert!(name_width(room) >= name.typical, "Name has the rest");
    let widest_type = details.widest_content(SortColumn::Type);
    assert!(
        f64::from(width_of(SortColumn::Type)) <= widest_type + f64::from(column_widths::SIZE_CELL_ROOM),
        "no room after Type's widest text and its padding: {} for {widest_type}",
        width_of(SortColumn::Type)
    );
    #[expect(clippy::cast_possible_truncation, reason = "a text's width")]
    let widest_size = details.widest_content(SortColumn::Size) as i32;
    let size_needs = details
        .size_width_for(widest_size)
        .max(details.title_width(SortColumn::Size));
    assert_eq!(
        width_of(SortColumn::Size),
        size_needs,
        "Size holds its widest size or its sorted title"
    );

    // 30 pixels less than that: Name keeps its median, Type gives way.
    let room = give_room(&test, &details, full + name.typical - 30);
    assert!(
        (modified.typical + kind.typical + size.typical + name.typical..full + name.typical).contains(&room),
        "a pane of {room}"
    );
    wait_until("Type to give way", || width_of(SortColumn::Type) < kind.widest);
    assert_eq!(name_width(room), name.typical, "Name at its median");
}

/// A home folder shaped like the owner's (2026-12-20): ninety-six
/// items, forty folders and fifty-six hidden files with long names, a
/// few of them far longer than the median,
/// Text Documents, Compressed (zipped) Folders and others, sizes up to
/// 376 KB, beside the Details pane.
fn long_names_home_fixture() -> Fixture {
    let fixture = Fixture::empty();
    for number in 0..40 {
        std::fs::create_dir(fixture.path(&format!("Folder {number:02}"))).expect("fixture folder");
    }
    let extensions = [".txt", ".zip", ".json", ".md", ".bak", ".pdf", ".log"];
    for number in 0..55_usize {
        let extension = extensions[number % extensions.len()];
        // Ten of them far longer than the median name.
        let name = if number % 5 == 0 {
            format!(".settings-of-the-example-workstation-kept-for-the-fictional-club-{number:02}{extension}")
        } else {
            format!(".settings-of-the-example-host-{number:02}{extension}")
        };
        std::fs::write(fixture.path(&name), "x\n".repeat(number * 6_900 % 376_000 / 2))
            .expect("fixture file");
    }
    std::fs::write(
        fixture.path("router-wpa3-roaming-research-notes.md"),
        "x\n".repeat(188_000),
    )
    .expect("fixture file");
    fixture
}

/// The owner's home folder narrowed in steps beside the Details pane:
/// at every width no column after Name is cut, nor wider than its texts
/// need, while Name has more than its median; Size is never wider than
/// its widest size or its title, which keeps no room for a sort arrow
/// while another column is sorted. Widening again gives the first
/// layout back, the folder still follows the setting, and nothing is
/// saved.
///
/// parity: VIEW-076
#[gtk::test]
fn a_narrower_window_takes_the_room_from_name_first() {
    let fixture = long_names_home_fixture();
    let shown = PreferencesUpdate {
        show_hidden: Some(true),
        ..PreferencesUpdate::default()
    };
    let test = TestWindow::open_with_skin_and_preferences(
        &fixture.uri(),
        &crate::test_support::harness::skin(),
        &shown,
    );
    test.window.set_default_size(1200, 800);
    test.open_details_pane();
    let details = test.window.folder_pane().details().clone();
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    assert_eq!(test.names().len(), 96);
    let need = |column| details.measured_need(column).expect("measured");
    let name = need(SortColumn::Name);
    let kind = need(SortColumn::Type);
    let size = need(SortColumn::Size);
    #[expect(clippy::cast_possible_truncation, reason = "a text's width")]
    let widest_size = details.widest_content(SortColumn::Size) as i32;
    assert_eq!(
        size.narrowest,
        details
            .size_width_for(widest_size)
            .max(details.title_width(SortColumn::Size)),
        "Size as wide as its widest size or its title, no arrow room"
    );
    assert!(kind.typical < kind.widest, "{kind:?}");
    assert!(name.typical < name.wanted, "a few names far longer: {name:?}");
    let first = others(&details);
    let start = details.column_view().width();
    let full: i32 = first.iter().map(|(column, _)| need(*column).widest).sum();
    // The others' needs in the order the view shares the room out in.
    let other_needs: Vec<_> = SortColumn::ALL
        .into_iter()
        .filter(|column| first.iter().any(|(shown, _)| shown == column))
        .map(need)
        .collect();

    // From room for Name's longer names and every text down to less
    // than the others' typical widths and Name's median.
    for step in 0..=10 {
        let room = give_room(&test, &details, full + name.wanted + 20 - 30 * step);
        let mut expected = crate::folder_view::unresized_widths::fit_window(&other_needs, &name, room);
        expected.sort_by_key(|(column, _)| first.iter().position(|(shown, _)| shown == column));
        wait_until(&format!("the columns to be laid out in {room}"), || {
            others(&details) == expected
        });
        let widths = others(&details);
        let name_width = room - widths.iter().map(|(_, width)| width).sum::<i32>();
        for (column, width) in &widths {
            let need = need(*column);
            assert!(
                *width <= need.widest,
                "{column:?} {width} wider than its texts need in {room}: {need:?}"
            );
            if *width < need.widest {
                assert!(
                    name_width <= name.typical,
                    "{column:?} cut at {width} while Name has {name_width} in {room}, its median {}",
                    name.typical
                );
            }
        }
        assert_eq!(
            details.column(SortColumn::Size).expect("Size").fixed_width(),
            size.narrowest,
            "Size keeps its need in {room}"
        );
    }

    give_room(&test, &details, start);
    wait_until("the first layout to come back", || others(&details) == first);
    assert!(details.follows_unresized_widths());
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved");

    // Sorted by Size, its title shows the sort arrow and keeps room for
    // it; sorted by Name again, it gives the room back.
    let unsorted_title = details.title_width(SortColumn::Size);
    let size_column = details.column(SortColumn::Size).expect("a Size column");
    sort_ascending(&details, SortColumn::Size);
    wait_until("Size to keep room for its sort arrow", || {
        details.title_width(SortColumn::Size) > unsorted_title
            && size_column.fixed_width() >= details.title_width(SortColumn::Size)
    });
    sort_ascending(&details, SortColumn::Name);
    wait_until("Size to give the room back", || {
        size_column.fixed_width() == size.narrowest
    });
    assert!(details.follows_unresized_widths());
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
/// Columns to Fit Window, which keeps the folder fitting the window, also
/// once the folder is opened again and measured again. A larger file that comes later widens it, Name giving up the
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
    let fitted = details.size_width_for(widest);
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
    let needed = details.size_width_for_text(&text);
    wait_until("Size to widen to the larger size", || {
        size.fixed_width() >= needed
    });
    settle(&test);
    assert!(!scrolls_sideways(&details), "Name gave up the room");
    assert!(details.follows_unresized_widths());
    assert_eq!(details.measure_passes(), passes, "nothing measured again");
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved");
    // Sorted by Size, its title alone is measured again.
    for column in [SortColumn::Size, SortColumn::Name] {
        sort_ascending(&details, column);
        settle(&test);
        assert!(
            size.fixed_width() >= needed,
            "sorted by {column:?}, the size stays whole"
        );
    }
    std::fs::remove_file(fixture.path("archive copy.zip")).expect("the large file goes");

    // Size All Columns to Fit Window after F5: the sizes are small again.
    test.activate("refresh", None);
    test.wait_for_listing("the refresh");
    wait_until("the columns to fit the window", || {
        is_fitted_to_window(&details) && size.fixed_width() < needed
    });
    test.activate("fit-columns-to-window", None);
    wait_until("the folder to be saved as fitting the window", || {
        fits_window_saved(&test, &fixture.uri())
    });
    let fitted = size.fixed_width();
    assert!(fitted < details.size_narrowest(), "no room for a 9.5 GB size");

    test.window.navigate(&inner).expect("Inner");
    test.wait_for_listing("Inner");
    test.activate("back", None);
    test.wait_for_listing("the folder again");
    settle(&test);
    assert!(details.follows_unresized_widths() && details.keeps_fitting_window());
    assert_eq!(
        size.fixed_width(),
        fitted,
        "Size measured again as wide as its sizes"
    );
}

/// Every item counts, not only the rows shown: the widest size and the
/// widest name, the last of 3,000, widen Size and Name while the list is
/// at its top, and Size All Columns to Fit Window and Size All Columns to
/// Fit give the same widths at the top, in the middle and at the end. The
/// size stays whole when the columns are measured again: after a sort by
/// Size, whose title alone is measured again, after F5 and after a
/// text-size change.
///
/// parity: VIEW-076
#[gtk::test]
fn the_widest_texts_far_down_the_list_count_wherever_it_is_scrolled() {
    let skin = crate::test_support::harness::skin();
    let _restore = TextSizeGuard(skin.text_size());
    let fixture = Fixture::empty();
    for number in 0..2_999 {
        fixture.write(&format!("note {number:04}.txt"));
    }
    let big: u64 = 5_000_000_000;
    let largest = "zz a large example disc image with a long name.iso";
    let large = std::fs::File::create(fixture.path(largest)).expect("a fixture file");
    large.set_len(big).expect("a sparse fixture file");
    drop(large);
    let (test, details) = open(&fixture);
    test.wait_for_listing("the 3,000 items");
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    assert_eq!(test.names().last().map(String::as_str), Some(largest));
    let size = details.column(SortColumn::Size).expect("a Size column");
    let needed = || {
        let text = ox_core::format::column_size_text(Some(big));
        details.size_width_for_text(&text)
    };
    assert!(
        size.fixed_width() >= needed(),
        "the large file counts while the list is at its top"
    );
    let scroll_to = |row: u32| {
        details
            .column_view()
            .scroll_to(row, None, gtk::ListScrollFlags::NONE, None);
        wait_for_frames(&test.window, 3);
    };
    let scroll_to_end = || scroll_to(2_999);
    let name = details.column(SortColumn::Name).expect("a Name column");
    for command in ["fit-all-columns", "fit-columns-to-window"] {
        let widths = [0, 1_500, 2_999].map(|row| {
            scroll_to(row);
            test.activate(command, None);
            (name.fixed_width(), others(&details))
        });
        assert_eq!(widths[0], widths[1], "{command} in the middle");
        assert_eq!(widths[0], widths[2], "{command} at the end");
        assert!(size.fixed_width() >= needed(), "{command} keeps the size whole");
        if command == "fit-all-columns" {
            let whole = details.cell_text_layout(Some(largest)).pixel_size().0;
            assert!(name.fixed_width() > whole, "and Name the longest name");
        }
    }

    // Sorted by Size, its title is measured again for the sort arrow,
    // with the rows shown far from the large file.
    scroll_to(0);
    sort_ascending(&details, SortColumn::Size);
    wait_until("Size's title to be measured with its arrow", || {
        details
            .measured_need(SortColumn::Size)
            .is_some_and(|need| need.narrowest >= details.title_width(SortColumn::Size))
    });
    settle(&test);
    assert!(
        size.fixed_width() >= needed(),
        "sorting by Size keeps the large size whole: {} for {}",
        size.fixed_width(),
        needed()
    );
    sort_ascending(&details, SortColumn::Name);
    settle(&test);
    assert!(size.fixed_width() >= needed(), "and sorting by Name again");

    scroll_to_end();
    wait_for_frames(&test.window, 3);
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
    let needed = details.size_width_for_text(&text);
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
    settle(&test);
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
    test.activate("fit-all-columns", None);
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
        at_restore < details.size_width_for_text(&text),
        "the larger font needs more than the saved Size"
    );
    let needed = || details.size_width_for_text(&text);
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

/// A folder shaped like the owner's home (2026-12-20): twenty-five
/// folders with short names, then twenty hidden files, most of them Text
/// Documents, with a JSON Document, a Backup File, Manual Pages and an
/// XAUTHORITY File among them, and sizes up to 263 KB.
fn home_fixture() -> Fixture {
    let fixture = Fixture::empty();
    let folders = [
        "Applications",
        "bin",
        "Calibre Library",
        "Camera",
        "Desktop",
        "Documents",
        "Downloads",
        "Games",
        "go",
        "Mail",
        "Music",
        "notes",
        "Pictures",
        "projects",
        "Public",
        "scratch",
        "snap",
        "src",
        "Sync",
        "Templates",
        "tmp",
        "Videos",
        "vms",
        "work",
        "worksheets",
    ];
    for folder in folders {
        std::fs::create_dir(fixture.path(folder)).expect("fixture folder");
    }
    let files: [(&str, usize); 20] = [
        (".bash_history", 12_000),
        (".bash_logout", 220),
        (".bashrc", 3_800),
        (".example.1", 500),
        (".flutter", 100),
        (".gitconfig", 300),
        (".lesshst", 20),
        (".notes.txt", 2_000),
        (".npmrc", 50),
        (".profile", 800),
        (".selected_editor", 70),
        (".settings.json", 1_000),
        (".viminfo.bak", 9_000),
        (".wget-hsts", 200),
        (".Xauthority", 0),
        (".zcompdump", 50_000),
        (".zcompdump-examplehost-LAPTOP-5.9.2", 52_000),
        (".zcompdump-examplehost-LAPTOP-5.9.2.zwc", 120_000),
        (".zsh_history", 263_000),
        (".zshrc", 4_000),
    ];
    for (name, size) in files {
        std::fs::write(fixture.path(name), "x\n".repeat(size / 2)).expect("fixture file");
    }
    fixture
}

/// Whether the columns of `details` show the home folder's files as
/// Fit window should once they are measured: Type has room for its
/// longest types, "Text Document" and "JSON Document", whole; Size is
/// as narrow as its sizes and its title allow; Name fills the rest.
fn shows_the_files_types_whole(details: &DetailsView) -> bool {
    let fitted = |column: SortColumn, text: &str| {
        column_widths::fitted_fixed_width(
            column,
            f64::from(details.cell_text_layout(Some(text)).pixel_size().0),
        )
    };
    let width_of = |column| details.column(column).expect("a column").fixed_width();
    let size_fits = details
        .measured_need(SortColumn::Size)
        .is_some_and(|need| width_of(SortColumn::Size) == need.narrowest);
    width_of(SortColumn::Type) >= fitted(SortColumn::Type, "Text Document")
        && width_of(SortColumn::Type) >= fitted(SortColumn::Type, "JSON Document")
        && size_fits
        && is_fitted_to_window(details)
}

/// Showing hidden items in the owner's home folder (Ctrl+H) shows its
/// hidden files after the folders the columns were measured for: Fit
/// window measures them again, so Type shows "Text Document" whole
/// rather than keeping "File folder"'s width while Name has hundreds of
/// pixels to spare, and Size widens for a large hidden disk image.
/// Hiding them measures again too, once the rows show the folders again:
/// Type and Size narrow back. The folder still follows the setting and
/// nothing is saved for it.
///
/// parity: VIEW-076
#[gtk::test]
fn showing_hidden_items_measures_the_columns_again() {
    let fixture = home_fixture();
    // "8,789,063 KB", wider than Size's narrowest.
    let image = std::fs::File::create(fixture.path(".disk-image.img")).expect("a fixture file");
    image.set_len(9_000_000_000).expect("a sparse fixture file");
    drop(image);
    let hidden_off = PreferencesUpdate {
        show_hidden: Some(false),
        ..PreferencesUpdate::default()
    };
    let test = TestWindow::open_with_skin_and_preferences(
        &fixture.uri(),
        &crate::test_support::harness::skin(),
        &hidden_off,
    );
    test.window.set_default_size(1660, 1000);
    test.open_details_pane();
    let details = test.window.folder_pane().details().clone();
    wait_until("the folders' columns to fit the window", || {
        is_fitted_to_window(&details)
    });
    let kind = details.column(SortColumn::Type).expect("a Type column");
    let size = details.column(SortColumn::Size).expect("a Size column");
    let folders_only = details.measured_need(SortColumn::Type).expect("Type measured");
    assert_eq!(folders_only.typical, folders_only.widest, "only \"File folder\"");
    assert_eq!(kind.fixed_width(), folders_only.widest);
    let folders_size = size.fixed_width();

    test.activate("hidden", None);
    wait_until("the hidden files to be shown", || test.names().len() == 46);
    wait_until("Type to show the files' types whole", || {
        shows_the_files_types_whole(&details)
    });
    assert!(kind.fixed_width() > folders_only.widest);
    let image_size = ox_core::format::column_size_text(Some(9_000_000_000));
    let image_width = details.size_width_for_text(&image_size);
    assert!(
        image_width > folders_size,
        "the image's size needs more than the folders' Size: {image_width} against {folders_size}"
    );
    assert!(size.fixed_width() >= image_width, "the image's size shows whole");
    settle(&test);
    assert!(shows_the_files_types_whole(&details), "and stays so");
    assert!(!scrolls_sideways(&details));
    assert!(details.follows_unresized_widths());
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved");

    test.activate("hidden", None);
    wait_until("the hidden files to go", || test.names().len() == 25);
    wait_until("Type and Size to narrow back to the folders'", || {
        kind.fixed_width() == folders_only.widest && size.fixed_width() == folders_size
    });
    settle(&test);
    assert_eq!(size.fixed_width(), folders_size, "and Size stays so");
}

/// The owner's home folder opened in a new tab with hidden items shown,
/// its folders listed first and its files only later, as a large
/// folder's later batches come: the columns measured for the folders,
/// once the tab's pane was shown, are measured again
/// once the listing completes, so Type shows the files' types whole and
/// Size is as narrow as their sizes allow.
///
/// parity: VIEW-076
#[gtk::test]
fn files_listed_after_the_folders_are_measured_once_listed() {
    let fixture = home_fixture();
    let hidden_on = PreferencesUpdate {
        show_hidden: Some(true),
        ..PreferencesUpdate::default()
    };
    let test = TestWindow::open_with_skin_and_preferences(
        &Fixture::empty().uri(),
        &crate::test_support::harness::skin(),
        &hidden_on,
    );
    test.window.set_default_size(1660, 1000);
    test.open_details_pane();
    let files = crate::test_support::held::hold(&crate::test_support::held::files_key(&fixture.uri()));
    // A new tab's pane measures its columns once shown, while the files
    // are still to come.
    test.window.add_tab(&fixture.uri()).expect("the home folder");
    let details = test.window.folder_pane().details().clone();
    wait_until("the folders to be listed", || test.names().len() == 25);
    wait_until("the folders to be measured", || {
        details
            .measured_need(SortColumn::Type)
            .is_some_and(|need| need.typical == need.widest)
    });
    assert!(test.window.is_loading(), "the files are still to come");

    drop(files);
    test.wait_for_listing("the files");
    assert_eq!(test.names().len(), 45);
    wait_until("Type to show the files' types whole", || {
        shows_the_files_types_whole(&details)
    });
    assert!(!scrolls_sideways(&details));
    assert!(details.follows_unresized_widths());
}

/// Fit contents measures Name by the names it shows: with the extensions
/// of known types hidden, as Windows hides them by default, Name is as
/// wide as the names without them, and showing them (View › Show › File
/// name extensions) measures again, so Name widens to show them whole
/// rather than cutting them short; hiding them narrows it again. The
/// folder still follows the setting and nothing is saved.
///
/// parity: VIEW-076, VIEW-069
#[gtk::test]
fn file_name_extensions_shown_or_hidden_measure_name_again() {
    let fixture = Fixture::empty();
    for number in 0..20 {
        fixture.write(&format!("Meeting minutes of the example club {number:02}.txt"));
    }
    let fit_contents = PreferencesUpdate {
        unresized_column_widths: Some(UnresizedColumnWidths::FitContents),
        show_extensions: Some(false),
        ..PreferencesUpdate::default()
    };
    let test = TestWindow::open_with_skin_and_preferences(
        &fixture.uri(),
        &crate::test_support::harness::skin(),
        &fit_contents,
    );
    test.window.set_default_size(1200, 800);
    let details = test.window.folder_pane().details().clone();
    let name = details.column(SortColumn::Name).expect("a Name column");
    let whole = |text: &str| {
        column_widths::fitted_fixed_width(
            SortColumn::Name,
            f64::from(details.cell_text_layout(Some(text)).pixel_size().0),
        )
    };
    let with_extension = whole("Meeting minutes of the example club 19.txt");
    wait_until("Name as wide as most names", || {
        details
            .measured_need(SortColumn::Name)
            .is_some_and(|need| name.fixed_width() == need.wanted)
    });
    let hidden = name.fixed_width();
    assert!(
        hidden < with_extension,
        "the names are measured without \".txt\": {hidden} against {with_extension}"
    );

    test.activate("file-name-extensions", None);
    wait_until("Name to show the extensions whole", || {
        name.fixed_width() >= with_extension
    });
    assert!(details.follows_unresized_widths());
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved");

    test.activate("file-name-extensions", None);
    wait_until("Name to narrow again", || name.fixed_width() == hidden);
}

/// Only the title of the column sorted by keeps room for the sort
/// arrow, which the app's own titles draw after the label: Extension,
/// whose title "Extension" is wider than ".txt", is as wide as its title
/// alone while Name is sorted by, and gains the arrow's room once sorted
/// by Extension, measured again then; sorted by Name again, it gives the
/// room back. Windows' titles, which draw the arrow above the label,
/// measure nothing again when sorted.
///
/// parity: VIEW-076
#[gtk::test]
fn only_the_sorted_title_keeps_room_for_its_sort_arrow() {
    let fixture = fixture();
    let (test, details) = open(&fixture);
    show_extension(&details);
    let extension = details
        .column(SortColumn::Extension)
        .expect("an Extension column");
    wait_until("Extension to be measured", || {
        details.measured_need(SortColumn::Extension).is_some() && is_fitted_to_window(&details)
    });
    let unsorted = extension_title(&details);
    let texts = column_widths::fitted_fixed_width(
        SortColumn::Extension,
        details.widest_content(SortColumn::Extension),
    );
    assert!(
        unsorted > texts,
        "the title is wider than \".txt\": {unsorted} and {texts}"
    );
    assert_eq!(
        extension.fixed_width(),
        unsorted,
        "no room for an arrow it does not show"
    );

    sort_ascending(&details, SortColumn::Extension);
    wait_until("Extension to keep room for its arrow", || {
        extension_title(&details) > unsorted && extension.fixed_width() == extension_title(&details)
    });
    sort_ascending(&details, SortColumn::Name);
    wait_until("Extension to give the room back", || {
        extension.fixed_width() == unsorted
    });

    // Windows' titles draw the arrow above the label, in no room of its
    // own: sorting measures nothing again. The sorts are saved first, so
    // the settings the window follows are the ones changed here.
    settle(&test);
    test.change_preferences(&PreferencesUpdate {
        column_header_style: Some(ox_core::settings::ColumnHeaderStyle::Windows),
        ..PreferencesUpdate::default()
    });
    show_extension(&details);
    wait_until("Extension to be shown and measured", || {
        extension.is_visible() && details.measured_need(SortColumn::Extension).is_some()
    });
    wait_for(Duration::from_millis(500));
    wait_for_frames(&test.window, 3);
    let passes = details.measure_passes();
    sort_ascending(&details, SortColumn::Extension);
    wait_for(Duration::from_millis(500));
    wait_for_frames(&test.window, 3);
    assert_eq!(details.measure_passes(), passes, "nothing measured again");
    assert!(
        extension.fixed_width() >= extension_title(&details),
        "the title shows whole"
    );
}

/// A Downloads folder shaped like the owner's (2026-12-20): 248 files
/// with long dated names, subtitles of a few KB beside videos of about
/// 374 MB, documents, pictures, programs and a few tiny notes, all with
/// fictional names. The large files are sparse.
fn downloads_fixture() -> Fixture {
    let fixture = Fixture::empty();
    let kinds: [(&str, u64); 8] = [
        (".srt", 16_000),
        (".srt", 21_500),
        (".mkv", 382_956_000),
        (".pdf", 1_280_000),
        (".png", 212_000),
        (".mp4", 71_572_000),
        (".AppImage", 24_009_000),
        (".txt", 300),
    ];
    for number in 0..248_u64 {
        let (extension, size) = kinds[usize::try_from(number).expect("a small number") % kinds.len()];
        let name = format!(
            "2026.11.{:02}_{:02}-{:02} An example documentary about the fictional garden club, \
             part {number:03}{extension}",
            1 + number % 28,
            number % 24,
            number % 60
        );
        let file = std::fs::File::create(fixture.path(&name)).expect("a fixture file");
        file.set_len(size + number).expect("a sparse fixture file");
    }
    fixture
}

/// How far the columns reach past the end of the view the list is seen
/// in, in pixels: the end of the last shown title against the view's
/// width. 0 or less while every column is seen whole.
fn overflow(details: &DetailsView) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "a widget's width")]
    let end = titles_end(details, details).ceil() as i32;
    end - details.width()
}

/// The Size cells shown now, each with the width of the size it shows
/// as the cells draw it.
fn size_cells(details: &DetailsView) -> Vec<(gtk::Inscription, i32)> {
    descendants::<gtk::Inscription>(details.column_view())
        .into_iter()
        // Size's cells alone are right-aligned.
        .filter(|text| (text.xalign() - 1.0).abs() < 0.01 && text.text().is_some_and(|text| !text.is_empty()))
        .filter(|cell| cell.is_mapped() && cell.width() > 0)
        .map(|cell| {
            let text = cell.text().unwrap_or_default();
            let width = details.cell_text_layout(Some(&text)).pixel_size().0;
            (cell, width)
        })
        .collect()
}

/// The owner's Downloads beside a wide Details pane (2026-12-20), with
/// larger text: Fit window keeps every column inside a list as wide as
/// their narrowest widths, so Size's figures are not cut at the pane's
/// edge, and Size, the last column, is only as wide as its widest size,
/// the padding its cells draw, 12 pixels before the figures and 4 after
/// them as the last cell pads, and 2 so rounding never cuts a digit. It
/// kept 7 more, which ran the columns past such a list. The list fits
/// again when the Details pane closes, opens and gets wider, as long as
/// no divider was dragged.
///
/// parity: VIEW-076
#[gtk::test]
fn fitted_columns_stay_inside_the_list_beside_the_details_pane() {
    let skin = crate::test_support::harness::skin();
    let _restore = TextSizeGuard(skin.text_size());
    skin.set_text_size(crate::text_size::TextSize::from_percent(125));
    let fixture = downloads_fixture();
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1190, 800);
    test.open_details_pane();
    let details = test.window.folder_pane().details().clone();
    wait_until("the 248 files to be listed", || test.names().len() == 248);
    wait_until("the columns to be measured", || {
        details.measured_need(SortColumn::Size).is_some() && !size_cells(&details).is_empty()
    });
    let pane = test.window.details_pane();
    let size = details.column(SortColumn::Size).expect("a Size column");
    // Size's width for its widest size and the padding its cells draw
    // beside it, with 2 pixels for rounding.
    let snug = || {
        let (cell, _) = size_cells(&details).into_iter().next().expect("a Size cell");
        let padding = size.fixed_width() - cell.width();
        #[expect(clippy::cast_possible_truncation, reason = "a text's width")]
        let widest = details.widest_content(SortColumn::Size) as i32;
        column_widths::clamped_fixed_width(SortColumn::Size, widest + padding + 2)
            .max(details.title_width(SortColumn::Size))
    };
    let settled = |what: &str| {
        settle(&test);
        eprintln!(
            "{what}: list {} wide, columns {:?}, {} pixels past the list",
            details.width(),
            others(&details),
            overflow(&details)
        );
        assert!(
            overflow(&details) <= 0 && !scrolls_sideways(&details),
            "{what}: the columns reach {} pixels past the list, Size's figures cut",
            overflow(&details)
        );
        assert_eq!(
            size.fixed_width(),
            snug(),
            "{what}: Size as wide as its widest size and its cells' padding, or its title"
        );
        for (cell, text) in size_cells(&details) {
            assert!(
                cell.width() > text,
                "{what}: {:?} cut short in a cell {} wide",
                cell.text(),
                cell.width()
            );
        }
    };

    // A list just as wide as every column at its narrowest, as the
    // owner's beside a wide Details pane: Name and Date modified at their
    // titles', Type at its least and Size at its sizes'.
    settle(&test);
    let need = |column| details.measured_need(column).expect("measured");
    let narrowest: i32 = others(&details)
        .into_iter()
        .filter(|(column, _)| *column != SortColumn::Size)
        .map(|(column, _)| need(column).narrowest)
        .sum::<i32>()
        + need(SortColumn::Name).narrowest
        + snug();
    // A wider pane, as the owner's, then the window a few pixels
    // narrower or wider, the pane keeping the width given it.
    let list = || {
        wait_for(Duration::from_millis(300));
        wait_for_frames(&test.window, 3);
        details.column_view().width()
    };
    while list() > narrowest + 50 {
        pane.press_on_width_edge(gdk::Key::Left, true);
    }
    while list() > narrowest {
        pane.press_on_width_edge(gdk::Key::Left, false);
    }
    for _ in 0..4 {
        let room = list();
        if room == narrowest {
            break;
        }
        let (width, height) = test.window.default_size();
        test.window.set_default_size(width + narrowest - room, height);
    }
    assert_eq!(list(), narrowest, "the list as narrow as the columns");
    settled("the list as narrow as every column's narrowest");

    pane.press_on_width_edge(gdk::Key::Home, false);
    test.window.set_default_size(1190, 800);
    settled("beside the Details pane");
    test.activate("details-pane", None);
    wait_until("the Details pane to close", || !pane.is_visible());
    settled("the Details pane closed");
    test.activate("details-pane", None);
    wait_until("the Details pane to open", || pane.is_visible());
    settled("the Details pane open again");
    for _ in 0..2 {
        pane.press_on_width_edge(gdk::Key::Left, true);
    }
    settled("the Details pane wider");

    assert!(details.follows_unresized_widths());
    assert_eq!(saved_widths(&test, &fixture.uri()), None, "nothing saved");
}

/// A folder shaped like the owner's (2026-12-22): folders, then files of
/// a few thousand KB, all with fictional names. The files are sparse.
fn folders_then_files_fixture() -> Fixture {
    let fixture = Fixture::empty();
    for number in 0..18 {
        std::fs::create_dir(fixture.path(&format!("Example project {number:02}"))).expect("a fixture folder");
    }
    for number in 0..40_u64 {
        let file = std::fs::File::create(fixture.path(&format!("example drawing {number:02}.pdf")))
            .expect("a fixture file");
        file.set_len(4_177_000 + number * 148_000)
            .expect("a sparse fixture file");
    }
    fixture
}

/// The texts of the cells shown now that are cut short, in any column.
fn cut_texts(details: &DetailsView) -> Vec<String> {
    descendants::<gtk::Inscription>(details.column_view())
        .into_iter()
        .filter(|cell| cell.is_mapped() && cell.width() > 0)
        .filter_map(|cell| {
            let text = cell.text()?;
            let needed = details.cell_text_layout(Some(&text)).pixel_size().0;
            (needed > cell.width()).then(|| format!("{text}: {needed} in {}", cell.width()))
        })
        .collect()
}

/// Size All Columns to Fit Window gives the same widths wherever the
/// list is scrolled, and cuts no text while Name has room to spare, also
/// after a column was shown or moved while the rows were there: GTK then
/// put its cells at the end of the rows shown and in their place in the
/// rows made later, so Size's cells padded 12 pixels at their end in
/// some rows and 4 in others, and the sizes of the first were cut short
/// (the owner's report, 2026-12-22). So do Size All Columns to Fit and
/// the fit of one column.
///
/// parity: VIEW-076, VIEW-072
#[gtk::test]
fn the_fits_give_the_same_widths_wherever_the_list_is_scrolled() {
    use SortColumn::{Extension, Modified, Name, Size, Type};
    let skin = crate::test_support::harness::skin();
    let _restore = TextSizeGuard(skin.text_size());
    let fixture = folders_then_files_fixture();
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1400, 980);
    let details = test.window.folder_pane().details().clone();
    wait_until("the 58 items to be listed", || test.names().len() == 58);
    wait_until("the columns to fit the window", || is_fitted_to_window(&details));
    let scroll_to = |row: u32| {
        details
            .column_view()
            .scroll_to(row, None, gtk::ListScrollFlags::NONE, None);
        wait_for_frames(&test.window, 3);
    };
    let mut wrong = Vec::new();
    for percent in [100, 125, 150] {
        skin.set_text_size(crate::text_size::TextSize::from_percent(percent));
        settle(&test);
        for chosen in [
            vec![Modified, Type, Size],
            vec![Extension, Modified, Type, Size],
            vec![Size, Extension, Modified, Type],
            vec![Type, Modified, Size],
        ] {
            scroll_to(0);
            details.show_chosen_columns(chosen.clone());
            settle(&test);
            for command in ["fit-columns-to-window", "fit-all-columns"] {
                let mut widths = Vec::new();
                for row in [0, 30, 57] {
                    scroll_to(row);
                    test.activate(command, None);
                    let name = details.column(Name).expect("a Name column").fixed_width();
                    widths.push((name, others(&details)));
                    for seen in [0, 57] {
                        scroll_to(seen);
                        let at = format!("{percent} % {chosen:?} {command} at {row}, seen at {seen}");
                        wrong.extend(cut_texts(&details).iter().map(|cut| format!("{at}: {cut}")));
                    }
                }
                if widths.iter().any(|other| *other != widths[0]) {
                    wrong.push(format!("{percent} % {chosen:?} {command}: {widths:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
