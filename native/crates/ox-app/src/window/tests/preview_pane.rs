// SPDX-License-Identifier: AGPL-3.0-only
//! The Preview pane (VIEW-070): Windows 11's View > Preview pane, which
//! shows the selection's preview alone in the details pane's place, and
//! which the Details pane replaces, as in Windows.

use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::geometry::laid_out_with_details_pane;
use super::icons::{assert_same_colour, css_colour, painted, pixel_rows, unpremultiplied_rgb};
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::window::menu_popover::MenuPopover;
use crate::window::window_action::WindowAction;

/// Whether `action`, a pane toggle, is on.
fn is_on(test: &TestWindow, action: WindowAction) -> bool {
    test.window
        .window_action_state(action)
        .and_then(|state| state.get::<bool>())
        .unwrap_or_default()
}

/// The labels the View menu marks now.
fn view_marks(test: &TestWindow) -> Vec<String> {
    let button = super::support::menu_button_with_class(test, "view-command");
    let menu = button
        .popover()
        .and_downcast::<MenuPopover>()
        .expect("View's menu");
    menu.popup();
    wait_until("the View menu", || menu.is_visible());
    let marked = menu.checked_labels();
    menu.popdown();
    wait_until("the View menu to close", || !menu.is_visible());
    marked
}

/// View > Preview pane shows the preview alone, in the pane the Details
/// pane uses, and closes the Details pane; View > Details pane closes it
/// again. Each has the dot while it is open, and the choice is saved.
///
/// parity: VIEW-070
#[gtk::test]
fn the_preview_pane_and_the_details_pane_take_turns_in_one_pane() {
    let fixture = Fixture::standard();
    let test = laid_out_with_details_pane(&fixture.uri());
    test.select_named("Notes 2.txt");
    let pane = test.window.imp().details_pane.get();
    assert!(pane.is_visible());
    assert!(pane.shows_properties(), "the Details pane lists properties");
    assert!(view_marks(&test).contains(&"Details pane".to_owned()));

    test.activate("preview-pane", None);

    wait_for_frames(&test.window, 2);
    assert!(is_on(&test, WindowAction::PreviewPane));
    assert!(!is_on(&test, WindowAction::DetailsPane));
    assert!(pane.is_visible(), "the same pane");
    assert!(pane.shows_preview(), "with the preview");
    assert!(!pane.shows_properties(), "and nothing else");
    assert_eq!(pane.title_text(), "Preview pane", "its accessible name");
    let marks = view_marks(&test);
    assert!(marks.contains(&"Preview pane".to_owned()), "{marks:?}");
    assert!(!marks.contains(&"Details pane".to_owned()), "{marks:?}");
    wait_until("the choice to be saved", || {
        let saved = test.context.settings_data().preferences;
        saved.preview_pane && !saved.show_details_pane
    });

    test.activate("details-pane", None);

    assert!(is_on(&test, WindowAction::DetailsPane));
    assert!(!is_on(&test, WindowAction::PreviewPane));
    assert!(pane.shows_properties());
    assert_eq!(pane.title_text(), "Details pane");

    test.activate("details-pane", None);
    assert!(!pane.is_visible(), "closing the open pane closes it");
    test.activate("preview-pane", None);
    test.activate("preview-pane", None);
    assert!(!pane.is_visible());
    assert!(!is_on(&test, WindowAction::DetailsPane) && !is_on(&test, WindowAction::PreviewPane));
}

/// A window opens with the pane the user chose last: the Preview pane
/// when it was saved open.
///
/// parity: VIEW-070
#[gtk::test]
fn a_new_window_opens_the_preview_pane_when_it_was_open() {
    let fixture = Fixture::standard();
    let first = TestWindow::open(&fixture.uri());
    first.activate("preview-pane", None);
    wait_until("the choice to be saved", || {
        first.context.settings_data().preferences.preview_pane
    });
    let second = first.open_beside(&fixture.uri());
    assert!(is_on(&second, WindowAction::PreviewPane));
    assert!(!is_on(&second, WindowAction::DetailsPane));
    assert!(!second.window.imp().details_pane.shows_properties());
}

/// A window on `fixture` with the Preview pane open.
fn preview_window(fixture: &Fixture) -> TestWindow {
    let test = laid_out_with_details_pane(&fixture.uri());
    test.activate("preview-pane", None);
    wait_for_frames(&test.window, 2);
    test
}

