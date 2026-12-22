// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview's page controls where a document has no other page to go
//! to (#69) and where it has just one (#70): what they say, what is
//! disabled and how it is drawn, and where the keyboard goes. Every
//! document is a fictional one the test writes.

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::{on_screen, press, press_with};
use super::icons::{
    assert_same_colour, css_colour, painted, pixel_rows, unpremultiplied_rgb, ContrastGuard, TRANSITION_TIME,
};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow, ThemeGuard};
use crate::test_support::office_documents::{self, Kind};
use crate::test_support::pdfs;
use crate::test_support::pointer::{Button, Pointer};
use crate::thumbnails::documents::{self, UsedConverter, UsedPdfSandbox};
use crate::window::details_pane::DetailsPane;
use crate::window::preview_controls::PreviewControls;
use crate::window::widget_tree::descendants;

/// The documents' pages, each its own colour.
const COLOURS: [(u8, u8, u8); 3] = [(200, 40, 40), (40, 200, 40), (40, 40, 200)];

/// A folder with documents of one, two and three pages, in that order.
fn documents() -> Fixture {
    let fixture = Fixture::empty();
    for (count, name) in [(1, "A Leaflet.pdf"), (2, "B Letter.pdf"), (3, "C Report.pdf")] {
        pdfs::write(&fixture.path(name), &COLOURS[..count]);
    }
    fixture
}

/// What the page controls say, "" while they show nothing.
fn says(test: &TestWindow) -> String {
    test.window
        .with_quick_preview_controls(PreviewControls::page_text)
        .expect("the controls")
}

/// Whether ˄, the field and ˅ show, which they do together.
fn field_shows(test: &TestWindow) -> bool {
    let (up, entry, down, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    let shown = [up.is_mapped(), entry.is_mapped(), down.is_mapped()];
    assert!(shown.iter().all(|one| *one == shown[0]), "together: {shown:?}");
    shown[0]
}

/// The buttons ← and → go through in the bar, by their tooltips.
fn stops(test: &TestWindow) -> Vec<String> {
    test.window
        .with_quick_preview_controls(PreviewControls::tool_stops)
        .expect("the controls")
        .0
        .iter()
        .map(|button| button.tooltip_text().unwrap_or_default().to_string())
        .collect()
}

/// Opens the document at `position` and waits for its `pages`.
fn open(test: &TestWindow, position: u32, pages: usize) {
    assert!(test.window.open_quick_preview(position));
    wait_for_pages(test, pages);
}

/// Waits until the document shown is one of `pages` pages.
fn wait_for_pages(test: &TestWindow, pages: usize) {
    super::document_text::wait_for_pages(&test.window.quick_preview_pane().expect("the pages"), pages);
}

/// A document says how many pages it has from its first page on, as
/// `pdfinfo` counts them, not how many are drawn: "of 40" for one of 40
/// pages, every one laid out. Each page not drawn yet is laid out empty
/// in its own shape, so the view has its length at once.
///
/// parity: PROP-012
#[gtk::test]
fn a_documents_count_is_its_own_from_its_first_page() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let fixture = Fixture::empty();
    let mut sizes = vec![(200, 300); 40];
    sizes[1] = (400, 200);
    sizes[37] = (400, 200);
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &sizes);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_until("the count", || pane.document_page() == Some((1, 40)));
    assert_eq!(pane.preview_pages_laid_out(), 40, "every page laid out");
    let shape = |index: usize| pane.preview_page_aspect(index).expect("a page");
    assert!(
        (shape(1) - 2.0).abs() < 0.05,
        "the second page is wide: {}",
        shape(1)
    );
    assert!(
        (shape(39) - 2.0 / 3.0).abs() < 0.05,
        "the last is tall: {}",
        shape(39)
    );
    assert!(!pane.preview_page_drawn(37), "far below, not drawn");
    assert!(
        (shape(37) - 2.0).abs() < 0.05,
        "laid out as pdfinfo measures it: {}",
        shape(37)
    );
    // Those around the view.
    wait_until("the pages after it drawn", || {
        pane.preview_page_drawn(1) && pane.reading_window_drawn()
    });
    assert_eq!(pane.document_page(), Some((1, 40)));
    assert!((shape(1) - 2.0).abs() < 0.05, "drawn as laid out");
}

/// A long document shown again, from the pages kept of it, after the
/// file next to it says its own count, every page laid out, however
/// often it is stepped away from and back to (#76).
///
/// parity: PROP-012
#[gtk::test]
fn a_long_document_shown_again_says_its_own_count() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let fixture = Fixture::empty();
    pdfs::write_pages_of(&fixture.path("A Long report.pdf"), &[(200, 300); 34]);
    pdfs::write(&fixture.path("B Letter.pdf"), &COLOURS[..2]);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the pages");
    let counted =
        |count: usize| pane.document_page() == Some((1, count)) && pane.preview_pages_laid_out() == count;
    wait_until("34 pages", || counted(34));
    for _ in 0..2 {
        assert!(press(&test, gdk::Key::Right));
        wait_until("2 pages", || counted(2));
        assert!(press(&test, gdk::Key::Left));
        wait_until("34 pages again", || counted(34));
    }
}

/// A selection that changes while `pdfinfo` answers for the file before
/// keeps its own count: the answer comes too late to be shown (#76).
///
/// parity: PROP-012
#[gtk::test]
fn a_count_for_the_file_before_is_not_shown() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let _limits = PageLimits;
    let fixture = Fixture::empty();
    pdfs::write_pages_of(&fixture.path("A Long report.pdf"), &[(200, 300); 34]);
    pdfs::write(&fixture.path("B Letter.pdf"), &COLOURS[..2]);
    let test = TestWindow::open(&fixture.uri());
    DetailsPane::hold_page_shapes(std::time::Duration::ZERO, std::time::Duration::from_millis(1500));
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_until("the first page", || pane.preview_page_drawn(0));
    assert!(press(&test, gdk::Key::Right));
    // Past the answer for the first file, and with the second's.
    wait_for(std::time::Duration::from_millis(2000));
    wait_until("its own count", || {
        pane.document_page() == Some((1, 2)) && pane.preview_pages_laid_out() == 2
    });
}

