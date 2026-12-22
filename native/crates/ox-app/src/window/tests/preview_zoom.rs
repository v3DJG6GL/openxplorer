// SPDX-License-Identifier: AGPL-3.0-only
//! Zooming the previews (VIEW-078): Ctrl+scroll, a pinch and Ctrl+plus,
//! Ctrl+minus and Ctrl+0 zoom a picture, a document's pages and a text's
//! letters in the Preview pane, the Details pane's preview and Quick
//! preview; plain scrolling still scrolls; each file starts unzoomed;
//! Settings' switch and Pure Windows mode turn it off. Every file is
//! written by the test itself.

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::geometry::laid_out_with_details_pane;
use super::selection::press_key;
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::office_documents::{self, Kind};
use crate::test_support::pdfs;
use crate::thumbnails::documents;
use crate::window::details_pane::DetailsPane;
use crate::window::preview_zoom::{Zoom, ZoomKind};
use crate::window::quick_preview::Shows;

/// Ctrl held, as a scroll's or a key's modifiers.
const CTRL: gdk::ModifierType = gdk::ModifierType::CONTROL_MASK;

/// Longer than the zoom's wait to settle and the pane's redraw after it.
const SETTLED: std::time::Duration = std::time::Duration::from_millis(450);

/// A window on `fixture` with the Preview pane open.
pub(super) fn preview_window(fixture: &Fixture) -> TestWindow {
    let test = laid_out_with_details_pane(&fixture.uri());
    test.activate("preview-pane", None);
    wait_for_frames(&test.window, 2);
    test
}

/// Writes a picture `width` by `height` pixels as `name` in `fixture`.
pub(super) fn write_picture(fixture: &Fixture, name: &str, (width, height): (i32, i32)) {
    let png = crate::test_support::pictures::png_sized(width, height, 0x33_6699);
    std::fs::write(fixture.path(name), png).expect("png");
}

/// `notches` turns of a wheel up (down, when negative) over `surface`,
/// with `modifiers` held, as the zoom's scroll controller hands them on.
fn wheel(
    zoom: &Zoom,
    surface: &gtk::Widget,
    modifiers: gdk::ModifierType,
    notches: f64,
) -> glib::Propagation {
    zoom.scrolled(surface, modifiers, (0.0, -notches), gdk::ScrollUnit::Wheel)
}

/// Whether `a` and `b` are the same level.
pub(super) fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// The pinch gesture on `surface`.
fn pinch_of(surface: &gtk::Widget) -> gtk::GestureZoom {
    surface
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|controller| controller.downcast::<gtk::GestureZoom>().ok())
        .expect("the surface reads pinches")
}

/// The level the pane's pill shows (#43).
fn pill_level(pane: &DetailsPane) -> Option<String> {
    pane.shown_pill().and_then(|pill| pill.level)
}

/// The Preview pane's contents, which read the zoom gestures.
fn contents_surface(pane: &DetailsPane) -> gtk::Widget {
    pane.zoom_surfaces().0
}

/// A picture in the Preview pane grows by a step for each Ctrl+wheel
/// notch, around the pointer, up to eight times its fitted size and down
/// to a quarter of it (#79); a pinch zooms it continuously. The level shows in a badge.
/// Zoomed, a plain wheel pans it rather than scrolling; unzoomed, it is
/// left to scroll. Once the zoom rests, the picture is decoded again
/// larger, so it is drawn sharp, keeping its zoom.
///
/// parity: VIEW-078
#[gtk::test]
fn ctrl_scroll_and_a_pinch_zoom_a_picture_in_the_preview_pane() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Mast.png", (750, 3000));
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Mast.png");
    wait_until("the picture", || pane.preview_picture_size().is_some());
    wait_for_frames(&test.window, 2);
    let (_, decoded) = pane.preview_picture_size().expect("a picture");
    let zoom = pane.zoom().clone();
    let surface = contents_surface(&pane);

    assert_eq!(
        wheel(&zoom, &surface, gdk::ModifierType::empty(), 1.0),
        glib::Propagation::Proceed,
        "a plain wheel is left to scroll"
    );
    assert!(same(zoom.level(), 1.0), "and zooms nothing");

    assert_eq!(wheel(&zoom, &surface, CTRL, 1.0), glib::Propagation::Stop);
    assert!(same(zoom.level(), 1.25), "{}", zoom.level());
    assert!(same(zoom.drawn_level().expect("drawn"), 1.25), "drawn larger");
    // The pane's pill says so, as a share of its own 750 pixels (§3.5),
    // and the badge keeps away (#43).
    let share = zoom.fitted_share(750.0).expect("laid out");
    assert_eq!(
        pill_level(&pane),
        Some(super::super::preview_zoom::percent_text(1.25 * share)),
        "the pill says so"
    );
    assert_eq!(pane.zoom_badge(), None, "no badge beside the pill");

    // Zoomed taller than the pane, a plain wheel pans the picture.
    let before = zoom.offset();
    assert_eq!(
        wheel(&zoom, &surface, gdk::ModifierType::empty(), -1.0),
        glib::Propagation::Stop
    );
    assert!(zoom.offset().1 < before.1, "panned down: {:?}", zoom.offset());

    // At its bottom edge, a plain wheel down is the pane's again.
    for _ in 0..40 {
        wheel(&zoom, &surface, gdk::ModifierType::empty(), -1.0);
    }
    assert_eq!(
        wheel(&zoom, &surface, gdk::ModifierType::empty(), -1.0),
        glib::Propagation::Proceed,
        "panned to its edge, the wheel scrolls the pane"
    );
    assert_eq!(
        wheel(&zoom, &surface, gdk::ModifierType::empty(), 1.0),
        glib::Propagation::Stop,
        "and up pans it back"
    );
    // A sideways Ctrl+scroll is no zoom, and passes.
    assert_eq!(
        zoom.scrolled(&surface, CTRL, (1.0, 0.0), gdk::ScrollUnit::Wheel),
        glib::Propagation::Proceed
    );
    assert!(same(zoom.level(), 1.25));

    // A pinch to twice the size it began at.
    pinch_of(&surface).emit_by_name::<()>("scale-changed", &[&2.0_f64]);
    assert!(same(zoom.level(), 2.5), "{}", zoom.level());

    // Drawn again, sharp, at its zoom.
    wait_for(SETTLED);
    wait_until("the picture decoded larger", || {
        pane.preview_picture_size()
            .is_some_and(|(_, height)| height > decoded)
    });
    assert!(same(zoom.drawn_level().expect("drawn"), 2.5), "the zoom stays");

    for _ in 0..20 {
        wheel(&zoom, &surface, CTRL, 1.0);
    }
    assert!(same(zoom.level(), 8.0), "at most eight times: {}", zoom.level());
    for _ in 0..20 {
        wheel(&zoom, &surface, CTRL, -1.0);
    }
    assert!(
        same(zoom.level(), 0.25),
        "a quarter of fitted at least: {}",
        zoom.level()
    );
}

