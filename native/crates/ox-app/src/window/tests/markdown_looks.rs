// SPDX-License-Identifier: AGPL-3.0-only
//! What a formatted Markdown page (#112) draws beside its letters, in both
//! themes and reading directions, where its lines stand, what its keyboard
//! ring goes around and what is said of it, and the place it keeps.

use std::ops::Range;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use ox_core::markdown::Target;
use ox_core::settings::Theme;

use super::enlarged_preview::press;
use super::markdown_previews::{page_of, quick_pane, toggle_of, write};
use super::preview_zoom::{preview_window, write_picture};
use crate::test_support::harness::{
    descendants, drawn, skin, wait_for, wait_for_frames, wait_until, Drawn, Fixture, TestWindow, ThemeGuard,
};
use crate::test_support::pointer::Pointer;
use crate::text_size::TextSize;
use crate::window::preview_controls::PreviewControls;
use crate::window::quick_preview::markdown::{tooltip_of, MarkdownPage};

/// The first place of `words` in the page's text, tables and pictures as
/// one letter each.
fn place_of(page: &MarkdownPage, words: &str) -> i32 {
    let buffer = page.view.buffer();
    let text = buffer.slice(&buffer.start_iter(), &buffer.end_iter(), true);
    let byte = text
        .find(words)
        .unwrap_or_else(|| panic!("no {words:?} in {text:?}"));
    i32::try_from(text[..byte].chars().count()).expect("a place")
}

/// Where the letters at `places` are in the view: left, top, right, bottom.
fn letters_at(page: &MarkdownPage, places: Range<i32>) -> (i32, i32, i32, i32) {
    places
        .map(|place| {
            let letter = page.view.iter_location(&page.view.buffer().iter_at_offset(place));
            let (x, y) =
                page.view
                    .buffer_to_window_coords(gtk::TextWindowType::Widget, letter.x(), letter.y());
            let (from, to) = (x.min(x + letter.width()), x.max(x + letter.width()));
            (from, y, to, y + letter.height())
        })
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        .expect("letters")
}

fn letters(page: &MarkdownPage, words: &str) -> (i32, i32, i32, i32) {
    let start = place_of(page, words);
    letters_at(
        page,
        start..start + i32::try_from(words.chars().count()).expect("a length"),
    )
}

/// The colour the page takes from the skin for `class`.
fn colour_of(page: &MarkdownPage, class: &str) -> gdk::RGBA {
    let swatch = descendants::<gtk::Box>(&page.view)
        .into_iter()
        .find(|swatch| swatch.has_css_class(class));
    swatch.expect("a child with the colour").color()
}

/// Whether `pixel` is `colour` painted over the page's `blank`.
fn is_near(pixel: [u8; 3], colour: &gdk::RGBA, blank: [u8; 3]) -> bool {
    let parts = [colour.red(), colour.green(), colour.blue()];
    let near = |((pixel, part), blank): ((u8, f32), u8)| {
        let painted = part * 255.0 * colour.alpha() + f32::from(blank) * (1.0 - colour.alpha());
        (f32::from(pixel) - painted).abs() <= 6.0
    };
    pixel.into_iter().zip(parts).zip(blank).all(near)
}

/// The first and last of `across` where `picture` has `colour` at any of
/// `down`.
fn extent_of(
    picture: &Drawn,
    page: &MarkdownPage,
    colour: &gdk::RGBA,
    across: Range<i32>,
    down: Range<i32>,
) -> Option<(i32, i32)> {
    let blank = picture.colour_at(&page.view, (4.0, f64::from(down.start)));
    let mut there = across.filter(|x| {
        down.clone().any(|y| {
            is_near(
                picture.colour_at(&page.view, (f64::from(*x), f64::from(y))),
                colour,
                blank,
            )
        })
    });
    let first = there.next()?;
    Some((first, there.next_back().unwrap_or(first)))
}

/// The most colourful pixel of the letters of `words`, and how colourful:
/// letters in the text's colour are grey.
fn colour_in(picture: &Drawn, page: &MarkdownPage, words: &str) -> ([u8; 3], u8) {
    let (left, top, right, bottom) = letters(page, words);
    let strength =
        |pixel: [u8; 3]| pixel.iter().max().copied().unwrap_or(0) - pixel.iter().min().copied().unwrap_or(0);
    (left..right)
        .flat_map(|x| (top..bottom).map(move |y| (f64::from(x), f64::from(y))))
        .map(|point| picture.colour_at(&page.view, point))
        .map(|pixel| (pixel, strength(pixel)))
        .max_by_key(|(_, strength)| *strength)
        .expect("pixels")
}

