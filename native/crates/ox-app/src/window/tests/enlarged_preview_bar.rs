// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview's controls bar (#43): a recording's controls and keys,
//! the bands a narrow bar drops controls in, Fill window's floating title
//! bar and controls with their pins, a document's pages two side by side
//! and Fit page, and Pure Windows mode and reduced motion. Every file is a
//! fictional one the test writes.

use std::fs;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::enlarged_preview::{copied_text, on_screen, press, press_with};
use super::preview_zoom::write_picture;
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{Button, Pointer};
use crate::window::preview_controls::{face_of, Band, PreviewControls, Tools};
use crate::window::quick_preview::Shows;

/// The controls' kind of file.
fn tools(test: &TestWindow) -> Tools {
    test.window
        .with_quick_preview_controls(PreviewControls::shown_tools)
        .expect("the controls")
}

/// A window on a folder with a 30 second clip, `Harbor.ogv`, shown in
/// Quick preview once it plays.
fn playing_card(fixture: &Fixture) -> (TestWindow, gtk::MediaStream) {
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    playing(fixture, "Harbor.ogv")
}

/// A window on `fixture` with its recording `name` shown in Quick preview
/// once it plays.
fn playing(fixture: &Fixture, name: &str) -> (TestWindow, gtk::MediaStream) {
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    assert!(test.window.open_quick_preview(test.position_of(name)));
    wait_until("the card's player", || {
        test.window.quick_preview_player_of_test().is_some()
    });
    let (player, _) = test.window.quick_preview_player_of_test().expect("the player");
    let stream: gtk::MediaStream = player.upcast();
    wait_until("it plays", || {
        stream.error().is_none() && stream.is_playing() && stream.duration() > 0
    });
    (test, stream)
}

/// K, or Play, on a recording played to its end plays it again from its
/// start.
///
/// parity: PROP-012
#[gtk::test]
fn play_after_the_end_starts_again() {
    let fixture = Fixture::empty();
    let (test, stream) = playing_card(&fixture);
    stream.seek(stream.duration() - 500_000);
    wait_until("played to its end", || stream.is_ended() && !stream.is_playing());
    assert!(press(&test, gdk::Key::k));
    wait_until("K plays from the start", || {
        stream.is_playing() && stream.timestamp() < 5_000_000
    });
    stream.seek(stream.duration() - 500_000);
    wait_until("at its end again", || stream.is_ended());
    let media = test
        .window
        .with_quick_preview_controls(PreviewControls::media_controls)
        .expect("the controls");
    media.play.emit_clicked();
    wait_until("Play plays from the start", || {
        stream.is_playing() && stream.timestamp() < 5_000_000
    });
}

/// A video's bar: Play ⇄ Pause and K, ±10 s and J and L, the position
/// read as "0:42 of 2:18", Volume with its slider and M, and 1:1 ⇄ Fit and
/// Ctrl+1 and Ctrl+0 on the video's own picture, which a click plays and
/// pauses; "…" copies the time played (#43).
///
/// parity: PROP-012
#[gtk::test]
fn a_videos_bar_plays_skips_sets_the_volume_and_shows_it_at_its_own_size() {
    let fixture = Fixture::empty();
    let (test, stream) = playing_card(&fixture);
    assert_eq!(tools(&test), Tools::Video);
    let media = test
        .window
        .with_quick_preview_controls(PreviewControls::media_controls)
        .expect("the controls");
    assert_eq!(media.play.tooltip_text().as_deref(), Some("Pause (K)"));

    media.play.emit_clicked();
    wait_until("paused", || !stream.is_playing());
    assert_eq!(media.play.tooltip_text().as_deref(), Some("Play (K)"));
    assert!(press(&test, gdk::Key::k));
    wait_until("K plays", || stream.is_playing());
    assert!(press(&test, gdk::Key::k));
    wait_until("K pauses", || !stream.is_playing());
    assert!(press(&test, gdk::Key::k));
    wait_until("and plays again", || stream.is_playing());

    // The player tells its position while it plays.
    stream.seek(5_000_000);
    wait_until("at 5 s", || (stream.timestamp() - 5_000_000).abs() < 900_000);
    assert!(press(&test, gdk::Key::l));
    wait_until("L goes on 10 s", || stream.timestamp() >= 14_000_000);
    assert!(press(&test, gdk::Key::j));
    wait_until("J goes back 10 s", || stream.timestamp() <= 9_000_000);
    media.forward.emit_clicked();
    wait_until("+10 s", || stream.timestamp() >= 14_000_000);
    media.back.emit_clicked();
    wait_until("−10 s", || stream.timestamp() <= 9_000_000);
    wait_until("the time played", || media.elapsed.text().starts_with("0:0"));
    assert!(
        media
            .remaining
            .label()
            .is_some_and(|label| label.starts_with('−')),
        "the time left"
    );
    media.remaining.emit_clicked();
    assert!(
        media
            .remaining
            .label()
            .is_some_and(|label| label.starts_with("0:")),
        "or the length"
    );
    media.position.set_value(20.0);
    wait_until("the position seeks", || stream.timestamp() >= 19_000_000);

    media.volume_slider.set_value(0.4);
    assert!((stream.volume() - 0.4).abs() < 0.01, "the slider sets the volume");
    assert!(press(&test, gdk::Key::m));
    assert!(stream.is_muted(), "M mutes");
    assert!(press(&test, gdk::Key::m));
    assert!(!stream.is_muted());

    let picture = test.window.quick_preview_video().expect("the video's picture");
    assert_eq!(face_of(&media.video_fit), "1:1", "a video opens fitted");
    assert!(picture.can_shrink());
    media.video_fit.emit_clicked();
    let (player, _) = test.window.quick_preview_player_of_test().expect("the player");
    assert!(!picture.can_shrink(), "at its own size");
    assert_eq!(
        player.frame_room(),
        (
            crate::media_player::MAX_FRAME_SIDE,
            crate::media_player::MAX_FRAME_SIDE
        ),
        "its frames as large as they come"
    );
    assert_eq!(face_of(&media.video_fit), "ox-document-fit-20-symbolic");
    assert!(press_with(&test, gdk::Key::_0, gdk::ModifierType::CONTROL_MASK));
    assert!(picture.can_shrink(), "Ctrl+0 fits it");
    assert!(press_with(&test, gdk::Key::_1, gdk::ModifierType::CONTROL_MASK));
    assert!(!picture.can_shrink(), "Ctrl+1 is its own size");
    assert!(test.window.shows_quick_preview());

    // "…" copies the time played.
    let popover = media.more.popover().expect("\"…\"");
    let list = crate::test_support::harness::descendants::<gtk::ListBox>(&popover)
        .into_iter()
        .next()
        .expect("its rows");
    let row = (0..)
        .map_while(|index| list.row_at_index(index))
        .find(|row| {
            row.accessible_role() == gtk::AccessibleRole::MenuItem && row.is_activatable() && {
                let label = row.child().and_downcast::<gtk::Label>();
                label.is_some_and(|label| label.text() == "Copy timestamp")
            }
        })
        .expect("Copy timestamp");
    list.emit_by_name::<()>("row-activated", &[&row]);
    let copied = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let reading = std::rc::Rc::clone(&copied);
    let clipboard = test.window.clipboard();
    glib::spawn_future_local(async move {
        let text = clipboard.read_text_future().await.ok().flatten();
        *reading.borrow_mut() = text.map(|text| text.to_string());
    });
    wait_until("the time copied", || copied.borrow().is_some());
    let copied = copied.borrow().clone().unwrap_or_default();
    assert!(copied.starts_with("0:") && copied.len() == 4, "as m:ss: {copied}");
}

