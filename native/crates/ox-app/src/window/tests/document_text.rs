// SPDX-License-Identifier: AGPL-3.0-only
//! Selecting and copying the text of a PDF's and an office document's
//! pages (VIEW-079), in the Preview pane and Quick preview, with the
//! private display's real pointer and keyboard. Every document is written
//! by the test itself; the tests run where poppler's `pdftotext` and a
//! working bubblewrap are installed.

use std::time::{Duration, Instant};

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::{copied_text, press};
use super::icons::painted_colour;
use super::preview_zoom::preview_window;
use crate::test_support::harness::{
    capture, capture_dialog, capture_in_both_themes, capture_with_menus, descendants, wait_for,
    wait_for_frames, wait_until, Fixture, TestWindow,
};
use crate::test_support::office_documents::{self, Kind};
use crate::test_support::pdfs;
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::thumbnails::{documents, page_text};
use crate::window::details_pane::DetailsPane;
use crate::window::menu_popover::MenuPopover;

/// Puts a mark on the clipboard, which a copy replaces.
fn mark_clipboard(test: &TestWindow) {
    test.window.clipboard().set_text("before");
}

/// Presses Ctrl with `key`.
fn ctrl(pointer: &mut Pointer, key: gdk::Key) {
    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap_key(key);
    pointer.let_go_key(gdk::Key::Control_L);
}

/// Ctrl+C, and the text copied.
fn copied(test: &TestWindow, pointer: &mut Pointer) -> String {
    mark_clipboard(test);
    ctrl(pointer, gdk::Key::c);
    wait_for(Duration::from_millis(100));
    copied_text(test)
}

/// Where the word `word` of the page `index` is on the screen.
fn word_on_screen(pointer: &mut Pointer, pane: &DetailsPane, index: usize, word: &str) -> (i32, i32) {
    let (pages, at) = pane.document_word(index, word);
    screen_point(pointer, &pages, at, (700, 500))
}

/// Moves the pointer over the page `index` and waits for its text.
fn read_page(pointer: &mut Pointer, pane: &DetailsPane, index: usize) {
    let (_, pages) = pane.pages_widgets();
    let top = pane.preview_page_top(index).expect("the page");
    let at = screen_point(
        pointer,
        &pages,
        (f64::from(pages.width()) / 2.0, top + 40.0),
        (700, 500),
    );
    pointer.move_to(at.0, at.1);
    pointer.move_to(at.0 + 1, at.1);
    wait_until("the page's text", || pane.document_text(index).is_some());
    wait_for(Duration::from_millis(30));
}

/// Drags with the primary button from `from` to `to`.
fn drag(pointer: &mut Pointer, from: (i32, i32), to: (i32, i32)) {
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, to, 6);
    pointer.release(Button::Primary);
}

/// The colour painted `down` pixels from the top of `area` of the pages,
/// left of its letters.
#[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
fn edge_colour(pane: &DetailsPane, area: &gtk::graphene::Rect, down: f32) -> gdk::RGBA {
    painted_colour(
        &pane.pages_widgets().1,
        area.x() as i32 + 1,
        (area.y() + down) as i32,
    )
}

/// The menu named `name` open over the pane.
fn open_menu(pane: &DetailsPane, name: &str) -> Option<MenuPopover> {
    crate::window::widget_tree::children(pane)
        .filter_map(|child| child.downcast::<MenuPopover>().ok())
        .find(|menu| menu.widget_name() == name && menu.is_visible())
}

/// The cursor over the pages.
fn cursor(pane: &DetailsPane) -> Option<String> {
    let (_, pages) = pane.pages_widgets();
    pages
        .cursor()
        .and_then(|cursor| cursor.name())
        .map(|name| name.to_string())
}

/// The two pages the tests select on.
fn harbour() -> Vec<Vec<pdfs::TextLine>> {
    vec![
        vec![
            (20, 250, "Harbour of Lindenfeld"),
            (20, 230, "Boats and ropes"),
            (20, 40, "Page one ends"),
        ],
        vec![(20, 250, "Lamps on page two"), (20, 230, "The quiet pier")],
    ]
}

/// A window with Quick preview open on `name`, its pages shown.
fn open_quick(fixture: &Fixture, name: &str, pages: usize) -> (TestWindow, DetailsPane) {
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1100, 800);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of(name)));
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_for_pages(&pane, pages);
    (test, pane)
}

/// Waits until `pane` shows the document's `pages` pages, as long as
/// `LibreOffice` may take to make them, and they are laid out.
pub(super) fn wait_for_pages(pane: &DetailsPane, pages: usize) {
    let deadline = Instant::now() + Duration::from_secs(40);
    // The count is known before the pages are drawn: those around the
    // view are waited for.
    while pane.document_page().is_none_or(|(_, count)| count != pages) || !pane.reading_window_drawn() {
        assert!(Instant::now() < deadline, "the pages were not shown");
        wait_for(Duration::from_millis(50));
    }
    wait_for(Duration::from_millis(500));
}