/// A text preview stands off the pane's edges as the other previews do
/// (a document's pages are 12 pixels in): its text never starts at the
/// pane's top-left corner.
///
/// parity: VIEW-070
#[gtk::test]
fn a_text_preview_has_the_margin_of_the_other_previews() {
    let fixture = Fixture::standard();
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    wait_for_frames(&test.window, 3);

    let contents = crate::test_support::harness::descendants::<gtk::Stack>(&pane)
        .into_iter()
        .find(|stack| stack.has_css_class("preview-contents"))
        .expect("the preview's contents");
    let text = crate::test_support::harness::descendants::<gtk::TextView>(&pane)
        .into_iter()
        .find(|view| view.has_css_class("preview-text"))
        .expect("the text preview");
    let bounds = text.compute_bounds(&contents).expect("laid out");
    let (left, top) = (f64::from(bounds.x()), f64::from(bounds.y()));
    let right = f64::from(bounds.x() + bounds.width());
    let room = f64::from(contents.width());
    assert!(
        left >= 12.0 && top >= 12.0,
        "the text box is at ({left}, {top}) in the pane"
    );
    assert!(
        room - right >= 12.0,
        "the text box ends {} px before the pane's edge",
        room - right
    );
}

/// The Preview pane shows a text file's text, read-only and in a
/// fixed-width font, and a source file's too; a file larger than the
/// limit shows its beginning only, and a binary file, a ZIP, a folder
/// and several items say "No preview available.", as Windows 11's
/// Preview pane does. Nothing selected says "Select a file to preview.".
///
/// parity: VIEW-070
#[gtk::test]
fn the_preview_pane_shows_text_and_says_when_it_cannot() {
    let fixture = Fixture::standard();
    std::fs::write(fixture.path("main.rs"), "fn main() {\n    println!(\"hi\");\n}\n").expect("source");
    let line = "2026-09-14 09:30:00 INFO request served\n";
    let log = line.repeat(3 * 1024 * 1024 / line.len());
    std::fs::write(fixture.path("server.log"), &log).expect("log");
    let mut binary = b"MZ\x90\0\x03\0\0\0".to_vec();
    binary.extend((0..4096_u32).map(|n| (n * 7 % 251) as u8));
    std::fs::write(fixture.path("setup.exe"), &binary).expect("binary");
    std::fs::write(fixture.path("Bundle.zip"), b"PK\x03\x04\x14\0\0\0\0\0").expect("zip");
    let wide = "x".repeat(199) + "\n";
    std::fs::write(
        fixture.path("wide.log"),
        wide.repeat(2 * 1024 * 1024 / wide.len()),
    )
    .expect("log");
    std::os::unix::fs::symlink(fixture.path("Notes 2.txt"), fixture.path("Link.txt")).expect("link");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();

    wait_until("the hint with nothing selected", || {
        pane.preview_message().as_deref() == Some("Select a file to preview.")
    });

    test.select_named("Notes 2.txt");
    wait_until("the text", || {
        pane.preview_text().as_deref() == Some("Synthetic test data\n")
    });

    // A link to a text file shows the file's text.
    test.select_named("Link.txt");
    wait_until("the linked text", || {
        pane.preview_text().as_deref() == Some("Synthetic test data\n")
    });

    test.select_named("main.rs");
    wait_until("the source", || {
        pane.preview_text()
            .is_some_and(|text| text.starts_with("fn main() {"))
    });

    test.select_named("server.log");
    wait_until("the log's beginning", || pane.preview_text().is_some());
    let shown = pane.preview_text().expect("text");
    assert!(log.starts_with(&shown), "the beginning, unchanged");
    assert_eq!(shown.lines().count(), 20_000, "its first 20,000 lines");
    // A log of long lines stops at the first mebibyte instead.
    test.select_named("wide.log");
    wait_until("the wide log", || {
        pane.preview_text().is_some_and(|text| text.starts_with("xxx"))
    });
    let shown = pane.preview_text().expect("text").len();
    assert!(shown <= 1024 * 1024 && shown > 1000 * 1024, "{shown}");

    for name in ["setup.exe", "Bundle.zip", "Documents"] {
        test.select_named(name);
        wait_until(name, || {
            pane.preview_message().as_deref() == Some("No preview available.")
        });
    }

    test.window.folder_model().select_all();
    wait_until("several items", || {
        pane.preview_message().as_deref() == Some("No preview available.")
    });
}