const DRAWN: &str = "> Low water.\n\n- [x] Lamp\n- [ ] Rope\n\n```python\ndef high():\n```\n\n\
                     ![Pier](pier.png)\n\n---\n\nEnd\n";

/// A quote has its bar, a task its check box, code its box and its colours,
/// a picture its pixels and a rule its line, in the dark theme and again in
/// the light one while the page shows.
///
/// parity: PROP-046
#[gtk::test]
fn what_is_under_the_words_is_drawn_in_both_themes() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "pier.png", (120, 80));
    write(&fixture, "Drawn.md", DRAWN);
    let _theme = ThemeGuard::keep();
    skin().set_theme(Theme::Dark);
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Drawn.md"));
    wait_until("the picture", || page.view.pictures_of_test()[0].1 == (120, 80));
    let mut keywords = Vec::new();
    for theme in [Theme::Dark, Theme::Light] {
        skin().set_theme(theme);
        // Coloured again off the main thread.
        wait_for(Duration::from_millis(400));
        wait_until("the code in this theme's colours", || {
            let colour = colour_in(&drawn(&test.window), &page, "def").0;
            keywords.last() != Some(&colour)
        });
        let picture = drawn(&test.window);
        let left = page.view.left_margin();
        let at = |x: i32, y: i32| picture.colour_at(&page.view, (f64::from(x), f64::from(y)));
        let row = |words: &str| {
            let (_, top, _, bottom) = letters(&page, words);
            top.midpoint(bottom)
        };
        let blank = at(left / 2, row("Low"));

        let (words, low) = (letters(&page, "Low water").0, row("Low"));
        let bar = extent_of(
            &picture,
            &page,
            &colour_of(&page, "markdown-bar"),
            0..words,
            low..low + 1,
        );
        assert_eq!(bar, Some((left, left + 2)), "the quote's bar in {theme:?}");

        let link = colour_of(&page, "markdown-link");
        for (task, colour) in [("Lamp", link), ("Rope", colour_of(&page, "markdown-muted"))] {
            let (from, top, _, bottom) = letters(&page, task);
            let (first, last) =
                extent_of(&picture, &page, &colour, left..from, top..bottom).expect("a check box");
            assert!(first >= left && last - first >= 10, "{task}: {first} to {last}");
        }
        let (from, top, _, bottom) = letters(&page, "Rope");
        assert_eq!(
            extent_of(&picture, &page, &link, left..from, top..bottom),
            None,
            "not checked"
        );

        let code = letters(&page, "def").0;
        assert_ne!(
            at(code - 4, row("def")),
            blank,
            "the box around code in {theme:?}"
        );
        assert_eq!(at(left - 4, row("def")), blank, "and only there");
        let (keyword, strength) = colour_in(&picture, &page, "def");
        assert!(strength > 25, "a coloured word: {keyword:?}");
        assert!(
            colour_in(&picture, &page, "Lamp").1 < 25,
            "words are not coloured"
        );
        keywords.push(keyword);

        let (x, y, ..) = letters_at(
            &page,
            place_of(&page, "\u{fffc}")..place_of(&page, "\u{fffc}") + 1,
        );
        assert_eq!(at(x + 60, y + 40), [0x33, 0x66, 0x99], "the picture");
        let line = extent_of(
            &picture,
            &page,
            &colour_of(&page, "markdown-line"),
            left..page.view.width(),
            y + 85..row("End") - 10,
        );
        let line = line.expect("the rule");
        assert_eq!(line, (left, page.view.width() - page.view.right_margin() - 1));
    }
}