/// The bar drops ±10 s and the counter's words below 720 px, and the times
/// below 480 (§3.2); the card's width sets it.
///
/// parity: PROP-012
#[gtk::test]
fn the_bar_drops_controls_as_it_narrows() {
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let (test, _) = playing_card(&fixture);
    let card = test
        .window
        .quick_preview_layer()
        .and_then(|layer| layer.card())
        .expect("the card");
    wait_for_frames(&test.window, 2);
    let band = || {
        test.window
            .with_quick_preview_controls(PreviewControls::band)
            .expect("the controls")
    };
    assert_eq!(band(), Band::of_width(card.width()), "the card's width");
    let media = || {
        test.window
            .with_quick_preview_controls(PreviewControls::media_controls)
            .expect("the controls")
    };
    let counter = || {
        test.window
            .with_quick_preview_controls(PreviewControls::position_text)
            .expect("the controls")
    };
    assert_eq!(counter(), "2 of 2");
    let (back, forward, copy) = ("Back 10 seconds", "Forward 10 seconds", "Copy timestamp");
    for (width, skips, times) in [(800, true, true), (600, false, true), (400, false, false)] {
        test.window
            .with_quick_preview_controls(|controls| controls.set_width(width));
        // Played on for a while: the position's ticks keep to the band.
        wait_for(Duration::from_millis(1200));
        let shown = media();
        assert_eq!(shown.back.is_visible(), skips, "−10 s at {width}");
        assert_eq!(shown.forward.is_visible(), skips, "+10 s at {width}");
        assert_eq!(shown.elapsed.is_visible(), times, "the time played at {width}");
        assert_eq!(shown.remaining.is_visible(), times, "the time left at {width}");
        assert!(
            shown.play.is_visible() && shown.position.is_visible(),
            "Play and the position stay"
        );
        // What drops moves into "…" (§3.2).
        let rows = shown.more_rows;
        match width {
            800 => assert_eq!(rows, [copy]),
            600 => assert_eq!(rows, [back, forward, copy]),
            _ => {
                assert_eq!(rows.len(), 4, "the times folded in first: {rows:?}");
                assert!(
                    rows[0].starts_with("0:") && rows[0].ends_with(" / 0:30"),
                    "{:?}",
                    rows[0]
                );
                assert_eq!(rows[1..], [back, forward, copy]);
            }
        }
    }
}

/// The time played and the time left make the length, as each is said in
/// whole seconds.
///
/// parity: PROP-012
#[gtk::test]
fn the_time_played_and_left_make_the_length() {
    let fixture = Fixture::empty();
    let (test, stream) = playing_card(&fixture);
    let media = test
        .window
        .with_quick_preview_controls(PreviewControls::media_controls)
        .expect("the controls");
    let seconds = |clock: &str| {
        let (minutes, seconds) = clock.trim_start_matches('−').split_once(':').expect("m:ss");
        minutes.parse::<i64>().unwrap() * 60 + seconds.parse::<i64>().unwrap()
    };
    for at in [3_400_000, 7_900_000, 12_050_000] {
        stream.seek(at);
        wait_until("the times", || {
            let (played, left) = (media.elapsed.text(), media.remaining.label().unwrap_or_default());
            seconds(&played) >= at / 1_000_000 && left.starts_with('−')
        });
        let (played, left) = (media.elapsed.text(), media.remaining.label().unwrap_or_default());
        assert_eq!(seconds(&played) + seconds(&left), 30, "{played} and {left}");
    }
    assert_eq!(
        media.remaining.tooltip_text().as_deref(),
        Some("Show total length"),
        "its name says what it does"
    );
}

/// Where `widget` starts across the layer.
fn x_on(layer: &impl IsA<gtk::Widget>, widget: &impl IsA<gtk::Widget>) -> i32 {
    let bounds = widget.compute_bounds(layer).expect("laid out");
    #[expect(clippy::cast_possible_truncation, reason = "whole pixels")]
    let x = bounds.x().round() as i32;
    x
}

/// In Fill window a recording's bar has two rows: the position, then
/// Volume, 1:1 and … at the left, ⟲10 ▶ ⟳10 in the middle and ‹ n of m ›
/// at the right, where every kind's bar has them; stepping from a video
/// to a picture leaves ‹ and › where they were (owner, 2026-12-20).
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_media_bar_has_two_rows_and_the_arrows_stay() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    write_picture(&fixture, "Pebble.png", (640, 400));
    fixture.write("Quay notes.txt");
    let (test, _) = playing_card(&fixture);
    let media = || {
        test.window
            .with_quick_preview_controls(PreviewControls::media_controls)
            .expect("the controls")
    };
    let docked = media();
    assert!(!docked.two_rows && !docked.centred, "one row in the card");
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 4);
    let floating = media();
    assert!(floating.two_rows, "the position on a row of its own");
    assert!(floating.centred, "Play and ±10 s in the middle");
    let layer = test.window.quick_preview_layer().expect("the layer");
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    assert!(
        x_on(&layer, &floating.volume) < x_on(&layer, &floating.play)
            && x_on(&layer, &floating.more) < x_on(&layer, &floating.back)
            && x_on(&layer, &floating.forward) < x_on(&layer, &previous),
        "Volume and … at the left, the transport in the middle, ‹ › at the right"
    );
    assert_eq!(
        test.window
            .with_quick_preview_controls(PreviewControls::position_text)
            .as_deref(),
        Some("1 of 3"),
        "the counter stays"
    );
    let arrows = (x_on(&layer, &previous), x_on(&layer, &next));

    // A step to the picture, the pointer on the bar.
    test.window
        .quick_pointer_moved(f64::from(layer.width()) / 2.0, f64::from(layer.height()) - 10.0);
    assert!(press(&test, gdk::Key::Right));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 4);
    assert_eq!(
        (x_on(&layer, &previous), x_on(&layer, &next)),
        arrows,
        "‹ and › stay where they were"
    );
    // And on to a text, whose Wrap lines comes before them too.
    assert!(press(&test, gdk::Key::Right));
    wait_until("the text", || {
        test.window.quick_preview_shows() == Some(Shows::Pane)
    });
    wait_for_frames(&test.window, 4);
    assert_eq!(
        (x_on(&layer, &previous), x_on(&layer, &next)),
        arrows,
        "‹ and › stay for a text"
    );
    assert!(press(&test, gdk::Key::f));
    assert!(!media().two_rows);
}

