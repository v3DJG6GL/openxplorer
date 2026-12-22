// SPDX-License-Identifier: AGPL-3.0-only
//! The quick preview Space opens (`window/quick_preview.rs`): when Space
//! opens it, what it shows for each kind of file, the keys that step
//! through the folder and close it, Settings' switch, and Quick preview in
//! the right-click menus and the command bar's "…" menu.

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};
use ox_core::settings::{ContextMenu, PreferencesUpdate};

use super::command_bar::menu_of;
use super::context_menus::{choose_menu_style, position_of};
use super::file_ops_support::select_names;
use super::selection::press_key;
use crate::test_support::harness::{settle, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::window::menu_popover::{MenuAction, MenuItem, MenuPopover};
use crate::window::quick_preview::Shows;
use crate::window::window_action::WindowAction;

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
pub(super) fn focus_item(test: &TestWindow, position: u32) {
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
            assert!(press_in_preview(&test, gdk::Key::Right));
        }
        assert_eq!(test.window.quick_preview_name().as_deref(), Some(*name));
        assert_eq!(test.window.quick_preview_kind(), Some(*kind), "{name}");
        assert_eq!(test.selected_names(), [*name], "the list follows");
        wait_until(&format!("{name}'s preview"), || {
            test.window.quick_preview_shows() == Some(*shows)
        });
    }
    assert!(test.window.quick_preview_subtitle().contains(" · "));

    assert!(press_in_preview(&test, gdk::Key::Left));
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
        test.window.quick_preview_subtitle().ends_with("Rust · UTF-8"),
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
    for _ in 0..8 {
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
    use super::icons::{assert_same_colour, css_colour};
    use super::preview_pane::{
        assert_paints_opaque, corner_paint, set_text_previews_follow_theme, text_preview_of,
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

    assert_same_colour(text.color(), css_colour("#f1f1f1"), "light text");
    assert_eq!(corner_paint(&text).1, 0, "the card shows through");

    set_text_previews_follow_theme(&test, false);
    assert_same_colour(text.color(), css_colour("#000"), "black text");
    assert_paints_opaque(&text, css_colour("#fff"), "the white box");

    set_text_previews_follow_theme(&test, true);
    assert_eq!(corner_paint(&text).1, 0, "on the card again");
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
    use super::icons::{assert_same_colour, css_colour};
    use super::preview_pane::{assert_paints_opaque, corner_paint, set_text_previews_follow_theme};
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
    assert_same_colour(themed.color(), css_colour("#f1f1f1"), "light code");
    assert_eq!(corner_paint(&themed).1, 0, "on the card");

    set_text_previews_follow_theme(&test, false);
    wait_until("the code read again", || {
        shown_in_quick_preview::<gtk::TextView>(&test, "quick-preview-code")
            .is_some_and(|view| view != themed)
    });
    wait_for_frames(&test.window, 3);
    let paper: gtk::TextView = shown_in_quick_preview(&test, "quick-preview-code").expect("the code");
    assert_ne!(code_colours(&paper), themed_colours, "the light theme's colors");
    assert_same_colour(paper.color(), css_colour("#000"), "black code");
    assert_paints_opaque(&paper, css_colour("#fff"), "the white box");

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
    assert_same_colour(cell().color(), css_colour("#000"), "a black cell");
    let listview = table
        .first_child()
        .and_then(|header| header.next_sibling())
        .expect("the rows");
    assert_paints_opaque(&listview, css_colour("#fff"), "the white rows");

    set_text_previews_follow_theme(&test, true);
    let themed = cell().color();
    assert!(
        [themed.red(), themed.green(), themed.blue()]
            .iter()
            .all(|&channel| channel > 192.0 / 255.0),
        "light text: {themed}"
    );
}
/// The Quick preview item of `menu`, if it lists one.
fn quick_preview_item(menu: &MenuPopover) -> Option<MenuItem> {
    menu.items()
        .into_iter()
        .find(|item| item.action == MenuAction::Window(WindowAction::QuickPreview))
}

/// The right-click menu of the item `name`, opened as a right-click does.
fn item_menu(test: &TestWindow, name: &str) -> MenuPopover {
    test.window.right_click(Some(position_of(test, name)));
    test.window.context_menu()
}

/// Whether Quick preview can run now.
fn quick_preview_enabled(test: &TestWindow) -> bool {
    test.window
        .lookup_action("quick-preview")
        .expect("the window has Quick preview")
        .is_enabled()
}

/// Waits until the preview shows `name` with the keyboard in its card, as
/// after Space, so its keys reach it.
fn wait_for_preview_of(test: &TestWindow, name: &str) {
    wait_until("the preview with the keyboard in it", || {
        test.window.shows_quick_preview() && test.window.quick_preview_has_focus()
    });
    assert_eq!(test.window.quick_preview_name().as_deref(), Some(name));
}

/// Waits until the preview has closed and the keyboard is back on the
/// list, on the item at `position`.
fn wait_for_focus_back(test: &TestWindow, position: u32) {
    wait_until("focus back on the item", || {
        !test.window.shows_quick_preview()
            && test.window.folder_pane().view_has_focus()
            && test.window.folder_pane().focused_position() == Some(position)
    });
}

/// Windows 11's right-click menu lists Quick preview right after Open
/// with, with "Space" beside it; choosing it shows the right-clicked item,
/// and Esc gives the keyboard back to it in the list, as after Space.
///
/// parity: CMD-044
#[gtk::test]
fn the_compact_menu_offers_quick_preview_after_open_with() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    select_names(&test, &["Notes 10.txt"]);

    let menu = item_menu(&test, "Notes 2.txt");

    let rows = menu.row_labels();
    let open_with = rows
        .iter()
        .position(|row| row.starts_with("Open with"))
        .expect("Open with");
    assert_eq!(
        rows.get(open_with + 1).map(String::as_str),
        Some("Quick preview"),
        "{rows:?}"
    );
    let item = quick_preview_item(&menu).expect("Quick preview");
    assert_eq!(item.shortcut, Some("Space"));
    assert!(quick_preview_enabled(&test));
    // Screen readers are told the key the row names, Open's Enter too.
    for row in ["Quick preview", "Open"] {
        assert!(
            gtk::test_accessible_has_property(&menu.row(row), gtk::AccessibleProperty::KeyShortcuts),
            "{row}"
        );
    }
    assert!(!gtk::test_accessible_has_property(
        &menu.row("Properties"),
        gtk::AccessibleProperty::KeyShortcuts
    ));

    menu.click_row("Quick preview");

    wait_for_preview_of(&test, "Notes 2.txt");
    assert_eq!(test.selected_names(), ["Notes 2.txt"]);
    assert!(press_in_preview(&test, gdk::Key::Escape));
    wait_for_focus_back(&test, position_of(&test, "Notes 2.txt"));
}

