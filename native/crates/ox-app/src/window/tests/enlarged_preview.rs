// SPDX-License-Identifier: AGPL-3.0-only
//! The enlarged preview (#40): the Preview and Details panes' preview opens
//! in Quick preview by its Expand button, which Settings' "Show an enlarge
//! button on previews in the panes" shows; the card's header, Fill window,
//! Details strip, controls and keys; and Pure Windows mode, which turns the
//! pane's way in off. Every file is a fictional one the test writes.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::gdk;
use gtk::prelude::*;

use super::geometry::laid_out_with_details_pane;
use super::preview_zoom::{preview_window, same, write_picture};
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::details_pane::DetailsPane;
use crate::window::preview_controls::{face_of, PreviewControls};
use crate::window::quick_preview::{Shows, READ_LATER};

/// The card's items are read a second later while this lives, so what
/// shows meanwhile can be seen.
pub(super) struct LaterReads;

impl LaterReads {
    pub(super) fn new() -> Self {
        Self::by(std::time::Duration::from_secs(1))
    }

    /// Reads them `later`.
    pub(super) fn by(later: std::time::Duration) -> Self {
        READ_LATER.set(later);
        Self
    }
}

impl Drop for LaterReads {
    fn drop(&mut self) {
        READ_LATER.set(std::time::Duration::ZERO);
    }
}

/// Presses `key` with `modifiers` on the quick preview, as its own key
/// handling takes it; whether it took it.
pub(super) fn press_with(test: &TestWindow, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let layer = test.window.quick_preview_layer().expect("installed");
    super::input::press_on(&layer, None, key, modifiers)
}

/// Presses `key` on the quick preview.
pub(super) fn press(test: &TestWindow, key: gdk::Key) -> bool {
    press_with(test, key, gdk::ModifierType::empty())
}

/// The pane's picture of the file selected, once it shows.
fn pane_picture(pane: &DetailsPane) -> gtk::Picture {
    wait_until("the pane's picture", || pane.preview_picture_size().is_some());
    descendants::<gtk::Picture>(pane)
        .into_iter()
        .find(|picture| picture.has_css_class("preview-picture") && picture.is_mapped())
        .expect("the Preview pane's picture")
}

/// The screen point at `fraction` of `widget`'s width and height.
pub(super) fn on_screen(
    pointer: &mut Pointer,
    widget: &impl IsA<gtk::Widget>,
    fraction: (f64, f64),
) -> (i32, i32) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let point = (
        f64::from(widget.width()) * fraction.0,
        f64::from(widget.height()) * fraction.1,
    );
    screen_point(pointer, widget, point, (720, 500))
}

/// Taps the primary button at `point` on the screen.
pub(super) fn click_at(pointer: &mut Pointer, point: (i32, i32)) {
    pointer.move_to(point.0, point.1);
    wait_for(std::time::Duration::from_millis(50));
    pointer.tap(Button::Primary);
}

/// Opens the enlarged preview of the file the pane shows, by its Expand
/// button, as a click on it does, the keyboard on it: in a pill, the last
/// of its buttons, End from its Tab stop (§7); the button.
pub(super) fn expand(test: &TestWindow) -> gtk::Button {
    let pane = test.window.details_pane();
    let button = pane.expand_button().expect("the Expand button");
    match pane.shown_pill() {
        Some(pill) => {
            assert!(pill.stops.1[0].grab_focus());
            super::input::press_on(&pill.corner, None, gdk::Key::End, gdk::ModifierType::empty());
        }
        None => {
            button.grab_focus();
        }
    }
    assert!(button.has_focus(), "the keyboard on Expand");
    button.emit_clicked();
    assert!(
        test.window.shows_quick_preview(),
        "the button enlarges the preview"
    );
    button
}

/// The Preview pane's preview has an Expand button in its corner, named
/// and with a tooltip, in the Tab order: it opens Quick preview on the file
/// the pane shows, with the keyboard on the preview, and Esc closes it and
/// gives the keyboard back to the button.
///
/// parity: PROP-012
#[gtk::test]
fn the_expand_button_enlarges_the_preview_and_has_the_keyboard_again_after() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    let test = preview_window(&fixture);
    test.select_named("Harbor.png");
    let pane = test.window.details_pane();
    pane_picture(pane);
    let button = pane.expand_button().expect("the Expand button");
    assert_eq!(
        button.tooltip_text().as_deref(),
        Some("Open enlarged preview (Space)")
    );
    // In a pill, its arrows reach it from the pill's one Tab stop (§7).
    let reached = pane
        .shown_pill()
        .is_some_and(|pill| pill.stops.0.contains(&button) && pill.stops.1.len() == 1);
    assert!(
        button.can_focus() && (button.is_focusable() || reached),
        "in the Tab order"
    );
    // Mapped with the pill, the button is given its size on the next
    // frame.
    wait_until("the Expand button laid out", || button.width() > 0);
    assert!(
        button.width() >= 24 && button.height() >= 24,
        "a target of 24 pixels"
    );

    let button = expand(&test);

    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Harbor.png"));
    let body = test.window.quick_preview_body().expect("the body");
    assert!(body.has_focus(), "the preview has the keyboard");
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let layer = test.window.quick_preview_layer().expect("the layer");
    assert_eq!(
        layer.accessible_role(),
        gtk::AccessibleRole::Dialog,
        "a dialog, named by the file"
    );

    assert!(press(&test, gdk::Key::Escape));

    assert!(!test.window.shows_quick_preview(), "Esc closes it");
    wait_until("the keyboard back on the button", || button.has_focus());
    assert_eq!(test.selected_names(), ["Harbor.png"]);
}

/// A click or a double-click on the pane's preview opens nothing, and the
/// pointer over it is no magnifier: the button alone enlarges it (owner,
/// 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn a_click_on_the_panes_preview_opens_nothing() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    std::fs::write(fixture.path("Notes 3.txt"), "Synthetic test data, line one\n").unwrap();
    let test = preview_window(&fixture);
    let mut pointer = Pointer::connect();
    let pane = test.window.details_pane();
    for name in ["Harbor.png", "Notes 3.txt"] {
        test.select_named(name);
        let shown: gtk::Widget = if name == "Harbor.png" {
            pane_picture(pane).upcast()
        } else {
            wait_until("the text", || pane.preview_text().is_some());
            pane.preview_text_view().upcast()
        };
        wait_for_frames(&test.window, 2);
        let spot = on_screen(&mut pointer, &shown, (0.3, 0.2));
        click_at(&mut pointer, spot);
        wait_for(std::time::Duration::from_millis(600));
        pointer.double_tap(Button::Primary);
        wait_for(std::time::Duration::from_millis(600));
        assert!(!test.window.shows_quick_preview(), "{name}");
        let cursors = std::iter::successors(Some(shown), WidgetExt::parent)
            .filter_map(|widget| widget.cursor())
            .filter_map(|cursor| cursor.name());
        assert!(cursors.into_iter().all(|name| name != "zoom-in"), "{name}");
        assert!(pane.expand_button().is_some(), "{name} has the button");
    }
}

/// Enlarged from the Details pane's preview or the Preview pane's page, a
/// picture shows the pane's own decode in the card at once, then the
/// larger one. Opened by the button, not a real click, which runs the main
/// loop long enough for the larger one to come first.
///
/// parity: PROP-012
#[gtk::test]
fn the_panes_decode_shows_at_once_in_the_card_from_either_pane() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    write_picture(&fixture, "Pier.png", (1000, 1600));
    let test = laid_out_with_details_pane(&fixture.uri());
    let pane = test.window.details_pane();
    for preview_pane in [false, true] {
        if preview_pane {
            test.activate("preview-pane", None);
            wait_for_frames(&test.window, 2);
        }
        for (name, size, wide) in [
            ("Harbor.png", "1200 x 800", true),
            ("Pier.png", "1000 x 1600", false),
        ] {
            let context = format!("{name}, Preview pane: {preview_pane}");
            test.select_named(name);
            let decode = || {
                pane.zoom()
                    .shown_texture()
                    .filter(|picture| (picture.width() > picture.height()) == wide)
            };
            wait_until("the pane's picture", || decode().is_some());
            let seen = decode().expect("the pane's decode");

            expand(&test);

            assert_eq!(
                test.window.quick_preview_shows(),
                Some(Shows::Picture),
                "{context}"
            );
            assert_eq!(
                test.window.quick_preview_texture().as_ref(),
                Some(&seen),
                "{context}"
            );
            wait_until("the larger picture", || {
                test.window.quick_preview_subtitle().contains(size)
            });
            let larger = test.window.quick_preview_texture().expect("the larger one");
            assert!(larger.width() > seen.width(), "{context}");
            assert!(press(&test, gdk::Key::Escape));
        }
    }
}

/// The words of the card's zoom level and of the button beside it.
fn level_and_fit(test: &TestWindow) -> (String, String) {
    let (level, fit) = test
        .window
        .with_quick_preview_controls(PreviewControls::level_and_fit)
        .expect("the controls");
    (level.label().to_string(), face_of(&fit))
}

