// SPDX-License-Identifier: AGPL-3.0-only
//! The panes' own controls over their preview (#43): the view pill of a
//! picture, a document's pages and a text, and a recording's compact bar,
//! with Settings' "Show controls on previews in the panes"; off, as in
//! Pure Windows mode, the panes show neither. Every file is written by the
//! test itself.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::on_screen;
use super::enlarged_preview_pages::{assert_dimmed_once, DISABLED};
use super::geometry::laid_out_with_details_pane;
use super::icons::{css_colour, TRANSITION_TIME};
use super::input::press_on;
use super::preview_zoom::{preview_window, write_picture};
use crate::media_player::PlayerStream;
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, ThemeGuard};
use crate::test_support::pdfs;
use crate::test_support::pointer::Pointer;
use crate::thumbnails::documents;
use crate::window::details_pane::DetailsPane;

/// The pill shown's buttons' accessible names, and its level.
fn pill_of(pane: &DetailsPane) -> (Vec<String>, Option<String>) {
    let pill = pane.shown_pill().expect("a pill");
    let names = pill
        .buttons
        .iter()
        .map(|button| {
            button
                .tooltip_text()
                .map(|tip| tip.split(" (").next().unwrap_or_default().to_owned())
                .unwrap_or_default()
        })
        .collect();
    (names, pill.level)
}

/// Where on the screen the pill's button named `name` is.
fn place_of(pane: &DetailsPane, name: &str) -> gtk::graphene::Rect {
    let pill = pane.shown_pill().expect("a pill");
    wait_for_frames(pane, 3);
    let at = pill_of(pane).0.iter().position(|shown| shown == name);
    let button = &pill.buttons[at.expect("the button")];
    button.compute_bounds(pane).expect("laid out")
}

/// A picture's pill has − · level · + and Expand at the preview's bottom
/// right; its buttons zoom, and the level shows there, not in the badge:
/// the share of the picture's own pixels it shows, also fitted, so never
/// "Fit" (§3.5). Zoomed, it has Fit too, at its left end, so − and + never
/// move (owner). A text's says its size. No button is taller than 24 px,
/// the pill no taller than 28. Narrower than 200 px only the level and
/// Expand stay.
///
/// parity: PROP-012
#[gtk::test]
fn the_preview_panes_pill_zooms_and_enlarges() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1600, 1000));
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Harbor.png");
    wait_until("the pill", || pane.shown_pill().is_some());
    // Its own share of its 1600 pixels, as large as the pane draws it.
    let own = |level: f64| {
        let share = pane.zoom().fitted_share(1600.0).expect("laid out");
        assert!(share < 0.5, "a large photo in a pane: {share}");
        crate::window::preview_zoom::percent_text(level * share)
    };
    wait_until("the photo laid out", || {
        pane.zoom().fitted_share(1600.0).is_some()
    });
    wait_until("the photo's own share", || pill_of(&pane).1 == Some(own(1.0)));
    let (names, level) = pill_of(&pane);
    assert_eq!(
        names,
        ["Zoom out", "Zoom in", "Open enlarged preview"],
        "a picture's pill, without Fit while nothing is zoomed"
    );
    assert_ne!(level.as_deref(), Some("Fit"), "the picture's own share");
    let pill = pane.shown_pill().expect("a pill");
    let places = ["Zoom out", "Zoom in"].map(|name| place_of(&pane, name));
    assert!(pill.corner.height() <= 28, "{}", pill.corner.height());
    assert!(places.iter().all(|place| place.height() <= 24.0), "{places:?}");
    assert_eq!(pill.corner.valign(), gtk::Align::End, "at the bottom");
    assert_eq!(pill.corner.halign(), gtk::Align::End, "at the right");
    assert_eq!(
        pane.expand_button().as_ref(),
        pill.buttons.last(),
        "Expand is in it"
    );

    pill.buttons[1].emit_clicked();
    assert!(
        (pane.zoom().level() - 1.25).abs() < 0.001,
        "{}",
        pane.zoom().level()
    );
    assert_eq!(pill_of(&pane).1, Some(own(1.25)));
    assert_eq!(
        pill_of(&pane).0,
        ["Fit", "Zoom out", "Zoom in", "Open enlarged preview"]
    );
    assert_eq!(
        ["Zoom out", "Zoom in"].map(|name| place_of(&pane, name)),
        places,
        "− and + stay under the pointer"
    );
    assert_eq!(pane.zoom_badge(), None, "no badge beside the pill");
    let fit = pane.shown_pill().expect("a pill").buttons[0].clone();
    assert!(pill.stops.1[0].grab_focus());
    assert!(press_on(
        &pill.corner,
        None,
        gdk::Key::Home,
        gdk::ModifierType::empty()
    ));
    assert!(fit.has_focus(), "Home to Fit, now the first");
    fit.emit_clicked();
    assert_eq!(pill_of(&pane).1, Some(own(1.0)), "Fit goes back");
    assert!(!fit.is_visible(), "and Fit goes");
    assert!(pill.buttons[0].has_focus(), "its keyboard on −");
    // A narrower pane draws it smaller: the level follows.
    let before = pill_of(&pane).1;
    pane.give_width(pane.width() - 60);
    wait_until("the smaller share", || {
        pill_of(&pane).1 != before && pill_of(&pane).1 == Some(own(1.0))
    });

    test.select_named("Notes 2.txt");
    wait_until("the text's pill", || {
        pill_of(&pane).0.first().map(String::as_str) == Some("Smaller text")
    });
    assert_eq!(
        pill_of(&pane),
        (
            vec![
                "Smaller text".to_owned(),
                "Larger text".to_owned(),
                "Open enlarged preview".to_owned(),
            ],
            Some("100\u{a0}%".to_owned())
        )
    );

    pane.give_width(180);
    wait_until("the narrow pill", || pill_of(&pane).0.len() == 1);
    assert_eq!(
        pill_of(&pane),
        (
            vec!["Open enlarged preview".to_owned()],
            Some("100\u{a0}%".to_owned())
        ),
        "the level and Expand"
    );
}

