// SPDX-License-Identifier: AGPL-3.0-only
//! The details and Preview panes' left edge (PROP-041): the keys move it
//! within its limits and save the width for every window, Home, a
//! double-click and the "Sidebar and column widths" reset return the
//! window's own width, a narrower window shows less of a wide pane,
//! screen readers read it as a separator with a value, and a wider pane
//! shows a picture of the content larger.

use gtk::gdk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pdfs;
use crate::thumbnails::documents;
use crate::window::details_pane::DetailsPane;
use crate::window::details_pane::{LEAST_PANE_WIDTH, PANE_WIDTH};

/// A window wide enough for a wide pane, showing the Details pane with a
/// file selected, laid out.
fn window_with_pane(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    if !test.window.details_pane().is_visible() {
        test.activate("details-pane", None);
    }
    test.select_named("Notes 2.txt");
    test.window.set_default_size(1400, 900);
    test.window.present();
    wait_for_frames(&test.window, 3);
    test
}

/// The pane width the settings keep.
fn saved(test: &TestWindow) -> Option<u32> {
    test.context.settings_data().preferences.details_pane_width
}

/// parity: PROP-041
#[gtk::test]
fn the_keys_resize_the_pane_and_home_returns_the_windows_width() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let edge = pane.width_edge();
    assert!(edge.is_visible() && edge.is_focusable());
    assert_eq!(edge.accessible_role(), gtk::AccessibleRole::Separator);
    assert_eq!(edge.tooltip_text(), None, "no tooltip, as Windows' dividers");
    assert!(gtk::test_accessible_has_property(
        &edge,
        gtk::AccessibleProperty::Label
    ));
    assert_eq!(pane.chosen_width(), None, "the window's width at first");
    let least_window = test.window.measure(gtk::Orientation::Horizontal, -1).0;
    assert_eq!(drawn_width(pane), PANE_WIDTH);

    assert!(pane.press_on_width_edge(gdk::Key::Left, false));
    assert_eq!(pane.chosen_width(), Some(PANE_WIDTH + 10), "Left widens it");
    assert!(pane.press_on_width_edge(gdk::Key::Left, true));
    assert_eq!(pane.chosen_width(), Some(PANE_WIDTH + 50));
    assert!(pane.press_on_width_edge(gdk::Key::Right, false));
    assert_eq!(pane.chosen_width(), Some(PANE_WIDTH + 40));
    wait_until("the pane to widen", || drawn_width(pane) == PANE_WIDTH + 40);
    // Screen readers read the width and its limits.
    let widest = test.window.widest_details_pane();
    assert_eq!(
        edge.announced_values(),
        Some((LEAST_PANE_WIDTH, widest, PANE_WIDTH + 40))
    );
    wait_until("the width to be saved", || {
        saved(&test) == u32::try_from(PANE_WIDTH + 40).ok()
    });

    for _ in 0..20 {
        pane.press_on_width_edge(gdk::Key::Right, true);
    }
    assert_eq!(pane.chosen_width(), Some(LEAST_PANE_WIDTH), "never under 180");
    assert!(pane.press_on_width_edge(gdk::Key::End, false));
    assert_eq!(pane.chosen_width(), Some(widest), "End: the most allowed");
    wait_for_frames(&test.window, 3);
    assert!(
        test.window.imp().folder_pane.width() >= 300,
        "the files keep their room"
    );
    assert!(
        test.window.measure(gtk::Orientation::Horizontal, -1).0 <= least_window,
        "a wide pane never keeps the window from narrowing"
    );
    assert!(edge.request_value(400.0), "a screen reader can set it");
    assert_eq!(pane.chosen_width(), Some(400));
    assert!(!pane.press_on_width_edge(gdk::Key::a, false), "a letter goes on");

    assert!(pane.press_on_width_edge(gdk::Key::Home, false));
    assert_eq!(pane.chosen_width(), None, "Home: the window's width");
    wait_until("the pane to narrow", || drawn_width(pane) == PANE_WIDTH);
    wait_until("the width to be cleared", || saved(&test).is_none());
}

