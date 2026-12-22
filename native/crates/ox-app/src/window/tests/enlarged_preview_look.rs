// SPDX-License-Identifier: AGPL-3.0-only
//! What Quick preview shows around and over its preview, as on its approved
//! mockup (#39 to #43): a song's cover and texts, the header's second line,
//! the Details strip beside the preview or over it, and in Fill window the
//! preview to the window's edges, its end clear of the bars, and a video's
//! progress line. Every file is one the test writes.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::format;

use super::details_preview::write_thumbnail;
use super::enlarged_preview::{copied_text, press, press_with};
use super::gallery::set_modified;
use super::geometry::laid_out_with_details_pane;
use super::icons::{assert_same_colour, css_colour};
use super::preview_zoom::write_picture;
use crate::icons::ArtImage;
use crate::media_details::tests::{gstreamer_lock, write_song, write_video};
use crate::test_support::harness::{
    descendants, wait_for, wait_for_frames, wait_until, Fixture, LeftToRight, TestWindow, ThemeGuard,
};
use crate::text_size::TextSize;
use crate::window::cut_name::CutName;
use crate::window::preview_controls::PreviewControls;
use crate::window::quick_preview::Shows;

/// Resizes the window to about `width` and `height`, its shadow in them.
pub(super) fn resize(test: &TestWindow, width: i32, height: i32) {
    test.window.set_default_size(width, height);
    wait_until("resized", || {
        (test.window.width() - width).abs() <= 16 && (test.window.height() - height).abs() <= 16
    });
}

/// Where `widget` lies on Quick preview's layer: left, top, right and
/// bottom.
fn edges(test: &TestWindow, widget: &impl IsA<gtk::Widget>) -> [f32; 4] {
    let layer = test.window.quick_preview_layer().expect("the layer");
    let place = widget.as_ref().compute_bounds(&layer).expect("laid out");
    [
        place.x(),
        place.y(),
        place.x() + place.width(),
        place.y() + place.height(),
    ]
}

/// How opaque the strongest pixel of the glyph in `button` is drawn.
fn glyph_strength(button: &gtk::Button) -> u8 {
    let image = descendants::<gtk::Image>(button).remove(0);
    let snapshot = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(&image)).snapshot(
        &snapshot,
        f64::from(image.width()),
        f64::from(image.height()),
    );
    let node = snapshot.to_node().expect("the glyph draws");
    let renderer = image.native().and_then(|native| native.renderer());
    let texture = renderer.expect("a drawn window").render_texture(&node, None);
    let rows = super::icons::pixel_rows(&texture);
    rows.iter().flatten().map(|pixel| pixel[3]).max().unwrap_or(0)
}

/// The arrow of the end reached takes the disabled text colour alone, not
/// a fainter one than any other text that is off (#69).
///
/// parity: PROP-012
#[gtk::test]
fn a_disabled_arrow_is_not_dimmed_twice() {
    let fixture = Fixture::with_files(2);
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("file 0001.txt")));
    let (previous, next) = test
        .window
        .with_quick_preview_controls(PreviewControls::step_buttons)
        .expect("the controls");
    wait_until("the last file", || {
        !next.is_sensitive() && previous.is_sensitive()
    });
    wait_for_frames(&test.window, 3);
    let (off, on) = (glyph_strength(&next), glyph_strength(&previous));
    assert!(on > 100 && off > on / 4 * 3, "off {off}, on {on}");
}