/// A document's pill has ˄ n/m ˅, then − +, and its buttons go
/// through the pages.
///
/// parity: PROP-012
#[gtk::test]
fn a_documents_pill_goes_through_its_pages() {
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
    // The buttons go to pages laid out.
    wait_until("the pages laid out", || {
        pane.preview_page_top(1).is_some_and(|top| top > 0.0)
    });
    wait_until("1/3", || {
        pane.shown_pill().and_then(|pill| pill.page).as_deref() == Some("1/3")
    });
    let pill = pane.shown_pill().expect("a pill");
    assert_eq!(pill.page.as_deref(), Some("1/3"));
    assert_eq!(pill.level, None, "no level beside the page buttons");
    assert_eq!(
        pill_of(&pane).0,
        [
            "Previous page",
            "Next page",
            "Zoom out",
            "Zoom in",
            "Open enlarged preview"
        ]
    );
    let (up, down) = (pill.buttons[0].clone(), pill.buttons[1].clone());
    assert!(!up.is_sensitive(), "no page before the first");
    down.emit_clicked();
    wait_until("page 2", || {
        pane.shown_pill().and_then(|pill| pill.page).as_deref() == Some("2/3")
    });
    assert!(up.is_sensitive());
    assert!(down.is_sensitive());
    down.emit_clicked();
    wait_until("page 3", || {
        pane.shown_pill().and_then(|pill| pill.page).as_deref() == Some("3/3")
    });
    assert!(!down.is_sensitive(), "no page after the last");
    up.emit_clicked();
    wait_until("page 2", || {
        pane.shown_pill().and_then(|pill| pill.page).as_deref() == Some("2/3")
    });
    assert!(down.is_sensitive());
    up.emit_clicked();
    wait_until("page 1", || {
        pane.shown_pill().and_then(|pill| pill.page).as_deref() == Some("1/3")
    });
}