/// A double-click on the edge, and Settings' "Sidebar and column widths"
/// reset, return the pane to the width the window gives it.
///
/// parity: PROP-041
#[gtk::test]
fn a_double_click_and_the_layout_reset_return_the_windows_width() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    assert!(pane.press_on_width_edge(gdk::Key::Left, true));
    wait_until("the width to be saved", || saved(&test).is_some());

    pane.double_click_width_edge();
    assert_eq!(pane.chosen_width(), None);
    wait_until("the width to be cleared", || saved(&test).is_none());

    assert!(pane.press_on_width_edge(gdk::Key::Left, true));
    wait_until("the width to be saved", || saved(&test).is_some());
    test.window.reset_layout();
    wait_until("the reset to clear the width", || saved(&test).is_none());
    assert_eq!(pane.chosen_width(), None);
    wait_until("the pane to narrow", || drawn_width(pane) == PANE_WIDTH);
}

/// A width a narrower window cannot hold beside the files is shown as
/// wide as it allows, and comes back when the window grows; a saved width
/// reaches a window opened later.
///
/// parity: PROP-041
#[gtk::test]
fn a_narrower_window_shows_less_of_a_wide_pane() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    assert!(pane.press_on_width_edge(gdk::Key::End, false));
    let wide = pane.chosen_width().expect("a chosen width");
    wait_until("the pane to widen", || drawn_width(pane) == wide);

    test.window.set_default_size(1100, 900);
    wait_until("the pane to give way", || drawn_width(pane) < wide);
    wait_for_frames(&test.window, 3);
    assert!(test.window.imp().folder_pane.width() >= 300);
    assert_eq!(pane.chosen_width(), Some(wide), "the width wanted stays");

    test.window.set_default_size(1400, 900);
    wait_until("the pane to grow back", || drawn_width(pane) == wide);
    wait_until("the width to be saved", || {
        saved(&test) == u32::try_from(wide).ok()
    });

    let other = test.open_beside(&fixture.uri());
    other.window.set_default_size(1400, 900);
    other.window.present();
    wait_for_frames(&other.window, 3);
    assert_eq!(other.window.details_pane().chosen_width(), Some(wide));

    // The tests share their settings: the next one starts without it.
    clear_width(&test);
}

/// A wider pane shows a photo larger: its picture is decoded for the
/// pane's width and given more height.
///
/// parity: PROP-041
#[gtk::test]
fn a_wider_pane_shows_a_larger_picture() {
    let fixture = Fixture::standard();
    let photo = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 1600, 1200)
        .expect("a picture");
    photo.fill(0x3366_99ff);
    photo.savev(fixture.path("Photo.png"), "png", &[]).expect("png");
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Photo.png");
    wait_until("the photo's picture", || pane.shown_picture_size().is_some());
    let (narrow_width, narrow_height) = pane.shown_picture_size().expect("a picture");

    edge_to(&test, 600);
    wait_until("a larger picture", || {
        pane.shown_picture_size()
            .is_some_and(|(width, height)| width > narrow_width && height > narrow_height)
    });
    let (width, height) = pane.shown_picture_size().expect("a picture");
    assert!(width >= 500, "decoded for the wider pane: {width}");
    // Drawn across the pane, which it asks for no width of.
    wait_until("the picture drawn across the pane", || {
        pane.shown_picture_width().is_some_and(|drawn| drawn >= 590)
    });
    assert!(
        (width * 3 - height * 4).abs() <= 4,
        "its shape: {width} by {height}"
    );

    // The tests share their settings: the next one starts without it.
    clear_width(&test);
}

