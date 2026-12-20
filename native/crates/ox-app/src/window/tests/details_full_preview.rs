// SPDX-License-Identifier: AGPL-3.0-only
//! The Details pane's full preview (PROP-011): with Settings' "Show a full
//! preview in the Details pane" on, as by default, the pane shows above
//! the name and the Details rows what the Preview pane shows, a text that
//! scrolls and an office document's pages, as tall as the divider under
//! the preview says; off, as Windows' Details pane, the file's thumbnail
//! or icon, the thumbnail made when none is cached. With "Show thumbnails
//! in Details, List and Small icons" off, the rows keep their type icons
//! (VIEW-058).

use std::fmt::Write as _;
use std::fs;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use ox_core::entry::{thumbnail_file, ThumbnailFlavor};
use ox_core::settings::{Preferences, PreferencesUpdate};

use super::geometry::laid_out_with_details_pane;
use crate::folder_view::cells::FileCell;
use crate::test_support::harness::{descendants, settle, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::office_documents::{self, Kind};
use crate::test_support::pdfs;
use crate::thumbnails::documents;

/// The text of the fixture's text files.
const TEXT: &str = "Synthetic test data\n";

/// The converter the tests use until it is dropped, when none is used
/// again.
struct UsedConverter;

impl UsedConverter {
    fn new(converter: Option<std::sync::Arc<documents::Converter>>) -> Self {
        documents::use_converter(converter);
        Self
    }
}

impl Drop for UsedConverter {
    fn drop(&mut self) {
        documents::use_converter(None);
    }
}

/// Saves `update` as Settings does and waits until `followed` says the
/// window has it.
fn change(test: &TestWindow, update: PreferencesUpdate, followed: impl Fn(&Preferences) -> bool) {
    test.context
        .update_preferences(update, |result| result.expect("saved"));
    wait_until("the window to follow the settings", || {
        followed(&test.context.settings_data().preferences)
    });
    settle();
}

/// The Details pane shows a text file's text in place of its art, above
/// its name and Details rows, as tall as the divider says (320 pixels
/// until it is moved) and scrolling inside; the text before stays while
/// the next one is read. The text takes the keyboard as in the Preview
/// pane. A folder keeps its art.
///
/// parity: PROP-011
#[gtk::test]
fn the_details_pane_shows_a_texts_full_preview_above_its_details() {
    let fixture = Fixture::standard();
    let mut log = String::new();
    for line in 1..=400 {
        writeln!(log, "Line {line} of the synthetic build log").expect("written");
    }
    fs::write(fixture.path("Build log.txt"), &log).expect("a long text");
    let test = laid_out_with_details_pane(&fixture.uri());
    let pane = test.window.details_pane();
    assert!(pane.shows_full_preview(), "on by default");

    test.select_named("Notes 2.txt");
    wait_until("the text in the Details pane", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });
    assert!(pane.shows_full_preview_in_details());
    assert!(
        pane.shows_details_column(),
        "in the Details column, not in place of it"
    );
    assert!(pane.shows_properties(), "the Details rows stay under it");
    assert_eq!(pane.shown_name(), "Notes 2");
    assert!(
        pane.preview_text_view().is_focusable(),
        "the text takes the keyboard"
    );
    wait_for_frames(&test.window, 2);
    let height = pane.full_preview_height();
    assert_eq!(
        height,
        320.min(pane.tallest_preview_for_tests()),
        "its height until the divider moves"
    );

    // The divider makes it taller.
    assert!(pane.press_on_divider(gdk::Key::Down, false));
    wait_for_frames(&test.window, 2);
    assert_eq!(pane.full_preview_height(), height + 10);

    // The text before stays while the next is read, and the next scrolls.
    test.select_named("Build log.txt");
    assert_eq!(
        pane.visible_preview_text().as_deref(),
        Some(TEXT),
        "the text before stays"
    );
    assert!(pane.page_outdated().0);
    wait_until("the long text", || {
        pane.preview_text()
            .is_some_and(|text| text.starts_with("Line 1 of"))
    });
    let scrolling = pane.preview_scrolling().expect("the text scrolls");
    wait_until("the text laid out", || {
        scrolling.upper() > scrolling.page_size() + 1.0
    });
    scrolling.set_value(scrolling.upper());
    assert!(scrolling.value() > 0.0, "scrolled down");

    test.select_named("Documents");
    wait_until("the folder's art", || !pane.shows_full_preview_in_details());
    assert!(pane.shows_preview());
}

