// SPDX-License-Identifier: AGPL-3.0-only
//! Segments (`RadioCards::segments`): rows with two to four short
//! options show them side by side instead of in a drop-down. They are one
//! Tab stop, the arrow keys and a click choose and save at once, screen
//! readers hear a radio group named after the row, a narrow window puts
//! them under the title, and the settings file keeps the values it held.

use gtk::glib;
use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use ox_core::settings::{ColumnHeaderStyle, ZipOpening};

use super::super::pages::{Category, SettingsView};
use super::super::radio_cards::RadioCards;
use super::super::row::{ControlName, PageWidth};
use super::{capture_keys, choices_of, segments_of, SettingsTest, TextSizeGuard};
use crate::test_support::harness::{descendants, settle, skin, wait_until};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::text_size::TextSize;

/// The rows that show segments, and their options.
const SEGMENT_ROWS: [(&str, &[&str]); 6] = [
    ("Double-clicking a ZIP", &["Like a folder", "In a pop-up window"]),
    ("Column header style", &["OpenXplorer", "Windows"]),
    (
        "New tabs open",
        &["After the current tab", "At the end of the tab bar"],
    ),
    (
        "Check network and unwatched folders every",
        &["30 seconds", "1 minute", "5 minutes"],
    ),
    ("Verify copied files", &["Off", "Quick", "Full"]),
    ("Buttons in the right-click menu", &["Pointer", "Top", "Bottom"]),
];

const NETWORK_ROW: &str = "Check network and unwatched folders every";

impl SettingsTest {
    /// The segments of the row titled `title`, on its page, laid out.
    fn shown_segments(&self, category: Category, title: &str) -> RadioCards {
        self.page.show_view(SettingsView::Category(category));
        let segments = segments_of(&self.row(title));
        wait_until("the segments to be laid out", || segments.width() > 0);
        segments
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

/// The accent pill under the segment `radio`.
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
    let window = segments.segment_labelled("In a pop-up window");
    let middle = (f64::from(window.width()) / 2.0, f64::from(window.height()) / 2.0);
    let (x, y) = screen_point(&mut pointer, &window, middle, (8, 8));

    pointer.move_to(x, y);
    pointer.tap(Button::Primary);

    wait_until("the pop-up window to be saved", || {
        settings.saved_preferences().zip_opening == ZipOpening::Window
    });
    assert!(window.is_active());
    assert_eq!(segments.chosen_label(), "In a pop-up window");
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
        // The ⓘ's words, or a relation to the description in view.
        assert!(
            gtk::test_accessible_has_property(&segments, gtk::AccessibleProperty::Description)
                || gtk::test_accessible_has_relation(&segments, gtk::AccessibleRelation::DescribedBy)
        );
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
    let title = descendants::<gtk::Label>(&row)
        .into_iter()
        .find(|label| label.has_css_class("setting-title"))
        .expect("the row has a title");
    let top_in_row = |widget: &gtk::Widget| {
        widget
            .compute_bounds(&row)
            .map(|bounds| (bounds.y(), bounds.y() + bounds.height()))
            .expect("laid out in the row")
    };

    settings.page.fit_to_width(PageWidth::Narrow);
    assert_eq!(row.orientation(), gtk::Orientation::Vertical);
    wait_until("the segments to go under the title", || {
        top_in_row(segments.upcast_ref()).0 >= top_in_row(title.upcast_ref()).1
    });

    settings.page.fit_to_width(PageWidth::Roomy);
    assert_eq!(row.orientation(), gtk::Orientation::Horizontal);
}

/// How wide a 670 px window, the narrowest, leaves a row's controls.
const NARROW_ROOM: i32 = 400;

/// Labels too long for one line in a narrow window, as German's for "New
/// tabs open" are, wrap: the segments grow taller, never wider than the
/// page, at 150% text too. At 100% in a roomy window they keep one line.
///
/// parity: SET-019
#[gtk::test]
fn long_options_wrap_instead_of_widening_the_page() {
    let _size = TextSizeGuard::keep();
    let settings = SettingsTest::open();
    let german = [
        "Nach der aktuellen Registerkarte",
        "Am Ende der Registerkartenleiste",
    ];
    let long = RadioCards::segments(&german.map(String::from));
    settings
        .row("New tabs open")
        .add_control(&long, ControlName::OwnLabel);
    let one_line = settings.shown_segments(Category::Search, NETWORK_ROW);
    wait_until("the segments to be laid out", || one_line.height() > 0);
    assert_eq!(one_line.height(), 30, "one line at 100%");

    skin().set_text_size(TextSize::from_percent(150));
    settings.page.fit_to_width(PageWidth::Narrow);
    settle();

    let mut rows: Vec<(&str, RadioCards)> = SEGMENT_ROWS
        .iter()
        .map(|(title, _)| (*title, segments_of(&settings.row(title))))
        .collect();
    rows.push(("German", long));
    for (title, segments) in rows {
        let (minimum, _, _, _) = segments.measure(gtk::Orientation::Horizontal, -1);
        assert!(minimum <= NARROW_ROOM, "{title}: {minimum} px");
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
            "menuStripPosition": "top"}}"#,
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
            "In a pop-up window",
            "Windows",
            "At the end of the tab bar",
            "5 minutes",
            "Quick",
            "Top"
        ]
    );

    choices_of(&settings.row("Column header style")).choose_labelled("OpenXplorer");
    choices_of(&settings.row("New tabs open")).choose_labelled("After the current tab");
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