/// A long document selected again in the Details pane or the Preview
/// pane, from the pages kept of it, says its own count, every page laid
/// out (#76).
///
/// parity: PROP-012
#[gtk::test]
fn a_long_document_selected_again_says_its_own_count() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let fixture = Fixture::standard();
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &[(200, 300); 34]);
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let counted = || pane.document_page() == Some((1, 34)) && pane.preview_pages_laid_out() == 34;
    for preview_pane in [false, true] {
        if preview_pane {
            test.activate("preview-pane", None);
            assert!(pane.shows_preview() && !pane.shows_properties());
        }
        test.select_named("Long report.pdf");
        wait_until("34 pages", counted);
        test.select_named("Notes 2.txt");
        wait_until("the text", || pane.document_page().is_none());
        test.select_named("Long report.pdf");
        wait_until("34 pages again", counted);
        test.select_named("Notes 2.txt");
        wait_until("the text", || pane.document_page().is_none());
    }
}

/// A long document drawn again for a wider pane while `pdfinfo` has not
/// answered yet says its own count, every page laid out: the redraw
/// stops `pdfinfo`, and asks again (#76).
///
/// parity: PROP-012
#[gtk::test]
fn a_redraw_while_pdfinfo_counts_asks_again() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let fixture = Fixture::standard();
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &[(200, 300); 34]);
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let _held = HeldShapes;
    DetailsPane::hold_page_shapes(std::time::Duration::from_millis(1500), std::time::Duration::ZERO);
    test.select_named("Long report.pdf");
    wait_until("the first page", || pane.preview_page_drawn(0));
    let reads = pane.pages_reads();
    pane.drag_width_edge_to(drawn_width(pane) + 80);
    pane.let_go_of_width_edge();
    wait_until("drawn again", || pane.pages_reads() != reads);
    assert!(pane.preview_pages_laid_out() < 34, "not counted yet");
    wait_until("34 pages", || {
        pane.document_page() == Some((1, 34)) && pane.preview_pages_laid_out() == 34
    });
}

/// Drawn again for a wider pane far down a long document, the pages
/// around the view and those above that have a picture are looked at,
/// not every batch above it: the main loop stays free.
///
/// parity: PROP-041
#[gtk::test]
fn a_redraw_far_down_looks_only_at_pages_with_pictures() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let fixture = Fixture::standard();
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &[(200, 300); 5_000]);
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Long report.pdf");
    wait_until("5,000 pages", || {
        pane.document_page() == Some((1, 5_000)) && pane.reading_window_drawn()
    });
    pane.show_document_page(4_799);
    wait_until("page 4,800 drawn", || {
        pane.preview_page_drawn(4_799) && pane.reading_window_drawn()
    });
    wait_for(std::time::Duration::from_millis(300));
    DetailsPane::take_batches_visited();
    DetailsPane::take_redrawn_batches();
    pane.drag_width_edge_to(drawn_width(pane) + 80);
    pane.let_go_of_width_edge();
    wait_until("drawn again", || !DetailsPane::take_redrawn_batches().is_empty());
    wait_for(std::time::Duration::from_millis(800));
    let visited = DetailsPane::take_batches_visited();
    assert!(visited < 30, "{visited} batches looked at");
    clear_width(&test);
}

/// A page given up at one width is drawn once the pane narrows to a
/// width it can be drawn at (#76).
///
/// parity: PROP-041
#[gtk::test]
fn a_page_given_up_is_drawn_once_the_pane_narrows() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let fixture = Fixture::standard();
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &[(200, 300); 40]);
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    pane.drag_width_edge_to(600);
    pane.let_go_of_width_edge();
    test.select_named("Long report.pdf");
    wait_until("40 pages", || {
        pane.document_page() == Some((1, 40)) && pane.reading_window_drawn()
    });
    let _failing = FailingPages;
    let (_, (drawn, _)) = first_page(pane);
    DetailsPane::fail_pages_wider_than(Some(drawn - 100));
    pane.show_document_page(30);
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    // Tried on each rest on it until given up, the second time.
    for _ in 0..10 {
        wait_for(std::time::Duration::from_millis(400));
        if pane.reading_window_drawn() {
            break;
        }
        scrolling.set_value(scrolling.value() + 2.0);
    }
    wait_until("page 31 given up", || pane.reading_window_drawn());
    assert!(!pane.preview_page_drawn(30));
    // Drawn again at the same width, its batch is not asked again.
    DetailsPane::take_asked_batches();
    let reads = pane.pages_reads();
    pane.forget_page_read_size();
    pane.drag_width_edge_to(drawn_width(pane));
    pane.let_go_of_width_edge();
    wait_until("drawn again", || pane.pages_reads() > reads);
    wait_for(std::time::Duration::from_millis(500));
    let asked = DetailsPane::take_asked_batches();
    assert!(!asked.contains(&29), "page 31's batch asked again: {asked:?}");
    pane.drag_width_edge_to(drawn_width(pane) - 200);
    pane.let_go_of_width_edge();
    wait_until("page 31 drawn narrower", || pane.preview_page_drawn(30));
    clear_width(&test);
}