/// While only the pane's decode shows, enlarged from either pane, it is
/// drawn as large as the larger one will be and the level says the same;
/// Ctrl+0 then leaves the larger one fitted too, and at no moment is the
/// picture said to be at 100%.
///
/// parity: PROP-012, VIEW-078
#[gtk::test]
fn the_panes_decode_is_laid_out_as_the_larger_one() {
    let _later = LaterReads::new();
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (4800, 3200));
    let test = laid_out_with_details_pane(&fixture.uri());
    let pane = test.window.details_pane();
    for preview_pane in [false, true] {
        if preview_pane {
            test.activate("preview-pane", None);
            wait_for_frames(&test.window, 2);
        }
        for press_fit in [false, true] {
            let context = format!("Preview pane: {preview_pane}, Ctrl+0: {press_fit}");
            test.select_named("Notes 2.txt");
            wait_until("the picture gone", || pane.zoom().shown_texture().is_none());
            test.select_named("Harbor.png");
            wait_until("the pane's picture", || pane.zoom().shown_texture().is_some());
            let seen = pane.zoom().shown_texture().expect("the pane's decode");

            expand(&test);

            let zoom = test.window.quick_preview_zoom().expect("the card's zoom");
            let fitted = ("Fit".to_owned(), "1:1".to_owned());
            assert_eq!(level_and_fit(&test), fitted, "before a frame: {context}");
            let (level, actual_size) = test
                .window
                .with_quick_preview_controls(PreviewControls::level_and_fit)
                .expect("the controls");
            let said = Rc::new(RefCell::new(Vec::new()));
            let heard = Rc::clone(&said);
            let watch = level.connect_label_notify(move |level| heard.borrow_mut().push(level.label()));
            wait_until("the picture laid out", || zoom.fitted_share(4800.0).is_some());
            wait_for_frames(&test.window, 3);
            if press_fit {
                assert!(press_with(&test, gdk::Key::_0, gdk::ModifierType::CONTROL_MASK));
            }
            assert_eq!(
                test.window.quick_preview_texture().as_ref(),
                Some(&seen),
                "{context}"
            );
            let meanwhile = zoom.fitted_share(4800.0).expect("laid out");
            assert_eq!(level_and_fit(&test), fitted, "{context}");
            assert!(actual_size.is_sensitive(), "its own size is known: {context}");

            wait_until("the larger picture", || {
                test.window.quick_preview_subtitle().contains("4800 x 3200")
            });
            wait_for_frames(&test.window, 3);
            let larger = test.window.quick_preview_texture().expect("the larger one");
            assert!(larger.width() > seen.width(), "{context}");
            let share = zoom.fitted_share(4800.0).expect("laid out");
            assert!(
                (meanwhile - share).abs() < 0.005,
                "{meanwhile} then {share}: {context}"
            );
            assert!(same(zoom.level(), 1.0), "{}: {context}", zoom.level());
            assert_eq!(level_and_fit(&test), fitted, "{context}");
            assert!(said.borrow().is_empty(), "always Fit, not {said:?}: {context}");
            level.disconnect(watch);
            assert!(press(&test, gdk::Key::Escape));
        }
    }
}

/// Zoomed while only the pane's decode shows, the larger one keeps the
/// zoom and is drawn as sharp as it asks for.
///
/// parity: PROP-012, VIEW-078
#[gtk::test]
fn a_zoom_on_the_panes_decode_stays_and_is_sharpened() {
    let _later = LaterReads::new();
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (4800, 3200));
    let test = preview_window(&fixture);
    test.select_named("Harbor.png");
    pane_picture(test.window.details_pane());

    expand(&test);

    let zoom = test.window.quick_preview_zoom().expect("the card's zoom");
    wait_until("the picture laid out", || zoom.fitted_share(4800.0).is_some());
    assert!(zoom.set_level(2.0));
    wait_until("the larger picture", || {
        test.window.quick_preview_subtitle().contains("4800 x 3200")
    });
    assert!(same(zoom.level(), 2.0), "{}", zoom.level());
    wait_until("a picture as sharp as the zoom", || {
        test.window
            .quick_preview_sharpening()
            .is_some_and(|(fitted, (width, _), _)| width >= fitted * 2 - 2)
    });
}

/// Ctrl+0 on a pane's decode of an image whose size it does not know
/// enlarges it; the larger one that follows is fitted, not zoomed.
///
/// parity: PROP-012, VIEW-078
#[gtk::test]
fn fit_on_a_decode_of_unknown_size_leaves_the_larger_one_fitted() {
    let _later = LaterReads::new();
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (4800, 3200));
    let test = preview_window(&fixture);
    test.select_named("Harbor.png");
    pane_picture(test.window.details_pane());
    test.window.details_pane().forget_own_width();

    expand(&test);

    let zoom = test.window.quick_preview_zoom().expect("the card's zoom");
    wait_until("the picture laid out", || zoom.fill_level().is_some());
    assert!(press_with(&test, gdk::Key::_0, gdk::ModifierType::CONTROL_MASK));
    assert!(zoom.level() > 1.01, "the small decode enlarged: {}", zoom.level());
    wait_until("the larger picture", || {
        test.window.quick_preview_subtitle().contains("4800 x 3200")
    });
    wait_for_frames(&test.window, 3);
    assert!(same(zoom.level(), 1.0), "{}", zoom.level());
    assert_eq!(level_and_fit(&test), ("Fit".to_owned(), "1:1".to_owned()));
}

/// Actual size shows a photo its EXIF turns on its side at one of its
/// pixels to one of the screen's, by its width as it is shown, opened from
/// the list or enlarged from the pane, where it is laid out as before.
///
/// parity: PROP-012, VIEW-078
#[gtk::test]
fn a_photo_turned_by_its_exif_shows_at_its_own_size() {
    let _later = LaterReads::new();
    let fixture = Fixture::standard();
    let photo = crate::test_support::pictures::jpeg_sized(1600, 1200, 0x33_6699);
    let turned = crate::photo_rotate::turn_jpeg(&photo, 1).expect("turned");
    std::fs::write(fixture.path("Mast.jpg"), turned).unwrap();
    let test = preview_window(&fixture);
    for from_pane in [false, true] {
        let context = format!("from the pane: {from_pane}");
        let mut meanwhile = None;
        if from_pane {
            test.select_named("Mast.jpg");
            pane_picture(test.window.details_pane());
            expand(&test);
            let zoom = test.window.quick_preview_zoom().expect("the card's zoom");
            wait_until("the picture laid out", || zoom.fitted_share(1200.0).is_some());
            wait_for_frames(&test.window, 3);
            meanwhile = zoom.fitted_share(1200.0);
        } else {
            assert!(test.window.open_quick_preview(test.position_of("Mast.jpg")));
        }
        wait_until("the photo", || {
            test.window.quick_preview_subtitle().contains("1200 x 1600")
        });
        wait_for_frames(&test.window, 3);
        let zoom = test.window.quick_preview_zoom().expect("the card's zoom");
        let share = zoom.fitted_share(1200.0).expect("laid out");
        assert!(share < 0.9, "larger than the room: {share}");
        if let Some(meanwhile) = meanwhile {
            assert!((meanwhile - share).abs() < 0.005, "{meanwhile} then {share}");
        }

        assert!(press_with(&test, gdk::Key::_1, gdk::ModifierType::CONTROL_MASK));

        let shown = zoom.level() * share;
        assert!(
            (shown - 1.0).abs() < 0.01,
            "shown at {shown} of its size, {context}"
        );
        assert_eq!(level_and_fit(&test).0, "100\u{a0}%", "{context}");
        assert!(press(&test, gdk::Key::Escape));
    }
}