/// A PDF's pages grow wider than the pane with Ctrl+wheel, scrolling
/// across too, and are drawn again for their new width once the zoom
/// rests; at most four times the pane's width.
///
/// parity: VIEW-078
#[gtk::test]
fn ctrl_scroll_widens_a_pdfs_pages_and_draws_them_again_sharp() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    let colors: Vec<(u8, u8, u8)> = (0..3).map(|page| (0x33, 0x66, 0x30 * page)).collect();
    pdfs::write(&fixture.path("Lease agreement.pdf"), &colors);
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Lease agreement.pdf");
    wait_until("the pages", || pane.preview_page_count() == 3);
    wait_for_frames(&test.window, 3);
    let width = pane.pages_width();
    let drawn = pane.preview_page_sizes()[0].1 .0;
    // The scroller, which takes the keyboard, is named; not the pages too.
    let (scroller, pages) = pane.pages_widgets();
    assert!(gtk::test_accessible_has_property(
        &scroller,
        gtk::AccessibleProperty::Label
    ));
    assert!(!gtk::test_accessible_has_property(
        &pages,
        gtk::AccessibleProperty::Label
    ));
    let zoom = pane.zoom().clone();
    let surface = contents_surface(&pane);
    assert_eq!(
        wheel(&zoom, &surface, gdk::ModifierType::empty(), -1.0),
        glib::Propagation::Proceed,
        "a plain wheel scrolls the pages"
    );

    wheel(&zoom, &surface, CTRL, 1.0);
    wheel(&zoom, &surface, CTRL, 1.0);

    assert!(same(zoom.level(), 1.5));
    wait_until("the pages laid out wider", || {
        pane.pages_width() >= width * 3 / 2 - 2
    });
    let across = pane.preview_page_sizes()[0].0 .0;
    assert!(across > width, "the pages are wider than the pane: {across}");
    wait_for(SETTLED);
    wait_until("the pages drawn again for their width", || {
        pane.preview_page_sizes()
            .first()
            .is_some_and(|(_, (pixels, _))| *pixels >= drawn * 3 / 2 - 2)
    });
    for _ in 0..10 {
        wheel(&zoom, &surface, CTRL, 1.0);
    }
    assert!(same(zoom.level(), 4.0), "at most four times: {}", zoom.level());
}

/// An office document's zoomed pages are not kept in memory as its first
/// pages: selected again, it shows them drawn for the pane, not the
/// larger ones.
///
/// parity: VIEW-078
#[gtk::test]
fn a_documents_zoomed_pages_are_not_kept_as_its_first_pages() {
    let cache = tempfile::tempdir().expect("a cache");
    let Some(converter) = documents::test_office(cache.path()) else {
        return;
    };
    let _converter = documents::UsedConverter::new(Some(converter));
    let fixture = Fixture::standard();
    office_documents::write(&fixture.path("Minutes.odt"), Kind::Odt, "Minutes");
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    let drawn = |pane: &DetailsPane| pane.preview_page_sizes().first().map(|(_, (pixels, _))| *pixels);
    test.select_named("Minutes.odt");
    wait_until("the pages", || pane.preview_page_count() > 0);
    wait_for_frames(&test.window, 3);
    let fitted = drawn(&pane).expect("a page");
    let zoom = pane.zoom().clone();
    let surface = contents_surface(&pane);
    wheel(&zoom, &surface, CTRL, 2.0);
    assert!(same(zoom.level(), 1.5));
    wait_for(SETTLED);
    wait_until("the pages drawn again for their width", || {
        drawn(&pane).is_some_and(|pixels| pixels >= fitted * 3 / 2 - 2)
    });

    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    test.select_named("Minutes.odt");
    wait_until("the pages", || pane.preview_page_count() > 0);
    assert_eq!(drawn(&pane), Some(fitted), "the pages kept are the fitted ones");
}