/// The bar is one toolbar: one Tab stop, ← → Home and End between its
/// buttons, and ← → on a button of it never go to another file; Alt+← →
/// still do (§7).
///
/// parity: PROP-012
#[gtk::test]
fn the_bar_is_one_tab_stop_with_the_arrows_inside() {
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let (test, _) = playing_card(&fixture);
    let stops = || {
        test.window
            .with_quick_preview_controls(PreviewControls::tool_stops)
            .expect("the controls")
    };
    let (buttons, tab_stops) = stops();
    assert!(buttons.len() > 4, "{} buttons", buttons.len());
    assert_eq!(tab_stops.len(), 1, "one Tab stop");
    assert!(buttons.contains(&tab_stops[0]), "one of its buttons");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    let rove = |key: gdk::Key| super::input::press_on(&bar, None, key, gdk::ModifierType::empty());
    assert!(test
        .window
        .with_quick_preview_controls(|controls| controls.focus_tool(&buttons[0]))
        .unwrap_or_default());
    assert!(!press(&test, gdk::Key::Right), "the card leaves → to the bar");
    assert!(rove(gdk::Key::Right));
    assert!(buttons[1].has_focus(), "→ to the next button");
    assert_eq!(stops().1, [buttons[1].clone()], "the Tab stop follows");
    assert!(rove(gdk::Key::End));
    assert!(buttons.last().expect("buttons").has_focus(), "End to the last");
    assert!(rove(gdk::Key::Home));
    assert!(buttons[0].has_focus(), "Home to the first");
    assert!(rove(gdk::Key::Left));
    assert!(buttons[0].has_focus(), "← stays at the first");
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Harbor.ogv"));
    assert!(press_with(&test, gdk::Key::Left, gdk::ModifierType::ALT_MASK));
    assert_eq!(
        test.window.quick_preview_name().as_deref(),
        Some("Alpha.txt"),
        "Alt+← still steps"
    );
}

/// A picture's "…" has Copy picture, which puts the picture shown on the
/// clipboard; other kinds have no such "…".
///
/// parity: PROP-012
#[gtk::test]
fn a_pictures_more_copies_it() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (640, 400));
    fixture.write("Notes.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let more = test
        .window
        .with_quick_preview_controls(PreviewControls::picture_more)
        .flatten()
        .expect("a picture's …");
    let popover = more.popover().expect("its menu");
    let list = crate::test_support::harness::descendants::<gtk::ListBox>(&popover)
        .into_iter()
        .next()
        .expect("its rows");
    let row = list.row_at_index(0).expect("Copy picture");
    list.emit_by_name::<()>("row-activated", &[&row]);
    let copied = std::rc::Rc::new(std::cell::Cell::new(None::<(i32, i32)>));
    let reading = std::rc::Rc::clone(&copied);
    let clipboard = test.window.clipboard();
    glib::spawn_future_local(async move {
        if let Ok(texture) = clipboard.read_texture_future().await {
            reading.set(texture.map(|texture| (texture.width(), texture.height())));
        }
    });
    wait_until("the picture copied", || copied.get().is_some());
    assert_eq!(copied.get(), Some((640, 400)));

    assert!(press(&test, gdk::Key::Right));
    // The picture's bar stays a moment while the text loads (#77).
    wait_until("the text's bar", || {
        test.window.quick_preview_shows() == Some(Shows::Pane)
            && test
                .window
                .with_quick_preview_controls(PreviewControls::picture_more)
                .flatten()
                .is_none()
    });
}

/// Over a playing video in Fill window the pointer hides after 3 s, but
/// never while it rests on a floating bar; a pause, or leaving Fill
/// window, shows it again at once.
///
/// parity: PROP-012
#[gtk::test]
fn the_pointer_hides_over_a_playing_video_and_comes_back() {
    let fixture = Fixture::empty();
    let (test, stream) = playing_card(&fixture);
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 4);
    let layer = test.window.quick_preview_layer().expect("the layer");
    // The real one too, as the card looks for it when its bars first fade.
    let mut real = Pointer::connect();
    let at = on_screen(&mut real, &layer, (0.5, 0.5));
    real.move_to(at.0, at.1);
    let (middle, low) = (
        (f64::from(layer.width()) / 2.0, f64::from(layer.height()) / 2.0),
        (f64::from(layer.width()) / 2.0, f64::from(layer.height()) - 10.0),
    );
    let pointer = |test: &TestWindow| test.window.quick_motion_of_test().expect("the card").1;
    let rest = Duration::from_millis(3400);

    test.window.quick_pointer_moved(middle.0, middle.1);
    assert_eq!(pointer(&test), None, "shown as it moves");
    wait_for(rest);
    assert_eq!(pointer(&test).as_deref(), Some("none"), "hidden after 3 s");
    assert!(press(&test, gdk::Key::k));
    wait_until("paused", || !stream.is_playing());
    assert_eq!(pointer(&test), None, "a pause shows it at once");

    assert!(press(&test, gdk::Key::k));
    wait_until("playing", || stream.is_playing());
    test.window.quick_pointer_moved(middle.0, middle.1);
    wait_for(rest);
    assert_eq!(pointer(&test).as_deref(), Some("none"));
    assert!(press(&test, gdk::Key::f));
    assert_eq!(pointer(&test), None, "out of Fill window at once");

    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 4);
    test.window.quick_pointer_moved(low.0, low.1);
    wait_for(rest);
    assert_eq!(pointer(&test), None, "never while it rests on the controls");
}