/// Moving from one text file to another keeps the first one's text
/// until the second one's is read, or for a moment, then the second
/// one's loading view (#77): never a blank pane; a file with no preview
/// then replaces it with the usual message.
///
/// parity: VIEW-070, PROP-010
#[gtk::test]
fn the_preview_pane_keeps_the_page_before_until_the_next_is_read() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Alpha.txt"), "alpha\n").expect("text");
    std::fs::write(fixture.path("Beta.txt"), "beta\n").expect("text");
    std::fs::write(fixture.path("setup.exe"), b"MZ\x90\0\x03\0\0\0\0\0\xff\xfe\0\0").expect("binary");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("Alpha.txt");
    wait_until("the first text", || {
        pane.preview_text().as_deref() == Some("alpha\n")
    });

    test.select_named("Beta.txt");
    assert_eq!(
        pane.visible_preview_text().as_deref(),
        Some("alpha\n"),
        "the page before stays"
    );
    assert_eq!(pane.page_outdated(), (true, false), "no loading view yet");
    wait_until("the second text", || {
        let shown = pane.visible_preview_text();
        assert!(shown.is_some() || pane.page_outdated().1, "never a blank pane");
        shown.as_deref() == Some("beta\n")
    });
    assert_eq!(pane.page_outdated(), (false, false));

    test.select_named("setup.exe");
    wait_until("the message", || {
        pane.preview_message().as_deref() == Some("No preview available.")
    });
    assert_eq!(pane.page_outdated(), (false, false));
    assert_eq!(pane.preview_text(), None, "nothing of the text is left");
}

/// A text changed on disk keeps its page until it is read again, with no
/// loading view (#77).
///
/// parity: VIEW-070
#[gtk::test]
fn a_text_changed_on_disk_keeps_its_page_until_read_again() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Alpha.txt"), "alpha\n").expect("text");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("Alpha.txt");
    wait_until("the text", || pane.preview_text().as_deref() == Some("alpha\n"));

    let _later = super::enlarged_preview::LaterReads::new();
    std::fs::write(fixture.path("Alpha.txt"), "alpha again\n").expect("text");
    let file = std::fs::File::options()
        .write(true)
        .open(fixture.path("Alpha.txt"))
        .expect("the file");
    file.set_modified(std::time::SystemTime::now() + Duration::from_secs(60))
        .expect("its time");
    wait_until("the text read again", || {
        assert!(!pane.page_outdated().1, "no loading view");
        assert!(pane.visible_preview_text().is_some(), "never a blank pane");
        pane.visible_preview_text().as_deref() == Some("alpha again\n")
    });
}

/// Arrowing through text files keeps the first one's text for 150 ms
/// from the first change only, however often the selection changes
/// meanwhile; then each file's loading view shows (#77), never the first
/// text under another name, never a blank pane and never a ring, until
/// the last one's text is read.
///
/// parity: VIEW-070, PROP-010
#[gtk::test]
fn arrowing_through_files_shows_each_file_after_a_moment() {
    let fixture = Fixture::empty();
    let names: Vec<String> = (1..=7).map(|number| format!("Text {number}.txt")).collect();
    for name in &names {
        std::fs::write(fixture.path(name), format!("{name}\n")).expect("text");
    }
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named(&names[0]);
    let first = format!("{}\n", names[0]);
    wait_until("the first text", || {
        pane.preview_text().as_deref() == Some(first.as_str())
    });

    // As an arrow key's autorepeat moves the selection: every 40 ms,
    // faster than anything is read.
    let start = Instant::now();
    let mut seen = Vec::new();
    for name in &names[1..] {
        test.select_named(name);
        wait_for(Duration::from_millis(40));
        seen.push((start.elapsed(), pane.visible_preview_text(), pane.page_outdated()));
    }
    for (elapsed, text, (outdated, loading)) in &seen {
        assert!(*outdated, "{seen:?}");
        assert!(
            text.as_deref() == Some(first.as_str()) || *loading,
            "never a blank pane: {seen:?}"
        );
        // 150 ms from the first change; a little more for the main loop
        // to run its timer.
        if *elapsed >= Duration::from_millis(210) {
            assert!(
                *loading,
                "the text before still shows after {elapsed:?}: {seen:?}"
            );
        }
    }
    assert!(!pane.loading_view().shows().1, "no ring while arrowing");
    let last = format!("{}\n", names[6]);
    wait_until("the last text", || {
        pane.visible_preview_text().as_deref() == Some(last.as_str())
    });
    assert_eq!(pane.page_outdated(), (false, false));
}