/// Words from right to left have the quote's bar and the check box at the
/// right, beside the first word.
///
/// parity: PROP-046
#[gtk::test]
fn right_to_left_words_have_their_marks_at_the_right() {
    let fixture = Fixture::empty();
    write(
        &fixture,
        "Rtl.md",
        "> اقتباس عربي\n\n- [ ] مهمة مفتوحة\n\n1. اول\n",
    );
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Rtl.md"));
    let picture = drawn(&test.window);
    let right = page.view.width() - page.view.right_margin();
    let (_, top, words, bottom) = letters(&page, "اقتباس");
    let bar = colour_of(&page, "markdown-bar");
    let bar = extent_of(&picture, &page, &bar, words..right + 10, top + 2..top + 3);
    assert_eq!(bar, Some((right - 3, right - 1)), "{top} {bottom}");
    assert!(words < right - 10, "the words clear of it: {words} of {right}");
    let (_, top, words, bottom) = letters(&page, "مهمة");
    let muted = colour_of(&page, "markdown-muted");
    let (first, last) = extent_of(&picture, &page, &muted, words..right, top..bottom).expect("the box");
    assert!(
        first > words && last - first >= 10,
        "{first} to {last} past {words}"
    );
    let number = letters(&page, "1.");
    assert!(
        number.0 > letters(&page, "اول").2 && number.2 <= right,
        "{number:?}"
    );
}

/// The words of every item of a list stand under each other, also where
/// they wrap and past number 99, and an item after code keeps its distance.
///
/// parity: PROP-046
#[gtk::test]
fn list_items_stand_in_line() {
    let fixture = Fixture::empty();
    let long = "words of the harbour ".repeat(20);
    let text = format!(
        "99. Alpha {long}\n100. Beta {long}\n\nBetween\n\n- Gamma\n\n  ```\n  code\n  ```\n- Delta\n"
    );
    write(&fixture, "List.md", &text);
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "List.md"));
    let first = letters(&page, "Alpha").0;
    for words in ["Alpha", "Beta"] {
        assert_eq!(letters(&page, words).0, first, "{words}");
        let mut wrapped = page.view.buffer().iter_at_offset(place_of(&page, words));
        assert!(page.view.forward_display_line(&mut wrapped));
        let wrapped = letters_at(&page, wrapped.offset()..wrapped.offset() + 1);
        assert!(
            (wrapped.0 - first).abs() <= 1,
            "{words}: {} and {first}",
            wrapped.0
        );
        assert!(letters(&page, "100.").2 < first, "its number before it");
    }
    let gap = letters(&page, "Delta").1 - letters(&page, "code").3;
    assert!(gap >= 18, "{gap} px below the words of the code");
}

/// The keyboard's ring goes around a link's words only, whatever letters it
/// has, and screen readers are told the words, a picture's description, and
/// the address.
///
/// parity: PROP-046
#[gtk::test]
fn the_ring_is_around_the_link_that_is_said() {
    let fixture = Fixture::empty();
    write_picture(&fixture, "pier.png", (60, 40));
    let long = "a long link ".repeat(20);
    write(
        &fixture,
        "Links.md",
        &format!(
            "[`tides.csv`](https://example.com/a) then many other words on the line\n\n\
         See [the list `x`](https://example.com/b)`code after` and more words\n\n\
         [![The pier](pier.png)](https://example.com/c) beside a picture\n\n\
         Before [{long}](https://example.com/d)\n"
        ),
    );
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Links.md"));
    wait_until("the picture", || page.view.pictures_of_test()[0].1 == (60, 40));
    let ring = colour_of(&page, "markdown-focus");
    let caption = || {
        test.window
            .with_quick_preview_controls(PreviewControls::caption_text)
            .flatten()
    };
    let own = caption();
    for (words, said) in [
        ("tides.csv", "tides.csv, https://example.com/a"),
        ("the list x", "the list x, https://example.com/b"),
        ("\u{fffc}", "The pier, https://example.com/c"),
    ] {
        assert!(page.view.move_to_link(true));
        assert_eq!(crate::announcement::LAST.with_borrow(Clone::clone), said);
        // And everyone sees where it leads, in the bar.
        assert_eq!(caption(), said.split(", ").nth(1).map(str::to_owned));
        let picture = drawn(&test.window);
        let (left, top, right, _) = letters(&page, words);
        // Its upper edge, above the letters.
        let edge = extent_of(&picture, &page, &ring, 0..page.view.width(), top - 1..top);
        let (first, last) = edge.unwrap_or_else(|| panic!("no ring around {words}"));
        assert!(
            (first - left).abs() <= 4 && (last - right).abs() <= 4,
            "{words}: {first} to {last}"
        );
    }
    // Of a link over several lines, the first.
    assert!(page.view.move_to_link(true));
    let picture = drawn(&test.window);
    let (left, top, ..) = letters(&page, "a long");
    let edge = extent_of(&picture, &page, &ring, 0..page.view.width(), top - 1..top);
    assert!(
        (edge.expect("the ring").0 - left).abs() <= 4,
        "{edge:?} and {left}"
    );
    page.view.go_to_stop(None);
    assert_eq!(caption(), own);
}