/// Fill window's title bar starts pinned and stays; unpinned, it fades and
/// comes back once the pointer rests 300 ms in the top 74 px. The
/// controls come with the pointer in their band and fade after it leaves;
/// pinned, they stay. The pins are kept
/// ([`the_pins_and_the_pages_layout_are_saved_for_every_window`]).
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_bars_show_in_their_bands_and_stay_pinned() {
    let fixture = Fixture::standard();
    fixture.write("Alpha.txt");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_focus_visible(false);
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 3);
    let (header, controls_pin, title_pin) = test.window.quick_preview_chrome().expect("the chrome");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    assert!(title_pin.is_active(), "the title bar starts pinned");
    assert!(!controls_pin.is_active());
    assert!(
        title_pin.is_visible() && controls_pin.is_visible(),
        "a pin on each bar"
    );
    assert_eq!(test.window.rest_quick_controls_now(), (true, true));
    assert!(!header.has_css_class("idle"), "pinned, the title bar stays");

    title_pin.set_active(false);
    test.window.rest_quick_controls_now();
    assert!(header.has_css_class("idle"), "unpinned, it fades");
    let layer = test.window.quick_preview_layer().expect("the layer");
    let middle = f64::from(layer.width()) / 2.0;
    test.window.quick_pointer_moved(middle, 20.0);
    assert!(header.has_css_class("idle"), "not until the pointer rests");
    wait_until("the pointer rests in the top band", || {
        !header.has_css_class("idle")
    });
    test.window
        .quick_pointer_moved(middle, f64::from(layer.height()) / 2.0);
    assert!(!header.has_css_class("idle"), "a while after it leaves");

    test.window
        .quick_pointer_moved(middle, f64::from(layer.height()) - 10.0);
    assert!(!bar.has_css_class("idle"), "the pointer in the controls' band");
    test.window
        .quick_pointer_moved(middle, f64::from(layer.height()) / 2.0);
    assert!(!bar.has_css_class("idle"), "a while after it leaves");
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (true, true),
        "then they fade"
    );
    test.window
        .quick_pointer_moved(middle + 10.0, f64::from(layer.height()) / 2.0);
    assert!(bar.has_css_class("idle"), "a move elsewhere never shows them");

    controls_pin.set_active(true);
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (true, false),
        "pinned, they stay"
    );
    wait_for_frames(&test.window, 2);
    let place = test.window.quick_controls_place().expect("placed");
    let (_, top, _, _) = place;
    assert!(top > 0, "at the bottom, over the preview");

    assert!(press(&test, gdk::Key::Escape));
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    let (_, controls_pin, title_pin) = test.window.quick_preview_chrome().expect("the chrome");
    assert!(
        controls_pin.is_active() && !title_pin.is_active(),
        "the pins are kept"
    );
}

/// The floating controls keep their right end while in use: wider for the
/// next file they grow leftward, never shrinking; left alone they settle
/// centred at their own width (owner, 2026-12-20).
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_controls_keep_their_right_end_while_in_use() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    write_picture(&fixture, "A Pebble.png", (64, 48));
    fixture.write("B Notes.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("A Pebble.png")));
    assert!(press(&test, gdk::Key::f));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 3);
    let layer = test.window.quick_preview_layer().expect("the layer");
    let middle = f64::from(layer.width()) / 2.0;
    let place = || test.window.quick_controls_place().expect("placed");
    let (x, _, width, _) = place();
    let centre = (layer.width() - width) / 2;
    assert!((x - centre).abs() <= 1, "centred at its own width");

    // In use: the pointer in their band, then a step.
    test.window
        .quick_pointer_moved(middle, f64::from(layer.height()) - 10.0);
    assert!(press(&test, gdk::Key::Right));
    wait_until("the text", || {
        test.window.quick_preview_shows() == Some(Shows::Pane)
    });
    wait_for_frames(&test.window, 3);
    let (x_after, _, width_after, _) = place();
    assert_eq!(x_after + width_after, x + width, "the right end stays");
    assert!(width_after >= width, "never narrower");

    test.window
        .quick_pointer_moved(middle, f64::from(layer.height()) / 2.0);
    wait_for(Duration::from_millis(1600));
    wait_for_frames(&test.window, 3);
    let (x_settled, _, width_settled, _) = place();
    assert!(
        (x_settled - (layer.width() - width_settled) / 2).abs() <= 1,
        "left alone, centred again"
    );
}

/// The controls are centred once a file's own come, though the pointer
/// rested in their band while only ‹ n of m › showed: that short bar's
/// right end is not one to keep.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_controls_open_centred_under_the_pointer() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    write_picture(&fixture, "A Pebble.png", (64, 48));
    fixture.write("B Notes.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("A Pebble.png")));
    assert!(press(&test, gdk::Key::f));
    let layer = test.window.quick_preview_layer().expect("the layer");
    let in_band = || {
        test.window
            .quick_pointer_moved(f64::from(layer.width()) / 2.0, f64::from(layer.height()) - 10.0);
    };
    in_band();
    wait_until("the picture", || {
        in_band();
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 3);
    let (x, _, width, _) = test.window.quick_controls_place().expect("placed");
    assert!(width >= 296, "the picture's controls: {width}");
    assert!(
        (x - (layer.width() - width) / 2).abs() <= 1,
        "centred, not at {x}"
    );
}

/// The controls' pin stays on their corner while they glide to another
/// place.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_controls_pin_glides_with_them() {
    let fixture = Fixture::empty();
    let (test, _) = playing_card(&fixture);
    assert!(press(&test, gdk::Key::f));
    let (_, pin, _) = test.window.quick_preview_chrome().expect("the chrome");
    pin.set_active(true);
    wait_for(Duration::from_millis(600));
    let layer = test.window.quick_preview_layer().expect("the layer");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    let apart = || {
        let bar = bar.compute_bounds(&layer).expect("placed");
        let pin = pin.compute_bounds(&layer).expect("placed");
        (pin.x() + pin.width() - bar.x() - bar.width(), pin.y() - bar.y())
    };
    let at_rest = apart();
    let before = test.window.quick_controls_place();
    test.window.set_default_size(900, 700);
    wait_until("moved", || test.window.quick_controls_place() != before);
    for _ in 0..20 {
        wait_for_frames(&test.window, 1);
        let now = apart();
        assert!(
            (now.0 - at_rest.0).abs() <= 1.0 && (now.1 - at_rest.1).abs() <= 1.0,
            "{now:?} while it glides, {at_rest:?} at rest"
        );
    }
}

/// The three pins, Two pages and Fit page are saved: a window open beside
/// this one follows them, and so does one opened later, as after a
/// restart (owner, "the values should be remembered").
///
/// parity: PROP-012
#[gtk::test]
fn the_pins_and_the_pages_layout_are_saved_for_every_window() {
    let fixture = Fixture::standard();
    fixture.write("Alpha.txt");
    let first = TestWindow::open(&fixture.uri());
    let beside = first.open_beside(&fixture.uri());
    let state = |test: &TestWindow| {
        let (_, controls, title) = test.window.quick_preview_chrome().expect("the chrome");
        let filmstrip = test.window.quick_filmstrip().expect("the filmstrip").pin.clone();
        let layout = test
            .window
            .with_quick_preview_controls(PreviewControls::page_layout)
            .expect("the controls");
        (
            [&controls, &title, &filmstrip].map(ToggleButtonExt::is_active),
            layout,
        )
    };
    assert_eq!(state(&first), ([false, true, false], (false, false)));

    let (_, controls_pin, title_pin) = first.window.quick_preview_chrome().expect("the chrome");
    controls_pin.set_active(true);
    title_pin.set_active(false);
    first
        .window
        .quick_filmstrip()
        .expect("the filmstrip")
        .pin
        .set_active(true);
    let (_, _, _, two_pages) = first
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    two_pages.set_active(true);

    let left = ([true, false, true], (true, false));
    wait_until("the window beside to follow", || state(&beside) == left);
    assert_eq!(state(&first), left);
    let stored = ox_core::settings::Settings::open(first.settings_directory());
    let options = stored.data().preferences.quick_preview_options;
    assert!(options.controls_pinned && options.filmstrip_pinned && options.two_pages);
    assert!(!options.title_bar_pinned && !options.fit_page);
    let later = first.open_beside(&fixture.uri());
    assert_eq!(state(&later), left, "and a window opened later");

    // Pressed twice before the first choice is saved, the second stays.
    controls_pin.set_active(false);
    controls_pin.set_active(true);
    controls_pin.set_active(false);
    let left = ([false, false, true], (true, false));
    wait_until("the last choice saved", || state(&later) == left);
    wait_for_frames(&first.window, 3);
    assert_eq!(state(&first), left);
}

