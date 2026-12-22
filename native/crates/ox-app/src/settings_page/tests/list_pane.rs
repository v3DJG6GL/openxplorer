// SPDX-License-Identifier: AGPL-3.0-only
//! The category list in a narrow window: hidden behind its button, open
//! over the page, and back beside it as the window widens.

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, pango};

use ox_core::search::RootStatus;

use super::super::pages::{Category, SettingsView, Subpage};
use super::{settings_page_of, SettingsTest, TextSizeGuard};
use crate::search::test_roots::enabled_root;
use crate::test_support::atspi::AtSpi;
use crate::test_support::harness::{
    capture, descendants, skin, wait_for, wait_for_frames, wait_until, Fixture, LeftToRight, TestWindow,
};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::text_size::TextSize;

/// The variable that makes [`no_page_is_wider_than_a_narrow_window`] run
/// in German, in a test program of its own.
const GERMAN: &str = "OX_TEST_GERMAN_SETTINGS";

impl SettingsTest {
    /// Settings on `category` in a window `width` pixels wide with the
    /// keyboard where opening Settings puts it.
    fn open_in(width: i32, category: Category) -> Self {
        let settings = Self::open();
        settings.resize(width);
        settings.page.open(Some(SettingsView::Category(category)));
        settings.settle();
        settings
    }

    /// Makes the window `width` pixels wide, narrower than its least size
    /// too, as a screen narrower than that does.
    fn resize(&self, width: i32) {
        resize(&self.test, width);
    }

    fn settle(&self) {
        wait_for_frames(&self.test.window, 4);
    }

    fn list_is_open(&self) -> bool {
        self.page.imp().list_pane.is_mapped()
    }

    fn has_focus(&self, widget: &impl IsA<gtk::Widget>) -> bool {
        let focus = GtkWindowExt::focus(&self.test.window);
        focus.is_some_and(|focus| &focus == widget.upcast_ref() || focus.is_ancestor(widget))
    }

    fn category_has_focus(&self, category: Category) -> bool {
        self.page
            .category_list_row(category)
            .is_some_and(|row| self.has_focus(&row))
    }

    /// Opens the hidden list with its button.
    fn open_the_list(&self) {
        self.page.imp().list_button.emit_clicked();
        self.settle();
        assert!(self.list_is_open(), "the button opens the list");
    }

    /// Clicks `x`, `y` of `widget`.
    fn click(&self, pointer: &mut Pointer, widget: &impl IsA<gtk::Widget>, (x, y): (f64, f64)) {
        let (x, y) = screen_point(pointer, widget, (x, y), (300, 300));
        pointer.move_to(x, y);
        pointer.tap(Button::Primary);
        self.settle();
    }

    /// Taps `key`, with Alt held when `alt`.
    fn tap(&self, pointer: &mut Pointer, key: gdk::Key, alt: bool) {
        if alt {
            pointer.hold_key(gdk::Key::Alt_L);
        }
        pointer.tap_key(key);
        if alt {
            pointer.let_go_key(gdk::Key::Alt_L);
        }
        self.settle();
    }
}

/// [`SettingsTest::resize`], before Settings opens too.
fn resize(test: &TestWindow, width: i32) {
    let window = &test.window;
    window.set_size_request(-1, -1);
    // The default size includes the frame GTK draws on a display without a
    // compositor.
    let surface = window.surface().expect("a shown window");
    let frame = surface.width() - window.width();
    window.set_default_size(width + frame, 720);
    wait_until("the new width", || window.width() == width);
    wait_for_frames(window, 4);
}

