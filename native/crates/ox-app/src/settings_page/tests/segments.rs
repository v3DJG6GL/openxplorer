// SPDX-License-Identifier: AGPL-3.0-only
//! Segments (`RadioCards::segments`): rows with two to four short
//! options show them side by side instead of in a drop-down. They are one
//! Tab stop, the arrow keys and a click choose and save at once, screen
//! readers hear a radio group named after the row, a narrow window puts
//! them under the title, a drop-down stands in for them where they do not
//! fit there either, and the settings file keeps the values it held.

use gtk::glib;
use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use ox_core::settings::{ColumnHeaderStyle, Theme, ZipOpening};

use super::super::pages::{Category, SettingsView};
use super::super::radio_cards::RadioCards;
use super::super::row::{PageWidth, SettingRow};
use super::{capture_keys, choices_of, segments_of, SettingsTest, TextSizeGuard};
use crate::test_support::atspi::AtSpi;
use crate::test_support::harness::{
    descendants, drawn, settle, skin, wait_for, wait_for_frames, wait_until, Drawn, ThemeGuard,
};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::text_size::TextSize;

/// The rows that show segments, and their options.
const SEGMENT_ROWS: [(&str, &[&str]); 8] = [
    ("Double-clicking a ZIP", &["Folder", "Pop-up"]),
    ("Column header style", &["OpenXplorer", "Windows"]),
    ("New tabs open", &["After current", "End"]),
    (
        "Check network and unwatched folders every",
        &["30 seconds", "1 minute", "5 minutes"],
    ),
    ("Verify copied files", &["Off", "Quick", "Full"]),
    ("Buttons in the right-click menu", &["Pointer", "Top", "Bottom"]),
    (
        "Column widths in folders you haven't resized",
        &["Fixed", "Fit contents", "Fit window"],
    ),
    (
        "Show the item under the pointer in the panes",
        &["Off", "250 ms", "500 ms", "1000 ms"],
    ),
];

/// The row whose segments the tests squeeze until its drop-down shows
/// ([`SettingsTest::hover_row`]).
const HOVER_ROW: &str = "Show the item under the pointer in the panes";

/// How much narrower [`SettingsTest::squeeze`] makes the page, which
/// leaves a row about 390 px in the narrowest window.
const SQUEEZE: i32 = 200;

const NETWORK_ROW: &str = "Check network and unwatched folders every";

impl SettingsTest {
    /// The segments of the row titled `title`, on its page, laid out.
    fn shown_segments(&self, category: Category, title: &str) -> RadioCards {
        self.page.show_view(SettingsView::Category(category));
        let segments = segments_of(&self.row(title));
        wait_until("the segments to be laid out", || segments.width() > 0);
        segments
    }

    /// Shows the category page the row titled `title` is on, in a window
    /// `width` pixels wide, and gives the row once it is laid out.
    fn row_at_width(&self, title: &str, width: i32) -> SettingRow {
        let mut categories = Category::ALL.into_iter();
        let category = categories.find(|category| {
            let rows = self.page.category_section(*category).rows();
            rows.iter().any(|row| row.text().title == title)
        });
        let view = SettingsView::Category(category.expect("a category has the row"));
        self.page.show_view(view);
        let window = &self.test.window;
        window.set_default_size(width, 900);
        // GDK opens no window wider than its monitor.
        let monitors = gtk::prelude::WidgetExt::display(window).monitors();
        let monitor = monitors.item(0).and_downcast::<gtk::gdk::Monitor>();
        let wanted = width.min(monitor.expect("a monitor").geometry().width());
        wait_until("the new width", || (window.width() - wanted).abs() <= 8);
        wait_for_frames(window, 3);
        self.row(title)
    }

    /// Makes the page [`SQUEEZE`] pixels narrower than its window, or as
    /// wide again: every row has room for its English segments in the
    /// narrowest window, which hides the category list.
    fn squeeze(&self, squeezed: bool) {
        self.page.set_margin_end(if squeezed { SQUEEZE } else { 0 });
    }

    /// The row [`HOVER_ROW`] in a wide window, or `squeezed` in the
    /// narrowest one, too narrow for its segments at 200% text.
    fn hover_row(&self, squeezed: bool) -> SettingRow {
        self.squeeze(squeezed);
        self.row_at_width(HOVER_ROW, if squeezed { 670 } else { 1280 })
    }

    /// The network interval saved in the settings file.
    fn saved_network_interval(&self) -> u32 {
        self.saved_preferences().network_interval
    }
}

/// Presses `key` on `segments`, as the window hands it to them.
fn press(segments: &RadioCards, key: gtk::gdk::Key) -> bool {
    capture_keys(segments).emit_by_name::<bool>(
        "key-pressed",
        &[&key.into_glib(), &0_u32, &gtk::gdk::ModifierType::empty()],
    )
}

