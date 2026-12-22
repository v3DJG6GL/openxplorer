// SPDX-License-Identifier: AGPL-3.0-only
//! A text's and code's preview, in the Preview pane and Quick preview,
//! offers the text menu on a right-click, as the pages' text does, and
//! Ctrl+A in the pane's text selects the text, not the files; with the
//! private display's real pointer and keyboard. Every file is written by
//! the test itself.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::copied_text;
use super::preview_zoom::preview_window;
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::menu_popover::MenuPopover;

/// The notes the tests select in.
const NOTES: &str = "Harbour notes\nThe quiet pier\n";

/// The text menu open in the window, if any.
fn text_menu(test: &TestWindow) -> Option<MenuPopover> {
    descendants::<MenuPopover>(&test.window)
        .into_iter()
        .find(|menu| menu.widget_name() == "text-view-menu" && menu.is_visible())
}

/// Right-clicks the middle of `view`'s first line and waits for the text
/// menu; its items' names and whether each can be chosen.
fn open_menu(test: &TestWindow, pointer: &mut Pointer, view: &gtk::TextView) -> Vec<(String, bool)> {
    let at = screen_point(pointer, view, (40.0, 12.0), (700, 500));
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Secondary);
    wait_until("the text menu", || text_menu(test).is_some());
    wait_for(Duration::from_millis(300));
    text_menu(test)
        .expect("the text menu")
        .items()
        .into_iter()
        .map(|item| {
            (
                item.label,
                item.availability != crate::window::menu_popover::ItemAvailability::Disabled,
            )
        })
        .collect()
}

/// Chooses the row that has the keyboard as the menu opens, the first
/// that can be chosen, with Enter.
fn choose(test: &TestWindow, pointer: &mut Pointer) {
    pointer.tap_key(gdk::Key::Return);
    wait_until("the menu closed", || text_menu(test).is_none());
    wait_for(Duration::from_millis(100));
}

/// Whether all of `view`'s text is selected.
fn all_selected(view: &gtk::TextView) -> bool {
    let buffer = view.buffer();
    buffer
        .selection_bounds()
        .is_some_and(|(start, end)| start.offset() == 0 && end.offset() == buffer.char_count())
}

/// The menu on a text offers Copy, greyed out until something is
/// selected, and Select all, and each does what it says: the keyboard is
/// on Select all while Copy is greyed out, else on Copy.
fn menu_selects_and_copies(test: &TestWindow, pointer: &mut Pointer, view: &gtk::TextView) {
    let items = open_menu(test, pointer, view);
    assert_eq!(
        items,
        [("Copy".to_owned(), false), ("Select all".to_owned(), true)]
    );
    choose(test, pointer);
    assert!(all_selected(view), "Select all");
    test.window.clipboard().set_text("before");
    let items = open_menu(test, pointer, view);
    assert!(items[0].1, "Copy with text selected");
    choose(test, pointer);
    wait_until("the text copied", || {
        copied_text(test)
            == view
                .buffer()
                .text(&view.buffer().start_iter(), &view.buffer().end_iter(), false)
    });
}

/// In the Preview pane, the text's menu selects and copies, and Ctrl+A in
/// the text selects it and leaves the files' selection alone.
///
/// parity: VIEW-080
#[gtk::test]
fn the_panes_text_has_the_text_menu_and_its_own_ctrl_a() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Notes.txt"), NOTES).expect("a note");
    std::fs::write(fixture.path("Other.txt"), "Other\n").expect("another note");
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Notes.txt");
    wait_until("the text", || pane.preview_text().as_deref() == Some(NOTES));
    wait_for_frames(&test.window, 3);
    let view = pane.preview_text_view();
    let mut pointer = Pointer::connect();

    menu_selects_and_copies(&test, &mut pointer, &view);

    let at = screen_point(&mut pointer, &view, (40.0, 12.0), (700, 500));
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Primary);
    wait_for(Duration::from_millis(450));
    assert!(!all_selected(&view));
    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap_key(gdk::Key::a);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("the text selected", || all_selected(&view));
    assert_eq!(test.selected_names(), ["Notes.txt"], "the files' selection stays");
}

/// In Quick preview, code has the text menu in place of GTK's own.
///
/// parity: VIEW-080
#[gtk::test]
fn quick_previews_code_has_the_text_menu() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("main.rs"), "fn main() {\n    let pier = 1;\n}\n").expect("code");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1100, 800);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("main.rs")));
    let layer = test.window.quick_preview_layer().expect("the layer");
    let code = || {
        descendants::<gtk::TextView>(&layer)
            .into_iter()
            .find(|view| view.has_css_class("quick-preview-code") && view.is_mapped())
    };
    wait_until("the code", || code().is_some());
    wait_for_frames(&test.window, 3);
    let mut pointer = Pointer::connect();
    menu_selects_and_copies(&test, &mut pointer, &code().expect("the code"));
    assert!(
        test.window.shows_quick_preview(),
        "the menu keeps Quick preview open"
    );
    assert!(
        !descendants::<gtk::PopoverMenu>(&test.window)
            .iter()
            .any(WidgetExt::is_visible),
        "no menu of GTK's own"
    );
}
