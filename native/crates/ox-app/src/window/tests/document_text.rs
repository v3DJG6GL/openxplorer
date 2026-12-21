// SPDX-License-Identifier: AGPL-3.0-only
//! Selecting and copying the text of a PDF's and an office document's
//! pages (VIEW-079), in the Preview pane and Quick preview, with the
//! private display's real pointer and keyboard. Every document is written
//! by the test itself; the tests run where poppler's `pdftotext` and a
//! working bubblewrap are installed.

use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::enlarged_preview::press;
use super::preview_zoom::preview_window;
use crate::test_support::harness::{
    capture_dialog, capture_in_both_themes, capture_with_menus, wait_for, wait_for_frames, wait_until,
    Fixture, TestWindow,
};
use crate::test_support::office_documents::{self, Kind};
use crate::test_support::pdfs;
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::thumbnails::documents;
use crate::window::details_pane::DetailsPane;
use crate::window::menu_popover::MenuPopover;

/// The clipboard's text.
fn clipboard(test: &TestWindow) -> String {
    let clipboard = test.window.clipboard();
    glib::MainContext::default()
        .block_on(clipboard.read_text_future())
        .ok()
        .flatten()
        .unwrap_or_default()
        .to_string()
}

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
    clipboard(test)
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

/// Waits for `pages` pages, as long as `LibreOffice` may take to make them.
fn wait_for_pages(pane: &DetailsPane, pages: usize) {
    let deadline = Instant::now() + Duration::from_secs(40);
    while pane.preview_page_count() < pages {
        assert!(Instant::now() < deadline, "the pages were not shown");
        wait_for(Duration::from_millis(50));
    }
    wait_for(Duration::from_millis(500));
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
    assert_eq!(pane.document_selection().len(), 2, "two lines are marked");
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
    assert_eq!(
        copied(&test, &mut pointer),
        "Harbour of Lindenfeld\nBoats and ropes\nPage one ends\nLamps on page two\nThe quiet pier"
    );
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
    assert!(
        pane.document_selection().is_empty(),
        "the next file starts without a selection"
    );
    wait_for(Duration::from_millis(300));
    read_page(&mut pointer, &pane, 0);
    assert_eq!(pane.document_text(0).as_deref(), Some(""));
    assert_eq!(cursor(&pane), None);
    ctrl(&mut pointer, gdk::Key::a);
    assert_eq!(copied(&test, &mut pointer), "before");
}

/// In the Preview pane a page's words are selected too, and a click on
/// them no longer enlarges the preview, while one beside them does.
/// Ctrl+C copies the text while the pages have the keyboard and a
/// selection, else the files; Ctrl+A there leaves the files' selection.
/// A right-click offers Copy and Select all.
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
    let menu = || {
        crate::window::widget_tree::children(&pane)
            .filter_map(|child| child.downcast::<MenuPopover>().ok())
            .find(|menu| menu.widget_name() == "document-text-menu" && menu.is_visible())
    };
    wait_until("the menu", || menu().is_some());
    let shown = menu().expect("the menu");
    let labels: Vec<String> = shown.items().into_iter().map(|item| item.label).collect();
    assert_eq!(labels, ["Copy", "Select all"]);
    capture_with_menus(&test.window, "text-menu-pane.png");
    mark_clipboard(&test);
    pane.run_text_choice("select-all");
    shown.popdown();
    assert_eq!(pane.document_selection().len(), 5, "every line is marked");
    test.activate("preview-text", Some("copy"));
    wait_until("the text copied", || {
        clipboard(&test).starts_with("Harbour of Lindenfeld\n")
    });

    // Beside the text, a click clears it first, then enlarges.
    wait_for(Duration::from_millis(600));
    pointer.move_to(harbour.0, harbour.1 + 70);
    pointer.tap(Button::Primary);
    assert_eq!(pane.document_selection(), []);
    assert!(!test.window.shows_quick_preview());
    wait_for(Duration::from_millis(600));
    pointer.tap(Button::Primary);
    wait_until("the enlarged preview", || test.window.shows_quick_preview());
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
        "Item\tDistrict\tPrice",
        "Lamp 7\tLindenfeld\t12.50",
        "Rope\tOld harbour\t7.20",
        "Paint\tNew pier\t31.00",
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
    let to = word_on_screen(&mut pointer, &pane, 0, "31.00");
    drag(&mut pointer, from, to);
    assert_eq!(
        copied(&test, &mut pointer),
        "Lamp 7\tLindenfeld\t12.50\nRope\tOld harbour\t7.20\nPaint\tNew pier\t31.00"
    );
    capture_in_both_themes(&test.window, "text-spreadsheet");
}
