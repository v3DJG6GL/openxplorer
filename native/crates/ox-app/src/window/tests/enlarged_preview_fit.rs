// SPDX-License-Identifier: AGPL-3.0-only
//! The Fit button of Quick preview's bar and of the panes' pill (#64): its
//! icon and its name say what a click then does, for a picture by whether
//! it fills the room's height or its width, for a document by whether all
//! of its pages are wide. Every file is one the test writes.

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::press;
use super::enlarged_preview_look::resize;
use super::preview_zoom::{preview_window, write_picture};
use crate::test_support::harness::{wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pdfs;
use crate::window::preview_controls::{face_of, PreviewControls};

const FILLS_WIDTH: &str = "ox-page-fit-20-symbolic";
const FILLS_HEIGHT: &str = "ox-document-fit-20-symbolic";

/// How wide the button is whatever it shows.
const TARGET_WIDTH: u8 = 40;

/// The width of all of `button`, its border too.
fn width_of(button: &gtk::Button) -> f32 {
    let parent = button.parent().expect("in the bar");
    button.compute_bounds(&parent).expect("laid out").width()
}

/// The bar's Fit button.
fn fit(test: &TestWindow) -> gtk::Button {
    test.window
        .with_quick_preview_controls(PreviewControls::level_and_fit)
        .expect("the controls")
        .1
}

/// What a button shows and its tooltip.
fn says(button: &gtk::Button) -> (String, String) {
    (
        face_of(button),
        button.tooltip_text().unwrap_or_default().to_string(),
    )
}

/// A window on `fixture`, 1200 px wide and 700 px tall.
fn wide_window(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    resize(&test, 1200, 700);
    test
}

/// Fitted, a picture's button is "1:1"; else it is Fit, an upright page
/// for a picture that then fills the room's height and a wide one for one
/// that fills its width, which a click then does. The room decides: a
/// picture between two rooms' shapes changes as the window is resized. The
/// button keeps its width.
///
/// parity: PROP-012
#[gtk::test]
fn a_pictures_fit_button_shows_what_a_click_gives() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Tower.png", (1200, 2400));
    write_picture(&fixture, "Shore.png", (3000, 1000));
    write_picture(&fixture, "Quay.png", (2400, 1800));
    let test = wide_window(&fixture);
    for (name, size, icon) in [
        ("Tower.png", "1200 x 2400", FILLS_HEIGHT),
        ("Shore.png", "3000 x 1000", FILLS_WIDTH),
        ("Quay.png", "2400 x 1800", FILLS_HEIGHT),
    ] {
        if test.window.shows_quick_preview() {
            assert!(press(&test, gdk::Key::Escape));
        }
        assert!(test.window.open_quick_preview(test.position_of(name)));
        wait_until("the picture", || {
            test.window.quick_preview_subtitle().contains(size)
        });
        wait_for_frames(&test.window, 3);
        let button = fit(&test);
        assert_eq!(says(&button), ("1:1".into(), "Actual size (Ctrl+1)".into()));
        let width = width_of(&button);
        button.emit_clicked();
        wait_for_frames(&test.window, 2);
        assert_eq!(says(&button), (icon.into(), "Fit (Ctrl+0)".into()), "{name}");
        let wide = f32::from(TARGET_WIDTH);
        assert_eq!((width_of(&button), width), (wide, wide), "{name}");
        button.emit_clicked();
        wait_for_frames(&test.window, 2);
        assert_eq!(face_of(&button), "1:1", "{name}");
        let picture = test
            .window
            .quick_preview_room()
            .and_then(|room| room.first_child())
            .and_downcast::<gtk::Picture>()
            .expect("the picture");
        let shape = picture.paintable().expect("drawn").intrinsic_aspect_ratio();
        let room = f64::from(picture.width()) / f64::from(picture.height());
        assert_eq!(shape < room, icon == FILLS_HEIGHT, "{name}: {shape} in {room}");
    }

    // The last picture, 4:3, in a window taller than wide.
    fit(&test).emit_clicked();
    wait_for_frames(&test.window, 2);
    assert_eq!(face_of(&fit(&test)), FILLS_HEIGHT);
    resize(&test, 700, 900);
    wait_until("it fills the width", || face_of(&fit(&test)) == FILLS_WIDTH);
}