/// The classic menu lists Quick preview last before Open with, without
/// key text, as its rows show none; its access key is Q, which chooses it
/// from the keyboard.
///
/// parity: CMD-044
#[gtk::test]
fn the_classic_menu_offers_quick_preview_with_its_access_key() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    choose_menu_style(&test, ContextMenu::Win10);

    let menu = item_menu(&test, "Notes 2.txt");

    let rows = menu.row_labels();
    let preview = rows
        .iter()
        .position(|row| row == "Quick preview")
        .unwrap_or_else(|| panic!("Quick preview: {rows:?}"));
    assert!(
        rows[preview + 1..].iter().any(|row| row.starts_with("Open with"))
            && !rows[..preview].iter().any(|row| row.starts_with("Open with")),
        "before Open with: {rows:?}"
    );
    assert_eq!(quick_preview_item(&menu).and_then(|item| item.shortcut), None);

    assert!(
        !gtk::test_accessible_has_property(&menu.row("Quick preview"), gtk::AccessibleProperty::KeyShortcuts),
        "no key shown, none told"
    );

    assert!(menu.press_access_key('q'), "Q chooses it");

    wait_for_preview_of(&test, "Notes 2.txt");
    assert!(press_in_preview(&test, gdk::Key::Escape));
    wait_for_focus_back(&test, position_of(&test, "Notes 2.txt"));
}