/// A song shows its title, artist and album, in the card and in the pane,
/// with its cover from the thumbnails kept, or without one.
///
/// parity: PROP-012
#[gtk::test]
fn a_song_shows_its_cover_and_texts() {
    let fixture = Fixture::empty();
    {
        let _gstreamer = gstreamer_lock();
        for name in ["A song.ogg", "B song.ogg"] {
            write_song(&fixture.path(name));
        }
    }
    let covered = fixture.path("A song.ogg");
    write_thumbnail(&gtk::gio::File::for_path(&covered).uri(), &covered);
    // The card asks for a larger one than the pane.
    let kept = gtk::glib::user_cache_dir().join("thumbnails");
    std::fs::create_dir_all(kept.join("large")).expect("the thumbnail cache");
    for thumbnail in std::fs::read_dir(kept.join("normal")).expect("the thumbnails") {
        let thumbnail = thumbnail.expect("a thumbnail");
        std::fs::copy(thumbnail.path(), kept.join("large").join(thumbnail.file_name())).expect("a copy");
    }
    let test = laid_out_with_details_pane(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let pane = test.window.details_pane().clone();
    for (name, cover) in [("A song.ogg", true), ("B song.ogg", false)] {
        test.select_named(name);
        let shown = |song: Option<(Vec<String>, bool)>| {
            song.is_some_and(|(texts, has_cover)| {
                texts == ["Lighthouse Waltz", "The Example Quartet", "Coastal Sketches"] && has_cover == cover
            })
        };
        wait_until("the pane's song", || shown(pane.song_shown()));
        assert!(test.window.open_quick_preview(test.position_of(name)));
        wait_until("the card's song", || shown(test.window.quick_preview_song()));
        assert!(press(&test, gdk::Key::Escape));
    }
}

/// The header's second line has the type, the size and what is known of
/// the kind: a video's length and frame size, a text's encoding.
///
/// parity: PROP-012
#[gtk::test]
fn the_header_says_what_is_known_of_the_file() {
    let fixture = Fixture::empty();
    {
        let _gstreamer = gstreamer_lock();
        write_video(&fixture.path("Harbor.ogv"));
    }
    std::fs::write(fixture.path("Notes.txt"), "Synthetic test data\n").expect("a text");
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    assert!(test.window.open_quick_preview(test.position_of("Notes.txt")));
    wait_until("the text's encoding", || {
        test.window.quick_preview_subtitle().ends_with(" · UTF-8")
    });
    assert!(press(&test, gdk::Key::Escape));
    assert!(test.window.open_quick_preview(test.position_of("Harbor.ogv")));
    wait_until("the video's length and size", || {
        test.window
            .quick_preview_subtitle()
            .ends_with(" · 0:02 · 320 × 240")
    });
}

/// After the type and the size the header says when the file was
/// modified, as the Date modified column writes it, before what is known
/// of its kind; a folder is not dated. A file that changes while it shows
/// has its new size and date there and in the Details strip.
///
/// parity: PROP-012
#[gtk::test]
fn the_header_dates_the_file_and_follows_it() {
    let fixture = Fixture::empty();
    std::fs::create_dir(fixture.path("Drafts")).expect("a folder");
    let write = |text: &str, date: &str| {
        std::fs::write(fixture.path("Notes.txt"), text).expect("a text");
        set_modified(&fixture.path("Notes.txt"), date);
    };
    write("Synthetic test data\n", "2026-03-04");
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    assert!(test.window.open_quick_preview(test.position_of("Drafts")));
    let folder = test.window.quick_preview_subtitle();
    assert!(!folder.is_empty() && !folder.contains('·'), "{folder}");

    assert!(press(&test, gdk::Key::Right));
    let says = |bytes: u64, date: &str| {
        let size = format::size_text(Some(bytes));
        test.window
            .quick_preview_subtitle()
            .ends_with(&format!(" · {size} · Modified: {date} · UTF-8"))
    };
    let date_of = |day: &str| {
        let local = gtk::glib::DateTime::from_iso8601(
            &format!("{day}T12:00:00"),
            Some(&gtk::glib::TimeZone::local()),
        );
        format::date_short_time_text(Some(local.expect("a date").to_unix()))
    };
    let (first, second) = (date_of("2026-03-04"), date_of("2026-05-06"));
    wait_until("the date before the encoding", || says(20, &first));

    assert!(press(&test, gdk::Key::i));
    write("Longer synthetic test data\n", "2026-05-06");
    wait_until("the new size and date", || says(27, &second));
    let (_, strip) = test.window.quick_preview_strip().expect("the strip");
    let values: Vec<String> = strip
        .shown_properties()
        .into_iter()
        .map(|row| row.value)
        .collect();
    assert!(
        values.contains(&format::size_text(Some(27))) && values.contains(&second),
        "{values:?}"
    );
}

/// Fill window's title bar has the header's second line under the name,
/// as high as without it, and it follows a step to another file. Large
/// text puts it beside the name; in a narrow window it goes before any
/// button would, and comes back in the card.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_title_bar_has_the_second_line_where_it_fits() {
    let skin = crate::test_support::harness::skin();
    let size_before = skin.text_size();
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    std::fs::write(fixture.path("Notes.txt"), "Synthetic test data\n").expect("a text");
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    resize(&test, 1100, 700);
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    assert!(press(&test, gdk::Key::f));
    let layer = test.window.quick_preview_layer().expect("the layer");
    let with_class = |class: &str| {
        descendants::<gtk::Widget>(&layer)
            .into_iter()
            .find(|widget| widget.has_css_class(class))
            .expect(class)
    };
    let (bar, facts) = (
        with_class("quick-preview-header"),
        with_class("quick-preview-subtitle"),
    );
    let name = with_class("quick-preview-title");
    let says = |end: &str| {
        let text = test.window.quick_preview_subtitle();
        facts.is_mapped() && text.contains(" · Modified: ") && text.ends_with(end)
    };
    wait_until("the picture's facts", || says(" · 1200 × 800"));
    let under = || edges(&test, &facts)[1] >= edges(&test, &name)[3] - 1.0;
    assert!(under(), "under the name");
    let height = bar.height();
    facts.set_visible(false);
    wait_for_frames(&test.window, 3);
    assert_eq!(bar.height(), height, "no higher than without it");
    facts.set_visible(true);
    assert!(press(&test, gdk::Key::Right));
    wait_until("the text's facts", || says(" · UTF-8"));

    skin.set_text_size(TextSize::from_percent(150));
    wait_until("beside the name", || facts.is_mapped() && !under());
    assert!(
        edges(&test, &facts)[0] >= edges(&test, &name)[2],
        "after the name"
    );
    skin.set_text_size(size_before);

    resize(&test, 670, 700);
    wait_until("no room for it", || !facts.is_mapped());
    let end = edges(&test, &bar)[2];
    for button in descendants::<gtk::Widget>(&bar) {
        if button.is_mapped() && (button.is::<gtk::Button>() || button.is::<gtk::MenuButton>()) {
            assert!(edges(&test, &button)[2] <= end, "a button in the bar");
        }
    }
    assert!(press(&test, gdk::Key::f));
    wait_until("under the name in the card", || facts.is_mapped() && under());
}