/// A click on a page's word in Quick preview leaves the keyboard with the
/// content, which draws its border only once Tab reaches it (owner,
/// 2026-12-21): ↓ after the click scrolls the pages and draws none, in
/// the card and in Fill window, and Ctrl+C still copies the word.
///
/// parity: VIEW-079, PROP-012
#[gtk::test]
fn a_click_on_a_word_draws_no_border_round_the_pages() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_text(&fixture.path("Harbour.pdf"), 0, &harbour());
    let mut pointer = Pointer::connect();
    let (test, pane) = open_quick(&fixture, "Harbour.pdf", 2);
    let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
    let layer = test.window.quick_preview_layer().expect("the layer");
    for fills in [false, true] {
        fill.set_active(fills);
        wait_for(Duration::from_millis(600));
        read_page(&mut pointer, &pane, 0);
        let word = word_on_screen(&mut pointer, &pane, 0, "Harbour");
        pointer.move_to(word.0, word.1);
        // A double-click selects the word.
        pointer.double_tap(Button::Primary);
        wait_for(Duration::from_millis(150));
        let scrolling = pane
            .pages_widgets()
            .0
            .downcast::<gtk::ScrolledWindow>()
            .expect("the pages' scroller")
            .vadjustment();
        let before = scrolling.value();
        pointer.tap_key(gdk::Key::Down);
        wait_until("↓ scrolls the pages", || scrolling.value() > before);
        wait_for_frames(&test.window, 3);
        let ringed: Vec<gtk::Widget> = descendants::<gtk::Widget>(&layer)
            .into_iter()
            .filter(|widget| widget.has_css_class("keyboard-on-itself"))
            .collect();
        assert!(ringed.is_empty(), "a border round {ringed:?}: {fills}");
        assert!(!test.window.quick_preview_ring(), "{fills}");
        assert_eq!(copied(&test, &mut pointer), "Harbour", "{fills}");
    }
}

/// In Quick preview a drag selects words in reading order, also across
/// two pages; Ctrl+C copies them; a double-click selects a word, a
/// triple-click its line, Shift+click extends; a click beside the text
/// clears it; Ctrl+A selects every page. The pointer is a text cursor over
/// words alone, and no page's text is read until the pointer is over the
/// pages. Space still closes.
///
/// parity: VIEW-079
#[gtk::test]
fn a_drag_selects_a_pdfs_words_and_ctrl_c_copies_them() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_text(&fixture.path("Harbour.pdf"), 0, &harbour());
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "Harbour.pdf", 2);
    assert_eq!(pane.document_pages_read(), 0, "showing the pages reads no text");
    read_page(&mut pointer, &pane, 0);
    assert_eq!(
        pane.document_text(0).as_deref(),
        Some("Harbour of Lindenfeld\nBoats and ropes\nPage one ends")
    );
    assert_eq!(cursor(&pane), None, "no text there");

    let of = word_on_screen(&mut pointer, &pane, 0, "of");
    let and = word_on_screen(&mut pointer, &pane, 0, "and");
    pointer.move_to(of.0, of.1);
    assert_eq!(cursor(&pane).as_deref(), Some("text"));
    drag(&mut pointer, of, and);
    let marked = pane.document_selection();
    assert_eq!(marked.len(), 2, "two lines are marked");
    let paper = edge_colour(&pane, &marked[1], -3.0);
    assert!(
        edge_colour(&pane, &marked[1], 3.0).red() < paper.red() - 0.2,
        "in colour"
    );
    assert_eq!(copied(&test, &mut pointer), "of Lindenfeld\nBoats and");
    // Dragged up, the same words.
    drag(&mut pointer, and, of);
    assert_eq!(copied(&test, &mut pointer), "of Lindenfeld\nBoats and");
    capture_in_both_themes(&test.window, "text-pdf");

    pointer.move_to(of.0, of.1);
    wait_for(Duration::from_millis(500));
    pointer.double_tap(Button::Primary);
    assert_eq!(copied(&test, &mut pointer), "of");
    wait_for(Duration::from_millis(500));
    pointer.double_tap(Button::Primary);
    pointer.tap(Button::Primary);
    assert_eq!(copied(&test, &mut pointer), "Harbour of Lindenfeld");

    wait_for(Duration::from_millis(500));
    pointer.tap(Button::Primary);
    assert!(pane.document_selection().is_empty(), "a click selects nothing");
    assert_eq!(copied(&test, &mut pointer), "before", "nothing to copy");
    pointer.move_to(and.0, and.1);
    wait_for(Duration::from_millis(500));
    pointer.hold_key(gdk::Key::Shift_L);
    pointer.tap(Button::Primary);
    pointer.let_go_key(gdk::Key::Shift_L);
    assert_eq!(copied(&test, &mut pointer), "of Lindenfeld\nBoats and");

    wait_for(Duration::from_millis(500));
    pointer.move_to(and.0, and.1 + 60);
    pointer.tap(Button::Primary);
    assert!(
        pane.document_selection().is_empty(),
        "a click beside the text clears"
    );

    ctrl(&mut pointer, gdk::Key::a);
    mark_clipboard(&test);
    ctrl(&mut pointer, gdk::Key::c);
    let all = "Harbour of Lindenfeld\nBoats and ropes\nPage one ends\nLamps on page two\nThe quiet pier";
    wait_until("both pages copied", || copied_text(&test) == all);
    assert!(press(&test, gdk::Key::space));
    assert!(!test.window.shows_quick_preview(), "Space closes it");
}