/// Has pages drawn again as wide as asked when dropped.
struct FailingPages;

impl Drop for FailingPages {
    fn drop(&mut self) {
        DetailsPane::fail_pages_wider_than(None);
    }
}

/// Lets `pdfinfo` answer at once again when dropped.
struct HeldShapes;

impl Drop for HeldShapes {
    fn drop(&mut self) {
        DetailsPane::hold_page_shapes(std::time::Duration::ZERO, std::time::Duration::ZERO);
    }
}

/// Scrolls `pane`'s document of `pages` pages to its end and back, so
/// every page has a picture: only those near the view are drawn (#76).
fn draw_every_page(pane: &DetailsPane, pages: usize) {
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    for step in 1..=4 {
        scrolling.set_value(scrolling.upper() * f64::from(step) / 4.0);
        wait_for(std::time::Duration::from_millis(150));
        wait_until("the pages there drawn", || pane.reading_window_drawn());
    }
    wait_until("every page drawn", || pane.preview_page_count() == pages);
    scrolling.set_value(0.0);
    wait_for(std::time::Duration::from_millis(300));
}

/// A document's pages follow the pane's edge as it is dragged, without
/// the document being selected again: each page is at once as tall as its
/// shape needs at the new width, drawn from the picture it has meanwhile,
/// and the pages keep their place as a share of their height. Once the
/// edge is let go they are drawn again for the wider pane, in place, from
/// the batch that holds the page in view, then the ones above it; a
/// narrower pane narrows them as well.
///
/// parity: PROP-041
#[gtk::test]
fn a_documents_pages_follow_the_panes_width() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    let colors: Vec<(u8, u8, u8)> = (0..10).map(|page| (0x33, 0x66, 0x10 * page)).collect();
    pdfs::write(&fixture.path("Lease agreement.pdf"), &colors);
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Lease agreement.pdf");
    wait_until("the PDF's pages", || {
        pane.document_page().is_some_and(|(_, count)| count == 10) && pane.reading_window_drawn()
    });
    draw_every_page(pane, 10);
    wait_for_frames(&test.window, 3);
    let ((width, _), drawn) = first_page(pane);
    assert_page_shape(first_page(pane));
    let scale = pane.scale_factor();
    assert!(
        drawn.0 >= width * scale,
        "drawn for the pane: {drawn:?} for {width}"
    );
    // Scrolled to the sixth page, in the second batch of four.
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    scrolling.set_value(scrolling.upper() * 0.55);
    let share = scrolling.value() / scrolling.upper();

    // Wider while the edge is held: the pages fit the new width at once,
    // from the pictures they have, where they were scrolled to.
    pane.drag_width_edge_to(700);
    wait_until("the pane to widen", || drawn_width(pane) == 700);
    wait_until("the pages as wide as the pane", || {
        first_page(pane).0 .0 > width + 300
    });
    wait_for_frames(&test.window, 2);
    let ((wide, _), shown) = first_page(pane);
    assert_page_shape(first_page(pane));
    assert_eq!(shown, drawn, "the picture it had, scaled, while the edge moves");
    assert!(
        (scrolling.value() / scrolling.upper() - share).abs() < 0.01,
        "where it was scrolled to: {} of {}, not {share}",
        scrolling.value(),
        scrolling.upper()
    );
    // Not drawn again while the edge is held, however long it rests.
    wait_for(std::time::Duration::from_millis(600));
    assert_eq!(first_page(pane).1, drawn, "not drawn while the edge is held");
    let scrolled = scrolling.value();

    // Let go: drawn again for the wider pane, in place, from the batch in
    // view on, then the batch above it.
    DetailsPane::take_redrawn_batches();
    pane.let_go_of_width_edge();
    let redrawn = |pane: &DetailsPane| {
        pane.preview_page_sizes()
            .iter()
            .map(|(_, drawn)| drawn.0 >= wide * scale)
            .collect::<Vec<_>>()
    };
    wait_for_ten_pages(|| redrawn(pane).iter().filter(|&&again| again).count());
    assert_eq!(pane.preview_page_sizes().len(), 10, "drawn again in place");
    assert_eq!(
        DetailsPane::take_redrawn_batches(),
        [5, 9, 1],
        "the batch in view, the rest after it, then the one above it"
    );
    wait_for_frames(&test.window, 2);
    assert_page_shape(first_page(pane));
    assert!(
        (scrolling.value() - scrolled).abs() < 1.0,
        "where it was scrolled to: {} for {scrolled}",
        scrolling.value()
    );
    let drawn = first_page(pane).1;

    // Narrower: the pages narrow with the pane, from the pictures they have.
    pane.drag_width_edge_to(300);
    wait_until("the pane to narrow", || drawn_width(pane) == 300);
    wait_until("the pages as narrow as the pane", || {
        first_page(pane).0 .0 < width + 50
    });
    wait_for_frames(&test.window, 2);
    assert_page_shape(first_page(pane));
    assert_eq!(first_page(pane).1, drawn);
    pane.let_go_of_width_edge();

    // The tests share their settings: the next one starts without it.
    clear_width(&test);
}