/// The Details strip is beside the preview from 760 px on, and over its
/// right side in a narrower card and in Fill window.
///
/// parity: PROP-012
#[gtk::test]
fn the_details_strip_lies_over_a_narrow_preview() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    resize(&test, 1100, 700);
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    assert!(press(&test, gdk::Key::i));
    let (_, strip) = test.window.quick_preview_strip().expect("the strip");
    let room = test.window.quick_preview_room().expect("the room");
    let beside = || strip.width() > 0 && edges(&test, &room)[2] <= edges(&test, &strip)[0] + 1.0;
    let over = || room.width() > 0 && edges(&test, &room)[2] >= edges(&test, &strip)[2];
    wait_until("beside the preview", beside);
    resize(&test, 700, 700);
    wait_until("over the preview", over);
    resize(&test, 1100, 700);
    wait_until("beside it again", beside);
    assert!(press(&test, gdk::Key::f));
    wait_until("over it in Fill window", over);

    // Right to left, at the left, in Fill window as in the card.
    let _left_to_right = LeftToRight;
    gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
    let layer = test.window.quick_preview_layer().expect("the layer");
    let at_the_left = || edges(&test, &strip)[2] < edges(&test, &room)[2] / 2.0;
    wait_until("at the left in Fill window", at_the_left);
    assert!(press(&test, gdk::Key::f));
    wait_until("at the left in the card", || {
        at_the_left() && !layer.has_css_class("fills")
    });
}

/// The Details strip's names are in the board's grey, in both themes.
///
/// parity: PROP-012
#[gtk::test]
fn the_details_strips_names_have_the_boards_grey() {
    let _theme = ThemeGuard::keep();
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    assert!(press(&test, gdk::Key::i));
    let (_, strip) = test.window.quick_preview_strip().expect("the strip");
    let names = || {
        descendants::<gtk::Label>(&strip)
            .into_iter()
            .filter(|label| label.is_mapped() && label.has_css_class("detail-key"))
            .collect::<Vec<_>>()
    };
    wait_until("the names", || !names().is_empty());
    for (theme, grey) in [("light", "#5d5d5d"), ("dark", "#c5c5c5")] {
        test.activate("theme", Some(theme));
        wait_for_frames(&test.window, 3);
        for name in names() {
            assert_same_colour(
                name.color(),
                css_colour(grey),
                &format!("{theme}: {}", name.text()),
            );
        }
    }
}