/// A document whose count `pdfinfo` could not give does not keep the
/// next one from being counted (#76).
///
/// parity: PROP-012
#[gtk::test]
fn a_count_that_failed_does_not_stay_with_the_next_file() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return;
    }
    let _answers = ShapeAnswers;
    let fixture = Fixture::empty();
    pdfs::write_pages_of(&fixture.path("A Long report.pdf"), &[(200, 300); 34]);
    pdfs::write_pages_of(&fixture.path("B Long report.pdf"), &[(200, 300); 36]);
    let test = TestWindow::open(&fixture.uri());
    DetailsPane::fail_page_shapes(true);
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_until("the first pages", || pane.preview_page_count() > 1);
    wait_for(std::time::Duration::from_millis(500));
    assert_ne!(pane.preview_pages_laid_out(), 34, "not counted");
    DetailsPane::fail_page_shapes(false);
    assert!(press(&test, gdk::Key::Right));
    wait_until("36 pages", || {
        pane.document_page() == Some((1, 36)) && pane.preview_pages_laid_out() == 36
    });
}

/// Has `pdfinfo` answer again when dropped.
struct ShapeAnswers;

impl Drop for ShapeAnswers {
    fn drop(&mut self) {
        DetailsPane::fail_page_shapes(false);
    }
}

/// Opens `pages` pages of one shape in Quick preview, once `pdfinfo` is
/// here to count them; the window and its pages.
fn open_long(pages: usize) -> Option<(UsedPdfSandbox, Fixture, TestWindow, DetailsPane)> {
    open_long_of(pages, (200, 300))
}

/// [`open_long`], with pages of `size` points.
fn open_long_of(
    pages: usize,
    size: (u32, u32),
) -> Option<(UsedPdfSandbox, Fixture, TestWindow, DetailsPane)> {
    let sandbox = UsedPdfSandbox::new()?;
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        eprintln!("skipped: no pdfinfo here");
        return None;
    }
    let fixture = Fixture::empty();
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &vec![size; pages]);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_until("the count", || {
        pane.document_page().is_some_and(|(_, count)| count == pages)
    });
    Some((sandbox, fixture, test, pane))
}

/// Has a test keep fewer pixels of pages, or fail pages, until dropped.
struct PageLimits;

impl Drop for PageLimits {
    fn drop(&mut self) {
        DetailsPane::keep_page_pixels(None);
        DetailsPane::fail_pages_wider_than(None);
        DetailsPane::draw_pages_later(std::time::Duration::ZERO);
        DetailsPane::hold_page_shapes(std::time::Duration::ZERO, std::time::Duration::ZERO);
    }
}

/// A long document is read around the view, not from its start: all its
/// pages are laid out at once; a jump to page 100 of 120 draws it and the
/// screen around it once the scroll rests, and pages far from the view
/// give their pictures back once those drawn take more than the budget.
/// In Two pages the pair in view is drawn.
///
/// parity: PROP-012
#[gtk::test]
fn a_long_document_is_read_around_the_view() {
    let Some((_pdfs, _fixture, test, pane)) = open_long(120) else {
        return;
    };
    let _limits = PageLimits;
    assert_eq!(pane.preview_pages_laid_out(), 120, "every page laid out");
    wait_until("the first pages", || {
        pane.preview_page_drawn(0) && pane.reading_window_drawn()
    });
    wait_for(std::time::Duration::from_millis(500));
    assert!(!pane.preview_page_drawn(60), "nothing far below drawn");
    let ((width, height), _) = pane.preview_page_sizes()[0];
    let pixels = u64::try_from(width * height).expect("a size");
    DetailsPane::keep_page_pixels(Some(3 * pixels));
    pane.show_document_page(99);
    wait_until("page 100 drawn", || pane.preview_page_drawn(99));
    wait_until("page 1 given back", || !pane.preview_page_drawn(0));
    assert_eq!(pane.document_page(), Some((100, 120)));
    assert_eq!(pane.preview_pages_laid_out(), 120);

    let (.., two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    two_pages.set_active(true);
    wait_for_frames(&test.window, 3);
    pane.show_document_page(40);
    wait_until("the pair 41+42 drawn", || {
        pane.preview_page_drawn(40) && pane.preview_page_drawn(41)
    });
}

/// The size of an A4 page, in points.
const A4: (u32, u32) = (595, 842);

/// Whether the pages in view are painted, each beside the middle of its part in
/// view, where the ring may be: gray as they are drawn, or with `empty` white too; the pages' own
/// painting ([`crate::window::details_pane`]'s `DocumentPages`) must follow
/// the scrolling.
fn assert_painted(pane: &DetailsPane, empty: bool, what: &str) {
    wait_for_frames(pane, 2);
    let (scroller, pages) = pane.pages_widgets();
    // As the stack draws it in place, one pixel for each of the window's.
    let stack = scroller.parent().expect("the contents' stack");
    let place = scroller.compute_bounds(&stack).expect("laid out");
    let snapshot = gtk::Snapshot::new();
    stack.snapshot_child(&scroller, &snapshot);
    let renderer = stack
        .native()
        .and_then(|native| native.renderer())
        .expect("a drawn window");
    let node = snapshot.to_node().expect("the pages' room paints");
    let rows = pixel_rows(&renderer.render_texture(&node, Some(&place)));
    let pages: Vec<gtk::Picture> = descendants(&pages);
    let in_view = pane.preview_pages_in_view();
    assert!(!in_view.is_empty(), "{what}: a page in view");
    for index in in_view {
        let bounds = pages[index].compute_bounds(&scroller).expect("laid out");
        let (top, bottom) = (
            bounds.y().max(0.0),
            (bounds.y() + bounds.height()).min(place.height()),
        );
        // A sliver may be its border alone.
        if bottom - top < 8.0 {
            continue;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a place in view"
        )]
        let (row, column) = (
            f32::midpoint(top, bottom) as usize,
            (bounds.x() + bounds.width() / 8.0) as usize,
        );
        let [red, ..] = unpremultiplied_rgb(rows[row][column]);
        let gray = (red - 0.5).abs() < 0.05;
        assert!(
            gray || (empty && red > 0.95),
            "{what}: page {} painted {red}",
            index + 1
        );
    }
}

/// Whether the page at `index` is still where it was, at `top`: within the
/// pixel by which each page above it is rounded to whole pixels as it is
/// drawn.
fn assert_kept_place(pane: &DetailsPane, index: usize, top: Option<f64>) {
    let (top, now) = (
        top.expect("a page"),
        pane.preview_page_top(index).expect("a page"),
    );
    #[expect(clippy::cast_precision_loss, reason = "a few hundred pages")]
    let rounding = index as f64;
    assert!(
        (now - top).abs() <= rounding,
        "page {}: {top}, now {now}",
        index + 1
    );
}

