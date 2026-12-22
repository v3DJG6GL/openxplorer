// SPDX-License-Identifier: AGPL-3.0-only
//! What a preview shows while its file loads (#77): the page before for
//! 150 ms at most, then the new file's thumbnail or icon, a ring at half a
//! second and words at two; the page replaces it all at once. Every file
//! is a fictional one the test writes.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use gtk::gdk;
use gtk::prelude::*;

use super::details_preview::write_thumbnail;
use super::enlarged_preview::{press, LaterReads};
use super::preview_zoom::write_picture;
use super::quick_preview::focus_item;
use crate::icons::Art;
use crate::test_support::harness::{wait_for, wait_until, Fixture, TestWindow};
use crate::window::preview_controls::PreviewControls;
use crate::window::preview_loading::{LoadingView, Placement, Subject, HOLD};
use crate::window::quick_preview::Shows;

/// A loading view of its own, 400 px square, in a window.
fn view_in_window() -> (gtk::Window, LoadingView) {
    let view = LoadingView::default();
    let window = gtk::Window::builder()
        .default_width(400)
        .default_height(400)
        .child(&view)
        .build();
    window.present();
    wait_until("laid out", || view.width() > 0);
    (window, view)
}

fn icon_only() -> Subject {
    Subject {
        art: Art::Folder,
        thumbnail: None,
    }
}

/// Held for 150 ms, the view then shows the file's icon; the ring comes
/// at half a second, the words at two; once the page is there nothing
/// stays and nothing waits.
///
/// parity: VIEW-070
#[gtk::test]
fn the_loading_view_shows_its_moments_in_turn() {
    let (window, view) = view_in_window();
    let start = Instant::now();
    view.begin(icon_only(), Some(start + HOLD));
    wait_for(Duration::from_millis(100));
    assert!(!view.is_shown(), "the page before still shows at 100 ms");
    wait_until("shown after 150 ms", || view.is_shown());
    assert!(start.elapsed() >= HOLD);
    let icon = view.icon_bounds().expect("the icon");
    wait_for(Duration::from_millis(300).saturating_sub(start.elapsed()));
    assert!(!view.shows().1, "no ring at 300 ms");
    wait_until("the ring", || view.shows().1);
    assert!(start.elapsed() >= Duration::from_millis(500));
    assert_eq!(view.shows().2, "", "no words before two seconds");
    view.converts();
    wait_until("the words", || !view.shows().2.is_empty());
    assert!(start.elapsed() >= Duration::from_secs(2));
    assert_eq!(view.shows().2, "Loading preview…");
    assert_eq!(view.shows().3, "The first time takes a little longer.");
    assert_eq!(view.icon_bounds(), Some(icon), "the icon never moves");

    assert!(view.fail(false));
    assert_eq!(view.icon_bounds(), Some(icon), "nor when nothing can be shown");
    assert_eq!(
        view.shows(),
        (false, false, "No preview available.".to_owned(), String::new())
    );
    assert!(!view.waits(), "nothing waits after a failure");

    view.begin(icon_only(), None);
    assert!(view.is_shown(), "nothing before: at once");
    view.done();
    assert!(!view.is_loading());
    assert!(!view.waits(), "nothing waits once the page is there");
    assert_eq!(view.shows(), (false, false, String::new(), String::new()));
    window.destroy();
}

/// With the desktop's animations off the ring stands still and has its
/// words as it shows.
///
/// parity: VIEW-070
#[gtk::test]
fn a_still_ring_has_its_words_at_once() {
    let settings = gtk::Settings::default().expect("settings");
    settings.set_gtk_enable_animations(false);
    let (window, view) = view_in_window();
    view.begin(icon_only(), None);
    wait_until("the ring", || view.shows().1);
    assert_eq!(view.shows().2, "Loading preview…");
    settings.set_gtk_enable_animations(true);
    window.destroy();
}

/// A picture whose thumbnail the shared cache holds, written for the file
/// as it is: its URI and the time it was changed, in seconds.
fn cached_picture(fixture: &Fixture, name: &str) -> (String, u64) {
    write_picture(fixture, name, (60, 40));
    let uri = fixture.uri_of(name);
    write_thumbnail(&uri, &fixture.path(name));
    (uri, modified(fixture, name))
}

