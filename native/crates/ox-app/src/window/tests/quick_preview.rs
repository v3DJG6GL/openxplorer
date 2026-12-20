// SPDX-License-Identifier: AGPL-3.0-only
//! The quick preview Space opens (`window/quick_preview.rs`): when Space
//! opens it, what it shows for each kind of file, the keys that step
//! through the folder and close it, and Settings' switch.

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};

use super::selection::press_key;
use crate::test_support::harness::{wait_for_frames, wait_until, Fixture, TestWindow};
use crate::window::quick_preview::Shows;

/// Presses `key` on the quick preview, as its own key handling takes it.
fn press_in_preview(test: &TestWindow, key: gdk::Key) -> bool {
    let layer = test.window.quick_preview_layer().expect("installed");
    let controller = layer
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .find_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
        .expect("the quick preview takes keys");
    let no_keycode = 0_u32;
    controller.emit_by_name::<bool>(
        "key-pressed",
        &[&key.into_glib(), &no_keycode, &gdk::ModifierType::empty()],
    )
}

/// Puts keyboard focus on the item at `position`, selected alone.
fn focus_item(test: &TestWindow, position: u32) {
    test.window.folder_pane().focus_view();
    test.window.folder_pane().select_and_reveal(position);
    wait_until("the item has keyboard focus", || {
        test.window.folder_pane().focused_position() == Some(position)
    });
}

fn space(test: &TestWindow) {
    press_key(test, gdk::Key::space, gdk::ModifierType::empty());
}

/// "Example projects" with one file of each kind the quick preview
/// shows, numbered so they list in this order after the Documents folder.
fn mixed_fixture() -> (Fixture, bool) {
    let fixture = Fixture::standard();
    let picture = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 40, 30)
        .expect("a small picture");
    picture.fill(0x3366_ccff);
    picture
        .savev(fixture.path("1 Photo.png"), "png", &[])
        .expect("the picture is written");
    std::fs::write(
        fixture.path("2 main.rs"),
        "fn main() {\n    println!(\"Synthetic test data\");\n}\n",
    )
    .unwrap();
    std::fs::write(fixture.path("3 Budget.csv"), "Item,Amount\nRent,900\nFood,250\n").unwrap();
    let font = system_font();
    if let Some(font) = &font {
        std::fs::copy(font, fixture.path("4 Sans.ttf")).unwrap();
    }
    // An empty ZIP archive: its end of central directory alone.
    std::fs::write(
        fixture.path("5 Photos.zip"),
        b"PK\x05\x06\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00",
    )
    .unwrap();
    std::fs::write(fixture.path("6 Report.pdf"), b"%PDF-1.4\n%%EOF\n").unwrap();
    (fixture, font.is_some())
}

/// A TrueType or OpenType font the system has, if any.
fn system_font() -> Option<std::path::PathBuf> {
    let mut folders = vec![std::path::PathBuf::from("/usr/share/fonts")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "ttf") {
                return Some(path);
            }
        }
    }
    None
}

/// Space on an item with keyboard focus opens the quick preview of it,
/// over the window, and selects it; Space closes it, and so does Esc,
/// each giving keyboard focus back to the item.
#[gtk::test]
fn space_opens_the_quick_preview_and_space_or_escape_closes_it() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let position = test.position_of("Notes 2.txt");
    focus_item(&test, position);

    space(&test);

    assert!(test.window.shows_quick_preview(), "Space opens the preview");
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Notes 2.txt"));
    assert_eq!(test.selected_names(), ["Notes 2.txt"]);
    assert_eq!(test.window.quick_preview_kind(), Some("pane"));
    assert!(
        test.window.dialog_in_front() && !test.window.file_keys_apply(),
        "Delete, F2 and typing do not reach the list behind the card"
    );
    let pane = test.window.quick_preview_pane().expect("the Preview pane's page");
    wait_until("the text", || {
        pane.preview_text().as_deref() == Some("Synthetic test data\n")
    });
    assert!(
        test.window.quick_preview_subtitle().contains("·"),
        "type and size"
    );

    assert!(press_in_preview(&test, gdk::Key::space));
    assert!(!test.window.shows_quick_preview(), "Space closes it");
    wait_until("focus back on the item", || {
        test.window.folder_pane().view_has_focus()
            && test.window.folder_pane().focused_position() == Some(position)
    });

    space(&test);
    assert!(test.window.shows_quick_preview(), "opened again");
    assert!(press_in_preview(&test, gdk::Key::Escape));
    assert!(!test.window.shows_quick_preview(), "Esc closes it");
    wait_until("focus back on the item", || {
        test.window.folder_pane().view_has_focus()
            && test.window.folder_pane().focused_position() == Some(position)
    });
    assert_eq!(test.selected_names(), ["Notes 2.txt"], "the item stays selected");
}

