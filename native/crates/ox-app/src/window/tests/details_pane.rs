// SPDX-License-Identifier: AGPL-3.0-only
//! The details pane as Windows 11 lays it out (PROP-009): a photo's own
//! details read by Properties' metadata reader without holding up the
//! pane, several items summed, and the Share and Properties buttons.
//! The photo is made here, with a fictional camera.

use std::fs;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::media_details::tests::{camera_exif, jpeg_with_exif};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::portal::EmailPortal;
use crate::window::details_pane::ShownProperty;

/// Opens a window on `fixture` with the details pane shown.
fn window_with_pane(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    if !test.window.details_pane().is_visible() {
        test.activate("details-pane", None);
    }
    test
}

/// The value of the row called `name` among `rows`.
fn value<'a>(rows: &'a [ShownProperty], name: &str) -> Option<&'a str> {
    let row = rows.iter().find(|row| row.name == name)?;
    Some(row.value.as_str())
}

/// The names of `rows`, top to bottom.
fn names(rows: &[ShownProperty]) -> Vec<&str> {
    rows.iter().map(|row| row.name.as_str()).collect()
}

/// A fixture with a fictional camera's photo and a text file.
fn photo_fixture() -> Fixture {
    let fixture = Fixture::standard();
    fs::write(
        fixture.path("Harbour.jpg"),
        jpeg_with_exif(64, 48, &camera_exif()),
    )
    .expect("the photo");
    fixture
}

/// A photo's file rows show at once, and its camera's rows follow them
/// once the reader has read the file, in Properties' wording.
///
/// parity: PROP-009, PROP-034
#[gtk::test]
fn a_photos_camera_rows_follow_its_file_rows() {
    let fixture = photo_fixture();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();

    test.select_named("Harbour.jpg");
    let at_once = pane.shown_properties();
    assert!(value(&at_once, "Type").is_some(), "the file rows at once");
    assert_eq!(value(&at_once, "Camera maker"), None, "the reader waits");
    assert!(pane.reading_metadata());

    wait_until("the camera's rows", || {
        value(&pane.shown_properties(), "Camera model") == Some("FO-100")
    });
    let rows = pane.shown_properties();
    let names = names(&rows);
    let taken = names.iter().position(|name| *name == "Date taken");
    let location = names.iter().position(|name| *name == "File location");
    assert!(
        taken > location && location.is_some(),
        "the photo's rows come after its file rows: {names:?}"
    );
    for (name, expected) in [
        ("Dimensions", "64 x 48"),
        ("Camera maker", "Fictional Optics"),
        ("F-stop", "f/2.8"),
        ("Exposure time", "1/125 sec."),
        ("ISO speed", "ISO-200"),
        ("Focal length", "50 mm"),
    ] {
        assert_eq!(value(&rows, name), Some(expected), "{name}");
    }

    // A redraw for the same photo keeps its rows without reading again.
    test.window.update_details_pane();
    assert_eq!(value(&pane.shown_properties(), "Camera model"), Some("FO-100"));
    assert!(!pane.reading_metadata());
}

/// Moving on before the reader starts reads nothing for the photo, and
/// a photo left while it is read never lends its rows to what follows.
///
/// parity: PROP-009
#[gtk::test]
fn a_selection_moved_on_drops_the_photos_reading() {
    let fixture = photo_fixture();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();

    test.select_named("Harbour.jpg");
    test.select_named("Notes 2.txt");
    wait_for(Duration::from_millis(600));
    let rows = pane.shown_properties();
    assert_eq!(value(&rows, "Camera maker"), None);
    assert_eq!(value(&rows, "Date taken"), None);
    assert!(!pane.reading_metadata(), "a text file has nothing to read");
    assert_eq!(pane.shown_name(), "Notes 2", "named as the file list names it");
}