/// A selection goes across two pages: side by side, zoomed, and by a drag
/// held at the edge, which scrolls. It stays on its words as the zoom
/// changes. A drag beside the text pans the zoomed pages.
///
/// parity: VIEW-079
#[gtk::test]
fn a_selection_crosses_pages_and_holds_at_any_zoom() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_text(&fixture.path("Harbour.pdf"), 0, &harbour());
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "Harbour.pdf", 2);
    pane.set_page_layout(true, true);
    wait_for_frames(&test.window, 5);
    read_page(&mut pointer, &pane, 0);
    wait_until("the page beside it", || pane.document_text(1).is_some());
    let one = word_on_screen(&mut pointer, &pane, 0, "one");
    let on = word_on_screen(&mut pointer, &pane, 1, "on");
    assert!(on.0 > one.0 && on.1 < one.1, "side by side");
    drag(&mut pointer, one, on);
    assert_eq!(copied(&test, &mut pointer), "one ends\nLamps on");
    capture_in_both_themes(&test.window, "text-two-pages");

    pane.set_page_layout(false, false);
    let zoom = pane.zoom().clone();
    assert!(zoom.set_level(1.5));
    wait_for(Duration::from_millis(600));
    wait_for_frames(&test.window, 3);
    let marked = pane.document_selection();
    assert_eq!(marked.len(), 2);
    let (_, (x, y)) = pane.document_word(0, "one");
    #[expect(clippy::cast_possible_truncation, reason = "a place on the screen")]
    let inside = marked[0].contains_point(&gtk::graphene::Point::new(x as f32, y as f32));
    assert!(inside, "the mark is on its words: {marked:?} ({x}, {y})");

    // From the first line, held at the bottom edge until page two comes.
    pane.show_document_page(0);
    wait_for_frames(&test.window, 3);
    let (scroller, _) = pane.pages_widgets();
    let bottom = screen_point(
        &mut pointer,
        &scroller,
        (
            f64::from(scroller.width()) / 2.0,
            f64::from(scroller.height()) - 2.0,
        ),
        (700, 500),
    );
    let harbour = word_on_screen(&mut pointer, &pane, 0, "Harbour");
    pointer.move_to(harbour.0, harbour.1);
    pointer.press(Button::Primary);
    pointer.glide(harbour, bottom, 6);
    let scrolling = pane.preview_scrolling().expect("the pages scroll");
    wait_until("the pages scrolled to their end", || {
        scrolling.value() >= scrolling.upper() - scrolling.page_size() - 1.0
    });
    pointer.release(Button::Primary);
    let text = copied(&test, &mut pointer);
    assert!(
        text.starts_with("Harbour of Lindenfeld\nBoats and ropes\nPage one ends\nLamps on"),
        "{text}"
    );

    // Beside the text, a drag pans.
    pane.show_document_page(0);
    wait_for_frames(&test.window, 3);
    capture_in_both_themes(&test.window, "text-pdf-zoomed");
    let harbour = word_on_screen(&mut pointer, &pane, 0, "Harbour");
    let blank = (harbour.0 + 60, harbour.1 - 60);
    pointer.move_to(blank.0, blank.1);
    pointer.tap(Button::Primary);
    assert!(
        pane.document_selection().is_empty(),
        "a click beside the text clears"
    );
    let before = scrolling.value();
    drag(&mut pointer, blank, (blank.0 - 60, blank.1 - 80));
    assert_eq!(pane.document_selection(), []);
    assert!(
        (scrolling.value() - before - 80.0).abs() < 12.0,
        "{} from {before}",
        scrolling.value()
    );

    // In Fit page too, where a zoomed page is taller than the room but no
    // wider.
    assert!(zoom.fit());
    pane.set_page_layout(false, true);
    assert!(zoom.set_level(1.5));
    wait_for(Duration::from_millis(600));
    pane.show_document_page(0);
    wait_for_frames(&test.window, 3);
    let harbour = word_on_screen(&mut pointer, &pane, 0, "Harbour");
    let blank = (harbour.0 + 60, harbour.1 + 100);
    let before = scrolling.value();
    drag(&mut pointer, blank, (blank.0, blank.1 - 80));
    assert!(
        (scrolling.value() - before - 80.0).abs() < 12.0,
        "{} from {before}",
        scrolling.value()
    );
    capture_in_both_themes(&test.window, "text-fit-page-dragged");
}