/// The window's Details pane with a recording that plays by itself.
fn playing_window(fixture: &Fixture) -> TestWindow {
    let test = laid_out_with_details_pane(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let pane = test.window.details_pane();
    let mut options = pane.options();
    options.auto_play = true;
    pane.set_options(options);
    test
}

/// The pane's player of the recording selected, once it shows: its
/// video and stream.
fn mapped_pane_player(test: &TestWindow) -> (gtk::Widget, gtk::MediaStream) {
    let pane = test.window.details_pane();
    wait_until("the pane's player", || {
        pane.shown_players().iter().any(|(video, _)| video.is_mapped())
    });
    pane.shown_players()
        .into_iter()
        .find(|(video, _)| video.is_mapped())
        .expect("the player")
}

/// The pane's player of the recording selected, once it plays.
fn pane_player(test: &TestWindow) -> (gtk::Widget, gtk::MediaStream) {
    let (video, stream) = mapped_pane_player(test);
    wait_until("the recording to play", || {
        stream.error().is_none() && stream.is_playing() && stream.timestamp() > 0
    });
    (video, stream)
}

/// A click on the pane's video pauses it and plays it again, and nothing
/// more; its button enlarges it, where the same playback goes on, at the
/// same moment, its frames as large as the card's room. Closed, it goes on
/// in the pane, at the pane's size.
///
/// parity: PROP-012
#[gtk::test]
fn a_click_on_the_panes_video_plays_or_pauses_and_its_button_enlarges_it_playing_on() {
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = playing_window(&fixture);
    let mut pointer = Pointer::connect();
    test.select_named("Harbor.ogv");
    let (video, stream) = pane_player(&test);
    let player = stream
        .clone()
        .downcast::<crate::media_player::PlayerStream>()
        .expect("the app's player");
    let pane_room = player.frame_room();
    // Off the middle, where GTK's own Play button shows while paused.
    let spot = on_screen(&mut pointer, &video, (0.25, 0.3));

    click_at(&mut pointer, spot);
    wait_until("paused", || !stream.is_playing());
    assert!(!test.window.shows_quick_preview(), "a click does not enlarge it");
    wait_for(std::time::Duration::from_millis(600));
    click_at(&mut pointer, spot);
    wait_until("playing again", || stream.is_playing());
    wait_until("on from where it was", || stream.timestamp() > 0);
    wait_for(std::time::Duration::from_millis(600));
    let before = stream.timestamp();

    expand(&test).emit_clicked();

    wait_until("the enlarged preview", || test.window.shows_quick_preview());
    let (shown, borrowed) = test
        .window
        .quick_preview_player_of_test()
        .expect("the card plays it");
    assert!(borrowed, "the pane's own playback");
    assert_eq!(shown, player, "the same stream, not a new one");
    assert!(stream.is_playing(), "it goes on playing");
    assert!(stream.timestamp() >= before, "from where it was, not the start");
    wait_until("frames as large as the card's room", || {
        let room = player.frame_room();
        room.0 > pane_room.0 && room.1 > pane_room.1
    });

    assert!(press(&test, gdk::Key::Escape));
    assert!(stream.is_playing(), "it goes on in the pane");
    assert_eq!(player.frame_room(), pane_room, "at the pane's size");
    assert!(
        test.window
            .details_pane()
            .player_of(&player.source())
            .is_some_and(|kept| kept == player),
        "the pane keeps it"
    );
}

/// F and Fill window make the card fill the window, edge to edge, and
/// back inside its margins; I and Details show and hide the Details strip
/// with the file's rows.
///
/// parity: PROP-012
#[gtk::test]
fn fill_window_and_the_details_strip_toggle() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (640, 480));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    let layer = test.window.quick_preview_layer().expect("the layer");
    let card = descendants::<gtk::Box>(&layer)
        .into_iter()
        .find(|widget| widget.has_css_class("quick-preview-card"))
        .expect("the card");
    let (_, _, details, fill) = test.window.quick_preview_header().expect("the header");
    wait_for_frames(&test.window, 3);
    let bounds = |card: &gtk::Box| {
        let bounds = card.compute_bounds(&layer).expect("laid out");
        #[expect(clippy::cast_possible_truncation, reason = "whole pixels")]
        (bounds.width().round() as i32, bounds.height().round() as i32)
    };
    assert_eq!(
        bounds(&card),
        (layer.width() - 64, layer.height() - 48),
        "32 pixels at each side, 24 above and below"
    );

    assert!(press(&test, gdk::Key::f));
    assert!(fill.is_active() && layer.has_css_class("fills"));
    // It glides between its frames (#43), and ends edge to edge.
    wait_until("the card fills the window", || {
        bounds(&card) == (layer.width(), layer.height())
    });
    fill.set_active(false);
    wait_until("back inside its margins", || {
        bounds(&card).0 == layer.width() - 64
    });
    assert!(press(&test, gdk::Key::F11));
    assert!(fill.is_active(), "F11 too");

    let (shown, strip) = test.window.quick_preview_strip().expect("the strip");
    assert!(!shown, "the strip starts hidden");
    assert!(press(&test, gdk::Key::i));
    let (shown, _) = test.window.quick_preview_strip().expect("the strip");
    assert!(shown && details.is_active());
    wait_until("the file's rows", || strip.shows_properties());
    assert!(!strip.shows_properties_button(), "rows only");
    details.set_active(false);
    assert!(!test.window.quick_preview_strip().expect("the strip").0);

    // In Fill window the filmstrip floats as a pill over the preview.
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    assert!(!strip.docked, "a pill over the preview");
}

/// A click on the smoke around the card closes it only when both its
/// press and its release are there and the pointer did not move: a drag
/// from the card that ends on the smoke, or a drag across it, does not.
///
/// parity: PROP-012
#[gtk::test]
fn a_click_on_the_smoke_closes_it_but_a_drag_does_not() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let mut pointer = Pointer::connect();
    assert!(test.window.open_quick_preview(test.position_of("Notes 2.txt")));
    wait_for_frames(&test.window, 3);
    let layer = test.window.quick_preview_layer().expect("the layer");
    let smoke = screen_point(
        &mut pointer,
        &layer,
        (10.0, f64::from(layer.height()) / 2.0),
        (720, 500),
    );
    let in_card = screen_point(
        &mut pointer,
        &layer,
        (200.0, f64::from(layer.height()) / 2.0),
        smoke,
    );

    pointer.move_to(in_card.0, in_card.1);
    pointer.press(Button::Primary);
    pointer.glide(in_card, smoke, 8);
    pointer.release(Button::Primary);
    wait_for_frames(&test.window, 2);
    assert!(test.window.shows_quick_preview(), "pressed on the card");

    pointer.move_to(smoke.0, smoke.1);
    pointer.press(Button::Primary);
    pointer.glide(smoke, (smoke.0 + 4, smoke.1 + 60), 8);
    pointer.release(Button::Primary);
    wait_for_frames(&test.window, 2);
    assert!(test.window.shows_quick_preview(), "the pointer moved");

    click_at(&mut pointer, smoke);
    wait_until("the card to close", || !test.window.shows_quick_preview());
}

/// Space inside the card closes it by default; with "Space in the
/// enlarged preview" on playing, it plays and pauses a recording and
/// still closes any other file. K plays and pauses either way, and Esc
/// and Ctrl+W always close.
///
/// parity: PROP-012
#[gtk::test]
fn space_in_the_card_follows_its_setting() {
    let fixture = Fixture::standard();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let clip = test.position_of("Harbor.ogv");
    let playing = |test: &TestWindow| {
        test.window
            .quick_preview_player_of_test()
            .is_some_and(|(player, _)| player.is_playing())
    };

    assert!(test.window.open_quick_preview(clip));
    wait_until("the card's player", || playing(&test));
    assert!(press(&test, gdk::Key::k));
    wait_until("K pauses", || !playing(&test));
    assert!(press(&test, gdk::Key::space));
    assert!(!test.window.shows_quick_preview(), "Space closes it by default");

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        enlarged_preview_space: Some(ox_core::settings::EnlargedPreviewSpace::PlaysMedia),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    assert!(test.window.open_quick_preview(clip));
    wait_until("the card's player", || playing(&test));
    assert!(press(&test, gdk::Key::space));
    assert!(test.window.shows_quick_preview(), "Space pauses instead");
    wait_until("paused", || !playing(&test));
    assert!(press(&test, gdk::Key::space));
    wait_until("playing again", || playing(&test));
    assert!(press(&test, gdk::Key::Escape));
    assert!(!test.window.shows_quick_preview(), "Esc closes it");

    assert!(test.window.open_quick_preview(test.position_of("Notes 2.txt")));
    assert!(press(&test, gdk::Key::space));
    assert!(!test.window.shows_quick_preview(), "Space closes any other file");
    assert!(test.window.open_quick_preview(test.position_of("Notes 2.txt")));
    assert!(press_with(&test, gdk::Key::w, gdk::ModifierType::CONTROL_MASK));
    assert!(!test.window.shows_quick_preview(), "Ctrl+W closes it");
}

/// Opened on one of several selected items, ← and → and the controls' ‹
/// and › go through those alone, "n of m" of them, read to screen readers
/// at each step, and the selection stays as it is.
///
/// parity: PROP-012
#[gtk::test]
fn stepping_in_a_selection_goes_through_it_alone_and_keeps_it() {
    let fixture = Fixture::with_files(8);
    let test = TestWindow::open(&fixture.uri());
    let names = ["file 0001.txt", "file 0003.txt", "file 0006.txt"];
    super::file_ops_support::select_names(&test, &names);
    let model = test.window.folder_pane().model();
    let selected = model.selected_positions();
    let item = model.item(test.position_of("file 0003.txt")).expect("the item");

    assert!(test.window.open_quick_preview_of(&item, None));
    let position = || {
        test.window
            .with_quick_preview_controls(PreviewControls::position_text)
            .unwrap_or_default()
    };
    assert_eq!(position(), "2 of 3");
    assert!(press(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("file 0006.txt"));
    assert_eq!(position(), "3 of 3");
    assert!(test.window.quick_preview_announced().ends_with("3 of 3"));
    assert!(press(&test, gdk::Key::Right));
    assert_eq!(
        test.window.quick_preview_name().as_deref(),
        Some("file 0006.txt"),
        "the last of them stays"
    );
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    assert!(!next.is_sensitive() && previous.is_sensitive());
    previous.emit_clicked();
    assert!(press(&test, gdk::Key::Left));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("file 0001.txt"));
    assert_eq!(position(), "1 of 3");
    assert!(test
        .window
        .quick_preview_announced()
        .starts_with("file 0001.txt, "));
    assert_eq!(model.selected_positions(), selected, "the selection stays");

    assert!(press(&test, gdk::Key::Escape));
    assert_eq!(model.selected_positions(), selected, "and stays once it closes");
}

