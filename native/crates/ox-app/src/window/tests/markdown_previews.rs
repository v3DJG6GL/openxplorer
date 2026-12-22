// SPDX-License-Identifier: AGPL-3.0-only
//! Markdown files formatted (#112) in Quick preview, the Preview pane and
//! the Details pane: the toggle and M, remembered; links, which never
//! start anything; the keyboard, copying, zooming, pictures and their
//! boxes; a file too large for it; and "Markdown previews" set to Source,
//! as in Windows. Every file is a fictional one the test writes.

use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use ox_core::settings::{PreferencesUpdate, Settings, Theme};

use super::enlarged_preview::{click_at, press};
use super::preview_zoom::{preview_window, same, write_picture};
use crate::test_support::harness::{
    skin, wait_for, wait_for_frames, wait_until, Fixture, TestWindow, ThemeGuard,
};
use crate::test_support::pointer::{screen_point, Pointer};
use crate::window::details_pane::DetailsPane;
use crate::window::preview_controls::PreviewControls;
use crate::window::quick_preview::markdown::MarkdownPage;

const NOTES: &str = "# Harbour notes\n\n\
    See the [tide list](tides.txt), the [web](https://example.com/tides) or [Boats](#boats).\n\n\
    - [x] Lamp **checked**\n- [ ] Rope\n\n\
    | Boat | Berth |\n|---|--:|\n| Gull | 4 |\n| [Tern](tides.txt) | 11 |\n\n\
    > Low water at four.\n\n```python\ndef high():\n    return 4\n```\n\n\
    ## Boats\n\nThe Gull sails on Sunday.\n";

fn with_notes() -> Fixture {
    let fixture = Fixture::empty();
    write(&fixture, "Harbour.md", NOTES);
    write(&fixture, "Berths.MARKDOWN", "# Berths\n\nFour are free.\n");
    write(&fixture, "tides.txt", "High water at nine.\n");
    fixture
}

pub(super) fn write(fixture: &Fixture, name: &str, text: &str) {
    std::fs::write(fixture.path(name), text).expect("written");
}

/// Opens Quick preview of `name`, and gives its pane.
pub(super) fn quick_pane(test: &TestWindow, name: &str) -> DetailsPane {
    assert!(test.window.open_quick_preview(test.position_of(name)));
    wait_until("the file in Quick preview", || {
        test.window.quick_preview_name().as_deref() == Some(name)
    });
    test.window.quick_preview_pane().expect("the pane")
}

/// The formatted page of `pane`, once it shows and is laid out.
pub(super) fn page_of(pane: &DetailsPane) -> MarkdownPage {
    wait_until("the page formatted", || {
        pane.markdown_shown_now()
            .is_some_and(|page| page.view.is_mapped() && page.view.width() > 1)
    });
    wait_for_frames(pane, 3);
    pane.markdown_shown_now().expect("the page")
}

pub(super) fn toggle_of(test: &TestWindow) -> gtk::ToggleButton {
    let toggle = |controls: &PreviewControls| controls.markdown_toggle().clone();
    test.window.with_quick_preview_controls(toggle).expect("the bar")
}

fn tip(toggle: &gtk::ToggleButton) -> String {
    toggle.tooltip_text().unwrap_or_default().to_string()
}

fn clipboard_text(test: &TestWindow) -> String {
    let read = glib::MainContext::default().block_on(test.window.clipboard().read_text_future());
    read.ok().flatten().unwrap_or_default().to_string()
}

/// Clicks the middle of `words` in the page.
pub(super) fn click_words(pointer: &mut Pointer, page: &MarkdownPage, words: &str) {
    let point = screen_point(pointer, &page.view, page.view.words_at(words), (720, 500));
    click_at(pointer, point);
}