/// The tooltips of links, on words, in a table and on the box of a picture,
/// say where they lead, cut when that is very long.
///
/// parity: PROP-046
#[gtk::test]
fn tooltips_say_where_links_lead() {
    let long = format!("https://example.com/{}", "a".repeat(200_000));
    let tooltip = tooltip_of(&Target::Web(long)).expect("an address");
    assert!(tooltip.starts_with("https://example.com/a") && tooltip.ends_with('…'));
    assert_eq!(tooltip.chars().count(), 4_097);
    let fixture = Fixture::empty();
    write(
        &fixture,
        "Badge.md",
        "[![Sign in](https://bank.example/b.svg)](https://ci.example.com) and ![Sign](https://bank.example/b.svg)\n",
    );
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Badge.md"));
    let reason = "Picture from the internet (bank.example), not loaded";
    let said: Vec<_> = page
        .view
        .pictures_of_test()
        .into_iter()
        .map(|(said, _)| said)
        .collect();
    assert_eq!(
        said,
        [
            Some(format!("https://ci.example.com\n{reason}")),
            Some(reason.to_owned())
        ]
    );
}

/// All of the text selected takes every table with it; a cell pressed in
/// one lets the other go, and so does a press on the text.
///
/// parity: PROP-046
#[gtk::test]
fn only_one_selection_shows() {
    let fixture = Fixture::empty();
    write(
        &fixture,
        "Tables.md",
        "Words first\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\nWords between\n\n| C | D |\n|---|---|\n| 3 | 4 |\n",
    );
    let test = TestWindow::open(&fixture.uri());
    let mut pointer = Pointer::connect();
    let page = page_of(&quick_pane(&test, "Tables.md"));
    let marked = || {
        let tables = descendants::<gtk::Box>(&page.view);
        let tables = tables
            .iter()
            .filter(|table| table.has_css_class("markdown-table"));
        tables
            .map(|table| table.has_css_class("in-selection"))
            .collect::<Vec<_>>()
    };
    let cells = [0, 1].map(|table| page.view.cell_of_test(table, (1, 0)));
    let selected = || {
        cells
            .clone()
            .map(|cell| cell.has_css_class("quick-table-selected"))
    };
    assert!(test.window.run_quick_text_choice("select-all"));
    wait_until("both tables selected", || marked() == [true, true]);
    for (index, cell) in cells.iter().enumerate() {
        let point = crate::test_support::pointer::screen_point(&mut pointer, cell, (8.0, 14.0), (720, 500));
        super::enlarged_preview::click_at(&mut pointer, point);
        wait_until("one cell selected", || selected() == [index == 0, index == 1]);
        assert_eq!(marked(), [false, false]);
    }
    super::markdown_previews::click_words(&mut pointer, &page, "between");
    wait_until("no cell selected", || selected() == [false, false]);
}

/// Badges and pictures that are not shown among words are on one line, a
/// long description cut with "…", and no wider than the text.
///
/// parity: PROP-046
#[gtk::test]
fn badges_stand_in_one_line() {
    let fixture = Fixture::empty();
    let long = "A very long description ".repeat(20);
    write(
        &fixture,
        "Badges.md",
        &format!(
            "[![Build status](https://ci.example.com/b.svg)](https://ci.example.com) \
             ![Coverage](https://img.example.com/c.svg) and ![{long}](gone.png) among words\n"
        ),
    );
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Badges.md"));
    let labels = descendants::<gtk::Label>(&page.view);
    assert_eq!(labels.len(), 3);
    for label in &labels {
        assert_eq!(label.layout().line_count(), 1, "{}", label.text());
        assert!(
            label.height() < 30 && label.width() > 50,
            "{} high",
            label.height()
        );
    }
    assert!(!labels[0].layout().is_ellipsized() && !labels[1].layout().is_ellipsized());
    assert!(labels[2].layout().is_ellipsized() && labels[2].width() < 500);
}

