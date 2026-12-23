// SPDX-License-Identifier: AGPL-3.0-only
//! Recent files and Recent locations as lists (SIDE-026): Date accessed
//! and File location right after Name, newest first, chosen, sorted and
//! remembered for each of the two lists alone; hidden folders and files,
//! more than 50 folders and folders on shares that are not connected are
//! listed too. Every name below is fictional.

use std::fs;
use std::time::Duration;

use ox_core::integration::FOLDER_CONTENT_TYPE;
use ox_core::location::{RECENT_LOCATIONS_URI, RECENT_URI};
use ox_core::settings::PreferencesUpdate;

use super::file_ops_support::require_private_trash;
use crate::app_context::add_to_desktop_history;
use crate::folder_view::details::column_text::cell_text;
use crate::folder_view::item::FileItem;
use crate::folder_view::recent_locations::{asked_about, clear_recent_locations, recent_folder_uris};
use crate::folder_view::sorting::{SortColumn, SortDirection};
use crate::icons::Art;
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};

/// Longer than the whole seconds the desktop's list keeps its times in.
const NEXT_SECOND: Duration = Duration::from_millis(1100);

/// A window over a new fixture, with an empty history of folders.
fn window_without_history() -> (Fixture, TestWindow) {
    require_private_trash();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    clear_recent_locations();
    (fixture, test)
}

/// Shows `place` in `test` and waits for its rows.
fn show(test: &TestWindow, place: &str) {
    test.activate("go-to", Some(place));
    wait_until("the recent list", || {
        test.window.current_uri().as_deref() == Some(place) && !test.window.is_loading()
    });
}

/// The titles shown, left to right.
fn shown_titles(test: &TestWindow) -> Vec<SortColumn> {
    let details = test.window.folder_pane().details();
    let order = details.column_order().into_iter();
    order
        .filter(|column| details.column(*column).is_some_and(|column| column.is_visible()))
        .collect()
}

/// The item called `name`.
fn item(test: &TestWindow, name: &str) -> FileItem {
    test.window
        .folder_model()
        .item(test.position_of(name))
        .expect("the row")
}

/// The columns saved for `place`.
fn saved_columns(test: &TestWindow, place: &str) -> Vec<String> {
    let preferences = test.context.settings_data().preferences;
    preferences
        .view_in(place, None)
        .details_columns
        .unwrap_or_default()
}

/// Recent locations shows when each folder was last visited and where it
/// is, and starts with the newest visit on top and the arrow on Date
/// accessed. Sorted by another title, the Sort menu's and a real click on
/// the title of Date accessed bring the newest visit back to the top.
///
/// parity: SIDE-026, VIEW-033
#[gtk::test]
fn recent_locations_returns_to_the_newest_visit_on_top() {
    let mut pointer = Pointer::connect();
    let (fixture, test) = window_without_history();
    fs::create_dir(fixture.path("Archive")).expect("fixture subfolder");
    add_to_desktop_history(&fixture.uri_of("Archive"), FOLDER_CONTENT_TYPE);
    wait_for(NEXT_SECOND);
    add_to_desktop_history(&fixture.uri_of("Documents"), FOLDER_CONTENT_TYPE);
    show(&test, RECENT_LOCATIONS_URI);
    wait_until("the two folders", || test.names() == ["Documents", "Archive"]);

    let details = test.window.folder_pane().details().clone();
    assert_eq!(
        shown_titles(&test),
        [
            SortColumn::Name,
            SortColumn::Accessed,
            SortColumn::FileLocation,
            SortColumn::Modified,
            SortColumn::Type,
        ]
    );
    let documents = item(&test, "Documents");
    let dates = details.date_style();
    assert!(!cell_text(SortColumn::Accessed, &documents, dates).is_empty());
    assert_eq!(
        cell_text(SortColumn::FileLocation, &documents, dates),
        fixture.root().to_string_lossy()
    );
    let newest_first = || {
        details
            .primary_sort()
            .map(|order| (order.column, order.direction))
            == Some((SortColumn::Accessed, SortDirection::Descending))
    };
    assert!(newest_first(), "{:?}", details.primary_sort());

    test.activate("sort", Some("name"));
    test.activate("direction", Some("ascending"));
    assert_eq!(test.names(), ["Archive", "Documents"]);
    test.activate("sort", Some("accessed"));
    assert!(newest_first(), "the Sort menu: {:?}", details.primary_sort());
    assert_eq!(test.names(), ["Documents", "Archive"]);

    test.activate("sort", Some("name"));
    test.activate("direction", Some("ascending"));
    wait_for_frames(&test.window, 3);
    let header = details.header().expect("column titles");
    let x = details.title_middle(SortColumn::Accessed).expect("the title");
    let point = screen_point(&mut pointer, &header, (x, 10.0), (720, 500));
    let click = |pointer: &mut Pointer| {
        pointer.move_to(point.0, point.1);
        pointer.press(Button::Primary);
        pointer.release(Button::Primary);
    };
    click(&mut pointer);
    wait_until("the click to sort newest first", newest_first);
    assert_eq!(test.names(), ["Documents", "Archive"]);
    wait_for(NEXT_SECOND);
    click(&mut pointer);
    wait_until("a second click to turn the order round", || {
        details.primary_sort().map(|order| order.direction) == Some(SortDirection::Ascending)
    });
    assert_eq!(test.names(), ["Archive", "Documents"]);
    pointer.move_to(720, 500);
}

