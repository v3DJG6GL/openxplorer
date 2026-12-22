// SPDX-License-Identifier: AGPL-3.0-only
//! What an archive holds in Quick preview, the Preview pane and the
//! Details pane (#93): a click on a folder opens it in place, the line
//! above leads back, the columns and the line fit the width, the keys, an
//! archive that has no list, and "Archive contents" off, as in Windows.
//! Every archive is a fictional one the test writes.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use ox_core::settings::PreferencesUpdate;

use super::enlarged_preview::{click_at, expand, on_screen, press, LaterReads};
use super::enlarged_preview_look::resize;
use super::geometry::laid_out_with_details_pane;
use super::icons::ContrastGuard;
use super::preview_zoom::{preview_window, write_picture};
use super::shift_f10_keys::tap_with;
use crate::properties::PropertiesWindow;
use crate::test_support::harness::{
    capture, descendants, shown_texts, skin, wait_for, wait_for_frames, wait_until, Fixture, LeftToRight,
    TestWindow, ThemeGuard,
};
use crate::test_support::office_documents::{zip_entries, Entry};
use crate::test_support::pointer::{Button, Pointer};
use crate::window::archive_list::{ArchiveList, ArchiveRow};
use crate::window::quick_preview::Shows;
use ox_core::settings::Theme;

/// A time as DOS writes it.
fn dos(day: u32, month: u32, hour: u32, minute: u32) -> u32 {
    ((46 << 9 | month << 5 | day) << 16) | (hour << 11 | minute << 5)
}

/// A member of `kilobytes`, a folder when its name ends with `/`; its data
/// is never read, so it has none.
fn member(name: &str, kilobytes: u32, changed: u32) -> Entry {
    Entry {
        name: name.to_owned(),
        crc: 0,
        size: kilobytes * 1024,
        method: 0,
        changed,
        is_encrypted: false,
        bytes: Vec::new(),
    }
}

/// The archive of the approved mockup, three folders deep.
fn write_lake_trip(fixture: &Fixture) {
    let evening = dos(14, 8, 19, 42);
    let mut members = vec![
        member("Documents/", 0, evening),
        member("Documents/Hotel booking.pdf", 344, dos(20, 7, 14, 12)),
        member("Documents/Insurance.pdf", 88, dos(20, 7, 14, 20)),
        member("Maps/", 0, dos(2, 8, 10, 15)),
        member("Maps/Harbour.png", 1902, dos(2, 8, 10, 2)),
        member("Photos/", 0, evening),
        member("Photos/Day 1/", 0, dos(8, 8, 21, 10)),
        member("Photos/Day 1/Originals/", 0, dos(8, 8, 21, 10)),
        member("Photos/Day 2/", 0, dos(9, 8, 22, 46)),
        member("Photos/Day 3/", 0, dos(10, 8, 20, 31)),
        member("Photos/Album cover.jpg", 2890, evening),
        member("Photos/Harbour at dusk.jpg", 3482, evening),
        member("Photos/Sunrise timelapse.mp4", 49_357, dos(10, 8, 5, 58)),
        member("Receipts/", 0, dos(15, 8, 8, 3)),
        member("Budget.ods", 18, dos(12, 8, 21, 30)),
        member("Evening talk.pptx", 14_951, dos(13, 8, 17, 5)),
        member("Ferry timetable.pdf", 1147, dos(1, 8, 9, 0)),
        member("Read me.txt", 1, dos(15, 8, 8, 10)),
        member("Route.gpx", 212, dos(11, 8, 18, 44)),
    ];
    let photo = |folder: &str, name: &str, count: u32| -> Vec<Entry> {
        (1..=count)
            .map(|index| {
                let name = format!("Photos/{folder}/{name}{index:02}.jpg");
                let changed = dos(8 + index % 5, 8, 9 + index % 9, index * 7 % 60);
                member(&name, 2100 + index * 397 % 1900, changed)
            })
            .collect()
    };
    members.extend(photo("Day 1", "Lake photo ", 14));
    members.extend(photo("Day 1/Originals", "IMG_20", 39));
    members.extend(photo("Day 2", "Ferry photo ", 8));
    members.extend(photo("Day 3", "Market photo ", 5));
    std::fs::write(fixture.path("Lake trip.zip"), zip_entries(&members)).expect("the archive");
}

/// An archive whose files are encrypted; their names are not.
fn write_contracts(fixture: &Fixture) {
    let mut members = vec![
        member("Drafts/", 0, dos(3, 3, 11, 20)),
        member("Lease.pdf", 612, dos(1, 3, 9, 12)),
        member("Notes.txt", 1, dos(3, 3, 11, 22)),
        member("Service agreement.docx", 188, dos(2, 3, 16, 40)),
        member("Terms.pdf", 420, dos(2, 3, 16, 44)),
    ];
    for file in &mut members[1..] {
        file.is_encrypted = true;
    }
    std::fs::write(fixture.path("Contracts.zip"), zip_entries(&members)).expect("the archive");
}

/// A 7z whose names are encrypted too: its headers say AES-256 for the
/// header itself, whose data is made up.
fn write_locked_names(fixture: &Fixture, name: &str) {
    let mut bytes = b"7z\xbc\xaf'\x1c\x00\x04\xac\xfb\x1a> \x00\x00\x00\x00\x00\x00\x00\x1a\x00\x00\x00\x00\x00\x00\x00\xd9\xc3\xec\x94".to_vec();
    bytes.extend([0x5a; 32]);
    bytes.extend(
        b"\x17\x06\x00\x01\x09 \x00\x07\x0b\x01\x00\x01$\x06\xf1\x07\x01\x02\x13\x00\x0c \x00\x08\x00\x00",
    );
    std::fs::write(fixture.path(name), bytes).expect("the archive");
}