/// While a type-to-select prefix is active, Space belongs to the name
/// typed (SEL-035) and opens nothing: the input method types it, as
/// `selection::space_selects_the_current_item_and_never_deselects_it`
/// shows with the preview off. Once the prefix has ended, Space opens it.
#[gtk::test]
fn space_inside_a_typed_prefix_opens_nothing() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, 0);

    test.window.type_text("notes");
    space(&test);
    assert!(!test.window.shows_quick_preview(), "no preview inside a prefix");

    test.window.reset_typeahead();
    space(&test);
    assert!(
        test.window.shows_quick_preview(),
        "without a prefix Space opens it"
    );
}

/// The arrow keys step through the folder in the list's order, selecting
/// each item as the list's arrows do, and each kind of file gets its own
/// preview: a folder its icon, a picture, coloured code, a table, a
/// font's specimen, an archive's members, a PDF and text the Preview
/// pane's pages. At either end the arrows change nothing; Enter opens the
/// item, a folder in the tab, and closes the preview.
#[gtk::test]
fn the_arrows_step_through_a_mixed_folder_and_enter_opens() {
    let (fixture, has_font) = mixed_fixture();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, 0);
    space(&test);
    let mut expected = vec![
        ("Documents", "folder", Shows::Icon),
        ("1 Photo.png", "picture", Shows::Picture),
        ("2 main.rs", "code", Shows::Code),
        ("3 Budget.csv", "table", Shows::Table),
    ];
    if has_font {
        expected.push(("4 Sans.ttf", "font", Shows::Font));
    }
    expected.extend([
        ("5 Photos.zip", "archive", Shows::Archive),
        ("6 Report.pdf", "pane", Shows::Pane),
        ("Notes 2.txt", "pane", Shows::Pane),
    ]);
    for (index, (name, kind, shows)) in expected.iter().enumerate() {
        if index > 0 {
            let key = if index % 2 == 0 {
                gdk::Key::Right
            } else {
                gdk::Key::Down
            };
            assert!(press_in_preview(&test, key));
        }
        assert_eq!(test.window.quick_preview_name().as_deref(), Some(*name));
        assert_eq!(test.window.quick_preview_kind(), Some(*kind), "{name}");
        assert_eq!(test.selected_names(), [*name], "the list follows");
        wait_until(&format!("{name}'s preview"), || {
            test.window.quick_preview_shows() == Some(*shows)
        });
    }
    assert!(test.window.quick_preview_subtitle().contains(" · "));

    assert!(press_in_preview(&test, gdk::Key::Up));
    assert!(press_in_preview(&test, gdk::Key::Left));
    let back = expected[expected.len() - 3].0;
    assert_eq!(test.window.quick_preview_name().as_deref(), Some(back));
    let last = test.window.folder_pane().model().n_items() - 1;
    test.window.close_quick_preview();
    focus_item(&test, last);
    space(&test);
    let at_end = test.window.quick_preview_name();
    assert!(press_in_preview(&test, gdk::Key::Right));
    assert_eq!(test.window.quick_preview_name(), at_end, "the last item stays");

    test.window.close_quick_preview();
    focus_item(&test, 0);
    space(&test);
    assert!(press_in_preview(&test, gdk::Key::Left));
    assert_eq!(
        test.window.quick_preview_name().as_deref(),
        Some("Documents"),
        "the first item stays"
    );
    assert!(press_in_preview(&test, gdk::Key::Return));
    assert!(!test.window.shows_quick_preview(), "Enter closes it");
    wait_until("the folder opened", || {
        test.window.current_uri().as_deref() == Some(fixture.uri_of("Documents").as_str())
    });
}

/// The picture is decoded at its own size or smaller, and its size joins
/// the subtitle; code names its language there.
#[gtk::test]
fn the_subtitle_gives_a_pictures_size_and_codes_language() {
    let (fixture, _) = mixed_fixture();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, test.position_of("1 Photo.png"));
    space(&test);
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    assert!(
        test.window.quick_preview_subtitle().ends_with("40 × 30"),
        "{}",
        test.window.quick_preview_subtitle()
    );
    assert!(press_in_preview(&test, gdk::Key::Right));
    wait_until("the code", || {
        test.window.quick_preview_shows() == Some(Shows::Code)
    });
    assert!(
        test.window.quick_preview_subtitle().ends_with("Rust"),
        "{}",
        test.window.quick_preview_subtitle()
    );
}

