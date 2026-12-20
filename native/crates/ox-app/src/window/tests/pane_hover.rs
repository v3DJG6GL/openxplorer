// SPDX-License-Identifier: AGPL-3.0-only
//! The Details and Preview panes following the pointer (PROP-010): the
//! item the pointer rests on, after Settings' delay, as Dolphin's
//! Information panel waits; never while the pointer only moves across
//! the items, while a button is held, in a hidden pane, or with the
//! setting off, which Pure Windows mode chooses.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use ox_core::settings::{PaneHoverDelay, PreferencesUpdate, Settings};

use crate::test_support::harness::{wait_for, wait_until, Fixture, TestWindow};

/// Less than the shortest delay, so nothing may have changed yet.
const WITHIN_DELAY: Duration = Duration::from_millis(120);
/// The default delay.
const DEFAULT_DELAY: Duration = Duration::from_millis(250);
/// More than the default delay, so the pane must have changed by now.
const PAST_DELAY: Duration = Duration::from_millis(400);

/// A window on the standard fixture with file name extensions shown, so
/// the pane names each item as the model does, and the details pane.
pub(super) fn window_with_pane(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    test.open_details_pane();
    test.wait_for_listing("the fixture");
    // Both choices are saved before a test changes the settings file.
    wait_until("the window's choices saved", || {
        let saved = Settings::open(test.settings_directory())
            .data()
            .preferences
            .clone();
        saved.show_extensions && saved.show_details_pane
    });
    test
}

/// Where the item at `position` is drawn in the view, once the list has
/// settled there.
fn point_of(test: &TestWindow, position: u32) -> (f64, f64) {
    let found = Cell::new((0.0, 0.0));
    wait_until("the item to be drawn where it stays", || {
        let pane = test.window.folder_pane();
        let view = pane.view_widget();
        let point = pane
            .owners()
            .widget_at(position)
            .and_then(|row| row.compute_point(&view, &gtk::graphene::Point::new(2.0, 2.0)));
        let Some(point) = point else {
            return false;
        };
        let point = (f64::from(point.x()), f64::from(point.y()));
        found.set(point);
        pane.owners().position_at(&view, point.0, point.1) == Some(position)
    });
    found.get()
}

/// Moves the pointer over the item at `position`, with a button `held`
/// or not.
fn point_at(test: &TestWindow, position: u32, held: bool) {
    let point = point_of(test, position);
    let view = test.window.folder_pane().view_widget();
    test.window.pointer_over_items(&view, Some(point), held);
}

/// Moves the pointer off the items.
fn leave(test: &TestWindow) {
    let view = test.window.folder_pane().view_widget();
    test.window.pointer_over_items(&view, None, false);
}

/// The name of the item at `position`.
fn name_at(test: &TestWindow, position: u32) -> String {
    test.window
        .folder_model()
        .name_at(position)
        .expect("an item there")
}

/// Whether the pane describes the folder, as with nothing selected.
pub(super) fn shows_folder(test: &TestWindow) -> bool {
    test.window.details_pane().shown_name().ends_with(" items)")
}

/// Runs the main loop for `pause`, then checks that `still` holds, as it
/// must while less than `delay` has passed since `start`; a machine so
/// slow that the delay has passed by then checks nothing.
fn holds_before_delay(
    start: Instant,
    pause: Duration,
    delay: Duration,
    what: &str,
    still: impl Fn() -> bool,
) {
    wait_for(pause);
    // Measured before `still` runs, which runs no main loop.
    if start.elapsed() < delay {
        assert!(still(), "{what}");
    }
}

/// Saves `update` as the window's own controls do, through the app's
/// settings, so no save of the window's can cross it, and waits until
/// the window follows it.
fn save(test: &TestWindow, update: PreferencesUpdate) {
    let mut wanted = test.context.settings_data().preferences;
    wanted.apply(&update);
    test.context
        .update_preferences(update, |result| result.expect("saved"));
    wait_until("the window to follow the settings", || {
        test.context.settings_data().preferences == wanted
    });
    crate::test_support::harness::settle();
}

/// Chooses `delay` as Settings' row does.
fn choose_delay(test: &TestWindow, delay: PaneHoverDelay) {
    save(
        test,
        PreferencesUpdate {
            pane_hover_delay: Some(delay),
            ..PreferencesUpdate::default()
        },
    );
}

