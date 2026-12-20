// SPDX-License-Identifier: AGPL-3.0-only
//! The Details pane following the pointer (PROP-010) with the private
//! display's real pointer, so GTK's own motion controller, its button
//! state and the motion it reports at a resting pointer after a click,
//! a key or a rubber band all run: only a change of the item under the
//! pointer is followed, as Dolphin follows an item the pointer enters.

use std::time::{Duration, Instant};

use gtk::gdk;

use super::pane_hover::window_with_pane;
use super::right_drag::{blank_on_screen, item_on_screen};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{Button, Pointer};

/// The fixture's files, one under the other in the Details view.
const NAMES: [&str; 8] = [
    "a1.txt", "a2.txt", "a3.txt", "a4.txt", "a5.txt", "a6.txt", "a7.txt", "a8.txt",
];
/// Less than the default delay.
const WITHIN_DELAY: Duration = Duration::from_millis(240);
/// Well past the default delay.
const PAST_DELAY: Duration = Duration::from_millis(600);

/// A window on a folder of [`NAMES`] with the Details pane, and the
/// real pointer.
fn setup() -> (Fixture, TestWindow, Pointer) {
    let fixture = Fixture::empty();
    for name in NAMES {
        std::fs::write(fixture.path(name), format!("{name}\n")).expect("file");
    }
    let pointer = Pointer::connect();
    let test = window_with_pane(&fixture);
    wait_for_frames(&test.window, 3);
    (fixture, test, pointer)
}

/// Whether the pane describes the folder, as with nothing selected.
fn shows_folder(test: &TestWindow) -> bool {
    test.window.details_pane().shown_name().ends_with(" items)")
}

/// What the pane shows over `pause`, sampled every 100 ms.
fn shown_over(test: &TestWindow, pause: Duration) -> Vec<String> {
    let pane = test.window.details_pane();
    let start = Instant::now();
    let mut shown = Vec::new();
    while start.elapsed() < pause {
        wait_for(Duration::from_millis(100));
        shown.push(pane.shown_name());
    }
    shown
}

/// Moving across the items changes nothing until the pointer rests;
/// leaving them for blank space waits too, then shows the folder.
///
/// parity: PROP-010
#[gtk::test]
fn gliding_across_the_items_changes_nothing_until_the_pointer_rests() {
    let (_fixture, test, mut pointer) = setup();
    let pane = test.window.details_pane();
    let points: Vec<(i32, i32)> = NAMES
        .iter()
        .map(|name| item_on_screen(&mut pointer, &test, name))
        .collect();
    let blank = blank_on_screen(&mut pointer, &test);
    pointer.move_to(blank.0, blank.1);
    wait_until("the folder", || shows_folder(&test));
    wait_for(PAST_DELAY);
    assert!(shows_folder(&test));

    let mut last = Instant::now();
    for point in &points {
        pointer.move_to(point.0, point.1);
        let gap = last.elapsed();
        last = Instant::now();
        // A machine so slow that the delay passed between two moves
        // checks nothing.
        if gap < WITHIN_DELAY {
            assert!(shows_folder(&test), "changed while moving: {}", pane.shown_name());
            assert!(pane.waits_for_hover(), "a wait runs while the pointer moves");
        }
    }
    wait_until("the item the pointer rests on", || pane.shown_name() == "a8.txt");

    let start = Instant::now();
    pointer.move_to(blank.0, blank.1);
    let shown = pane.shown_name();
    if start.elapsed() < WITHIN_DELAY {
        assert_eq!(shown, "a8.txt", "leaving the items waits");
    }
    wait_until("the folder again", || shows_folder(&test));
}