/// Every page of a document has its place from the moment they are counted,
/// is painted as it comes into view, and once drawn stays drawn: with Two
/// pages and Fit page, scrolled down and up twice, no page is missing, none
/// drawn before is white with the ring, and none is asked for again. Before,
/// pages scrolled to were not painted until something else had them drawn,
/// and ten pages took more than the pixels kept, as each was drawn as wide
/// as the view (owner, 2026-12-22).
///
/// parity: PROP-012
#[gtk::test]
fn scrolling_shows_every_page_and_keeps_those_drawn() {
    let _theme = ThemeGuard::keep();
    crate::test_support::harness::skin().set_theme(ox_core::settings::Theme::Dark);
    let Some((_pdfs, _fixture, test, pane)) = open_long_of(12, A4) else {
        return;
    };
    test.window.set_default_size(1400, 960);
    pane.set_page_layout(true, true);
    wait_for_frames(&test.window, 4);
    wait_until("the first pages", || pane.reading_window_drawn());
    wait_for(std::time::Duration::from_millis(500));
    let tops: Vec<_> = (0..12).map(|index| pane.preview_page_top(index)).collect();
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    let end = scrolling.upper() - scrolling.page_size();
    // Down without a rest: white at worst, never missing.
    for step in 1..=12 {
        scrolling.set_value(end * f64::from(step) / 12.0);
        assert_painted(&pane, true, &format!("fast, step {step}"));
    }
    let steps = (1..=12).rev().chain(0..=12).chain((0..12).rev());
    for (nth, step) in steps.enumerate() {
        scrolling.set_value(end * f64::from(step) / 12.0);
        // Up once, each page drawn as the scroll rests on it.
        if nth < 13 {
            wait_until("the pages around the view", || pane.reading_window_drawn());
            wait_for(std::time::Duration::from_millis(100));
        }
        if nth == 13 {
            DetailsPane::take_asked_batches();
        }
        assert_painted(&pane, false, &format!("step {step}, {nth}"));
        assert_eq!(pane.ring_tile_page(), None, "no ring at step {step}");
    }
    wait_for(std::time::Duration::from_millis(400));
    assert_eq!(DetailsPane::take_asked_batches(), Vec::<u32>::new(), "none again");
    // The first may have been drawn before Two pages was on.
    let (laid_out, (drawn, _)) = pane.preview_page_sizes()[11];
    let widest = (laid_out.0 + 2) * test.window.scale_factor() * 6 / 5;
    assert!(drawn <= widest, "drawn {drawn} px wide for {laid_out:?}");
    for (index, top) in tops.into_iter().enumerate() {
        assert_kept_place(&pane, index, top);
    }
}

/// The same in the Details pane and the Preview pane: every page is painted
/// as it scrolls into view, and stays drawn.
///
/// parity: PROP-012
#[gtk::test]
fn the_panes_show_every_page_scrolled_to_and_keep_those_drawn() {
    let _theme = ThemeGuard::keep();
    crate::test_support::harness::skin().set_theme(ox_core::settings::Theme::Dark);
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_pages_of(&fixture.path("Long report.pdf"), &[A4; 12]);
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1400, 900);
    test.open_details_pane();
    let pane = test.window.details_pane();
    for preview_pane in [false, true] {
        if preview_pane {
            test.activate("preview-pane", None);
            assert!(pane.shows_preview() && !pane.shows_properties());
        }
        test.select_named("Long report.pdf");
        wait_until("the pages", || {
            pane.document_page().is_some_and(|(_, count)| count == 12) && pane.reading_window_drawn()
        });
        let scrolling = pane.preview_scrolling().expect("the pages scroll");
        let end = scrolling.upper() - scrolling.page_size();
        for step in 1..=12 {
            scrolling.set_value(end * f64::from(step) / 12.0);
            assert_painted(
                pane,
                true,
                &format!("preview pane {preview_pane}, fast, step {step}"),
            );
        }
        for step in (0..=12).rev() {
            scrolling.set_value(end * f64::from(step) / 12.0);
            wait_until("the pages around the view", || pane.reading_window_drawn());
        }
        for step in 0..=12 {
            scrolling.set_value(end * f64::from(step) / 12.0);
            assert_painted(pane, false, &format!("preview pane {preview_pane}, step {step}"));
        }
    }
}

/// Pages so large that one run of `pdftoppm` gives back fewer than the four
/// asked for are asked for again from the first missing: before, the
/// document was taken to end there, and they stayed white.
///
/// parity: PROP-012
#[gtk::test]
fn very_large_pages_are_all_drawn() {
    // 2,560 pixels wide zoomed, 77 MB each: two to a run.
    let Some((_pdfs, _fixture, _test, pane)) = open_long_of(8, (200, 780)) else {
        return;
    };
    wait_until("the first pages", || pane.reading_window_drawn());
    pane.zoom().set_level(4.0);
    wait_for(TRANSITION_TIME);
    for index in [0, 2, 3, 7] {
        pane.show_document_page(index);
        wait_until("the page drawn for the zoom", || {
            pane.preview_page_sizes()[index].1 .0 >= 2560
        });
    }
}

/// Fit width after Fit page has the pages laid out wider than they were
/// drawn: they are drawn again as wide, keeping their pictures meanwhile.
///
/// parity: PROP-012
#[gtk::test]
fn pages_laid_out_wider_are_drawn_again() {
    let Some((_pdfs, _fixture, test, pane)) = open_long_of(3, A4) else {
        return;
    };
    pane.set_page_layout(false, true);
    wait_for_frames(&test.window, 4);
    let width = |pane: &DetailsPane| pane.preview_page_sizes()[0];
    wait_until("fitted", || pane.reading_window_drawn());
    pane.set_page_layout(false, false);
    wait_for_frames(&test.window, 4);
    assert!(pane.preview_page_drawn(0), "its picture stays");
    wait_until("drawn as wide as laid out", || {
        let ((laid_out, _), (drawn, _)) = width(&pane);
        drawn + 4 >= laid_out * test.window.scale_factor()
    });
}