/// More files than are listed, and two names that leave the archive.
fn write_logs(fixture: &Fixture) {
    let mut members: Vec<Entry> = (0..12_480)
        .map(|index| {
            let name = format!("logs/2026/log-{index:05}.txt");
            member(&name, 4 + index % 90, dos(1, 9, 8 + index % 12, index % 60))
        })
        .collect();
    members.push(member("logs/2026/../../../escape.txt", 1, dos(1, 9, 8, 0)));
    members.push(member("/etc/escape.txt", 1, dos(1, 9, 8, 0)));
    std::fs::write(fixture.path("Sources.zip"), zip_entries(&members)).expect("the archive");
}

/// Quick preview's list of the archive `name`, once it shows.
fn quick_list(test: &TestWindow, name: &str) -> ArchiveList {
    assert!(test.window.open_quick_preview(test.position_of(name)));
    wait_until("the archive's list", || {
        test.window.quick_preview_name().as_deref() == Some(name)
            && test.window.quick_archive_list().is_some()
    });
    wait_for_frames(&test.window, 3);
    test.window.quick_archive_list().expect("the list")
}

/// The pane's list of the archive `name`, once it shows.
fn pane_list(test: &TestWindow, name: &str) -> ArchiveList {
    test.select_named(name);
    let of_it = || {
        let list = test.window.details_pane().archive_list();
        list.filter(|list| list.name() == name)
    };
    wait_until("the archive's list in the pane", || of_it().is_some());
    wait_for_frames(&test.window, 3);
    of_it().expect("the list")
}

/// The row named `name`.
fn row(list: &ArchiveList, name: &str) -> ArchiveRow {
    wait_until(name, || {
        list.shown_rows().iter().any(|row| row.texts()[0] == name)
    });
    let rows = list.shown_rows();
    rows.into_iter()
        .find(|row| row.texts()[0] == name)
        .expect("the row")
}

/// The names of the rows shown.
fn names(list: &ArchiveList) -> Vec<String> {
    list.shown_rows()
        .iter()
        .map(|row| row.texts()[0].clone())
        .collect()
}

/// The way in the line above, and its count.
fn way(list: &ArchiveList) -> (String, String) {
    let (_, names, count) = list.shown_line();
    (names.join(" > "), count)
}

fn wait_for_way(list: &ArchiveList, shown: &str) {
    wait_until(shown, || way(list).0 == shown);
    wait_for_frames(list, 2);
}

/// The list's button named `name`.
fn line_button(list: &ArchiveList, name: &str) -> gtk::Button {
    descendants::<gtk::Button>(list)
        .into_iter()
        .filter(WidgetExt::is_mapped)
        .find(|button| button.tooltip_text().is_some_and(|tip| tip.starts_with(name)))
        .expect("the button")
}

/// parity: PROP-045
#[gtk::test]
fn a_click_opens_a_folder_in_quick_preview_and_the_line_leads_back() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 1280, 900);
    let mut pointer = Pointer::connect();
    let list = quick_list(&test, "Lake trip.zip");

    assert_eq!(way(&list), (String::new(), "9 items".to_owned()));
    assert_eq!(
        names(&list),
        [
            "Documents",
            "Maps",
            "Photos",
            "Receipts",
            "Budget.ods",
            "Evening talk.pptx",
            "Ferry timetable.pdf",
            "Read me.txt",
            "Route.gpx"
        ]
    );
    let timetable = row(&list, "Ferry timetable.pdf");
    assert_eq!(timetable.texts()[2], "1,147\u{a0}KB");
    assert_eq!(timetable.marks(), (false, false));
    assert_eq!(
        timetable.tooltip_text().as_deref(),
        Some("Ferry timetable.pdf\n1,147\u{a0}KB")
    );
    assert_eq!(
        row(&list, "Photos").marks(),
        (false, true),
        "a folder has an arrow"
    );

    // A click on a file does nothing.
    let point = on_screen(&mut pointer, &timetable, (0.3, 0.5));
    click_at(&mut pointer, point);
    wait_for(Duration::from_millis(200));
    assert_eq!(way(&list).0, "");
    assert!(test.window.shows_quick_preview());

    // The first of the two clicks opens Photos; the second lands on Day 1
    // or below it and opens nothing.
    let point = on_screen(&mut pointer, &row(&list, "Documents"), (0.3, 0.5));
    let photos = on_screen(&mut pointer, &row(&list, "Photos"), (0.3, 0.5));
    pointer.move_to(photos.0, photos.1);
    wait_for(Duration::from_millis(50));
    pointer.double_tap(Button::Primary);
    wait_for_way(&list, "Lake trip.zip > Photos");
    wait_for(Duration::from_millis(700));
    assert_eq!(
        way(&list),
        ("Lake trip.zip > Photos".to_owned(), "6 items".to_owned())
    );
    let body = test.window.quick_preview_body().expect("the body");
    assert!(body.has_focus(), "a click leaves the keyboard where it was");

    // A later click opens again.
    click_at(&mut pointer, point);
    wait_for_way(&list, "Lake trip.zip > Photos > Day 1");
    assert_eq!(way(&list).1, "15 items");

    // A name in the line goes there, and Up one folder up.
    let photos = line_button(&list, "Photos");
    let point = on_screen(&mut pointer, &photos, (0.5, 0.5));
    click_at(&mut pointer, point);
    wait_for_way(&list, "Lake trip.zip > Photos");
    let up = line_button(&list, "Up to Lake trip.zip (Backspace)");
    let point = on_screen(&mut pointer, &up, (0.5, 0.5));
    click_at(&mut pointer, point);
    wait_until("the top", || way(&list).0.is_empty());

    // The mouse's Back button too, and at the top it does nothing.
    let day = on_screen(&mut pointer, &row(&list, "Photos"), (0.3, 0.5));
    wait_for(Duration::from_millis(500));
    click_at(&mut pointer, day);
    wait_for_way(&list, "Lake trip.zip > Photos");
    pointer.tap(Button::Back);
    wait_until("the top", || way(&list).0.is_empty());
    pointer.tap(Button::Back);
    wait_for(Duration::from_millis(200));
    assert!(test.window.shows_quick_preview() && test.window.current_uri() == Some(fixture.uri()));
}