/// Moving across several items within the delay shows none of them;
/// resting on one shows it once the delay has passed; leaving the items
/// returns to the folder only after the delay, and coming back to the
/// item shown before then keeps it.
///
/// parity: PROP-010
#[gtk::test]
fn the_pane_shows_the_item_the_pointer_rests_on_after_the_delay() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    assert_eq!(pane.hover_delay(), PaneHoverDelay::Ms250, "on by default");
    wait_until("the folder", || shows_folder(&test));
    for position in 0..3 {
        point_of(&test, position);
    }

    let start = Instant::now();
    for position in 0..3 {
        point_at(&test, position, false);
        assert!(shows_folder(&test), "moving across the items changes nothing");
    }
    assert!(pane.waits_for_hover());
    holds_before_delay(start, WITHIN_DELAY, DEFAULT_DELAY, "nothing shown yet", || {
        shows_folder(&test)
    });
    let rested = name_at(&test, 2);
    wait_until("the item the pointer rests on", || pane.shown_name() == rested);
    assert!(!pane.waits_for_hover());

    let start = Instant::now();
    leave(&test);
    holds_before_delay(start, WITHIN_DELAY, DEFAULT_DELAY, "leaving waits too", || {
        pane.shown_name() == rested
    });
    wait_until("the folder again", || shows_folder(&test));

    point_at(&test, 1, false);
    let shown = name_at(&test, 1);
    wait_until("the second item", || pane.shown_name() == shown);
    leave(&test);
    assert!(pane.waits_for_hover());
    point_at(&test, 1, false);
    assert!(!pane.waits_for_hover(), "back on the item shown: no switch");
    wait_for(PAST_DELAY);
    assert_eq!(pane.shown_name(), shown);
}

/// A new selection shows at once, whether the pane showed the item
/// under the pointer or was about to.
///
/// parity: PROP-010
#[gtk::test]
fn a_new_selection_shows_at_once_over_the_item_under_the_pointer() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    point_at(&test, 1, false);
    let hovered = name_at(&test, 1);
    wait_until("the item under the pointer", || pane.shown_name() == hovered);

    let chosen = name_at(&test, 3);
    test.select_named(&chosen);
    assert_eq!(pane.shown_name(), chosen, "the selection at once");

    point_at(&test, 2, false);
    assert!(pane.waits_for_hover());
    let other = name_at(&test, 0);
    test.select_named(&other);
    assert_eq!(pane.shown_name(), other);
    assert!(
        !pane.waits_for_hover(),
        "the switch to the item under the pointer is dropped"
    );
    wait_for(PAST_DELAY);
    assert_eq!(pane.shown_name(), other);
}

/// Nothing follows the pointer while a button is held (a rubber band, a
/// drag), in a hidden pane, or with the setting off.
///
/// parity: PROP-010
#[gtk::test]
fn the_pane_ignores_the_pointer_while_held_hidden_or_off() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    wait_until("the folder", || shows_folder(&test));

    point_at(&test, 1, true);
    assert!(!pane.waits_for_hover(), "a button is held");
    wait_for(PAST_DELAY);
    assert!(shows_folder(&test));

    choose_delay(&test, PaneHoverDelay::Off);
    point_at(&test, 1, false);
    assert!(!pane.waits_for_hover(), "off");
    wait_for(PAST_DELAY);
    assert!(shows_folder(&test));

    choose_delay(&test, PaneHoverDelay::Ms500);
    let shown = name_at(&test, 2);
    point_of(&test, 2);
    let start = Instant::now();
    point_at(&test, 2, false);
    holds_before_delay(
        start,
        Duration::from_millis(300),
        Duration::from_millis(500),
        "half a second",
        || shows_folder(&test),
    );
    wait_until("the item after half a second", || pane.shown_name() == shown);

    // Settings' Off drops the item under the pointer at once.
    choose_delay(&test, PaneHoverDelay::Off);
    assert!(shows_folder(&test));

    choose_delay(&test, PaneHoverDelay::Ms250);
    test.activate("details-pane", None);
    assert!(!pane.is_visible());
    point_at(&test, 1, false);
    assert!(!pane.waits_for_hover(), "a hidden pane");
    test.activate("details-pane", None);
    wait_until("the folder in the pane shown again", || {
        pane.is_visible() && shows_folder(&test)
    });
}

/// The pane's menu item turns the setting off, and on again with the
/// last delay Settings chose; Settings' choice ticks it. The other
/// options of the menu stay its own, and hiding the menu leaves the
/// pane following the pointer.
///
/// parity: PROP-010
#[gtk::test]
fn the_menu_item_and_the_settings_row_stay_in_step() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    // What the settings file holds, once the window's own copy agrees.
    let saved = || {
        let file = Settings::open(test.settings_directory())
            .data()
            .preferences
            .pane_hover_delay;
        let window = test.context.settings_data().preferences.pane_hover_delay;
        (file == window).then_some(file)
    };
    let ticked = || {
        let menu = pane.show_options_menu(1.0, 1.0);
        let ticked = menu
            .checked_labels()
            .contains(&"Show the item under the pointer".to_owned());
        menu.popdown();
        ticked
    };
    assert!(ticked(), "on by default");

    choose_delay(&test, PaneHoverDelay::Ms1000);
    assert!(ticked());
    test.activate("details-pane-option", Some("follow-hover"));
    assert_eq!(pane.hover_delay(), PaneHoverDelay::Off, "at once");
    wait_until("Off saved", || saved() == Some(PaneHoverDelay::Off));
    assert!(!ticked());
    test.activate("details-pane-option", Some("follow-hover"));
    wait_until("the last delay saved again", || {
        saved() == Some(PaneHoverDelay::Ms1000)
    });
    assert!(ticked());

    // Without the options menu, as in Windows, the pane still follows
    // the pointer as Settings says.
    save(
        &test,
        PreferencesUpdate {
            details_pane_options_menu: Some(false),
            ..PreferencesUpdate::default()
        },
    );
    choose_delay(&test, PaneHoverDelay::Ms250);
    point_at(&test, 1, false);
    let shown = name_at(&test, 1);
    wait_until("the item under the pointer", || pane.shown_name() == shown);
}