/// A document of one page has no other to go to: its pill says "1/1"
/// without ˄ and ˅ (owner, 2026-12-21), which come back for a longer one;
/// a disabled button of the pill is drawn in the theme's disabled colour
/// and not dimmed again.
///
/// parity: PROP-012
#[gtk::test]
fn the_pills_arrows_show_only_with_another_page() {
    let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
        return;
    };
    let _theme = ThemeGuard::keep();
    let fixture = Fixture::standard();
    let colors = [(0x33, 0x66, 0x30), (0x33, 0x66, 0x60)];
    pdfs::write(&fixture.path("Leaflet.pdf"), &colors[..1]);
    pdfs::write(&fixture.path("Letter.pdf"), &colors);
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    let page = || pane.shown_pill().and_then(|pill| pill.page);
    let has_arrows = || pill_of(&pane).0.contains(&"Next page".to_owned());
    test.select_named("Leaflet.pdf");
    wait_until("1/1", || page().as_deref() == Some("1/1"));
    assert!(!has_arrows());
    test.select_named("Letter.pdf");
    wait_until("1/2", || page().as_deref() == Some("1/2"));
    assert!(has_arrows());
    // The keyboard in it keeps it from fading.
    assert!(pane.shown_pill().expect("a pill").stops.1[0].grab_focus());
    for (theme, colour) in DISABLED {
        test.activate("theme", Some(theme));
        wait_for(TRANSITION_TIME);
        wait_for_frames(&test.window, 2);
        let buttons = pane.shown_pill().expect("a pill").buttons;
        let disabled: Vec<_> = buttons.iter().filter(|button| !button.is_sensitive()).collect();
        assert_eq!(disabled.len(), 1, "˄");
        for button in disabled {
            assert_dimmed_once(button, css_colour(colour), theme);
        }
    }
}

/// The pill is one Tab stop, its first button; ← → Home and End move the
/// keyboard and the stop between its buttons (§7).
///
/// parity: PROP-012
#[gtk::test]
fn the_pill_is_one_tab_stop_with_the_arrows_inside() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1600, 1000));
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    test.select_named("Harbor.png");
    wait_until("the pill", || pane.shown_pill().is_some());
    let pill = pane.shown_pill().expect("a pill");
    let (buttons, stops) = pill.stops;
    let usable: Vec<gtk::Button> = pill
        .buttons
        .iter()
        .filter(|button| button.is_sensitive())
        .cloned()
        .collect();
    assert_eq!(buttons, usable, "every button it shows");
    assert_eq!(stops, buttons[..1], "one Tab stop, the first");
    assert!(buttons[0].grab_focus());
    let key = |key: gdk::Key| press_on(&pill.corner, None, key, gdk::ModifierType::empty());
    assert!(key(gdk::Key::Right));
    assert!(buttons[1].has_focus(), "→ goes to the next");
    assert_eq!(
        pane.shown_pill().expect("a pill").stops.1,
        buttons[1..2],
        "and it is the stop"
    );
    assert!(key(gdk::Key::End));
    assert!(
        buttons.last().is_some_and(WidgetExt::has_focus),
        "End to the last"
    );
    assert!(key(gdk::Key::Home));
    assert!(buttons[0].has_focus(), "Home to the first");
    assert!(
        !key(gdk::Key::Left) || buttons[0].has_focus(),
        "← stays at the first"
    );
}