/// The controls under a picture zoom it through the zoom of VIEW-078: +
/// zooms in; a large picture opens fitted, "Fit" and 1:1 ⇄ Fit, which
/// shows its own pixels, "100 %"; the level menu offers Fit, Actual size,
/// 200% and 400%, the level checked; Ctrl+0 and Ctrl+1 do as Fit and 1:1;
/// with zooming off there are none of them (#43).
///
/// parity: PROP-012
#[gtk::test]
fn the_controls_zoom_a_picture() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (2400, 1600));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    wait_until("the picture", || {
        test.window.quick_preview_subtitle().contains("2400 x 1600")
    });
    wait_for_frames(&test.window, 3);
    let controls = |test: &TestWindow| {
        test.window
            .with_quick_preview_controls(PreviewControls::picture_zoom)
            .flatten()
            .expect("a picture's zoom controls")
    };
    wait_until("a large picture opens fitted", || controls(&test).1 == "Fit");
    let (buttons, _) = controls(&test);
    let [zoom_out, zoom_in, fit] = buttons.as_slice() else {
        panic!("−, + and Fit ⇄ 1:1: {}", buttons.len());
    };
    let zoom = test.window.quick_preview_zoom().expect("the zoom");
    assert_eq!(face_of(fit), "1:1", "fitted, the toggle offers 1:1");
    assert!(fit.is_sensitive(), "1:1 for a picture of known size");
    assert_eq!(
        test.window
            .with_quick_preview_controls(PreviewControls::caption_text)
            .flatten()
            .as_deref(),
        Some("2400 x 1600"),
        "its own size at the bar's left"
    );

    zoom_in.emit_clicked();
    assert!(zoom.level() > 1.0, "+ zooms in");
    assert_eq!(face_of(fit), "ox-document-fit-20-symbolic");
    fit.emit_clicked();
    assert!((zoom.level() - 1.0).abs() < 0.01, "Fit fits it again");
    zoom_out.emit_clicked();
    assert!((zoom.level() - 0.8).abs() < 0.01, "− goes below Fit (#79)");
    fit.emit_clicked();
    assert!((zoom.level() - 1.0).abs() < 0.01, "and Fit back");

    fit.emit_clicked();
    assert!(zoom.level() > 1.5, "1:1 shows its own pixels");
    assert_eq!(controls(&test).1, "100\u{a0}%");
    assert!(press_with(&test, gdk::Key::_0, gdk::ModifierType::CONTROL_MASK));
    assert!((zoom.level() - 1.0).abs() < 0.01, "Ctrl+0 fits");
    assert!(press_with(&test, gdk::Key::_1, gdk::ModifierType::CONTROL_MASK));
    assert_eq!(controls(&test).1, "100\u{a0}%", "Ctrl+1 is its own size");
    assert!(test.window.shows_quick_preview(), "Ctrl+1 is no tab here");

    let menu = test
        .window
        .with_quick_preview_controls(PreviewControls::level_menu)
        .expect("the level menu");
    let labels: Vec<&str> = menu.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["Fit", "Actual size", "200\u{a0}%", "400\u{a0}%"]);
    assert!(menu[1].1 && !menu[0].1, "the level checked");
    test.activate("quick-preview-level", Some("2"));
    assert_eq!(controls(&test).1, "200\u{a0}%", "the menu's level");
    test.activate("quick-preview-level", Some("fit"));
    assert_eq!(controls(&test).1, "Fit");

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        preview_zoom: Some(false),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    assert!(press(&test, gdk::Key::Right));
    assert!(press(&test, gdk::Key::Left));
    wait_until("the picture", || {
        test.window.quick_preview_subtitle().contains("2400 x 1600")
    });
    assert!(
        !test
            .window
            .with_quick_preview_controls(PreviewControls::shows_zoom)
            .unwrap_or(true),
        "no zoom controls with zooming off"
    );
}

/// A small picture opens at its own size, "100 %", on the canvas; Fit
/// enlarges it to the room, at most four times, where the arrows still
/// step rather than pan; 1:1 goes back (owner, 2026-12-20).
///
/// parity: PROP-012
#[gtk::test]
fn a_small_picture_opens_at_its_own_size_and_fit_enlarges_it() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Pebble.png", (64, 48));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Pebble.png")));
    wait_until("the picture", || {
        test.window.quick_preview_subtitle().contains("64 x 48")
    });
    wait_for_frames(&test.window, 3);
    let controls = |test: &TestWindow| {
        test.window
            .with_quick_preview_controls(PreviewControls::picture_zoom)
            .flatten()
            .expect("a picture's zoom controls")
    };
    wait_until("its own size", || controls(&test).1 == "100\u{a0}%");
    let (buttons, _) = controls(&test);
    let fit = &buttons[2];
    assert_eq!(face_of(fit), "ox-document-fit-20-symbolic");
    let room = test.window.quick_preview_room().expect("the room");
    let canvas = room
        .ancestor(gtk::Overlay::static_type())
        .expect("the room's overlay");
    assert!(canvas.has_css_class("quick-preview-canvas"), "a viewer's canvas");

    let zoom = test.window.quick_preview_zoom().expect("the zoom");
    fit.emit_clicked();
    assert!(
        (zoom.level() - 4.0).abs() < 0.01,
        "enlarged to the room, at most four times: {}",
        zoom.level()
    );
    assert_eq!(controls(&test).1, "Fit");
    assert_eq!(face_of(fit), "1:1");
    assert!(!zoom.pan_notches(1.0, 0.0), "nothing out of sight to pan to");
    fit.emit_clicked();
    assert!((zoom.level() - 1.0).abs() < 0.01, "1:1 goes back");
    assert_eq!(controls(&test).1, "100\u{a0}%");
}

/// Pure Windows mode turns the enlarge button off, as Windows' panes have
/// none; Space in the list still opens Quick preview, which the owner keeps
/// (ui-spec §1.2, rule 2).
///
/// parity: PROP-012
#[gtk::test]
fn pure_windows_mode_takes_the_panes_way_in_but_keeps_space() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    let test = preview_window(&fixture);
    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    test.select_named("Harbor.png");
    let pane = test.window.details_pane();
    pane_picture(pane);
    assert!(!pane.enlarges());
    assert!(pane.expand_button().is_none(), "no Expand button");

    test.window.folder_pane().focus_view();
    test.window
        .folder_pane()
        .select_and_reveal(test.position_of("Harbor.png"));
    super::selection::press_key(&test, gdk::Key::space, gdk::ModifierType::empty());
    assert!(
        test.window.shows_quick_preview(),
        "Space still opens Quick preview"
    );
}

