// SPDX-License-Identifier: AGPL-3.0-only
//! Recent files and Recent locations as lists (SIDE-026): Date accessed
//! and File location right after Name, newest first, chosen, sorted and
//! remembered for each of the two lists alone; hidden folders and files,
//! more than 50 folders and folders on shares that are not connected are
//! listed too. Every name below is fictional.

use std::cell::{Cell, RefCell};
use std::fs;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::entry::Entry;
use ox_core::integration::FOLDER_CONTENT_TYPE;
use ox_core::location::{RECENT_LOCATIONS_URI, RECENT_URI};
use ox_core::places::NetworkKind;
use ox_core::settings::PreferencesUpdate;

use super::file_ops_support::require_private_trash;
use crate::app_context::add_to_desktop_history;
use crate::folder_view::details::column_text::cell_text;
use crate::folder_view::item::FileItem;
use crate::folder_view::loader::list_recent_locations;
use crate::folder_view::recent_locations::{
    answer_after, asked_about, clear_recent_locations, pretend_mount_at, recent_folder_uris, NetworkPlaces,
};
use crate::folder_view::sorting::{SortColumn, SortDirection};
use crate::icons::{Art, Connection};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::held::{hold, lookup_key};
use crate::test_support::mounted_volume;
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::volumes::VolumeKind;
use crate::window::menu_popover::MenuPopover;
use crate::window::widget_tree::descendants;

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
    wait_until("the folders", || test.names().len() == 69);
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
    let unconnected = Art::for_network_location(NetworkKind::Share, "", Connection::from_mounted(false));
    assert_eq!(Art::for_entry(plans.entry()), unconnected);
    let dates = test.window.folder_pane().details().date_style();
    assert_eq!(
        cell_text(SortColumn::FileLocation, &plans, dates),
        "\\\\harbornas.invalid\\projects"
    );
    assert_eq!(Art::for_entry(item(&test, "projects").entry()), unconnected);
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

/// Whether each folder called `names` is listed with its Date modified,
/// which only the folder itself tells.
fn are_dated(test: &TestWindow, names: &[&str]) -> bool {
    let listed = test.names();
    names
        .iter()
        .all(|name| listed.contains(&(*name).to_owned()) && item(test, name).entry().modified.is_some())
}

/// A disk that takes its time for each folder, and for all of them longer
/// than the list waits for an answer, still has every folder listed with
/// its date, and none that is gone.
///
/// parity: SIDE-026
#[gtk::test]
fn a_slow_disk_has_every_folder_listed_whole() {
    let (fixture, test) = window_without_history();
    let names: Vec<String> = (0..24).map(|number| format!("Project {number}")).collect();
    for name in &names {
        fs::create_dir(fixture.path(name)).expect("fixture subfolder");
        add_to_desktop_history(&fixture.uri_of(name), FOLDER_CONTENT_TYPE);
    }
    fs::remove_dir(fixture.path("Project 23")).expect("fixture subfolder");
    answer_after(Duration::from_millis(100));
    show(&test, RECENT_LOCATIONS_URI);
    answer_after(Duration::ZERO);
    let there: Vec<&str> = names[..23].iter().map(String::as_str).collect();
    assert_eq!(test.names().len(), 23, "{:?}", test.names());
    assert!(are_dated(&test, &there));
}

/// A drive that hangs holds up no folder elsewhere: its folders are
/// listed by their address, only a few of them are asked, and none again
/// with F5. Once it answers, their rows are filled in, a folder that is
/// gone leaves the list, and the selection stays.
///
/// parity: SIDE-026
#[gtk::test]
fn a_drive_that_hangs_holds_up_no_folder_elsewhere() {
    let (fixture, test) = window_without_history();
    let hanging = ["Reports", "Drafts", "Photos", "Letters", "Music", "Gone"];
    for name in hanging {
        fs::create_dir_all(fixture.path(&format!("Drive/{name}"))).expect("fixture subfolder");
        add_to_desktop_history(&fixture.uri_of(&format!("Drive/{name}")), FOLDER_CONTENT_TYPE);
    }
    fs::remove_dir(fixture.path("Drive/Gone")).expect("fixture subfolder");
    fs::create_dir(fixture.path("Old")).expect("fixture subfolder");
    add_to_desktop_history(&fixture.uri_of("Old"), FOLDER_CONTENT_TYPE);
    fs::remove_dir(fixture.path("Old")).expect("fixture subfolder");
    add_to_desktop_history(&fixture.uri_of("Documents"), FOLDER_CONTENT_TYPE);
    pretend_mount_at(Some(fixture.path("Drive")));
    let holds = hanging.map(|name| hold(&lookup_key(&fixture.uri_of(&format!("Drive/{name}")))));
    asked_about();
    show(&test, RECENT_LOCATIONS_URI);

    assert_eq!(test.names().len(), 7, "{:?}", test.names());
    assert!(are_dated(&test, &["Documents"]));
    assert!(!test.names().contains(&"Old".to_owned()));
    let asked_on_drive = || {
        let asked = asked_about();
        asked.iter().filter(|uri| uri.contains("/Drive/")).count()
    };
    assert_eq!(asked_on_drive(), 4);
    super::file_ops_support::select_names(&test, &["Reports"]);
    test.activate("refresh", None);
    wait_until("the list again", || !test.window.is_loading());
    assert_eq!(asked_on_drive(), 0, "none is asked again while it hangs");
    assert_eq!(test.names().len(), 7, "{:?}", test.names());

    super::file_ops_support::select_names(&test, &["Photos"]);
    drop(holds);
    wait_until("the rows to be filled in", || are_dated(&test, &hanging[..5]));
    wait_until("the folder that is gone to leave", || test.names().len() == 6);
    assert_eq!(test.selected_names(), ["Photos"]);
    pretend_mount_at(None);
}