/// Recent files names the folder of the file a row stands for, not the
/// list's own address, and lists a hidden file while hidden items are
/// off.
///
/// parity: SIDE-026
#[gtk::test]
fn recent_files_shows_where_its_files_are() {
    let (fixture, test) = window_without_history();
    for name in ["plan.txt", ".draft.txt"] {
        let relative = format!("Documents/{name}");
        fs::write(fixture.path(&relative), b"Synthetic plan\n").expect("fixture file");
        add_to_desktop_history(&fixture.uri_of(&relative), "text/plain");
    }
    show(&test, RECENT_URI);
    wait_until("the files", || {
        ["plan.txt", ".draft.txt"]
            .iter()
            .all(|name| test.names().contains(&(*name).to_owned()))
    });
    assert_eq!(
        shown_titles(&test),
        [
            SortColumn::Name,
            SortColumn::Accessed,
            SortColumn::FileLocation,
            SortColumn::Modified,
            SortColumn::Type,
            SortColumn::Size,
        ]
    );
    let dates = test.window.folder_pane().details().date_style();
    let plan = item(&test, "plan.txt");
    assert_eq!(
        cell_text(SortColumn::FileLocation, &plan, dates),
        fixture.path("Documents").to_string_lossy()
    );
    assert!(item(&test, ".draft.txt").entry().is_hidden);
}

/// A column hidden in one of the lists stays hidden there when it is
/// shown again; the other list and ordinary folders keep theirs.
///
/// parity: SIDE-026, VIEW-033
#[gtk::test]
fn each_recent_list_remembers_its_own_columns() {
    let (fixture, test) = window_without_history();
    show(&test, RECENT_LOCATIONS_URI);
    test.activate("details-column", Some("fileLocation"));
    wait_until("the choice to be saved", || {
        saved_columns(&test, RECENT_LOCATIONS_URI) == ["accessed", "modified", "type"]
    });
    let without_location = [
        SortColumn::Name,
        SortColumn::Accessed,
        SortColumn::Modified,
        SortColumn::Type,
    ];
    assert_eq!(shown_titles(&test), without_location);

    test.window.navigate(&fixture.uri()).expect("a folder");
    test.wait_for_listing("the folder");
    assert_eq!(
        shown_titles(&test),
        [
            SortColumn::Name,
            SortColumn::Modified,
            SortColumn::Type,
            SortColumn::Size,
        ]
    );
    assert_eq!(
        saved_columns(&test, RECENT_URI),
        ["accessed", "fileLocation", "modified", "type", "size"]
    );
    show(&test, RECENT_LOCATIONS_URI);
    assert_eq!(shown_titles(&test), without_location);
}

/// A changed setting, which has the window show the folder's columns
/// again, leaves the list its own.
///
/// parity: SIDE-026
#[gtk::test]
fn a_changed_setting_leaves_the_list_its_columns() {
    let (_fixture, test) = window_without_history();
    show(&test, RECENT_LOCATIONS_URI);
    let titles = shown_titles(&test);
    assert!(titles.contains(&SortColumn::Accessed), "{titles:?}");
    let show_hidden = PreferencesUpdate {
        show_hidden: Some(true),
        ..PreferencesUpdate::default()
    };
    test.context
        .update_preferences(show_hidden, |result| result.expect("saved"));
    wait_until("hidden items to show", || {
        test.context.settings_data().preferences.show_hidden
    });
    wait_for_frames(&test.window, 3);
    assert_eq!(shown_titles(&test), titles);
}

/// A visited folder is listed whether its name or a folder above it is
/// hidden, drawn as a hidden item, while hidden items stay hidden in the
/// folders themselves.
///
/// parity: SIDE-026, VIEW-026
#[gtk::test]
fn a_visited_hidden_folder_is_listed() {
    let (fixture, test) = window_without_history();
    fs::create_dir_all(fixture.path(".settings/mail/.profile")).expect("fixture subfolders");
    test.context.change_settings(
        Box::new(|settings| {
            settings
                .update_preferences(&PreferencesUpdate {
                    show_hidden: Some(false),
                    ..PreferencesUpdate::default()
                })
                .map(|_| ())
        }),
        |_| {},
    );
    for folder in [".settings", ".settings/mail", ".settings/mail/.profile"] {
        add_to_desktop_history(&fixture.uri_of(folder), FOLDER_CONTENT_TYPE);
    }
    show(&test, RECENT_LOCATIONS_URI);
    wait_until("the hidden folders", || test.names().len() == 3);
    assert!(!test.window.folder_model().shows_hidden());
    assert!(item(&test, ".profile").entry().is_hidden, "drawn as one");
    assert!(!item(&test, "mail").entry().is_hidden);

    test.window.navigate(&fixture.uri()).expect("a folder");
    test.wait_for_listing("the folder");
    assert!(!test.names().contains(&".settings".to_owned()));
}

