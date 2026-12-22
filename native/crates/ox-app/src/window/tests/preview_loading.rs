// SPDX-License-Identifier: AGPL-3.0-only
//! What a preview shows while its file loads (#77): the page before for
//! 150 ms at most, then the new file's thumbnail or icon, a ring at half a
//! second and words at two; the page replaces it all at once. Every file
//! is a fictional one the test writes.

use std::time::{Duration, Instant, UNIX_EPOCH};

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::details_preview::write_thumbnail;
use super::enlarged_preview::{press, LaterReads};
use super::enlarged_preview_look::draws_board;
use super::preview_zoom::write_picture;
use super::quick_preview::focus_item;
use crate::icons::Art;
use crate::media_details::tests::{gstreamer_lock, write_song};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pdfs;
use crate::thumbnails::documents;
use crate::window::preview_controls::PreviewControls;
use crate::window::preview_loading::{LoadingView, Placement, Subject, HOLD, RING_AFTER};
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

const PICTURE: Placement = Placement::Picture {
    margin: 12,
    own: None,
};

/// Looks up the cache's thumbnail of `uri` as of `modified` for the
/// loading under way in `view`; whether it was drawn, once answered.
fn look_up(view: &LoadingView, uri: &str, modified: u64) -> bool {
    let answers = view.cache_answers();
    view.look_up_thumbnail(uri, Some(modified), PICTURE);
    wait_until("the cache's answer", || view.cache_answers() > answers);
    view.shows_thumbnail()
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
    assert!(
        !look_up(&view, &missing, modified(&fixture, "Lighthouse.png")),
        "missing"
    );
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
    let answers = view.cache_answers();
    view.look_up_thumbnail(&uri, Some(at), PICTURE);
    view.done();
    wait_until("the cache's answer", || view.cache_answers() > answers);
    assert!(!view.is_loading() && !view.shows_thumbnail(), "after the content");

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
    // From the start, so the next picture is not read ahead either.
    let later = LaterReads::new();
    focus_item(&test, 0);
    press_key_space(&test);
    wait_until("the first picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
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
    let (_, view) = test.window.quick_preview_loading().expect("the card");
    let until = view.moments().1.expect("the view waits");
    assert!(until >= start + HOLD, "held 150 ms from the step");
    // Until then, by the view's own clock, the picture stays whenever the
    // test gets to look; then the loading view takes its place.
    loop {
        let (now, shows) = (Instant::now(), test.window.quick_preview_shows());
        if now < until {
            assert_eq!(shows, Some(Shows::Picture), "kept at {:?}", now - start);
        } else if shows == Some(Shows::Loading) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "the loading view: {shows:?}"
        );
        wait_for(Duration::from_millis(5));
    }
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

/// A picture's thumbnail lies on the checkerboard only in Quick preview
/// and only if something shows through it, as the picture then will, so
/// neither comes or goes as the picture takes its place (#116).
///
/// parity: PROP-012
#[gtk::test]
fn a_transparent_picture_s_thumbnail_lies_on_the_checkerboard() {
    let texture = |alpha: u8| {
        let pixels = glib::Bytes::from_owned([0x20, 0x20, 0x20, alpha].repeat(16 * 16));
        gdk::MemoryTexture::new(16, 16, gdk::MemoryFormat::R8g8b8a8, &pixels, 64).upcast::<gdk::Texture>()
    };
    let picture = Placement::Picture { margin: 0, own: None };
    let shows_board = |on_board: bool, alpha: u8, placement: Placement| {
        let (window, view) = view_in_window();
        if on_board {
            view.put_pictures_on_board();
        }
        let subject = Subject {
            thumbnail: Some((texture(alpha), placement)),
            ..icon_only()
        };
        view.begin(subject, None);
        wait_until("the thumbnail", || view.shows().0);
        wait_for_frames(&window, 2);
        let board = draws_board(&view);
        window.destroy();
        board
    };
    assert!(shows_board(true, 0, picture), "a clear one");
    assert!(!shows_board(true, 0xff, picture), "an opaque one with alpha");
    assert!(!shows_board(true, 0, Placement::Video), "a video");
    assert!(!shows_board(false, 0, picture), "in a pane");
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
    // From the start, so the next picture is not read ahead either.
    let _later = LaterReads::new();
    focus_item(&test, 0);
    press_key_space(&test);
    wait_until("the first picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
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
    // From the start, so the next picture is not read ahead either.
    let _later = LaterReads::new();
    focus_item(&test, 0);
    press_key_space(&test);
    let first_picture = || {
        wait_until("the first picture", || {
            test.window.quick_preview_shows() == Some(Shows::Picture)
                && test
                    .window
                    .quick_preview_loading()
                    .is_some_and(|(loading, _)| !loading)
        });
    };
    first_picture();
    let (_, view) = test.window.quick_preview_loading().expect("the card");
    // Back about 50 ms later, before the loading view took the picture's
    // place by its own clock. A test held up past that tries again.
    for attempt in 1.. {
        assert!(press(&test, gdk::Key::Right));
        let away = Instant::now();
        while away.elapsed() < Duration::from_millis(50) && !view.is_shown() {
            wait_for(Duration::from_millis(5));
        }
        let held = !view.is_shown();
        assert!(press(&test, gdk::Key::Left));
        if held {
            break;
        }
        assert!(attempt < 5, "held up past the hold {attempt} times");
        first_picture();
    }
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
        assert!(!view.shows().1, "a step takes the ring away");
        wait_for(Duration::from_millis(100));
        // The ring comes 500 ms into one file's loading, by the view's own
        // clock, so stepping faster never shows it.
        let started = view.moments().0;
        assert!(
            !view.shows().1 || started.is_some_and(|started| started.elapsed() >= RING_AFTER),
            "no ring while stepping"
        );
    }
}

/// One file of each kind Quick preview shows: pictures (a wide and a
/// tall one) in the room, a PDF, a text and a damaged PDF in the pane's
/// page, code, a table, a recording and a file with nothing more than its
/// icon.
fn every_kind() -> Fixture {
    let fixture = Fixture::empty();
    write_picture(&fixture, "A Photo.png", (600, 400));
    pdfs::write_text(
        &fixture.path("B Report.pdf"),
        0,
        &[vec![(72, 720, "Ferry timetable")]],
    );
    std::fs::write(fixture.path("C main.rs"), "fn main() {}\n").expect("code");
    std::fs::write(fixture.path("D Budget.csv"), "Item,Amount\nRent,900\n").expect("a table");
    {
        let _gstreamer = gstreamer_lock();
        write_song(&fixture.path("E Song.ogg"));
    }
    std::fs::write(fixture.path("F Notes.txt"), "Packing list\n").expect("text");
    pdfs::write_damaged(&fixture.path("G Broken.pdf"));
    std::fs::write(fixture.path("H Data.bin"), [0_u8, 1, 2, 3]).expect("data");
    write_picture(&fixture, "I Tall.png", (300, 900));
    fixture
}

/// The files of [`every_kind`].
const KINDS: usize = 9;

/// What the card shows now: the file named, what shows it, the body's
/// part, whether the room's or the pane's loading view shows, and what
/// the pane's view draws (its words and its icon).
type Card = (
    String,
    Option<Shows>,
    String,
    bool,
    bool,
    (bool, bool, String, String),
    Option<Art>,
);

fn card(test: &TestWindow) -> Card {
    let window = &test.window;
    let body = window.quick_preview_body().expect("the card");
    let (_, room) = window.quick_preview_loading().expect("the card");
    let pane = window.quick_preview_pane().expect("the card");
    let drawn = pane.loading_view();
    (
        window.quick_preview_name().unwrap_or_default(),
        window.quick_preview_shows(),
        body.visible_child_name()
            .map(|name| name.to_string())
            .unwrap_or_default(),
        room.is_shown(),
        pane.loading_shows(),
        drawn.shows(),
        drawn.icon_art(),
    )
}

/// Whether the file shown still loads.
fn loads(test: &TestWindow) -> bool {
    test.window
        .quick_preview_loading()
        .is_some_and(|(loading, _)| loading)
}

/// Shows the file at `index`, waits until it is read and rests 300 ms;
/// what shows it.
fn rest_on(test: &TestWindow, index: usize) -> Option<Shows> {
    test.window.show_quick_preview_at(index);
    let start = Instant::now();
    wait_for(Duration::from_millis(100));
    while loads(test) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{index}: {:?}",
            card(test)
        );
        wait_for(Duration::from_millis(20));
    }
    wait_for(Duration::from_millis(300));
    test.window.quick_preview_shows()
}