fn modified(fixture: &Fixture, name: &str) -> u64 {
    let changed = std::fs::metadata(fixture.path(name))
        .and_then(|metadata| metadata.modified())
        .expect("the file's time");
    changed.duration_since(UNIX_EPOCH).expect("after 1970").as_secs()
}

const PICTURE: Placement = Placement::Picture { margin: 12, own: None };

/// Looks up the cache's thumbnail of `uri` as of `modified` for the
/// loading under way in `view`; whether it was drawn, once answered.
fn look_up(view: &LoadingView, uri: &str, modified: u64) -> bool {
    let answer = Rc::new(Cell::new(None));
    view.look_up_thumbnail(uri, Some(modified), PICTURE, {
        let answer = Rc::clone(&answer);
        move |drawn| answer.set(Some(drawn))
    });
    wait_until("the cache's answer", || answer.get().is_some());
    answer.get() == Some(true)
}

/// A file no view keeps a thumbnail of shows the one the shared cache
/// holds of its current version, read in time, in the icon's place; with
/// none, or only one of the file before it was replaced, its icon stays.
///
/// parity: VIEW-070
#[gtk::test]
fn a_cached_thumbnail_takes_the_icon_s_place_when_it_is_current() {
    let fixture = Fixture::empty();
    let (uri, at) = cached_picture(&fixture, "Harbor.png");
    let (window, view) = view_in_window();

    view.begin(icon_only(), None);
    assert!(!view.shows_thumbnail(), "the icon first");
    assert!(look_up(&view, &uri, at), "found");
    assert!(view.shows_thumbnail() && view.shows().0, "drawn");
    assert!(view.icon_bounds().is_none(), "in the icon's place");

    write_picture(&fixture, "Lighthouse.png", (60, 40));
    view.begin(icon_only(), None);
    let missing = fixture.uri_of("Lighthouse.png");
    assert!(!look_up(&view, &missing, modified(&fixture, "Lighthouse.png")), "missing");
    assert!(!view.shows_thumbnail() && !view.shows().0);

    // The file replaced since: the cache's entry is of the one before.
    view.begin(icon_only(), None);
    assert!(!look_up(&view, &uri, at + 60), "stale");
    assert!(!view.shows_thumbnail() && !view.shows().0);
    window.destroy();
}

/// A cached thumbnail read after the page is there draws nothing, and
/// one read after the ring showed under the icon leaves the icon, so
/// nothing moves.
///
/// parity: VIEW-070
#[gtk::test]
fn a_cached_thumbnail_read_too_late_changes_nothing() {
    let fixture = Fixture::empty();
    let (uri, at) = cached_picture(&fixture, "Harbor.png");
    let (window, view) = view_in_window();

    view.begin(icon_only(), None);
    let answer = Rc::new(Cell::new(None));
    view.look_up_thumbnail(&uri, Some(at), PICTURE, {
        let answer = Rc::clone(&answer);
        move |drawn| answer.set(Some(drawn))
    });
    view.done();
    wait_until("the cache's answer", || answer.get().is_some());
    assert_eq!(answer.get(), Some(false), "after the content");
    assert!(!view.is_loading() && !view.shows_thumbnail());

    view.begin(icon_only(), None);
    wait_until("the ring", || view.shows().1);
    let icon = view.icon_bounds();
    assert!(!look_up(&view, &uri, at), "after the ring");
    assert!(!view.shows_thumbnail());
    assert_eq!(view.icon_bounds(), icon, "the icon stays where it was");
    window.destroy();
}

/// Two pictures, read a second late, so the loading view can be seen.
fn two_pictures() -> (Fixture, TestWindow) {
    let fixture = Fixture::empty();
    write_picture(&fixture, "1 Harbor.png", (600, 400));
    write_picture(&fixture, "2 Lighthouse.png", (400, 600));
    let test = TestWindow::open(&fixture.uri());
    (fixture, test)
}