/// The list is beside the page above the limit and behind its button from
/// it down: 800 pixels at 100% text and 960 at 125% and 150%, at once
/// when only the text size changes.
///
/// parity: SET-024, ACC-012
#[gtk::test]
fn the_list_hides_from_the_limit_down_and_sooner_with_larger_text() {
    let _text_size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    for (percent, limit) in [(100, 800), (125, 960), (150, 960)] {
        skin().set_text_size(TextSize::from_percent(percent));
        settings.resize(limit + 1);
        assert!(!settings.page.hides_list(), "{percent}% text, {limit} + 1 pixels");
        assert_eq!(settings.listed_categories(), Category::ALL);
        settings.resize(limit);
        assert!(settings.page.hides_list(), "{percent}% text, {limit} pixels");
        assert!(!settings.list_is_open(), "closed until its button is pressed");
    }
    settings.resize(900);
    assert!(settings.page.hides_list(), "150% text, 900 pixels");
    skin().set_text_size(TextSize::from_percent(100));
    wait_until("the list beside the page", || !settings.page.hides_list());
    skin().set_text_size(TextSize::from_percent(150));
    wait_until("the list behind its button", || settings.page.hides_list());
}

/// The open list is 320 pixels wide, wider with larger text, and leaves
/// 48 pixels of the page to click on.
///
/// parity: SET-024
#[gtk::test]
fn the_open_list_leaves_some_of_the_page_beside_it() {
    let _text_size = TextSizeGuard::keep();
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    settings.open_the_list();
    let pane = settings.page.imp().list_pane.get();
    let width = || pane.compute_bounds(&pane).map(|bounds| bounds.width());
    assert_eq!(width(), Some(320.0));
    let height = pane.compute_bounds(&pane).map(|bounds| bounds.height());
    #[expect(clippy::cast_precision_loss, reason = "a window's height is small")]
    let page = settings.page.imp().pages.height() as f32;
    assert_eq!(height, Some(page), "as high as the page");
    settings.resize(360);
    settings.settle();
    assert_eq!(width(), Some(312.0));
    settings.resize(480);
    skin().set_text_size(TextSize::from_percent(150));
    settings.settle();
    settings.settle();
    assert_eq!(width(), Some(432.0));
}

/// The button, a click on a category, the one shown too, a click beside
/// the list, Escape, Alt+Left with no page to go back to, and a wider
/// window all close the list; the keyboard is then on the button.
///
/// parity: SET-024
#[gtk::test]
fn every_way_out_closes_the_list_and_returns_to_its_button() {
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    let imp = settings.page.imp();
    let button = imp.list_button.get();
    let mut pointer = Pointer::connect();
    let closed = |how: &str| {
        assert!(!settings.list_is_open(), "{how} closes the list");
        assert!(
            settings.has_focus(&button),
            "{how} leaves the keyboard on the button"
        );
    };

    settings.click(&mut pointer, &button, (17.0, 17.0));
    assert!(settings.list_is_open(), "a click on the button opens the list");
    assert!(
        settings.category_has_focus(Category::FilesAndFolders),
        "on the category shown"
    );
    settings.click(&mut pointer, &button, (17.0, 17.0));
    closed("the button");

    for category in [Category::FilesAndFolders, Category::Archives] {
        settings.open_the_list();
        let row = settings.page.category_list_row(category).expect("a row");
        settings.click(&mut pointer, &row, (60.0, 20.0));
        closed("a click on a category");
        assert_eq!(settings.page.view(), SettingsView::Category(category));
    }

    // Beside the list the click does nothing else: the switch under it
    // keeps its state.
    settings
        .page
        .show_view(SettingsView::Category(Category::Confirmations));
    settings.settle();
    let switch = descendants::<gtk::Switch>(&*imp.pages)
        .into_iter()
        .find(|switch| switch.is_mapped() && switch.is_sensitive())
        .expect("the page shows a switch");
    let was_on = switch.is_active();
    settings.open_the_list();
    settings.click(&mut pointer, &switch, (10.0, 10.0));
    closed("a click beside the list");
    // Longer than a switch takes to slide, and a double click's time.
    wait_for(std::time::Duration::from_millis(600));
    assert_eq!(
        switch.is_active(),
        was_on,
        "the click beside the list changes nothing"
    );
    settings.click(&mut pointer, &switch, (10.0, 10.0));
    wait_until("the next click to be the page's", || switch.is_active() != was_on);
    switch.set_active(was_on);

    settings.open_the_list();
    settings.tap(&mut pointer, gdk::Key::Escape, false);
    closed("Escape");

    settings.open_the_list();
    let tab = settings.test.window.current_uri();
    settings.tap(&mut pointer, gdk::Key::Left, true);
    closed("Alt+Left");
    assert_eq!(settings.test.window.current_uri(), tab, "Settings stays in front");
    assert!(settings.page.is_mapped(), "Settings stays in front");

    settings.open_the_list();
    settings.resize(900);
    assert!(!settings.list_is_open(), "a wider window closes the list");
    assert!(
        settings.category_has_focus(Category::Confirmations),
        "the keyboard stays on the category"
    );
    settings.resize(480);
    closed("a narrower window");
}