/// Zoomed out below Fit (#79, owner 2026-12-22) by Ctrl+minus, a PDF's
/// pages are narrower than Quick preview's room and centred, more of them
/// under each other, from the pictures drawn for Fit; the page being read
/// stays the first in view through −, Ctrl+minus and Fit, "n of m" saying
/// it, and the badge says the bar's level; a drag still selects their
/// words, one page and Two pages. Pictures at 50 % of a portrait PDF, Two pages and a
/// landscape document, in the card and Fill window, for review.
///
/// parity: VIEW-078, VIEW-079
#[gtk::test]
fn pages_zoomed_out_below_fit_are_centred_and_their_words_selected() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    let mut pages = harbour();
    pages.extend((0..10).map(|_| vec![(20, 250, "More of the harbour")]));
    pdfs::write_text(&fixture.path("Harbour.pdf"), 0, &pages);
    pdfs::write_pages_of(&fixture.path("Wide plan.pdf"), &[(842, 595); 3]);
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "Harbour.pdf", 12);
    wait_for_frames(&test.window, 3);
    let zoom = pane.zoom().clone();
    let fitted = pane.pages_width();
    let drawn = pane.preview_page_sizes()[0].1;
    let says = || {
        test.window
            .with_quick_preview_controls(crate::window::preview_controls::PreviewControls::page_text)
            .expect("the controls")
    };
    let centred = |context: &str| {
        let (scroller, pages) = pane.pages_widgets();
        let bounds = pages.compute_bounds(&scroller).expect("placed");
        let left = f64::from(bounds.x());
        let right = f64::from(scroller.width()) - left - f64::from(bounds.width());
        assert!(
            (left - right).abs() <= 2.0,
            "{context}: centred, {left} and {right}"
        );
    };
    let zoom_out = |pointer: &mut Pointer, steps: usize| {
        for _ in 0..steps {
            ctrl(pointer, gdk::Key::minus);
        }
        wait_for(Duration::from_millis(600));
        wait_for_frames(&test.window, 3);
    };

    pane.show_document_page(4);
    wait_for_frames(&test.window, 3);
    assert_eq!(says(), "5 of 12");
    zoom_out(&mut pointer, 3);
    assert!((zoom.level() - 0.5).abs() < 0.001, "{}", zoom.level());
    assert!(
        (pane.pages_width() - fitted / 2).abs() <= 2,
        "{} of {fitted}",
        pane.pages_width()
    );
    centred("one page");
    assert_eq!(pane.preview_page_sizes()[0].1, drawn, "not drawn again smaller");
    // The keys zoom around the view's top, so the page read stays the
    // first in view; Fit, and − three times, keep it too.
    assert_eq!(pane.document_page(), Some((5, 12)), "Ctrl+minus keeps the page");
    assert_eq!(says(), "5 of 12");
    let (_, fit) = test
        .window
        .with_quick_preview_controls(crate::window::preview_controls::PreviewControls::level_and_fit)
        .expect("the controls");
    fit.emit_clicked();
    wait_for(Duration::from_millis(600));
    wait_for_frames(&test.window, 3);
    assert!((zoom.level() - 1.0).abs() < 0.001, "Fit: {}", zoom.level());
    assert_eq!(says(), "5 of 12", "Fit keeps the page");
    let minus = test
        .window
        .with_quick_preview_controls(|controls| controls.zoom_buttons().0)
        .expect("the controls");
    for _ in 0..3 {
        minus.emit_clicked();
        wait_for_frames(&test.window, 2);
    }
    assert_eq!(
        zoom.badge_text().as_deref(),
        Some("50\u{a0}%"),
        "the badge says as the bar"
    );
    wait_for(Duration::from_millis(600));
    wait_for_frames(&test.window, 3);
    assert!((zoom.level() - 0.5).abs() < 0.001, "−: {}", zoom.level());
    assert_eq!(says(), "5 of 12", "− keeps the page");
    capture(&test.window, "zoom-out-pdf-card.png");

    // At a quarter, the first two pages show under each other.
    zoom_out(&mut pointer, 2);
    assert!((zoom.level() - 0.25).abs() < 0.001, "{}", zoom.level());
    assert!(
        (pane.pages_width() - fitted / 4).abs() <= 2,
        "{} of {fitted}",
        pane.pages_width()
    );
    centred("a quarter");
    pane.show_document_page(0);
    wait_for_frames(&test.window, 3);
    read_page(&mut pointer, &pane, 1);
    read_page(&mut pointer, &pane, 0);
    let one = word_on_screen(&mut pointer, &pane, 0, "one");
    let on = word_on_screen(&mut pointer, &pane, 1, "on");
    assert!(on.1 > one.1, "under each other");
    drag(&mut pointer, one, on);
    assert_eq!(copied(&test, &mut pointer), "one ends\nLamps on");
    for _ in 0..2 {
        ctrl(&mut pointer, gdk::Key::equal);
    }
    wait_for(Duration::from_millis(600));

    let (_, _, _, two_pages) = test
        .window
        .with_quick_preview_controls(crate::window::preview_controls::PreviewControls::page_controls)
        .expect("the controls");
    two_pages.set_active(true);
    wait_for(Duration::from_millis(600));
    wait_for_frames(&test.window, 3);
    assert!(
        (zoom.level() - 0.5).abs() < 0.001,
        "Two pages keeps the zoom: {}",
        zoom.level()
    );
    centred("Two pages");
    let one = word_on_screen(&mut pointer, &pane, 0, "one");
    let on = word_on_screen(&mut pointer, &pane, 1, "on");
    assert!(on.0 > one.0 && on.1 < one.1, "side by side");
    drag(&mut pointer, one, on);
    assert_eq!(copied(&test, &mut pointer), "one ends\nLamps on");
    assert!(says().starts_with("1+2"), "{}", says());
    capture(&test.window, "zoom-out-two-pages-card.png");
    assert!(press(&test, gdk::Key::f));
    wait_for(Duration::from_millis(600));
    centred("Two pages in Fill window");
    capture(&test.window, "zoom-out-two-pages-fill.png");
    two_pages.set_active(false);
    wait_for(Duration::from_millis(600));
    centred("one page in Fill window");
    capture(&test.window, "zoom-out-pdf-fill.png");

    assert!(press(&test, gdk::Key::Right));
    wait_for_pages(&pane, 3);
    zoom_out(&mut pointer, 3);
    centred("landscape in Fill window");
    capture(&test.window, "zoom-out-landscape-fill.png");
    assert!(press(&test, gdk::Key::f));
    wait_for(Duration::from_millis(600));
    centred("landscape in the card");
    capture(&test.window, "zoom-out-landscape-card.png");
}