/// A PDF shown again shows the first page kept in memory at once, with
/// nothing drawn for it and no loading view, then the pages after it;
/// Quick preview's closing lets the kept pages go.
///
/// parity: VIEW-070
#[gtk::test]
fn a_pdf_shown_again_shows_its_kept_first_page_at_once() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    pdfs::write(
        &fixture.path("Lease agreement.pdf"),
        &[(0x33, 0x66, 0xcc), (0xcc, 0x33, 0x33), (0x33, 0xcc, 0x66)],
    );
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Lease agreement.pdf");
    wait_until("the pages", || pane.preview_page_count() == 3);
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());

    // Nothing can be drawn now: a page that shows was kept.
    DetailsPane::fail_pages_wider_than(Some(0));
    test.select_named("Lease agreement.pdf");
    wait_until("the first page kept", || pane.preview_page_count() == 1);
    wait_for(SETTLED);
    assert_eq!(pane.preview_page_count(), 1, "the pages after it were not drawn");
    DetailsPane::fail_pages_wider_than(None);
    assert!(crate::window::details_pane::kept_page_count() > 0);

    // Shown again, the kept page shows with no loading view, and the
    // pages after it arrive.
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    test.select_named("Lease agreement.pdf");
    assert_eq!(pane.preview_page_count(), 1, "the kept page in the step");
    let loading_seen = std::cell::Cell::new(pane.is_loading() || pane.loading_shows());
    wait_until("the pages after it", || {
        loading_seen.set(loading_seen.get() || pane.loading_shows());
        pane.preview_page_count() == 3
    });
    assert!(!loading_seen.get(), "no loading view over a kept page");

    assert!(test
        .window
        .open_quick_preview(test.position_of("Lease agreement.pdf")));
    test.window.close_quick_preview();
    assert_eq!(
        crate::window::details_pane::kept_page_count(),
        0,
        "let go as Quick preview closes"
    );
}

/// Quick preview resting on a file draws the first pages of the PDFs
/// next to it, the next one first, into the pages kept, so a step to one
/// shows its first page in the step itself, with no loading view, and
/// then the pages after it.
///
/// parity: VIEW-086
#[gtk::test]
fn quick_preview_draws_the_next_pdfs_first_page_while_it_rests() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    crate::window::details_pane::forget_kept_pages();
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("1 Notes.txt"), "Minutes of the meeting\n").expect("the text");
    pdfs::write(
        &fixture.path("2 Lease agreement.pdf"),
        &[(0x33, 0x66, 0xcc), (0xcc, 0x33, 0x33), (0x33, 0xcc, 0x66)],
    );
    pdfs::write(&fixture.path("3 Report.pdf"), &[(0xcc, 0x33, 0x33)]);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the card");
    wait_until("the text", || pane.preview_text().is_some());
    // The next file, then the second one ahead: there is none behind.
    wait_until("both PDFs' first pages", || {
        crate::window::details_pane::kept_page_count() == 2
    });

    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    assert_eq!(pane.preview_page_count(), 1, "the first page in the step");
    let loading_seen = std::cell::Cell::new(pane.is_loading() || pane.loading_shows());
    wait_until("the pages after it", || {
        loading_seen.set(loading_seen.get() || pane.loading_shows());
        pane.preview_page_count() == 3
    });
    assert!(!loading_seen.get(), "no loading view over a preloaded page");
    test.window.close_quick_preview();
    assert_eq!(crate::window::details_pane::kept_page_count(), 0);
}

/// Quick preview resting on a file reads the pictures next to it too, to
/// fit its room, so a step to one shows it in the step itself, with no
/// loading view and nothing read; they go as the card closes.
///
/// parity: VIEW-086
#[gtk::test]
fn quick_preview_reads_the_next_pictures_while_it_rests() {
    crate::window::details_pane::forget_kept_pages();
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("1 Notes.txt"), "Minutes of the meeting\n").expect("the text");
    write_picture(&fixture, "2 Harbor.png", (1600, 1000));
    write_picture(&fixture, "3 Meadow.png", (800, 600));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the card");
    wait_until("the text", || pane.preview_text().is_some());
    wait_until("both pictures", || {
        crate::window::details_pane::kept_page_count() == 2
    });

    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    assert_eq!(
        test.window.quick_preview_shows(),
        Some(Shows::Picture),
        "in the step"
    );
    let texture = test
        .window
        .quick_preview_texture()
        .expect("the picture read ahead");
    assert!(
        texture.width() > 400,
        "read to fit the room, not a thumbnail: {}",
        texture.width()
    );
    assert!(
        !test
            .window
            .quick_preview_loading()
            .is_some_and(|(loading, _)| loading),
        "no loading view over a picture read ahead"
    );
    test.window.close_quick_preview();
    assert_eq!(crate::window::details_pane::kept_page_count(), 0);
}

/// A picture read ahead and then replaced, with its size and time kept,
/// shows at once and is read anew as soon as it is found otherwise: the
/// new picture replaces the one read ahead (review of #78).
///
/// parity: VIEW-086
#[gtk::test]
fn a_picture_replaced_after_it_was_read_ahead_is_read_anew() {
    crate::window::details_pane::forget_kept_pages();
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("1 Notes.txt"), "Minutes of the meeting\n").expect("the text");
    let red = crate::test_support::pictures::png_sized(800, 600, 0xff_0000);
    let blue = crate::test_support::pictures::png_sized(800, 600, 0x00_00ff);
    assert_eq!(red.len(), blue.len(), "the same size");
    let path = fixture.path("2 Harbor.png");
    std::fs::write(&path, &red).expect("png");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the card");
    wait_until("the text", || pane.preview_text().is_some());
    wait_until("the picture read ahead", || {
        crate::window::details_pane::kept_page_count() == 1
    });
    let when = std::fs::metadata(&path)
        .and_then(|file| file.modified())
        .expect("its time");
    std::fs::write(&path, &blue).expect("png");
    std::fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_modified(when))
        .expect("its time kept");

    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    let first_pixel = |test: &TestWindow| {
        let texture = test.window.quick_preview_texture()?;
        let mut bytes = vec![0_u8; usize::try_from(texture.width() * texture.height() * 4).ok()?];
        texture.download(&mut bytes, usize::try_from(texture.width() * 4).ok()?);
        Some([bytes[0], bytes[1], bytes[2]])
    };
    // GDK downloads in its native byte order, B G R A here.
    wait_until("the new picture", || first_pixel(&test) == Some([0xff, 0, 0]));
    test.window.close_quick_preview();
}