/// The PDFs of [`a_pdfs_own_properties_follow_its_file_rows`]: one with a
/// fictional information dictionary, one with a hostile title, one locked
/// by a password and a damaged one; `None` (with a note) where `pdfinfo`,
/// `pdftoppm` or a working bubblewrap is missing.
fn pdf_fixture() -> Option<(Fixture, crate::thumbnails::documents::UsedPdfSandbox)> {
    use crate::test_support::pdfs;

    if glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: pdfinfo is not installed");
        return None;
    }
    let sandbox = crate::thumbnails::documents::UsedPdfSandbox::new()?;
    crate::media_details::forget_read_pdfs();
    let fixture = Fixture::standard();
    pdfs::write_with_info(
        &fixture.path("Quarterly plan.pdf"),
        3,
        &[
            ("Title", "Quarterly plan"),
            ("Author", "Example Author"),
            ("Subject", "Plans for the next quarter"),
            ("Keywords", "plan, budget"),
            ("Creator", "Example Writer"),
            ("Producer", "Example PDF Maker 1.0"),
            ("CreationDate", "D:20240115103000Z"),
            ("ModDate", "D:20240116080000Z"),
        ],
    );
    let hostile = format!("Evil\u{202E}fdp.exe\u{0007}\n{}", "A".repeat(70_000));
    pdfs::write_with_info(&fixture.path("Hostile.pdf"), 1, &[("Title", &hostile)]);
    pdfs::write_locked(&fixture.path("Locked.pdf"));
    pdfs::write_damaged(&fixture.path("Damaged.pdf"));
    Some((fixture, sandbox))
}

/// A PDF's own properties, read by `pdfinfo` in the sandbox, follow its
/// file rows in Windows' words: its title, authors and pages, the dates
/// of its information dictionary in the app's date format, and whether
/// it is encrypted. A hostile title loses its control and direction
/// characters and is cut, and the rows after it still show; a locked PDF says only that it is encrypted;
/// a damaged one adds nothing. Pure Windows mode still shows them, as
/// Windows does once a PDF handler is installed.
///
/// parity: PROP-043, PROP-009
#[gtk::test]
fn a_pdfs_own_properties_follow_its_file_rows() {
    let Some((fixture, _sandbox)) = pdf_fixture() else {
        return;
    };
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();

    test.select_named("Quarterly plan.pdf");
    wait_until("the PDF's own rows", || {
        value(&pane.shown_properties(), "Pages") == Some("3")
    });
    let rows = pane.shown_properties();
    let created = ox_core::format::date_short_time_text(Some(1_705_314_600_i64));
    let saved = ox_core::format::date_short_time_text(Some(1_705_392_000_i64));
    for (name, expected) in [
        ("Title", "Quarterly plan"),
        ("Authors", "Example Author"),
        ("Subject", "Plans for the next quarter"),
        ("Tags", "plan, budget"),
        ("Content created", created.as_str()),
        ("Date last saved", saved.as_str()),
        ("Program name", "Example Writer"),
        ("PDF producer", "Example PDF Maker 1.0"),
        ("PDF version", "1.4"),
        ("Encrypted", "No"),
    ] {
        assert_eq!(value(&rows, name), Some(expected), "{name}");
    }
    let names = names(&rows);
    let location = names.iter().position(|name| *name == "File location");
    let title = names.iter().position(|name| *name == "Title");
    assert!(
        title > location && location.is_some(),
        "after the file rows: {names:?}"
    );

    test.select_named("Hostile.pdf");
    wait_until("the hostile PDF's rows", || {
        value(&pane.shown_properties(), "Pages") == Some("1")
    });
    let title = value(&pane.shown_properties(), "Title")
        .map(str::to_owned)
        .expect("a title");
    // poppler writes a control character as `?`, or as it is (older
    // versions), where it becomes a space or ends the line.
    let start: String = title.chars().take(20).collect();
    assert!(title.starts_with("Evilfdp.exe"), "{start:?}");
    assert!(!title
        .chars()
        .any(|character| character.is_control() || character == '\u{202E}'));
    assert!(title.chars().count() <= 1025 && title.ends_with('…'), "cut short");
    // pdfinfo's own lines after a 70,000-character title still arrive.
    let rows = pane.shown_properties();
    assert_eq!(value(&rows, "PDF version"), Some("1.4"));
    assert_eq!(value(&rows, "Encrypted"), Some("No"));

    test.select_named("Locked.pdf");
    wait_until("the locked PDF's row", || {
        value(&pane.shown_properties(), "Encrypted") == Some("Yes")
    });
    assert_eq!(value(&pane.shown_properties(), "Pages"), None);

    test.select_named("Damaged.pdf");
    wait_for(Duration::from_millis(1500));
    let rows = pane.shown_properties();
    for name in ["Title", "Pages", "Encrypted", "PDF version"] {
        assert_eq!(value(&rows, name), None, "a damaged PDF has no {name}");
    }

    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    if !pane.is_visible() {
        test.activate("details-pane", None);
    }
    test.select_named("Notes 2.txt");
    test.select_named("Quarterly plan.pdf");
    wait_until("the PDF's rows in Pure Windows mode", || {
        value(&pane.shown_properties(), "Title") == Some("Quarterly plan")
    });
}