/// Opens Quick preview on [`every_kind`]'s files; what shows each.
fn open_every_kind(fixture: &Fixture) -> (TestWindow, Vec<Option<Shows>>) {
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, 0);
    press_key_space(&test);
    let kinds = (0..KINDS).map(|index| rest_on(&test, index)).collect();
    (test, kinds)
}

/// A step from every kind of file to every other and back within the
/// hold changes nothing, read at once or a second later: the first file
/// shows as it was, under its own name, and no loading view of either
/// file comes later. A message replaces the file at once, so stepping
/// back from one is a new step; so is stepping back once the other file's
/// content showed (read at once, or kept), after which the first file
/// shows as it was once read again.
///
/// parity: VIEW-070
#[gtk::test]
fn stepping_back_within_the_hold_keeps_every_kind_as_it_was() {
    let _pdf = documents::UsedPdfSandbox::new();
    let fixture = every_kind();
    let (test, kinds) = open_every_kind(&fixture);
    let mut changed = Vec::new();
    for later in [false, true] {
        for from in 0..KINDS {
            for to in (0..KINDS).filter(|to| *to != from && kinds[*to] != Some(Shows::Icon)) {
                rest_on(&test, from);
                let before = card(&test);
                let reads = later.then(LaterReads::new);
                test.window.show_quick_preview_at(to);
                // The first file's content stays drawn for the hold, unless
                // the other file's is there sooner (read at once, or kept).
                let away = Instant::now();
                let mut arrived = false;
                while away.elapsed() < Duration::from_millis(60) {
                    wait_for(Duration::from_millis(15));
                    arrived = !loads(&test);
                    let now = card(&test);
                    if arrived {
                        break;
                    }
                    if (now.3, &now.5, now.6) != (before.3, &before.5, before.6) {
                        changed.push(format!(
                            "{later} {from} → {to} at {:?}: {before:?} became {now:?}",
                            away.elapsed()
                        ));
                        break;
                    }
                }
                test.window.show_quick_preview_at(from);
                let back = Instant::now();
                if arrived {
                    // A new step: once read again, the first file shows in
                    // the same part as before. Its "No preview available."
                    // is the pane's or the loading view's, as the read ends
                    // before or after the view shows.
                    drop(reads);
                    let again = |now: &Card| {
                        !loads(&test) && (&now.0, now.1, &now.2) == (&before.0, before.1, &before.2)
                    };
                    let (mut now, start) = (card(&test), Instant::now());
                    while !again(&now) && start.elapsed() < Duration::from_secs(5) {
                        wait_for(Duration::from_millis(20));
                        now = card(&test);
                    }
                    if !again(&now) {
                        changed.push(format!(
                            "{later} {from} → {to} (shown) → back: {before:?} became {now:?}"
                        ));
                    }
                    continue;
                }
                while back.elapsed() < Duration::from_millis(900) {
                    wait_for(Duration::from_millis(15));
                    let now = card(&test);
                    if now != before {
                        changed.push(format!(
                            "{later} {from} → {to} → back at {:?}: {before:?} became {now:?}",
                            back.elapsed()
                        ));
                        break;
                    }
                }
                drop(reads);
            }
        }
    }
    assert!(changed.is_empty(), "{}", changed.join("\n"));
}