/// An office document only read ahead, never shown, leaves nothing
/// behind: its PDF goes from the cache as the card closes. One shown
/// keeps it, and so does one whose PDF was there before.
///
/// parity: VIEW-086
#[gtk::test]
fn a_document_only_read_ahead_leaves_no_pdf_behind() {
    let cache = tempfile::tempdir().expect("a cache");
    let Some(converter) = documents::test_office(cache.path()) else {
        return;
    };
    let _converter = documents::UsedConverter::new(Some(converter.clone()));
    crate::window::details_pane::forget_kept_pages();
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("1 Notes.txt"), "Minutes of the meeting\n").expect("the text");
    let plan = fixture.path("2 Quarterly plan.docx");
    office_documents::write(&plan, Kind::Docx, "Quarterly plan");
    let test = TestWindow::open(&fixture.uri());
    let converted = || converter.has_converted(&plan);
    let read_ahead = |test: &TestWindow| {
        assert!(test.window.open_quick_preview(0));
        let pane = test.window.quick_preview_pane().expect("the card");
        wait_until("the text", || pane.preview_text().is_some());
        wait_until("the plan read ahead", || {
            crate::window::details_pane::kept_page_count() == 1
        });
        pane
    };

    read_ahead(&test);
    assert!(converted());
    test.window.close_quick_preview();
    wait_until("its PDF gone", || !converted());

    let pane = read_ahead(&test);
    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    wait_until("the plan shown", || pane.document_page().is_some());
    test.window.close_quick_preview();
    wait_for(std::time::Duration::from_millis(300));
    assert!(converted(), "a document shown keeps its PDF");

    read_ahead(&test);
    test.window.close_quick_preview();
    wait_for(std::time::Duration::from_millis(300));
    assert!(converted(), "a PDF there before stays");
}

/// A PDF replaced with another of the same size and time, as `cp -p`
/// leaves it, shows the kept first page of the one before only until the
/// new file is read: then the new one from its first page, with no
/// loading view between.
///
/// parity: VIEW-070
#[gtk::test]
fn a_pdf_replaced_with_its_time_kept_is_read_again_from_its_first_page() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let (blue, green) = ((0x33, 0x66, 0xcc), (0x33, 0xcc, 0x66));
    let fixture = Fixture::standard();
    let path = fixture.path("Lease agreement.pdf");
    pdfs::write(&path, &[blue, (0xcc, 0x33, 0x33)]);
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    let close = |color: Option<(u8, u8, u8)>, to: (u8, u8, u8)| {
        color.is_some_and(|(r, g, b)| r.abs_diff(to.0) < 8 && g.abs_diff(to.1) < 8 && b.abs_diff(to.2) < 8)
    };
    test.select_named("Lease agreement.pdf");
    wait_until("the blue pages", || {
        pane.preview_page_count() == 2 && close(pane.first_page_color(), blue)
    });
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());

    let elsewhere = tempfile::tempdir().expect("a folder");
    let new = elsewhere.path().join("new.pdf");
    pdfs::write(&new, &[green, (0xcc, 0x33, 0x33)]);
    let before = std::fs::metadata(&path).expect("the PDF");
    assert_eq!(std::fs::metadata(&new).expect("the new PDF").len(), before.len());
    std::fs::File::options()
        .write(true)
        .open(&new)
        .and_then(|file| file.set_modified(before.modified()?))
        .expect("its time");
    std::fs::copy(&new, &path).expect("replaced");
    std::fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_modified(before.modified()?))
        .expect("the time kept");

    test.select_named("Lease agreement.pdf");
    let loading_seen = std::cell::Cell::new(false);
    wait_until("the new first page", || {
        loading_seen.set(loading_seen.get() || pane.loading_shows());
        close(pane.first_page_color(), green)
    });
    wait_until("both pages", || pane.preview_page_count() == 2);
    assert!(!loading_seen.get(), "the old pages stay until the new ones show");
}

/// A text's letters grow a step with each Ctrl+wheel notch and with a
/// touchpad's smooth Ctrl+scroll, from half to three times their size;
/// a pinch takes them to the nearest step. Plain scrolling still scrolls.
///
/// parity: VIEW-078
#[gtk::test]
fn ctrl_scroll_and_a_pinch_change_a_texts_size() {
    let fixture = Fixture::standard();
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    wait_for_frames(&test.window, 2);
    let zoom = pane.zoom().clone();
    let surface = contents_surface(&pane);
    assert_eq!(
        wheel(&zoom, &surface, gdk::ModifierType::empty(), -1.0),
        glib::Propagation::Proceed
    );
    assert!(same(pane.text_zoom(), 1.0));

    wheel(&zoom, &surface, CTRL, 1.0);
    assert!(same(pane.text_zoom(), 1.1), "{}", pane.text_zoom());
    assert_eq!(pill_level(&pane).as_deref(), Some("110\u{a0}%"));
    // A touchpad's 30 pixels make less than a step; 60 more make one.
    zoom.scrolled(&surface, CTRL, (0.0, -30.0), gdk::ScrollUnit::Surface);
    assert!(same(pane.text_zoom(), 1.1));
    zoom.scrolled(&surface, CTRL, (0.0, -30.0), gdk::ScrollUnit::Surface);
    assert!(same(pane.text_zoom(), 1.25), "{}", pane.text_zoom());

    pinch_of(&surface).emit_by_name::<()>("scale-changed", &[&1.45_f64]);
    assert!(
        same(pane.text_zoom(), 1.75),
        "1.25 × 1.45 is nearest 1.75: {}",
        pane.text_zoom()
    );

    for _ in 0..20 {
        wheel(&zoom, &surface, CTRL, 1.0);
    }
    assert!(same(pane.text_zoom(), 3.0), "three times at most");
    for _ in 0..30 {
        wheel(&zoom, &surface, CTRL, -1.0);
    }
    assert!(same(pane.text_zoom(), 0.5), "half at least");
}