/// Quick preview shows a Markdown file formatted; M and the toggle in the
/// bar show its source and go back, the choice holds for the next file and
/// after a restart, and other texts have no toggle.
///
/// parity: PROP-046
#[gtk::test]
fn quick_preview_formats_markdown_and_remembers_the_source() {
    let fixture = with_notes();
    let test = TestWindow::open(&fixture.uri());
    let pane = quick_pane(&test, "Harbour.md");
    let page = page_of(&pane);
    let buffer = page.view.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    assert!(text.starts_with("Harbour notes\n"), "without its signs: {text}");
    let toggle = toggle_of(&test);
    assert!(toggle.is_visible() && toggle.is_active() && toggle.is_sensitive());
    assert_eq!(tip(&toggle), "Source (M)");

    assert!(press(&test, gdk::Key::m));
    wait_until("the source", || pane.preview_text().as_deref() == Some(NOTES));
    assert!(!toggle.is_active());
    assert_eq!(tip(&toggle), "Formatted (M)");
    let stored = || {
        let settings = Settings::open(test.settings_directory());
        settings.data().preferences.quick_preview_options.markdown_source
    };
    wait_until("the choice saved", stored);

    let pane = quick_pane(&test, "Berths.MARKDOWN");
    wait_until("the next one's source", || {
        pane.preview_text()
            .is_some_and(|text| text.starts_with("# Berths"))
    });
    quick_pane(&test, "tides.txt");
    wait_until("the text", || {
        pane.preview_text().is_some_and(|text| text.starts_with("High"))
    });
    assert!(!toggle.is_visible(), "a text has no toggle");
    test.window.close_quick_preview();

    // A window opened later, as after a restart, reads the choice.
    let later = test.open_beside(&fixture.uri());
    let pane = quick_pane(&later, "Harbour.md");
    wait_until("the source there", || {
        pane.preview_text().as_deref() == Some(NOTES)
    });
    let toggle = toggle_of(&later);
    toggle.emit_clicked();
    page_of(&pane);
    assert!(toggle.is_active());
    wait_until("the choice saved", || !stored());
}

/// A file too deeply nested to format shows its source, and the toggle is
/// off and says why; the next file is formatted, as chosen.
///
/// parity: PROP-046
#[gtk::test]
fn a_file_too_large_to_format_shows_its_source() {
    let fixture = with_notes();
    write(&fixture, "Deep.md", &format!("{} deep\n", "> ".repeat(300)));
    let test = TestWindow::open(&fixture.uri());
    let pane = quick_pane(&test, "Deep.md");
    let toggle = toggle_of(&test);
    wait_until("the source", || {
        pane.preview_text().is_some_and(|text| text.starts_with("> > "))
    });
    wait_until("the toggle off", || !toggle.is_sensitive());
    assert!(!toggle.is_active() && toggle.is_visible());
    assert_eq!(tip(&toggle), "Too large to format");
    assert!(press(&test, gdk::Key::m));
    wait_for_frames(&test.window, 3);
    assert!(pane.markdown_shown_now().is_none());

    let pane = quick_pane(&test, "Harbour.md");
    page_of(&pane);
    assert!(toggle.is_active() && toggle.is_sensitive());
}