/// A text's controls wrap its lines, as it starts, or let them run on,
/// and the choice holds for the next text; code starts unwrapped. A
/// document's say which of its pages is in view: "Page n of m".
///
/// parity: PROP-012
#[gtk::test]
fn the_controls_wrap_a_text_and_count_a_documents_pages() {
    use crate::window::preview_controls::Tools;
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::standard();
    std::fs::write(fixture.path("A notes.txt"), "Synthetic test data\n").unwrap();
    std::fs::write(fixture.path("B main.rs"), "fn main() {}\n").unwrap();
    crate::test_support::pdfs::write(
        &fixture.path("C Report.pdf"),
        &[(200, 40, 40), (40, 200, 40), (40, 40, 200)],
    );
    let test = TestWindow::open(&fixture.uri());
    let tools = |test: &TestWindow| {
        test.window
            .with_quick_preview_controls(PreviewControls::shown_tools)
            .expect("the controls")
    };
    assert!(test.window.open_quick_preview(test.position_of("A notes.txt")));
    let pane = test.window.quick_preview_pane().expect("the Preview pane's page");
    wait_until("the text", || pane.preview_text().is_some());
    assert_eq!(tools(&test), Tools::Text);
    let wrap = test
        .window
        .with_quick_preview_controls(|controls| controls.wrap().clone())
        .expect("Wrap lines");
    assert!(wrap.is_active(), "a text wraps");
    let caption = |test: &TestWindow| {
        test.window
            .with_quick_preview_controls(PreviewControls::caption_text)
            .flatten()
    };
    wait_until("a text's caption", || {
        caption(&test).is_some_and(|text| !text.is_empty())
    });
    assert_eq!(
        caption(&test).as_deref(),
        Some("UTF-8 · LF · 1 line"),
        "a plain text's too (V1's Text board)"
    );
    assert_ne!(pane.preview_text_view().wrap_mode(), gtk::WrapMode::None);
    wrap.set_active(false);
    assert_eq!(pane.preview_text_view().wrap_mode(), gtk::WrapMode::None);

    assert!(press(&test, gdk::Key::Right));
    wait_until("the code", || {
        test.window.quick_preview_shows() == Some(Shows::Code)
    });
    assert_eq!(tools(&test), Tools::Text);
    assert!(!wrap.is_active(), "the choice holds, as code starts");
    assert_eq!(
        caption(&test).as_deref(),
        Some("UTF-8 · LF · 1 line"),
        "as Notepad's status bar says it"
    );
    wrap.set_active(true);
    let code = descendants::<gtk::TextView>(&test.window.quick_preview_layer().expect("the layer"))
        .into_iter()
        .find(|view| view.has_css_class("quick-preview-code"))
        .expect("the code");
    assert_ne!(code.wrap_mode(), gtk::WrapMode::None, "Wrap lines wraps code");

    assert!(press(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("C Report.pdf"));
    // The code's bar stays for the hold (#77).
    wait_until("the document's bar", || tools(&test) == Tools::Document);
    let card_pane = test.window.quick_preview_pane().expect("the Preview pane's page");
    wait_until("the PDF's pages", || card_pane.preview_page_count() == 3);
    wait_until("page 1 of 3", || {
        test.window
            .with_quick_preview_controls(PreviewControls::page_text)
            .is_some_and(|page| page == "1 of 3")
    });
}

/// Wrap lines is saved, for the next card, another window and after a
/// restart, one choice for text and code; until it is chosen a text wraps
/// and code runs on.
///
/// parity: PROP-012
#[gtk::test]
fn wrap_lines_is_kept_for_the_next_card_and_another_window() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("A notes.txt"), "Synthetic test data\n").unwrap();
    std::fs::write(fixture.path("B main.rs"), "fn main() {}\n").unwrap();
    let test = TestWindow::open(&fixture.uri());
    let show = |test: &TestWindow, name: &str, shows: Shows| {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        wait_until(name, || test.window.quick_preview_shows() == Some(shows));
        test.window
            .with_quick_preview_controls(|controls| controls.wrap().clone())
            .expect("Wrap lines")
    };
    let wrap = show(&test, "A notes.txt", Shows::Pane);
    assert!(wrap.is_active(), "a text wraps");
    show(&test, "B main.rs", Shows::Code);
    assert!(!wrap.is_active(), "code runs on");
    wrap.set_active(true);
    wait_until("saved", || {
        ox_core::settings::Settings::open(test.settings_directory())
            .data()
            .preferences
            .quick_preview_options
            .wrap_lines
            == Some(true)
    });
    assert!(press(&test, gdk::Key::Escape));
    wait_until("closed", || !test.window.shows_quick_preview());
    show(&test, "B main.rs", Shows::Code);
    assert!(wrap.is_active(), "kept after the card closed");

    // Changed in another window, the card open here follows.
    let beside = test.open_beside(&fixture.uri());
    let wrap_beside = show(&beside, "B main.rs", Shows::Code);
    assert!(wrap_beside.is_active(), "in another window too");
    wrap_beside.set_active(false);
    wait_until("the other window follows", || !wrap.is_active());
    show(&test, "A notes.txt", Shows::Pane);
    assert!(!wrap.is_active(), "a text too");
}

/// In Fill window, which holds for the next opening, the controls float
/// over the preview and fade once the pointer is out of their band, for
/// every kind of file, but never while the keyboard is in them or they
/// are pinned. Out of Fill window they sit under the preview again (#43).
///
/// parity: PROP-012
#[gtk::test]
fn the_controls_float_and_rest_only_in_fill_window() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (640, 480));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (false, false),
        "docked in the card"
    );

    assert!(press(&test, gdk::Key::f));
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (true, true),
        "floating, at rest"
    );
    assert!(press(&test, gdk::Key::Escape) && !test.window.shows_quick_preview());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
    assert!(fill.is_active(), "Fill window holds until it is turned off");
    let (previous, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    test.window.set_focus_visible(true);
    test.window
        .with_quick_preview_controls(|controls| controls.focus_tool(&previous));
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (true, false),
        "never while the keyboard is in them"
    );
    test.window.set_focus_visible(false);
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (true, true),
        "a button merely clicked keeps no bar"
    );

    // Alt+→ steps even from a focused control.
    assert!(press_with(&test, gdk::Key::Right, gdk::ModifierType::ALT_MASK));
    assert_ne!(test.window.quick_preview_name().as_deref(), Some("Harbor.png"));
    wait_until("the next item", || test.window.quick_preview_shows().is_some());
    test.window.quick_preview_body().expect("the body").grab_focus();
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (true, true),
        "over any kind of file"
    );
    assert!(press(&test, gdk::Key::F11));
    assert_eq!(
        test.window.rest_quick_controls_now(),
        (false, false),
        "docked again"
    );
}

/// Shift with the arrows pans a picture zoomed past Fit, each its way, as
/// a drag does; ← and → step however far it is zoomed.
///
/// parity: PROP-012
#[gtk::test]
fn the_arrows_step_and_shift_pans_a_zoomed_picture() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1600, 1200));
    write_picture(&fixture, "Pier.png", (1600, 1200));
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let zoom_in = |name: &str| {
        let zoom = test.window.quick_preview_zoom().expect("the zoom");
        wait_until(name, || {
            test.window.quick_preview_name().as_deref() == Some(name) && zoom.has_target()
        });
        wait_for_frames(&test.window, 3);
        // To three times the fitted size, larger than the room both ways:
        // the way it still fits, it stays centred.
        assert!((0..4).all(|_| zoom.zoom_in()));
        zoom
    };
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    let zoom = zoom_in("Harbor.png");
    let mut pointer = Pointer::connect();
    let middle = on_screen(&mut pointer, &test.window, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1);
    pointer.hold_key(gdk::Key::Shift_L);
    let mut press_and_see = |key: gdk::Key| {
        let before = zoom.offset();
        pointer.tap_key(key);
        wait_until(&format!("Shift+{key:?} to pan"), || zoom.offset() != before);
        let after = zoom.offset();
        (after.0 - before.0, after.1 - before.1)
    };
    let (across, down) = press_and_see(gdk::Key::Right);
    assert!(across < 0.0 && same(down, 0.0), "→ shows more at the right");
    assert!(press_and_see(gdk::Key::Left).0 > 0.0, "←");
    let (across, down) = press_and_see(gdk::Key::Down);
    assert!(down < 0.0 && same(across, 0.0), "↓ shows more below");
    assert!(press_and_see(gdk::Key::Up).1 > 0.0, "↑");
    pointer.let_go_key(gdk::Key::Shift_L);
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Harbor.png"));

    pointer.tap_key(gdk::Key::Right);
    zoom_in("Pier.png");
    pointer.tap_key(gdk::Key::Left);
    wait_until("← to step", || {
        test.window.quick_preview_name().as_deref() == Some("Harbor.png")
    });
}