/// Once the edge is let go, a document's pages are drawn again for the
/// wider pane from the batch that holds the page in view, then the
/// batches above it, nearest first, so the pages scrolled back up to are
/// sharp as well; the pages stay where they were scrolled to. Pages drawn
/// at least as wide already, the last batch shown in part included, are
/// not drawn again.
///
/// parity: PROP-041
#[gtk::test]
fn the_pages_above_the_one_in_view_are_drawn_again() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    let colors: Vec<(u8, u8, u8)> = (0..10).map(|page| (0x66, 0x33, 0x10 * page)).collect();
    pdfs::write(&fixture.path("Lease agreement.pdf"), &colors);
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Lease agreement.pdf");
    wait_until("the PDF's pages", || {
        pane.document_page().is_some_and(|(_, count)| count == 10) && pane.reading_window_drawn()
    });
    draw_every_page(pane, 10);
    wait_for_frames(&test.window, 3);
    let ((width, _), _) = first_page(pane);
    // Scrolled to the ninth page, in the third batch of four, the last
    // and shown in part.
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    scrolling.set_value(scrolling.upper() * 0.85);

    pane.drag_width_edge_to(700);
    wait_until("the pane to widen", || drawn_width(pane) == 700);
    wait_until("the pages as wide as the pane", || {
        first_page(pane).0 .0 > width + 300
    });
    wait_for_frames(&test.window, 2);
    let ((wide, _), _) = first_page(pane);
    let scrolled = scrolling.value();
    DetailsPane::take_redrawn_batches();
    pane.let_go_of_width_edge();

    let scale = pane.scale_factor();
    wait_for_ten_pages(|| {
        let pages = pane.preview_page_sizes();
        pages.iter().filter(|(_, drawn)| drawn.0 >= wide * scale).count()
    });
    assert_eq!(
        DetailsPane::take_redrawn_batches(),
        [9, 5, 1],
        "the batch in view first, then the ones above it, nearest first"
    );
    wait_for_frames(&test.window, 2);
    assert_page_shape(first_page(pane));
    assert!(
        (scrolling.value() - scrolled).abs() < 1.0,
        "where it was scrolled to: {} for {scrolled}",
        scrolling.value()
    );

    // A pane let go of a little narrower, as the pages were read for no
    // width, draws none again: each is drawn at least as wide already.
    let pictures = || {
        pane.preview_page_sizes()
            .into_iter()
            .map(|(_, drawn)| drawn)
            .collect::<Vec<_>>()
    };
    let before = pictures();
    pane.forget_page_read_size();
    pane.drag_width_edge_to(650);
    wait_until("the pane to narrow", || drawn_width(pane) == 650);
    pane.let_go_of_width_edge();
    wait_for(std::time::Duration::from_millis(1200));
    assert_eq!(DetailsPane::take_redrawn_batches(), Vec::<u32>::new());
    assert_eq!(pictures(), before, "the pictures they had");

    // The tests share their settings: the next one starts without it.
    clear_width(&test);
}