/// Several items show "N items selected" over Windows' hint to select a
/// single file, with no Details rows, as Windows 11's pane does (their
/// size is in the status bar); nothing selected shows the folder's item
/// count again.
///
/// parity: PROP-009
#[gtk::test]
fn several_items_show_their_count_and_windows_hint() {
    let fixture = Fixture::standard();
    fs::write(fixture.path("Plan.txt"), [b'x'; 1500]).expect("a file");
    fs::write(fixture.path("Agenda.txt"), [b'y'; 500]).expect("a file");
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let model = test.window.folder_model();
    let positions: Vec<u32> = ["Plan.txt", "Agenda.txt"]
        .iter()
        .map(|name| {
            let position = test.names().iter().position(|listed| listed == name);
            u32::try_from(position.expect("listed")).expect("a short listing")
        })
        .collect();

    model.select_positions(&positions);
    assert_eq!(pane.shown_name(), "2 items selected");
    assert!(pane.shows_hint(), "Windows' hint");
    assert_eq!(pane.hint_text(), "Select a single file to get more information.");
    assert!(!pane.shows_properties(), "no Details rows");
    assert!(pane.shows_properties_button(), "Properties of the selection");
    model.select_positions(&positions[..1]);
    assert!(
        !pane.shows_hint() && pane.shows_properties(),
        "one file has its rows"
    );
    model.select_positions(&[]);
    assert!(pane.shown_name().ends_with(" items)"));
}

/// Nothing selected, the pane shows Windows' hint in place of the Details
/// rows, with no Share and no Properties; a selected folder lists Type,
/// File location and Date modified over Properties, drawn with a wrench.
///
/// parity: PROP-009
#[gtk::test]
fn nothing_selected_shows_windows_hint_alone() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let folder = fixture.root();
    let title = folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    assert_eq!(pane.shown_name(), format!("{title} (4 items)"));
    assert!(pane.shows_hint());
    assert_eq!(
        pane.hint_text(),
        "Select a single file to get more information.",
        "Windows' hint without its cloud wording: there is no cloud here"
    );
    assert!(!pane.shows_properties(), "no Details rows");
    assert!(!pane.shows_properties_button() && !pane.shows_share());

    test.select_named("Documents");
    assert!(!pane.shows_hint());
    let names: Vec<String> = pane.shown_properties().into_iter().map(|row| row.name).collect();
    assert_eq!(names, ["Type", "File location", "Date modified"]);
    assert!(pane.shows_properties_button());
    let wrench = crate::test_support::harness::descendants::<gtk::Image>(pane)
        .iter()
        .any(|image| image.icon_name().is_some_and(|name| name.contains("wrench")));
    assert!(wrench, "Properties is drawn with a wrench");
}

/// Share shows in the pane where the desktop can share, for files it
/// can attach; Properties opens the Properties of what the pane shows.
///
/// parity: PROP-009, CMD-037
#[gtk::test]
fn the_pane_offers_share_and_properties() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    assert!(!pane.shows_share(), "this desktop has no Email portal");

    let portal = EmailPortal::answering(0);
    test.window.follow_share_service(&portal.name());
    wait_until("the window to ask the portal", || {
        test.window.share_service_checked(&portal.name())
    });
    wait_for_frames(&test.window, 2);
    assert!(!pane.shows_share(), "nothing selected, nothing to share");
    test.select_named("Documents");
    assert!(!pane.shows_share(), "a folder cannot be shared");
    test.select_named("Notes 2.txt");
    assert!(pane.shows_share());

    let properties = crate::test_support::harness::descendants::<gtk::Button>(pane)
        .into_iter()
        .find(|button| button.action_name().as_deref() == Some("win.properties"))
        .expect("the Properties button");
    assert!(properties.is_visible() && properties.is_sensitive());
    properties.emit_clicked();
    test.wait_for_properties("Notes 2 Properties");
}