/// A document of 300 pages keeps only so many pages sharp, those nearest
/// the view, and a small picture of every other page drawn: scrolled back
/// to, a page shows at once, with no ring, and is drawn sharp again.
///
/// parity: PROP-012
#[gtk::test]
fn a_long_document_keeps_a_small_picture_of_the_pages_far_away() {
    let _theme = ThemeGuard::keep();
    crate::test_support::harness::skin().set_theme(ox_core::settings::Theme::Dark);
    let Some((_pdfs, _fixture, _test, pane)) = open_long_of(300, A4) else {
        return;
    };
    wait_until("the first pages", || pane.reading_window_drawn());
    let last = pane.preview_page_top(299);
    let visited = [0_usize, 40, 80, 120, 160, 200, 240, 299];
    for index in visited {
        pane.show_document_page(index);
        wait_until("the pages around the view", || {
            pane.preview_page_drawn(index) && pane.reading_window_drawn()
        });
    }
    wait_until("few enough sharp", || {
        let sharp: i64 = pane
            .preview_page_sizes()
            .iter()
            .map(|(_, (width, height))| i64::from(*width) * i64::from(*height))
            .sum();
        u64::try_from(sharp).expect("pixels") <= pane.page_pixels_kept()
    });
    assert!(!pane.preview_page_drawn(0), "far away, not sharp");
    for index in visited {
        assert!(pane.preview_page_shows(index), "page {} still shows", index + 1);
    }
    assert_kept_place(&pane, 299, last);
    pane.show_document_page(0);
    assert_painted(&pane, false, "back on page 1");
    assert_eq!(pane.ring_tile_page(), None);
    wait_until("page 1 sharp again", || pane.preview_page_drawn(0));
}

/// Stepped to the next file and back, a document in Two pages shows its
/// first two pages at once, as it kept them, and the next one those read
/// ahead: with Fit width and with Fit page, where the width a page is drawn
/// at follows its shape.
///
/// parity: PROP-012
#[gtk::test]
fn a_document_stepped_back_to_shows_its_first_two_pages_at_once() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    for name in ["A Report.pdf", "B Report.pdf"] {
        pdfs::write_pages_of(&fixture.path(name), &[A4; 6]);
    }
    let test = TestWindow::open(&fixture.uri());
    let mut pointer = Pointer::connect();
    for fit_page in [false, true] {
        open(&test, 0, 6);
        let (.., two_pages) = test
            .window
            .with_quick_preview_controls(PreviewControls::page_controls)
            .expect("the controls");
        two_pages.set_active(true);
        if fit_page {
            assert!(press_with(&test, gdk::Key::_0, gdk::ModifierType::CONTROL_MASK));
        }
        // Opened again laid out so, with nothing kept from before.
        test.window.close_quick_preview();
        crate::window::details_pane::forget_kept_pages();
        open(&test, 0, 6);
        let pane = test.window.quick_preview_pane().expect("the pages");
        // Drawn small before the card has its size, then as laid out.
        wait_until("the first two drawn as laid out", || {
            pane.preview_page_sizes()[..2]
                .iter()
                .all(|((laid_out, _), (drawn, _))| drawn + 4 >= laid_out * test.window.scale_factor())
        });
        // The next file's first pages are read ahead meanwhile; from then on
        // nothing is drawn, so what shows was kept.
        wait_until("the next document read ahead", || {
            pane.reading_window_drawn() && crate::window::details_pane::kept_page_count() == 2
        });
        DetailsPane::draw_pages_later(std::time::Duration::from_secs(8));
        let _limits = PageLimits;
        let first_two = || {
            pane.document_page().is_some()
                && pane.preview_page_drawn(0)
                && pane.preview_page_drawn(1)
                && !pane.preview_page_drawn(2)
        };
        for (key, name) in [
            (gdk::Key::Right, "B Report.pdf"),
            (gdk::Key::Left, "A Report.pdf"),
        ] {
            pointer.tap_key(key);
            wait_until(&format!("{name}, Fit page {fit_page}"), || {
                test.window.quick_preview_name().as_deref() == Some(name) && first_two()
            });
        }
        test.window.close_quick_preview();
    }
}

/// The pages a screen below the view are drawn with it, so scrolling on
/// shows them drawn.
///
/// parity: PROP-012
#[gtk::test]
fn the_screen_below_the_view_is_drawn_with_it() {
    // Wide pages, several to a screen.
    let Some((_pdfs, _fixture, _test, pane)) = open_long_of(120, (400, 100)) else {
        return;
    };
    wait_until("the first pages", || {
        pane.preview_page_drawn(0) && pane.reading_window_drawn()
    });
    // A view whose last page ends a batch of four: the page after it is
    // in the next batch, read only for the screen below.
    let shown = pane.preview_pages_in_view().len();
    assert!(shown > 1, "{shown} pages in view");
    let first = (80..84)
        .find(|first| (first + shown) % 4 == 0)
        .expect("a first page");
    pane.show_document_page(first);
    wait_until("the view drawn", || {
        pane.preview_pages_in_view() == (first..first + shown) && pane.reading_window_drawn()
    });
    wait_for(std::time::Duration::from_millis(300));
    assert!(pane.preview_page_drawn(first + shown), "the page below the view");
}

/// A jump far down a long document reads the batches around the view,
/// not every batch above it: the main loop stays free.
///
/// parity: PROP-012
#[gtk::test]
fn a_jump_far_down_reads_only_around_the_view() {
    let Some((_pdfs, _fixture, _test, pane)) = open_long(5_000) else {
        return;
    };
    wait_until("the first pages", || {
        pane.preview_page_drawn(0) && pane.reading_window_drawn()
    });
    wait_for(std::time::Duration::from_millis(300));
    DetailsPane::take_batches_visited();
    pane.show_document_page(4_799);
    wait_until("page 4,800 drawn", || {
        pane.preview_page_drawn(4_799) && pane.reading_window_drawn()
    });
    wait_for(std::time::Duration::from_millis(300));
    let visited = DetailsPane::take_batches_visited();
    assert!(visited < 30, "{visited} batches looked at");
}

/// Scrolling on and on, the pages passed are not read: the pages are
/// read once the scroll rests.
///
/// parity: PROP-012
#[gtk::test]
fn the_pages_scrolled_past_are_not_read() {
    let Some((_pdfs, _fixture, _test, pane)) = open_long(120) else {
        return;
    };
    wait_until("the first pages", || {
        pane.preview_page_drawn(0) && pane.reading_window_drawn()
    });
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    let reads = pane.pages_reads();
    for step in 1..=20 {
        scrolling.set_value(scrolling.upper() * f64::from(step) / 25.0);
        wait_for(std::time::Duration::from_millis(20));
    }
    wait_until("drawn where it rests", || pane.reading_window_drawn());
    let read = pane.pages_reads() - reads;
    assert!(read < 5, "read {read} times");
}