/// The page and its tables follow the app's text size.
///
/// parity: PROP-046
#[gtk::test]
fn a_formatted_page_follows_the_text_size() {
    struct Size(TextSize);
    impl Drop for Size {
        fn drop(&mut self) {
            skin().set_text_size(self.0);
        }
    }
    let fixture = Fixture::empty();
    write(
        &fixture,
        "Size.md",
        "Words here\n\n- Item\n\n| A |\n|---|\n| 1 |\n",
    );
    let _size = Size(skin().text_size());
    let test = TestWindow::open(&fixture.uri());
    let page = page_of(&quick_pane(&test, "Size.md"));
    let measures = || {
        let (item, top, _, bottom) = letters(&page, "Item");
        [
            bottom - top,
            item - page.view.left_margin(),
            page.view.cell_of_test(0, (1, 0)).height(),
        ]
    };
    let before = measures();
    skin().set_text_size(TextSize::from_percent(150));
    wait_until("the page larger", || {
        measures()
            .iter()
            .zip(before)
            .all(|(now, before)| *now * 10 >= before * 14)
    });
}

/// The number after `word` at the top of `text`, or a few lines below.
fn number_at_top(text: &gtk::TextView, word: &str) -> i32 {
    let shown = text.visible_rect();
    let (start, _) = text.line_at_y(shown.y() + 5);
    let mut end = start;
    end.forward_lines(12);
    let words = text.buffer().text(&start, &end, false).to_string();
    let after = words
        .split(word)
        .nth(1)
        .unwrap_or_else(|| panic!("no {word:?} in {words:?}"));
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().expect("a number")
}

/// Formatted and source start where the other was, in words, in code and in
/// a long table; another file starts at its top.
///
/// parity: PROP-046
#[gtk::test]
fn switching_keeps_the_place() {
    let fixture = Fixture::empty();
    let part = |number: i32| {
        format!("## Heading {number}\n\nWords of the harbour that wrap in a narrow card, and more of them to be sure of it.\n\n- one\n- two\n\n")
    };
    let words: String = (0..80).map(part).collect();
    let code = (0..400)
        .map(|line| format!("line {line} ;\n"))
        .collect::<Vec<_>>()
        .concat();
    let rows = (0..400)
        .map(|row| format!("| row {row} | b |\n"))
        .collect::<Vec<_>>()
        .concat();
    write(&fixture, "Words.md", &words);
    write(&fixture, "Code.md", &format!("Start\n\n```\n{code}```\n"));
    write(
        &fixture,
        "Table.md",
        &format!("Start\n\n| A | B |\n|---|---|\n{rows}"),
    );
    let test = TestWindow::open(&fixture.uri());
    for (name, word, most) in [
        ("Words.md", "Heading ", 2),
        ("Code.md", "line ", 5),
        ("Table.md", "row ", 12),
    ] {
        let pane = quick_pane(&test, name);
        let page = page_of(&pane);
        let down = page.scroller.vadjustment();
        assert!(down.value() < 1.0, "{name} from its top");
        wait_until("the length", || down.upper() > 5_000.0);
        down.set_value(down.upper() * 0.6);
        wait_for(Duration::from_millis(200));
        let at = if name == "Table.md" {
            240
        } else {
            number_at_top(page.view.upcast_ref(), word)
        };
        assert!(at > 20, "{name}: {at}");
        assert!(press(&test, gdk::Key::m));
        wait_until("the source", || pane.preview_text().is_some());
        wait_for(Duration::from_millis(300));
        let source = number_at_top(&pane.preview_text_view(), word);
        assert!(
            (source - at).abs() <= most,
            "{name}: {source} as written, {at} formatted"
        );
        let share = down.value() / down.upper();
        assert!(press(&test, gdk::Key::m));
        let page = page_of(&pane);
        wait_for(Duration::from_millis(300));
        let down = page.scroller.vadjustment();
        assert!(
            (down.value() / down.upper() - share).abs() < 0.04,
            "{name}: {}",
            down.value()
        );
    }
}