/// The pane's keyboard stops are the divider under its preview and its
/// buttons: its names and values can be selected with the pointer but
/// take no Tab, so focus moving on its own
/// (after a menu closes) never lands on a label (see `property_value`).
///
/// parity: PROP-009
#[gtk::test]
fn the_panes_labels_are_no_tab_stops() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    test.select_named("Notes 2.txt");
    let pane = test.window.details_pane();
    let labels = crate::test_support::harness::descendants::<gtk::Label>(pane);
    assert!(
        labels.iter().any(gtk::Label::is_selectable),
        "values can be selected"
    );
    let stops: Vec<String> = labels
        .iter()
        .filter(|label| label.is_selectable() && (label.is_focusable() || label.can_focus()))
        .map(|label| label.text().to_string())
        .collect();
    assert!(stops.is_empty(), "labels that take Tab: {stops:?}");
    assert!(
        pane.child_focus(gtk::DirectionType::TabForward),
        "a Tab into the pane"
    );
    let focus = gtk::prelude::GtkWindowExt::focus(&test.window).expect("a control has the keyboard");
    assert!(
        focus.is::<gtk::Button>() || focus.is::<crate::resizer_control::ResizerControl>(),
        "lands on the divider or a button: {focus:?}"
    );
    assert!(focus.is_ancestor(pane));
}

/// With nothing selected in search results, the pane counts the results
/// the list shows, as the status bar does and Windows' pane does, not the
/// folder searched; leaving the search counts the folder again.
///
/// parity: PROP-009
#[gtk::test]
fn search_results_are_counted_as_the_list_shows_them() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    test.start_search_cache();
    let pane = test.window.details_pane();
    assert!(pane.shown_name().ends_with(" (4 items)"), "the folder");

    test.search_for("notes");

    assert_eq!(test.names().len(), 2);
    wait_until("the pane to count the results", || {
        pane.shown_name().ends_with(" (2 items)")
    });
    test.window.search_box().entry().set_text("");
    wait_until("the folder counted again", || {
        pane.shown_name().ends_with(" (4 items)")
    });
}

/// A selected folder whose picture changes in Properties shows the new
/// one in the pane at once, as the file list does: OK on the Customize
/// tab calls `refresh_item_icon`, which the pane follows too.
///
/// parity: PROP-009, PROP-016
#[gtk::test]
fn a_folders_new_picture_shows_in_the_pane_at_once() {
    let fixture = Fixture::standard();
    // Larger than any thumbnail (2000 × 2000): a folder's own picture is
    // decoded within a shown picture's limits, not a cached thumbnail's.
    let pixels = gtk::glib::Bytes::from_owned(vec![0x60_u8; 2000 * 2000 * 4]);
    let texture = gtk::gdk::MemoryTexture::new(2000, 2000, gtk::gdk::MemoryFormat::R8g8b8a8, &pixels, 8000);
    texture.save_to_png(fixture.path("Star.png")).expect("a picture");
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Documents");
    wait_for(Duration::from_millis(300));
    assert!(
        crate::test_support::harness::descendants::<gtk::Picture>(pane).is_empty(),
        "a plain folder shows its art"
    );

    let folder = fixture.uri_of("Documents");
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let finished = std::rc::Rc::clone(&done);
    let (target, icon) = (folder.clone(), fixture.uri_of("Star.png"));
    gtk::glib::spawn_future_local(async move {
        crate::properties::set_custom_icon(&target, Some(icon))
            .await
            .expect("the metadata is stored");
        finished.set(true);
    });
    wait_until("the change", || done.get());
    test.window.refresh_item_icon(&folder);

    wait_until("the new picture in the pane", || {
        !crate::test_support::harness::descendants::<gtk::Picture>(pane).is_empty()
    });
    assert_eq!(test.selected_names(), ["Documents"], "without selecting again");
}

/// The pane's scroller, which the keyboard reaches with Tab from the file
/// list, has the pane's name, "Details pane" or "Preview pane", in a role
/// that carries a name, so a screen reader says where the keyboard is
/// rather than nothing.
#[gtk::test]
fn the_panes_scroller_is_named_as_the_pane() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let scroller = pane.scroller();
    // GTK leaves out the name of a widget of the generic role, as a
    // scrolled window has by default, so screen readers would still hear
    // nothing: the scroller is a group, which carries its name.
    assert_eq!(scroller.accessible_role(), gtk::AccessibleRole::Group);
    for mode in [
        crate::window::details_pane::PaneMode::Preview,
        crate::window::details_pane::PaneMode::Details,
    ] {
        pane.set_mode(mode);
        assert!(
            gtk::test_accessible_has_property(&scroller, gtk::AccessibleProperty::Label),
            "{mode:?}"
        );
    }
}