/// An office document's pages show in the Details pane as in the Preview
/// pane, and scroll; turning the full preview off shows the document's
/// thumbnail or icon again, as Windows' Details pane does.
///
/// parity: PROP-011
#[gtk::test]
fn the_details_pane_shows_an_office_documents_pages() {
    let cache = tempfile::tempdir().expect("a cache");
    let Some(converter) = documents::test_office(cache.path()) else {
        return;
    };
    let _converter = UsedConverter::new(Some(converter));
    let fixture = Fixture::empty();
    office_documents::write_long(&fixture.path("Annual report.docx"), Kind::Docx, 600);
    let test = laid_out_with_details_pane(&fixture.uri());
    // Only the pane converts documents.
    let mut options = test.context.settings_data().preferences.view_options;
    options.show_previews = false;
    change(
        &test,
        PreferencesUpdate {
            view_options: Some(options),
            ..PreferencesUpdate::default()
        },
        |preferences| !preferences.view_options.show_previews,
    );
    let pane = test.window.details_pane();

    test.select_named("Annual report.docx");
    wait_until("the document's pages in the Details pane", || {
        pane.preview_page_count() >= 2
    });
    assert!(pane.shows_full_preview_in_details() && pane.shows_properties());
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    wait_until("the pages laid out", || {
        scrolling.upper() > scrolling.page_size() + 1.0
    });

    change(
        &test,
        PreferencesUpdate {
            details_full_preview: Some(false),
            ..PreferencesUpdate::default()
        },
        |preferences| !preferences.details_full_preview,
    );
    wait_until("the thumbnail or icon again", || {
        !pane.shows_full_preview_in_details()
    });
    assert_eq!(pane.preview_page_count(), 0);
    assert!(pane.shows_preview() && pane.shows_properties());
}

/// With the full preview off, as Windows' Details pane, a PDF and an
/// `OpenDocument` spreadsheet nobody made a thumbnail of get one made by
/// the pane, at the shared cache's large size, as Windows' pane asks the
/// type's thumbnail handler; with "Show thumbnails in Details, List and
/// Small icons" off too, the rows of Details keep their type icons and
/// ask for none.
///
/// parity: PROP-011, VIEW-058
#[gtk::test]
fn without_the_full_preview_the_details_pane_makes_a_missing_thumbnail() {
    let cache = tempfile::tempdir().expect("a cache");
    let converter = documents::test_office(cache.path());
    let _converter = UsedConverter::new(converter.clone());
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write(
        &fixture.path("Lease agreement.pdf"),
        &[(0x33, 0x66, 0xcc), (0xcc, 0x33, 0x33)],
    );
    let png = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 300, 200)
        .expect("a picture");
    png.fill(0x3366_99ff);
    png.savev(fixture.path("Harbor.png"), "png", &[]).expect("png");
    if converter.is_some() {
        office_documents::write(&fixture.path("Budget.ods"), Kind::Ods, "Budget");
    }
    let test = TestWindow::open(&fixture.uri());
    test.activate("view", Some("details"));
    test.wait_for_listing("the files");
    let mut options = test.context.settings_data().preferences.view_options;
    options.row_thumbnails = false;
    change(
        &test,
        PreferencesUpdate {
            details_full_preview: Some(false),
            view_options: Some(options),
            ..PreferencesUpdate::default()
        },
        |preferences| !preferences.details_full_preview && !preferences.view_options.row_thumbnails,
    );
    test.open_details_pane();
    let pane = test.window.details_pane();
    let cell = |name: &str| {
        descendants::<FileCell>(&test.window)
            .into_iter()
            .find(|cell| cell.is_mapped() && cell.name().starts_with(name))
    };

    let uri = fixture.uri_of("Lease agreement.pdf");
    let cached = |flavor| thumbnail_file(&glib::user_cache_dir(), &uri, flavor).exists();
    assert!(!cached(ThumbnailFlavor::Large), "none made before");
    test.select_named("Lease agreement.pdf");
    wait_until("the PDF's thumbnail in the Details pane", || {
        pane.shown_picture_size().is_some()
    });
    assert!(!pane.shows_full_preview_in_details(), "no pages");
    assert!(cached(ThumbnailFlavor::Large), "made at the large size");
    assert!(!cached(ThumbnailFlavor::Normal), "the rows asked for none");
    assert!(documents::drew_pdf(&uri));

    // The rows keep their type icons, a picture's too.
    wait_for_frames(&test.window, 3);
    for name in ["Lease agreement", "Harbor"] {
        let row = cell(name).unwrap_or_else(|| panic!("{name}'s row"));
        assert!(row.shown_preview().is_none(), "{name} keeps its type icon");
    }

    if converter.is_some() {
        test.select_named("Budget.ods");
        wait_until("the spreadsheet's thumbnail in the Details pane", || {
            pane.shown_picture_size().is_some()
        });
        let budget = fixture.uri_of("Budget.ods");
        assert!(thumbnail_file(&glib::user_cache_dir(), &budget, ThumbnailFlavor::Large).exists());
    }
}