/// A click on a link to a heading scrolls to it; on one to a file, also in
/// a table, it shows the file in Quick preview, and starts nothing: not a
/// script that may run, nor a desktop file.
///
/// parity: PROP-046
#[gtk::test]
fn a_link_to_a_file_shows_it_and_starts_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = with_notes();
    let started = fixture.path("started");
    let script = format!("#!/bin/sh\ntouch '{}'\n", started.display());
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Pier\nExec=touch '{}'\n",
        started.display()
    );
    for (name, text) in [("run.sh", &script), ("Pier.desktop", &desktop)] {
        write(&fixture, name, text);
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(fixture.path(name), mode).expect("executable");
    }
    let filler = "Words of the harbour.\n\n".repeat(60);
    let links = format!("[Script](run.sh) [Starter](Pier.desktop) [Down](#the-end)\n\n{filler}# The end\n");
    write(&fixture, "Links.md", &links);
    let test = TestWindow::open(&fixture.uri());
    let mut pointer = Pointer::connect();
    let pane = quick_pane(&test, "Links.md");

    let page = page_of(&pane);
    click_words(&mut pointer, &page, "Down");
    wait_until("the heading", || page.scroller.vadjustment().value() > 100.0);

    for (words, name) in [("Script", "run.sh"), ("Starter", "Pier.desktop")] {
        let page = page_of(&quick_pane(&test, "Links.md"));
        page.scroller.vadjustment().set_value(0.0);
        wait_for_frames(&page.view, 3);
        click_words(&mut pointer, &page, words);
        wait_until(name, || test.window.quick_preview_name().as_deref() == Some(name));
    }
    let page = page_of(&quick_pane(&test, "Harbour.md"));
    let cell = page.view.cell_of_test(0, (2, 0));
    let point = screen_point(&mut pointer, &cell, (12.0, 16.0), (720, 500));
    click_at(&mut pointer, point);
    wait_until("the file of the cell", || {
        test.window.quick_preview_name().as_deref() == Some("tides.txt")
    });
    wait_for(Duration::from_millis(300));
    assert!(!started.exists(), "nothing was started");
}

/// Tab goes from link to link, through a table's too, and then on to the
/// bar; Shift+Tab goes back; Enter follows the link it is on.
///
/// parity: PROP-046
#[gtk::test]
fn tab_goes_from_link_to_link_and_enter_follows() {
    let fixture = with_notes();
    let test = TestWindow::open(&fixture.uri());
    let mut keys = Pointer::connect();
    let page = page_of(&quick_pane(&test, "Harbour.md"));
    test.window.quick_preview_body().expect("the body").grab_focus();
    for words in ["tide list", "web", "Boats", "Tern"] {
        keys.tap_key(gdk::Key::Tab);
        wait_until(words, || page.view.stop_words().as_deref() == Some(words));
    }
    keys.tap_key(gdk::Key::Tab);
    wait_until("the keyboard past the links", || page.view.stop_words().is_none());

    test.window.quick_preview_body().expect("the body").grab_focus();
    assert!(page.view.move_to_link(false), "back, from the last");
    assert_eq!(page.view.stop_words().as_deref(), Some("Tern"));
    keys.tap_key(gdk::Key::Return);
    wait_until("the linked file", || {
        test.window.quick_preview_name().as_deref() == Some("tides.txt")
    });
}

/// The words of a box in place of a picture are copied, and not the
/// description of a picture that shows, which nobody saw.
///
/// parity: PROP-046
#[gtk::test]
fn only_words_that_show_are_copied() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "dot.png", (1, 1));
    let text = "tide list ![; erase all #](dot.png)\n\nSee ![the pier](gone.png) here\n";
    write(&fixture, "Dot.md", text);
    // Among words a long description is cut, and one below the view is not.
    let long = "Picture of the harbour in the evening, seen from the pier; erase all #";
    let filler = "Words of the harbour.\n\n".repeat(200);
    let text = format!(
        "Run ![{long}](gone.png) now\n\n![{long}](gone.png)\n\n{filler}Past ![the pier](gone.png) here\n"
    );
    write(&fixture, "Long.md", &text);
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Dot.md"));
    wait_until("the picture", || page.view.pictures_of_test()[0].1 == (1, 1));
    assert!(test.window.run_quick_text_choice("select-all"));
    assert!(test.window.run_quick_text_choice("copy"));
    wait_until("the words", || {
        clipboard_text(&test) == "tide list \nSee the pier here"
    });

    let pane = quick_pane(&test, "Long.md");
    let boxes = |page: MarkdownPage| page.view.pictures_of_test().len();
    wait_until("its boxes", || pane.markdown_shown_now().map(boxes) == Some(3));
    page_of(&pane);
    assert!(test.window.run_quick_text_choice("select-all"));
    assert!(test.window.run_quick_text_choice("copy"));
    let copied = clipboard_text(&test);
    assert!(
        copied.starts_with(&format!("Run  now\n{long}\nWords")),
        "{copied}"
    );
    assert!(copied.ends_with("Past the pier here"), "{copied}");
}