/// Switched again before its place is right, the page still keeps it; a text
/// that comes then starts at its own top.
///
/// parity: PROP-046
#[gtk::test]
fn a_new_text_does_not_go_to_the_place_of_the_last() {
    let fixture = Fixture::empty();
    let part = |number: i32| format!("## Heading {number}\n\nWords of the harbour.\n\n");
    write(&fixture, "Words.md", &(0..400).map(part).collect::<String>());
    let test = TestWindow::open(&fixture.uri());
    let pane = quick_pane(&test, "Words.md");
    let page = page_of(&pane);
    let down = page.scroller.vadjustment();
    wait_until("the length", || down.upper() > 5_000.0);
    down.set_value(down.upper() * 0.6);
    wait_for(Duration::from_millis(200));
    let at = number_at_top(page.view.upcast_ref(), "Heading ");

    let source = || pane.preview_text().is_some();
    assert!(press(&test, gdk::Key::m));
    wait_until("the source", source);
    assert!(press(&test, gdk::Key::m));
    assert!(press(&test, gdk::Key::m));
    wait_until("the source again", source);
    wait_for(Duration::from_millis(300));
    let text = pane.preview_text_view();
    let kept = number_at_top(&text, "Heading ");
    assert!((kept - at).abs() <= 2, "{kept} after {at}");

    assert!(press(&test, gdk::Key::m));
    page_of(&pane);
    assert!(press(&test, gdk::Key::m));
    wait_until("the source once more", source);
    // As the pane fills it with the next file.
    let down = text.vadjustment().expect("the scroller");
    text.buffer().set_text(&"Another line\n".repeat(3_000));
    down.set_value(0.0);
    wait_for(Duration::from_millis(300));
    assert!(down.value() < 1.0, "the new text from its top: {}", down.value());
}

/// A linked file outside the folder's list opens in its program with Enter,
/// as one of the list; the Enter that followed the link does not open it
/// while it is held.
///
/// parity: PROP-046
#[gtk::test]
fn a_linked_file_opens_with_the_next_enter() {
    let fixture = Fixture::empty();
    std::fs::create_dir(fixture.path("deep")).expect("a folder");
    write(&fixture, "deep/inner.txt", "Inner words\n");
    write(&fixture, "Doc.md", "[Read on](deep/inner.txt)\n");
    let test = TestWindow::open(&fixture.uri());
    let mut keys = Pointer::connect();
    let page = page_of(&quick_pane(&test, "Doc.md"));
    test.window.quick_preview_body().expect("the body").grab_focus();
    assert!(page.view.move_to_link(true));
    let shows_it = || test.window.quick_preview_name().as_deref() == Some("inner.txt");
    // Pressed twice and not let go: a held key repeats.
    assert!(press(&test, gdk::Key::Return));
    wait_until("the linked file", shows_it);
    assert!(press(&test, gdk::Key::Return));
    wait_for(Duration::from_millis(400));
    assert!(shows_it() && test.window.shows_quick_preview() && test.context.recorded_launches().is_empty());
    keys.tap_key(gdk::Key::Return);
    wait_for(Duration::from_millis(200));
    keys.tap_key(gdk::Key::Return);
    wait_until("its program to open it", || {
        !test.context.recorded_launches().is_empty()
    });
    let inner = gtk::gio::File::for_path(fixture.path("deep/inner.txt")).uri();
    assert_eq!(test.context.recorded_launches(), [inner.as_str()]);
    assert!(!test.window.shows_quick_preview());
}