/// The Details strip names the file's folder as the board does, "Pictures ›
/// Trips 2026" without the way to the home folder; anywhere else from the
/// top. Its tooltip has the whole path, and Ctrl+C copies that, not the
/// names shown.
///
/// parity: PROP-012
#[gtk::test]
fn the_details_strip_names_the_folder_and_copies_its_path() {
    let fixture = Fixture::empty();
    let folder = fixture.path("Pictures/Trips 2026");
    std::fs::create_dir_all(&folder).expect("the folder");
    write_picture(&fixture, "Pictures/Trips 2026/Harbor.png", (1200, 800));
    let test = TestWindow::open(&fixture.uri_of("Pictures/Trips 2026"));
    super::support::show_file_name_extensions(&test);
    for (home, inside) in [(fixture.root().to_owned(), true), ("/home/demo".into(), false)] {
        test.window.imp().locations.borrow_mut().home = Some(home);
        assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
        let (_, _, details, _) = test.window.quick_preview_header().expect("the header");
        details.set_active(true);
        let (_, strip) = test.window.quick_preview_strip().expect("the strip");
        let value = || {
            descendants::<gtk::Label>(&strip)
                .into_iter()
                .find(|label| label.is_mapped() && label.text().contains("Trips 2026"))
        };
        wait_until("the folder", || value().is_some());
        let shown = value().expect("the folder");
        let names = shown.text().to_string();
        if inside {
            assert_eq!(names, "Pictures › Trips 2026");
        } else {
            assert!(!names.starts_with('/'), "{names}");
            assert!(
                names.ends_with(" › Example projects › Pictures › Trips 2026"),
                "{names}"
            );
        }
        let path = folder.display().to_string();
        assert_eq!(shown.tooltip_text().as_deref(), Some(path.as_str()));

        // The rows are drawn again as the readers find more of the file, so
        // each copy selects the value there is now.
        let ctrl_c = || press_with(&test, gdk::Key::c, gdk::ModifierType::CONTROL_MASK);
        let menus_copy = || {
            let value = value().expect("the folder");
            value.activate_action("clipboard.copy", None).is_ok()
        };
        let ways: [(&str, &dyn Fn() -> bool); 2] = [("Ctrl+C", &ctrl_c), ("Copy", &menus_copy)];
        for (way, copy) in ways {
            let clipboard = test.window.clipboard();
            clipboard.set_text("before");
            value().expect("the folder").select_region(0, -1);
            assert!(copy(), "{way}");
            assert_eq!(copied_text(&test), path, "{way}: {names}");
        }
        // A middle click pastes the names as shown, without marks.
        let selected = value().expect("the folder");
        selected.select_region(0, -1);
        let primary = selected.primary_clipboard();
        let pasted = gtk::glib::MainContext::default().block_on(primary.read_text_future());
        assert_eq!(pasted.ok().flatten().as_deref(), Some(names.as_str()));
        test.window.close_quick_preview();
    }
}

/// The Details strip's texts have the board's sizes and rows: names 12 px,
/// values 13, a row every 46.
///
/// parity: PROP-012
#[gtk::test]
fn the_details_strips_rows_have_the_boards_size() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "Harbor.png", (1200, 800));
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    assert!(press(&test, gdk::Key::i));
    let (_, strip) = test.window.quick_preview_strip().expect("the strip");
    let labels = |class: &str| {
        descendants::<gtk::Label>(&strip)
            .into_iter()
            .filter(|label| label.is_mapped() && label.has_css_class(class))
            .collect::<Vec<_>>()
    };
    // Each time a reader finds more of the file, all rows are new labels,
    // which have no place until the window is laid out, before it is drawn
    // again: they are measured at once when they have one, in the strip,
    // which the card's opening does not scale.
    let row = || {
        let tops = labels("detail-key")
            .iter()
            .map(|name| name.compute_bounds(&strip).filter(|place| place.height() > 0.0))
            .map(|place| place.map(|place| place.y()))
            .collect::<Option<Vec<_>>>()?;
        (tops.len() > 2).then(|| tops[1] - tops[0])
    };
    wait_until("the rows laid out", || row().is_some());
    let size = |label: &gtk::Label| {
        let context = label.pango_context();
        let font = context.font_description().expect("its font");
        font.size() / gtk::pango::SCALE
    };
    let (names, values, heading) = (
        labels("detail-key"),
        labels("detail-value"),
        labels("detail-section"),
    );
    assert_eq!(
        [size(&heading[0]), size(&names[0]), size(&values[0])],
        [14, 12, 13]
    );
    let row = row().expect("the rows laid out");
    assert!((row - 46.0).abs() <= 1.0, "a row every {row}");
}