/// Quick preview keeps the picture before for 150 ms when the next one
/// is slow, then shows the next one's loading view with its bar's
/// controls off and in their places; its content's keys do nothing
/// meanwhile, and the picture replaces it all.
///
/// parity: VIEW-070
#[gtk::test]
fn quick_preview_shows_the_next_file_loading_after_a_moment() {
    let (_fixture, test) = two_pictures();
    focus_item(&test, 0);
    press_key_space(&test);
    wait_until("the first picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let later = LaterReads::new();
    let place = |test: &TestWindow| {
        test.window
            .with_quick_preview_controls(|controls: &PreviewControls| {
                let (_, next) = controls.step_buttons();
                next.compute_bounds(controls.widget()).map(|bounds| bounds.x())
            })
            .flatten()
    };
    let before = place(&test);
    let start = Instant::now();
    assert!(press(&test, gdk::Key::Right));
    wait_for(Duration::from_millis(100));
    assert_eq!(
        test.window.quick_preview_shows(),
        Some(Shows::Picture),
        "kept at 100 ms"
    );
    wait_until("the loading view", || {
        test.window.quick_preview_shows() == Some(Shows::Loading)
    });
    assert!(start.elapsed() >= HOLD);
    let (loading, view) = test.window.quick_preview_loading().expect("the card");
    assert!(loading && view.is_shown());
    assert!(
        test.window
            .with_quick_preview_controls(PreviewControls::is_loading)
            .expect("the bar"),
        "the content's controls are off"
    );
    assert!(
        test.window
            .with_quick_preview_controls(|controls: &PreviewControls| {
                controls.shows_zoom() && controls.level_and_fit().0.label() == "Fit"
            })
            .expect("the bar"),
        "the zoom keeps its place, at Fit"
    );
    let zoom = test.window.quick_preview_zoom().expect("the zoom").level();
    press(&test, gdk::Key::Up);
    assert_eq!(
        test.window.quick_preview_zoom().expect("the zoom").level(),
        zoom,
        "↑ waits"
    );
    assert_eq!(place(&test), before, "› keeps its place");
    drop(later);
    wait_until("the second picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    assert!(!view.is_loading());
    assert!(!test
        .window
        .with_quick_preview_controls(PreviewControls::is_loading)
        .expect("the bar"));
    assert_eq!(place(&test), before, "› keeps its place after");
}

/// Quick preview's loading view shows the next picture's thumbnail from
/// the shared cache when no view keeps one in memory.
///
/// parity: VIEW-070
#[gtk::test]
fn quick_preview_shows_a_cached_thumbnail_while_the_next_picture_loads() {
    let (fixture, test) = two_pictures();
    let next = fixture.uri_of("2 Lighthouse.png");
    write_thumbnail(&next, &fixture.path("2 Lighthouse.png"));
    focus_item(&test, 0);
    press_key_space(&test);
    wait_until("the first picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let _later = LaterReads::new();
    crate::thumbnails::forget_kept_previews();
    assert!(press(&test, gdk::Key::Right));
    wait_until("the loading view", || {
        test.window.quick_preview_shows() == Some(Shows::Loading)
    });
    let (_, view) = test.window.quick_preview_loading().expect("the card");
    wait_until("the cached thumbnail", || view.shows().0);
    assert!(!view.shows().1, "before the ring");
}

/// Ten steps in a second never show a ring and always the file stepped
/// to; stepping back within 150 ms changes nothing.
///
/// parity: VIEW-070
#[gtk::test]
fn stepping_fast_shows_no_ring_and_back_changes_nothing() {
    let (_fixture, test) = two_pictures();
    focus_item(&test, 0);
    press_key_space(&test);
    wait_until("the first picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let _later = LaterReads::new();
    assert!(press(&test, gdk::Key::Right));
    wait_for(Duration::from_millis(50));
    assert!(press(&test, gdk::Key::Left));
    wait_for(Duration::from_millis(250));
    assert_eq!(
        test.window.quick_preview_shows(),
        Some(Shows::Picture),
        "back within 150 ms: still the first picture"
    );
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("1 Harbor.png"));

    let (_, view) = test.window.quick_preview_loading().expect("the card");
    for step in 0..10 {
        let key = if step % 2 == 0 {
            gdk::Key::Right
        } else {
            gdk::Key::Left
        };
        assert!(press(&test, key));
        wait_for(Duration::from_millis(100));
        assert!(!view.shows().1, "no ring while stepping");
    }
}

fn press_key_space(test: &TestWindow) {
    super::selection::press_key(test, gdk::Key::space, gdk::ModifierType::empty());
}