/// The title of `row`.
fn title_of(row: &SettingRow) -> gtk::Label {
    let labels = descendants::<gtk::Label>(row).into_iter();
    let mut titles = labels.filter(|label| label.has_css_class("setting-title"));
    titles.next().expect("the row has a title")
}

/// Whether the drop-down shows in place of `segments`.
fn is_drop_down(segments: &RadioCards) -> bool {
    segments
        .drop_down()
        .is_some_and(gtk::prelude::WidgetExt::is_child_visible)
}

/// The top and bottom of `widget` in `ancestor`.
fn extent_in(widget: &impl IsA<gtk::Widget>, ancestor: &impl IsA<gtk::Widget>) -> (f32, f32) {
    let bounds = widget.compute_bounds(ancestor).expect("laid out in it");
    (bounds.y(), bounds.y() + bounds.height())
}

/// The accent pill of the segment `radio`.
fn pill_of(radio: &gtk::CheckButton) -> gtk::Box {
    let boxes = descendants::<gtk::Box>(radio).into_iter();
    let mut pills = boxes.filter(|widget| widget.has_css_class("segment-pill"));
    pills.next().expect("a segment has a pill")
}

/// The rows of a few short options show segments with the options a
/// drop-down offered, "(default)" left to the ⓘ.
///
/// parity: SET-019
#[gtk::test]
fn short_choices_show_segments() {
    let settings = SettingsTest::open();
    for (title, options) in SEGMENT_ROWS {
        assert_eq!(segments_of(&settings.row(title)).options(), options, "{title}");
    }
    let info = settings.row("Column header style");
    let details = info.info().expect("the row has an ⓘ").details();
    assert!(details.ends_with("OpenXplorer is the default."), "{details}");
}

/// Tab lands on the chosen segment, not the first, and the next Tab
/// leaves the segments: they are one stop, as a radio group is.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn the_segments_are_one_tab_stop_that_lands_on_the_chosen_one() {
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Search, NETWORK_ROW);
    let minute = segments.segment_labelled("1 minute");
    assert!(minute.is_active(), "1 minute is the default");

    assert!(segments.grab_focus());
    assert!(minute.has_focus(), "the chosen segment takes the keyboard");
    let window = &settings.test.window;
    assert!(window.child_focus(gtk::DirectionType::TabForward));
    assert!(
        !GtkWindowExt::focus(window)
            .expect("a focus")
            .is_ancestor(&segments),
        "the next Tab leaves the segments"
    );
    assert!(window.child_focus(gtk::DirectionType::TabBackward));

    assert!(minute.has_focus(), "Shift+Tab comes back to the chosen segment");
}

/// Right and Left choose the next and previous segment at once, wrapping
/// round, and the choice is saved, as the theme cards' arrows do.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn the_arrow_keys_choose_a_segment_at_once_and_save_it() {
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Search, NETWORK_ROW);
    assert!(segments.grab_focus());

    assert!(press(&segments, gtk::gdk::Key::Right), "Right is taken");
    let five = segments.segment_labelled("5 minutes");
    assert!(five.has_focus() && five.is_active());
    wait_until("5 minutes to be saved", || {
        settings.saved_network_interval() == 300
    });

    assert!(press(&segments, gtk::gdk::Key::Right));
    assert_eq!(segments.chosen_label(), "30 seconds", "Right wraps round");
    wait_until("30 seconds to be saved", || {
        settings.saved_network_interval() == 30
    });

    assert!(press(&segments, gtk::gdk::Key::Left));
    assert_eq!(segments.chosen_label(), "5 minutes", "Left wraps back");
    wait_until("5 minutes to be saved again", || {
        settings.saved_network_interval() == 300
    });
}

/// A click on a segment chooses it and saves it.
///
/// parity: SET-019, ARC-026
#[gtk::test]
fn a_click_on_a_segment_saves_it() {
    let settings = SettingsTest::open();
    let mut pointer = Pointer::connect();
    let segments = settings.shown_segments(Category::Archives, "Double-clicking a ZIP");
    let window = segments.segment_labelled("Pop-up");
    let middle = (f64::from(window.width()) / 2.0, f64::from(window.height()) / 2.0);
    let (x, y) = screen_point(&mut pointer, &window, middle, (8, 8));

    pointer.move_to(x, y);
    pointer.tap(Button::Primary);

    wait_until("the pop-up window to be saved", || {
        settings.saved_preferences().zip_opening == ZipOpening::Window
    });
    assert!(window.is_active());
    assert_eq!(segments.chosen_label(), "Pop-up");
}