/// The keyboard: Settings opens on the button; Enter opens the list on the
/// category shown, the arrow keys change the page behind the list, Enter
/// goes into it, and Tab goes from the button to the search and the page.
///
/// parity: SET-024, ACC-006
#[gtk::test]
fn the_keyboard_opens_the_list_moves_in_it_and_goes_into_the_page() {
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    let imp = settings.page.imp();
    let mut pointer = Pointer::connect();
    assert!(
        settings.has_focus(&*imp.list_button),
        "Settings opens on the button"
    );

    settings.tap(&mut pointer, gdk::Key::Return, false);
    assert!(settings.list_is_open(), "Enter opens the list");
    assert!(settings.category_has_focus(Category::FilesAndFolders));
    settings.tap(&mut pointer, gdk::Key::Down, false);
    assert_eq!(settings.page.view(), SettingsView::Category(Category::Archives));
    assert!(settings.list_is_open(), "the arrow keys keep the list open");
    settings.tap(&mut pointer, gdk::Key::Return, false);
    assert!(!settings.list_is_open(), "Enter closes the list");
    assert!(settings.has_focus(&*imp.pages), "Enter goes into the page");

    settings.page.focus_chosen_category();
    settings.tap(&mut pointer, gdk::Key::Tab, false);
    assert!(settings.has_focus(&*imp.search_entry), "Tab goes to the search");
    settings.tap(&mut pointer, gdk::Key::Tab, false);
    assert!(settings.has_focus(&*imp.pages), "then into the page");

    // A page below another goes back to it, and the keyboard to the button.
    settings
        .page
        .open(Some(SettingsView::Subpage(Subpage::IndexedFolders)));
    settings.tap(&mut pointer, gdk::Key::Escape, false);
    assert_eq!(settings.page.view(), SettingsView::Category(Category::Search));
    assert!(settings.has_focus(&*imp.list_button));
}

/// Typing on the page, or in the open list, searches in the line at the
/// top without opening the list, and closes it.
///
/// parity: SET-024, SET-004
#[gtk::test]
fn typing_searches_in_the_line_and_closes_the_list() {
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    let entry = settings.page.imp().search_entry.get();
    let mut pointer = Pointer::connect();
    settings.tap(&mut pointer, gdk::Key::z, false);
    assert_eq!(entry.text(), "z");
    assert!(settings.has_focus(&entry));
    assert!(!settings.list_is_open(), "typing does not open the list");
    settings.tap(&mut pointer, gdk::Key::Escape, false);
    assert_eq!(entry.text(), "");
    assert!(settings.has_focus(&*settings.page.imp().list_button));

    settings.open_the_list();
    settings.tap(&mut pointer, gdk::Key::z, false);
    assert_eq!(entry.text(), "z");
    assert!(settings.has_focus(&entry));
    assert!(!settings.list_is_open(), "typing closes the list");
    // While results show, the list opens on the category they came from.
    settings.open_the_list();
    assert!(settings.category_has_focus(Category::FilesAndFolders));
}