/// A Preview pane closed lets go of what it showed, so opened again it
/// never shows it, undimmed, while the selection made meanwhile is read.
///
/// parity: VIEW-070, PROP-010
#[gtk::test]
fn a_preview_pane_opened_again_never_shows_the_page_it_had() {
    let fixture = Fixture::empty();
    std::fs::write(fixture.path("Alpha.txt"), "alpha\n").expect("text");
    std::fs::write(fixture.path("Beta.txt"), "beta\n").expect("text");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("Alpha.txt");
    wait_until("the first text", || {
        pane.preview_text().as_deref() == Some("alpha\n")
    });

    test.activate("preview-pane", None);
    wait_until("the pane closed", || !pane.is_visible());
    assert_eq!(pane.visible_preview_text(), None, "let go of once closed");
    test.select_named("Beta.txt");
    test.activate("preview-pane", None);
    wait_until("the second text", || {
        let shown = pane.visible_preview_text();
        assert_ne!(shown.as_deref(), Some("alpha\n"), "the page it had");
        shown.as_deref() == Some("beta\n")
    });
}

/// A Rich Text Document shows its text, not its RTF markup: paragraphs on
/// their own lines, escaped and Unicode characters as characters, and
/// the font table, colors and other hidden groups left out. A new, empty
/// one made by New shows no text at all.
///
/// parity: VIEW-070
#[gtk::test]
fn the_preview_pane_shows_a_rich_text_documents_text_not_its_markup() {
    let fixture = Fixture::standard();
    std::fs::write(
        fixture.path("Letter.rtf"),
        "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Calibri;}}{\\colortbl;\\red255\\green0\\blue0;}\
         {\\*\\generator Example 1.0;}\\f0\\fs22 Dear \\b Sam\\b0 ,\\par \
         Caf\\'e9 prices rose 5\\u8364?.\\par\\pard Thanks\\{!\\}\\par}\n",
    )
    .expect("rtf");
    std::fs::write(
        fixture.path("New Rich Text Document.rtf"),
        ox_core::ops::NewDocument::RichTextDocument.contents(),
    )
    .expect("rtf");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();

    test.select_named("Letter.rtf");
    wait_until("the letter's text", || {
        pane.preview_text().as_deref() == Some("Dear Sam,\nCafé prices rose 5€.\nThanks{!}\n")
    });

    test.select_named("New Rich Text Document.rtf");
    wait_until("no text", || {
        pane.preview_text().is_some_and(|text| !text.contains('\\'))
    });
    assert_eq!(pane.preview_text().as_deref(), Some("\n"));
}

/// A picture is shown whole, as large as the pane allows and with its
/// shape, without widening the pane; a quick run through several files
/// ends on the last one's contents.
///
/// parity: VIEW-070
#[gtk::test]
fn the_preview_pane_fits_a_picture_and_follows_the_last_selection() {
    let fixture = Fixture::with_files(12);
    let picture = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 2000, 1000)
        .expect("a picture");
    picture.fill(0x3366_99ff);
    picture.savev(fixture.path("Wide.png"), "png", &[]).expect("png");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    let width = pane.width();

    test.select_named("Wide.png");
    wait_until("the picture", || pane.preview_picture_size().is_some());
    let (shown_width, shown_height) = pane.preview_picture_size().expect("a picture");
    assert_eq!(shown_width, shown_height * 2, "its shape");
    assert!(shown_width < 2000, "decoded to the pane's size, not its own");
    wait_for_frames(&test.window, 2);
    assert_eq!(pane.width(), width, "the pane keeps its width");

    for number in 0..12 {
        test.select_named(&format!("file {number:04}.txt"));
    }
    std::fs::write(fixture.path("file 0011.txt"), b"last\n").expect("last");
    test.select_named("Wide.png");
    test.select_named("file 0011.txt");
    wait_until("the last file's text", || {
        pane.preview_text().as_deref() == Some("last\n")
    });
}

/// Audio keeps the player the pane showed before, in the Details
/// column.
///
/// parity: VIEW-070
#[gtk::test]
fn the_preview_pane_keeps_the_player_for_audio() {
    let fixture = Fixture::empty();
    fixture.write("Song.mp3");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("Song.mp3");
    wait_until("the column", || pane.shows_details_column());
    assert_eq!(pane.preview_message(), None);
}