/// Screen readers hear a radio group named after the row, with the row's
/// details as its description, and each segment as a radio named after
/// its option that says whether it is checked; one is.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn the_segments_are_a_radio_group_named_after_the_row() {
    let settings = SettingsTest::open();
    for (title, options) in SEGMENT_ROWS {
        let segments = segments_of(&settings.row(title));
        assert!(gtk::test_accessible_has_role(
            &segments,
            gtk::AccessibleRole::RadioGroup
        ));
        assert!(gtk::test_accessible_has_relation(
            &segments,
            gtk::AccessibleRelation::LabelledBy
        ));
        assert!(gtk::test_accessible_has_property(
            &segments,
            gtk::AccessibleProperty::Description
        ));
        for option in options {
            let radio = segments.segment_labelled(option);
            assert!(gtk::test_accessible_has_role(&radio, gtk::AccessibleRole::Radio));
            assert!(gtk::test_accessible_has_property(
                &radio,
                gtk::AccessibleProperty::Label
            ));
            let shown = descendants::<gtk::Label>(&radio);
            assert_eq!(shown.first().map(gtk::Label::text).as_deref(), Some(*option));
            // GTK says whether a radio states that it is checked, not
            // whether it is: the group has one chosen radio.
            assert!(gtk::test_accessible_has_state(
                &radio,
                gtk::AccessibleState::Checked
            ));
        }
        let chosen = options
            .iter()
            .filter(|option| segments.segment_labelled(option).is_active());
        assert_eq!(chosen.count(), 1, "{title}");
    }
}

/// In a narrow window the segments go under the row's title, as every
/// control but a switch does, and back beside it when there is room.
///
/// parity: SET-019
#[gtk::test]
fn a_narrow_window_puts_the_segments_under_the_title() {
    let settings = SettingsTest::open();
    let row = settings.row("Column header style");
    let segments = settings.shown_segments(Category::Appearance, "Column header style");
    let title = title_of(&row);

    settings.page.fit_to_width(PageWidth::Narrow);
    assert_eq!(row.orientation(), gtk::Orientation::Vertical);
    wait_until("the segments to go under the title", || {
        extent_in(&segments, &row).0 >= extent_in(&title, &row).1
    });

    settings.page.fit_to_width(PageWidth::Roomy);
    assert_eq!(row.orientation(), gtk::Orientation::Horizontal);
}

/// At every window width a segment keeps its label on one line, whole,
/// and the row its title: the segments go under the title before they cut
/// it, and every row has room for them, also just above the width where
/// Settings hides its category list.
///
/// parity: SET-019
#[gtk::test]
fn no_segment_wraps_and_no_title_is_cut_at_any_window_width() {
    let settings = SettingsTest::open();
    for width in [1600, 1280, 1024, 961, 830, 760, 670] {
        for (title, options) in SEGMENT_ROWS {
            let row = settings.row_at_width(title, width);
            let place = format!("{title} at {width} px");
            let label = title_of(&row);
            assert!(!label.layout().is_ellipsized(), "{place}: the title is cut");
            let segments = segments_of(&row);
            assert!(!is_drop_down(&segments), "{place}: room for the segments");
            let bounds = segments.compute_bounds(&row).expect("laid out in the row");
            let inside =
                bounds.x() >= 0.0 && f64::from(bounds.x() + bounds.width()) <= f64::from(row.width());
            assert!(inside, "{place}: {bounds:?} in {} px", row.width());
            assert_eq!(segments.height(), 30, "{place}: one line");
            for option in options {
                let segment = segments.segment_labelled(option);
                for text in descendants::<gtk::Label>(&segment) {
                    let layout = text.layout();
                    let whole = layout.line_count() == 1 && layout.pixel_size().0 <= text.width();
                    assert!(whole && !layout.is_ellipsized(), "{place}: {option}");
                }
            }
        }
    }
    let network = settings.row_at_width(NETWORK_ROW, 961);
    let segments = segments_of(&network);
    assert!(
        extent_in(&segments, &network).0 >= extent_in(&title_of(&network), &network).1,
        "the segments gave way to the long title"
    );
    let network = settings.row_at_width(NETWORK_ROW, 1280);
    assert!(
        extent_in(&segments, &network).0 < extent_in(&title_of(&network), &network).1,
        "beside the title where both fit"
    );
}

/// The width of `widget` in `ancestor` with its border and padding, which
/// a widget's own width leaves out.
fn border_width(widget: &impl IsA<gtk::Widget>, ancestor: &impl IsA<gtk::Widget>) -> i32 {
    let bounds = widget.compute_bounds(ancestor).expect("laid out in it");
    #[expect(clippy::cast_possible_truncation, reason = "whole pixels")]
    let width = bounds.width().round() as i32;
    width
}