/// What is typed, the cursor, the selection and the results stay as the
/// window is resized across the limit, both ways.
///
/// parity: SET-024, SET-004
#[gtk::test]
fn the_search_stays_as_the_window_crosses_the_limit() {
    let settings = SettingsTest::open_in(900, Category::FilesAndFolders);
    let entry = settings.page.imp().search_entry.get();
    settings.page.focus_search();
    settings.page.search("hidden files");
    let results = settings.result_categories();
    assert!(!results.is_empty());
    // Selected from the right to the left: the cursor is at the start.
    // The search box itself gives the cursor's place only as the end.
    let text = super::super::navigation::typed_text(&entry).expect("the field");
    text.select_region(6, 2);
    assert_eq!(text.position(), 2);
    for width in [480, 900, 480] {
        settings.resize(width);
        assert_eq!(settings.page.hides_list(), width == 480);
        assert_eq!(entry.text(), "hidden files", "{width} pixels");
        assert!(settings.has_focus(&entry), "{width} pixels");
        assert_eq!(entry.selection_bounds(), Some((2, 6)), "{width} pixels");
        assert_eq!(text.position(), 2, "{width} pixels");
        assert_eq!(settings.result_categories(), results, "{width} pixels");
    }
}

/// Leaving Settings closes the list.
///
/// parity: SET-024
#[gtk::test]
fn settings_opens_again_with_the_list_closed() {
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    settings.open_the_list();
    settings
        .test
        .window
        .open_locations_as_tabs(vec![settings.fixture.uri()]);
    wait_until("the folder in front", || !settings.page.is_mapped());
    settings.test.activate("settings", None);
    wait_until("Settings in front", || settings.page.is_mapped());
    assert!(!settings.list_is_open());
}

/// Escape in the command palette, opened from the open list, leaves the
/// keyboard on the list's button: the category it was on is hidden.
///
/// parity: SET-024, CMD-042
#[gtk::test]
fn the_command_palette_returns_from_the_open_list_to_its_button() {
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    let mut pointer = Pointer::connect();
    settings.open_the_list();
    settings.test.activate("command-palette", None);
    settings.settle();
    assert!(!settings.list_is_open(), "the palette closes the list");
    assert!(
        !settings.has_focus(&settings.page),
        "the palette has the keyboard"
    );
    settings.tap(&mut pointer, gdk::Key::Escape, false);
    assert!(settings.has_focus(&*settings.page.imp().list_button));
}

/// The keyboard stays on the folder it is on, its box or its button, as
/// the suggested folders' columns go under their names and back.
///
/// parity: SET-024, SET-006
#[gtk::test]
fn the_suggested_folders_keep_the_keyboard_as_the_window_crosses_the_limit() {
    let settings = SettingsTest::open_in(900, Category::Search);
    settings
        .page
        .show_view(SettingsView::Subpage(Subpage::IndexedFolders));
    settings.settle();
    let folders = settings
        .page
        .imp()
        .indexed_folders
        .get()
        .expect("the page is built");
    let table = folders.suggestions();
    let check = descendants::<gtk::CheckButton>(table)
        .pop()
        .expect("a folder's box");
    let index = check
        .parent()
        .map(|grid| descendants::<gtk::Button>(&grid))
        .and_then(|mut buttons| buttons.pop())
        .expect("a folder's button");
    let shown_texts = || {
        let texts = descendants::<gtk::Label>(table).into_iter();
        texts.filter(WidgetExt::is_mapped).count()
    };
    let in_columns = shown_texts();
    for control in [check.upcast_ref::<gtk::Widget>(), index.upcast_ref()] {
        control.grab_focus();
        for width in [480, 900] {
            settings.resize(width);
            assert_eq!(settings.page.hides_list(), width == 480);
            assert!(settings.has_focus(control), "{width} pixels");
            // The headings of the two columns are not repeated.
            let headings = if width == 480 { 2 } else { 0 };
            assert_eq!(shown_texts(), in_columns - headings, "{width} pixels");
        }
    }
}