/// Opening the Preview pane while no pane is open shows the selected
/// file's contents at once, in every view, not the Details column's
/// picture of it.
///
/// parity: VIEW-070
#[gtk::test]
fn opening_the_preview_pane_shows_the_selected_files_contents_at_once() {
    for view in ["details", "compact", "tiles"] {
        let fixture = Fixture::standard();
        let test = super::geometry::laid_out(&fixture.uri());
        test.activate("view", Some(view));
        let pane = test.window.imp().details_pane.get();
        assert!(!pane.is_visible(), "no pane open in a new window");
        test.select_named("Notes 2.txt");
        wait_for_frames(&test.window, 2);

        test.activate("preview-pane", None);

        wait_until(&format!("the text in {view}"), || {
            pane.preview_text().as_deref() == Some("Synthetic test data\n")
        });
        assert!(
            !pane.shows_details_column(),
            "{view}: the contents, not the column"
        );
    }
}

/// A Preview pane hidden by a narrow window shows the selection made
/// meanwhile once the window is wide again.
///
/// parity: VIEW-070, LOOK-022
#[gtk::test]
fn a_preview_pane_back_from_a_narrow_window_shows_the_new_selection() {
    let fixture = Fixture::standard();
    std::fs::write(fixture.path("main.rs"), "fn main() {}\n").expect("source");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("Notes 2.txt");
    wait_until("the first text", || {
        pane.preview_text().as_deref() == Some("Synthetic test data\n")
    });
    super::narrow_windows::resize(&test, 940);
    assert!(!pane.is_visible(), "no room for the pane");

    test.select_named("main.rs");
    wait_for_frames(&test.window, 2);
    super::narrow_windows::resize(&test, 1320);

    assert!(pane.is_visible(), "the pane comes back");
    wait_until("the new selection's text", || {
        pane.preview_text().as_deref() == Some("fn main() {}\n")
    });
}

/// The text preview's text view inside `widget`, the Preview pane or
/// Quick preview's own pane.
pub(super) fn text_preview_of(widget: &impl IsA<gtk::Widget>) -> gtk::TextView {
    crate::test_support::harness::descendants::<gtk::TextView>(widget)
        .into_iter()
        .find(|view| view.has_css_class("preview-text"))
        .expect("the text preview")
}

/// What `widget` paints near its bottom-right corner, where no text is:
/// the colour, and the alpha (0 where the box lets the card show
/// through).
pub(super) fn corner_paint(widget: &impl IsA<gtk::Widget>) -> (gtk::gdk::RGBA, u8) {
    let rows = pixel_rows(&painted(widget));
    let row = &rows[rows.len().saturating_sub(4)];
    let pixel = row[row.len().saturating_sub(4)];
    let [red, green, blue] = unpremultiplied_rgb(pixel);
    (gtk::gdk::RGBA::new(red, green, blue, 1.0), pixel[3])
}

/// Asserts that `widget` paints `colour`, opaque, near its bottom-right
/// corner.
pub(super) fn assert_paints_opaque(widget: &impl IsA<gtk::Widget>, colour: gtk::gdk::RGBA, what: &str) {
    let (painted, alpha) = corner_paint(widget);
    assert_same_colour(painted, colour, what);
    assert_eq!(alpha, u8::MAX, "{what}: opaque");
}

/// Saves "Text previews follow the theme" as `on` and waits until
/// `test`'s window follows it.
pub(super) fn set_text_previews_follow_theme(test: &TestWindow, on: bool) {
    test.context.update_preferences(
        ox_core::settings::PreferencesUpdate {
            text_previews_follow_theme: Some(on),
            ..ox_core::settings::PreferencesUpdate::default()
        },
        |result| result.expect("saved"),
    );
    wait_until("the window to follow the setting", || {
        test.window.has_css_class("text-preview-paper") != on
    });
    wait_for_frames(&test.window, 2);
}