/// The Details strip over a text, code or a table hides none of it: they
/// end where the strip begins, in Fill window, right to left too, and in a
/// narrow card, and have the whole width again without it. A picture goes
/// on under it.
///
/// parity: PROP-012
#[gtk::test]
fn words_keep_clear_of_the_details_strip_over_them() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    let long = "Synthetic test data, ".repeat(40);
    for name in ["Notes.txt", "Code.rs", "Table.csv"] {
        std::fs::write(fixture.path(name), &long).expect("a file");
    }
    write_picture(&fixture, "Harbor.png", (1200, 800));
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let _left_to_right = LeftToRight;
    for (width, fills, rtl) in [(700, false, false), (1100, true, false), (1100, true, true)] {
        gtk::Widget::set_default_direction(if rtl {
            gtk::TextDirection::Rtl
        } else {
            gtk::TextDirection::Ltr
        });
        resize(&test, width, 700);
        for (name, shows) in [
            ("Notes.txt", Shows::Pane),
            ("Code.rs", Shows::Code),
            ("Table.csv", Shows::Table),
            ("Harbor.png", Shows::Picture),
        ] {
            let case = format!("{name}, fills {fills}, rtl {rtl}");
            assert!(test.window.open_quick_preview(test.position_of(name)));
            // Fill window is kept from one opening to the next.
            let layer = test.window.quick_preview_layer().expect("the layer");
            if layer.has_css_class("fills") != fills {
                assert!(press(&test, gdk::Key::f));
            }
            assert_eq!(layer.has_css_class("fills"), fills, "{case}");
            wait_until("the preview", || test.window.quick_preview_shows() == Some(shows));
            assert!(press(&test, gdk::Key::i));
            wait_for_frames(&test.window, 5);
            let (_, strip) = test.window.quick_preview_strip().expect("the strip");
            let body = test.window.quick_preview_body().expect("the body");
            let page = body.visible_child().expect("its page");
            // How much of the page the strip hides.
            let hidden = || {
                let ([left, _, right, _], strip) = (edges(&test, &page), edges(&test, &strip));
                right.min(strip[2]) - left.max(strip[0])
            };
            if shows == Shows::Picture {
                wait_until(&format!("under the strip: {case}"), || hidden() > 200.0);
            } else {
                wait_until(&format!("clear of the strip: {case}"), || {
                    strip.width() > 200 && hidden() <= 0.0 && page.width() > 200
                });
            }
            assert!(press(&test, gdk::Key::i));
            wait_until(&format!("the whole width without it: {case}"), || {
                page.width() == body.width()
            });
            assert!(press(&test, gdk::Key::Escape));
            if test.window.shows_quick_preview() {
                assert!(press(&test, gdk::Key::Escape));
            }
        }
    }
}

/// In Fill window a text, code and a table run to the window's bottom
/// edge, under the bars, and scrolled to their end the last line is just
/// clear of them.
///
/// parity: PROP-012
#[gtk::test]
#[expect(clippy::cast_precision_loss, reason = "places on the screen")]
fn fill_windows_texts_and_tables_end_clear_of_the_bars() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    for (name, line) in [
        ("A notes.txt", "Synthetic test data\n"),
        ("B code.rs", "fn main() {}\n"),
        ("C table.csv", "one,two\n"),
    ] {
        std::fs::write(fixture.path(name), line.repeat(200)).expect("a file");
    }
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    for (name, shows) in [
        ("A notes.txt", Shows::Pane),
        ("B code.rs", Shows::Code),
        ("C table.csv", Shows::Table),
    ] {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        let (.., fill) = test.window.quick_preview_header().expect("the header");
        fill.set_active(true);
        wait_until("the preview", || test.window.quick_preview_shows() == Some(shows));
        wait_for_frames(&test.window, 4);
        let layer = test.window.quick_preview_layer().expect("the layer");
        let body = test.window.quick_preview_body().expect("the body");
        let scrolls = || {
            descendants::<gtk::ScrolledWindow>(&body)
                .into_iter()
                .find(|scroller| {
                    let down = scroller.vadjustment();
                    scroller.is_mapped() && down.upper() > down.page_size() + 1.0
                })
        };
        wait_until("it scrolls", || scrolls().is_some());
        let scroller = scrolls().expect("it scrolls");
        wait_until("it ends at the window's edge", || {
            (edges(&test, &scroller)[3] - layer.height() as f32).abs() < 1.0
        });
        let down = scroller.vadjustment();
        down.set_value(down.upper());
        wait_for_frames(&test.window, 3);
        let top = test.window.quick_controls_place().expect("the bar").1 as f32;
        let end = end_of_content(&test, &scroller);
        assert!(
            (top - 60.0..=top).contains(&end),
            "{name} ends at {end}, just over the bar at {top}"
        );
        assert!(press(&test, gdk::Key::Escape));
    }
}