/// A pane whose width rests wider, as after the window was resized, has
/// its document's pages drawn again 300 ms after, not before; a few
/// pixels more, as an arrow key gives, draw nothing again.
///
/// parity: PROP-041
#[gtk::test]
fn a_wider_pane_at_rest_draws_its_pages_again() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    pdfs::write(
        &fixture.path("Lease agreement.pdf"),
        &[(0x33, 0x66, 0xcc), (0xcc, 0x33, 0x33)],
    );
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Lease agreement.pdf");
    wait_until("the PDF's pages", || pane.preview_page_count() == 2);
    wait_for_frames(&test.window, 3);
    let (_, drawn) = first_page(pane);

    let widened = std::time::Instant::now();
    pane.give_width(700);
    wait_until("the pages drawn for the wider pane", || {
        first_page(pane).1 != drawn
    });
    assert!(
        widened.elapsed() >= std::time::Duration::from_millis(280),
        "once the width rested: {:?}",
        widened.elapsed()
    );
    let wider = first_page(pane).1;
    assert!(wider.0 > drawn.0 * 2, "{wider:?} after {drawn:?}");

    assert!(pane.press_on_width_edge(gdk::Key::Left, false));
    wait_for(std::time::Duration::from_millis(900));
    assert_eq!(first_page(pane).1, wider, "10 pixels more draw nothing again");

    // The tests share their settings: the next one starts without it.
    clear_width(&test);
}

/// A page that cannot be drawn again for a wider pane (over the drawing
/// limits, or out of time) keeps the picture it has, scaled to the pane,
/// rather than giving way to the item's art.
///
/// parity: PROP-041
#[gtk::test]
fn a_page_not_drawn_again_keeps_its_picture() {
    /// Lets wide pages be drawn again once the test ends.
    struct Failing;
    impl Drop for Failing {
        fn drop(&mut self) {
            DetailsPane::fail_pages_wider_than(None);
        }
    }

    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    pdfs::write(
        &fixture.path("Lease agreement.pdf"),
        &[(0x33, 0x66, 0xcc), (0xcc, 0x33, 0x33)],
    );
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Lease agreement.pdf");
    wait_until("the PDF's pages", || pane.preview_page_count() == 2);
    wait_for_frames(&test.window, 3);
    let (_, drawn) = first_page(pane);
    let _failing = Failing;
    DetailsPane::fail_pages_wider_than(Some(drawn.0));

    pane.drag_width_edge_to(700);
    wait_until("the pane to widen", || drawn_width(pane) == 700);
    pane.let_go_of_width_edge();
    wait_for(std::time::Duration::from_millis(1200));

    assert!(pane.shows_full_preview_in_details(), "not the item's art");
    assert_eq!(pane.preview_page_count(), 2);
    assert_eq!(first_page(pane).1, drawn, "the picture it had");
    assert_page_shape(first_page(pane));

    // The tests share their settings: the next one starts without it.
    clear_width(&test);
}