/// Backspace and Alt+↑ go up a folder, ← and → always go to another file,
/// and after Tab the rows take the arrows and Enter.
///
/// parity: PROP-045
#[gtk::test]
fn the_keys_go_through_the_folders_and_the_files() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    write_contracts(&fixture);
    write_picture(&fixture, "Pier.png", (200, 100));
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 1280, 900);
    let mut keys = Pointer::connect();
    let list = quick_list(&test, "Lake trip.zip");
    let shown = || test.window.quick_preview_name().unwrap_or_default();
    let focused_row = || {
        let focus = gtk::prelude::GtkWindowExt::focus(&test.window)?;
        // A row of a list, and not something around the list.
        if focus.css_name() != "row" {
            return None;
        }
        let row = descendants::<ArchiveRow>(&focus).into_iter().next()?;
        Some(row.texts()[0].clone())
    };

    // At the top Backspace does nothing.
    keys.tap_key(gdk::Key::BackSpace);
    wait_for(Duration::from_millis(200));
    assert_eq!((shown().as_str(), way(&list).0.as_str()), ("Lake trip.zip", ""));

    // Tab leads through the header's buttons to the list, one stop.
    for _ in 0..20 {
        if focused_row().is_some() {
            break;
        }
        let focus = || gtk::prelude::GtkWindowExt::focus(&test.window);
        let before = focus();
        keys.tap_key(gdk::Key::Tab);
        wait_until("the next stop", || focus() != before);
    }
    assert_eq!(focused_row().as_deref(), Some("Documents"));
    keys.tap_key(gdk::Key::Down);
    keys.tap_key(gdk::Key::Down);
    wait_until("Photos", || focused_row().as_deref() == Some("Photos"));
    keys.tap_key(gdk::Key::Return);
    wait_for_way(&list, "Lake trip.zip > Photos");
    wait_until("the first row", || focused_row().as_deref() == Some("Day 1"));
    keys.tap_key(gdk::Key::End);
    wait_until("the last row", || {
        focused_row().as_deref() == Some("Sunrise timelapse.mp4")
    });
    keys.tap_key(gdk::Key::Home);
    wait_until("the first row", || focused_row().as_deref() == Some("Day 1"));
    keys.tap_key(gdk::Key::Return);
    wait_for_way(&list, "Lake trip.zip > Photos > Day 1");

    // Up gives the keyboard to the folder one came from.
    keys.tap_key(gdk::Key::BackSpace);
    wait_for_way(&list, "Lake trip.zip > Photos");
    wait_until("the folder left", || focused_row().as_deref() == Some("Day 1"));
    keys.hold_key(gdk::Key::Alt_L);
    keys.tap_key(gdk::Key::Up);
    keys.let_go_key(gdk::Key::Alt_L);
    wait_until("the top", || way(&list).0.is_empty());
    wait_until("the folder left", || focused_row().as_deref() == Some("Photos"));

    // The line is one stop, whose arrows go from button to button.
    keys.tap_key(gdk::Key::Return);
    wait_for_way(&list, "Lake trip.zip > Photos");
    keys.hold_key(gdk::Key::Shift_L);
    keys.tap_key(gdk::Key::Tab);
    keys.let_go_key(gdk::Key::Shift_L);
    let up = line_button(&list, "Up to");
    wait_until("Up", || up.has_focus());
    keys.tap_key(gdk::Key::Right);
    let archive = line_button(&list, "Lake trip.zip");
    wait_until("the archive's button", || archive.has_focus());
    assert_eq!(shown(), "Lake trip.zip", "→ stays in the line");
    keys.tap_key(gdk::Key::Return);
    wait_until("the top", || way(&list).0.is_empty());
    wait_until("the list has the keyboard", || {
        focused_row().as_deref() == Some("Photos")
    });

    // ← and → go to another file also from a row.
    keys.tap_key(gdk::Key::Right);
    wait_until("the next file", || shown() == "Pier.png");
    keys.tap_key(gdk::Key::Left);
    wait_until("the archive again", || test.window.quick_archive_list().is_some());

    // Back within a moment, the list and its folder are still there.
    let list = quick_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/");
    wait_for_frames(&test.window, 3);
    assert!(press(&test, gdk::Key::Right));
    assert!(press(&test, gdk::Key::Left));
    wait_for(Duration::from_millis(600));
    assert_eq!(test.window.quick_archive_list().as_ref(), Some(&list));
    assert_eq!(way(&list).0, "Lake trip.zip > Photos");

    // Space closes from a row too.
    let list = test.window.quick_archive_list().expect("the list");
    wait_for_frames(&test.window, 3);
    assert!(list.grab_focus());
    wait_until("a row", || focused_row().is_some());
    keys.tap_key(gdk::Key::space);
    wait_until("closed", || !test.window.shows_quick_preview());
}

/// Straight back from a file that showed at once, and was shown again
/// meanwhile, the archive's list is still there, folder and all, however
/// long that took.
///
/// parity: PROP-045
#[gtk::test]
fn back_from_the_file_between_the_list_is_still_there() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    write_picture(&fixture, "Pier.png", (200, 100));
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 1280, 900);
    let list = quick_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/");
    assert!(press(&test, gdk::Key::Right));
    let pier_shows = || test.window.quick_preview_shows() == Some(Shows::Picture);
    wait_until("the picture", pier_shows);
    test.window.show_quick_preview_at(1);
    wait_for(Duration::from_millis(600));
    assert!(pier_shows());

    assert!(press(&test, gdk::Key::Left));
    assert_eq!(test.window.quick_archive_list().as_ref(), Some(&list));
    wait_for(Duration::from_millis(600));
    assert_eq!(test.window.quick_archive_list().as_ref(), Some(&list));
    assert_eq!(way(&list).0, "Lake trip.zip > Photos");
}