/// "…" lists Quick preview first above Properties, with "Space" beside
/// it, and runs it on the one selected item; with no item or several
/// selected it is grayed, saying why, and so is the right-click menu's
/// row for several.
///
/// parity: CMD-044
#[gtk::test]
fn see_more_offers_quick_preview_for_exactly_one_item() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let more = menu_of(&test, "See more");
    let labels = more.items_labels();
    let preview = labels
        .iter()
        .position(|label| label == "Quick preview")
        .unwrap_or_else(|| panic!("Quick preview: {labels:?}"));
    assert!(
        labels[preview + 1..].iter().any(|label| label == "Properties"),
        "{labels:?}"
    );
    assert_eq!(
        quick_preview_item(&more).and_then(|item| item.shortcut),
        Some("Space")
    );

    test.window.folder_model().select_none();
    settle();
    assert!(!quick_preview_enabled(&test), "no item");
    assert_eq!(
        test.window.disabled_reason(WindowAction::QuickPreview),
        Some("Select only one item for this command."),
        "the right-click menu's words"
    );
    select_names(&test, &["Notes 2.txt", "Notes 10.txt"]);
    settle();
    assert!(!quick_preview_enabled(&test), "two items");
    let menu = item_menu(&test, "Notes 2.txt");
    assert_eq!(test.selected_names().len(), 2, "the right-click keeps both");
    assert_eq!(
        menu.disabled_reason_of("Quick preview").as_deref(),
        Some("Select only one item for this command.")
    );
    menu.popdown();

    let more = menu_of(&test, "See more");
    more.popup();
    wait_until("…", || more.is_visible());
    assert_eq!(
        more.disabled_reason_of("Quick preview").as_deref(),
        Some("Select only one item for this command."),
        "the same words in …"
    );
    more.popdown();
    wait_until("… to close", || !more.is_visible());

    select_names(&test, &["Documents"]);
    settle();
    assert!(quick_preview_enabled(&test), "a folder too, as with Space");
    let more = menu_of(&test, "See more");
    more.popup();
    wait_until("…", || more.is_visible());
    more.click_row("Quick preview");

    wait_for_preview_of(&test, "Documents");
    assert!(press_in_preview(&test, gdk::Key::Escape));
    wait_for_focus_back(&test, position_of(&test, "Documents"));
}

/// The menus show "Space" beside Quick preview only while Settings' "Press
/// Space to quick-preview files" is on; off, the command still works.
///
/// parity: CMD-044
#[gtk::test]
fn the_menus_show_space_only_while_space_previews() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.set_space_quick_preview(false);
    settle();

    let menu = item_menu(&test, "Notes 2.txt");
    let item = quick_preview_item(&menu).expect("still offered");
    assert_eq!(item.shortcut, None);
    menu.popdown();
    let more = quick_preview_item(&menu_of(&test, "See more")).expect("still offered");
    assert_eq!(more.shortcut, None);

    test.activate("quick-preview", None);
    assert!(test.window.shows_quick_preview(), "the command works");
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Notes 2.txt"));
    test.window.close_quick_preview();

    test.set_space_quick_preview(true);
    settle();
    let menu = item_menu(&test, "Notes 2.txt");
    assert_eq!(
        quick_preview_item(&menu).and_then(|item| item.shortcut),
        Some("Space")
    );
}

/// Settings' "Show Quick preview in menus" off, as Pure Windows mode sets
/// it, leaves Quick preview out of the menus, Windows having no such
/// command; Space still opens the preview there, as the owner keeps it.
///
/// parity: CMD-044, SET-020
#[gtk::test]
fn pure_windows_mode_takes_quick_preview_out_of_the_menus_and_keeps_space() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.change_preferences(&PreferencesUpdate {
        quick_preview_in_menus: Some(false),
        ..PreferencesUpdate::default()
    });
    let menu = item_menu(&test, "Notes 2.txt");
    assert!(quick_preview_item(&menu).is_none(), "{:?}", menu.row_labels());
    menu.popdown();
    assert!(quick_preview_item(&menu_of(&test, "See more")).is_none());
    test.change_preferences(&PreferencesUpdate {
        quick_preview_in_menus: Some(true),
        ..PreferencesUpdate::default()
    });

    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);

    for style in [ContextMenu::Win11, ContextMenu::Win10] {
        choose_menu_style(&test, style);
        let menu = item_menu(&test, "Notes 2.txt");
        assert!(
            quick_preview_item(&menu).is_none(),
            "{style:?}: {:?}",
            menu.row_labels()
        );
        menu.popdown();
    }
    assert!(quick_preview_item(&menu_of(&test, "See more")).is_none());
    let position = position_of(&test, "Notes 2.txt");
    focus_item(&test, position);
    space(&test);
    assert!(test.window.shows_quick_preview(), "Space still opens it");
    assert_eq!(test.window.quick_preview_name().as_deref(), Some("Notes 2.txt"));
}

/// Quick preview's code is in a monospace font, as in the panes.
///
/// parity: PROP-012
#[gtk::test]
fn quick_previews_code_is_monospaced() {
    let (fixture, _) = mixed_fixture();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, test.position_of("2 main.rs"));
    space(&test);
    wait_until("the code", || {
        test.window.quick_preview_shows() == Some(Shows::Code)
    });
    wait_for_frames(&test.window, 3);
    let code: gtk::TextView = shown_in_quick_preview(&test, "quick-preview-code").expect("the code");
    // "fn main() {": the m and the i.
    let width = |at: i32| code.iter_location(&code.buffer().iter_at_offset(at)).width();
    assert_eq!(width(3), width(5));
}