/// With no controls of the file's own, here for an unknown file, Fill window's bar
/// is as wide as ‹ n of m ›, with the same room at both ends; a kind with
/// controls keeps its least width.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_bar_fits_the_counter_alone() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("A Stops.bin"), b"\x00\x01").expect("a file");
    write_picture(&fixture, "B Pebble.png", (64, 48));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("A Stops.bin")));
    assert!(press(&test, gdk::Key::f));
    wait_until("its icon", || {
        test.window.quick_preview_shows() == Some(Shows::Icon)
    });
    wait_for_frames(&test.window, 3);
    let place = || test.window.quick_controls_place().expect("placed");
    let (bar, (previous, next)) = test
        .window
        .with_quick_preview_controls(|controls| (controls.widget().clone(), controls.step_buttons()))
        .expect("the controls");
    let room = || {
        let left = previous.compute_bounds(&bar).expect("laid out").x();
        let end = next.compute_bounds(&bar).expect("laid out");
        #[expect(clippy::cast_precision_loss, reason = "a width on the screen")]
        let right = bar.width() as f32 - end.x() - end.width();
        (left, right)
    };
    let (left, right) = room();
    assert!((left - right).abs() < 1.0, "{left} before ‹, {right} after ›");
    let (x, _, width, _) = place();
    let layer = test.window.quick_preview_layer().expect("the layer");
    assert!((x - (layer.width() - width) / 2).abs() <= 1, "centred");
    assert!(width < 296, "{width}");

    assert!(press(&test, gdk::Key::Right));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 3);
    let (wide_x, _, wide, _) = place();
    assert!(wide >= 296, "{wide}");
    assert_eq!(wide_x + wide, x + width, "the arrows stay after a step");
}

/// With reduced motion the card fills the window at once, with no glide.
///
/// parity: PROP-012
#[gtk::test]
fn reduced_motion_fills_the_window_at_once() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    wait_for_frames(&test.window, 2);
    let layer = test.window.quick_preview_layer().expect("the layer");
    let card = layer.card().expect("the card");
    assert!(press(&test, gdk::Key::f));
    assert!(
        !layer.glides(),
        "no glide (animations on: {})",
        layer.settings().is_gtk_enable_animations()
    );
    wait_until("edge to edge", || {
        (card.width(), card.height()) == (layer.width(), layer.height())
    });
    assert!(press(&test, gdk::Key::f));
    assert!(!layer.glides(), "none back either");
}

/// With reduced motion the floating controls move and resize at once,
/// with no glide.
///
/// parity: PROP-012
#[gtk::test]
fn reduced_motion_places_the_floating_controls_at_once() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    let (test, _) = playing_card(&fixture);
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 4);
    let before = test.window.quick_controls_place().expect("placed");
    // A narrower window moves them to its middle.
    test.window.set_default_size(900, 700);
    wait_until("moved", || test.window.quick_controls_place() != Some(before));
    for _ in 0..3 {
        wait_for_frames(&test.window, 1);
        let (glides, _) = test.window.quick_motion_of_test().expect("the card");
        assert!(!glides, "no glide");
    }
}

/// The popups of the bar, the zoom level, Volume and "…", open upward,
/// over the preview, in the card and in Fill window: under the bar they
/// would leave the window.
///
/// parity: PROP-012
#[gtk::test]
fn the_bars_popups_open_upward() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Alpha.png", (900, 600));
    let (test, _) = playing_card(&fixture);
    let opens_upward = |context: &str| {
        let bar = test
            .window
            .with_quick_preview_controls(|controls| controls.widget().clone())
            .expect("the controls");
        let buttons: Vec<gtk::MenuButton> = descendants(&bar);
        let mut opened = 0;
        for button in buttons.into_iter().filter(WidgetExt::is_mapped) {
            assert_eq!(button.direction(), gtk::ArrowType::Up, "{context}");
            let popup = button.popover().expect("its popup");
            assert_eq!(popup.position(), gtk::PositionType::Top, "{context}");
            button.popup();
            wait_until("it opens", || popup.is_mapped());
            button.popdown();
            wait_until("it closes", || !popup.is_mapped());
            opened += 1;
        }
        assert_eq!(opened, 2, "{context}");
    };
    opens_upward("Volume and … of a video");
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 3);
    opens_upward("the same in Fill window");
    assert!(press(&test, gdk::Key::f));
    assert!(test.window.open_quick_preview(test.position_of("Alpha.png")));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 3);
    opens_upward("the zoom level and … of a picture");
}