/// More than 50 folders are listed, and one that is gone is not.
///
/// parity: SIDE-026
#[gtk::test]
fn all_visited_folders_are_listed_but_those_that_are_gone() {
    let (fixture, test) = window_without_history();
    for number in 0..70 {
        let name = format!("Project {number}");
        fs::create_dir(fixture.path(&name)).expect("fixture subfolder");
        add_to_desktop_history(&fixture.uri_of(&name), FOLDER_CONTENT_TYPE);
    }
    fs::remove_dir(fixture.path("Project 69")).expect("fixture subfolder");
    show(&test, RECENT_LOCATIONS_URI);
    wait_until("the folders", || !test.names().is_empty());
    assert_eq!(test.names().len(), 69);
    assert!(!test.names().contains(&"Project 69".to_owned()));
}

/// Folders on a share that is not connected are listed without asking
/// their server, with the icons of the network; a folder of this computer
/// keeps the plain one.
///
/// parity: SIDE-026, NET-004
#[gtk::test]
fn folders_on_an_unconnected_share_are_listed_without_asking_it() {
    let (fixture, test) = window_without_history();
    let share = "smb://harbornas.invalid/projects";
    let folder = "smb://harbornas.invalid/projects/Harbour%20plans";
    for uri in [share, folder, &fixture.uri_of("Documents")] {
        add_to_desktop_history(uri, FOLDER_CONTENT_TYPE);
    }
    show(&test, RECENT_LOCATIONS_URI);
    wait_until("the folders", || test.names().len() == 3);

    let asked = asked_about();
    assert!(asked.contains(&fixture.uri_of("Documents")), "{asked:?}");
    assert!(!asked.iter().any(|uri| uri.starts_with("smb:")), "{asked:?}");
    let plans = item(&test, "Harbour plans");
    assert_eq!(plans.entry().uri, folder);
    assert_eq!(Art::for_entry(plans.entry()), Art::SHARE);
    let dates = test.window.folder_pane().details().date_style();
    assert_eq!(
        cell_text(SortColumn::FileLocation, &plans, dates),
        "\\\\harbornas.invalid\\projects"
    );
    assert!(matches!(
        Art::for_entry(item(&test, "projects").entry()),
        Art::Network(_)
    ));
    assert_eq!(Art::for_entry(item(&test, "Documents").entry()), Art::Folder);
}

/// Every visit counts, also one with Back: the folder gone back to is the
/// newest again.
///
/// parity: SIDE-026, OPEN-025
#[gtk::test]
fn going_back_to_a_folder_is_a_visit() {
    let (fixture, test) = window_without_history();
    fs::create_dir(fixture.path("Archive")).expect("fixture subfolder");
    for folder in ["Archive", "Documents"] {
        test.window.navigate(&fixture.uri_of(folder)).expect("a folder");
        test.wait_for_listing(folder);
        wait_for(NEXT_SECOND);
    }
    let newest = |count: usize| recent_folder_uris().into_iter().take(count).collect::<Vec<_>>();
    assert_eq!(
        newest(2),
        [fixture.uri_of("Documents"), fixture.uri_of("Archive")]
    );
    test.activate("back", None);
    wait_until("the first folder again", || {
        test.window.current_uri() == Some(fixture.uri_of("Archive")) && !test.window.is_loading()
    });
    wait_until("the visit to be recorded", || {
        newest(2) == [fixture.uri_of("Archive"), fixture.uri_of("Documents")]
    });
}

/// While the desktop remembers nothing, Recent locations is empty and no
/// folder is even asked about.
///
/// parity: SIDE-026, SAFE-022
#[gtk::test]
fn recent_locations_is_empty_while_the_desktop_remembers_nothing() {
    let (fixture, test) = window_without_history();
    add_to_desktop_history(&fixture.uri_of("Documents"), FOLDER_CONTENT_TYPE);
    add_to_desktop_history("smb://harbornas.invalid/projects", FOLDER_CONTENT_TYPE);
    asked_about();
    let settings = gtk::Settings::default().expect("the display's settings");
    settings.set_gtk_recent_files_enabled(false);
    show(&test, RECENT_LOCATIONS_URI);
    let (names, asked) = (test.names(), asked_about());
    settings.set_gtk_recent_files_enabled(true);
    assert!(names.is_empty(), "{names:?}");
    assert!(asked.is_empty(), "{asked:?}");
}