/// Enter held on a link follows it once, in Quick preview and in the Preview
/// pane: a web address opens one time, and a file is shown and not opened.
/// The next press follows again.
///
/// parity: PROP-046
#[gtk::test]
fn enter_held_on_a_link_follows_it_once() {
    let fixture = Fixture::empty();
    let opened = web_opener(&fixture);
    let starts = || {
        std::fs::read_to_string(&opened)
            .unwrap_or_default()
            .lines()
            .count()
    };
    std::fs::create_dir(fixture.path("deep")).expect("a folder");
    write(&fixture, "deep/inner.txt", "Inner words\n");
    write(
        &fixture,
        "Doc.md",
        "[Web](https://example.com/tides) [Read on](deep/inner.txt)\n",
    );
    let mut keys = Pointer::connect();
    // A held key repeats after about 0.7 s.
    let held = Duration::from_millis(1_500);
    for in_pane in [false, true] {
        let test = preview_window(&fixture);
        let page = if in_pane {
            test.select_named("Doc.md");
            let page = page_of(test.window.details_pane());
            assert!(page.view.grab_focus());
            page
        } else {
            let page = page_of(&quick_pane(&test, "Doc.md"));
            test.window.quick_preview_body().expect("the body").grab_focus();
            page
        };
        let before = starts();
        assert!(page.view.move_to_link(true));
        keys.hold_key(gdk::Key::Return);
        wait_until("the address opened", || starts() > before);
        wait_for(held);
        keys.let_go_key(gdk::Key::Return);
        wait_for(Duration::from_millis(300));
        assert_eq!(starts(), before + 1, "once while held, in the pane: {in_pane}");
        keys.tap_key(gdk::Key::Return);
        wait_until("the next press", || starts() == before + 2);

        assert!(page.view.move_to_link(true));
        keys.hold_key(gdk::Key::Return);
        let shows_it = || test.window.quick_preview_name().as_deref() == Some("inner.txt");
        wait_until("the linked file", shows_it);
        wait_for(held);
        keys.let_go_key(gdk::Key::Return);
        wait_for(Duration::from_millis(300));
        assert!(
            shows_it() && test.window.shows_quick_preview(),
            "in the pane: {in_pane}"
        );
        assert!(test.context.recorded_launches().is_empty());
        keys.tap_key(gdk::Key::Return);
        wait_until("its program to open it", || {
            test.context.recorded_launches().len() == 1
        });
    }
}

/// Makes a script the program for web addresses, which writes each one it is
/// given in the file returned.
fn web_opener(fixture: &Fixture) -> PathBuf {
    let opened = fixture.path("opened");
    let script = fixture.path("opener");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$1\" >> '{}'\n", opened.display()),
    )
    .expect("a script");
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("executable");
    let (data, config) = (
        glib::user_data_dir().join("applications"),
        glib::user_config_dir(),
    );
    assert!(data.starts_with(std::env::temp_dir()) && config.starts_with(std::env::temp_dir()));
    for folder in [&data, &config] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Test web opener\nExec=\"{}\" %u\nMimeType=x-scheme-handler/https;\n",
        script.display()
    );
    std::fs::write(data.join("ox-test-web-opener.desktop"), entry).expect("the entry");
    let default = "[Default Applications]\nx-scheme-handler/https=ox-test-web-opener.desktop\n";
    std::fs::write(config.join("mimeapps.list"), default).expect("the default");
    wait_until("GIO to list it", || {
        gio::AppInfo::default_for_uri_scheme("https")
            .and_then(|app| app.id())
            .is_some_and(|id| id == "ox-test-web-opener.desktop")
    });
    opened
}

/// A Markdown file that is no text has no toggle, formatted or not; Fill
/// window lays the page out for its room; and Ctrl+A in the Preview pane
/// selects the page's text.
///
/// parity: PROP-046
#[gtk::test]
fn the_page_follows_its_room_and_a_binary_file_has_no_toggle() {
    let fixture = Fixture::empty();
    write(&fixture, "Binary.md", "\0\u{1}\0words");
    write(&fixture, "Words.md", "# Words\n\nOf the harbour.\n");
    let test = preview_window(&fixture);
    let toggle = |name: &str| {
        quick_pane(&test, name);
        toggle_of(&test)
    };
    for formatted in [true, false] {
        let shown = toggle("Words.md");
        wait_until("the toggle", || {
            shown.is_visible() && shown.is_active() == formatted
        });
        let shown = toggle("Binary.md");
        wait_until("no toggle", || !shown.is_visible());
        toggle("Words.md");
        let pane = test.window.quick_preview_pane().expect("the pane");
        wait_until("the file either way", || {
            pane.markdown_shown_now().is_some() == formatted && (formatted || pane.preview_text().is_some())
        });
        wait_for_frames(&test.window, 3);
        assert!(press(&test, gdk::Key::m));
    }
    let page = page_of(&quick_pane(&test, "Words.md"));
    let before = page.view.top_margin();
    assert!(press(&test, gdk::Key::f));
    wait_until("the room of Fill window", || page.view.top_margin() != before);
    test.window.close_quick_preview();

    test.select_named("Words.md");
    let pane = test.window.details_pane();
    let page = page_of(pane);
    assert!(page.view.grab_focus());
    wait_for_frames(&test.window, 2);
    assert!(pane.select_focused_document());
    assert!(page.view.buffer().has_selection());
}