/// With the preview's text holding the keyboard, Ctrl+plus, the number
/// pad's plus, Ctrl+minus and Ctrl+0 zoom it, and leave the window's text
/// size; with the file list holding it, Ctrl+plus changes the text size
/// as before.
///
/// parity: VIEW-078
#[gtk::test]
fn the_zoom_keys_zoom_the_preview_with_the_keyboard_and_leave_the_lists() {
    let fixture = Fixture::standard();
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    let text_size = test.window.skin().text_size();
    assert!(pane.preview_text_view().grab_focus());

    test.activate("text-larger", None);
    assert!(same(pane.text_zoom(), 1.1), "{}", pane.text_zoom());
    test.activate("fit-all-columns", None);
    assert!(same(pane.text_zoom(), 1.25), "the number pad's plus");
    test.activate("text-smaller", None);
    assert!(same(pane.text_zoom(), 1.1));
    test.activate("text-reset", None);
    assert!(same(pane.text_zoom(), 1.0));
    assert_eq!(test.window.skin().text_size(), text_size, "the text size stays");

    test.window.folder_pane().focus_view();
    test.activate("text-larger", None);
    assert!(same(pane.text_zoom(), 1.0), "the list's key is its own");
    assert_ne!(test.window.skin().text_size(), text_size, "the text size grew");
    test.activate("text-reset", None);
    assert_eq!(test.window.skin().text_size(), text_size);
}

/// Another file starts unzoomed, and so does the one zoomed before when
/// it is selected again.
///
/// parity: VIEW-078
#[gtk::test]
fn another_file_starts_unzoomed() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Wide.png", (1200, 600));
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Wide.png");
    wait_until("the picture", || pane.preview_picture_size().is_some());
    let zoom = pane.zoom().clone();
    let surface = contents_surface(&pane);
    wheel(&zoom, &surface, CTRL, 2.0);
    assert!(same(zoom.level(), 1.5));

    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    assert!(same(zoom.level(), 1.0), "the text starts unzoomed");
    assert!(same(pane.text_zoom(), 1.0));

    // A file shown within the wait to rest: no "Zoom 100%" follows.
    wheel(&zoom, &surface, CTRL, 1.0);
    assert!(zoom.settles());
    zoom.set_subject(Some("file:///home/demo/Elsewhere/Other.png"));
    assert!(!zoom.settles(), "nothing left to announce");
    assert_eq!(zoom.badge_text(), None);

    test.select_named("Wide.png");
    wait_until("the picture", || pane.preview_picture_size().is_some());
    assert!(
        same(zoom.drawn_level().unwrap_or_default(), 1.0),
        "and the picture again"
    );
}

/// With Settings' "Zoom previews with Ctrl+scroll or pinch" off, or Pure
/// Windows mode on, the gestures and keys leave the preview as it is and
/// do what they do elsewhere; a zoomed preview goes back to its size.
///
/// parity: VIEW-078
#[gtk::test]
fn the_setting_off_and_pure_windows_mode_leave_previews_unzoomed() {
    let fixture = Fixture::standard();
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    let zoom = pane.zoom().clone();
    let surface = contents_surface(&pane);
    wheel(&zoom, &surface, CTRL, 1.0);
    assert!(same(pane.text_zoom(), 1.1));

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        preview_zoom: Some(false),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    assert!(same(pane.text_zoom(), 1.0), "back to its size");
    assert_eq!(wheel(&zoom, &surface, CTRL, 1.0), glib::Propagation::Proceed);
    pinch_of(&surface).emit_by_name::<()>("scale-changed", &[&2.0_f64]);
    assert!(same(pane.text_zoom(), 1.0), "neither the wheel nor a pinch zooms");
    assert!(pane.preview_text_view().grab_focus());
    let text_size = test.window.skin().text_size();
    test.activate("text-larger", None);
    assert!(same(pane.text_zoom(), 1.0), "nor the keys");
    assert_ne!(
        test.window.skin().text_size(),
        text_size,
        "which change the text size"
    );
    test.activate("text-reset", None);

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        preview_zoom: Some(true),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    assert_eq!(wheel(&zoom, &surface, CTRL, 1.0), glib::Propagation::Stop);
    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    assert!(!test.context.settings_data().preferences.preview_zoom);
    assert!(!zoom.is_enabled(), "Pure Windows mode turns it off");
    assert!(same(pane.text_zoom(), 1.0));
    assert_eq!(wheel(&zoom, &surface, CTRL, 1.0), glib::Propagation::Proceed);
    assert!(
        !test.window.quick_preview_zoom().expect("installed").is_enabled(),
        "in Quick preview too"
    );
}

/// The Details pane zooms its picture of an image, decoded again larger
/// once the zoom rests, and its full preview's text.
///
/// parity: VIEW-078
#[gtk::test]
fn the_details_pane_zooms_its_picture_and_its_full_preview() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Photo.png", (1600, 1200));
    let test = laid_out_with_details_pane(&fixture.uri());
    let pane = test.window.details_pane().clone();
    test.select_named("Photo.png");
    wait_until("the picture", || pane.shown_picture_size().is_some());
    wait_for_frames(&test.window, 2);
    let (decoded, _) = pane.shown_picture_size().expect("a picture");
    let zoom = pane.zoom().clone();
    let (_, picture_area) = pane.zoom_surfaces();

    assert_eq!(wheel(&zoom, &picture_area, CTRL, 1.0), glib::Propagation::Stop);
    assert!(same(zoom.drawn_level().expect("drawn"), 1.25));
    wait_for(SETTLED);
    wait_until("the picture decoded larger", || {
        pane.shown_picture_size()
            .is_some_and(|(width, _)| width > decoded)
    });
    assert!(same(zoom.drawn_level().expect("drawn"), 1.25), "the zoom stays");

    test.select_named("Notes 2.txt");
    wait_until("the full preview's text", || pane.preview_text().is_some());
    wait_for_frames(&test.window, 2);
    assert_eq!(
        wheel(&zoom, &contents_surface(&pane), CTRL, 1.0),
        glib::Propagation::Stop
    );
    assert!(same(pane.text_zoom(), 1.1), "{}", pane.text_zoom());
}

