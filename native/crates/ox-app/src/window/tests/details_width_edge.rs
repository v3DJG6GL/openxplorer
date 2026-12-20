// SPDX-License-Identifier: AGPL-3.0-only
//! The details and Preview panes' left edge (PROP-041): the keys move it
//! within its limits and save the width for every window, Home and the
//! "Sidebar and column widths" reset return the window's own width, a
//! double-click fits the pane to its contents unless Settings turns that
//! off, a narrower window shows less of a wide pane, screen readers read
//! it as a separator with a value, and a wider pane shows a picture of
//! the content larger.

use gtk::gdk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::test_support::harness::{wait_for_frames, wait_until, Fixture, TestWindow};
use crate::window::details_pane::{LEAST_PANE_WIDTH, PANE_WIDTH};

/// A window wide enough for a wide pane, showing the Details pane with a
/// file selected, laid out.
fn window_with_pane(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    // The double-click fit on, whatever a test before left.
    if !test
        .context
        .settings_data()
        .preferences
        .pane_edge_double_click_fits
    {
        test.change_preferences(&ox_core::settings::PreferencesUpdate {
            pane_edge_double_click_fits: Some(true),
            ..ox_core::settings::PreferencesUpdate::default()
        });
    }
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

/// A double-click on the edge gives the pane the width of its contents
/// and saves it; Settings' "Sidebar and column widths" reset returns the
/// pane to the width the window gives it.
///
/// parity: PROP-041
#[gtk::test]
fn a_double_click_fits_and_the_layout_reset_returns_the_windows_width() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let pane = test.window.details_pane();
    assert!(pane.press_on_width_edge(gdk::Key::Left, true));
    wait_until("the width to be saved", || saved(&test).is_some());

    pane.double_click_width_edge();
    let fitted = pane.chosen_width().expect("a fitted width");
    wait_until("the fitted width to be saved", || {
        saved(&test) == u32::try_from(fitted).ok()
    });
    wait_until("the pane to take it", || drawn_width(pane) == fitted);
    let widest = test.window.widest_details_pane();
    assert!(
        cut_values(pane).is_empty() || fitted == widest,
        "every value shows whole: {:?}",
        cut_values(pane)
    );

    assert!(pane.press_on_width_edge(gdk::Key::Left, true));
    wait_until("the width to be saved", || saved(&test).is_some());
    test.window.reset_layout();
    wait_until("the reset to clear the width", || saved(&test).is_none());
    assert_eq!(pane.chosen_width(), None);
    wait_until("the pane to narrow", || drawn_width(pane) == PANE_WIDTH);
}