/// ↑ and ↓ act on the file shown and never step, with the real keyboard
/// (#62): they zoom a picture by the steps Ctrl+plus and Ctrl+minus take,
/// scroll a text and pages to their ends, go 10 seconds on and back in a
/// video and a song, and do nothing on a folder.
///
/// parity: PROP-012
#[gtk::test]
fn up_and_down_act_on_the_file_shown_and_never_step() {
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let fixture = Fixture::empty();
    std::fs::create_dir(fixture.path("Albums")).unwrap();
    let test = super::filmstrip::kinds_window(&fixture);
    let mut pointer = Pointer::connect();
    let middle = on_screen(&mut pointer, &test.window, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1);
    let name = || test.window.quick_preview_name().unwrap_or_default();
    let mut press_many = |key: gdk::Key, times: u32, on: &str| {
        for _ in 0..times {
            pointer.tap_key(key);
        }
        wait_for(std::time::Duration::from_millis(80));
        assert_eq!(name(), on, "{key:?} never steps");
    };
    assert!(test.window.open_quick_preview(test.position_of("Albums")));
    press_many(gdk::Key::Down, 2, "Albums");
    press_many(gdk::Key::Up, 2, "Albums");

    assert!(press(&test, gdk::Key::Right));
    let zoom = test.window.quick_preview_zoom().expect("the zoom");
    wait_until("the picture", || zoom.has_target());
    wait_for_frames(&test.window, 3);
    let fitted = zoom.level();
    assert!(press_with(&test, gdk::Key::plus, gdk::ModifierType::CONTROL_MASK));
    let step = zoom.level();
    assert!(press_with(
        &test,
        gdk::Key::minus,
        gdk::ModifierType::CONTROL_MASK
    ));
    assert!(step > fitted && same(zoom.level(), fitted));
    press_many(gdk::Key::Up, 1, "A Harbor.png");
    assert!(same(zoom.level(), step), "↑ zooms in, as Ctrl+plus");
    press_many(gdk::Key::Down, 1, "A Harbor.png");
    assert!(same(zoom.level(), fitted), "↓ zooms out, as Ctrl+minus");

    let pane = test.window.quick_preview_pane().expect("the Preview pane's page");
    for name in ["B Notes.txt", "C Report.pdf"] {
        assert!(press(&test, gdk::Key::Right));
        let scrolled = || test.window.quick_preview_scrolled().unwrap_or_default();
        wait_until(name, || {
            let pages = pane.document_page().map(|(_, count)| count);
            let read = if name == "B Notes.txt" {
                pane.preview_text().is_some()
            } else {
                pages == Some(3)
            };
            test.window.quick_preview_name().as_deref() == Some(name) && read && scrolled().1 > 0.0
        });
        wait_for(std::time::Duration::from_millis(400));
        press_many(gdk::Key::Down, 1, name);
        assert!(scrolled().0 > 0.0, "↓ scrolls {name}");
        press_many(gdk::Key::Down, 120, name);
        let (at, most) = scrolled();
        assert!(same(at, most), "{name} to its end: {at} of {most}");
        press_many(gdk::Key::Up, 125, name);
        assert!(same(scrolled().0, 0.0), "{name} to its start");
    }

    for name in ["D Ferry.ogv", "E Song.wav"] {
        assert!(press(&test, gdk::Key::Right));
        let player = || {
            test.window
                .quick_preview_player_of_test()
                .map(|(player, _)| player)
        };
        wait_until(name, || {
            test.window.quick_preview_name().as_deref() == Some(name)
                && player().is_some_and(|player| player.is_prepared() && player.duration() > 0)
        });
        // The player tells its position while it plays.
        let player = player().expect("the player");
        player.play();
        wait_until("playing", || player.is_playing() && player.timestamp() > 0);
        let pressed = std::time::Instant::now();
        press_many(gdk::Key::Up, 1, name);
        wait_until(&format!("10 seconds on in {name}"), || {
            player.timestamp() >= 9_000_000
        });
        assert!(pressed.elapsed().as_secs() < 6, "not by playing there");
        press_many(gdk::Key::Down, 1, name);
        wait_until(&format!("10 seconds back in {name}"), || {
            player.timestamp() < 5_000_000
        });
    }
}

/// The address of `name` in `fixture`.
fn uri_of(fixture: &Fixture, name: &str) -> String {
    gtk::gio::File::for_path(fixture.path(name)).uri().to_string()
}

/// The controls' "n of m".
fn position_text(test: &TestWindow) -> String {
    test.window
        .with_quick_preview_controls(PreviewControls::position_text)
        .unwrap_or_default()
}

/// Files added to or removed from the folder while the card is open move
/// the item it shows: "n of m" follows, and a step goes on from where the
/// item is now, not from where it was.
///
/// parity: PROP-012
#[gtk::test]
fn stepping_after_the_folder_changed_goes_on_from_the_item_shown() {
    let fixture = Fixture::with_files(8);
    let test = TestWindow::open(&fixture.uri());
    let model = test.window.folder_pane().model();
    assert!(test.window.open_quick_preview(test.position_of("file 0003.txt")));
    assert_eq!(position_text(&test), "4 of 8");

    fixture.write("file 0002a.txt");
    wait_until("the new file listed", || {
        model
            .position_of_uri(&uri_of(&fixture, "file 0002a.txt"))
            .is_some()
    });
    wait_for_frames(&test.window, 2);
    assert!(press(&test, gdk::Key::Right));
    assert_eq!(
        test.window.quick_preview_name().as_deref(),
        Some("file 0004.txt"),
        "the next file, not the same one again"
    );
    assert_eq!(position_text(&test), "6 of 9");

    std::fs::remove_file(fixture.path("file 0000.txt")).expect("removed");
    wait_until("the file gone", || {
        model
            .position_of_uri(&uri_of(&fixture, "file 0000.txt"))
            .is_none()
    });
    wait_for_frames(&test.window, 2);
    assert!(press(&test, gdk::Key::Left));
    assert_eq!(
        test.window.quick_preview_name().as_deref(),
        Some("file 0003.txt"),
        "the file before, none skipped"
    );
    assert_eq!(position_text(&test), "4 of 8");
}

/// A selected file deleted while the card steps through the selection is
/// left out: a step goes past it to the next one, and "n of m" counts
/// those left.
///
/// parity: PROP-012
#[gtk::test]
fn a_selected_file_deleted_meanwhile_is_stepped_past() {
    let fixture = Fixture::with_files(8);
    let test = TestWindow::open(&fixture.uri());
    let names = ["file 0001.txt", "file 0003.txt", "file 0006.txt"];
    super::file_ops_support::select_names(&test, &names);
    let model = test.window.folder_pane().model();
    let item = model.item(test.position_of("file 0001.txt")).expect("the item");
    assert!(test.window.open_quick_preview_of(&item, None));
    assert_eq!(position_text(&test), "1 of 3");

    std::fs::remove_file(fixture.path("file 0003.txt")).expect("removed");
    wait_until("the file gone", || {
        model
            .position_of_uri(&uri_of(&fixture, "file 0003.txt"))
            .is_none()
    });
    wait_for_frames(&test.window, 2);
    assert!(press(&test, gdk::Key::Right));
    assert_eq!(
        test.window.quick_preview_name().as_deref(),
        Some("file 0006.txt"),
        "past the deleted file"
    );
    assert_eq!(position_text(&test), "2 of 2", "of those left");
}

/// The pane's recording, paused (auto-play is off), plays once the card
/// opens on it, also by Space in the list, as Quick preview always played
/// a recording: the same playback, borrowed from the pane. Closed, it
/// pauses again in the pane, as the card alone played it.
///
/// parity: PROP-012
#[gtk::test]
fn the_card_plays_the_panes_paused_recording() {
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = laid_out_with_details_pane(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    test.select_named("Harbor.ogv");
    let (_, stream) = mapped_pane_player(&test);
    wait_for(std::time::Duration::from_millis(400));
    assert!(!stream.is_playing(), "auto-play is off");

    assert!(test.window.open_quick_preview(test.position_of("Harbor.ogv")));
    let (shown, borrowed) = test
        .window
        .quick_preview_player_of_test()
        .expect("the card's player");
    assert!(borrowed, "the pane's own playback");
    assert_eq!(shown.upcast_ref::<gtk::MediaStream>(), &stream);
    wait_until("it plays", || stream.is_playing());

    assert!(press(&test, gdk::Key::Escape));
    wait_until("paused again in the pane", || !stream.is_playing());
    wait_for(std::time::Duration::from_millis(400));
    assert!(!stream.is_playing(), "it stays paused");
}

/// Stepping onto a recording while the pane would play it by itself plays
/// it once: in the card, never also in the pane behind it.
///
/// parity: PROP-012
#[gtk::test]
fn a_recording_stepped_onto_plays_in_the_card_alone() {
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = playing_window(&fixture);
    test.select_named("Alpha.txt");
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));

    assert!(press(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Harbor.ogv"));
    wait_until("the card plays it", || {
        test.window
            .quick_preview_player_of_test()
            .is_some_and(|(player, _)| player.is_playing())
    });
    // Past the pane's own wait before its player starts.
    wait_for(std::time::Duration::from_millis(1500));
    let pane = test.window.details_pane();
    let (card, _) = test
        .window
        .quick_preview_player_of_test()
        .expect("the card's player");
    let pane_plays = pane
        .shown_players()
        .into_iter()
        .any(|(_, stream)| stream.is_playing() && stream != *card.upcast_ref::<gtk::MediaStream>());
    assert!(!pane_plays, "the pane does not play it too");
}

/// ‹ and › keep the keyboard as they step, so Enter steps again rather
/// than opening the file; at the end, the one still enabled takes it. The
/// bar is a toolbar named for its controls, and with a single file it has
/// no ‹, › or "n of m".
///
/// parity: PROP-012
#[gtk::test]
fn the_step_buttons_keep_the_keyboard() {
    let fixture = Fixture::with_files(3);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("file 0001.txt")));
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    let role = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().accessible_role())
        .expect("the controls");
    assert_eq!(role, gtk::AccessibleRole::Toolbar);
    let focus = |test: &TestWindow| GtkWindowExt::focus(&test.window);

    assert!(test
        .window
        .with_quick_preview_controls(|controls| controls.focus_tool(&next))
        .unwrap_or_default());
    next.emit_clicked();
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("file 0002.txt"));
    assert_eq!(
        focus(&test),
        Some(previous.clone().upcast()),
        "at the end, ‹ has it"
    );
    assert!(!press(&test, gdk::Key::Return), "Enter is the button's");
    assert!(test.window.shows_quick_preview());

    previous.emit_clicked();
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("file 0001.txt"));
    assert_eq!(focus(&test), Some(previous.clone().upcast()), "‹ keeps it");
    assert!(press(&test, gdk::Key::Escape));

    let single = Fixture::empty();
    single.write("Alpha.txt");
    let test = TestWindow::open(&single.uri());
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    assert!(!previous.is_visible() && !next.is_visible(), "nothing to step to");
    assert_eq!(position_text(&test), "", "no counter");
}