/// Showing another tab closes the preview, which belongs to the folder
/// it was opened in.
#[gtk::test]
fn another_tab_closes_the_quick_preview() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, 0);
    space(&test);
    assert!(test.window.shows_quick_preview());

    test.activate("new-tab", None);

    wait_until("the preview to close", || !test.window.shows_quick_preview());
}

/// With Settings' "Press Space to quick-preview files" off, Space only
/// selects the item, as in Windows 11 File Explorer.
#[gtk::test]
fn with_the_setting_off_space_only_selects() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.set_space_quick_preview(false);
    focus_item(&test, 1);
    test.window.folder_pane().model().select_none();

    space(&test);

    assert!(!test.window.shows_quick_preview());
    assert_eq!(test.selected_names().len(), 1, "Space selected the item");
    assert!(test.window.folder_pane().view_has_focus());
}

/// Closing the preview gives keyboard focus back and leaves the selection
/// as it was: Space on one item of several keeps them all.
#[gtk::test]
fn closing_keeps_a_selection_of_several() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, 1);
    test.window.folder_pane().model().select_positions(&[1, 2, 3]);

    space(&test);
    assert!(test.window.shows_quick_preview());
    assert!(press_in_preview(&test, gdk::Key::Escape));

    assert_eq!(test.window.folder_pane().model().selected_positions(), [1, 2, 3]);
}

/// Keys of a control with keyboard focus inside the card stay with it:
/// Tab to Close, and Enter presses Close, closing the card without opening
/// the item, here the Documents folder.
#[gtk::test]
fn enter_on_a_focused_close_closes_without_opening() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, test.position_of("Documents"));
    space(&test);
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Documents"));
    let close = test.window.quick_preview_close_button().expect("a Close button");
    // Tab follows the controls' places on the screen: the card is laid
    // out first, as it is before anyone presses Tab.
    wait_for_frames(&test.window, 3);
    let focus = || gtk::prelude::GtkWindowExt::focus(&test.window);
    let mut visited = Vec::new();
    for _ in 0..4 {
        if focus().as_ref() == Some(close.upcast_ref()) {
            break;
        }
        test.window
            .tab_round_quick_preview(gtk::DirectionType::TabForward);
        visited.push(focus().map(|widget| widget.type_().name().to_owned()));
    }
    assert_eq!(
        focus().as_ref(),
        Some(close.upcast_ref()),
        "Tab reaches Close: {visited:?}"
    );

    assert!(
        !press_in_preview(&test, gdk::Key::Return),
        "the card leaves Enter to the focused button"
    );
    // What GTK does next with Enter on a focused button: it clicks it
    // once its pressed look has shown.
    close.activate();

    wait_until("Close to close the card", || !test.window.shows_quick_preview());
    assert_eq!(
        test.window.current_uri().as_deref(),
        Some(fixture.uri().as_str()),
        "the folder was not opened"
    );
}

/// A text file in Quick preview, shown in the Preview pane's own page,
/// follows "Text previews follow the theme" as the Preview pane does: by
/// default its light text sits on the card, as a code file's does; off,
/// it is black on a white box, as Windows 11's text preview.
///
/// parity: VIEW-070
#[gtk::test]
fn a_quick_preview_of_text_follows_the_text_preview_setting() {
    use super::preview_pane::{
        is_rgb, set_text_previews_follow_theme, text_box_paint, text_color, text_preview_of,
    };
    let _theme = crate::test_support::harness::ThemeGuard::keep();
    crate::test_support::harness::skin().set_theme(ox_core::settings::Theme::Dark);
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, test.position_of("Notes 2.txt"));
    space(&test);
    assert_eq!(test.window.quick_preview_kind(), Some("pane"));
    let pane = test.window.quick_preview_pane().expect("the Preview pane's page");
    wait_until("the text", || pane.preview_text().is_some());
    wait_for_frames(&test.window, 3);
    let text = text_preview_of(&pane);

    assert!(
        is_rgb(&text_color(&text), [0xf1, 0xf1, 0xf1]),
        "{:?}",
        text_color(&text)
    );
    assert_eq!(text_box_paint(&text)[3], 0, "the card shows through");

    set_text_previews_follow_theme(&test, false);
    assert!(is_rgb(&text_color(&text), [0, 0, 0]), "{:?}", text_color(&text));
    let paint = text_box_paint(&text);
    assert!(is_rgb(&paint, [0xff, 0xff, 0xff]) && paint[3] == 255, "{paint:?}");

    set_text_previews_follow_theme(&test, true);
    assert_eq!(text_box_paint(&text)[3], 0, "on the card again");
}