/// Of a document longer than 5,000 pages the first 5,000 are laid out;
/// it says its own count, and the field and ˅ go no further than its
/// 5,000th.
///
/// parity: PROP-012
#[gtk::test]
fn the_pages_past_5000_are_not_laid_out() {
    let Some((_pdfs, _fixture, test, pane)) = open_long(5_010) else {
        return;
    };
    assert_eq!(pane.preview_pages_laid_out(), 5_000);
    assert_eq!(pane.document_page(), Some((1, 5_010)));
    let (_, entry, down, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    entry.set_text("5010");
    entry.emit_activate();
    wait_until("page 5,000", || pane.document_page() == Some((5_000, 5_010)));
    wait_until("no page after it", || !down.is_sensitive());
}

/// The topmost page in view still to be drawn has the ring on its tile
/// over it after half a second; drawn, the ring goes. A page that cannot
/// be drawn is tried again once on the next rest on it, then not waited
/// for: no ring stays on it, and resting on it does not ask for it again.
///
/// parity: PROP-012
#[gtk::test]
fn a_page_still_to_be_drawn_shows_the_ring() {
    // Held from the start: the pages read on around the first one would
    // otherwise be drawn, page 50 too, while a busy test waits for it.
    let _limits = PageLimits;
    DetailsPane::draw_pages_later(std::time::Duration::from_millis(2500));
    let Some((_pdfs, _fixture, _test, pane)) = open_long(60) else {
        return;
    };
    wait_until("the first page", || pane.preview_page_drawn(0));
    assert!(!pane.preview_page_drawn(49), "page 50 still to be drawn");
    pane.show_document_page(49);
    wait_until("the ring over page 50", || pane.ring_tile_page() == Some(49));
    assert!(!pane.preview_page_drawn(49));
    // Another page missing at the top takes the same tile, not one that
    // fades in again.
    let tile = pane.ring_tile_widget().expect("the tile");
    pane.show_document_page(52);
    wait_until("the ring over page 53", || pane.ring_tile_page() == Some(52));
    assert_eq!(pane.ring_tile_widget(), Some(tile), "the same tile");
    pane.show_document_page(49);
    wait_until("the ring over page 50 again", || {
        pane.ring_tile_page() == Some(49)
    });
    DetailsPane::draw_pages_later(std::time::Duration::ZERO);
    wait_until("drawn, and no ring", || {
        pane.preview_page_drawn(49) && pane.ring_tile_page().is_none()
    });

    // Tried again once on the next rest on it, then given up.
    DetailsPane::fail_pages_wider_than(Some(1));
    let reads = pane.pages_reads();
    pane.show_document_page(29);
    wait_until("page 30 read", || pane.pages_reads() > reads);
    wait_for(std::time::Duration::from_millis(300));
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    scrolling.set_value(scrolling.value() + 2.0);
    wait_until("page 30 not drawn, and no ring", || {
        !pane.preview_page_drawn(29) && pane.reading_window_drawn() && pane.ring_tile_page().is_none()
    });
    let reads = pane.pages_reads();
    scrolling.set_value(scrolling.value() + 2.0);
    wait_for(std::time::Duration::from_millis(800));
    assert_eq!(pane.pages_reads(), reads, "not asked for again");
    assert_eq!(pane.ring_tile_page(), None);
}

/// With every page in view, one page or two side by side, plain text says
/// them, "1 of 1" or "1+2 of 2", in place of ˄ [n] of m ˅, which are no
/// keyboard stops then; Two pages turned off brings them back. While the
/// document loads the field says 1, off, with room for the count (#77),
/// and nothing of the document before.
///
/// parity: PROP-012
#[gtk::test]
fn plain_text_counts_the_pages_when_all_are_in_view() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = documents();
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    assert_eq!(
        (says(&test).as_str(), field_shows(&test)),
        ("1 ", true),
        "while it loads, page 1, with room for the count (#77)"
    );
    wait_for_pages(&test, 1);
    assert_eq!((says(&test).as_str(), field_shows(&test)), ("1 of 1", false));
    assert!(
        !stops(&test).iter().any(|tip| tip.contains("Page")),
        "{:?}",
        stops(&test)
    );

    assert!(press(&test, gdk::Key::Right));
    assert_eq!(
        (says(&test).as_str(), field_shows(&test)),
        ("", false),
        "unknown yet"
    );
    wait_for_pages(&test, 2);
    assert_eq!((says(&test).as_str(), field_shows(&test)), ("1 of 2", true));
    assert!(stops(&test).contains(&"Next page (Page Down)".to_owned()));

    let (_, entry, down, two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    let (_, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    let at = |widget: &gtk::Button| {
        widget
            .compute_bounds(&test.window)
            .map(|bounds| bounds.x())
            .expect("laid out")
    };
    let before = at(&next);
    two_pages.set_active(true);
    wait_for_frames(&test.window, 3);
    assert_eq!((says(&test).as_str(), field_shows(&test)), ("1+2 of 2", false));
    assert!(
        !stops(&test).iter().any(|tip| tip.contains("Page")),
        "{:?}",
        stops(&test)
    );
    assert!((at(&next) - before).abs() < 0.5, "‹ n of m › stays");
    two_pages.set_active(false);
    wait_for_frames(&test.window, 3);
    assert_eq!((says(&test).as_str(), field_shows(&test)), ("1 of 2", true));
    assert_eq!(entry.text(), "1");
    assert!(down.is_sensitive());

    // Three pages always have another to go to.
    two_pages.set_active(true);
    assert!(press(&test, gdk::Key::Right));
    wait_for_pages(&test, 3);
    assert_eq!((says(&test).as_str(), field_shows(&test)), ("1+2 of 3", true));
    assert!(press(&test, gdk::Key::Left));
    assert_eq!(
        (says(&test).as_str(), field_shows(&test)),
        ("", false),
        "unknown yet"
    );
    wait_for_pages(&test, 2);
    assert_eq!((says(&test).as_str(), field_shows(&test)), ("1+2 of 2", false));
}

/// The keyboard in the page field, or on ˅, goes to the preview when they
/// hide, so Space closes and ← and → step from there: as Two pages puts
/// every page in view, and as another file is stepped to.
///
/// parity: PROP-012
#[gtk::test]
fn the_keyboard_goes_to_the_preview_when_the_page_field_hides() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = documents();
    fixture.write("D Notes.txt");
    let test = TestWindow::open(&fixture.uri());
    let on_preview = |context: &str| {
        wait_for_frames(&test.window, 3);
        let focus = GtkWindowExt::focus(&test.window).expect("the keyboard is somewhere");
        let bar = test
            .window
            .with_quick_preview_controls(|controls| controls.widget().clone())
            .expect("the bar");
        let layer = test.window.quick_preview_layer().expect("the layer");
        assert!(focus.is_ancestor(&layer), "{context}: on {focus:?}");
        assert!(!focus.is_ancestor(&bar), "{context}: on {focus:?}");
    };
    open(&test, 1, 2);
    let (_, entry, down, two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    for on_field in [true, false] {
        let focus = || {
            if on_field {
                assert!(entry.grab_focus());
            } else {
                test.window
                    .with_quick_preview_controls(|controls| controls.focus_tool(&down));
            }
        };
        focus();
        two_pages.set_active(true);
        on_preview("Two pages");
        two_pages.set_active(false);
        wait_for_frames(&test.window, 3);
        focus();
        previous.emit_clicked();
        wait_for_pages(&test, 1);
        on_preview("a document of one page");
        next.emit_clicked();
        wait_for_pages(&test, 2);
    }
    next.emit_clicked();
    wait_for_pages(&test, 3);
    assert!(entry.grab_focus());
    next.emit_clicked();
    on_preview("a text");
    assert!(press(&test, gdk::Key::space));
    assert!(!test.window.shows_quick_preview(), "Space closes");
}

/// With Two pages the field says the pair in view, "3+4" of 5, and an odd
/// last page alone; a page typed goes to its pair, as does a pair typed;
/// the keyboard selects what the field says, and Esc or leaving it says
/// the pair again. The field is wide enough for the document's widest pair
/// and keeps its width (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn the_page_field_says_and_takes_pairs() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write(&fixture.path("Report.pdf"), &[COLOURS[0]; 5]);
    let test = TestWindow::open(&fixture.uri());
    open(&test, 0, 5);
    let (up, entry, down, two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    two_pages.set_active(true);
    wait_for_frames(&test.window, 3);
    assert_eq!(says(&test), "1+2 of 5");
    let width = entry.width();
    down.emit_clicked();
    assert_eq!(says(&test), "3+4 of 5");
    down.emit_clicked();
    wait_for_frames(&test.window, 3);
    assert_eq!(says(&test), "5 of 5", "alone");
    assert!(!down.is_sensitive() && up.is_sensitive());
    assert_eq!(entry.width(), width, "nothing moves");

    // With real keys, from a click on the field.
    let mut pointer = Pointer::connect();
    let at = on_screen(&mut pointer, &entry, (0.5, 0.5));
    let selected = || {
        let length = i32::from(entry.text_length());
        length > 0 && entry.selection_bounds() == Some((0, length))
    };
    let in_field = || GtkWindowExt::focus(&test.window).is_some_and(|focus| focus.is_ancestor(&entry));
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Primary);
    wait_until("the click selects it all", || in_field() && selected());
    pointer.tap_key(gdk::Key::_4);
    wait_until("4 typed in its place", || entry.text() == "4");
    pointer.tap_key(gdk::Key::Return);
    wait_until("4 is on 3+4", || says(&test) == "3+4 of 5");
    assert!(in_field() && selected(), "ready for another");
    // Dropped by the display server before it is taken again, the primary
    // selection keeps the words selected after Enter.
    let write = |words: &str| {
        entry.set_text(words);
        wait_for(TRANSITION_TIME);
    };
    write("1+2");
    pointer.tap_key(gdk::Key::Return);
    wait_until("1+2", || says(&test) == "1+2 of 5" && !up.is_sensitive());
    write("no page");
    pointer.tap_key(gdk::Key::Return);
    wait_until("the pair in view again", || says(&test) == "1+2 of 5");
    wait_for(TRANSITION_TIME);
    pointer.tap_key(gdk::Key::_9);
    wait_until("9 typed", || entry.text() == "9");
    pointer.tap_key(gdk::Key::Escape);
    wait_until("Esc leaves the field", || !in_field());
    assert_eq!(says(&test), "1+2 of 5");
    assert!(test.window.shows_quick_preview(), "and the preview stays");
    assert!(entry.grab_focus());
    entry.set_text("3");
    test.window
        .with_quick_preview_controls(|controls| controls.focus_tool(two_pages.upcast_ref()));
    wait_until("leaving it", || says(&test) == "1+2 of 5");
    two_pages.set_active(false);
    assert_eq!(says(&test), "1 of 5");

    // Long documents' pairs are not cut.
    test.window.with_quick_preview_controls(|controls| {
        for pages in [(9, 10), (99, 101), (119, 120), (1, 121)] {
            controls.set_page(None);
            for two in [true, false] {
                two_pages.set_active(two);
                controls.set_page(Some(pages));
                for page in [pages.0, pages.1 - pages.1 % 2] {
                    controls.set_page(Some((page, pages.1)));
                    let text = entry.delegate().and_downcast::<gtk::Text>().expect("its text");
                    let (words, _) = text.create_pango_layout(Some(&entry.text())).pixel_size();
                    let (_, room, _, _) = text.measure(gtk::Orientation::Horizontal, -1);
                    assert!(words <= room, "{:?} needs {words}, has {room}", entry.text());
                }
            }
        }
    });
}

/// Two pages, turned on and off, and Fit page and Fit width keep the page
/// being read in view, as the first or only one, in a document of twelve
/// pages.
///
/// parity: PROP-012
#[gtk::test]
fn two_pages_and_fit_keep_the_page_being_read() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write(&fixture.path("Report.pdf"), &[COLOURS[0]; 12]);
    let test = TestWindow::open(&fixture.uri());
    open(&test, 0, 12);
    let (_, _, down, two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    let (_, fit) = test
        .window
        .with_quick_preview_controls(PreviewControls::level_and_fit)
        .expect("the controls");
    let laid_out = || {
        wait_for_frames(&test.window, 4);
        wait_for(TRANSITION_TIME);
        says(&test)
    };
    for (page, two, fit_page) in [(3, true, false), (7, false, true), (11, true, true)] {
        while laid_out() != format!("{page} of 12") {
            down.emit_clicked();
        }
        let pair = format!("{page}+{} of 12", page + 1);
        let alone = format!("{page} of 12");
        for on in [true, false] {
            two_pages.set_active(on);
            assert_eq!(&laid_out(), if on { &pair } else { &alone }, "Two pages {on}");
        }
        two_pages.set_active(two);
        let shown = if two { &pair } else { &alone };
        for _ in 0..2 {
            fit.emit_clicked();
            assert_eq!(laid_out(), *shown, "Fit, Two pages {two}");
        }
        if fit_page {
            fit.emit_clicked();
            assert_eq!(laid_out(), *shown, "Fit page, Two pages {two}");
        }
        two_pages.set_active(false);
        assert_eq!(laid_out(), alone, "back to one page");
        if fit_page {
            fit.emit_clicked();
            assert_eq!(laid_out(), alone, "Fit width again");
        }
    }
}

/// ˅ and Page Down pressed as the document opens, its pages read but not
/// yet placed, go to the next page once GTK places them: before, ˅ found
/// no place for page 2 and stayed on page 1 (the flaky "˅ to page 2").
///
/// parity: PROP-012
#[gtk::test]
fn the_next_page_is_shown_when_asked_for_before_the_pages_are_placed() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write(&fixture.path("Report.pdf"), &[COLOURS[0]; 4]);
    let test = TestWindow::open(&fixture.uri());
    for with_key in [false, true] {
        assert!(test.window.open_quick_preview(0));
        let pane = test.window.quick_preview_pane().expect("the pages");
        // One turn of the main loop at a time, so as to ask before the
        // frame that places the pages.
        let context = gtk::glib::MainContext::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !(pane.preview_page_count() == 4 && says(&test) == "1 of 4") {
            context.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(1));
            assert!(std::time::Instant::now() < deadline, "the pages");
        }
        if with_key {
            assert!(press(&test, gdk::Key::Page_Down));
        } else {
            let (_, _, down, _) = test
                .window
                .with_quick_preview_controls(PreviewControls::page_controls)
                .expect("the controls");
            down.emit_clicked();
        }
        wait_until("page 2", || says(&test) == "2 of 4");
        test.window.close_quick_preview();
    }
}