/// Presses `key` with `modifiers` on the quick preview, as its own key
/// handling takes it.
fn press_in_preview(test: &TestWindow, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let layer = test.window.quick_preview_layer().expect("installed");
    let controller = layer
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
        .expect("the quick preview takes keys");
    let no_keycode = 0_u32;
    controller.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &no_keycode, &modifiers])
}

/// Quick preview zooms its picture with Ctrl+wheel and Ctrl+plus, which
/// it no longer swallows, and its code's letters; the next item starts
/// unzoomed.
///
/// parity: VIEW-078
#[gtk::test]
fn quick_preview_zooms_a_picture_and_codes_letters() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "1 Photo.png", (800, 600));
    std::fs::write(
        fixture.path("2 main.rs"),
        "fn main() {\n    println!(\"Synthetic test data\");\n}\n",
    )
    .expect("the code");
    let test = TestWindow::open(&fixture.uri());
    test.window.folder_pane().focus_view();
    test.window.folder_pane().select_and_reveal(0);
    wait_until("the item has keyboard focus", || {
        test.window.folder_pane().focused_position() == Some(0)
    });
    press_key(&test, gdk::Key::space, gdk::ModifierType::empty());
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 2);
    let zoom = test.window.quick_preview_zoom().expect("installed");
    let room = test.window.quick_preview_room().expect("installed");

    assert_eq!(wheel(&zoom, &room, CTRL, 1.0), glib::Propagation::Stop);
    assert!(same(zoom.drawn_level().expect("drawn"), 1.25));
    assert!(press_in_preview(&test, gdk::Key::plus, CTRL));
    assert!(same(zoom.level(), 1.5), "Ctrl+plus: {}", zoom.level());
    assert!(test.window.shows_quick_preview(), "and nothing else");
    assert!(press_in_preview(&test, gdk::Key::_0, CTRL));
    assert!(same(zoom.level(), 1.0), "Ctrl+0");

    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    wait_until("the code", || {
        test.window.quick_preview_shows() == Some(Shows::Code)
    });
    assert!(press_in_preview(&test, gdk::Key::equal, CTRL));
    assert!(
        same(zoom.drawn_level().expect("drawn"), 1.1),
        "the code's letters"
    );
    wheel(&zoom, &room, CTRL, 1.0);
    assert!(same(zoom.drawn_level().expect("drawn"), 1.25));
}

/// Through the X server, Quick preview's picture zooms out below Fit
/// (#79, owner 2026-12-22) by Ctrl+wheel, the plain wheel, ↓, Ctrl+minus
/// and −, a step each, centred, down to a quarter of its fitted size,
/// where − is disabled and the keyboard goes on to +; the level says its
/// true scale, as the badge does, and + goes back up through Fit
/// exactly. Pictures at 50 %, wide and upright, in the card and Fill
/// window, for review.
///
/// parity: VIEW-078
#[gtk::test]
fn quick_preview_zooms_a_picture_out_below_fit() {
    use super::enlarged_preview::press;
    use crate::test_support::harness::capture;
    use crate::test_support::pointer::{screen_point, Button, Pointer};
    use crate::window::preview_controls::PreviewControls;
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (2400, 1600));
    write_picture(&fixture, "Tower.png", (1200, 2000));
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1100, 800);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(0));
    // While the picture loads its bar says "Fit" already, and zooms nothing.
    let shown = || {
        test.window
            .with_quick_preview_controls(PreviewControls::picture_zoom)
            .flatten()
            .filter(|_| {
                test.window
                    .quick_preview_loading()
                    .is_some_and(|(loading, _)| !loading)
            })
    };
    wait_until("fitted", || shown().is_some_and(|(_, level)| level == "Fit"));
    let controls = || shown().expect("a picture's zoom controls");
    let zoom = test.window.quick_preview_zoom().expect("installed");
    let room = test.window.quick_preview_room().expect("installed");
    let mut pointer = Pointer::connect();
    let middle = (f64::from(room.width()) / 2.0, f64::from(room.height()) / 2.0);
    let (x, y) = screen_point(&mut pointer, &room, middle, (720, 500));
    pointer.move_to(x, y);

    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap(Button::WheelDown);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("Ctrl+wheel below Fit", || same(zoom.level(), 0.8));
    pointer.tap(Button::WheelDown);
    wait_until("the plain wheel too", || same(zoom.level(), 1.0 / 1.5));
    assert!(press(&test, gdk::Key::Down));
    assert!(same(zoom.level(), 0.5), "↓: {}", zoom.level());
    assert!(
        same(zoom.offset().0, 0.25) && same(zoom.offset().1, 0.25),
        "centred: {:?}",
        zoom.offset()
    );
    let share = zoom.fitted_share(2400.0).expect("laid out");
    assert_eq!(
        controls().1,
        super::super::preview_zoom::percent_text(0.5 * share),
        "its true scale"
    );
    assert_eq!(zoom.badge_text(), Some(controls().1), "the badge says the same");
    capture(&test.window, "zoom-out-picture-card.png");
    assert!(press(&test, gdk::Key::f));
    wait_until("the card fills the window", || {
        test.window
            .quick_preview_layer()
            .is_some_and(|layer| !layer.glides())
    });
    assert!(same(zoom.level(), 0.5), "Fill window keeps it: {}", zoom.level());
    capture(&test.window, "zoom-out-picture-fill.png");
    assert!(press(&test, gdk::Key::f));

    assert!(press_in_preview(&test, gdk::Key::minus, CTRL));
    assert!(same(zoom.level(), 1.0 / 3.0), "Ctrl+minus: {}", zoom.level());
    let (buttons, _) = controls();
    let [zoom_out, zoom_in, _] = buttons.as_slice() else {
        panic!("−, + and Fit");
    };
    assert!(zoom_out.is_sensitive());
    // − is the bar's Tab stop, as ← and → in the bar make it, and has
    // the keyboard.
    zoom_in.set_focusable(false);
    zoom_out.set_focusable(true);
    assert!(zoom_out.grab_focus());
    zoom_out.emit_clicked();
    assert!(same(zoom.level(), 0.25), "−: {}", zoom.level());
    assert!(!zoom_out.is_sensitive(), "− at the least level");
    assert!(zoom_in.has_focus(), "the keyboard goes on to +");
    assert!(
        zoom_in.is_focusable() && !zoom_out.is_focusable(),
        "and the Tab stop"
    );
    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap(Button::WheelDown);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_for(SETTLED);
    assert!(same(zoom.level(), 0.25), "no further: {}", zoom.level());

    let mut levels = Vec::new();
    while zoom.level() < 1.0 - 0.001 {
        zoom_in.emit_clicked();
        levels.push(zoom.level());
    }
    assert!(
        levels.last().is_some_and(|level| same(*level, 1.0)),
        "Fit exactly: {levels:?}"
    );
    assert_eq!(levels.len(), 5, "a step each: {levels:?}");
    assert!(zoom_out.is_sensitive());
    assert_eq!(controls().1, "Fit");
    zoom_in.emit_clicked();
    assert_eq!(zoom.badge_text(), Some(controls().1), "above Fit too");

    // An upright picture at 50 %, in the card and Fill window.
    // + has the keyboard, so Alt+→ steps, and Ctrl+minus zooms.
    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::ALT_MASK
    ));
    wait_until("the upright picture", || {
        test.window.quick_preview_name().as_deref() == Some("Tower.png")
            && shown().is_some_and(|(_, level)| level == "Fit")
    });
    for _ in 0..3 {
        assert!(press_in_preview(&test, gdk::Key::minus, CTRL));
    }
    assert!(
        same(zoom.level(), 0.5),
        "Ctrl+minus three times: {}",
        zoom.level()
    );
    wait_until("the badge says as the bar", || {
        zoom.badge_text() == Some(controls().1)
    });
    capture(&test.window, "zoom-out-portrait-card.png");
    assert!(press(&test, gdk::Key::f));
    wait_until("the card fills the window", || {
        test.window
            .quick_preview_layer()
            .is_some_and(|layer| !layer.glides())
    });
    capture(&test.window, "zoom-out-portrait-fill.png");
}