/// The Preview pane follows the pointer as the Details pane does, and
/// a recording under the pointer never starts by itself, even with
/// auto-play on.
///
/// parity: PROP-010, PROP-011
#[gtk::test]
fn the_preview_pane_follows_the_pointer_and_never_plays_on_hover() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Alpha.txt"), "alpha\n").expect("text");
    std::fs::write(fixture.path("Beta.txt"), "beta\n").expect("text");
    std::fs::write(fixture.path("Clip.mp4"), b"not really a video").expect("a video");
    let test = window_with_pane(&fixture);
    test.activate("preview-pane", None);
    let pane = test.window.details_pane();
    wait_until("the hint with nothing selected", || {
        pane.preview_message().as_deref() == Some("Select a file to preview.")
    });

    let position = test.position_of("Beta.txt");
    point_at(&test, position, false);
    wait_until("the text under the pointer", || {
        pane.preview_text().as_deref() == Some("beta\n")
    });
    leave(&test);
    wait_until("the hint again", || {
        pane.preview_message().as_deref() == Some("Select a file to preview.")
    });

    let mut options = pane.options();
    options.auto_play = true;
    pane.set_options(options);
    point_at(&test, test.position_of("Clip.mp4"), false);
    wait_until("a video player", || {
        !crate::test_support::harness::descendants::<gtk::Video>(pane).is_empty()
    });
    let video = crate::test_support::harness::descendants::<gtk::Video>(pane)
        .pop()
        .expect("a video player");
    wait_for(Duration::from_millis(200));
    assert!(
        !video.media_stream().expect("its stream").is_playing(),
        "the item under the pointer never plays by itself"
    );
}

/// A reload that keeps the folder and the selection, as F5 or a share's
/// refresh, keeps the item under the pointer; one that takes that item
/// away shows the selection again.
///
/// parity: PROP-010
#[gtk::test]
fn a_reload_keeps_the_item_under_the_pointer_unless_it_is_gone() {
    let fixture = Fixture::empty();
    for name in ["Alpha.txt", "Beta.txt", "Gamma.txt"] {
        std::fs::write(fixture.path(name), format!("{name}\n")).expect("text");
    }
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let position = test.position_of("Beta.txt");
    point_at(&test, position, false);
    wait_until("the item under the pointer", || pane.shown_name() == "Beta.txt");

    std::fs::write(fixture.path("Added.txt"), "added\n").expect("text");
    test.activate("refresh", None);
    wait_until("the reload", || {
        !test.window.is_loading() && test.names().contains(&"Added.txt".to_owned())
    });
    crate::test_support::harness::settle();
    assert_eq!(pane.shown_name(), "Beta.txt", "kept through the reload");
    assert!(pane.hovered().is_some());

    std::fs::remove_file(fixture.path("Beta.txt")).expect("the file goes");
    test.activate("refresh", None);
    wait_until("the item gone", || {
        !test.window.is_loading() && !test.names().contains(&"Beta.txt".to_owned())
    });
    wait_until("the folder again", || shows_folder(&test));
    assert!(pane.hovered().is_none());
}

/// A recording under the pointer that auto-play left waiting starts
/// once it is selected, as selecting it would have started it.
///
/// parity: PROP-010, PROP-011
#[gtk::test]
fn selecting_the_recording_under_the_pointer_starts_it_with_auto_play() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Alpha.txt"), "alpha\n").expect("text");
    std::fs::write(fixture.path("Clip.mp4"), b"not really a video").expect("a video");
    let test = window_with_pane(&fixture);
    let pane = test.window.details_pane();
    let mut options = pane.options();
    options.auto_play = true;
    pane.set_options(options);

    point_at(&test, test.position_of("Clip.mp4"), false);
    wait_until("a video player", || {
        !crate::test_support::harness::descendants::<gtk::Video>(pane).is_empty()
    });
    let video = crate::test_support::harness::descendants::<gtk::Video>(pane)
        .pop()
        .expect("a video player");
    let stream = video.media_stream().expect("its stream");
    assert!(!stream.is_playing(), "not on hover");
    // Without a media backend here the player may fail at once, and
    // then nothing waits.
    assert!(pane.auto_play_waits() || stream.error().is_some());

    test.select_named("Clip.mp4");
    assert!(!pane.auto_play_waits());
    let same = crate::test_support::harness::descendants::<gtk::Video>(pane).pop();
    assert_eq!(same.as_ref(), Some(&video), "the same player");
    assert!(
        stream.is_playing() || stream.error().is_some(),
        "started once selected"
    );
}