/// Two pages changes nothing of a document of one page: it keeps its size
/// at Fit width, at Fit page and zoomed in from there, and the button is
/// disabled, not pressed. The choice holds for the documents before and
/// after with more pages, and the keyboard on the button stays in the bar
/// (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn two_pages_leaves_a_document_of_one_page_as_it_is() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let fixture = documents();
    let test = TestWindow::open(&fixture.uri());
    open(&test, 0, 1);
    let pane = test.window.quick_preview_pane().expect("the pages");
    let (_, _, down, two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    let width = || {
        wait_for(TRANSITION_TIME);
        wait_for_frames(&test.window, 3);
        pane.preview_page_sizes()[0].0 .0
    };
    let control = |key| assert!(press_with(&test, key, gdk::ModifierType::CONTROL_MASK));
    // Alt with the arrows steps also from the bar.
    let step = |key, pages| {
        assert!(press_with(&test, key, gdk::ModifierType::ALT_MASK));
        wait_for_pages(&test, pages);
    };
    for fit_page in [false, true] {
        assert!(!two_pages.is_sensitive(), "nothing to lay side by side");
        let mut widths = Vec::new();
        for two in [false, true, false] {
            two_pages.set_active(two);
            let fitted = width();
            control(gdk::Key::plus);
            let zoomed = width();
            assert!(zoomed > fitted, "{zoomed} from {fitted}");
            control(gdk::Key::minus);
            widths.push((fitted, zoomed));
        }
        assert!(
            widths.iter().all(|one| *one == widths[0]),
            "Fit page {fit_page}: {widths:?}"
        );

        // Turned on, it holds for the next ones and is kept here.
        step(gdk::Key::Right, 2);
        assert!(two_pages.is_sensitive());
        two_pages.set_active(true);
        let pair = width();
        if fit_page {
            assert!((pair - widths[0].0).abs() <= 1, "as tall: {pair}, {widths:?}");
        } else {
            assert!(pair < widths[0].0, "side by side: {pair}, {widths:?}");
        }
        step(gdk::Key::Right, 3);
        assert_eq!(says(&test), "1+2 of 3");
        assert_eq!(width(), pair);
        step(gdk::Key::Left, 2);
        step(gdk::Key::Left, 1);
        assert_eq!(width(), widths[0].0, "Fit page {fit_page}, stepped back to");
        assert!(!two_pages.is_sensitive());
        assert!(two_pages.is_active(), "the choice is kept");
        step(gdk::Key::Right, 2);
        assert!(two_pages.is_sensitive() && two_pages.is_active());
        assert_eq!(width(), pair);

        // The keyboard on it goes to a control that can be used.
        test.window
            .with_quick_preview_controls(|controls| controls.focus_tool(two_pages.upcast_ref()));
        step(gdk::Key::Left, 1);
        let on_bar = |context: &str| {
            let focus = GtkWindowExt::focus(&test.window).expect("the keyboard is somewhere");
            let stops = test
                .window
                .with_quick_preview_controls(PreviewControls::tool_stops)
                .expect("the controls")
                .0;
            assert!(
                stops
                    .iter()
                    .any(|stop| stop.upcast_ref::<gtk::Widget>() == &focus),
                "{context}: on {focus:?}"
            );
        };
        on_bar("Two pages");
        two_pages.set_active(false);
        step(gdk::Key::Right, 2);
        test.window
            .with_quick_preview_controls(|controls| controls.focus_tool(&down));
        down.emit_clicked();
        wait_for_frames(&test.window, 3);
        assert!(!down.is_sensitive());
        on_bar("˅ on the last page");
        test.window.close_quick_preview();
        open(&test, 0, 1);
        if !fit_page {
            control(gdk::Key::_0);
        }
    }
}