/// A click on › or on a header toggle leaves the keyboard where it was,
/// so Space goes on closing the card rather than pressing the button
/// again.
///
/// parity: PROP-012
#[gtk::test]
fn a_click_on_a_button_leaves_space_to_the_card() {
    let fixture = Fixture::with_files(3);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("file 0000.txt")));
    wait_for_frames(&test.window, 2);
    let (_, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    let (_, _, details, _) = test.window.quick_preview_header().expect("the header");
    let mut pointer = Pointer::connect();

    let spot = on_screen(&mut pointer, &next, (0.5, 0.5));
    click_at(&mut pointer, spot);
    wait_until("the next file", || {
        test.window.quick_preview_name().as_deref() == Some("file 0001.txt")
    });
    assert!(!next.has_focus(), "› does not take the keyboard");
    let spot = on_screen(&mut pointer, &details, (0.5, 0.5));
    click_at(&mut pointer, spot);
    wait_until("the Details strip", || details.is_active());
    assert!(!details.has_focus(), "Details does not take the keyboard");

    assert!(press(&test, gdk::Key::space));
    assert!(!test.window.shows_quick_preview(), "Space closes the card");
}

/// A file deleted while the card shows it leaves ← and → their
/// neighbours: the files before and after the place it had.
///
/// parity: PROP-012
#[gtk::test]
fn the_file_shown_deleted_meanwhile_still_steps_to_its_neighbours() {
    let fixture = Fixture::with_files(8);
    let test = TestWindow::open(&fixture.uri());
    let model = test.window.folder_pane().model();
    let delete_shown = |test: &TestWindow, name: &str| {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        std::fs::remove_file(fixture.path(name)).expect("removed");
        wait_until("the file gone", || {
            model.position_of_uri(&uri_of(&fixture, name)).is_none()
        });
        wait_for_frames(&test.window, 2);
    };

    delete_shown(&test, "file 0003.txt");
    assert_eq!(position_text(&test), "4 of 8", "counted where it was");
    assert!(press(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("file 0004.txt"));
    assert!(press(&test, gdk::Key::Escape));

    delete_shown(&test, "file 0005.txt");
    let (previous, _) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    previous.emit_clicked();
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("file 0004.txt"));
}

/// In Pure Windows mode a click on the pane's video does what it does in
/// Windows' pane: nothing of the app's own, so it plays on.
///
/// parity: PROP-012
#[gtk::test]
fn pure_windows_mode_leaves_the_panes_video_alone_on_a_click() {
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = preview_window(&fixture);
    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    let mut pointer = Pointer::connect();
    test.select_named("Harbor.ogv");
    let (video, stream) = mapped_pane_player(&test);
    stream.play();
    wait_until("the recording to play", || {
        stream.is_playing() && stream.timestamp() > 0
    });
    let spot = on_screen(&mut pointer, &video, (0.25, 0.3));

    click_at(&mut pointer, spot);
    wait_for(std::time::Duration::from_millis(600));
    assert!(stream.is_playing(), "a click does not pause it");
    assert!(!test.window.shows_quick_preview());
}

/// When the pane ends its player the card shows, as when it reads the
/// file again, the card plays the recording with a player of its own
/// rather than keep a still frame.
///
/// parity: PROP-012
#[gtk::test]
fn the_card_plays_on_when_the_pane_ends_its_player() {
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = playing_window(&fixture);
    test.select_named("Harbor.ogv");
    let (_, stream) = pane_player(&test);
    let pane_player = stream
        .downcast::<crate::media_player::PlayerStream>()
        .expect("the app's player");
    expand(&test);
    let (shown, borrowed) = test
        .window
        .quick_preview_player_of_test()
        .expect("the card's player");
    assert!(borrowed && shown == pane_player);

    pane_player.end();

    wait_until("a player of the card's own", || {
        test.window
            .quick_preview_player_of_test()
            .is_some_and(|(player, borrowed)| !borrowed && player != pane_player && player.is_playing())
    });
}

/// "Open with" is one of the app's small menus: its frame and rows, as
/// wide as its longest row, with the applications and then "Choose another
/// app".
///
/// parity: PROP-012
#[gtk::test]
fn open_with_is_drawn_as_the_apps_small_menus() {
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    let (_, open_with, _, _) = test.window.quick_preview_header().expect("the header");
    let popover = open_with.popover().expect("its menu");
    for class in ["ox-menu", "compact", "submenu"] {
        assert!(popover.has_css_class(class), "{class}");
    }
    open_with.popup();
    wait_until("the menu", || popover.is_mapped());
    let rows = descendants::<gtk::ListBoxRow>(&popover);
    let last = rows.last().expect("rows");
    let label = descendants::<gtk::Label>(last)
        .first()
        .map(|label| label.text().to_string());
    assert_eq!(label.as_deref(), Some("Choose another app"));
    assert!(rows[0].grab_focus());
    assert!(
        !press(&test, gdk::Key::Down),
        "the menu keeps its keys, not a step"
    );
    popover.popdown();

    let media = test
        .window
        .with_quick_preview_controls(PreviewControls::media_controls)
        .expect("the controls");
    for button in [&media.volume, &media.more] {
        let popover = button.popover().expect("the volume flyout and \"…\"");
        for class in ["ox-menu", "compact", "submenu"] {
            assert!(popover.has_css_class(class), "the bar's popups are {class}");
        }
    }
}

/// With "Open with" open, Esc closes the menu alone, as a menu's Esc
/// does; the next Esc closes the card.
///
/// parity: PROP-012
#[gtk::test]
fn esc_closes_an_open_popup_before_the_card() {
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    let (_, open_with, _, _) = test.window.quick_preview_header().expect("the header");
    let popover = open_with.popover().expect("its menu");
    open_with.popup();
    wait_until("the menu", || popover.is_mapped());
    let rows = descendants::<gtk::ListBoxRow>(&popover);
    assert!(rows[0].grab_focus());

    assert!(!press(&test, gdk::Key::Escape), "Esc is the menu's");
    assert!(test.window.shows_quick_preview(), "the card stays");
    // What the menu does with it.
    popover.popdown();
    wait_until("the menu closed", || !popover.is_visible());

    assert!(press(&test, gdk::Key::Escape));
    assert!(!test.window.shows_quick_preview(), "the next Esc closes the card");
}

/// With reduced motion (GTK's animations off) the card comes and goes at
/// once, and the Details strip slides in no time.
///
/// parity: PROP-012
#[gtk::test]
fn reduced_motion_shows_the_card_and_its_strip_at_once() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    fixture.write("Alpha.txt");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Alpha.txt")));
    let layer = test.window.quick_preview_layer().expect("installed");
    assert!(layer.has_css_class("still"));
    assert!(!layer.has_css_class("entering-a") && !layer.has_css_class("entering-b"));

    assert!(press(&test, gdk::Key::i));
    let strip = descendants::<gtk::Revealer>(&layer)
        .into_iter()
        .find(|revealer| {
            revealer
                .child()
                .is_some_and(|child| child.has_css_class("quick-preview-strip"))
        })
        .expect("the Details strip");
    assert!(strip.reveals_child());
    assert_eq!(strip.transition_duration(), 0, "no slide");

    assert!(press(&test, gdk::Key::Escape));
    assert!(!layer.is_visible(), "gone at once");
    assert!(!layer.has_css_class("leaving"));
}

/// "Open with" is drawn as Open beside it, in the card and in Fill window:
/// as tall, with the same padding, and the app's own chevron, not GTK's
/// arrow, as the zoom level has.
///
/// parity: PROP-012
#[gtk::test]
fn open_with_is_as_tall_and_padded_as_open() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (640, 400));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    let (open, open_with, _, fill) = test.window.quick_preview_header().expect("the header");
    let inner = crate::accessible_names::menu_button_toggle(&open_with).expect("its button");
    let side = |button: &gtk::Widget| {
        let content = button.first_child().expect("its words");
        let bounds = content.compute_bounds(button).expect("laid out");
        (bounds.x(), button.height())
    };
    for fills in [false, true] {
        fill.set_active(fills);
        wait_for_frames(&test.window, 3);
        assert_eq!(open.height(), 30, "30 px and its border: {fills}");
        assert_eq!(
            side(inner.upcast_ref()),
            side(open.upcast_ref()),
            "in Fill window: {fills}"
        );
        assert_eq!(
            inner.height(),
            open_with.height() - 2,
            "its button fills it: {fills}"
        );
        let (one, other) = (
            open.compute_bounds(&test.window).expect("laid out"),
            inner.compute_bounds(&test.window).expect("laid out"),
        );
        assert_eq!(
            (one.y(), one.height()),
            (other.y(), other.height()),
            "in line: {fills}"
        );
    }
    let layer = test.window.quick_preview_layer().expect("the layer");
    for button in descendants::<gtk::MenuButton>(&layer) {
        assert!(
            button.child().is_some(),
            "GTK's own arrow on {:?}",
            button.label()
        );
    }
}