/// Back to an archive replaced since with one of the same size and time,
/// Quick preview shows its list at once and reads it again: the folder's
/// entry does not tell that it changed.
///
/// parity: PROP-045
#[gtk::test]
fn back_to_an_archive_replaced_with_its_size_and_time_kept_reads_it_again() {
    let fixture = Fixture::empty();
    let path = fixture.path("Contracts.zip");
    let holding = |name: &str| zip_entries(&[member(name, 12, dos(4, 3, 10, 0))]);
    let (before, after) = (holding("Addendum.pdf"), holding("Schedule.pdf"));
    assert_eq!(before.len(), after.len(), "the same size");
    std::fs::write(&path, before).expect("the archive");
    write_picture(&fixture, "Pier.png", (200, 100));
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 1280, 900);
    let list = quick_list(&test, "Contracts.zip");
    assert_eq!(names(&list), ["Addendum.pdf"]);
    assert!(press(&test, gdk::Key::Right));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });

    let time = std::fs::metadata(&path)
        .and_then(|file| file.modified())
        .expect("its time");
    std::fs::write(&path, after).expect("the archive");
    let replaced = std::fs::File::options().write(true).open(&path);
    replaced
        .and_then(|file| file.set_modified(time))
        .expect("the same time");
    wait_for(Duration::from_millis(600));

    assert!(press(&test, gdk::Key::Left));
    assert_eq!(test.window.quick_archive_list(), Some(list), "at once");
    wait_until("the archive read again", || {
        test.window
            .quick_archive_list()
            .is_some_and(|list| names(&list) == ["Schedule.pdf"])
    });
}

/// Two clicks count as a double-click however late a busy machine handles
/// the second one, until this is dropped.
struct PatientDoubleClick(gtk::Settings);

impl PatientDoubleClick {
    fn new(test: &TestWindow) -> Self {
        let settings = test.window.settings();
        settings.set_gtk_double_click_time(10_000);
        Self(settings)
    }
}

impl Drop for PatientDoubleClick {
    fn drop(&mut self) {
        self.0.reset_property("gtk-double-click-time");
    }
}

/// The second click of a double-click, which lands on a folder in the
/// folder just opened, opens nothing.
///
/// parity: PROP-045
#[gtk::test]
fn a_double_click_opens_one_folder() {
    let fixture = Fixture::empty();
    let notes = member("Trips/Coast/Harbor/Notes.txt", 1, dos(1, 9, 8, 0));
    std::fs::write(fixture.path("Nested.zip"), zip_entries(&[notes])).expect("the archive");
    let test = preview_window(&fixture);
    let _patient = PatientDoubleClick::new(&test);
    let list = pane_list(&test, "Nested.zip");
    let mut pointer = Pointer::connect();
    let (x, y) = on_screen(&mut pointer, &row(&list, "Trips"), (0.3, 0.5));
    pointer.move_to(x, y);

    // The second click comes as the folder opened by the first is laid out,
    // on the row there.
    pointer.tap(Button::Primary);
    wait_for_way(&list, "Nested.zip > Trips");
    assert_eq!(names(&list), ["Coast"]);
    pointer.tap(Button::Primary);

    wait_for(Duration::from_millis(500));
    assert_eq!(way(&list).0, "Nested.zip > Trips");
    assert_eq!(names(&list), ["Coast"]);
}

/// Up in the list Expand opened, which never showed the folder above,
/// scrolls that to the folder one came from.
///
/// parity: PROP-045
#[gtk::test]
fn up_after_expand_shows_the_folder_it_came_from() {
    let fixture = Fixture::empty();
    let members: Vec<Entry> = (0..200)
        .map(|index| member(&format!("Folder {index:03}/Notes.txt"), 1, dos(1, 9, 8, 0)))
        .collect();
    std::fs::write(fixture.path("Many.zip"), zip_entries(&members)).expect("the archive");
    let test = preview_window(&fixture);
    pane_list(&test, "Many.zip").open_for_test("Folder 150/");
    expand(&test);
    let quick = test.window.quick_archive_list().expect("the list, at once");
    wait_for_way(&quick, "Many.zip > Folder 150");

    quick.go_up();

    wait_until("the top", || way(&quick).0.is_empty());
    wait_for_frames(&test.window, 4);
    let from = row(&quick, "Folder 150");
    let bounds = from.compute_bounds(&quick).expect("laid out");
    #[expect(clippy::cast_precision_loss, reason = "a list is a few hundred pixels high")]
    let bottom = quick.height() as f32;
    assert!(
        bounds.y() >= 0.0 && bounds.y() + bounds.height() <= bottom,
        "in view: {bounds:?}"
    );
}

/// Up comes back to the same place in a scrolled list.
///
/// parity: PROP-045
#[gtk::test]
fn up_returns_to_the_same_place_in_the_list() {
    let fixture = Fixture::empty();
    let members: Vec<Entry> = (0..200)
        .map(|index| member(&format!("Folder {index:03}/Notes.txt"), 1, dos(1, 9, 8, 0)))
        .collect();
    std::fs::write(fixture.path("Many.zip"), zip_entries(&members)).expect("the archive");
    let test = TestWindow::open(&fixture.uri());
    let list = quick_list(&test, "Many.zip");
    let scrolled = || {
        descendants::<gtk::ScrolledWindow>(&list)
            .into_iter()
            .find(WidgetExt::is_mapped)
            .map(|scroller| scroller.vadjustment())
            .expect("the list scrolls")
    };
    assert_eq!(way(&list).1, "200 items");
    scrolled().set_value(3000.0);
    wait_for_frames(&test.window, 3);
    let place = scrolled().value();
    let mut pointer = Pointer::connect();
    let in_view = row(&list, "Folder 098");
    let point = on_screen(&mut pointer, &in_view, (0.3, 0.5));
    click_at(&mut pointer, point);
    wait_for_way(&list, "Many.zip > Folder 098");
    assert_eq!(names(&list), ["Notes.txt"]);

    list.go_up();
    wait_until("the top", || way(&list).0.is_empty());
    wait_for_frames(&test.window, 4);

    assert!(
        (scrolled().value() - place).abs() < 1.0,
        "{} not {place}",
        scrolled().value()
    );
    assert!(names(&list).contains(&"Folder 098".to_owned()));
}