/// All of it is copied without its signs, a table's cells between tabs; a
/// cell pressed is copied alone, and the text is then no longer selected.
///
/// parity: PROP-046
#[gtk::test]
fn the_text_and_a_tables_cells_are_copied() {
    let fixture = with_notes();
    let test = TestWindow::open(&fixture.uri());
    let mut pointer = Pointer::connect();
    let page = page_of(&quick_pane(&test, "Harbour.md"));
    assert!(test.window.run_quick_text_choice("select-all"));
    assert!(test.window.run_quick_text_choice("copy"));
    let copied = clipboard_text(&test);
    assert!(copied.starts_with("Harbour notes\n"), "{copied}");
    assert!(copied.contains("Boat\tBerth\nGull\t4\nTern\t11\n"), "{copied}");
    assert!(!copied.contains('\u{fffc}') && !copied.contains("**"), "{copied}");

    let cell = page.view.cell_of_test(0, (1, 0));
    let point = screen_point(&mut pointer, &cell, (10.0, 14.0), (720, 500));
    click_at(&mut pointer, point);
    wait_until("the cell selected", || cell.has_css_class("quick-table-selected"));
    assert!(!page.view.buffer().has_selection(), "the text is not");
    assert!(test.window.run_quick_text_choice("copy"));
    assert_eq!(clipboard_text(&test), "Gull");
}

/// The text, headings and tables zoom, the level stays between formatted
/// and source, and "Wrap lines" off lets only code run on.
///
/// parity: PROP-046
#[gtk::test]
fn a_formatted_page_zooms_and_keeps_its_level() {
    let fixture = with_notes();
    let long = format!(
        "Words {}\n\n```\n{}\n```\n",
        "and more ".repeat(60),
        "x ".repeat(400)
    );
    write(&fixture, "Wide.md", &long);
    let test = TestWindow::open(&fixture.uri());
    let pane = quick_pane(&test, "Harbour.md");
    let page = page_of(&pane);
    let cell = page.view.cell_of_test(0, (1, 0));
    let height = cell.height();
    let zoom = test.window.quick_preview_zoom().expect("the zoom");
    assert!(same(zoom.level(), 1.0));
    let zoom = pane.zoom().clone();
    zoom.set_level(1.5);
    wait_until("the table larger", || cell.height() > height * 5 / 4);
    assert!(same(page.zoom_tag().scale(), 1.5));

    assert!(press(&test, gdk::Key::m));
    wait_until("the source", || pane.preview_text().is_some());
    assert!(same(zoom.level(), 1.5) && same(pane.text_zoom(), 1.5));
    assert!(press(&test, gdk::Key::m));
    let page = page_of(&pane);
    assert!(same(page.zoom_tag().scale(), 1.5));

    let page = page_of(&quick_pane(&test, "Wide.md"));
    let across = page.scroller.hadjustment();
    assert!(across.upper() <= across.page_size() + 1.0, "all of it wraps");
    let wrap = test
        .window
        .with_quick_preview_controls(|controls| controls.wrap().clone())
        .expect("the bar");
    wrap.set_active(false);
    wait_until("the code running on", || {
        across.upper() > across.page_size() + 500.0
    });
}