/// A long category name takes a second line in the open list, in a window
/// that was narrow before Settings first opened too, and stays on one line
/// beside the page.
///
/// parity: SET-024
#[gtk::test]
fn a_long_category_name_takes_a_second_line_in_the_open_list() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 700);
    test.activate("settings", None);
    let page = settings_page_of(&test);
    let settings = SettingsTest { test, page, fixture };
    settings.settle();
    let row = settings
        .page
        .category_list_row(Category::MenusAndShortcuts)
        .expect("a row");
    let title = descendants::<gtk::Label>(&row).remove(0);
    title.set_text("Menus, submenus, toolbars and keyboard shortcuts");
    settings.open_the_list();
    let lines = || (title.layout().line_count(), title.ellipsize());
    assert_eq!(lines(), (2, pango::EllipsizeMode::None), "in the open list");
    settings.resize(900);
    assert_eq!(lines(), (1, pango::EllipsizeMode::End), "beside the page");
}

/// The second click of a double click on a category, which falls on the
/// page the first uncovered, does nothing there.
///
/// parity: SET-024
#[gtk::test]
fn a_double_click_on_a_category_presses_nothing_on_the_page() {
    let settings = SettingsTest::open_in(480, Category::DefaultApps);
    let presses = std::rc::Rc::new(std::cell::Cell::new(0));
    let on_page = gtk::GestureClick::new();
    on_page.set_propagation_phase(gtk::PropagationPhase::Capture);
    on_page.connect_pressed(glib::clone!(
        #[strong]
        presses,
        move |_, _, _, _| presses.set(presses.get() + 1)
    ));
    let page = settings.page.imp().pages.visible_child().expect("a page");
    page.add_controller(on_page);
    settings.page.show_view(SettingsView::Category(Category::General));
    settings.open_the_list();
    let row = settings
        .page
        .category_list_row(Category::DefaultApps)
        .expect("a row");
    let mut pointer = Pointer::connect();
    let (x, y) = screen_point(&mut pointer, &row, (100.0, 20.0), (300, 300));
    pointer.move_to(x, y);
    pointer.double_tap(Button::Primary);
    settings.settle();
    assert_eq!(
        settings.page.view(),
        SettingsView::Category(Category::DefaultApps)
    );
    assert!(!settings.list_is_open());
    assert_eq!(presses.get(), 0, "the second click is not the page's");
    // Longer than a double click's time.
    wait_for(std::time::Duration::from_millis(600));
    pointer.tap(Button::Primary);
    settings.settle();
    assert_eq!(presses.get(), 1, "a later click is");
}

/// From right to left the list opens at the right, under its button.
///
/// parity: SET-024, INT-032
#[gtk::test]
fn the_list_opens_on_its_buttons_side_from_right_to_left() {
    let _left_to_right = LeftToRight;
    gtk::Widget::set_default_direction(gtk::TextDirection::Rtl);
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    settings.open_the_list();
    let imp = settings.page.imp();
    let bounds = |widget: &gtk::Widget| widget.compute_bounds(&settings.page).expect("a shown widget");
    let page = bounds(settings.page.upcast_ref());
    let pane = bounds(imp.list_pane.upcast_ref());
    let button = bounds(imp.list_button.upcast_ref());
    assert!(button.x() > pane.x(), "{button:?} is over {pane:?}");
    assert_eq!(pane.x() + pane.width(), page.width());
    capture(&settings.test.window, "settings-list-right-to-left.png");
}