/// Every kind of document shown as pages has the same page controls as a
/// PDF: a text, a spreadsheet and a presentation, with one page and with
/// several (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn office_documents_have_the_same_page_controls() {
    let cache = tempfile::tempdir().expect("a cache");
    let Some(converter) = documents::test_office(cache.path()) else {
        return;
    };
    let _converter = UsedConverter::new(Some(converter));
    let fixture = Fixture::empty();
    let long = [
        (Kind::Docx, 600),
        (Kind::Ods, 0),
        (Kind::Pptx, 5),
        (Kind::Xlsx, 3000),
    ];
    for (kind, lines) in long {
        let name = |stem: &str| format!("{stem} {0}.{0}", kind.extension());
        office_documents::write(&fixture.path(&name("Short")), kind, "Quarterly plan");
        if lines > 0 {
            office_documents::write_long(&fixture.path(&name("Long")), kind, lines);
        }
    }
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    for (kind, lines) in long {
        let extension = kind.extension();
        let shown = |stem: &str| {
            let name = format!("{stem} {extension}.{extension}");
            assert!(test.window.open_quick_preview(test.position_of(&name)));
            let pane = test.window.quick_preview_pane().expect("the pages");
            wait_until(&name, || pane.document_page().is_some());
            wait_for_frames(&test.window, 3);
        };
        shown("Short");
        let (.., two_pages) = test
            .window
            .with_quick_preview_controls(PreviewControls::page_controls)
            .expect("the controls");
        assert_eq!(
            (says(&test).as_str(), field_shows(&test)),
            ("1 of 1", false),
            "{extension}"
        );
        assert!(!two_pages.is_sensitive(), "{extension}");
        if lines > 0 {
            shown("Long");
            let pane = test.window.quick_preview_pane().expect("the pages");
            wait_until("every page", || {
                pane.preview_page_top(1).is_some_and(|top| top > 0.0)
            });
            let from_top = pane.preview_scrolling().expect("the pages").value();
            assert!(from_top < 0.5, "{extension}: {from_top} px down as it opens");
            assert!(field_shows(&test), "{extension}");
            assert!(says(&test).starts_with("1 of "), "{extension}: {}", says(&test));
            two_pages.set_active(true);
            assert!(says(&test).starts_with("1+2 of "), "{extension}: {}", says(&test));
            assert!(two_pages.is_sensitive(), "{extension}");
            two_pages.set_active(false);
        }
        test.window.close_quick_preview();
    }
}