/// The pill shows while the pointer is over its own place or 12 px around
/// it, not over the rest of the preview (owner), and fades 1 s after it
/// leaves, unless the keyboard is in it (§6); with motion reduced it shows
/// and fades at once.
///
/// parity: PROP-012
#[gtk::test]
fn the_pill_shows_over_its_own_place_and_fades_after_it() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1600, 1000));
    let test = preview_window(&fixture);
    let mut pointer = Pointer::connect();
    let pane = test.window.details_pane().clone();
    test.select_named("Harbor.png");
    wait_until("the pill", || pane.shown_pill().is_some());
    let corner = pane.shown_pill().expect("a pill").corner;
    let away = on_screen(&mut pointer, test.window.folder_pane(), (0.5, 0.5));
    pointer.move_to(away.0, away.1);
    wait_for(Duration::from_millis(1300));
    assert!(corner.has_css_class("idle"), "faded with the pointer elsewhere");
    assert!(!corner.can_target(), "and takes no clicks");

    // The faded pill keeps its place, which the pointer's is told from.
    let left_middle = on_screen(&mut pointer, &corner, (0.0, 0.5));
    let middle = on_screen(&mut pointer, &corner, (0.5, 0.5));
    let over = on_screen(&mut pointer, &pane, (0.3, 0.3));
    pointer.move_to(over.0, over.1);
    wait_for(Duration::from_millis(400));
    assert!(corner.has_css_class("idle"), "not over the preview's middle");
    pointer.move_to(left_middle.0 - 20, left_middle.1);
    wait_for(Duration::from_millis(400));
    assert!(corner.has_css_class("idle"), "nor 20 px beside it");
    pointer.move_to(left_middle.0 - 6, left_middle.1);
    wait_until("shown 6 px beside it", || !corner.has_css_class("idle"));
    pointer.move_to(middle.0, middle.1);
    wait_for_frames(&test.window, 2);
    assert!(!corner.has_css_class("idle"), "and over it");
    assert!(corner.can_target());
    pointer.move_to(over.0, over.1);
    wait_for(Duration::from_millis(400));
    assert!(!corner.has_css_class("idle"), "it stays a second");
    wait_until("faded", || corner.has_css_class("idle"));

    // The keyboard in it keeps it, the pointer elsewhere.
    let stop = pane.shown_pill().expect("a pill").stops.1[0].clone();
    assert!(stop.grab_focus());
    wait_until("shown for the keyboard", || !corner.has_css_class("idle"));
    // The pointer passing over it and leaving it again.
    pointer.move_to(middle.0, middle.1);
    wait_for(Duration::from_millis(200));
    pointer.move_to(away.0, away.1);
    wait_for(Duration::from_millis(1300));
    assert!(!corner.has_css_class("idle"), "kept while the keyboard is in it");
    assert!(!corner.has_css_class("still"), "it fades with motion allowed");

    let _still = super::tab_dragging::AnimationsOff::new();
    test.window.folder_pane().focus_view();
    wait_until("gone with the keyboard", || corner.has_css_class("idle"));
    pointer.move_to(middle.0, middle.1);
    wait_until("shown again", || !corner.has_css_class("idle"));
    assert!(corner.has_css_class("still"), "no fade with motion reduced");
}

/// In the Details pane the pill lies within the picture, not on the bands
/// above and below it.
///
/// parity: PROP-012
#[gtk::test]
fn the_pill_lies_within_the_details_panes_picture() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Tower.png", (1000, 1600));
    let test = laid_out_with_details_pane(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let pane = test.window.details_pane().clone();
    test.select_named("Tower.png");
    wait_until("the pill", || pane.shown_pill().is_some());
    wait_for_frames(&test.window, 3);
    let corner = pane.shown_pill().expect("a pill").corner;
    let picture = descendants::<gtk::Picture>(&pane)
        .into_iter()
        .find(WidgetExt::is_mapped)
        .expect("the picture");
    let place = |widget: &gtk::Widget| widget.compute_bounds(&pane).expect("laid out");
    let (pill, shown) = (place(corner.upcast_ref()), place(picture.upcast_ref()));
    assert!(shown.contains_rect(&pill), "{pill:?} within {shown:?}");
}