/// Checks the segments `segments` as laid out (`place`): their drop-down
/// shows only where even each label's own width is too wide; otherwise
/// every label is whole on one line, and the segments are all as wide as
/// each other wherever that fits, else each at least as wide as its label.
fn assert_laid_out(segments: &RadioCards, place: &str) {
    let cards = segments.first_child().expect("the segments");
    let (own, equal, _, _) = cards.measure(gtk::Orientation::Horizontal, -1);
    let room = segments.width();
    if is_drop_down(segments) {
        assert!(own > room, "{place}: a drop-down though {own} px fit in {room}");
        return;
    }
    let radios = descendants::<gtk::CheckButton>(segments).into_iter();
    let radios: Vec<_> = radios.filter(|radio| radio.has_css_class("segment")).collect();
    let widths: Vec<i32> = radios.iter().map(|radio| border_width(radio, segments)).collect();
    if equal <= room {
        let same = widths.iter().all(|width| (width - widths[0]).abs() <= 1);
        assert!(same, "{place}: equal widths in {room} px: {widths:?}");
    }
    for radio in &radios {
        let (_, label, _, _) = radio.measure(gtk::Orientation::Horizontal, -1);
        let width = border_width(radio, segments);
        assert!(width >= label, "{place}: {width} px for a {label} px label");
        for text in descendants::<gtk::Label>(radio) {
            let layout = text.layout();
            let whole = layout.line_count() == 1 && layout.pixel_size().0 <= text.width();
            assert!(whole && !layout.is_ellipsized(), "{place}: {}", text.text());
        }
    }
}

/// Where equal segments are wider than the row, each takes its own label's
/// width instead, and the drop-down stays for a row too narrow even for
/// that; at every width from 670 to 1280 px and in a squeezed page
/// ([`SettingsTest::squeeze`]), at 100 to 200% text.
///
/// parity: SET-019
#[gtk::test]
fn segments_take_their_labels_widths_where_equal_ones_do_not_fit() {
    let _size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    let mut of_their_own = 0;
    let mut drop_downs = 0;
    for percent in [100, 125, 150, 200] {
        skin().set_text_size(TextSize::from_percent(percent));
        settle();
        for (width, squeezed) in [
            (1280, false),
            (1024, false),
            (961, false),
            (760, false),
            (670, false),
            (670, true),
        ] {
            settings.squeeze(squeezed);
            for (title, _) in SEGMENT_ROWS {
                let row = settings.row_at_width(title, width);
                let segments = segments_of(&row);
                let place = format!("{title} at {width} px, {percent}%, squeezed: {squeezed}");
                assert_laid_out(&segments, &place);
                let drop_down = is_drop_down(&segments);
                let cards = segments.first_child().expect("the segments");
                let (_, equal, _, _) = cards.measure(gtk::Orientation::Horizontal, -1);
                drop_downs += u32::from(drop_down);
                of_their_own += u32::from(!drop_down && equal > segments.width());
            }
        }
    }
    assert!(of_their_own > 0, "some row's segments have their labels' widths");
    assert!(drop_downs > 0, "some row is too narrow for its segments");
}

/// The German translation of `label` in the catalogue, or `label` where
/// it has none yet.
fn german(label: &str) -> String {
    let catalogue = include_str!("../../../../../po/de.po");
    let lines: Vec<&str> = catalogue.lines().collect();
    let wanted = format!("msgid \"{label}\"");
    let found = lines.windows(3).find(|lines| {
        !lines[0].starts_with("msgctxt") && lines[1] == wanted && lines[2].starts_with("msgstr \"")
    });
    let translated = found.map(|lines| lines[2].trim_start_matches("msgstr \"").trim_end_matches('"'));
    translated
        .filter(|text| !text.is_empty())
        .map_or_else(|| label.to_owned(), |text| text.replace("\\\"", "\""))
}

/// The German segments of every row, in rooms narrower than a row's in the
/// narrowest window, at 100 to 150% text, keep
/// their labels whole, equal where that fits, each its own width else,
/// and show their drop-down only where even that is too wide.
///
/// parity: SET-019
#[gtk::test]
fn german_segments_fit_their_rooms_at_every_text_size() {
    let _size = TextSizeGuard::keep();
    let _settings = SettingsTest::open();
    for percent in [100, 125, 150] {
        skin().set_text_size(TextSize::from_percent(percent));
        settle();
        for (title, options) in SEGMENT_ROWS {
            let labels: Vec<String> = options.iter().map(|option| german(option)).collect();
            for room in [319, 351, 400, 480] {
                let segments = RadioCards::segments(&labels);
                segments.set_halign(gtk::Align::Start);
                let window = gtk::Window::builder()
                    .decorated(false)
                    .default_width(room)
                    .css_classes(["ox", "settings"])
                    .child(&segments)
                    .build();
                window.present();
                wait_until("the segments to be laid out", || segments.width() > 0);
                wait_for_frames(&window, 2);
                let place = format!("{title} in German, {room} px, {percent}%: {labels:?}");
                assert_eq!(window.width(), room, "{place}: the window's width");
                assert_laid_out(&segments, &place);
                window.destroy();
            }
        }
    }
}