/// A line parts a document's ˄ [n] of m ˅ from its zoom, and only while
/// they show: none before a picture's or a text's zoom, nor before a
/// document's while its pages are not known yet.
///
/// parity: PROP-012
#[gtk::test]
fn a_line_parts_the_page_field_from_the_zoom_only_while_it_shows() {
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    write_picture(&fixture, "Alpha.png", (900, 600));
    fixture.write("Bravo.txt");
    crate::test_support::pdfs::write(&fixture.path("Charlie.pdf"), &[(200, 40, 40); 3]);
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    // The line before Zoom out, which comes before the level.
    let (level, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::level_and_fit)
        .expect("the controls");
    let line = level
        .ancestor(gtk::MenuButton::static_type())
        .and_then(|level| level.prev_sibling())
        .and_then(|zoom_out| zoom_out.prev_sibling())
        .and_downcast::<gtk::Separator>()
        .expect("the zoom's line");
    let zoom_shows = || {
        test.window
            .with_quick_preview_controls(PreviewControls::shows_zoom)
            .unwrap_or(false)
    };
    let (_, entry, _, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    // Each after a document whose page field showed.
    for name in ["Alpha.png", "Bravo.txt", "Charlie.pdf"] {
        assert!(test.window.open_quick_preview(test.position_of("Charlie.pdf")));
        assert!(!line.is_visible(), "the pages not known yet");
        wait_until("the page field", || line.is_mapped());
        assert!(entry.is_mapped(), "with the field");
        if name != "Charlie.pdf" {
            assert!(test.window.open_quick_preview(test.position_of(name)));
            wait_until(&format!("the zoom of {name}"), zoom_shows);
            wait_for_frames(&test.window, 3);
            assert!(!line.is_visible(), "{name}");
        }
    }
}

/// A line parts "‹ n of m ›" from what stands to its left in every bar,
/// and none stands alone at the bar's start (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn a_line_stands_before_the_position_in_every_bar() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Alpha.png", (900, 600));
    fixture.write("Bravo.txt");
    fs::create_dir(fixture.path("Folder")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let line_before = |test: &TestWindow| {
        let (previous, _) = test
            .window
            .with_quick_preview_controls(PreviewControls::step_buttons)
            .expect("the controls");
        previous
            .prev_sibling()
            .is_some_and(|line| line.is::<gtk::Separator>() && line.is_mapped())
    };
    for (name, line) in [("Alpha.png", true), ("Bravo.txt", true), ("Folder", false)] {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        let right = || line_before(&test) == line;
        wait_until(&format!("the bar of {name}"), right);
        assert!(press(&test, gdk::Key::f));
        wait_for_frames(&test.window, 3);
        assert_eq!(line_before(&test), line, "{name} in Fill window");
        assert!(press(&test, gdk::Key::f));
    }
}

/// A document's bar: ˄ [n] of m ˅ and Page Up and Page Down go through its
/// pages; Two pages lays them side by side, 1-2, 3-4, and the keys go two
/// at a time; Ctrl+0 at the fitted size turns Fit width into Fit page,
/// which fits the pages' height. Both hold for the next document (owner,
/// 2026-12-20).
///
/// parity: PROP-012
#[gtk::test]
fn a_documents_pages_step_lie_two_side_by_side_and_fit_the_page() {
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    let colours = [(200, 40, 40), (40, 200, 40), (40, 40, 200), (200, 200, 40)];
    crate::test_support::pdfs::write(&fixture.path("A Report.pdf"), &colours);
    crate::test_support::pdfs::write(&fixture.path("B Minutes.pdf"), &colours);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("A Report.pdf")));
    assert_eq!(tools(&test), Tools::Document);
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_until("the pages", || pane.preview_page_count() == 4);
    let page = || {
        test.window
            .with_quick_preview_controls(PreviewControls::page_text)
            .expect("the controls")
    };
    wait_until("page 1", || page() == "1 of 4");
    let (up, entry, down, two_pages) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    assert!(!up.is_sensitive(), "no page before the first");
    down.emit_clicked();
    wait_until("˅ to page 2", || page() == "2 of 4");
    assert!(press(&test, gdk::Key::Page_Down));
    wait_until("Page Down to page 3", || page() == "3 of 4");
    assert!(press(&test, gdk::Key::Page_Up));
    wait_until("Page Up to page 2", || page() == "2 of 4");
    entry.set_text("4");
    entry.emit_activate();
    wait_until("the field to page 4", || page() == "4 of 4");

    two_pages.set_active(true);
    wait_for_frames(&test.window, 3);
    let top = |index| pane.preview_page_top(index).expect("laid out");
    wait_until("1-2 side by side", || (top(0) - top(1)).abs() < 1.0);
    assert!(top(2) > top(0), "3-4 under them");
    assert!(press(&test, gdk::Key::Home));
    assert!(press(&test, gdk::Key::Page_Down));
    wait_until("two at a time", || page() == "3+4 of 4");
    assert!(!down.is_sensitive(), "˅ is off on the last pair");
    assert!(up.is_sensitive());

    let level = || {
        test.window
            .with_quick_preview_controls(|controls| controls.level_and_fit().0.label().to_string())
            .unwrap_or_default()
    };
    assert_eq!(level(), "Fit width");
    let wide = pane.pages_width();
    assert!(press_with(&test, gdk::Key::_0, gdk::ModifierType::CONTROL_MASK));
    assert_eq!(level(), "Fit page", "Ctrl+0 turns the fit");
    wait_until("the pages fit their height", || pane.pages_width() < wide);

    assert!(press(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("B Minutes.pdf"));
    wait_until("the next document's pages", || pane.preview_page_count() == 4);
    assert_eq!(level(), "Fit page", "Fit page holds");
    assert!(two_pages.is_active(), "and Two pages");
    wait_until("side by side", || (top(0) - top(1)).abs() < 1.0);
}

/// Pure Windows mode keeps Quick preview's own bar, as the owner keeps
/// Quick preview (ui-spec §1.2, rule 2), without its zoom, which Windows'
/// previews lack; ‹ and › name the files they go to.
///
/// parity: PROP-012
#[gtk::test]
fn pure_windows_mode_keeps_the_bar_without_its_zoom() {
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let (test, _) = playing_card(&fixture);
    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    let media = test
        .window
        .with_quick_preview_controls(PreviewControls::media_controls)
        .expect("the controls");
    assert!(
        media.play.is_visible() && media.volume.is_visible(),
        "the bar stays"
    );
    assert!(
        !test
            .window
            .with_quick_preview_controls(PreviewControls::shows_zoom)
            .unwrap_or(true),
        "no zoom"
    );
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    assert_eq!(
        previous.tooltip_text().as_deref(),
        Some("Previous: Alpha.txt (←)")
    );
    assert_eq!(
        next.tooltip_text().as_deref(),
        Some("Next (→)"),
        "none after the last"
    );
}

/// With `OX_NATIVE_CAPTURE_DIR` set, saves the bar light and dark: a
/// video's, docked in a wide and a narrow window and floating in Fill
/// window with its pins; a picture's and a document's, docked.
#[gtk::test]
fn the_bar_is_captured_light_and_dark() {
    use crate::test_support::harness::capture_in_both_themes;
    if std::env::var_os("OX_NATIVE_CAPTURE_DIR").is_none() {
        return;
    }
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1600, 1000));
    let pdfs = crate::thumbnails::documents::UsedPdfSandbox::new();
    if pdfs.is_some() {
        let colours = [(200, 40, 40), (40, 200, 40), (40, 40, 200)];
        crate::test_support::pdfs::write(&fixture.path("Minutes.pdf"), &colours);
    }
    let (test, stream) = playing_card(&fixture);
    stream.pause();
    for (width, name) in [(1200, "wide"), (700, "narrow")] {
        test.window.set_default_size(width, 760);
        wait_for_frames(&test.window, 4);
        capture_in_both_themes(&test.window, &format!("bar-video-{name}"));
    }
    test.window.set_default_size(1200, 760);
    wait_for_frames(&test.window, 4);
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 4);
    test.window.quick_pointer_moved(600.0, 700.0);
    wait_for(Duration::from_millis(400));
    capture_in_both_themes(&test.window, "bar-video-fill");
    assert!(press(&test, gdk::Key::f));

    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    capture_in_both_themes(&test.window, "bar-picture-wide");
    if pdfs.is_some() {
        assert!(test.window.open_quick_preview(test.position_of("Minutes.pdf")));
        let pane = test.window.quick_preview_pane().expect("the pages");
        wait_until("the pages", || pane.preview_page_count() == 3);
        capture_in_both_themes(&test.window, "bar-pages-wide");
        test.window.set_default_size(700, 760);
        wait_for_frames(&test.window, 4);
        capture_in_both_themes(&test.window, "bar-pages-narrow");
    }
}