/// With "Show thumbnails in Details, List and Small icons" on, as by
/// default, a picture's row in Details shows its thumbnail; off, its type
/// icon, as Windows 11 draws it.
///
/// parity: VIEW-058
#[gtk::test]
fn row_thumbnails_off_shows_type_icons_in_details() {
    let fixture = Fixture::empty();
    let png = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 300, 200)
        .expect("a picture");
    png.fill(0x3366_99ff);
    png.savev(fixture.path("Harbor.png"), "png", &[]).expect("png");
    let test = TestWindow::open(&fixture.uri());
    test.activate("view", Some("details"));
    test.wait_for_listing("the picture");
    let row = || {
        descendants::<FileCell>(&test.window)
            .into_iter()
            .find(|cell| cell.is_mapped() && cell.name().starts_with("Harbor"))
    };
    wait_until("the picture's thumbnail in its row", || {
        row().is_some_and(|row| row.shown_preview().is_some())
    });

    let mut options = test.context.settings_data().preferences.view_options;
    options.row_thumbnails = false;
    change(
        &test,
        PreferencesUpdate {
            view_options: Some(options),
            ..PreferencesUpdate::default()
        },
        |preferences| !preferences.view_options.row_thumbnails,
    );
    wait_until("the type icon in its row", || {
        row().is_some_and(|row| row.shown_preview().is_none())
    });

    // List and Small icons keep the type icon too; Content, as Windows
    // draws it, the thumbnail.
    for view in ["compact", "small"] {
        test.activate("view", Some(view));
        wait_until(&format!("the picture in {view}"), || row().is_some());
        wait_for_frames(&test.window, 3);
        settle();
        assert!(
            row().is_some_and(|row| row.shown_preview().is_none()),
            "{view} keeps the type icon"
        );
    }
    test.activate("view", Some("content"));
    wait_until("the picture's thumbnail in Content", || {
        row().is_some_and(|row| row.shown_preview().is_some())
    });
}

/// The text of a full preview that has the keyboard keeps it when Alt+P
/// and Alt+Shift+P swap the Details pane and the Preview pane, as real
/// keys press them, and the text moves between them as it is, neither
/// read again nor dimmed.
///
/// parity: PROP-011, VIEW-070
#[gtk::test]
fn the_full_previews_text_keeps_the_keyboard_between_the_panes() {
    use crate::test_support::pointer::{screen_point, Pointer};
    use crate::window::details_pane::PaneMode;

    // Before the window opens, which a new pointer would put away.
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.open_details_pane();
    test.window.present();
    wait_for_frames(&test.window, 3);
    let (x, y) = screen_point(&mut pointer, &test.window, (4.0, 4.0), (8, 8));
    pointer.move_to(x, y);
    wait_until("the window to have the keyboard", || test.window.is_active());
    let pane = test.window.details_pane();
    test.select_named("Notes 2.txt");
    wait_until("the text in the Details pane", || {
        pane.preview_text().as_deref() == Some(TEXT) && pane.shows_full_preview_in_details()
    });
    let text = pane.preview_text_view();
    text.grab_focus();
    wait_until("the text to have the keyboard", || text.has_focus());

    let press = |pointer: &mut Pointer, shift: bool| {
        pointer.hold_key(gdk::Key::Alt_L);
        if shift {
            pointer.hold_key(gdk::Key::Shift_L);
        }
        pointer.tap_key(gdk::Key::p);
        if shift {
            pointer.let_go_key(gdk::Key::Shift_L);
        }
        pointer.let_go_key(gdk::Key::Alt_L);
    };
    for (shift, mode) in [(false, PaneMode::Preview), (true, PaneMode::Details)] {
        press(&mut pointer, shift);
        wait_until(&format!("the {mode:?} pane"), || pane.mode() == mode);
        wait_for_frames(&test.window, 3);
        assert!(
            text.has_focus(),
            "the text keeps the keyboard in the {mode:?} pane"
        );
        assert_eq!(
            gtk::prelude::GtkWindowExt::focus(&test.window).as_ref(),
            Some(text.upcast_ref::<gtk::Widget>()),
            "nothing else took it"
        );
        assert_eq!(pane.visible_preview_text().as_deref(), Some(TEXT));
        assert_eq!(pane.page_outdated(), (false, false), "not read again");
    }
    assert!(pane.shows_full_preview_in_details());
}