/// Through the X server: Ctrl with a wheel notch over a text preview makes
/// its letters larger, a plain notch scrolls it, and Ctrl+= with the text
/// holding the keyboard makes them larger again, the window's text size
/// staying as it is.
///
/// parity: VIEW-078
#[gtk::test]
fn a_real_ctrl_wheel_and_key_zoom_a_text_preview() {
    use crate::test_support::pointer::{screen_point, Button, Pointer};
    use std::fmt::Write as _;
    let fixture = Fixture::empty();
    let mut lines = String::new();
    for line in 0..400 {
        writeln!(lines, "Line {line} of synthetic notes").expect("a string");
    }
    std::fs::write(fixture.path("Notes.txt"), lines).expect("the notes");
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Notes.txt");
    wait_until("the text", || pane.preview_text().is_some());
    wait_for_frames(&test.window, 3);
    let view = pane.preview_text_view();
    let text_size = test.window.skin().text_size();

    let mut pointer = Pointer::connect();
    let middle = (f64::from(view.width()) / 2.0, f64::from(view.height()) / 2.0);
    let (x, y) = screen_point(&mut pointer, &view, middle, (720, 500));
    pointer.move_to(x, y);
    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap(Button::WheelUp);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("the letters larger", || same(pane.text_zoom(), 1.1));

    let scrolling = pane.preview_scrolling().expect("the text scrolls");
    pointer.tap(Button::WheelDown);
    pointer.tap(Button::WheelDown);
    wait_until("the text scrolled", || scrolling.value() > 0.0);
    assert!(same(pane.text_zoom(), 1.1), "a plain wheel does not zoom");

    assert!(view.grab_focus());
    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap_key(gdk::Key::equal);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("the letters larger again", || same(pane.text_zoom(), 1.25));
    assert_eq!(test.window.skin().text_size(), text_size, "the text size stays");
}