/// A recording in the pane plays with the compact bar: on two rows in a
/// pane narrower than 296 px, ▶ · "0:42 / 2:18" · Volume · "…" under the
/// position, the times in "…" too below 200 px, on one row in a wider
/// one (§3.2). It is one Tab stop, with the arrows between its buttons. A
/// video is as tall as its shape needs at the pane's width, and its frames
/// are asked for at that width again once the pane was resized.
///
/// parity: PROP-012
#[gtk::test]
fn a_recording_in_the_pane_has_the_compact_bar() {
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = laid_out_with_details_pane(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let pane = test.window.details_pane().clone();
    pane.give_width(262);
    test.select_named("Harbor.ogv");
    wait_until("the compact bar", || pane.media_bar_shown().is_some());
    // The length shows once it is known.
    wait_until("two rows with the times", || {
        pane.media_bar_shown().is_some_and(|bar| {
            !bar.one_row
                && bar
                    .inline_times
                    .as_deref()
                    .is_some_and(|times| times.ends_with(" / 0:30"))
        })
    });
    let bar = pane.media_bar_shown().expect("the bar");
    assert!(!bar.times, "not beside the position");
    let inline = bar.inline_times.clone().expect("the times beside Play");
    assert!(
        inline.starts_with("0:") && inline.ends_with(" / 0:30"),
        "{inline:?}"
    );
    assert_eq!(
        bar.more_rows,
        ["Back 10 seconds", "Forward 10 seconds", "Copy timestamp"]
    );
    let (buttons, stops) = bar.stops.clone();
    assert_eq!(stops, buttons[..1], "one Tab stop, Play");
    assert_eq!(buttons[0], bar.play);
    assert!(bar.play.grab_focus());
    assert!(press_on(
        &bar.widget,
        None,
        gdk::Key::Right,
        gdk::ModifierType::empty()
    ));
    assert!(buttons[1].has_focus(), "→ goes on to Volume");

    pane.give_width(180);
    wait_until("the times in …", || {
        pane.media_bar_shown()
            .is_some_and(|bar| bar.inline_times.is_none() && bar.more_rows.len() == 4)
    });
    let bar = pane.media_bar_shown().expect("the bar");
    assert!(
        bar.more_rows[0].starts_with("0:") && bar.more_rows[0].ends_with(" / 0:30"),
        "{:?}",
        bar.more_rows
    );
    assert_eq!(
        bar.more_rows[1..],
        ["Back 10 seconds", "Forward 10 seconds", "Copy timestamp"]
    );
    assert!(pane
        .shown_players()
        .iter()
        .any(|(video, _)| video.has_css_class("pane-video")));

    pane.give_width(420);
    // The time left shows once the length is known.
    wait_until("one row with the times", || {
        pane.media_bar_shown().is_some_and(|bar| bar.one_row && bar.times)
    });
    let bar = pane.media_bar_shown().expect("the bar");
    assert_eq!(
        bar.more_rows,
        ["Back 10 seconds", "Forward 10 seconds", "Copy timestamp"]
    );
    let (video, stream) = pane.shown_players().pop().expect("the player");
    wait_until("a 4:3 video's height", || {
        (video.height() - video.width() * 3 / 4).abs() <= 1
    });
    let player = stream
        .clone()
        .downcast::<PlayerStream>()
        .expect("the app's player");
    let width = u32::try_from(video.width() * video.scale_factor()).expect("a width");
    wait_until("frames for the new width", || {
        player.frame_room().0.abs_diff(width) <= 2
    });
    bar.play.emit_clicked();
    wait_until("it plays", || stream.is_playing() || stream.error().is_some());
}

/// Off, as Pure Windows mode turns it, the panes have no pill and play a
/// recording with the desktop's controls; the zoom's badge shows the level
/// again, and Expand is back in the preview's top right.
///
/// parity: PROP-012
#[gtk::test]
fn without_the_panes_controls_there_is_no_pill_or_compact_bar() {
    let fixture = Fixture::standard();
    write_picture(&fixture, "Harbor.png", (1600, 1000));
    super::preview_player::write_clip(&fixture.path("Quay.ogv"), 30);
    let test = preview_window(&fixture);
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        preview_pane_controls: Some(false),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    let pane = test.window.details_pane().clone();
    test.select_named("Harbor.png");
    wait_until("the expand button", || pane.expand_button().is_some());
    assert!(pane.shown_pill().is_none(), "no pill");
    let expand = pane.expand_button().expect("Expand");
    let corner = expand.parent().expect("its place");
    assert_eq!(corner.valign(), gtk::Align::Start, "at the top right, as before");
    wait_until("the picture", || pane.preview_picture_size().is_some());
    assert!(pane.zoom().zoom_in());
    assert_eq!(
        pane.zoom_badge().as_deref(),
        Some("125\u{a0}%"),
        "the badge says so"
    );

    test.activate("details-pane", None);
    test.select_named("Quay.ogv");
    wait_until("the desktop's player", || {
        pane.shown_players()
            .iter()
            .any(|(video, _)| video.is::<gtk::Video>())
    });
    assert!(pane.media_bar_shown().is_none(), "no compact bar");
}