/// Skipping adds up, also while paused, by ↑ and ↓, J and L, and the ±10 s
/// buttons: the time shown, the position and the picture are at the moment
/// asked for at once, no further than the start and the end, and playing
/// goes on from there; at its end a recording skips back still paused.
///
/// parity: PROP-012
#[gtk::test]
fn skipping_adds_up_while_paused() {
    let fixture = Fixture::empty();
    super::preview_player::write_colours(&fixture.path("Colours.ogv"));
    std::fs::write(fixture.path("Song.wav"), super::filmstrip::silence(40)).unwrap();
    let mut wrong = Vec::new();
    for name in ["Colours.ogv", "Song.wav"] {
        let (test, stream) = playing(&fixture, name);
        let mut pointer = Pointer::connect();
        let over = on_screen(&mut pointer, &test.window, (0.5, 0.4));
        pointer.move_to(over.0, over.1);
        let media = test
            .window
            .with_quick_preview_controls(PreviewControls::media_controls)
            .expect("the controls");
        let mut at = |what: &str, seconds: u32| {
            wait_for(Duration::from_millis(700));
            let time = format!("0:{seconds:02}");
            let (slider, picture) = (media.position.value(), colour(&stream));
            let colours = ["red", "green", "blue", "white", "white"];
            let wanted = colours[seconds as usize / 10];
            if media.elapsed.text() != time
                || (slider - f64::from(seconds)).abs() > 0.5
                || (name == "Colours.ogv" && picture != wanted)
            {
                wrong.push(format!(
                    "{name}, {what}: {time} {wanted}, not {} {slider} {picture}",
                    media.elapsed.text()
                ));
            }
        };
        let mut tap = |key: gdk::Key, times: u32| {
            for _ in 0..times {
                pointer.tap_key(key);
            }
        };
        // Playing too, however fast the keys come; it may land a little
        // before, on a whole picture.
        let pressed = std::time::Instant::now();
        tap(gdk::Key::Up, 2);
        wait_until("20 seconds on", || stream.timestamp() >= 15_000_000);
        wait_for(Duration::from_millis(500));
        assert!(stream.timestamp() >= 15_000_000, "{name}: it stays there");
        assert!(pressed.elapsed().as_secs() < 4, "{name}: not by playing there");

        tap(gdk::Key::k, 1);
        wait_until("paused", || !stream.is_playing());
        tap(gdk::Key::Down, 3);
        at("↓ to the start", 0);
        tap(gdk::Key::Up, 3);
        at("↑ three times", 30);
        tap(gdk::Key::Down, 1);
        at("↓", 20);
        tap(gdk::Key::j, 1);
        at("J", 10);
        tap(gdk::Key::l, 2);
        at("L twice", 30);
        media.back.emit_clicked();
        media.back.emit_clicked();
        at("−10 s twice", 10);
        media.forward.emit_clicked();
        at("+10 s", 20);
        media.position.set_value(40.0);
        at("the position to the end", 40);
        tap(gdk::Key::Down, 5);
        at("↓ past the start", 0);
        tap(gdk::Key::Up, 6);
        at("↑ past the end", 40);
        tap(gdk::Key::Down, 1);
        at("↓ from the end", 30);

        tap(gdk::Key::k, 1);
        wait_until("it plays on", || stream.timestamp() > 31_000_000);
        assert!(stream.timestamp() < 33_000_000, "{name}: from there");
        tap(gdk::Key::Up, 1);
        wait_until("its end", || !stream.is_playing());
        // It ended up to a frame before its length.
        let end = stream.timestamp();
        tap(gdk::Key::Down, 2);
        wait_for(Duration::from_millis(700));
        assert_eq!(
            stream.timestamp(),
            end - 20_000_000,
            "{name}: ↓ twice after its end"
        );
        assert!(!stream.is_playing());
        assert!(press(&test, gdk::Key::Escape));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The colour in the middle of the frame `stream` shows.
fn colour(stream: &gtk::MediaStream) -> &'static str {
    let Ok(frame) = stream.current_image().downcast::<gdk::Texture>() else {
        return "none";
    };
    let side = |side: i32| usize::try_from(side).expect("a size");
    let (stride, height) = (side(frame.width()) * 4, side(frame.height()));
    let mut pixels = vec![0; stride * height];
    frame.download(&mut pixels, stride);
    let middle = stride * (height / 2) + stride / 8 * 4;
    // B8G8R8A8, as gdk_texture_download writes on a little-endian machine.
    let bright = |channel: usize| pixels[middle + channel] > 127;
    match (bright(2), bright(1), bright(0)) {
        (true, true, true) => "white",
        (true, _, _) => "red",
        (_, true, _) => "green",
        (_, _, true) => "blue",
        _ => "dark",
    }
}

/// The page field takes Ctrl+A, Ctrl+C, Ctrl+X and Ctrl+V as any text
/// field, with the real keyboard; the file in the list stays out of it.
///
/// parity: PROP-012
#[gtk::test]
fn the_page_field_copies_cuts_and_pastes() {
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    let colours = [(200, 40, 40), (40, 200, 40), (40, 40, 200)];
    crate::test_support::pdfs::write(&fixture.path("Report.pdf"), &colours);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(0));
    let pane = test.window.quick_preview_pane().expect("the pages");
    wait_until("the pages", || pane.preview_page_count() == 3);
    wait_for_frames(&test.window, 6);
    let (_, entry, _, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::page_controls)
        .expect("the controls");
    let mut pointer = Pointer::connect();
    let at = on_screen(&mut pointer, &entry, (0.5, 0.5));
    pointer.move_to(at.0, at.1);
    pointer.tap(Button::Primary);
    wait_until("the keyboard in the field", || {
        GtkWindowExt::focus(&test.window).is_some_and(|focus| focus.is_ancestor(&entry))
    });
    let mut control = |key: gdk::Key| {
        pointer.hold_key(gdk::Key::Control_L);
        pointer.tap_key(key);
        pointer.let_go_key(gdk::Key::Control_L);
        wait_for(Duration::from_millis(150));
    };
    entry.set_text("23");
    test.window.clipboard().set_text("before");
    let mut seen = Vec::new();
    control(gdk::Key::a);
    seen.push(format!("a {:?}", entry.selection_bounds()));
    control(gdk::Key::c);
    seen.push(format!("c {}", copied_text(&test)));
    test.window.clipboard().set_text("before");
    control(gdk::Key::x);
    seen.push(format!("x {} [{}]", copied_text(&test), entry.text()));
    test.window.clipboard().set_text("3");
    control(gdk::Key::v);
    seen.push(format!("v [{}]", entry.text()));
    assert_eq!(seen, ["a Some((0, 2))", "c 23", "x 23 []", "v [3]"]);
    assert_eq!(test.names(), ["Report.pdf"], "no file was pasted");
    assert!(test.window.shows_quick_preview());
    pointer.tap_key(gdk::Key::Return);
    wait_until("page 3", || {
        test.window
            .with_quick_preview_controls(PreviewControls::page_text)
            .is_some_and(|text| text == "3 of 3")
    });
}