/// A real double-click on the edge, whose drag claims every press, fits
/// a pane too narrow for its values to them and saves the width; a shake
/// of the hand after the second press changes nothing. With the setting
/// off a double-click does nothing, as in Windows 11, and a press and
/// drag still resizes the pane.
///
/// parity: PROP-041
#[gtk::test]
fn a_real_double_click_on_the_edge_fits_the_pane_to_its_contents() {
    use std::time::Duration;

    use super::right_drag::{HOLD, PROBE};
    use crate::test_support::harness::wait_for;
    use crate::test_support::pointer::{screen_point, Button, Pointer};

    let fixture = Fixture::standard();
    let mut pointer = Pointer::connect();
    let test = window_with_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let pane = test.window.details_pane();
    edge_to(&test, LEAST_PANE_WIDTH);
    wait_until("the width to be saved", || {
        saved(&test) == u32::try_from(LEAST_PANE_WIDTH).ok()
    });
    wait_for_frames(&test.window, 3);
    assert!(!cut_values(pane).is_empty(), "values cut short at 180 pixels");
    let edge = pane.width_edge();
    let on_edge = |pointer: &mut Pointer| {
        let bounds = edge.compute_bounds(&edge).expect("a shown edge has bounds");
        let middle = (f64::from(bounds.width() / 2.0), f64::from(bounds.height() / 2.0));
        screen_point(pointer, &edge, middle, PROBE)
    };

    let at = on_edge(&mut pointer);
    wait_for(Duration::from_millis(700));
    pointer.move_to(at.0, at.1);
    pointer.double_tap(Button::Primary);
    pointer.glide(at, (at.0 - 30, at.1), 6);
    wait_for(HOLD);
    let fitted = pane.chosen_width().expect("a fitted width");
    assert!(fitted > LEAST_PANE_WIDTH, "wider for the values: {fitted}");
    wait_until("the fitted width to be saved", || {
        saved(&test) == u32::try_from(fitted).ok()
    });
    wait_until("the pane to take it", || drawn_width(pane) == fitted);
    let widest = test.window.widest_details_pane();
    assert!(
        cut_values(pane).is_empty() || fitted == widest,
        "every value shows whole: {:?}",
        cut_values(pane)
    );

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        pane_edge_double_click_fits: Some(false),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    edge_to(&test, LEAST_PANE_WIDTH);
    wait_until("the narrow width to be saved", || {
        saved(&test) == u32::try_from(LEAST_PANE_WIDTH).ok()
    });
    let at = on_edge(&mut pointer);
    wait_for(Duration::from_millis(700));
    pointer.move_to(at.0, at.1);
    pointer.double_tap(Button::Primary);
    wait_for(HOLD);
    assert_eq!(
        pane.chosen_width(),
        Some(LEAST_PANE_WIDTH),
        "with the setting off, as in Windows, nothing"
    );

    let from = on_edge(&mut pointer);
    wait_for(Duration::from_millis(700));
    pointer.move_to(from.0, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, (from.0 - 60, from.1), 12);
    wait_for(HOLD);
    pointer.release(Button::Primary);
    let wider = pane.chosen_width().expect("a dragged width");
    assert!(
        wider > LEAST_PANE_WIDTH + 40,
        "the edge follows the pointer: {wider}"
    );
    wait_until("the dragged width to be saved", || {
        saved(&test) == u32::try_from(wider).ok()
    });

    // The tests share their settings: the next one starts without them.
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        pane_edge_double_click_fits: Some(true),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    clear_width(&test);
}

/// A pane far wider than its contents narrows to them on a double-click:
/// Share and Properties, at the pane's start, do not hold it at its
/// width. The fit from the widest pane is the fit from the narrowest,
/// what the contents need, so the test holds whatever the fixture's
/// folder path, the widest value, is: when the pane can hold it, the fit
/// narrows, and nothing is cut short; a path too long for any pane gives
/// the widest pane both times.
///
/// parity: PROP-041
#[gtk::test]
fn a_double_click_narrows_a_pane_wider_than_its_contents() {
    let fixture = Fixture::standard();
    let test = window_with_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let pane = test.window.details_pane();
    assert!(test.window.sidebar_resizer().request_value(140.0));
    wait_for_frames(&test.window, 3);
    let widest = test.window.widest_details_pane();

    edge_to(&test, LEAST_PANE_WIDTH);
    wait_for_frames(&test.window, 3);
    pane.double_click_width_edge();
    let needed = pane.chosen_width().expect("a fitted width");

    edge_to(&test, widest);
    wait_for_frames(&test.window, 3);
    pane.double_click_width_edge();
    let fitted = pane.chosen_width().expect("a fitted width");
    assert_eq!(
        fitted, needed,
        "from {widest} the fit is the same as from {LEAST_PANE_WIDTH}"
    );
    wait_until("the pane to take it", || drawn_width(pane) == fitted);
    if fitted < widest {
        assert!(cut_values(pane).is_empty(), "{:?}", cut_values(pane));
    }
}