/// The columns and the line fit the pane's width.
///
/// parity: PROP-045
#[gtk::test]
fn the_panes_list_fits_its_width() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    let test = preview_window(&fixture);
    test.window.set_default_size(1400, 900);
    wait_for_frames(&test.window, 3);
    let pane = test.window.details_pane().clone();
    let list = pane_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/Day 1/Originals/");
    for (width, dates, sizes, left_out, shown, count) in [
        (
            580,
            true,
            true,
            false,
            "Lake trip.zip > Photos > Day 1 > Originals",
            "39 items",
        ),
        (320, false, true, true, "Day 1 > Originals", "39 items"),
        // The pane's own width counts, its edge included.
        (280, false, true, true, "Originals", "39 items"),
        (279, false, true, false, "Day 1 > Originals", ""),
        (240, false, true, false, "Day 1 > Originals", ""),
        (239, false, false, false, "Day 1 > Originals", ""),
        (200, false, false, false, "Originals", ""),
    ] {
        pane.give_width(width);
        wait_until("the width", || (list.width() - width).abs() <= 3);
        wait_for_frames(&test.window, 4);
        let line = list.shown_line();
        assert_eq!(
            (line.0, line.1.join(" > ").as_str(), line.2.as_str()),
            (left_out, shown, count),
            "{width}"
        );
        let texts = row(&list, "IMG_2001.jpg").texts();
        assert_eq!(
            (!texts[1].is_empty(), !texts[2].is_empty()),
            (dates, sizes),
            "{width}"
        );
        let row = row(&list, "IMG_2001.jpg");
        let place = row.compute_bounds(&list).expect("laid out");
        let height = place.height();
        assert!((27.0..=29.0).contains(&height), "a row of 28 px: {height}");
        #[expect(clippy::cast_precision_loss, reason = "a pane is a few hundred pixels wide")]
        let inside = list.width() as f32;
        assert!(place.x() >= 8.0 && place.x() + place.width() <= inside - 8.0);
    }
    // « goes to the last folder behind it.
    pane.give_width(320);
    wait_until("the « button", || list.shown_line().0);
    line_button(&list, "Folders left out").emit_clicked();
    wait_for_way(&list, "Lake trip.zip > Photos");
}

/// The pane's keys belong to the files until the keyboard is in the list,
/// where Backspace goes up in the archive and not in the folder shown.
///
/// parity: PROP-045
#[gtk::test]
fn backspace_goes_up_in_the_panes_list_only_with_the_keyboard_there() {
    let fixture = Fixture::standard();
    write_lake_trip(&fixture);
    std::fs::rename(
        fixture.path("Lake trip.zip"),
        fixture.path("Documents/Lake trip.zip"),
    )
    .expect("in Documents");
    let test = preview_window(&fixture);
    let documents = fixture.uri_of("Documents");
    let open_documents = || {
        test.activate("go-to", Some(&documents));
        test.wait_for_listing("the Documents folder");
    };
    open_documents();
    let mut keys = Pointer::connect();
    let list = pane_list(&test, "Lake trip.zip");
    let point = on_screen(&mut keys, &row(&list, "Photos"), (0.3, 0.5));
    test.window.folder_pane().focus_view();
    click_at(&mut keys, point);
    wait_for_way(&list, "Lake trip.zip > Photos");
    assert!(
        test.window.folder_pane().view_has_focus(),
        "the files keep the keyboard"
    );
    keys.tap_key(gdk::Key::BackSpace);
    wait_until("the folder before", || {
        test.window.current_uri() == Some(fixture.uri())
    });

    open_documents();
    let list = pane_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/");
    assert!(list.grab_focus());
    keys.tap_key(gdk::Key::BackSpace);
    wait_until("the top", || way(&list).0.is_empty());
    keys.tap_key(gdk::Key::BackSpace);
    wait_for(Duration::from_millis(300));
    assert_eq!(
        test.window.current_uri().as_deref(),
        Some(documents.as_str()),
        "nothing at the top"
    );
}

/// The keys that change files, or the clipboard.
const FILE_KEYS: [(Option<gdk::Key>, gdk::Key); 14] = [
    (None, gdk::Key::Delete),
    (Some(gdk::Key::Control_L), gdk::Key::d),
    (Some(gdk::Key::Shift_L), gdk::Key::Delete),
    (None, gdk::Key::F2),
    (Some(gdk::Key::Control_L), gdk::Key::x),
    (Some(gdk::Key::Control_L), gdk::Key::c),
    (Some(gdk::Key::Control_L), gdk::Key::Insert),
    (Some(gdk::Key::Control_L), gdk::Key::v),
    (Some(gdk::Key::Shift_L), gdk::Key::Insert),
    (Some(gdk::Key::Control_L), gdk::Key::z),
    (Some(gdk::Key::Control_L), gdk::Key::y),
    (Some(gdk::Key::Control_L), gdk::Key::a),
    (None, gdk::Key::Return),
    (Some(gdk::Key::Alt_L), gdk::Key::Return),
];