/// Where the last line of what `scroller` shows ends on the layer.
#[expect(clippy::cast_precision_loss, reason = "places on the screen")]
fn end_of_content(test: &TestWindow, scroller: &gtk::ScrolledWindow) -> f32 {
    if let Some(text) = descendants::<gtk::TextView>(scroller).first() {
        let last = text.buffer().iter_at_line(199).expect("its last line");
        let line = text.iter_location(&last);
        let below = line.y() + line.height();
        let (_, y) = text.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, below);
        return edges(test, text)[1] + y as f32;
    }
    descendants::<gtk::Label>(scroller)
        .into_iter()
        .filter(WidgetExt::is_mapped)
        .map(|label| edges(test, &label)[3])
        .fold(0.0, f32::max)
}

/// In Fill window the title bar shows the file's type icon before its
/// name, and another file's after a step; a playing video whose bars hid
/// shows how far it is on a thin line along the bottom, which goes as the
/// bars come back.
///
/// parity: PROP-012
#[gtk::test]
#[expect(clippy::cast_precision_loss, reason = "a size on the screen")]
fn fill_window_shows_the_type_icon_and_a_videos_progress_line() {
    let _still = super::tab_dragging::AnimationsOff::new();
    let fixture = Fixture::empty();
    super::preview_player::write_clip(&fixture.path("A harbor.ogv"), 30);
    std::fs::write(fixture.path("B notes.txt"), "Synthetic test data\n").expect("a text");
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    assert!(test.window.open_quick_preview(test.position_of("A harbor.ogv")));
    assert!(press(&test, gdk::Key::f));
    let player = || {
        test.window
            .quick_preview_player_of_test()
            .map(|(player, _)| player)
    };
    wait_until("it plays", || {
        player().is_some_and(|player| player.is_playing() && player.duration() > 0)
    });
    wait_for_frames(&test.window, 3);
    let (header, ..) = test.window.quick_preview_chrome().expect("the title bar");
    // The first picture and the name of the title bar.
    let icon = || {
        descendants::<ArtImage>(&header)
            .into_iter()
            .find(WidgetExt::is_mapped)
            .expect("the type icon")
    };
    let name = descendants::<CutName>(&header).remove(0);
    assert_eq!(name.drawn().0, "A harbor.ogv");
    assert!(
        edges(&test, &icon())[2] <= edges(&test, &name)[0],
        "before the name"
    );
    let face = || icon().art();
    let video = face();

    let line = test.window.quick_progress_line().expect("the line");
    let layer = test.window.quick_preview_layer().expect("the layer");
    let middle = (f64::from(layer.width()) / 2.0, f64::from(layer.height()) / 2.0);
    player().expect("the player").seek(15_000_000);
    test.window.quick_pointer_moved(middle.0, middle.1);
    wait_for(Duration::from_millis(600));
    wait_until("the bars hidden", || test.window.rest_quick_controls_now().1);
    wait_until("half the window's width", || {
        let share = f64::from(line.width()) / f64::from(layer.width());
        line.is_mapped() && line.height() == 2 && (0.45..0.8).contains(&share)
    });
    let bottom = edges(&test, &line)[3];
    assert!((bottom - layer.height() as f32).abs() < 1.0, "along the bottom");
    assert!(edges(&test, &line)[0].abs() < 1.0, "from the left");
    let left_to_right = LeftToRight;
    gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
    wait_until("from the right, right to left", || {
        (edges(&test, &line)[2] - layer.width() as f32).abs() < 1.0
    });
    drop(left_to_right);
    test.window
        .quick_pointer_moved(middle.0, f64::from(layer.height()) - 10.0);
    wait_until("gone with the bars back", || !line.is_mapped());

    assert!(press(&test, gdk::Key::Right));
    wait_until("another file's icon", || face() != video);
}