/// The plain wheel over a picture zooms it at the pointer, by the steps
/// Ctrl+wheel takes, within its limits, and a drag still pans it; over a
/// text it scrolls the text (#61, owner, 2026-12-21).
///
/// parity: PROP-012, VIEW-078
#[gtk::test]
fn the_plain_wheel_zooms_a_picture_and_scrolls_a_text() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1600, 1200));
    std::fs::write(fixture.path("Notes.txt"), "Synthetic test data\n".repeat(300)).unwrap();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    let zoom = test.window.quick_preview_zoom().expect("the zoom");
    wait_until("the picture", || zoom.has_target());
    wait_for_frames(&test.window, 3);
    let room = test.window.quick_preview_room().expect("the room");
    let mut pointer = Pointer::connect();
    let aside = on_screen(&mut pointer, &room, (0.6, 0.5));
    let turn = |pointer: &mut Pointer, button: Button, notches: u32| {
        for _ in 0..notches {
            pointer.tap(button);
        }
        wait_for(std::time::Duration::from_millis(80));
    };
    pointer.move_to(aside.0, aside.1);
    pointer.hold_key(gdk::Key::Control_L);
    turn(&mut pointer, Button::WheelUp, 1);
    pointer.let_go_key(gdk::Key::Control_L);
    let step = zoom.level();
    assert!(step > 1.0, "Ctrl+wheel zooms: {step}");
    assert!(zoom.fit());

    // Caps Lock and Num Lock are no keys held.
    for lock in [None, Some(gdk::Key::Caps_Lock), Some(gdk::Key::Num_Lock)] {
        zoom.fit();
        if let Some(lock) = lock {
            pointer.tap_key(lock);
        }
        turn(&mut pointer, Button::WheelUp, 1);
        if let Some(lock) = lock {
            pointer.tap_key(lock);
        }
        assert!(
            same(zoom.level(), step),
            "{lock:?}: {} as with Ctrl, {step}",
            zoom.level()
        );
    }
    turn(&mut pointer, Button::WheelUp, 2);
    let (left, _) = zoom.offset();
    let level = zoom.level();
    assert!(level > step, "each notch");
    // Zoomed round the pointer, right of the middle, not round the middle.
    assert!(
        left < (1.0 - level) / 2.0 - 0.01,
        "at the pointer: {left} at {level}"
    );
    pointer.press(Button::Primary);
    pointer.glide(aside, (aside.0 + 60, aside.1), 6);
    pointer.release(Button::Primary);
    assert!(zoom.offset().0 > left, "a drag pans it");
    turn(&mut pointer, Button::WheelUp, 40);
    let most = zoom.level();
    turn(&mut pointer, Button::WheelUp, 1);
    assert!(same(zoom.level(), most), "to its limit");
    turn(&mut pointer, Button::WheelDown, 60);
    let least = zoom.level();
    assert!(least <= 1.0, "and out: {least}");
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Harbor.png"));

    assert!(press(&test, gdk::Key::Right));
    let scroller = || test.window.quick_preview_scrolled();
    wait_until("the text", || scroller().is_some_and(|(_, most)| most > 0.0));
    turn(&mut pointer, Button::WheelDown, 3);
    wait_until("the text scrolled", || scroller().is_some_and(|(at, _)| at > 0.0));
}

/// The text on `test`'s clipboard.
pub(super) fn copied_text(test: &TestWindow) -> String {
    gtk::glib::MainContext::default()
        .block_on(test.window.clipboard().read_text_future())
        .ok()
        .flatten()
        .unwrap_or_default()
        .to_string()
}

/// Ctrl+A and Ctrl+C select and copy the text shown, plain or code, with
/// the real keyboard, as the card opens and after selecting with the
/// mouse; the folder's files stay out of it.
///
/// parity: PROP-012
#[gtk::test]
fn ctrl_a_and_ctrl_c_copy_the_text_shown() {
    let fixture = Fixture::empty();
    let lines = "Synthetic test data\n".repeat(40);
    std::fs::write(fixture.path("Notes.txt"), &lines).unwrap();
    std::fs::write(fixture.path("main.rs"), &lines).unwrap();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let mut pointer = Pointer::connect();
    let control = |pointer: &mut Pointer, key: gdk::Key| {
        pointer.hold_key(gdk::Key::Control_L);
        pointer.tap_key(key);
        pointer.let_go_key(gdk::Key::Control_L);
        wait_for(std::time::Duration::from_millis(150));
    };
    let mut wrong = Vec::new();
    for (name, shows) in [("Notes.txt", Shows::Pane), ("main.rs", Shows::Code)] {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        wait_until(name, || test.window.quick_preview_shows() == Some(shows));
        wait_for(std::time::Duration::from_millis(500));
        let layer = test.window.quick_preview_layer().expect("the layer");
        let from = on_screen(&mut pointer, &layer, (0.3, 0.4));
        pointer.move_to(from.0, from.1);
        test.window.clipboard().set_text("before");
        control(&mut pointer, gdk::Key::a);
        control(&mut pointer, gdk::Key::c);
        let copied = copied_text(&test);
        if copied.trim_end() != lines.trim_end() {
            wrong.push(format!("{name}, all: {} letters, {copied:.20}", copied.len()));
        }

        test.window.clipboard().set_text("before");
        pointer.tap(Button::Primary);
        wait_for(std::time::Duration::from_millis(500));
        let to = (from.0 + 10, from.1 + 60);
        pointer.press(Button::Primary);
        pointer.glide(from, to, 8);
        pointer.release(Button::Primary);
        control(&mut pointer, gdk::Key::c);
        let copied = copied_text(&test);
        if copied == "before" || copied.is_empty() || !lines.contains(&copied) || copied.len() >= lines.len()
        {
            wrong.push(format!(
                "{name}, by mouse: {} letters, {copied:.20}",
                copied.len()
            ));
        }
        pointer.tap_key(gdk::Key::Escape);
        wait_until("closed", || !test.window.shows_quick_preview());
    }
    assert!(wrong.is_empty(), "not copied:\n{}", wrong.join("\n"));
}

/// Ctrl+C copies a value selected with the mouse in the Details strip,
/// beside a picture and beside a text; with the text selected after it,
/// the text.
///
/// parity: PROP-012
#[gtk::test]
fn ctrl_c_copies_a_value_selected_in_the_details_strip() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1600, 1200));
    let lines = "Synthetic test data\n".repeat(40);
    std::fs::write(fixture.path("Notes.txt"), &lines).unwrap();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let mut pointer = Pointer::connect();
    let control = |pointer: &mut Pointer, key: gdk::Key| {
        pointer.hold_key(gdk::Key::Control_L);
        pointer.tap_key(key);
        pointer.let_go_key(gdk::Key::Control_L);
        wait_for(std::time::Duration::from_millis(150));
    };
    let mut copied = Vec::new();
    for name in ["Harbor.png", "Notes.txt"] {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        let (_, _, details, _) = test.window.quick_preview_header().expect("the header");
        details.set_active(true);
        wait_for(std::time::Duration::from_millis(700));
        let layer = test.window.quick_preview_layer().expect("the layer");
        let value = descendants::<gtk::Label>(&layer)
            .into_iter()
            .find(|label| label.has_css_class("detail-value") && label.is_mapped())
            .expect("a value");
        let words = value.layout().pixel_extents().1;
        let left = value.layout_offsets().0 + words.x();
        let across = |x: i32| f64::from(x) / f64::from(value.width());
        let (start, end) = (across(left + 1), across(left + words.width() - 1));
        let (from, to) = (
            on_screen(&mut pointer, &value, (start, 0.5)),
            on_screen(&mut pointer, &value, (end, 0.5)),
        );
        pointer.move_to(from.0, from.1);
        pointer.press(Button::Primary);
        pointer.glide(from, (to.0 + 6, to.1), 8);
        pointer.release(Button::Primary);
        wait_for(std::time::Duration::from_millis(150));
        assert!(value.selection_bounds().is_some(), "{name}: selected");
        test.window.clipboard().set_text("before");
        control(&mut pointer, gdk::Key::c);
        copied.push((name, value.label().to_string(), copied_text(&test)));
        if name == "Notes.txt" {
            control(&mut pointer, gdk::Key::a);
            control(&mut pointer, gdk::Key::c);
            assert_eq!(
                copied_text(&test).trim_end(),
                lines.trim_end(),
                "the text after it"
            );
        }
        test.window.close_quick_preview();
    }
    assert!(
        copied
            .iter()
            .all(|(_, value, copied)| copied.len() > 2 && value.contains(copied)),
        "{copied:?}"
    );
}