/// The fit to a picture keeps its width when double-clicked again: in a
/// preview as tall as its content needs, which grows with the pane, a
/// picture counts for nothing, and in a preview the user gave a height,
/// it fills the pane across at that height by its own shape, not the
/// shape of the picture decoded for the pane, which is rounded to its
/// pixels and read again at the fitted width.
///
/// parity: PROP-041
#[gtk::test]
fn a_second_double_click_keeps_the_fit_to_a_picture() {
    let fixture = Fixture::standard();
    let photo = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 1920, 1080)
        .expect("a picture");
    photo.fill(0x3366_99ff);
    photo.savev(fixture.path("Wide.png"), "png", &[]).expect("png");
    let test = window_with_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let pane = test.window.details_pane();
    test.select_named("Wide.png");
    wait_until("the photo's picture", || pane.shown_picture_size().is_some());
    wait_for_frames(&test.window, 3);
    let fit_twice = || {
        let mut widths = Vec::new();
        for _ in 0..2 {
            pane.double_click_width_edge();
            let width = pane.chosen_width().expect("a fitted width");
            wait_until("the pane to take the fit", || drawn_width(pane) == width);
            wait_for_frames(&test.window, 3);
            widths.push(width);
        }
        widths
    };
    let automatic = fit_twice();
    assert_eq!(automatic[0], automatic[1], "automatic height: {automatic:?}");

    assert!(pane.press_on_divider(gdk::Key::Down, true));
    // Tall enough that the picture is wider than the Details rows, short
    // enough that its fit stays under the widest pane, which would hide a
    // fit that moves.
    while pane.preview_height().is_some_and(|height| height > 420) {
        assert!(pane.press_on_divider(gdk::Key::Up, false));
    }
    while pane.preview_height().is_some_and(|height| height < 410) {
        assert!(pane.press_on_divider(gdk::Key::Down, false));
    }
    let height = pane.preview_height().expect("a chosen height");
    wait_for_frames(&test.window, 3);
    let chosen = fit_twice();
    assert_eq!(chosen[0], chosen[1], "chosen height {height}: {chosen:?}");
    // 1920 by 1080 across the pane at the chosen height, inside the
    // picture's bands, one pixel short of the pane inside its border.
    let across = ((height - 33) * 1920 + 1079) / 1080 + 2;
    let widest = test.window.widest_details_pane();
    assert!(across < widest, "{across} under the widest pane, {widest}");
    assert_eq!(chosen[0], across, "the picture across at {height}");
}

/// The Preview pane is fitted to its picture at the pane's height, and
/// with text, which has no width of its own, returns to the width the
/// window gives it.
///
/// parity: PROP-041
#[gtk::test]
fn the_preview_pane_fits_its_picture_and_text_returns_the_windows_width() {
    let fixture = Fixture::standard();
    // A shape no decoded size keeps to the pixel.
    let photo = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 1001, 2000)
        .expect("a picture");
    photo.fill(0x3366_99ff);
    photo.savev(fixture.path("Tall.png"), "png", &[]).expect("png");
    let test = window_with_pane(&fixture);
    let _restore = test.restore_pane_layout_on_drop();
    let pane = test.window.details_pane();
    test.activate("preview-pane", None);
    test.select_named("Tall.png");
    wait_until("the picture", || pane.preview_picture_size().is_some());
    wait_for_frames(&test.window, 3);

    pane.double_click_width_edge();
    let fitted = pane.chosen_width().expect("a fitted width");
    // The picture's own shape at the pane's height inside its 12-pixel
    // margins, with the margins and the border.
    let across = ((pane.height() - 24) * 1001 + 1999) / 2000 + 24 + 1;
    let widest = test.window.widest_details_pane();
    assert_eq!(fitted, across.clamp(LEAST_PANE_WIDTH, widest));
    wait_until("the fitted width to be saved", || {
        saved(&test) == u32::try_from(fitted).ok()
    });
    // Read again for the fitted width, the picture keeps the fit.
    wait_until("the pane to take the fit", || drawn_width(pane) == fitted);
    wait_for_frames(&test.window, 3);
    pane.double_click_width_edge();
    assert_eq!(pane.chosen_width(), Some(fitted), "a second double-click");

    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    pane.double_click_width_edge();
    assert_eq!(pane.chosen_width(), None, "the window's width");
    wait_until("the width to be cleared", || saved(&test).is_none());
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

/// The Details values the pane cuts short with "…".
fn cut_values(pane: &crate::window::details_pane::DetailsPane) -> Vec<String> {
    crate::test_support::harness::descendants::<gtk::Label>(pane)
        .into_iter()
        .filter(|label| label.is_drawable() && label.layout().is_ellipsized())
        .map(|label| label.text().to_string())
        .collect()
}

/// How wide the pane is drawn, its border included, as its width is
/// asked for.
fn drawn_width(pane: &crate::window::details_pane::DetailsPane) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "pane widths are small")]
    pane.compute_bounds(pane)
        .map_or(0, |bounds| bounds.width().round() as i32)
}