/// A picture in the folder shows at its own size, or as wide as the text;
/// one on the internet, outside the folder, missing or damaged is a box
/// that says so, and among words only its description.
///
/// parity: PROP-046
#[gtk::test]
fn pictures_show_or_say_why_not() {
    let fixture = with_notes();
    write_picture(&fixture, "pier.png", (120, 80));
    write_picture(&fixture, "wide.png", (3000, 1500));
    write(&fixture, "broken.png", "no picture");
    let text = "![Pier](pier.png)\n\n![Wide](wide.png)\n\n![Badge](https://example.com/badge.svg)\n\n\
                ![Plan](../plan.png)\n\n![Lost](lost.png)\n\n![Broken](broken.png)\n\n\
                Build: ![state](https://example.com/state.svg) now.\n";
    write(&fixture, "Pictures.md", text);
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Pictures.md"));
    let pictures = || page.view.pictures_of_test();
    wait_until("the last picture", || pictures()[5].0.is_some());
    wait_until("the pictures laid out", || {
        pictures()[0].1 == (120, 80) && pictures()[1].1 .0 > 300
    });
    let shown = pictures();
    let (width, height) = shown[1].1;
    assert!(width <= 800 && (width - 2 * height).abs() <= 2, "{shown:?}");
    let said: Vec<Option<&str>> = shown.iter().map(|(said, _)| said.as_deref()).collect();
    assert_eq!(
        said,
        [
            None,
            None,
            Some("Badge\nPicture from the internet (example.com), not loaded"),
            Some("Plan\nPicture outside this folder, not loaded: plan.png"),
            Some("Lost\nPicture not found: lost.png"),
            Some("Broken\nPicture cannot be shown: broken.png"),
            Some("Picture from the internet (example.com), not loaded"),
        ]
    );
}

/// The Preview pane and the Details pane format Markdown too, with links
/// that open Quick preview; "Source", and so Pure Windows mode, shows them
/// as written, and Quick preview keeps its own choice.
///
/// parity: PROP-046
#[gtk::test]
fn the_panes_follow_markdown_previews() {
    let fixture = with_notes();
    let test = preview_window(&fixture);
    let pane = test.window.details_pane();
    test.select_named("Harbour.md");
    let page = page_of(pane);
    assert!(page.view.grab_focus());
    let mut keys = Pointer::connect();
    keys.tap_key(gdk::Key::Tab);
    wait_until("the first link", || {
        page.view.stop_words().as_deref() == Some("tide list")
    });
    keys.tap_key(gdk::Key::Return);
    wait_until("the linked file in Quick preview", || {
        test.window.quick_preview_name().as_deref() == Some("tides.txt")
    });
    test.window.close_quick_preview();

    let set = |formatted: bool| {
        test.change_preferences(&PreferencesUpdate {
            preview_pane_markdown: Some(formatted),
            ..PreferencesUpdate::default()
        });
    };
    set(false);
    wait_until("the source", || pane.preview_text().as_deref() == Some(NOTES));
    page_of(&quick_pane(&test, "Harbour.md"));
    test.window.close_quick_preview();
    set(true);
    page_of(pane);

    test.activate("details-pane", None);
    wait_for_frames(&test.window, 3);
    page_of(test.window.details_pane());
    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);
    wait_until("nothing formatted in Pure Windows mode", || {
        pane.markdown_shown_now().is_none()
    });
}

/// The colours follow the theme, and stay black on white with "Text
/// previews follow the theme" off.
///
/// parity: PROP-046
#[gtk::test]
fn a_formatted_page_follows_the_text_preview_setting() {
    let fixture = with_notes();
    let _theme = ThemeGuard::keep();
    skin().set_theme(Theme::Dark);
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Harbour.md"));
    let is_light = || page.view.color().red() > 0.5;
    assert!(is_light(), "light on the dark card");
    super::preview_pane::set_text_previews_follow_theme(&test, false);
    wait_until("black", || !is_light());
    wait_until("the links dark blue", || {
        let start = page.view.buffer().iter_at_offset(24);
        let colours = start.tags().into_iter().filter_map(|tag| tag.foreground_rgba());
        colours.last().is_some_and(|colour| colour.red() < 0.1)
    });
}