/// About how wide a squeezed row is ([`SettingsTest::squeeze`]).
const NARROW_ROOM: i32 = 400;

/// Labels too long for their row, as long German ones are at 150% text and
/// the hover row's in a squeezed page at 200%, give way to a drop-down with
/// the same choice: it takes the keyboard, and choosing in it saves as the
/// segments would.
///
/// parity: SET-019
#[gtk::test]
fn a_drop_down_stands_in_for_segments_that_do_not_fit() {
    let _size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    let german = [
        "Nach der aktuellen Registerkarte",
        "Am Ende der Registerkartenleiste",
    ];
    skin().set_text_size(TextSize::from_percent(150));
    settle();
    let long = RadioCards::segments(&german.map(String::from));
    let (minimum, natural, _, _) = long.measure(gtk::Orientation::Horizontal, -1);
    assert!(
        minimum <= NARROW_ROOM && NARROW_ROOM < natural,
        "{minimum}, {natural}"
    );

    skin().set_text_size(TextSize::from_percent(200));
    let segments = segments_of(&settings.hover_row(true));
    assert!(is_drop_down(&segments), "a drop-down");
    let menu = segments.drop_down().expect("the segments have a drop-down");
    assert!(segments.grab_focus());
    assert!(menu.focus_child().is_some(), "the drop-down takes the keyboard");
    let list = menu
        .popover()
        .and_downcast::<super::super::choice_list::ChoiceList>();
    let list = list.expect("the drop-down's list");
    assert_eq!(list.chosen_label(), "250 ms");
    list.choose_labelled("500 ms");
    wait_until("the choice to be saved", || {
        settings.saved_preferences().pane_hover_delay == ox_core::settings::PaneHoverDelay::Ms500
    });
    assert_eq!(segments.chosen_label(), "500 ms");

    let row = settings.hover_row(false);
    wait_until("the segments to come back", || !is_drop_down(&segments_of(&row)));
}

/// The segments and the drop-down hand each other the keyboard as the
/// window narrows and widens, and the page stays where it was scrolled to,
/// though the row is out of view.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn the_keyboard_changes_hands_without_scrolling_to_it() {
    let _size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    let window = &settings.test.window;
    skin().set_text_size(TextSize::from_percent(200));
    let segments = segments_of(&settings.hover_row(false));
    wait_until("the segments to show", || !is_drop_down(&segments));
    assert!(segments.grab_focus());
    wait_for_frames(window, 5);
    let viewport = segments.ancestor(gtk::Viewport::static_type());
    let viewport = viewport.and_downcast::<gtk::Viewport>().expect("a page scrolls");
    let scrolling = viewport.vadjustment().expect("a scrolled page");
    // Past the row, and within the page, at either width.
    let bottom_at = |squeezed| {
        settings.hover_row(squeezed);
        wait_until("the row to swap", || is_drop_down(&segments) == squeezed);
        wait_for_frames(window, 5);
        scrolling.value() + f64::from(extent_in(&segments, &viewport).1)
    };
    let past = bottom_at(true).max(bottom_at(false)) + 20.0;
    assert!(past <= scrolling.upper() - scrolling.page_size(), "{past}");
    scrolling.set_value(past);

    for squeezed in [true, false] {
        settings.hover_row(squeezed);
        wait_until("the row to swap", || is_drop_down(&segments) == squeezed);
        wait_for_frames(window, 5);
        let menu = segments.drop_down().expect("the segments have a drop-down");
        let chosen = segments.segment_labelled("250 ms");
        let focused = (menu.focus_child().is_some(), chosen.has_focus());
        assert_eq!(
            focused,
            (squeezed, !squeezed),
            "the keyboard, squeezed: {squeezed}"
        );
        assert!(
            extent_in(&segments, &viewport).1 < 0.0,
            "out of view, squeezed: {squeezed}"
        );
        let now = scrolling.value();
        assert!(
            (now - past).abs() < 1.0,
            "squeezed {squeezed}: scrolled from {past} to {now}"
        );
        assert!(viewport.is_scroll_to_focus(), "Tab still scrolls the page");
    }
}

/// Screen readers meet only what shows: the segments, or the drop-down in
/// their place.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn screen_readers_meet_only_the_segments_or_the_drop_down() {
    let _size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    let Some(bus) = AtSpi::connect(&settings.test.window) else {
        return;
    };
    skin().set_text_size(TextSize::from_percent(200));
    for squeezed in [false, true, false] {
        let segments = segments_of(&settings.hover_row(squeezed));
        wait_until("the row to swap", || is_drop_down(&segments) == squeezed);
        let heard = bus.everything();
        let hears =
            |role: &str, name: &str| heard.iter().any(|heard| heard.role == role && heard.name == name);
        let segment = hears("radio button", "250 ms");
        assert_eq!(segment, !squeezed, "the segments, squeezed: {squeezed}");
        let drop_down = hears("push button", HOVER_ROW);
        assert_eq!(drop_down, squeezed, "the drop-down, squeezed: {squeezed}");
    }
}