/// Screen readers hear the list's button as collapsed, and as expanded
/// while the list is open.
///
/// parity: SET-024, ACC-001
#[gtk::test]
fn the_lists_button_is_heard_as_expanded_while_the_list_is_open() {
    let settings = SettingsTest::open_in(480, Category::FilesAndFolders);
    let Some(bus) = AtSpi::connect(&settings.test.window) else {
        return;
    };
    let is_expanded = || {
        let heard = bus.find("push button", "Settings categories");
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert!(heard[0].has("expandable"), "{heard:?}");
        heard[0].has("expanded")
    };
    assert!(!is_expanded(), "closed");
    settings.open_the_list();
    assert!(is_expanded(), "open");
    settings.page.leave_list();
    settings.settle();
    assert!(!is_expanded(), "closed again");
}

/// Neither a page nor the open list is wider than the window at 480 and
/// 360 pixels, and Settings asks for no wider window.
///
/// parity: SET-024, LOOK-022
#[gtk::test]
fn no_page_is_wider_than_a_narrow_window() {
    let german = std::env::var_os(GERMAN).is_some();
    if german {
        assert!(
            ox_core::i18n::install(crate::config::I18N_DOMAIN),
            "the German translation is found"
        );
    }
    let settings = SettingsTest::open_in(480, Category::General);
    // The longest path and status an indexed folder shows.
    let mut unreadable = enabled_root("file:///home/demo/Documents/Archive/Projects/Drawings");
    unreadable.label = "Drawings".to_owned();
    unreadable.status = RootStatus::Incomplete;
    unreadable.error = Some(ox_core::search::UNREADABLE_PREFIX.to_owned());
    let mut too_wide = Vec::new();
    for width in [480, 360] {
        settings.resize(width);
        let views = Category::ALL.into_iter().map(SettingsView::Category);
        for view in views.chain(Subpage::ALL.into_iter().map(SettingsView::Subpage)) {
            settings.page.show_view(view);
            let roots = std::slice::from_ref(&unreadable);
            settings.page.show_indexed_folders(&[], roots, None);
            settings.settle();
            let scrolled = settings.page.shown_scroller().expect("a page scrolls");
            let (upper, shown) = (scrolled.hadjustment().upper(), scrolled.hadjustment().page_size());
            if upper > shown {
                too_wide.push(format!("{view:?} at {width}: {upper} of {shown} pixels"));
            }
        }
        settings.open_the_list();
        let least = settings.test.window.measure(gtk::Orientation::Horizontal, -1).0;
        assert!(least <= width, "the window needs {least} of {width} pixels");
        settings.page.leave_list();
    }
    assert!(too_wide.is_empty(), "{too_wide:#?}");
}

/// [`no_page_is_wider_than_a_narrow_window`] in German, whose words are
/// longer: the interface's language is chosen once for the whole run, so a
/// test program of its own runs it.
///
/// parity: SET-024, INT-031
#[gtk::test]
fn no_german_page_is_wider_than_a_narrow_window() {
    let data = tempfile::tempdir().expect("a data folder");
    let messages = data.path().join("locale/de/LC_MESSAGES");
    std::fs::create_dir_all(&messages).expect("the catalogue's folder");
    let native = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let compiled = std::process::Command::new("python3")
        .arg(native.join("tools/i18n.py"))
        .arg("compile")
        .arg(native.join("po/de.po"))
        .arg(messages.join(format!("{}.mo", crate::config::I18N_DOMAIN)))
        .status()
        .expect("Python 3 compiles the translation");
    assert!(compiled.success(), "{compiled}");
    let output = std::process::Command::new(std::env::current_exe().expect("the test program"))
        .args([
            "settings_page::tests::list_pane::no_page_is_wider_than_a_narrow_window",
            "--exact",
            "--test-threads=1",
        ])
        .env(GERMAN, "1")
        .env("LANGUAGE", "de")
        .env("XDG_DATA_HOME", data.path())
        .output()
        .expect("the test program starts");
    let report = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && report.contains("1 passed"),
        "{report}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