/// The color the skin's `name` stands for.
fn named_color(widget: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::gdk::RGBA> {
    #[expect(deprecated, reason = "GTK 4 has no other way to read a named color")]
    widget.style_context().lookup_color(name)
}

/// By default a text file's preview follows the theme: in the dark
/// theme it is light text on the pane's own #191919. "Text previews
/// follow the theme" off makes it black on white at once, as Windows 11's
/// text preview stays when File Explorer is dark, and on again it
/// follows the theme again, without a restart; a window opened while it
/// is off starts black on white. In the light theme it is
/// black on white either way, and PDF and Office pages stay white paper
/// in every case.
///
/// parity: VIEW-070
#[gtk::test]
fn a_text_preview_follows_the_theme_unless_it_is_black_on_white_like_windows() {
    let dark_surface = css_colour("#191919");
    let dark_text = css_colour("#f1f1f1");
    let white = css_colour("#fff");
    let black = css_colour("#000");
    let _theme = crate::test_support::harness::ThemeGuard::keep();
    let skin = crate::test_support::harness::skin();
    skin.set_theme(ox_core::settings::Theme::Dark);
    let fixture = Fixture::standard();
    let test = preview_window(&fixture);
    assert!(
        test.context
            .settings_data()
            .preferences
            .text_previews_follow_theme,
        "on by default"
    );
    let pane = test.window.imp().details_pane.get();
    test.select_named("Notes 2.txt");
    wait_until("the text", || pane.preview_text().is_some());
    wait_for_frames(&test.window, 3);
    let text = text_preview_of(&pane);
    let page_is_white = || {
        named_color(&text, "ox_document_page")
            .is_some_and(|page| (page.red(), page.green(), page.blue()) == (1.0, 1.0, 1.0))
    };

    assert!(!test.window.has_css_class("text-preview-paper"));
    assert_same_colour(text.color(), dark_text, "light text");
    assert_paints_opaque(&text, dark_surface, "the dark box");
    assert!(page_is_white(), "PDF pages stay white");

    set_text_previews_follow_theme(&test, false);
    assert_same_colour(text.color(), black, "black text");
    assert_paints_opaque(&text, white, "the white box");
    assert!(page_is_white(), "PDF pages stay white");
    let second = test.open_beside(&fixture.uri());
    assert!(
        second.window.has_css_class("text-preview-paper"),
        "a window opened while it is off starts black on white"
    );
    drop(second);

    set_text_previews_follow_theme(&test, true);
    assert_same_colour(text.color(), dark_text, "light text again");
    assert_same_colour(corner_paint(&text).0, dark_surface, "the dark box again");

    skin.set_theme(ox_core::settings::Theme::Light);
    wait_for_frames(&test.window, 3);
    for follow_theme in [true, false] {
        set_text_previews_follow_theme(&test, follow_theme);
        assert_same_colour(text.color(), black, "black text");
        assert_paints_opaque(&text, white, "the white box");
        assert!(page_is_white(), "PDF pages stay white");
    }
    set_text_previews_follow_theme(&test, true);
}

/// A long line wraps between characters without the hyphen Pango would
/// insert where it breaks a word: the whole text carries a tag that
/// turns inserted hyphens off, so `source_port` never reads
/// `sour-ce_port`.
///
/// parity: VIEW-070
#[gtk::test]
fn a_long_line_wraps_without_inserted_hyphens() {
    let fixture = Fixture::standard();
    let line = "2026-09-14 09:30:00 source_port=".to_owned() + &"source_port_".repeat(40) + "\n";
    std::fs::write(fixture.path("ports.log"), line.repeat(3)).expect("log");
    let test = preview_window(&fixture);
    let pane = test.window.imp().details_pane.get();
    test.select_named("ports.log");
    wait_until("the log", || pane.preview_text().is_some());
    let shown = pane.preview_text().expect("the log's text");
    assert_eq!(shown, line.repeat(3), "the text itself is unchanged");
    let text = text_preview_of(&pane);
    assert_eq!(text.wrap_mode(), gtk::WrapMode::WordChar, "long lines still wrap");
    let buffer = text.buffer();
    let start = buffer.start_iter();
    let no_hyphens = start
        .tags()
        .into_iter()
        .find(|tag| tag.is_insert_hyphens_set() && !tag.is_insert_hyphens())
        .expect("a tag that turns inserted hyphens off");
    let mut end = start;
    end.forward_to_tag_toggle(Some(&no_hyphens));
    assert!(end.is_end(), "it covers the whole text, up to {}", end.offset());

    // The next text shown carries it too.
    test.select_named("Notes 2.txt");
    wait_until("the next text", || {
        pane.preview_text().as_deref() == Some("Synthetic test data\n")
    });
    let start = buffer.start_iter();
    assert!(start.has_tag(&no_hyphens));
    let mut end = start;
    end.forward_to_tag_toggle(Some(&no_hyphens));
    assert!(end.is_end());
}