/// Nothing is followed while a button is held: a rubber band drawn
/// across the items shows the selection it makes, which stays once the
/// button is let go over an item; moving within that item changes
/// nothing, and moving to another item follows the pointer again.
///
/// parity: PROP-010
#[gtk::test]
fn a_rubber_band_shows_its_selection_and_keeps_it_once_let_go() {
    let (_fixture, test, mut pointer) = setup();
    let pane = test.window.details_pane();
    let blank = blank_on_screen(&mut pointer, &test);
    let a1 = item_on_screen(&mut pointer, &test, "a1.txt");
    let a3 = item_on_screen(&mut pointer, &test, "a3.txt");
    let a5 = item_on_screen(&mut pointer, &test, "a5.txt");
    pointer.move_to(blank.0, blank.1);
    wait_for(Duration::from_millis(400));

    pointer.press(Button::Primary);
    pointer.glide(blank, (a5.0 + 40, a5.1), 10);
    let mut seen = Vec::new();
    for _ in 0..3 {
        wait_for(Duration::from_millis(150));
        seen.push((pane.waits_for_hover(), pane.hovered().is_some()));
    }
    pointer.glide((a5.0 + 40, a5.1), (a3.0 + 40, a3.1), 4);
    for _ in 0..3 {
        wait_for(Duration::from_millis(150));
        seen.push((pane.waits_for_hover(), pane.hovered().is_some()));
    }
    assert!(
        seen.iter().all(|&(waits, hovered)| !waits && !hovered),
        "followed the pointer with a button held: {seen:?}"
    );

    pointer.release(Button::Primary);
    let selected = test.window.folder_pane().model().summary().count;
    assert!(selected >= 2, "the rubber band selected the items it crossed");
    let shown = pane.shown_name();
    wait_for(PAST_DELAY);
    assert!(
        pane.hovered().is_none(),
        "the rubber band's selection stays shown"
    );
    assert_eq!(pane.shown_name(), shown);

    pointer.move_to(a3.0 + 44, a3.1 + 1);
    wait_for(PAST_DELAY);
    assert!(pane.hovered().is_none(), "moving within the item changes nothing");

    pointer.move_to(a1.0, a1.1);
    wait_until("another item followed again", || pane.shown_name() == "a1.txt");
}

/// A click, an arrow key and Ctrl+A show the selection at once, and it
/// stays: the pointer resting on an item, which GTK reports again after
/// each, is not followed until it moves to another item.
///
/// parity: PROP-010
#[gtk::test]
fn a_click_a_key_and_select_all_keep_the_selection_under_a_resting_pointer() {
    let (_fixture, test, mut pointer) = setup();
    let pane = test.window.details_pane();
    let a2 = item_on_screen(&mut pointer, &test, "a2.txt");
    let a6 = item_on_screen(&mut pointer, &test, "a6.txt");

    pointer.move_to(a6.0, a6.1);
    pointer.tap(Button::Primary);
    assert_eq!(pane.shown_name(), "a6.txt", "the click's selection at once");
    let shown = shown_over(&test, PAST_DELAY);
    assert!(shown.iter().all(|name| name == "a6.txt"), "{shown:?}");

    pointer.move_to(a2.0, a2.1);
    wait_until("the item the pointer rests on", || pane.shown_name() == "a2.txt");

    pointer.tap_key(gdk::Key::Down);
    wait_until("the selection the key moved to", || pane.shown_name() == "a7.txt");
    let shown = shown_over(&test, Duration::from_millis(800));
    assert!(
        shown.iter().all(|name| name == "a7.txt"),
        "the item under the resting pointer came back: {shown:?}"
    );

    pointer.hold_key(gdk::Key::Control_L);
    pointer.tap_key(gdk::Key::a);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("all selected", || {
        test.window.folder_pane().model().summary().count == 8
    });
    let shown = shown_over(&test, Duration::from_millis(800));
    assert!(
        shown.windows(2).all(|pair| pair[0] == pair[1]) && pane.hovered().is_none(),
        "the item under the resting pointer came back: {shown:?}"
    );

    pointer.move_to(a6.0, a6.1);
    wait_until("another item followed again", || pane.shown_name() == "a6.txt");
}