/// Waits until `drawn` counts all ten pages of a document, one batch
/// after the other: each is drawn by a sandboxed program of its own, so
/// together they may take a busy computer longer than one wait.
fn wait_for_ten_pages(drawn: impl Fn() -> usize) {
    let mut seen = 0;
    while seen < 10 {
        wait_until("the next batch of pages", || drawn() > seen);
        seen = drawn();
    }
}

/// The first page shown of a document: how large it is laid out, and how
/// many pixels its picture has.
fn first_page(pane: &DetailsPane) -> ((i32, i32), (i32, i32)) {
    pane.preview_page_sizes().first().copied().expect("a page shown")
}

/// Asserts that a page laid out as `page` (its size, and its picture's)
/// is as tall as its picture's shape needs at its width, with no band
/// beside the picture, and has the test PDF's shape, two wide by three
/// tall.
fn assert_page_shape(page: ((i32, i32), (i32, i32))) {
    let ((width, height), (across, down)) = page;
    let needed = f64::from(width) * f64::from(down) / f64::from(across);
    assert!(
        (f64::from(height) - needed).abs() <= 1.0,
        "a page {width} by {height}, drawn {across} by {down}, as tall as its shape needs"
    );
    assert!(
        (height * 2 - width * 3).abs() <= width / 50 + 3,
        "a page {width} by {height}, two wide by three tall"
    );
}

/// Returns the pane to the window's width and waits for that to be
/// saved.
fn clear_width(test: &TestWindow) {
    let pane = test.window.details_pane();
    assert!(pane.press_on_width_edge(gdk::Key::Home, false));
    wait_until("the width to be cleared", || saved(test).is_none());
}

/// Moves the pane's edge to make it `width` pixels wide, as a screen
/// reader does, and waits for the window to lay it out.
fn edge_to(test: &TestWindow, width: i32) {
    let pane = test.window.details_pane();
    assert!(pane.width_edge().request_value(f64::from(width)));
    wait_until("the pane to widen", || drawn_width(pane) == width);
}

/// How wide the pane is drawn, its border included, as its width is
/// asked for.
fn drawn_width(pane: &crate::window::details_pane::DetailsPane) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "pane widths are small")]
    pane.compute_bounds(pane)
        .map_or(0, |bounds| bounds.width().round() as i32)
}

/// Announces a new display scale as GTK does: the widget's whole scale
/// factor, and its surface's scale, which 125 % to 150 % changes alone.
fn announce_scale(pane: &DetailsPane) {
    pane.notify("scale-factor");
    let surface = pane.native().and_then(|native| native.surface());
    surface.expect("a window on the screen").notify("scale");
}

/// A display of another scale has a document's pages drawn again for its
/// pixels, in place; pages with enough of them are not drawn again.
///
/// parity: PROP-041
#[gtk::test]
fn a_new_display_scale_draws_the_pages_again() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    pdfs::write(
        &fixture.path("Lease agreement.pdf"),
        &[(0x33, 0x66, 0xcc), (0xcc, 0x33, 0x33)],
    );
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Lease agreement.pdf");
    wait_until("the PDF's pages", || pane.preview_page_count() == 2);
    wait_for_frames(&test.window, 3);
    let drawn = first_page(pane).1;
    DetailsPane::take_redrawn_batches();
    announce_scale(pane);
    wait_for(std::time::Duration::from_millis(600));
    assert_eq!(DetailsPane::take_redrawn_batches(), Vec::<u32>::new());

    // Pages of half the pixels stand for ones drawn at half the scale.
    for page in pane.shown_pages_of_test() {
        page.set_paintable(Some(&gtk::gdk::Texture::for_pixbuf(
            &gtk::gdk_pixbuf::Pixbuf::new(
                gtk::gdk_pixbuf::Colorspace::Rgb,
                false,
                8,
                drawn.0 / 2,
                drawn.1 / 2,
            )
            .expect("a page"),
        )));
    }
    announce_scale(pane);
    wait_until("the pages drawn again", || first_page(pane).1 == drawn);
    assert_eq!(DetailsPane::take_redrawn_batches(), [1]);
}