/// Asserts that the disabled `button` is drawn in `disabled`, the theme's
/// disabled colour, as strong as what it holds, and does not look pressed.
pub(super) fn assert_dimmed_once(button: &gtk::Button, disabled: gdk::RGBA, context: &str) {
    let what = format!("{context}: {:?}", button.tooltip_text().unwrap_or_default());
    assert!(!button.is_sensitive(), "{what} is disabled");
    let strongest = |widget: &gtk::Widget| {
        let pixels = pixel_rows(&painted(widget)).concat();
        pixels.iter().map(|pixel| pixel[3]).max()
    };
    let child = button.child().expect("a glyph or words");
    assert_eq!(
        strongest(button.upcast_ref()),
        strongest(&child),
        "{what} is dimmed again"
    );
    assert_same_colour(child.color(), disabled, &what);
    // A pressed one is filled all over behind its glyph.
    let pixels = pixel_rows(&painted(button)).concat();
    let empty = pixels.iter().filter(|pixel| pixel[3] == 0).count();
    assert!(empty * 4 > pixels.len(), "{what} looks pressed");
}

/// The page field has the board's ground and its stronger bottom line, and
/// "of m" the board's grey, lighter than the app's muted text in dark.
///
/// parity: PROP-012
#[gtk::test]
fn the_page_field_and_its_count_have_the_boards_colours() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let _theme = ThemeGuard::keep();
    let fixture = documents();
    let test = TestWindow::open(&fixture.uri());
    for (theme, grey, line, ground) in [
        ("light", "#5d5d5d", "#8d8d8d", 0.35),
        ("dark", "#c5c5c5", "#9a9a9a", 0.06),
    ] {
        test.activate("theme", Some(theme));
        open(&test, 1, 2);
        wait_for(TRANSITION_TIME);
        let (bar, (_, entry, ..)) = test
            .window
            .with_quick_preview_controls(|controls| (controls.widget().clone(), controls.page_controls()))
            .expect("the bar");
        let count = descendants::<gtk::Label>(&bar)
            .into_iter()
            .find(|label| label.is_mapped() && label.has_css_class("preview-page-count"))
            .expect("of 2");
        assert_same_colour(count.color(), css_colour(grey), &format!("{theme}: of 2"));
        let rows = pixel_rows(&painted(&entry));
        let middle = rows[0].len() / 2;
        let bottom = unpremultiplied_rgb(rows[rows.len() - 1][middle]);
        let bottom = gdk::RGBA::new(bottom[0], bottom[1], bottom[2], 1.0);
        assert_same_colour(bottom, css_colour(line), &format!("{theme}: the line"));
        let strength = f32::from(rows[rows.len() / 2][4][3]) / 255.0;
        assert!((strength - ground).abs() < 0.02, "{theme}: the ground {strength}");
        test.window.close_quick_preview();
    }
}

/// The disabled colour in light and in dark.
pub(super) const DISABLED: [(&str, &str); 2] = [("light", "#a3a3a3"), ("dark", "#717171")];

/// A disabled button of the bar is drawn in the theme's disabled colour
/// and not dimmed again, in light, dark and high contrast; a toggle that
/// is on but disabled does not look pressed (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn the_bars_disabled_buttons_are_dimmed_once() {
    let Some(_pdfs) = UsedPdfSandbox::new() else {
        return;
    };
    let _theme = ThemeGuard::keep();
    let fixture = documents();
    let test = TestWindow::open(&fixture.uri());
    for (theme, colour) in DISABLED {
        test.activate("theme", Some(theme));
        for high in [false, true] {
            let _contrast = high.then(ContrastGuard::raise);
            open(&test, 2, 3);
            let bar = test
                .window
                .with_quick_preview_controls(|controls| controls.widget().clone())
                .expect("the bar");
            // Not the level menu's own button inside.
            let toggles: Vec<gtk::ToggleButton> = descendants::<gtk::ToggleButton>(&bar)
                .into_iter()
                .filter(|toggle| toggle.has_css_class("preview-tool"))
                .collect();
            for toggle in &toggles {
                toggle.set_active(true);
            }
            wait_for_frames(&test.window, 3);
            for toggle in &toggles {
                toggle.set_sensitive(false);
            }
            wait_for(TRANSITION_TIME);
            let disabled: Vec<gtk::Button> = descendants::<gtk::Button>(&bar)
                .into_iter()
                .filter(|button| button.is_mapped() && !button.is_sensitive())
                .collect();
            assert_eq!(disabled.len(), 3, "˄, › and Two pages");
            for button in disabled {
                let context = format!("{theme}, high contrast {high}");
                assert_dimmed_once(&button, css_colour(colour), &context);
            }
            for toggle in &toggles {
                toggle.set_sensitive(true);
            }
            test.window.close_quick_preview();
        }
    }
}