/// A copy waits for the pages it covers to be read, but not past another
/// copy; the next file has neither the selection nor any text of the one
/// before, though that was still being read.
///
/// parity: VIEW-079
#[gtk::test]
fn a_copy_waits_for_its_pages_and_the_next_file_starts_afresh() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    for name in ["A Boats.pdf", "B Boats.pdf", "C Boats.pdf"] {
        let page = vec![(20, 250, "Boats and ropes")];
        pdfs::write_text(&fixture.path(name), 0, &vec![page; 3]);
    }
    pdfs::write_text(&fixture.path("D Harbour.pdf"), 0, &harbour());
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "A Boats.pdf", 3);
    let next = |name: &str, pages: usize| {
        assert!(press(&test, gdk::Key::Right));
        wait_until("the next file", || {
            test.window.quick_preview_name().as_deref() == Some(name) && pane.preview_page_count() == pages
        });
        wait_for(Duration::from_millis(300));
        assert_eq!(pane.document_pages_read(), 0);
    };
    let held = page_text::hold_reads();
    mark_clipboard(&test);
    ctrl(&mut pointer, gdk::Key::a);
    ctrl(&mut pointer, gdk::Key::c);
    wait_until("the copy to wait", || {
        pane.document_reads_and_copies() == (true, true)
    });
    assert_eq!(pane.document_pages_read(), 0, "still to be read");
    assert_eq!(copied_text(&test), "before");
    drop(held);
    wait_until("the copy", || copied_text(&test) != "before");
    assert_eq!(copied_text(&test), ["Boats and ropes"; 3].join("\n"));

    next("B Boats.pdf", 3);
    let held = page_text::hold_reads();
    ctrl(&mut pointer, gdk::Key::a);
    ctrl(&mut pointer, gdk::Key::c);
    wait_until("the copy to wait", || {
        pane.document_reads_and_copies() == (true, true)
    });
    test.window.clipboard().set_text("copied since");
    drop(held);
    wait_until("the pages read", || pane.document_pages_read() == 3);
    wait_for(Duration::from_millis(200));
    assert_eq!(copied_text(&test), "copied since");

    next("C Boats.pdf", 3);
    let held = page_text::hold_reads();
    ctrl(&mut pointer, gdk::Key::a);
    wait_until("the read", || pane.document_reads_and_copies() == (true, false));
    next("D Harbour.pdf", 2);
    drop(held);
    wait_for(Duration::from_millis(1500));
    assert_eq!(pane.document_pages_read(), 0, "nothing of the file before");
    read_page(&mut pointer, &pane, 0);
    assert!(pane
        .document_text(0)
        .is_some_and(|text| text.starts_with("Harbour of")));
    assert_eq!(pane.document_selection(), []);
    assert_eq!(copied(&test, &mut pointer), "before");
}