/// A folder behind a link to a drive that hangs is asked once, however
/// often the list is opened: the other folders of the drive the link is
/// on keep their dates. Its answer reaches the list open by then.
///
/// parity: SIDE-026
#[gtk::test]
fn a_folder_that_is_still_asked_is_not_asked_again() {
    let (fixture, test) = window_without_history();
    for name in ["Linked", "Plans", "Gone"] {
        fs::create_dir(fixture.path(name)).expect("fixture subfolder");
        add_to_desktop_history(&fixture.uri_of(name), FOLDER_CONTENT_TYPE);
    }
    fs::remove_dir(fixture.path("Gone")).expect("fixture subfolder");
    let linked = fixture.uri_of("Linked");
    let held = hold(&lookup_key(&linked));
    asked_about();
    let mut asked = Vec::new();
    for _ in 0..5 {
        show(&test, RECENT_LOCATIONS_URI);
        asked.extend(asked_about());
        assert!(!test.names().contains(&"Gone".to_owned()));
        assert!(are_dated(&test, &["Plans"]));
        assert!(!are_dated(&test, &["Linked"]));
        show(&test, &fixture.uri());
    }
    assert_eq!(asked.iter().filter(|uri| **uri == linked).count(), 1);

    show(&test, RECENT_LOCATIONS_URI);
    drop(held);
    wait_until("the answer", || are_dated(&test, &["Linked"]));
}

/// The items of a folder known by its address alone are not counted, as
/// its mount may hang.
///
/// parity: SIDE-026, VIEW-037
#[gtk::test]
fn a_folder_that_does_not_answer_is_not_counted() {
    let (fixture, test) = window_without_history();
    super::views::save_item_counts(&test, true);
    let reports = fixture.uri_of("Reports");
    fs::create_dir(fixture.path("Reports")).expect("fixture subfolder");
    for uri in [&reports, &fixture.uri_of("Documents")] {
        add_to_desktop_history(uri, FOLDER_CONTENT_TYPE);
    }
    let held = hold(&lookup_key(&reports));
    show(&test, RECENT_LOCATIONS_URI);
    wait_until("the other folder to be counted", || {
        item(&test, "Documents").item_count().is_some()
    });
    wait_for(Duration::from_millis(200));
    assert_eq!(item(&test, "Reports").item_count(), None);
    drop(held);
    wait_until("the folder to be counted", || {
        item(&test, "Reports").item_count().is_some()
    });
}

/// A drive that answers again while another is still being listed has its
/// rows filled in as well.
///
/// parity: SIDE-026
#[gtk::test]
fn an_answer_before_the_list_ends_is_not_lost() {
    let (fixture, _test) = window_without_history();
    for number in 0..40 {
        let name = format!("Project {number}");
        fs::create_dir(fixture.path(&name)).expect("fixture subfolder");
        add_to_desktop_history(&fixture.uri_of(&name), FOLDER_CONTENT_TYPE);
    }
    fs::create_dir_all(fixture.path("Drive/Reports")).expect("fixture subfolder");
    let reports = fixture.uri_of("Drive/Reports");
    add_to_desktop_history(&reports, FOLDER_CONTENT_TYPE);
    pretend_mount_at(Some(fixture.path("Drive")));
    let held = hold(&lookup_key(&reports));
    answer_after(Duration::from_millis(150));
    // Whether the folder's row had a date, each time it was handed over.
    let handed = Rc::new(RefCell::new(Vec::new()));
    let note = |is_late: bool| {
        let (handed, reports) = (Rc::clone(&handed), reports.clone());
        move |row: &Entry| {
            if row.uri == reports {
                handed.borrow_mut().push((is_late, row.modified.is_some()));
            }
        }
    };
    let (note_row, note_late) = (note(false), note(true));
    let ended = Rc::new(Cell::new(false));
    let _listing = list_recent_locations(
        NetworkPlaces::default(),
        move |rows| rows.iter().for_each(&note_row),
        glib::clone!(
            #[strong]
            ended,
            move |_| ended.set(true)
        ),
        move |late| {
            late.iter()
                .filter_map(|(_, row)| row.as_ref())
                .for_each(&note_late);
        },
    );
    wait_until("the row by its address", || !handed.borrow().is_empty());
    drop(held);
    wait_for(Duration::from_millis(100));
    assert!(!ended.get(), "the other folders are still asked");
    wait_until("the listing to end", || ended.get());
    wait_until("the answer", || handed.borrow().len() == 2);
    assert_eq!(*handed.borrow(), [(false, false), (true, true)]);
    answer_after(Duration::ZERO);
    pretend_mount_at(None);
}