/// No key changes a file while the keyboard is in an archive's list, on a
/// row or on the line, in either pane, in Quick preview or in Fill window:
/// it would act on the whole archive. In the file list the same key does.
///
/// parity: PROP-045
#[gtk::test]
fn no_file_key_acts_while_the_keyboard_is_in_an_archives_list() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    std::fs::write(fixture.path("Packing list.txt"), "Tent").expect("a file");
    let test = preview_window(&fixture);
    let window = &test.window;
    let mut keys = Pointer::connect();
    let files = || {
        let mut names: Vec<_> = std::fs::read_dir(fixture.path(""))
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        names.sort();
        names
    };
    // Something to paste and to undo.
    test.select_named("Packing list.txt");
    test.activate("copy", None);
    test.activate("paste", None);
    wait_until("the copy, selected once it is there", || {
        test.selected_names() == ["Packing list - Copy.txt"] && !window.is_writing_files()
    });
    let before = files();
    let clipboard = window.clipboard_generation();

    for place in ["Preview pane", "Details pane", "Quick preview", "Fill window"] {
        let list = match place {
            "Preview pane" => pane_list(&test, "Lake trip.zip"),
            "Details pane" => {
                test.activate("details-pane", None);
                pane_list(&test, "Lake trip.zip")
            }
            _ => {
                let list = quick_list(&test, "Lake trip.zip");
                if place == "Fill window" {
                    keys.tap_key(gdk::Key::f);
                    let layer = window.quick_preview_layer().expect("the layer");
                    wait_until("Fill window", || layer.has_css_class("fills"));
                    wait_for_frames(window, 3);
                }
                list
            }
        };
        list.open_for_test("Photos/");
        for in_line in [false, true] {
            for (modifier, key) in FILE_KEYS {
                let case = format!("{place}, line {in_line}: {modifier:?} {key:?}");
                window.present();
                if in_line {
                    line_button(&list, "Up to").grab_focus();
                } else {
                    list.grab_focus();
                }
                assert!(
                    list.has_keyboard() && list.has_keyboard_in_line() == in_line,
                    "{case}"
                );
                assert!(!window.file_keys_apply(), "{case}");
                if let Some(modifier) = modifier {
                    tap_with(&mut keys, modifier, key, 1);
                } else {
                    keys.tap_key(key);
                    wait_for(Duration::from_millis(160));
                }
                assert_eq!(files(), before, "{case}");
                assert_eq!(window.clipboard_generation(), clipboard, "{case}");
                assert_eq!(test.selected_names(), ["Lake trip.zip"], "{case}");
                assert!(!window.is_writing_files(), "{case}");
                // Enter opens the folder or goes up in the list alone, and
                // Alt+Enter shows the archive's Properties.
                assert_eq!(window.current_uri(), Some(fixture.uri()), "{case}");
                let is_quick = window.quick_archive_list().is_some();
                assert_eq!(window.dialog_in_front(), is_quick, "{case}");
                list.open_for_test("Photos/");
                gtk::Window::list_toplevels()
                    .into_iter()
                    .filter_map(|window| window.downcast::<PropertiesWindow>().ok())
                    .for_each(|properties| properties.close());
            }
        }
        if window.quick_archive_list().is_some() {
            window.close_quick_preview();
        }
    }

    window.folder_pane().focus_view();
    keys.tap_key(gdk::Key::Delete);
    wait_until("the archive to go", || files().len() == 2);
}

/// Expand opens Quick preview in the folder the pane shows, at once.
///
/// parity: PROP-045
#[gtk::test]
fn expand_opens_quick_preview_in_the_same_folder() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    let test = preview_window(&fixture);
    let list = pane_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/Day 1/");

    expand(&test);

    let quick = test.window.quick_archive_list().expect("the list, at once");
    wait_for_frames(&test.window, 3);
    assert_eq!(way(&quick).0, "Lake trip.zip > Photos > Day 1");
    quick.go_up();
    assert_eq!(quick.folder(), "Photos/");
    assert_eq!(list.folder(), "Photos/Day 1/", "the pane keeps its own place");
}

/// The Details pane lists the archive over its name and rows.
///
/// parity: PROP-045
#[gtk::test]
fn the_details_pane_lists_the_archive_above_its_details() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    let test = laid_out_with_details_pane(&fixture.uri());
    resize(&test, 1280, 900);
    let list = pane_list(&test, "Lake trip.zip");
    assert_eq!(way(&list).1, "9 items");
    let texts = shown_texts(test.window.details_pane());
    for text in ["Lake trip.zip", "Share", "Details", "Properties"] {
        assert!(texts.iter().any(|(_, shown)| shown == text), "{text}");
    }
}

/// A file inside that needs a password has a lock, and an archive that
/// cannot be read says why under its icon; nothing asks for a password.
///
/// parity: PROP-045
#[gtk::test]
fn locked_damaged_and_empty_archives_say_so() {
    let fixture = Fixture::empty();
    write_contracts(&fixture);
    write_lake_trip(&fixture);
    write_locked_names(&fixture, "Backup.7z");
    std::fs::write(fixture.path("Old photos.zip"), b"PK\x03\x04 cut off").expect("a file");
    let test = preview_window(&fixture);
    let list = pane_list(&test, "Contracts.zip");
    assert_eq!(way(&list).1, "5 items · Password protected");
    assert_eq!(row(&list, "Lease.pdf").marks(), (true, false));
    assert_eq!(row(&list, "Drafts").marks(), (false, true));
    assert!(test.shown_dialog().is_none(), "no password question");

    let list = pane_list(&test, "Lake trip.zip");
    list.open_for_test("Receipts/");
    wait_for_way(&list, "Lake trip.zip > Receipts");
    assert_eq!(way(&list).1, "", "no count");
    assert!(shown_texts(&list)
        .iter()
        .any(|(_, text)| text == "This folder is empty."));

    let pane = test.window.details_pane();
    let says = |root: &gtk::Widget, words: &str| shown_texts(root).iter().any(|(_, text)| text == words);
    test.select_named("Backup.7z");
    let locked =
        "This 7z archive is encrypted, which isn't supported. To open it, use a different archive app.";
    wait_until("why names that are encrypted are not listed", || {
        says(pane.upcast_ref(), "No preview available.") && says(pane.upcast_ref(), locked)
    });
    assert!(test.shown_dialog().is_none(), "no password question");

    test.select_named("Old photos.zip");
    let reason = "The Compressed (zipped) Folder is invalid.";
    wait_until("the reason in the pane", || {
        says(pane.upcast_ref(), "No preview available.") && says(pane.upcast_ref(), reason)
    });
    assert!(pane.archive_list().is_none());
    assert!(test.window.open_quick_preview(test.position_of("Old photos.zip")));
    let body = test.window.quick_preview_body().expect("the body");
    wait_until("the reason in Quick preview", || {
        says(body.upcast_ref(), "No preview available.") && says(body.upcast_ref(), reason)
    });
    assert_eq!(test.window.quick_preview_shows(), Some(Shows::Icon));
}