/// The label stands in the middle of its segment and the pill over the
/// bottom edge, with no line of its own; choosing another segment, whose
/// label is then semibold, moves none of them.
///
/// parity: SET-019
#[gtk::test]
fn a_segments_label_is_in_its_middle_and_a_choice_moves_nothing() {
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Search, NETWORK_ROW);
    let radios = ["30 seconds", "1 minute", "5 minutes"].map(|name| segments.segment_labelled(name));
    let places = || {
        let bounds = radios.iter().map(|radio| radio.compute_bounds(&settings.page));
        bounds.collect::<Vec<_>>()
    };
    let before = places();
    for radio in &radios {
        assert_eq!(radio.height(), 22, "24 px with its border");
        let labels = descendants::<gtk::Label>(radio);
        let text = labels.last().expect("the label");
        assert_eq!(text.height(), 22, "the whole segment, its line in the middle");
        assert!((text.yalign() - 0.5).abs() < f32::EPSILON);
        assert_eq!(text.pango_context().font_description().map(|font| font.size()), {
            let title = title_of(&settings.row(NETWORK_ROW));
            title.pango_context().font_description().map(|font| font.size())
        });
        let (_, bottom) = extent_in(&pill_of(radio), radio);
        assert!((bottom - 20.0).abs() < 1.1, "2 px over the bottom edge: {bottom}");
    }

    choices_of(&settings.row(NETWORK_ROW)).choose_labelled("30 seconds");
    wait_for(std::time::Duration::from_millis(200));

    assert_eq!(places(), before);
}

/// How much of each column of `label`'s text is drawn in the text's
/// colour, from its first letter to its last.
fn letters_of(window: &Drawn, label: &gtk::Label) -> Vec<f64> {
    let at = |x: i32, y: i32| f64::from(window.colour_at(label, (f64::from(x) + 0.5, f64::from(y) + 0.5))[0]);
    let ground = at(0, 2);
    let ink = f64::from(label.color().red()) * 255.0 - ground;
    // Above the accent pill, which is no letter.
    let columns = (0..label.width()).map(|x| (0..16).map(|y| (at(x, y) - ground) / ink).sum());
    let mut columns: Vec<f64> = columns.skip_while(|drawn: &f64| *drawn < 0.05).collect();
    while columns.last().is_some_and(|drawn| *drawn < 0.05) {
        columns.pop();
    }
    columns
}

/// Regression: the last letter of a short label lost its edge ("Mixed
/// in"). Every label, chosen or not, draws the same letters as where more
/// text follows them and nothing can cut the last one.
///
/// parity: SET-019
#[gtk::test]
fn the_last_letter_of_every_segment_is_drawn_whole() {
    const FOLLOWED: &str = "\u{a0}\u{a0}\u{a0}|";
    let _theme = ThemeGuard::keep();
    let settings = SettingsTest::open();
    skin().set_theme(Theme::Dark);
    settings.shown_segments(Category::Search, NETWORK_ROW);
    let names = ["In a submenu", "In their own section", "Mixed in"];
    let segments = RadioCards::segments(&names.map(str::to_owned));
    let followed = RadioCards::segments(&names.map(|name| format!("{name}{FOLLOWED}")));
    let group = settings.row(NETWORK_ROW).parent().and_downcast::<gtk::Box>();
    let group = group.expect("the rows' box");
    for control in [&segments, &followed] {
        control.set_halign(gtk::Align::Start);
        group.prepend(control);
    }
    for chosen in 0..names.len() {
        for control in [&segments, &followed] {
            control.set_selected(u32::try_from(chosen).expect("a position"));
        }
        // The colours fade over 83 ms.
        wait_for(std::time::Duration::from_millis(300));
        let window = drawn(&settings.test.window);
        for name in names {
            let label = |control: &RadioCards, name: &str| {
                let radio = control.segment_labelled(name);
                descendants::<gtk::Label>(&radio).pop().expect("the label")
            };
            let shown = letters_of(&window, &label(&segments, name));
            let whole = letters_of(&window, &label(&followed, &format!("{name}{FOLLOWED}")));
            for (column, drawn) in shown.iter().enumerate() {
                let same = (drawn - whole[column]).abs() < 0.3;
                assert!(
                    same,
                    "{name}, {chosen} chosen, column {column}: {drawn} of {}",
                    whole[column]
                );
            }
            let after = whole[shown.len()..].iter().take(2).sum::<f64>();
            assert!(after < 0.3, "{name}, {chosen} chosen, lost {after} at its end");
        }
    }
}