/// Ctrl+A on a long document marks it at once, reading only the pages
/// in view; Ctrl+C reads the rest and copies all of it.
///
/// parity: VIEW-079
#[gtk::test]
fn select_all_marks_at_once_and_copy_reads_every_page() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    if gtk::glib::find_program_in_path("pdfinfo").is_none() {
        return;
    }
    let fixture = Fixture::empty();
    let mut pages = vec![vec![(20, 280, "Harbour notes")]; 39];
    pages.push(vec![(20, 280, "Final words")]);
    pdfs::write_text(&fixture.path("Logbook.pdf"), 0, &pages);
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "Logbook.pdf", 40);
    read_page(&mut pointer, &pane, 0);
    ctrl(&mut pointer, gdk::Key::a);
    wait_for(Duration::from_millis(1000));
    let read = pane.document_pages_read();
    assert!(read < 10, "only the pages in view read: {read}");
    assert!(!pane.document_selection().is_empty(), "marked at once");
    let copied = copied(&test, &mut pointer);
    wait_until("every page copied", || {
        copied_text(&test).ends_with("Final words")
    });
    assert!(copied == "before" || copied.starts_with("Harbour notes"));
    assert_eq!(copied_text(&test).matches("Harbour notes").count(), 39);
    // The text of pages far from the view is let go of as it is copied.
    let read = pane.document_pages_read();
    assert!(read < 20, "only the pages near the view kept: {read}");

    // A copy stopped by another one reads no more pages for it.
    ctrl(&mut pointer, gdk::Key::c);
    test.window.clipboard().set_text("copied since");
    wait_for(Duration::from_millis(1500));
    assert_eq!(copied_text(&test), "copied since");
    let read = pane.document_pages_read();
    assert!(read < 20, "the pages it wanted are not read: {read}");

    // Past the limit, it is copied up to the page that would pass it.
    let _limit = CopyLimit;
    DetailsPane::copy_at_most(Some(10 * "Harbour notes\n".len()));
    mark_clipboard(&test);
    ctrl(&mut pointer, gdk::Key::c);
    wait_until("the first pages copied", || copied_text(&test) != "before");
    assert_eq!(copied_text(&test), ["Harbour notes"; 10].join("\n"));
    assert_eq!(
        test.window.shown_message(),
        "Text copied up to page 10: the rest is too long"
    );

    // A first page past the limit copies nothing, and says so.
    DetailsPane::copy_at_most(Some(4));
    mark_clipboard(&test);
    ctrl(&mut pointer, gdk::Key::c);
    wait_until("told", || {
        test.window.shown_message() == "Text not copied: it is too long"
    });
    assert_eq!(copied_text(&test), "before");
}

/// Has a test copy as much text as the app does again when dropped.
struct CopyLimit;

impl Drop for CopyLimit {
    fn drop(&mut self) {
        DetailsPane::copy_at_most(None);
    }
}

/// A drag that begins on a page still to be read selects from the word it
/// began at. The areas of lines set tightly are marked as one, no darker
/// where they overlap.
///
/// parity: VIEW-079
#[gtk::test]
fn a_drag_waits_for_the_page_and_tight_lines_are_marked_evenly() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    let lines = (0..8)
        .map(|line| (20, 280 - line * 9, "left side text"))
        .collect();
    pdfs::write_text(&fixture.path("Tight.pdf"), 0, &[lines]);
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "Tight.pdf", 1);
    read_page(&mut pointer, &pane, 0);
    let from = word_on_screen(&mut pointer, &pane, 0, "left");
    let to = word_on_screen(&mut pointer, &pane, 0, "side");
    pointer.move_to(1400, 990);
    assert!(press(&test, gdk::Key::Escape));
    wait_for(Duration::from_millis(500));
    assert!(test.window.open_quick_preview(test.position_of("Tight.pdf")));
    wait_for_pages(&pane, 1);
    let held = page_text::hold_reads();
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, to, 6);
    wait_for_frames(&test.window, 2);
    assert_eq!(pane.document_pages_read(), 0, "to be read again");
    drop(held);
    wait_until("the page's text", || pane.document_pages_read() == 1);
    pointer.glide(to, (to.0 + 2, to.1), 2);
    pointer.release(Button::Primary);
    assert_eq!(copied(&test, &mut pointer), "left side");

    ctrl(&mut pointer, gdk::Key::a);
    wait_for_frames(&test.window, 2);
    let marked = pane.document_selection();
    let overlap = marked[0].y() + marked[0].height() - marked[1].y();
    assert!(overlap > 6.0, "{marked:?}");
    let (both, one) = (
        edge_colour(&pane, &marked[1], overlap / 2.0),
        edge_colour(&pane, &marked[1], marked[1].height() / 2.0),
    );
    assert!((both.red() - one.red()).abs() < 0.02, "{both} and {one}");
    capture_in_both_themes(&test.window, "text-tight-lines");
}