/// The widget of `class` that Quick preview shows now, if any.
fn shown_in_quick_preview<W: IsA<gtk::Widget>>(test: &TestWindow, class: &str) -> Option<W> {
    let layer = test.window.quick_preview_layer()?;
    crate::test_support::harness::descendants::<W>(&layer)
        .into_iter()
        .find(|widget| widget.has_css_class(class) && widget.is_mapped())
}

/// The colors of the code's syntax highlighting, as text.
fn code_colours(view: &gtk::TextView) -> Vec<String> {
    let mut colours = Vec::new();
    view.buffer().tag_table().foreach(|tag| {
        if let Some(colour) = tag.foreground_rgba() {
            colours.push(colour.to_string());
        }
    });
    colours.sort();
    colours
}

/// With "Text previews follow the theme" off, Quick preview shows code
/// and tables black on white too, as the Preview pane shows them: the
/// code shown is read again in the light theme's colors, on a white box,
/// and a table's cells are black on white. On, in the dark theme, code
/// sits on the card in light colors and a table's text is light (the
/// list's own text color).
///
/// parity: VIEW-070
#[gtk::test]
fn quick_preview_code_and_tables_follow_the_text_preview_setting() {
    use super::preview_pane::{is_rgb, set_text_previews_follow_theme, text_box_paint, text_color};
    const LIGHT_TEXT: [u8; 3] = [0xf1, 0xf1, 0xf1];
    let _theme = crate::test_support::harness::ThemeGuard::keep();
    crate::test_support::harness::skin().set_theme(ox_core::settings::Theme::Dark);
    let (fixture, _) = mixed_fixture();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, test.position_of("2 main.rs"));
    space(&test);
    wait_until("the code", || {
        test.window.quick_preview_shows() == Some(Shows::Code)
    });
    wait_for_frames(&test.window, 3);
    let themed: gtk::TextView = shown_in_quick_preview(&test, "quick-preview-code").expect("the code");
    let themed_colours = code_colours(&themed);
    assert!(!themed_colours.is_empty(), "coloured code");
    assert!(
        is_rgb(&text_color(&themed), LIGHT_TEXT),
        "{:?}",
        text_color(&themed)
    );
    assert_eq!(text_box_paint(&themed)[3], 0, "on the card");

    set_text_previews_follow_theme(&test, false);
    wait_until("the code read again", || {
        shown_in_quick_preview::<gtk::TextView>(&test, "quick-preview-code")
            .is_some_and(|view| view != themed)
    });
    wait_for_frames(&test.window, 3);
    let paper: gtk::TextView = shown_in_quick_preview(&test, "quick-preview-code").expect("the code");
    assert_ne!(code_colours(&paper), themed_colours, "the light theme's colors");
    assert!(is_rgb(&text_color(&paper), [0, 0, 0]), "{:?}", text_color(&paper));
    let paint = text_box_paint(&paper);
    assert!(is_rgb(&paint, [0xff, 0xff, 0xff]) && paint[3] == 255, "{paint:?}");

    assert!(press_in_preview(&test, gdk::Key::Right));
    wait_until("the table", || {
        test.window.quick_preview_shows() == Some(Shows::Table)
    });
    wait_for_frames(&test.window, 3);
    let table: gtk::ColumnView = shown_in_quick_preview(&test, "quick-preview-table").expect("the table");
    let cell = || {
        crate::test_support::harness::descendants::<gtk::Label>(&table)
            .into_iter()
            .find(|label| label.text() == "Rent")
            .expect("a cell")
    };
    assert!(
        is_rgb(&text_color(&cell()), [0, 0, 0]),
        "{:?}",
        text_color(&cell())
    );
    let listview = table
        .first_child()
        .and_then(|header| header.next_sibling())
        .expect("the rows");
    let rows = super::icons::pixel_rows(&super::icons::painted(&listview));
    let [blue, green, red, alpha] = rows[rows.len() - 2][rows[0].len() - 2];
    assert!(is_rgb(&[red, green, blue], [0xff, 0xff, 0xff]) && alpha == 255);

    set_text_previews_follow_theme(&test, true);
    let themed = text_color(&cell());
    assert!(
        themed.iter().all(|&channel| channel > 0xc0),
        "light text: {themed:?}"
    );
}