/// Turning the desktop's memory off while the folders are still asked
/// keeps what the listing was reading to itself. A window lists again then,
/// so the listing is asked here.
///
/// parity: SIDE-026, SAFE-022
#[gtk::test]
fn nothing_is_listed_once_the_desktop_stops_remembering() {
    let (fixture, _test) = window_without_history();
    let documents = fixture.uri_of("Documents");
    add_to_desktop_history(&documents, FOLDER_CONTENT_TYPE);
    let held = hold(&lookup_key(&documents));
    let (listed, ended) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));
    let _listing = list_recent_locations(
        NetworkPlaces::default(),
        glib::clone!(
            #[strong]
            listed,
            move |rows| listed.set(listed.get() + rows.len())
        ),
        glib::clone!(
            #[strong]
            ended,
            move |_| ended.set(true)
        ),
        |_| {},
    );
    wait_until("the folder to be asked", || asked_about().contains(&documents));
    let settings = gtk::Settings::default().expect("the display's settings");
    settings.set_gtk_recent_files_enabled(false);
    drop(held);
    wait_until("the listing to end", || ended.get());
    settings.set_gtk_recent_files_enabled(true);
    assert_eq!(listed.get(), 0);
}

/// Recent locations is listed again when a share is connected or
/// disconnected while it shows: its folders take the share's new state.
///
/// parity: SIDE-026, NET-004
#[gtk::test]
fn a_share_that_comes_or_goes_lists_the_folders_again() {
    let (_fixture, test) = window_without_history();
    let share = "smb://harbornas.invalid/projects";
    add_to_desktop_history(&format!("{share}/Plans"), FOLDER_CONTENT_TYPE);
    test.window
        .imp()
        .volumes
        .replace(vec![mounted_volume("projects", share, VolumeKind::Drive)]);
    show(&test, RECENT_LOCATIONS_URI);
    wait_until("the folder", || test.names() == ["Plans"]);
    assert_eq!(Art::for_entry(item(&test, "Plans").entry()), Art::SHARE);
    asked_about();

    // The monitor knows of no such share, so it is gone.
    test.window.volumes_changed();
    let unconnected = Art::for_network_location(NetworkKind::Share, "", Connection::from_mounted(false));
    wait_until("the red cross", || {
        test.names() == ["Plans"] && Art::for_entry(item(&test, "Plans").entry()) == unconnected
    });
    assert!(asked_about().is_empty(), "the server is not asked");
}

/// A drive signal that connects or disconnects nothing, as one about its
/// name, does not ask the folders again.
///
/// parity: SIDE-026
#[gtk::test]
fn a_drive_signal_that_mounts_nothing_asks_no_folder() {
    let (fixture, test) = window_without_history();
    add_to_desktop_history(&fixture.uri_of("Documents"), FOLDER_CONTENT_TYPE);
    test.window.volumes_changed();
    show(&test, RECENT_LOCATIONS_URI);
    assert_eq!(asked_about(), [fixture.uri_of("Documents")]);
    test.window.volumes_changed();
    wait_until("the page to be still", || !test.window.is_loading());
    assert!(asked_about().is_empty());
}

/// The command bar's Sort menu offers Date accessed at its top in the
/// recent lists and leaves it under More elsewhere, also after going back.
///
/// parity: SIDE-026, VIEW-019
#[gtk::test]
fn the_sort_menu_follows_the_place() {
    let (fixture, test) = window_without_history();
    let offers_access = || {
        descendants::<gtk::MenuButton>(&test.window)
            .iter()
            .filter_map(|button| button.popover().and_downcast::<MenuPopover>())
            .map(|menu| menu.items_labels())
            .find(|labels| labels.contains(&"Group by".to_owned()))
            .expect("the command bar has Sort")
            .contains(&"Date accessed".to_owned())
    };
    assert!(!offers_access());
    show(&test, RECENT_LOCATIONS_URI);
    assert!(offers_access());
    test.window.navigate(&fixture.uri()).expect("a folder");
    test.wait_for_listing("the folder");
    assert!(!offers_access());
}