/// A step back after the hold shows the first file again, never the
/// other file's loading view, nor its content once the hold is over: the
/// body is always the part the first file shows in.
///
/// parity: VIEW-070
#[gtk::test]
fn stepping_back_after_the_hold_shows_only_the_first_file() {
    let _pdf = documents::UsedPdfSandbox::new();
    let fixture = every_kind();
    let (test, kinds) = open_every_kind(&fixture);
    let part = |shows: Option<Shows>| {
        if shows == Some(Shows::Pane) {
            "pane"
        } else {
            "room"
        }
    };
    for (from, &kept) in kinds.iter().enumerate() {
        for to in (0..KINDS).filter(|to| *to != from) {
            rest_on(&test, from);
            let name = card(&test).0;
            let later = LaterReads::new();
            test.window.show_quick_preview_at(to);
            wait_for(Duration::from_millis(400));
            // A message, or content kept, shows in spite of the later reads.
            let shown = !loads(&test);
            test.window.show_quick_preview_at(from);
            let back = Instant::now();
            while back.elapsed() < Duration::from_millis(600) {
                wait_for(Duration::from_millis(20));
                let now = card(&test);
                assert_eq!(now.0, name, "{from} → {to} → back");
                // The other file's content shown stays for the hold, as any
                // file's does.
                let held = shown && back.elapsed() < 2 * HOLD;
                if held {
                    continue;
                }
                assert_eq!(
                    now.2,
                    part(kept),
                    "{from} → {to} → back at {:?}: {now:?}",
                    back.elapsed()
                );
                assert!(
                    now.1 == kept || now.1 == Some(Shows::Loading) || (kept == Some(Shows::Pane) && now.4),
                    "{from} → {to} → back at {:?}: {now:?}",
                    back.elapsed()
                );
            }
            drop(later);
            wait_until("the first file again", || {
                test.window.quick_preview_shows() == kept
                    && test
                        .window
                        .quick_preview_loading()
                        .is_some_and(|(loading, _)| !loading)
            });
        }
    }
}

fn press_key_space(test: &TestWindow) {
    super::selection::press_key(test, gdk::Key::space, gdk::ModifierType::empty());
}

/// Reads are this much later while it lives.
struct ReadsLater;

impl ReadsLater {
    fn by(later: Duration) -> Self {
        crate::window::quick_preview::READ_LATER.set(later);
        Self
    }
}