/// A page turned on its side is selected where it is shown; a blank page,
/// as a scan, has no text cursor and nothing to select, and Ctrl+C there
/// changes nothing.
///
/// parity: VIEW-079
#[gtk::test]
fn turned_pages_select_and_scans_have_nothing_to_select() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_text(&fixture.path("A Turned.pdf"), 90, &harbour());
    pdfs::write(&fixture.path("B Scan.pdf"), &[(240, 240, 240)]);
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "A Turned.pdf", 2);
    read_page(&mut pointer, &pane, 0);
    let of = word_on_screen(&mut pointer, &pane, 0, "of");
    let boats = word_on_screen(&mut pointer, &pane, 0, "Boats");
    assert!(boats.0 < of.0, "the second line is left of the first");
    drag(&mut pointer, of, boats);
    assert_eq!(copied(&test, &mut pointer), "of Lindenfeld\nBoats");
    capture_dialog(&test.window, "text-turned-page.png");

    assert!(press(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("B Scan.pdf"));
    wait_until("the scan", || {
        pane.preview_page_count() == 1 && pane.document_text(0).is_none()
    });
    wait_for(Duration::from_millis(300));
    read_page(&mut pointer, &pane, 0);
    assert_eq!(pane.document_text(0).as_deref(), Some(""));
    assert_eq!(cursor(&pane), None);
    ctrl(&mut pointer, gdk::Key::a);
    assert_eq!(copied(&test, &mut pointer), "before");
}

/// With the Details strip beside or over the pages their words are
/// selected as without it, in the card and in Fill window; Ctrl+C copies
/// what was selected last, a value of the strip's or the words.
///
/// parity: VIEW-079
#[gtk::test]
fn words_are_selected_beside_the_details_strip() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_text(&fixture.path("Harbour.pdf"), 0, &harbour());
    let mut pointer = Pointer::connect();
    let (test, pane) = open_quick(&fixture, "Harbour.pdf", 2);
    let (_, _, details, fill) = test.window.quick_preview_header().expect("the header");
    details.set_active(true);
    for fills in [false, true] {
        fill.set_active(fills);
        wait_for(Duration::from_millis(700));
        read_page(&mut pointer, &pane, 0);
        let harbour = word_on_screen(&mut pointer, &pane, 0, "Harbour");
        let lindenfeld = word_on_screen(&mut pointer, &pane, 0, "Lindenfeld");
        drag(&mut pointer, harbour, lindenfeld);
        assert_eq!(copied(&test, &mut pointer), "Harbour of Lindenfeld", "{fills}");

        let layer = test.window.quick_preview_layer().expect("the layer");
        let value = descendants::<gtk::Label>(&layer)
            .into_iter()
            .find(|label| label.has_css_class("detail-value") && label.is_mapped())
            .expect("a value");
        let width = value.layout().pixel_extents().1.width();
        let from = screen_point(&mut pointer, &value, (1.0, 8.0), (700, 500));
        drag(&mut pointer, from, (from.0 + width + 6, from.1));
        assert_eq!(pane.document_selection(), [], "{fills}");
        assert_eq!(copied(&test, &mut pointer), value.label(), "{fills}");

        wait_for(Duration::from_millis(600));
        drag(&mut pointer, harbour, lindenfeld);
        assert_eq!(copied(&test, &mut pointer), "Harbour of Lindenfeld", "{fills}");
    }
}

/// In the Preview pane a page's words are selected too, and a click on
/// them or beside them opens nothing.
/// Ctrl+C copies the text while the pages have the keyboard and a
/// selection, else the files; Ctrl+A there leaves the files' selection.
/// A right-click on text offers Copy and Select all; elsewhere it is the
/// pane's own. The pages take the keyboard with zooming off too.
///
/// parity: VIEW-079
#[gtk::test]
fn the_preview_pane_selects_text_and_offers_its_menu() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    pdfs::write_text(&fixture.path("Harbour.pdf"), 0, &harbour());
    std::fs::write(fixture.path("Notes.txt"), "notes\n").expect("a file");
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Harbour.pdf");
    wait_until("the pages", || pane.preview_page_count() == 2);
    wait_for_frames(&test.window, 3);
    read_page(&mut pointer, &pane, 0);
    let harbour = word_on_screen(&mut pointer, &pane, 0, "Harbour");
    let lindenfeld = word_on_screen(&mut pointer, &pane, 0, "Lindenfeld");

    pointer.move_to(harbour.0, harbour.1);
    pointer.tap(Button::Primary);
    wait_for(Duration::from_millis(300));
    assert!(!test.window.shows_quick_preview(), "a click on a word selects");
    drag(&mut pointer, harbour, lindenfeld);
    assert!(!test.window.shows_quick_preview());
    assert_eq!(copied(&test, &mut pointer), "Harbour of Lindenfeld");
    ctrl(&mut pointer, gdk::Key::a);
    wait_until("both pages read", || pane.document_pages_read() == 2);
    assert_eq!(
        test.selected_names(),
        ["Harbour.pdf"],
        "the files stay as they were"
    );
    assert!(copied(&test, &mut pointer).ends_with("The quiet pier"));

    // Without a selection of text, Ctrl+C copies the file.
    wait_for(Duration::from_millis(500));
    pointer.tap(Button::Primary);
    assert_eq!(pane.document_selection(), []);
    assert_ne!(copied(&test, &mut pointer), "before", "the file is copied");

    pointer.move_to(harbour.0, harbour.1);
    pointer.tap(Button::Secondary);
    wait_until("the menu", || open_menu(&pane, "document-text-menu").is_some());
    let shown = open_menu(&pane, "document-text-menu").expect("the menu");
    let labels: Vec<String> = shown.items().into_iter().map(|item| item.label).collect();
    assert_eq!(labels, ["Copy", "Select all"]);
    capture_with_menus(&test.window, "text-menu-pane.png");
    mark_clipboard(&test);
    pane.run_text_choice("select-all");
    shown.popdown();
    assert_eq!(pane.document_selection().len(), 5, "every line is marked");
    test.activate("preview-text", Some("copy"));
    wait_until("the text copied", || {
        copied_text(&test).starts_with("Harbour of Lindenfeld\n")
    });

    // Beside the text, a click clears it, and the menu is the pane's.
    wait_for(Duration::from_millis(600));
    pointer.move_to(harbour.0, harbour.1 + 70);
    pointer.tap(Button::Primary);
    assert_eq!(pane.document_selection(), []);
    wait_for(Duration::from_millis(600));
    pointer.tap(Button::Primary);
    wait_for(Duration::from_millis(300));
    assert!(!test.window.shows_quick_preview());
    pointer.tap(Button::Secondary);
    wait_until("the pane's menu", || {
        open_menu(&pane, "details-options-menu").is_some()
    });
    assert!(open_menu(&pane, "document-text-menu").is_none());
    pointer.tap_key(gdk::Key::Escape);
    wait_for(Duration::from_millis(300));

    // With previews not zooming the pages still take the keyboard.
    gtk::prelude::GtkWindowExt::set_focus(&test.window, gtk::Widget::NONE);
    pane.set_zoom_enabled(false);
    drag(&mut pointer, harbour, lindenfeld);
    assert_eq!(copied(&test, &mut pointer), "Harbour of Lindenfeld");
}