/// The page field says the page and "of m" each time a document shows: a
/// PDF closed with Space, Esc or Close and opened again, stepped away from
/// and back to, and one after another of the same size, with one page and
/// with several, in the card and in Fill window.
///
/// parity: PROP-012
#[gtk::test]
fn the_page_field_is_filled_in_each_time_a_document_shows() {
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    let colours = [(200, 40, 40), (40, 200, 40), (40, 40, 200)];
    crate::test_support::pdfs::write(&fixture.path("A Leaflet.pdf"), &colours[..1]);
    crate::test_support::pdfs::write(&fixture.path("B Notice.pdf"), &colours[..1]);
    crate::test_support::pdfs::write(&fixture.path("C Report.pdf"), &colours);
    let test = TestWindow::open(&fixture.uri());
    let mut wrong = Vec::new();
    let mut check = |position: u32, context: &str| {
        let pages = if position == 2 { 3 } else { 1 };
        let pane = test.window.quick_preview_pane().expect("the pages");
        wait_until(context, || {
            pane.document_page().is_some_and(|(_, count)| count == pages)
        });
        wait_for(Duration::from_millis(200));
        let text = test
            .window
            .with_quick_preview_controls(|controls| {
                let (_, entry, _, _) = controls.page_controls();
                format!("{}, {}", entry.text(), controls.page_text())
            })
            .expect("the controls");
        if text != format!("1, 1 of {pages}") {
            wrong.push(format!("{context}, file {position}: {text:?}"));
        }
    };
    for fills in [false, true] {
        for position in [0, 2] {
            for closing in ["first", "Space", "Escape", "Close"] {
                assert!(test.window.open_quick_preview(position));
                let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
                fill.set_active(fills);
                check(position, &format!("again after {closing}, Fill window: {fills}"));
                match closing {
                    "first" => assert!(press(&test, gdk::Key::space)),
                    "Space" => assert!(press(&test, gdk::Key::Escape)),
                    _ => test.window.close_quick_preview(),
                }
                assert!(!test.window.shows_quick_preview());
            }
        }
        assert!(test.window.open_quick_preview(0));
        check(0, "opened");
        for (key, position) in [
            (gdk::Key::Right, 1),
            (gdk::Key::Right, 2),
            (gdk::Key::Left, 1),
            (gdk::Key::Left, 0),
        ] {
            assert!(press(&test, key));
            check(position, &format!("stepped to, Fill window: {fills}"));
        }
        test.window.close_quick_preview();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// After a click on a recording's position, or on its volume, ← and → go
/// to another file and ↑ and ↓ skip 10 seconds, as anywhere in the card;
/// reached with Tab the position keeps the arrows and seeks. A video and a
/// song, in the card and in Fill window, with the real pointer and keys
/// (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn a_clicked_slider_leaves_the_arrows_to_the_card() {
    let fixture = Fixture::empty();
    let test = super::filmstrip::kinds_window(&fixture);
    let mut pointer = Pointer::connect();
    let mut wrong = Vec::new();
    let name = || test.window.quick_preview_name().unwrap_or_default();
    for fills in [false, true] {
        for (file, next) in [("D Ferry.ogv", "E Song.wav"), ("E Song.wav", "F Pier.png")] {
            for on in ["position", "volume", "Tab"] {
                let context = format!("{file}, {on}, Fill window {fills}");
                assert!(test.window.open_quick_preview(test.position_of(file)));
                let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
                fill.set_active(fills);
                wait_until(&context, || {
                    test.window
                        .quick_preview_player_of_test()
                        .is_some_and(|(player, _)| player.is_seekable() && player.is_playing())
                });
                let (player, _) = test.window.quick_preview_player_of_test().expect("the player");
                assert!(press(&test, gdk::Key::k));
                wait_until("paused", || !player.is_playing());
                wait_for(Duration::from_millis(500));
                let media = test
                    .window
                    .with_quick_preview_controls(PreviewControls::media_controls)
                    .expect("the controls");
                let mut click = |widget: &gtk::Widget, x: f64| {
                    let at = on_screen(&mut pointer, widget, (x, 0.5));
                    pointer.move_to(at.0, at.1);
                    wait_for(Duration::from_millis(100));
                    pointer.tap(Button::Primary);
                    wait_for(Duration::from_millis(400));
                };
                let seconds = || player.timestamp() / 1_000_000;
                match on {
                    "position" => click(media.position.upcast_ref(), 0.4),
                    "volume" => {
                        click(media.volume.upcast_ref(), 0.5);
                        click(media.volume_slider.upcast_ref(), 0.5);
                    }
                    _ => {
                        for _ in 0..30 {
                            if media.position.is_focus() {
                                break;
                            }
                            pointer.tap_key(gdk::Key::Tab);
                            wait_for(Duration::from_millis(30));
                        }
                        assert!(media.position.is_focus(), "{context}: Tab reaches it");
                    }
                }
                let (volume, before) = (player.volume(), seconds());
                pointer.tap_key(gdk::Key::Up);
                wait_for(Duration::from_millis(300));
                let step = if on == "Tab" { 5 } else { 10 };
                if (seconds() - before - step).abs() > 1 {
                    wrong.push(format!("{context}: ↑ {before} to {}", seconds()));
                }
                pointer.tap_key(gdk::Key::Right);
                wait_for(Duration::from_millis(300));
                let wanted = if on == "Tab" { file } else { next };
                if name() != wanted {
                    wrong.push(format!("{context}: → {}", name()));
                }
                if (player.volume() - volume).abs() > 0.001 {
                    wrong.push(format!("{context}: the volume moved"));
                }
                if media.volume.is_active() {
                    wrong.push(format!("{context}: the volume stays open"));
                }
                test.window.close_quick_preview();
                wait_for(Duration::from_millis(200));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