/// The zoom's controls, for buttons such as an enlarged preview's: in,
/// out, Fit and 1:1 on a picture, telling a listener each change and
/// what is zoomed; the letters' size on code; nothing while zooming is
/// off.
///
/// parity: VIEW-078
#[gtk::test]
fn buttons_drive_the_zoom_and_hear_its_changes() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "1 Photo.png", (3200, 2400));
    std::fs::write(fixture.path("2 main.rs"), "fn main() {}\n").expect("the code");
    let test = TestWindow::open(&fixture.uri());
    test.window.folder_pane().focus_view();
    test.window.folder_pane().select_and_reveal(0);
    wait_until("the item has keyboard focus", || {
        test.window.folder_pane().focused_position() == Some(0)
    });
    press_key(&test, gdk::Key::space, gdk::ModifierType::empty());
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 2);
    let zoom = test.window.quick_preview_zoom().expect("installed");
    let heard = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    zoom.connect_changed({
        let heard = heard.clone();
        move |zoom| {
            heard
                .borrow_mut()
                .push((zoom.level(), zoom.kind(), zoom.applies()));
        }
    });
    assert!(zoom.applies());
    assert_eq!(zoom.kind(), Some(ZoomKind::Picture));

    assert!(zoom.zoom_in());
    assert!(zoom.zoom_in());
    assert!(same(zoom.level(), 1.5));
    assert!(zoom.zoom_out());
    assert!(same(zoom.level(), 1.25));
    let one_to_one = zoom.actual_size_level(3200.0).expect("a picture");
    assert!(one_to_one > 1.25, "the picture is fitted smaller: {one_to_one}");
    assert!(zoom.actual_size(3200.0));
    assert!(same(zoom.level(), one_to_one));
    assert!(zoom.fit());
    assert!(same(zoom.level(), 1.0));
    let levels: Vec<f64> = heard.borrow().iter().map(|(level, _, _)| *level).collect();
    assert_eq!(levels.len(), 5, "each change is told: {levels:?}");
    assert!(heard
        .borrow()
        .iter()
        .all(|(_, kind, applies)| *kind == Some(ZoomKind::Picture) && *applies));

    assert!(press_in_preview(
        &test,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    wait_until("the code", || {
        test.window.quick_preview_shows() == Some(Shows::Code)
    });
    assert_eq!(zoom.kind(), Some(ZoomKind::Text), "told the code's letters");
    assert_eq!(
        heard.borrow().last().map(|(_, kind, _)| *kind),
        Some(Some(ZoomKind::Text))
    );
    assert!(zoom.zoom_in());
    assert!(same(zoom.drawn_level().expect("drawn"), 1.1));
    assert_eq!(
        zoom.actual_size_level(0.0),
        Some(1.0),
        "1:1 is the letters' own size"
    );

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        preview_zoom: Some(false),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    assert!(!zoom.applies(), "off, the buttons hide");
    assert_eq!(heard.borrow().last().map(|(_, _, applies)| *applies), Some(false));
    assert!(!zoom.zoom_in());
}

/// Zoomed pages scrolled to past those drawn sharp for the zoom are drawn
/// for it too once the scroll rests, not left as the smaller pictures.
///
/// parity: VIEW-078
#[gtk::test]
fn zoomed_pages_scrolled_to_are_drawn_sharp_too() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    let colors: Vec<(u8, u8, u8)> = (0..30).map(|page| (0x33, 0x66, page * 8)).collect();
    pdfs::write(&fixture.path("Handbook.pdf"), &colors);
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Handbook.pdf");
    wait_until("the pages", || {
        pane.document_page().is_some_and(|(_, count)| count == 30) && pane.reading_window_drawn()
    });
    wait_for_frames(&test.window, 3);
    let drawn = pane.preview_page_sizes()[0].1 .0;
    let zoom = pane.zoom().clone();
    for _ in 0..5 {
        assert!(zoom.zoom_in());
    }
    assert!(same(zoom.level(), 4.0));
    let sharp = |index: usize| {
        pane.preview_page_sizes()
            .get(index)
            .is_some_and(|(_, (pixels, _))| *pixels >= drawn * 3)
    };
    wait_for(SETTLED);
    wait_until("the first pages drawn for the zoom", || sharp(0));
    assert!(!sharp(25), "page 26 is far from the view");

    let scroller = pane.preview_scrolling().expect("the pages scroll");
    // A read of the pages scrolled to that fails is tried again, once,
    // on the next rest on them.
    DetailsPane::fail_pages_wider_than(Some(drawn * 2));
    let failing = pane.pages_reads();
    scroller.set_value(pane.preview_page_top(25).expect("page 26"));
    wait_until("the read of page 26 tried", || pane.pages_reads() == failing + 1);
    wait_for(SETTLED);
    DetailsPane::fail_pages_wider_than(None);
    assert!(!sharp(25), "the failed read drew nothing");
    scroller.set_value(scroller.value() + 20.0);
    wait_for(SETTLED);
    wait_until("page 26 drawn for the zoom", || sharp(25));
    assert_eq!(pane.pages_reads(), failing + 2, "tried again once");

    // A small scroll within the batch read, and back to pages drawn
    // sharp, read nothing again.
    let reads = pane.pages_reads();
    scroller.set_value(scroller.value() + 40.0);
    wait_for(SETTLED);
    assert_eq!(pane.pages_reads(), reads, "the batch read is not read again");
    scroller.set_value(0.0);
    wait_for(SETTLED);
    wait_for_frames(&test.window, 2);
    assert!(sharp(0));
    assert_eq!(pane.pages_reads(), reads, "pages drawn sharp are not read again");
}

/// Decodes asked one after another for a zoomed picture in Quick preview
/// draw the last one asked for, the earlier one stopped, whatever order
/// they finish in.
///
/// parity: VIEW-078
#[gtk::test]
fn quick_preview_draws_the_last_sharper_picture_asked_for() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Panorama.png", (6400, 4800));
    let test = TestWindow::open(&fixture.uri());
    test.window.folder_pane().focus_view();
    test.window.folder_pane().select_and_reveal(0);
    wait_until("the item has keyboard focus", || {
        test.window.folder_pane().focused_position() == Some(0)
    });
    press_key(&test, gdk::Key::space, gdk::ModifierType::empty());
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let (fitted, _, _) = test.window.quick_preview_sharpening().expect("a picture");
    assert!(fitted * 2 < 6400, "a room smaller than the picture: {fitted}");

    test.window.sharpen_quick_picture(8.0);
    test.window.sharpen_quick_picture(2.0);

    wait_until("the decode done", || {
        test.window
            .quick_preview_sharpening()
            .is_some_and(|(_, _, sharpening)| !sharpening)
    });
    wait_for(std::time::Duration::from_millis(600));
    let (_, (width, _), _) = test.window.quick_preview_sharpening().expect("a picture");
    assert!(
        (width - fitted * 2).abs() <= 1,
        "the picture drawn is the one asked last, {} wide, not {width}",
        fitted * 2
    );
}