/// What is drawn in both themes: the chosen segment stands out more from
/// the track than the one under a real pointer does, and the keyboard's
/// ring is white in dark and black in light.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn the_chosen_segment_stands_out_more_than_the_hovered_one() {
    let _theme = ThemeGuard::keep();
    let settings = SettingsTest::open();
    let mut pointer = Pointer::connect();
    let title = "Double-clicking a ZIP";
    let segments = settings.shown_segments(Category::Archives, title);
    let track = segments.first_child().expect("the track");
    let chosen = segments.segment_labelled("Folder");
    let other = segments.segment_labelled("Pop-up");
    for (theme, ring) in [(Theme::Dark, 255), (Theme::Light, 28)] {
        skin().set_theme(theme);
        assert!(segments.grab_focus());
        let middle = (f64::from(other.width()) / 2.0, f64::from(other.height()) / 2.0);
        let (x, y) = screen_point(&mut pointer, &other, middle, (8, 8));
        pointer.move_to(x, y);
        wait_until("the pointer to be over the segment", || {
            other.state_flags().contains(gtk::StateFlags::PRELIGHT)
        });
        settings.test.window.set_focus_visible(true);
        // The colours fade over 83 ms.
        wait_for(std::time::Duration::from_millis(400));

        let window = drawn(&settings.test.window);
        let fill = |widget: &gtk::CheckButton| window.colour_at(widget, (4.0, 4.0))[0];
        let row = window.colour_at(&settings.row(title), (4.0, 4.0))[0];
        let sunk = window.colour_at(&track, (-1.0, 12.0))[0];
        let steps = [sunk, fill(&other), fill(&chosen)].map(|shade| i16::from(shade) - i16::from(sunk));
        assert!(sunk < row, "{theme:?}: the track is sunk into the row");
        match theme {
            Theme::Light => assert!(steps[1] < 0 && steps[2] > 0, "{theme:?}: {steps:?}"),
            _ => assert!(steps[1] > 0 && steps[2] > steps[1], "{theme:?}: {steps:?}"),
        }
        let [red, green, blue] = window.colour_at(&chosen, (f64::from(chosen.width()) / 2.0, -3.0));
        assert!(
            [red, green, blue].iter().all(|shade| shade.abs_diff(ring) < 4),
            "{theme:?}: {red}, {green}, {blue}"
        );
    }
}

/// Two quick arrow presses, as a held key repeats, move the choice
/// forward only: the first save's reply does not draw its value back
/// while the second save is under way.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn quick_arrow_presses_never_flip_the_choice_back() {
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Search, NETWORK_ROW);
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    segments.connect_selected_notify(glib::clone!(
        #[strong]
        seen,
        move |segments| seen.borrow_mut().push(segments.selected())
    ));
    assert!(segments.grab_focus());

    press(&segments, gtk::gdk::Key::Right);
    press(&segments, gtk::gdk::Key::Right);

    wait_until("30 seconds to be saved", || {
        settings.saved_network_interval() == 30
    });
    crate::test_support::harness::wait_for(std::time::Duration::from_millis(300));
    assert_eq!(*seen.borrow(), [2, 0], "5 minutes, then 30 seconds");
    assert_eq!(segments.chosen_label(), "30 seconds");
}

/// An arrow key steps from the chosen segment even when a redraw chose
/// it while the keyboard was on another one.
///
/// parity: SET-019, ACC-016
#[gtk::test]
fn an_arrow_steps_from_the_chosen_segment_after_a_redraw() {
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Search, NETWORK_ROW);
    assert!(segments.grab_focus());
    let file = settings.test.settings_directory().join("settings.json");
    std::fs::write(&file, r#"{"preferences": {"networkInterval": 300}}"#).expect("a settings file");
    settings.test.activate("refresh", None);
    wait_until("the redraw to choose 5 minutes", || {
        segments.chosen_label() == "5 minutes"
    });
    assert!(
        segments.segment_labelled("1 minute").has_focus(),
        "the keyboard stayed"
    );

    press(&segments, gtk::gdk::Key::Left);

    wait_until("the choice to be saved", || {
        settings.saved_network_interval() != 300
    });
    assert_eq!(
        settings.saved_network_interval(),
        60,
        "one step left of 5 minutes"
    );
    assert!(segments.segment_labelled("1 minute").has_focus());
}