/// A Word file's paragraphs and a spreadsheet's rows, a tab between two
/// cells, are selected and copied from their pages.
///
/// parity: VIEW-079
#[gtk::test]
fn office_documents_text_is_selected_and_copied() {
    let cache = tempfile::tempdir().expect("a cache");
    let Some(converter) = documents::test_office(cache.path()) else {
        return;
    };
    let _converter = documents::UsedConverter::new(Some(converter));
    let fixture = Fixture::empty();
    let paragraphs: Vec<String> = [
        "Minutes of the harbour committee",
        "The committee met in Lindenfeld and looked at the fictional plan for the new pier, \
         its lamps and its ropes, before the boats came back in the evening.",
        "Next meeting: Tuesday at nine.",
    ]
    .map(str::to_owned)
    .into();
    office_documents::write_paragraphs(&fixture.path("Minutes.docx"), Kind::Docx, &paragraphs);
    let rows: Vec<String> = [
        "Item\tPrice\tDistrict",
        "Lamp 7\t12.5\tLindenfeld",
        "Rope\t1234567.89\tOld harbour",
        "Paint\t31\tNew pier",
    ]
    .map(str::to_owned)
    .into();
    office_documents::write_paragraphs(&fixture.path("Prices.ods"), Kind::Ods, &rows);
    let mut pointer = Pointer::connect();
    pointer.move_to(1400, 990);
    let (test, pane) = open_quick(&fixture, "Minutes.docx", 1);
    read_page(&mut pointer, &pane, 0);
    let from = word_on_screen(&mut pointer, &pane, 0, "harbour");
    let to = word_on_screen(&mut pointer, &pane, 0, "Lindenfeld");
    drag(&mut pointer, from, to);
    assert_eq!(
        copied(&test, &mut pointer),
        "harbour committee\nThe committee met in Lindenfeld"
    );
    capture_in_both_themes(&test.window, "text-word");

    assert!(press(&test, gdk::Key::Right));
    wait_until("the sheet", || {
        test.window.quick_preview_name().as_deref() == Some("Prices.ods") && pane.document_pages_read() == 0
    });
    wait_for_pages(&pane, 1);
    read_page(&mut pointer, &pane, 0);
    let from = word_on_screen(&mut pointer, &pane, 0, "Lamp");
    let to = word_on_screen(&mut pointer, &pane, 0, "pier");
    drag(&mut pointer, from, to);
    assert_eq!(
        copied(&test, &mut pointer),
        "Lamp 7\t12.5\tLindenfeld\nRope\t1234567.89\tOld harbour\nPaint\t31\tNew pier"
    );
    capture_in_both_themes(&test.window, "text-spreadsheet");
}

/// A menu a widget keeps goes with it, as the panes' own menu and the
/// text's do.
#[gtk::test]
fn a_kept_menu_goes_with_its_owner() {
    let owner = gtk::Separator::default();
    let menu = MenuPopover::kept_by(&owner, "kept-menu");
    assert_eq!(menu.parent().as_ref(), Some(owner.upcast_ref()));
    drop(owner);
    assert_eq!(menu.parent(), None);
}