impl Drop for ReadsLater {
    fn drop(&mut self) {
        crate::window::quick_preview::READ_LATER.set(Duration::ZERO);
    }
}

/// The Details pane's "Dimensions" row, if shown.
fn dimensions(test: &TestWindow) -> Option<String> {
    let rows = test.window.details_pane().shown_properties();
    rows.into_iter()
        .find(|row| row.name == "Dimensions")
        .map(|row| row.value)
}

/// A picture loading in the Details pane shows the shared loading view
/// in the picture's place: its icon at once after the art, the ring at
/// half a second, the words at two, "Dimensions" saying "–"; then the
/// picture. The next picture keeps it for the hold, then shows its own
/// cached thumbnail.
///
/// parity: VIEW-070
#[gtk::test]
fn the_details_pane_shows_a_loading_picture_s_view() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "A Harbor.png", (600, 400));
    cached_picture(&fixture, "B Lighthouse.png");
    let test = TestWindow::open(&fixture.uri());
    if !test.window.details_pane().is_visible() {
        test.activate("details-pane", None);
    }
    let pane = test.window.details_pane();
    let later = ReadsLater::by(Duration::from_secs(3));
    assert!(test.window.select_named("A Harbor.png"));
    wait_until("the loading view", || pane.shown_media_loading().is_some());
    let view = pane.shown_media_loading().expect("the view");
    wait_until("its thumbnail, or else its icon", || {
        view.shows_thumbnail() != view.icon_art().is_some()
    });
    // "–" until read, unless the file's own rows already say it.
    wait_until("the dimensions row", || dimensions(&test).is_some());
    wait_until("the ring", || view.shows().1);
    wait_until("the words", || !view.shows().2.is_empty());
    assert_eq!(view.shows().2, "Loading preview…");
    drop(later);
    wait_until("the picture", || pane.shown_picture_size().is_some());
    assert!(pane.shown_media_loading().is_none(), "the picture in its place");
    assert_ne!(dimensions(&test).as_deref(), Some("–"), "the size read");

    let _later = ReadsLater::by(Duration::from_secs(2));
    assert!(test.window.select_named("B Lighthouse.png"));
    wait_for(Duration::from_millis(60));
    assert!(
        pane.shown_media_loading().is_none(),
        "the picture before for the hold"
    );
    wait_until("the next picture's loading view", || {
        pane.shown_media_loading().is_some()
    });
    wait_until("its cached thumbnail", || view.shows_thumbnail());
}

/// A song loading shows its page, its icon and title, with the ring.
///
/// parity: VIEW-070
#[gtk::test]
fn a_loading_song_shows_its_page_with_the_ring() {
    let fixture = every_kind();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, 0);
    press_key_space(&test);
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    let _later = ReadsLater::by(Duration::from_secs(2));
    test.window.show_quick_preview_at(4);
    wait_until("the loading view", || {
        test.window.quick_preview_shows() == Some(Shows::Loading)
    });
    let (_, view) = test.window.quick_preview_loading().expect("the card");
    assert!(
        view.shows_card() && view.icon_art().is_none(),
        "the song's page, not the icon"
    );
    wait_until("the ring", || view.shows().1);
}

/// A picture that cannot be read once its loading view shows in the
/// Details pane says so in the same room: nothing under it moves, and the
/// pane is as narrow as asked after.
///
/// parity: VIEW-070
#[gtk::test]
fn the_details_pane_says_a_picture_it_cannot_read_has_no_preview() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Broken.png"), b"\x89PNG\r\n\x1a\nnot a picture").expect("a damaged picture");
    let test = TestWindow::open(&fixture.uri());
    if !test.window.details_pane().is_visible() {
        test.activate("details-pane", None);
    }
    test.window.set_default_size(1300, 800);
    test.window.present();
    wait_for_frames(&test.window, 3);
    let pane = test.window.details_pane();
    pane.give_width(520);
    wait_until("the wide pane", || pane.width() > 500);
    let later = ReadsLater::by(Duration::from_secs(1));
    assert!(test.window.select_named("Broken.png"));
    wait_until("the loading view", || pane.shown_media_loading().is_some());
    let view = pane.shown_media_loading().expect("the view");
    wait_until("laid out", || view.height() > 0);
    let (height, rows) = (view.height(), pane.shown_properties());
    drop(later);
    wait_until("the message", || view.shows().2 == "No preview available.");
    assert!(pane.shown_media_loading().is_some(), "in the same room");
    wait_for(Duration::from_millis(200));
    assert_eq!(view.height(), height, "the room keeps its height");
    assert_eq!(pane.shown_properties(), rows, "the rows stay");
    pane.give_width(300);
    wait_until("the narrower pane", || pane.width() < 320);
}