/// The other kinds of archive are listed as a ZIP is, folders in place.
///
/// parity: PROP-045
#[gtk::test]
fn a_7z_is_listed_folder_by_folder() {
    let fixture = super::seven_zip_folder::fixture_with_7z();
    let test = preview_window(&fixture);
    let list = pane_list(&test, "Bundle.7z");
    assert_eq!(names(&list), ["Docs", "readme.txt"]);
    list.open_for_test("Docs/");
    wait_for_way(&list, "Bundle.7z > Docs");
    assert_eq!(names(&list), ["a.txt"]);
}

/// A long list ends with a note, and its count is the whole one.
///
/// parity: PROP-045
#[gtk::test]
fn a_long_list_says_what_it_leaves_out() {
    let fixture = Fixture::empty();
    write_logs(&fixture);
    let test = TestWindow::open(&fixture.uri());
    let mut keys = Pointer::connect();
    let list = quick_list(&test, "Sources.zip");
    list.open_for_test("logs/2026/");
    wait_for_way(&list, "Sources.zip > logs > 2026");
    assert_eq!(way(&list).1, "12,480 items");
    assert!(list.grab_focus());
    keys.tap_key(gdk::Key::End);
    wait_until("the note", || {
        shown_texts(&list)
            .iter()
            .any(|(_, text)| text.starts_with("Showing the first 5,000 entries."))
    });
    assert!(names(&list).contains(&"log-04999.txt".to_owned()));
}

/// "Archive contents" off, and so Pure Windows mode, shows no list in the
/// panes; Quick preview, the app's own, keeps it.
///
/// parity: PROP-045
#[gtk::test]
fn without_archive_contents_the_panes_list_nothing() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    let test = preview_window(&fixture);
    pane_list(&test, "Lake trip.zip");
    let pane = test.window.details_pane();
    let set = |on: bool| {
        test.change_preferences(&PreferencesUpdate {
            preview_pane_archives: Some(on),
            ..PreferencesUpdate::default()
        });
    };

    set(false);
    wait_until("no preview", || {
        pane.preview_message().as_deref() == Some("No preview available.")
    });
    assert!(pane.archive_list().is_none());
    quick_list(&test, "Lake trip.zip");
    test.window.close_quick_preview();

    set(true);
    wait_until("the list again", || pane.archive_list().is_some());
    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);
    wait_until("no list in Pure Windows mode", || {
        pane.preview_message().as_deref() == Some("No preview available.")
    });
}

/// Reading that takes a while shows the icon with a ring, then its words.
///
/// parity: PROP-045
#[gtk::test]
fn an_archive_read_slowly_loads_as_every_file_and_then_lists() {
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    let test = preview_window(&fixture);
    // The ring comes after 500 ms: long enough before the list for a busy
    // machine to see it.
    let _later = LaterReads::by(Duration::from_millis(2500));

    test.select_named("Lake trip.zip");
    let loading = test.window.details_pane().loading_view();
    wait_until("the ring in the pane", || loading.shows().1);
    assert!(loading.icon_art().is_some());
    let list = pane_list(&test, "Lake trip.zip");
    assert!(!loading.is_loading());

    // Quick preview takes the pane's list over; without it, it reads.
    test.change_preferences(&PreferencesUpdate {
        preview_pane_archives: Some(false),
        ..PreferencesUpdate::default()
    });
    wait_until("no list in the pane", || !list.is_mapped());
    assert!(test.window.open_quick_preview(test.position_of("Lake trip.zip")));
    let loading = test.window.quick_preview_loading().expect("the card").1;
    wait_until("the ring in Quick preview", || loading.shows().1);
    quick_list(&test, "Lake trip.zip");
    assert!(!loading.is_loading());
}