/// A ZIP's sizes end at one right edge in the quick preview.
///
/// parity: PROP-012
#[gtk::test]
fn quick_previews_zip_sizes_end_at_one_edge() {
    let fixture = super::archives::fixture_with_zip();
    let test = TestWindow::open(&fixture.uri());
    focus_item(&test, test.position_of("Bundle.zip"));
    space(&test);
    wait_until("the members", || {
        test.window.quick_preview_shows() == Some(Shows::Archive)
    });
    wait_for_frames(&test.window, 3);
    let table: gtk::ColumnView = shown_in_quick_preview(&test, "quick-preview-table").expect("the members");
    let size = crate::test_support::harness::descendants::<gtk::Label>(&table)
        .into_iter()
        .find(|label| label.text().ends_with("KB"))
        .expect("a size");
    let cell = size.parent().expect("its cell");
    let bounds = size.compute_bounds(&cell).expect("laid out");
    #[expect(clippy::cast_precision_loss, reason = "a width on the screen")]
    let room = cell.width() as f32;
    assert!(
        (bounds.x() + bounds.width() - room).abs() < 1.0,
        "as wide as its cell"
    );
    assert!((size.xalign() - 1.0).abs() < f32::EPSILON, "to its right end");
}

/// A narrow card's file name keeps 160 px: Open with loses its words
/// first, then goes into "…", as do the list's two toggles and Details
/// when that is not enough; what "…" lists works from there.
///
/// parity: PROP-012
#[gtk::test]
fn a_narrow_cards_name_keeps_its_room() {
    let (fixture, _) = mixed_fixture();
    std::fs::rename(
        fixture.path("2 main.rs"),
        fixture.path("2 a long name for the harbor station's timetable.rs"),
    )
    .expect("renamed");
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1200, 800);
    wait_until("a wide window", || test.window.width() >= 1150);
    focus_item(&test, 2);
    space(&test);
    wait_for_frames(&test.window, 3);
    let words = || {
        let layer = test.window.quick_preview_layer().expect("the layer");
        crate::test_support::harness::descendants::<gtk::Label>(&layer)
            .into_iter()
            .any(|label| label.text() == "Open with" && label.is_mapped())
    };
    let more = test.window.quick_preview_more().expect("the header's …");
    assert!(words(), "a wide card says Open with");
    assert!(!more.is_visible(), "and has no …");

    // The layer is narrowed, not the window, whose least width depends on
    // the machine's fonts.
    let layer = test.window.quick_preview_layer().expect("the layer");
    let narrow_to = |width: i32| {
        layer.set_margin_end(test.window.width() - width);
        wait_until("the layer's width", || layer.width() == width);
        wait_for_frames(&test.window, 4);
    };
    let mut folded = false;
    for width in [900, 760, 680, 620, 560] {
        narrow_to(width);
        let name = test.window.quick_preview_name_width();
        assert!(name >= 160, "{name} px for the name in a {width} px window");
        assert!(press_in_preview(&test, gdk::Key::f));
        wait_for(std::time::Duration::from_millis(500));
        let name = test.window.quick_preview_name_width();
        assert!(name >= 160, "{name} px in Fill window, {width} px wide");
        assert!(press_in_preview(&test, gdk::Key::f));
        wait_for(std::time::Duration::from_millis(500));
        folded |= !words();
        assert!(!words() || !more.is_visible(), "the words go first ({width})");
    }
    assert!(folded, "Open with lost its words");
    assert!(more.is_visible(), "the least window has a …");
    more.popup();
    wait_until("the menu", || more.popover().is_some_and(|menu| menu.is_mapped()));
    let menu = more.popover().and_downcast::<MenuPopover>().expect("the menu");
    let labels = || {
        menu.items()
            .into_iter()
            .map(|item| item.label.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(labels()[0], "Open with", "{:?}", labels());
    menu.popdown();
    if labels().iter().any(|label| label == "Details") {
        test.activate("quick-preview-more", Some("details"));
        wait_for_frames(&test.window, 2);
        let (shown, _) = test.window.quick_preview_strip().expect("the Details strip");
        assert!(shown, "Details shows from …");
    }

    narrow_to(test.window.width());
    wait_until("the words again", words);
    assert!(!more.is_visible());
}