/// A video's button is "1:1" and Fit as a picture's.
///
/// parity: PROP-012
#[gtk::test]
fn a_videos_fit_button_shows_what_a_click_gives() {
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("Harbor.ogv"), 30);
    let test = wide_window(&fixture);
    assert!(test.window.open_quick_preview(test.position_of("Harbor.ogv")));
    let button = test
        .window
        .with_quick_preview_controls(PreviewControls::media_controls)
        .expect("the controls")
        .video_fit;
    wait_until("the player", || {
        test.window
            .quick_preview_player_of_test()
            .is_some_and(|(player, _)| player.is_prepared())
    });
    assert_eq!(says(&button), ("1:1".into(), "Actual size (Ctrl+1)".into()));
    button.emit_clicked();
    wait_until("the 4:3 video fills the height", || {
        says(&button) == (FILLS_HEIGHT.into(), "Fit (Ctrl+0)".into())
    });
    resize(&test, 700, 900);
    wait_until("and now the width", || face_of(&button) == FILLS_WIDTH);
    assert_eq!(width_of(&button), f32::from(TARGET_WIDTH));
    button.emit_clicked();
    assert_eq!(face_of(&button), "1:1");
}

/// A document's button is Fit page while its width is fitted and else Fit
/// width, which a click then does. Its page is wide only when all pages
/// are clearly wider than tall: a slide deck's, not a letter's, a mixed
/// document's or a nearly square page's (owner, 2026-12-21); scrolling
/// does not change it. In the pane, zoomed, the pill has Fit width, drawn
/// for its size.
///
/// parity: PROP-012
#[gtk::test]
fn a_documents_fit_button_shows_what_a_click_gives() {
    let Some(_pdfs) = crate::thumbnails::documents::UsedPdfSandbox::new() else {
        return;
    };
    let (upright, wide) = ((200, 300), (320, 180));
    let long: Vec<_> = std::iter::repeat_n(wide, 12).chain([upright]).collect();
    let documents = [
        ("Letter.pdf", vec![upright; 2], "portrait"),
        ("Mixed, upright first.pdf", vec![upright, wide], "portrait"),
        ("Mixed, wide first.pdf", vec![wide, upright, wide], "portrait"),
        ("Nearly square.pdf", vec![(206, 200)], "portrait"),
        ("Slides.pdf", vec![wide; 3], "landscape"),
        ("Slides, then upright.pdf", long, "portrait"),
    ];
    let fixture = Fixture::empty();
    for (name, pages, _) in &documents {
        pdfs::write_pages_of(&fixture.path(name), pages);
    }
    let test = preview_window(&fixture);
    let pane = test.window.details_pane().clone();
    for (name, pages, shape) in documents {
        test.select_named(name);
        wait_until("the pane's pages", || {
            pane.document_page()
                .is_some_and(|(_, count)| count == pages.len())
                && pane.reading_window_drawn()
                && pane.shown_pill().is_some()
        });
        wait_for_frames(&test.window, 3);
        assert!(pane.zoom().zoom_in());
        let pill = pane.shown_pill().expect("the pill");
        assert_eq!(
            says(&pill.buttons[0]),
            (
                format!("ox-fit-width-{shape}-16-symbolic"),
                "Fit width (Ctrl+0)".into()
            ),
            "{name}"
        );

        assert!(test.window.open_quick_preview(test.position_of(name)));
        let card = test.window.quick_preview_pane().expect("the pages");
        let was_wide = std::cell::Cell::new(false);
        wait_until("the card's pages", || {
            let button = fit(&test);
            let wide_now = button.is_mapped() && face_of(&button).contains("landscape");
            was_wide.set(was_wide.get() || wide_now);
            card.document_page()
                .is_some_and(|(_, count)| count == pages.len())
                && card.reading_window_drawn()
        });
        assert!(
            shape == "landscape" || !was_wide.get(),
            "{name} is upright while it is read too"
        );
        wait_for_frames(&test.window, 3);
        let button = fit(&test);
        let page = (
            format!("ox-fit-page-{shape}-20-symbolic"),
            "Fit page (Ctrl+0)".to_owned(),
        );
        let width = (
            format!("ox-fit-width-{shape}-20-symbolic"),
            "Fit width (Ctrl+0)".to_owned(),
        );
        assert_eq!(says(&button), page, "{name}, fitted to the width");
        button.emit_clicked();
        assert_eq!(says(&button), width, "{name}, the whole page");
        assert!(press(&test, gdk::Key::End));
        wait_for_frames(&test.window, 3);
        assert_eq!(says(&button), width, "{name}, scrolled to its end");
        button.emit_clicked();
        assert_eq!(says(&button), page, "{name}, the width again");
        assert_eq!(width_of(&button), f32::from(TARGET_WIDTH), "{name}");
        assert!(press(&test, gdk::Key::Escape));
    }
}