/// Pictures of every state for review against the approved mockup, saved
/// when `$OX_NATIVE_CAPTURE_DIR` is set.
#[gtk::test]
fn pictures_of_the_archive_previews() {
    if std::env::var_os("OX_NATIVE_CAPTURE_DIR").is_none() {
        return;
    }
    let fixture = Fixture::empty();
    write_lake_trip(&fixture);
    write_contracts(&fixture);
    write_logs(&fixture);
    let summer = "Summer 2026 at the lake with everybody/";
    let members = [
        member(&format!("{summer}Day 1/"), 0, dos(8, 8, 21, 10)),
        member(&format!("{summer}Album cover.jpg"), 2890, dos(8, 8, 21, 10)),
        member(
            &format!("{summer}Day 1/Photos/Originals/IMG.jpg"),
            2890,
            dos(8, 8, 21, 10),
        ),
    ];
    std::fs::write(fixture.path("Summer.zip"), zip_entries(&members)).expect("the archive");
    write_locked_names(&fixture, "Backup.7z");
    std::fs::write(fixture.path("Old photos.zip"), b"PK\x03\x04 cut off").expect("a file");
    for name in ["Beach 1.png", "Beach 2.png", "Pier.png"] {
        write_picture(&fixture, name, (640, 400));
    }
    let test = laid_out_with_details_pane(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let _theme = ThemeGuard::keep();
    let _left_to_right = LeftToRight;
    let mut pointer = Pointer::connect();
    // As near as the window's least size lets it.
    let sized = |width: i32, height: i32| {
        test.window.set_default_size(width, height);
        wait_for(Duration::from_millis(400));
    };
    let shoot = |name: &str| {
        wait_for(Duration::from_millis(500));
        capture(&test.window, &format!("{name}.png"));
    };
    for (theme, themed) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        skin().set_theme(theme);
        sized(1000, 720);
        let list = quick_list(&test, "Lake trip.zip");
        let point = on_screen(&mut pointer, &row(&list, "Photos"), (0.4, 0.5));
        pointer.move_to(point.0, point.1);
        shoot(&format!("{themed}-quick-top-hover"));
        list.open_for_test("Photos/Day 1/");
        shoot(&format!("{themed}-quick-folder"));
        list.open_for_test("Photos/Day 1/Originals/");
        wait_for_frames(&test.window, 3);
        if let Some(scroller) = descendants::<gtk::ScrolledWindow>(&list)
            .into_iter()
            .find(WidgetExt::is_mapped)
        {
            scroller.vadjustment().set_value(300.0);
        }
        shoot(&format!("{themed}-quick-scrolled"));
        list.open_for_test("Photos/");
        assert!(list.grab_focus());
        pointer.tap_key(gdk::Key::Down);
        shoot(&format!("{themed}-quick-focus"));
        list.open_for_test("Receipts/");
        // The keyboard back where it is before Tab.
        test.window.quick_preview_body().expect("the body").grab_focus();
        shoot(&format!("{themed}-quick-empty"));
        for (width, height) in [(560, 640), (700, 640), (1400, 900)] {
            sized(width, height);
            list.open_for_test("Photos/Day 1/Originals/");
            shoot(&format!("{themed}-quick-{width}"));
        }
        let list = quick_list(&test, "Sources.zip");
        list.open_for_test("logs/2026/");
        assert!(list.grab_focus());
        pointer.tap_key(gdk::Key::End);
        wait_for_frames(&test.window, 3);
        test.window.quick_preview_body().expect("the body").grab_focus();
        shoot(&format!("{themed}-quick-note"));
        sized(1000, 720);
        for (name, file) in [
            ("locked", "Contracts.zip"),
            ("locked-names", "Backup.7z"),
            ("damaged", "Old photos.zip"),
        ] {
            assert!(test.window.open_quick_preview(test.position_of(file)));
            shoot(&format!("{themed}-quick-{name}"));
        }
        sized(1400, 860);
        // As an archive that is read slowly shows, after 0.5 and 2 seconds.
        let loading = |name: &str| {
            wait_for(Duration::from_millis(700));
            shoot(&format!("{name}-half-a-second"));
            wait_for(Duration::from_millis(1600));
            shoot(&format!("{name}-two-seconds"));
        };
        test.window.close_quick_preview();
        // The pane's list would be taken over.
        test.select_named("Sources.zip");
        {
            let _later = LaterReads::by(Duration::from_secs(20));
            assert!(test.window.open_quick_preview(test.position_of("Backup.7z")));
            loading(&format!("{themed}-quick-loading"));
        }
        let list = quick_list(&test, "Lake trip.zip");
        list.open_for_test("Photos/Day 1/");
        pointer.tap_key(gdk::Key::f);
        shoot(&format!("{themed}-fill"));
        list.open_for_test("Photos/Day 1/Originals/");
        assert!(list.grab_focus());
        pointer.tap_key(gdk::Key::End);
        shoot(&format!("{themed}-fill-end"));
        pointer.tap_key(gdk::Key::f);
        test.window.close_quick_preview();
        for mode in ["preview", "details"] {
            if mode == "preview" {
                test.activate("preview-pane", None);
                // The panes' choice is saved, and the width read again.
                wait_for(Duration::from_millis(600));
            }
            let pane = test.window.details_pane();
            for width in [200, 260, 320, 580] {
                pane.give_width(width);
                let list = pane_list(&test, "Lake trip.zip");
                list.open_for_test("");
                shoot(&format!("{themed}-{mode}-{width}-top"));
                list.open_for_test("Photos/Day 1/Originals/");
                // Over the preview, where Expand shows.
                let height = if mode == "preview" { 0.96 } else { 0.4 };
                let corner = on_screen(&mut pointer, pane, (0.95, height));
                pointer.move_to(corner.0, corner.1);
                shoot(&format!("{themed}-{mode}-{width}-deep"));
                let list = pane_list(&test, "Summer.zip");
                list.open_for_test(summer);
                shoot(&format!("{themed}-{mode}-{width}-long-name"));
            }
            for width in [200, 320] {
                pane.give_width(width);
                let list = pane_list(&test, "Lake trip.zip");
                list.open_for_test("Receipts/");
                shoot(&format!("{themed}-{mode}-{width}-empty"));
                pane_list(&test, "Contracts.zip");
                shoot(&format!("{themed}-{mode}-{width}-locked"));
                for (name, file) in [("locked-names", "Backup.7z"), ("damaged", "Old photos.zip")] {
                    test.select_named(file);
                    shoot(&format!("{themed}-{mode}-{width}-{name}"));
                }
            }
            {
                let _later = LaterReads::by(Duration::from_secs(20));
                test.select_named("Backup.7z");
                loading(&format!("{themed}-{mode}-320-loading"));
            }
            if mode == "preview" {
                test.activate("details-pane", None);
                wait_for(Duration::from_millis(600));
            }
        }
    }
    // High contrast, and right to left.
    skin().set_theme(Theme::Dark);
    {
        let _contrast = ContrastGuard::raise();
        let list = quick_list(&test, "Contracts.zip");
        let point = on_screen(&mut pointer, &row(&list, "Drafts"), (0.4, 0.5));
        pointer.move_to(point.0, point.1);
        assert!(list.grab_focus());
        shoot("contrast-dark-quick");
        skin().set_theme(Theme::Light);
        shoot("contrast-light-quick");
        skin().set_theme(Theme::Dark);
    }
    test.window.close_quick_preview();
    gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
    let list = quick_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/Day 1/");
    shoot("rtl-quick");
    test.window.close_quick_preview();
    test.window.details_pane().give_width(320);
    let list = pane_list(&test, "Lake trip.zip");
    list.open_for_test("Photos/Day 1/Originals/");
    shoot("rtl-pane");
}