/// When a save fails, the redraw asked for while it was under way still
/// happens, so the segments show the saved value again, and the arrow
/// keys go on from there.
///
/// parity: SET-019
#[gtk::test]
fn a_failed_save_shows_the_saved_value_again() {
    use std::os::unix::fs::PermissionsExt;
    let _size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Search, NETWORK_ROW);
    let messages = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    settings.page.connect_message(
        glib::clone!(
            #[strong]
            messages,
            move |message| messages.borrow_mut().push(message.to_owned())
        ),
        |_| {},
    );
    let directory = settings.test.settings_directory().to_path_buf();
    let file = directory.join("settings.json");
    let _ = std::fs::remove_file(&file);
    std::fs::create_dir(&file).expect("a folder where the settings file goes");
    let mode = |bits| std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(bits));
    mode(0o500).expect("a read-only settings folder");
    assert!(segments.grab_focus());

    press(&segments, gtk::gdk::Key::Right);
    skin().set_text_size(TextSize::from_percent(125));
    wait_until("the failure to be reported", || !messages.borrow().is_empty());
    settle();
    mode(0o700).expect("a writable settings folder again");
    std::fs::remove_dir(&file).expect("the folder removed");

    assert!(
        messages.borrow()[0].contains("could not be saved"),
        "{:?}",
        messages.borrow()
    );
    assert_eq!(segments.chosen_label(), "1 minute", "the saved value");
    press(&segments, gtk::gdk::Key::Right);
    wait_until("the next choice to be saved", || {
        settings.saved_network_interval() != 60
    });
    assert_eq!(
        settings.saved_network_interval(),
        300,
        "one step right of 1 minute"
    );
}

/// With the desktop's animations off, the chosen segment's pill shows at
/// once in full: its fade, like every transition, is skipped.
///
/// parity: SET-019, ACC-010
#[gtk::test]
fn the_pill_shows_at_once_without_animations() {
    let gtk_settings = gtk::Settings::default().expect("a display");
    let before = gtk_settings.is_gtk_enable_animations();
    gtk_settings.set_gtk_enable_animations(false);
    let settings = SettingsTest::open();
    let segments = settings.shown_segments(Category::Appearance, "Column header style");
    let windows = segments.segment_labelled("Windows");
    let own = segments.segment_labelled("OpenXplorer");
    wait_until("the chosen pill to show", || pill_of(&own).color().alpha() > 0.0);

    choices_of(&settings.row("Column header style")).choose_labelled("Windows");
    wait_until("the new pill to show", || pill_of(&windows).color().alpha() > 0.0);
    let shown = pill_of(&windows).color().alpha();
    let left = pill_of(&own).color().alpha();
    gtk_settings.set_gtk_enable_animations(before);

    assert!(
        (shown - 1.0).abs() < f32::EPSILON,
        "the pill shows in full at once: {shown}"
    );
    assert!(
        left.abs() < f32::EPSILON,
        "the earlier pill is gone at once: {left}"
    );
}

/// The settings file keeps the values the drop-downs saved: a file
/// written before shows in the segments, and a segment saves the same
/// keys and values.
///
/// parity: SET-019, SET-015
#[gtk::test]
fn the_segments_read_and_write_the_values_the_drop_downs_did() {
    let settings = SettingsTest::open();
    let file = settings.test.settings_directory().join("settings.json");
    std::fs::write(
        &file,
        r#"{"preferences": {"columnHeaderStyle": "windows", "openTabsAtEnd": true,
            "networkInterval": 300, "zipOpening": "window", "copyVerify": "quick",
            "menuStripPosition": "top", "unresizedColumnWidths": "fitContents",
            "paneHoverDelay": "500"}}"#,
    )
    .expect("an earlier settings file");
    settings.test.activate("refresh", None);

    wait_until("the segments to show the file's values", || {
        choices_of(&settings.row(NETWORK_ROW)).chosen_label() == "5 minutes"
    });
    let shown: Vec<String> = SEGMENT_ROWS
        .iter()
        .map(|(title, _)| choices_of(&settings.row(title)).chosen_label())
        .collect();
    assert_eq!(
        shown,
        [
            "Pop-up",
            "Windows",
            "End",
            "5 minutes",
            "Quick",
            "Top",
            "Fit contents",
            "500 ms"
        ]
    );

    choices_of(&settings.row("Column header style")).choose_labelled("OpenXplorer");
    choices_of(&settings.row("New tabs open")).choose_labelled("After current");
    wait_until("the choices to be saved", || {
        let saved = settings.saved_preferences();
        saved.column_header_style == ColumnHeaderStyle::OpenXplorer && !saved.open_tabs_at_end
    });
    let stored = std::fs::read_to_string(&file).expect("the settings file");
    assert!(stored.contains("\"zipOpening\": \"window\""), "{stored}");
    assert!(stored.contains("\"networkInterval\": 300"), "{stored}");
    assert!(stored.contains("\"copyVerify\": \"quick\""), "{stored}");
    assert!(stored.contains("\"menuStripPosition\": \"top\""), "{stored}");
    assert!(
        !stored.contains("columnHeaderStyle"),
        "the default is not stored: {stored}"
    );
}
