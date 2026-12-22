// SPDX-License-Identifier: AGPL-3.0-only
//! The right-click menu on Menus & shortcuts: its style's segments, the
//! list that customizes it, and its preview, a column beside the settings
//! or a card above them (CMD-046, CMD-047).

use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use ox_core::settings::{Placement, SourcePlacement};

use super::super::group::SettingsGroup;
use super::super::menu_preview::MenuPreview;
use super::super::pages::{Category, SettingsView};
use super::super::preview_card_size::SETTINGS_KEPT;
use super::super::preview_host::{PreviewHost, COLUMN_WIDTH};
use super::super::radio_cards::RadioCards;
use super::super::row::SettingRow;
use super::{choices_of, switch_of, RowChoices, SettingsTest};
use crate::settings_page::windows_mode::PURE_WINDOWS_MODE;
use crate::test_support::harness::{descendants, settle, wait_for, wait_until};
use crate::test_support::pointer::{screen_point, Button, Pointer};

/// The row of the command `title` that the menu style chosen offers.
pub(super) fn command_row(settings: &SettingsTest, title: &str) -> SettingRow {
    settings
        .page
        .category_section(Category::MenusAndShortcuts)
        .rows()
        .into_iter()
        .rfind(|row| row.text().title == title && row.get_visible())
        .unwrap_or_else(|| panic!("the page lists {title}"))
}

/// The group headed `title`.
pub(super) fn group(settings: &SettingsTest, title: &str) -> SettingsGroup {
    settings
        .page
        .category_section(Category::MenusAndShortcuts)
        .groups()
        .into_iter()
        .find(|group| group.heading_text().starts_with(title))
        .unwrap_or_else(|| panic!("the page has the group {title}"))
}

/// "Reset group" of the group headed `title`.
fn reset_of(settings: &SettingsTest, title: &str) -> gtk::Button {
    descendants::<gtk::Button>(&group(settings, title))
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Reset group"))
        .expect("the group has a Reset group")
}

/// Menus & shortcuts shown, and the widget that places its preview.
pub(super) fn shown_host(settings: &SettingsTest) -> PreviewHost {
    settings
        .page
        .show_view(SettingsView::Category(Category::MenusAndShortcuts));
    let host = descendants::<PreviewHost>(&settings.page).into_iter().next();
    let host = host.expect("the page has its preview");
    wait_until("the page to be laid out", || host.width() > 0);
    host
}

/// Makes the window `width` by 900 pixels, narrower than it opens too.
pub(super) fn resize(settings: &SettingsTest, width: i32) {
    resize_to(settings, width, 900);
}

/// Makes the window `width` by `height` pixels.
pub(super) fn resize_to(settings: &SettingsTest, width: i32, height: i32) {
    let window = &settings.test.window;
    window.set_size_request(480, 470);
    // The window's frame takes 8 pixels.
    window.set_default_size(width + 8, height + 8);
    wait_until("the window's size", || {
        window.width() == width && (window.height() - height).abs() <= 8
    });
    settle();
}

/// Shows the preview's short Empty space menu, whose card fits whole in a
/// window that fits a 1000 px tall test screen.
fn show_the_short_menu(preview: &MenuPreview) {
    descendants::<RadioCards>(&preview.body)
        .remove(0)
        .segment_labelled("Empty space")
        .set_active(true);
    settle();
}

/// The commands the preview draws.
fn drawn_rows(preview: &MenuPreview) -> Vec<String> {
    descendants::<gtk::ListBoxRow>(&preview.picture())
        .iter()
        .filter_map(crate::window::menu_popover_row_label)
        .collect()
}

/// Where `widget` is in `host`: its left, top, width and height.
fn place_in(host: &impl IsA<gtk::Widget>, widget: &impl IsA<gtk::Widget>) -> (f32, f32, f32, f32) {
    let bounds = widget.compute_bounds(host).expect("laid out on the page");
    (bounds.x(), bounds.y(), bounds.width(), bounds.height())
}

/// A command and a source whose defaults differ between the styles
/// (Duplicate: Hidden in Compact actions, in the menu elsewhere; the
/// app's commands: Mixed in Compact actions, a Submenu in All commands)
/// turned away from their default and back in each style leave no choice
/// and the settings file as it was; a choice made in one style counts in
/// the others, and goes when the default is chosen there.
///
/// parity: CMD-047
#[gtk::test]
fn a_choice_turned_back_in_any_style_is_forgotten_and_counts_in_every_style() {
    use crate::window::MenuArrangement;
    let settings = SettingsTest::open();
    let file = settings
        .test
        .settings_directory()
        .join(ox_core::settings::Settings::FILE_NAME);
    let saved = || std::fs::read_to_string(&file).unwrap_or_default();
    let style = choices_of(&settings.row("Right-click menu"));
    let duplicate = || command_row(&settings, "Duplicate");
    let source = || choices_of(&command_row(&settings, "OpenXplorer's own commands"));
    let menu = || settings.saved_preferences().menu;
    // The file holds the style before the page hears of it, and only
    // then does the page show that style's rows.
    let choose_style = |label: &str, arrangement: MenuArrangement| {
        style.choose_labelled(label);
        wait_until(label, || {
            MenuArrangement::chosen(&settings.saved_preferences()) == arrangement
        });
        wait_until("the page to hear of it", || {
            settings.page.imp().pending_saves.get() == 0
        });
    };
    // The file exists once a style was chosen.
    choose_style("All commands", MenuArrangement::AllCommands);
    for (label, arrangement) in [
        ("Windows 10", MenuArrangement::Classic),
        ("Windows 11", MenuArrangement::Compact),
        ("All commands", MenuArrangement::AllCommands),
    ] {
        choose_style(label, arrangement);
        let before = saved();
        if arrangement == MenuArrangement::Classic {
            let switch = switch_of(&duplicate());
            let shown = switch.is_active();
            switch.set_active(!shown);
            wait_until("Duplicate's choice", || {
                menu().placements.contains_key("duplicate")
            });
            switch_of(&duplicate()).set_active(shown);
        } else {
            let choices = choices_of(&duplicate());
            let shown = choices.chosen_label();
            let other = if shown == "Hidden" { "Submenu" } else { "Hidden" };
            choices.choose_labelled(other);
            wait_until("Duplicate's choice", || {
                menu().placements.contains_key("duplicate")
            });
            choices_of(&duplicate()).choose_labelled(&shown);
            let shown = source().chosen_label();
            let other = if shown == "Section" { "Submenu" } else { "Section" };
            wait_until(&format!("Duplicate turned back in {label}"), || saved() == before);
            source().choose_labelled(other);
            wait_until("the source's choice", || {
                menu().sources.contains_key("openxplorer")
            });
            source().choose_labelled(&shown);
        }
        wait_until(&format!("{label}'s settings as before"), || saved() == before);
        assert!(
            menu().placements.is_empty() && menu().sources.is_empty(),
            "{label}"
        );
    }

    // Chosen in All commands, where it is not the default, it counts in
    // Compact actions and the classic menu too.
    choices_of(&duplicate()).choose_labelled("Menu");
    source().choose_labelled("Section");
    wait_until("both choices", || {
        menu().placements.contains_key("duplicate") && menu().sources.contains_key("openxplorer")
    });
    choose_style("Windows 11", MenuArrangement::Compact);
    assert_eq!(choices_of(&duplicate()).chosen_label(), "Menu");
    assert_eq!(source().chosen_label(), "Section");
    choose_style("Windows 10", MenuArrangement::Classic);
    assert!(switch_of(&duplicate()).is_active(), "in the classic menu");
    // Its default chosen in Compact actions, it goes everywhere.
    choose_style("Windows 11", MenuArrangement::Compact);
    choices_of(&duplicate()).choose_labelled("Hidden");
    wait_until("Duplicate's choice to go", || {
        !menu().placements.contains_key("duplicate")
    });
    choose_style("All commands", MenuArrangement::AllCommands);
    assert_ne!(choices_of(&duplicate()).chosen_label(), "Hidden");
}

/// Settings › Menus & shortcuts › Customize the right-click menu: each
/// command's choice is saved by its key and read back after a restart,
/// choosing where it goes by default forgets it, a source's choice is
/// saved, and Reset group forgets its commands' choices only.
///
/// parity: CMD-047
#[gtk::test]
fn the_customize_list_saves_each_choice_and_resets_it() {
    let settings = SettingsTest::open();
    let row = |title: &str| command_row(&settings, title);
    let placement = |key: &str| settings.saved_preferences().menu.placements.get(key).copied();

    // Compact actions leaves Duplicate behind Show more options.
    assert_eq!(choices_of(&row("Duplicate")).chosen_label(), "Hidden");
    assert!(!row("Duplicate").is_changed());
    assert!(!reset_of(&settings, "OpenXplorer's own commands").is_sensitive());
    choices_of(&row("Duplicate")).choose_labelled("Menu");
    wait_until("Duplicate to be in the menu", || {
        placement("duplicate") == Some(Placement::Menu)
    });
    wait_until("the row to say so", || row("Duplicate").is_changed());
    // There, Send to is Windows' own switch.
    switch_of(&row("Send to")).set_active(true);
    wait_until("Windows' Send to switch", || {
        settings.saved_preferences().menu.send_to
    });
    assert_eq!(placement("sendTo"), None, "one store: Windows' switch");
    switch_of(&row("Cut")).set_active(false);
    wait_until("Cut to be hidden", || placement("cut") == Some(Placement::Hidden));
    switch_of(&row("Cut")).set_active(true);
    wait_until("Cut's choice to be forgotten", || placement("cut").is_none());
    choices_of(&row("Service actions")).choose_labelled("Section");
    wait_until("the service actions to have their section", || {
        settings.saved_preferences().menu.sources.get("services") == Some(&SourcePlacement::Section)
    });
    // Read again from the file, as after a restart.
    settings.test.context.reload_settings();
    settings.page.show_current_preferences();
    assert_eq!(choices_of(&row("Duplicate")).chosen_label(), "Menu");
    assert!(switch_of(&row("Send to")).is_active());

    // The classic menu is flat: every command is a switch, and the
    // sources' rows are hidden.
    let sources = group(&settings, "Where each source goes");
    assert!(sources.get_visible());
    let style = choices_of(&settings.row("Right-click menu"));
    style.choose_labelled("Windows 10");
    wait_until("the classic rows", || !sources.get_visible());
    switch_of(&row("Duplicate"));
    style.choose_labelled("Windows 11");
    wait_until("the compact rows", || sources.get_visible());
    assert_eq!(choices_of(&row("Duplicate")).options().len(), 3);

    switch_of(&row("Cut")).set_active(false);
    wait_until("Cut to be hidden again", || {
        placement("cut") == Some(Placement::Hidden)
    });
    reset_of(&settings, "OpenXplorer's own commands").emit_clicked();
    wait_until("Duplicate's choice to be forgotten", || {
        placement("duplicate").is_none()
    });
    let saved = settings.saved_preferences().menu;
    assert_eq!(
        saved.sources.get("services"),
        Some(&SourcePlacement::Section),
        "another group's choice stays"
    );
    assert!(saved.send_to, "another group's switch stays");
    assert_eq!(
        saved.placements.get("cut"),
        Some(&Placement::Hidden),
        "another group's command stays hidden"
    );
    reset_of(&settings, "File actions").emit_clicked();
    wait_until("Windows' switch to be off again", || {
        !settings.saved_preferences().menu.send_to
    });
}

/// The list's own search and its filter show the commands they find,
/// with their groups, and say so when none is found; the settings search
/// looks through every command all the same.
///
/// parity: CMD-047
#[gtk::test]
fn the_customize_list_has_its_own_search_and_filter() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let search = descendants::<gtk::SearchEntry>(&host)
        .into_iter()
        .next()
        .expect("the list has a search");
    let shown = |title: &str| {
        let section = settings.page.category_section(Category::MenusAndShortcuts);
        let mut rows = section.rows().into_iter();
        rows.any(|row| row.text().title == title && row.get_visible() && row.is_drawable())
    };
    wait_until("the rows to be drawn", || shown("Duplicate"));

    search.set_text("duplic");
    assert!(shown("Duplicate"));
    assert!(!shown("Cut"));
    assert!(!group(&settings, "Primary actions").is_visible());
    search.set_text("zzz");
    assert!(!shown("Duplicate"));
    let says_so = descendants::<gtk::Label>(&host).into_iter().any(|label| {
        label.is_drawable() && label.text().starts_with("No command matches \u{201c}zzz\u{201d}")
    });
    assert!(says_so, "the list says that nothing matches");

    settings.page.search("duplicate");
    assert!(command_row(&settings, "Duplicate").get_visible());
    assert_eq!(search.text(), "", "the list's search gives way");
    settings.page.search("");

    let filter = descendants::<RadioCards>(&host)
        .into_iter()
        .find(|radios| radios.options() == ["All", "Files", "Folders"])
        .expect("the list has a filter");
    filter.choose_labelled("Folders");
    assert!(shown("Open in new tab"));
    filter.choose_labelled("Files");
    assert!(!shown("Open in new tab"), "only folders open in tabs");
}

/// The preview draws the menu the choices give, with its number of rows,
/// for the subject chosen; the picture is the menu's, not a list the
/// keyboard reaches.
///
/// parity: CMD-047
#[gtk::test]
fn the_right_click_menu_preview_follows_the_choices() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let count = || {
        descendants::<gtk::Label>(&preview.body)
            .into_iter()
            .map(|label| label.text().to_string())
            .find(|text| text.contains(" rows"))
            .expect("the preview counts its rows")
    };
    let drawn = || drawn_rows(&preview);
    assert_eq!(drawn().last().map(String::as_str), Some("Customize menu"));
    assert_eq!(count(), format!("{} rows and the icon row", drawn().len()));
    assert!(
        drawn().iter().any(|row| row == "Open in new tab"),
        "a folder first"
    );

    let subjects = descendants::<RadioCards>(&preview.body)
        .into_iter()
        .next()
        .expect("the preview has a switcher");
    assert_eq!(subjects.options(), ["File", "Folder", "Empty space", "Drive"]);
    subjects.choose_labelled("File");
    assert!(!drawn().iter().any(|row| row == "Open in new tab"));
    subjects.choose_labelled("Folder");

    switch_of(&command_row(&settings, "Open in new tab")).set_active(false);
    wait_until("the preview to leave it out", || {
        !drawn().iter().any(|row| row == "Open in new tab")
    });
    switch_of(&settings.row("Show more options")).set_active(false);
    wait_until("the preview to leave Show more options out", || {
        !drawn().iter().any(|row| row == "Show more options")
    });
    for row in descendants::<gtk::ListBoxRow>(&preview.picture()) {
        assert!(!row.can_focus() || !row.is_focusable() || !row.grab_focus());
    }
}

/// In All commands, each of Windows' per-app switches puts its app's
/// commands in the preview's menu, on, or in App extensions ›, off, as
/// a right-click lays them out (the preview's menu is built and laid out
/// by the same code); "Show app extensions submenu" off leaves the apps
/// switched off out, as in Compact actions. In the Windows 10 style,
/// which lists every app's commands, neither the per-app switches nor
/// the submenu switch is offered; Service actions keeps its row there.
///
/// parity: CMD-046, CMD-047
#[gtk::test]
fn all_commands_follows_each_per_app_switch_in_the_preview() {
    use crate::window::MenuArrangement;
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let style = choices_of(&settings.row("Right-click menu"));
    let row_titled = |title: &str| {
        settings
            .page
            .category_section(Category::MenusAndShortcuts)
            .rows()
            .into_iter()
            .find(|row| row.text().title == title)
            .unwrap_or_else(|| panic!("the page has the row {title}"))
    };
    let app_rows = [
        "Show app extensions submenu",
        "Open in Terminal",
        "Text and code editors",
        "Share with",
    ];
    let offered = || app_rows.map(|title| row_titled(title).get_visible());
    let choose_style = |label: &str, arrangement: MenuArrangement| {
        style.choose_labelled(label);
        wait_until(label, || {
            MenuArrangement::chosen(&settings.saved_preferences()) == arrangement
        });
        wait_until("the page to hear of it", || {
            settings.page.imp().pending_saves.get() == 0
        });
    };
    assert_eq!(offered(), [true; 4], "offered in Compact actions");
    choose_style("All commands", MenuArrangement::AllCommands);
    assert_eq!(offered(), [true; 4], "offered in All commands");
    let subjects = descendants::<RadioCards>(&preview.body)
        .into_iter()
        .next()
        .expect("the preview has a switcher");
    let submenu = switch_of(&row_titled("Show app extensions submenu"));
    for (title, subject, row) in [
        ("Text and code editors", "File", "Open in VSCodium"),
        ("Share with", "File", "Share with"),
        ("Open in Terminal", "Folder", "Open in Terminal"),
    ] {
        subjects.choose_labelled(subject);
        let switch = switch_of(&command_row(&settings, title));
        assert!(switch.is_active(), "{title} on by default");
        let key = crate::window::MenuCommand::ALL
            .into_iter()
            .find(|command| command.label() == title)
            .expect("a command")
            .key();
        // In the menu, in App extensions ›, or neither.
        let shows = || {
            let drawn = drawn_rows(&preview);
            (
                drawn.iter().any(|drawn| drawn == row),
                drawn.iter().any(|drawn| drawn == "App extensions"),
            )
        };
        for (on, submenu_on, expected) in [
            (false, true, (false, true)),
            (false, false, (false, false)),
            (true, false, (true, false)),
            (true, true, (true, false)),
        ] {
            switch.set_active(on);
            submenu.set_active(submenu_on);
            wait_until(title, || {
                let menu = settings.saved_preferences().menu;
                menu.app_in_main_menu(key) == on && menu.app_extensions_submenu == submenu_on
            });
            wait_until(&format!("{title} {on}, submenu {submenu_on}"), || {
                shows() == expected
            });
        }
    }
    choose_style("Windows 10", MenuArrangement::Classic);
    assert_eq!(offered(), [false; 4], "not offered in the classic menu");
    assert!(switch_of(&command_row(&settings, "Service actions")).is_visible());
    assert!(group(&settings, "App extensions").get_visible());
    choose_style("Windows 11", MenuArrangement::Compact);
    assert_eq!(offered(), [true; 4], "offered again");
}

/// At every width one preview shows, and only one: a column of its fixed
/// width while the settings keep enough room beside it, else the card
/// above them. No title of the page is cut, and nothing goes past the
/// page's edge.
///
/// parity: CMD-047
#[gtk::test]
fn one_preview_shows_at_every_width_and_no_title_is_cut() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    // Hidden once, the list of categories leaves the page room for two
    // columns on a small screen too.
    let shown = descendants::<gtk::Box>(&settings.page).into_iter();
    let mut lists = shown.filter(|part| part.has_css_class("settings-navigation"));
    let navigation = lists.next().expect("the page has the list of categories");
    let mut layouts = std::collections::HashSet::new();
    // A window opens no wider than the screen.
    let screen = gtk::gdk::Display::default().and_then(|display| display.monitors().item(0));
    let screen = screen.and_downcast::<gtk::gdk::Monitor>().expect("a screen");
    let widest = 1600.min(screen.geometry().width() - 8);
    // Every 80 pixels down from the widest, and the narrowest, 480,
    // whichever the screen's width.
    let widths = (481..=widest).rev().step_by(80).chain(std::iter::once(480));
    for (width, lists_categories) in std::iter::once((widest, false)).chain(widths.map(|width| (width, true)))
    {
        navigation.set_visible(lists_categories);
        resize(&settings, width);
        // A few frames: the page moves the preview once it has its width.
        wait_for(Duration::from_millis(80));
        let columns = host.is_in_columns();
        layouts.insert(columns);
        assert_eq!(preview.column.is_mapped(), columns, "{width}: the column");
        assert_eq!(preview.card.is_mapped(), !columns, "{width}: the card");
        let (settings_width, room) = if columns {
            let (x, _, column_width, _) = place_in(&host, &preview.column);
            #[expect(clippy::cast_precision_loss, reason = "a small constant")]
            let fixed = COLUMN_WIDTH as f32;
            assert!((column_width - fixed).abs() < 0.5, "{width}: {column_width}");
            assert!(x > column_width, "{width}: never half of the page, {x}");
            (x, x)
        } else {
            #[expect(clippy::cast_precision_loss, reason = "a window's width")]
            let page = host.width() as f32;
            (page, page)
        };
        for row in settings.page.category_section(Category::MenusAndShortcuts).rows() {
            if !row.is_mapped() {
                continue;
            }
            let title = row.title_label();
            assert!(!title.layout().is_ellipsized(), "{width}: {}", title.text());
            let (x, _, row_width, _) = place_in(&host, &row);
            assert!(
                x >= 0.0 && x + row_width <= settings_width.min(room) + 0.5,
                "{width}: {} ends at {} of {room}",
                title.text(),
                x + row_width
            );
        }
    }
    assert_eq!(layouts.len(), 2, "both layouts were seen");
}

/// In a narrow page the card is closed until its header, a button that
/// says whether it is, opens it; it stays at the top while the settings
/// scroll, open it leaves the settings at least 160 pixels, and a setting
/// the keyboard moves to never ends up under it.
///
/// parity: CMD-047
#[gtk::test]
fn the_narrow_preview_stays_at_the_top_while_the_settings_scroll() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize(&settings, 860);
    assert!(!preview.is_open());
    assert!(gtk::test_accessible_has_state(
        &preview.header,
        gtk::AccessibleState::Expanded
    ));
    assert!(place_in(&host, &preview.header).3 >= 52.0);
    wait_until("the card under the page's title", || {
        place_in(&host, &preview.card).1 > 0.0
    });
    let scroller = host.first_child().and_downcast::<gtk::ScrolledWindow>();
    let scroller = scroller.expect("the settings scroll");

    preview.header.emit_clicked();
    assert!(preview.is_open());
    let card_height = || place_in(&host, &preview.card).3;
    wait_until("the card to open", || card_height() > 100.0);
    #[expect(clippy::cast_precision_loss, reason = "a window's height")]
    let room = (host.height() - SETTINGS_KEPT) as f32;
    assert!(card_height() <= room + 1.0, "{} of {room}", card_height());
    let adjustment = scroller.vadjustment();
    adjustment.set_value(900.0);
    wait_until("the card to stay at the top", || {
        place_in(&host, &preview.card).1.abs() < 0.5
    });
    preview.header.emit_clicked();
    assert!(!preview.is_open());

    let cut = switch_of(&command_row(&settings, "Cut"));
    let cut_top = || place_in(&host, &cut).1;
    let card_bottom = || {
        let (_, top, _, height) = place_in(&host, &preview.card);
        top + height
    };
    switch_of(&command_row(&settings, "Copy")).grab_focus();
    wait_for(Duration::from_millis(300));
    adjustment.set_value(adjustment.value() + f64::from(cut_top()) - 4.0);
    wait_for(Duration::from_millis(300));
    assert!(cut_top() < card_bottom(), "Cut is under the card");
    cut.grab_focus();
    wait_until("the setting to come out from under the card", || {
        cut_top() >= card_bottom()
    });
}

/// The wheel over the card, which lies over the settings, scrolls them
/// while the card is closed, over its header, and once what the open card
/// shows is at its end; until then it scrolls the open card, which a low
/// window makes scroll.
///
/// parity: CMD-047
#[gtk::test]
fn the_wheel_over_the_card_scrolls_the_settings_too() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    // A window so low that the card scrolls, with its menu at half its
    // size: the lowest the window goes.
    resize_to(&settings, 860, 625);
    let scroller = host.first_child().and_downcast::<gtk::ScrolledWindow>();
    let page = scroller.expect("the settings scroll").vadjustment();
    let inside = preview.contents.vadjustment();
    wait_until("the card under the page's title", || {
        place_in(&host, &preview.card).1 > 0.0
    });
    let mut pointer = Pointer::connect();
    let (x, y) = screen_point(&mut pointer, &preview.header, (200.0, 20.0), (600, 700));
    pointer.move_to(x, y);
    settle();
    pointer.tap(Button::WheelDown);
    wait_until("the settings to scroll", || page.value() > 0.0);

    page.set_value(0.0);
    preview.set_open(true);
    wait_until("the open card to scroll", || {
        inside.upper() > inside.page_size() + 100.0
    });
    settle();
    pointer.tap(Button::WheelDown);
    wait_until("the settings to scroll under the header", || page.value() > 0.0);
    assert!(inside.value() < 0.5);

    page.set_value(0.0);
    settle();
    pointer.move_to(x, y + 120);
    settle();
    pointer.tap(Button::WheelDown);
    wait_until("the open card to scroll", || inside.value() > 0.0);
    assert!(page.value() < 0.5, "the settings stay");
    inside.set_value(inside.upper());
    settle();
    pointer.tap(Button::WheelDown);
    wait_until("the settings to go on scrolling", || page.value() > 0.0);
}

/// The preview keeps neither the window nor the page once the window has
/// closed.
///
/// parity: CMD-047
#[gtk::test]
fn a_closed_window_with_the_preview_is_freed() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings).downgrade();
    let page = settings.page.downgrade();
    let window = settings.test.window.downgrade();
    drop(settings);
    wait_until("the window to be freed", || window.upgrade().is_none());
    wait_until("the page to be freed", || page.upgrade().is_none());
    assert!(host.upgrade().is_none());
}

/// Pure Windows mode says at the top of the page that it holds the menu,
/// shows the choices paused at their default places, and leaves Windows'
/// own switches to the user.
///
/// parity: CMD-047, SET-020
#[gtk::test]
fn pure_windows_mode_pauses_the_choices_and_says_so() {
    let settings = SettingsTest::open();
    switch_of(&command_row(&settings, "Open in new tab")).set_active(false);
    wait_until("the choice to be saved", || {
        !settings.saved_preferences().menu.placements.is_empty()
    });
    let host = shown_host(&settings);
    let notice = || {
        let boxes = descendants::<gtk::Box>(&host).into_iter();
        let mut notices = boxes.filter(|part| part.has_css_class("settings-notice-card"));
        notices.next().expect("the page has the notice").is_mapped()
    };
    assert!(!notice());
    let offers_services = || {
        let rows = drawn_rows(host.preview());
        rows.iter().any(|row| row == "Service actions")
    };
    assert!(offers_services());

    switch_of(&settings.row(PURE_WINDOWS_MODE.title)).set_active(true);
    wait_until("the notice", notice);
    let open = command_row(&settings, "Open in new tab");
    assert!(switch_of(&open).is_active(), "its default place");
    assert!(!open.controls()[0].is_sensitive());
    assert!(!open.is_changed());
    assert_eq!(
        group(&settings, "Open and pin").pill_text().as_deref(),
        Some("As in Windows in Pure Windows mode")
    );
    assert!(!settings.row("Use my right-click menu changes").controls()[0].is_sensitive());
    assert!(switch_of(&command_row(&settings, "Send to")).is_sensitive());

    // Windows has no service actions: the menu offers none.
    let services = settings.row("Service actions");
    assert!(!services.controls()[0].is_sensitive(), "Configure…");
    assert_eq!(services.pill_text().as_deref(), Some("Off in Pure Windows mode"));
    assert!(!group(&settings, "Where each source goes").is_visible());
    wait_until("the preview to leave them out", || !offers_services());

    switch_of(&settings.row(PURE_WINDOWS_MODE.title)).set_active(false);
    wait_until("the choice to be back", || {
        !switch_of(&command_row(&settings, "Open in new tab")).is_active()
    });
    assert!(!notice());
    assert!(services.controls()[0].is_sensitive());
    assert_eq!(services.pill_text(), None);
    assert!(group(&settings, "Where each source goes").is_visible());
    wait_until("the preview to offer them again", offers_services);
}

/// The pointer on a row of the preview's menu shows the row's submenu at
/// the menu's left, once and for as long as the pointer rests there, also
/// where the submenu covers the row's end and on the submenu itself, and
/// takes it away once the pointer has left both. The picture takes no
/// keyboard. In the column and in the card.
///
/// parity: CMD-047
#[gtk::test]
fn hovering_the_preview_shows_a_submenu_that_stays_and_runs_nothing() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let submenus = || -> Vec<gtk::Popover> { descendants(&preview.picture()) };
    let mut pointer = Pointer::connect();
    for (width, in_columns) in [(1400, true), (860, false)] {
        resize(&settings, width);
        wait_until("the page to be laid out", || host.is_in_columns() == in_columns);
        preview.set_open(true);
        wait_until("the menu to show", || {
            let list = descendants::<gtk::ListBox>(&preview.picture()).into_iter().next();
            list.is_some_and(|list| list.is_mapped() && list.width() > 0)
        });
        settle();
        let list = descendants::<gtk::ListBox>(&preview.picture()).remove(0);
        let row = descendants::<gtk::Label>(&list)
            .into_iter()
            .find(|label| label.text() == "Send to")
            .and_then(|label| label.ancestor(gtk::ListBoxRow::static_type()))
            .expect("the menu has Send to");
        // The open card draws the whole menu, smaller where the window
        // is low; the column shows its lower rows once scrolled.
        let scroller = preview.body.ancestor(gtk::ScrolledWindow::static_type());
        let scroller = scroller.and_downcast::<gtk::ScrolledWindow>();
        let adjustment = scroller.expect("the preview scrolls").vadjustment();
        wait_until("the row to be in view", || {
            adjustment.set_value(300.0);
            (100.0..700.0).contains(&place_in(&host, &row).1)
        });
        settle();
        let middle = f64::from(row.height()) / 2.0;
        let probe = screen_point(&mut pointer, &list, (150.0, -20.0), (600, 500));
        assert_eq!(submenus().len(), 0);
        let sideways = list.ancestor(gtk::ScrolledWindow::static_type());
        let sideways = sideways.expect("a wide menu scrolls sideways");
        assert!(sideways.has_css_class("menu-preview-sideways"));
        assert!(!sideways.can_focus(), "the picture is no Tab stop");
        let (left, y) = screen_point(&mut pointer, &row, (0.0, middle), probe);
        for x in [2, 12, 60].map(|x| left + x) {
            pointer.move_to(x, y);
            wait_until("the submenu to open", || !submenus().is_empty());
            let submenu = submenus().remove(0);
            assert_eq!(submenu.position(), gtk::PositionType::Left);
            assert!(!list.child_focus(gtk::DirectionType::TabForward));
            stays(&submenu, &submenus);

            // Its first item is level with the row, left of the menu.
            pointer.glide((x, y), (left - 40, y), 4);
            stays(&submenu, &submenus);
            pointer.move_to(probe.0, probe.1);
            wait_until("the submenu to go", || submenus().is_empty());
        }
        preview.set_open(false);
    }
}

/// A command's three places stand at the right of its name beside the
/// preview's column in a 1280 px window, as on the mockup, and under it in
/// the narrowest one.
///
/// parity: CMD-047
#[gtk::test]
fn a_commands_places_stand_beside_its_name_in_a_wide_window() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let row = command_row(&settings, "Duplicate");
    let places = descendants::<RadioCards>(&row).remove(0);
    let name = row.title_label();
    for (width, beside) in [(1280, true), (670, false)] {
        resize(&settings, width);
        wait_until("the page to be laid out", || host.is_in_columns() == beside);
        wait_until(
            &format!("the places beside the name at {width}: {beside}"),
            || {
                let (_, name_top, _, name_height) = place_in(&row, &name);
                (place_in(&row, &places).1 < name_top + name_height) == beside
            },
        );
    }
    // A source's name has no tag under it, and stays on one line over its
    // longer choices instead of three lines beside them.
    let source = command_row(&settings, "OpenXplorer's own commands");
    resize(&settings, 1024);
    wait_until("the source's name on one line", || {
        source.title_label().layout().line_count() == 1
    });
}

/// Tab goes from the setting before the preview to what it is shown for
/// and on past the picture, which takes no keyboard, and Shift+Tab goes
/// back. In the column and in the open card.
///
/// parity: CMD-047
#[gtk::test]
fn tab_passes_the_preview_both_ways() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let window = &settings.test.window;
    let switcher = descendants::<RadioCards>(&preview.body).remove(0);
    let picture = descendants::<gtk::ListBox>(&preview.picture()).remove(0);
    let mut pointer = Pointer::connect();
    for (width, in_columns) in [(1300, true), (860, false)] {
        resize(&settings, width);
        wait_until("the page to be laid out", || host.is_in_columns() == in_columns);
        preview.set_open(true);
        settle();
        // The keyboard follows the pointer on the private display.
        let (x, y) = screen_point(&mut pointer, window, (4.0, 4.0), (600, 500));
        pointer.move_to(x, y);
        let focus = || GtkWindowExt::focus(window).expect("something has the keyboard");
        let is_in_switcher = || focus().is_ancestor(&switcher);
        assert!(switcher.child_focus(gtk::DirectionType::TabForward));
        for backwards in [false, true] {
            wait_until("the keyboard on the switcher", is_in_switcher);
            if backwards {
                pointer.hold_key(gtk::gdk::Key::Shift_L);
            }
            pointer.tap_key(gtk::gdk::Key::Tab);
            wait_until("Tab to leave the switcher", || !is_in_switcher());
            let picture_has_it = focus().is_ancestor(&picture);
            if backwards {
                pointer.let_go_key(gtk::gdk::Key::Shift_L);
                pointer.tap_key(gtk::gdk::Key::Tab);
            } else {
                pointer.hold_key(gtk::gdk::Key::Shift_L);
                pointer.tap_key(gtk::gdk::Key::Tab);
                pointer.let_go_key(gtk::gdk::Key::Shift_L);
            }
            assert!(!picture_has_it, "{width}: the picture takes no keyboard");
            wait_until("the keyboard back on the switcher", is_in_switcher);
        }
    }
}

/// The submenu shown stays the one shown, opened once, while the pointer
/// rests.
fn stays(submenu: &gtk::Popover, submenus: &impl Fn() -> Vec<gtk::Popover>) {
    for _ in 0..30 {
        wait_for(Duration::from_millis(10));
        assert_eq!(
            submenus(),
            std::slice::from_ref(submenu),
            "it neither closes nor opens again"
        );
        assert!(submenu.is_mapped());
    }
}

/// A switch clicked while the page redraws for the change before it still
/// turns: GTK slides a clicked switch before it turns, and setting its
/// value, the same one too, ends the slide.
///
/// parity: CMD-047
#[gtk::test]
fn a_switch_clicked_while_the_page_redraws_still_turns() {
    let settings = SettingsTest::open();
    shown_host(&settings);
    let cut = switch_of(&command_row(&settings, "Cut"));
    cut.emit_activate();
    assert!(cut.is_active(), "it slides first");
    settings.page.show_current_preferences();
    wait_until("Cut to be hidden", || {
        settings.saved_preferences().menu.placements.get("cut") == Some(&Placement::Hidden)
    });
}

/// Two commands hidden one right after the other are both kept, though the
/// second is chosen while the first is still being saved.
///
/// parity: CMD-047
#[gtk::test]
fn choices_made_in_quick_succession_are_all_kept() {
    let settings = SettingsTest::open();
    for title in ["Cut", "Copy", "Rename"] {
        switch_of(&command_row(&settings, title)).set_active(false);
    }
    let hidden = || settings.saved_preferences().menu.placements;
    wait_until("the three to be hidden", || {
        ["cut", "copy", "rename"]
            .iter()
            .all(|key| hidden().get(*key) == Some(&Placement::Hidden))
    });
}

/// While a sync client is connected, "Cloud storage" lists its commands,
/// its own row named as it names itself, and "Where each source goes" has
/// a row for it, whose choice is saved under its name and drawn by the
/// preview; with no client connected neither shows and the choice stays
/// saved. Additional options has Windows' cloud switch, which the settings
/// search finds by Windows' words (CMD-048).
///
/// parity: CMD-048
#[gtk::test]
fn a_connected_sync_client_gets_its_rows_and_its_part_in_the_preview() {
    use crate::cloud_sync::fake_client::{FakeClient, MenuScript};
    use crate::cloud_sync::{connect, use_runtime_dir_for_tests};

    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let cloud = group(&settings, "Cloud storage");
    let sources = group(&settings, "Where each source goes");
    assert!(!cloud.is_visible(), "no client, no group");
    let source_rows = || sources.rows().into_iter().filter(WidgetExt::get_visible).count();
    assert_eq!(source_rows(), 2);
    assert!(!drawn_rows(&preview)
        .iter()
        .any(|row| row.starts_with("ExampleCloud")));

    let runtime = tempfile::tempdir().expect("a runtime folder");
    let synced = tempfile::tempdir().expect("a synced folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let client = FakeClient::start_with_menu(
        runtime.path(),
        "ExampleCloud",
        vec![synced.path().to_path_buf()],
        |_| None,
        MenuScript {
            protocol: Some("1.1"),
            strings: vec!["STRING:CONTEXT_MENU_TITLE:ExampleCloud".to_owned()],
            ..MenuScript::default()
        },
    );
    connect(std::slice::from_ref(&client.socket));
    wait_until("the client's group", || cloud.is_visible());
    let client_row = command_row(&settings, "Sync client");
    assert_eq!(client_row.title_label().text(), "ExampleCloud");
    assert_eq!(
        cloud
            .rows()
            .iter()
            .filter(|row| row.get_visible())
            .map(|row| row.title_label().text().to_string())
            .collect::<Vec<_>>(),
        ["ExampleCloud", "Always keep on this device", "Free up space"]
    );
    wait_until("the client's source row", || source_rows() == 3);
    let row = sources.rows().into_iter().next().expect("a row");
    assert_eq!(row.title_label().text(), "ExampleCloud", "first, as in the menus");
    // Compact actions mixes its commands in with Windows' by default.
    let choices = choices_of(&row);
    assert_eq!(choices.chosen_label(), choices.options()[2]);
    let subjects = descendants::<RadioCards>(&preview.body)
        .into_iter()
        .next()
        .expect("the preview has a switcher");
    subjects.choose_labelled("File");
    // Mixed in: its submenu is in App extensions ›, as Windows 11 has it.
    wait_until("the preview to draw its commands", || {
        let drawn = drawn_rows(&preview);
        drawn.iter().any(|row| row == "Free up space") && drawn.iter().any(|row| row == "App extensions")
    });
    let RowChoices::Segments(segments) = choices else {
        panic!("a source's choices are segments");
    };
    segments.set_selected(1);
    wait_until("the preview to draw its section", || {
        drawn_rows(&preview)
            .iter()
            .any(|row| row.starts_with("ExampleCloud"))
    });
    segments.set_selected(0);
    wait_until("the client's choice to be saved", || {
        settings.saved_preferences().menu.sources.get("cloudExampleCloud") == Some(&SourcePlacement::Submenu)
    });
    wait_until("the preview to put its commands in its submenu", || {
        !drawn_rows(&preview).iter().any(|row| row == "Free up space")
    });

    // Windows' switch, under Windows' words.
    let switch_row = settings.row("Keep cloud storage actions in their own section");
    assert!(switch_row.is_visible());
    settings.page.imp().search_entry.set_text("cloud storage actions");
    wait_until("the search to find Windows' switch", || switch_row.is_visible());
    settings.page.imp().search_entry.set_text("");

    client.quit();
    wait_until("the client's rows to go", || {
        !cloud.is_visible() && source_rows() == 2
    });
    assert!(!drawn_rows(&preview)
        .iter()
        .any(|row| row.starts_with("ExampleCloud")));
    assert_eq!(
        settings.saved_preferences().menu.sources.get("cloudExampleCloud"),
        Some(&SourcePlacement::Submenu),
        "the choice stays"
    );
    use_runtime_dir_for_tests(None);
}

/// A sync client that never answered a menu, as before any right-click
/// in its folder, is asked once for its menu when Menus & shortcuts is
/// first shown, and the preview draws its answer: its row with its arrow
/// in a submenu, its commands as rows in the menu. Before, its row stayed
/// a grayed "<client>…" in both places. Showing the page again, or
/// choosing again, asks nothing more.
///
/// parity: CMD-048
#[gtk::test]
fn a_client_is_asked_once_for_its_menu_so_the_preview_draws_each_place() {
    use crate::cloud_sync::fake_client::{FakeClient, MenuReply, MenuScript};
    use crate::cloud_sync::{connect, connected_clients, use_runtime_dir_for_tests};
    use ox_core::settings::{MenuUpdate, PreferencesUpdate};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let runtime = tempfile::tempdir().expect("a runtime folder");
    let synced = tempfile::tempdir().expect("a synced folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asked);
    let client = FakeClient::start_with_menu(
        runtime.path(),
        "ExampleCloud",
        vec![synced.path().to_path_buf()],
        |_| None,
        MenuScript {
            protocol: Some("1.1"),
            strings: vec!["STRING:CONTEXT_MENU_TITLE:ExampleCloud".to_owned()],
            menu: MenuReply::Items(Box::new(move |_: &[&str]| {
                counted.fetch_add(1, Ordering::SeqCst);
                vec![
                    "MENU_ITEM:SHARE::Share options".to_owned(),
                    "MENU_ITEM:COPY_PRIVATE_LINK::Copy internal link".to_owned(),
                ]
            })),
            ..MenuScript::default()
        },
    );
    connect(std::slice::from_ref(&client.socket));
    wait_until("the client", || {
        connected_clients()
            .first()
            .is_some_and(|client| client.title == "ExampleCloud" && client.last_items.is_none())
    });

    let settings = SettingsTest::open();
    let key = crate::window::cloud_key("ExampleCloud");
    settings.test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            all_commands: Some(true),
            sources: Some([(key.clone(), SourcePlacement::Section)].into_iter().collect()),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    wait_until("the settings", || {
        settings.saved_preferences().menu.sources.get(&key) == Some(&SourcePlacement::Section)
    });
    wait_for(Duration::from_millis(300));
    assert_eq!(asked.load(Ordering::SeqCst), 0, "not before the page shows");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let subjects = descendants::<RadioCards>(&preview.body)
        .into_iter()
        .next()
        .expect("the preview has a switcher");
    subjects.choose_labelled("File");
    // Submenu, its default: its row, with its arrow.
    let has_arrow = |label: &str| {
        descendants::<gtk::ListBoxRow>(&preview.picture())
            .into_iter()
            .find(|row| crate::window::menu_popover_row_label(row).as_deref() == Some(label))
            .is_some_and(|row| {
                descendants::<gtk::Image>(&row)
                    .iter()
                    .any(|image| image.has_css_class("submenu-arrow"))
            })
    };
    wait_until("the client's row with its arrow", || {
        has_arrow("ExampleCloud") && !drawn_rows(&preview).iter().any(|row| row == "Share options")
    });
    // Menu: its commands as rows.
    let client_row = group(&settings, "Cloud storage")
        .rows()
        .into_iter()
        .find(|row| row.get_visible() && row.title_label().text() == "ExampleCloud")
        .expect("the client's row");
    let choices = choices_of(&client_row);
    choices.choose_labelled("Menu");
    wait_until("its commands as rows", || {
        let drawn = drawn_rows(&preview);
        drawn.iter().any(|row| row == "Share options")
            && !drawn.iter().any(|row| row.starts_with("ExampleCloud"))
    });
    choices.choose_labelled("Submenu");
    wait_until("its row again", || has_arrow("ExampleCloud"));
    settings.page.show_view(SettingsView::Category(Category::General));
    settle();
    shown_host(&settings);
    wait_for(Duration::from_millis(300));
    assert_eq!(asked.load(Ordering::SeqCst), 1, "asked once");

    client.quit();
    use_runtime_dir_for_tests(None);
}

/// The drawn menu's left edge stays in line with the text above it at
/// every scale, and beside the preview's column the list's search, filter
/// and Reset all share one line.
///
/// parity: CMD-047
#[gtk::test]
fn the_menu_keeps_its_edge_and_the_list_its_toolbar_on_one_line() {
    use ox_core::settings::PreferencesUpdate;
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize_to(&settings, 1280, 900);
    wait_until("the column", || host.is_in_columns());
    let reset_all = descendants::<gtk::Button>(&settings.page)
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Reset all") && button.is_mapped())
        .expect("Reset all");
    let toolbar = reset_all.parent().expect("the toolbar");
    let search = descendants::<gtk::SearchEntry>(&toolbar).remove(0);
    let filter = descendants::<RadioCards>(&toolbar).remove(0);
    let middle = |widget: &gtk::Widget| {
        let bounds = widget.compute_bounds(&toolbar).expect("in the toolbar");
        bounds.y() + bounds.height() / 2.0
    };
    let line = middle(search.upcast_ref());
    for part in [filter.upcast_ref::<gtk::Widget>(), reset_all.upcast_ref()] {
        assert!(
            (middle(part) - line).abs() < 2.0,
            "one line: {} and {line}",
            middle(part)
        );
    }

    show_the_short_menu(&preview);
    resize_to(&settings, 670, 900);
    preview.set_open(true);
    settle();
    let switcher = descendants::<RadioCards>(&preview.body).remove(0);
    let menu = preview.picture().first_child().expect("the menu");
    let menu_height = menu.measure(gtk::Orientation::Vertical, -1).1;
    for percent in [100, 75, 50] {
        let own = (percent != 100).then(|| f64::from(menu_height * percent / 100));
        settings.page.save_preferences(PreferencesUpdate {
            menu_preview_height: Some(own),
            ..PreferencesUpdate::default()
        });
        wait_until("the menu's scale", || {
            (preview.menu_scale() - f64::from(percent) / 100.0).abs() < 0.02
        });
        settle();
        let text = switcher.compute_bounds(&host).expect("laid out").x();
        let edge = menu.compute_bounds(&host).expect("drawn").x();
        assert!(
            (edge - text).abs() < 1.0,
            "{percent} %: the menu at {edge}, the text at {text}"
        );
    }
}

/// The open card is as tall as its content, the whole menu at its own
/// size, in a window tall enough. Dragging its lower edge with the pointer
/// draws the menu smaller, live and in proportion, down to half its size;
/// the switcher keeps its size, the height is saved, the keys move the
/// edge, and a double-click draws the menu at its own size again.
///
/// parity: CMD-047
#[gtk::test]
fn the_cards_lower_edge_draws_the_menu_smaller() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    show_the_short_menu(&preview);
    resize_to(&settings, 860, 940);
    wait_until("the card under the page's title", || {
        place_in(&host, &preview.card).1 > 0.0
    });
    preview.header.emit_clicked();
    let edge = preview.edge().clone();
    wait_until("the card to open", || edge.is_mapped() && edge.height() > 0);
    settle();
    wait_until("the whole menu at its size", || {
        (preview.menu_scale() - 1.0).abs() < f64::EPSILON
    });
    let switcher = descendants::<RadioCards>(&preview.body).remove(0);
    let switcher_height = switcher.height();
    let card_height = || place_in(&host, &preview.card).3;
    let opened = card_height();
    // A quarter of the menu's height up: the menu at three quarters.
    let menu = preview.picture().first_child().expect("the menu");
    let drag = menu.measure(gtk::Orientation::Vertical, -1).1 / 4;

    let mut pointer = Pointer::connect();
    let (x, y) = screen_point(&mut pointer, &edge, (200.0, 3.0), (600, 700));
    pointer.move_to(x, y);
    settle();
    pointer.press(Button::Primary);
    pointer.glide((x, y), (x, y - drag), 10);
    settle();
    let dragged = preview.menu_scale();
    assert!(dragged < 0.8 && dragged > 0.7, "{dragged}");
    pointer.release(Button::Primary);
    wait_until("the menu's height to be saved", || {
        settings.saved_preferences().menu_preview_height.is_some()
    });
    assert!(
        (card_height() - (opened - f32::from(i16::try_from(drag).expect("small")))).abs() < 3.0,
        "{} after {opened}",
        card_height()
    );
    assert_eq!(switcher.height(), switcher_height, "the switcher keeps its size");

    // Never smaller than half, never larger than its own size.
    let (x, y) = screen_point(&mut pointer, &edge, (200.0, 3.0), (600, 700));
    pointer.move_to(x, y);
    pointer.press(Button::Primary);
    pointer.glide((x, y), (x, y - 900), 12);
    settle();
    pointer.release(Button::Primary);
    settle();
    assert!(
        (preview.menu_scale() - 0.5).abs() < 0.02,
        "{}",
        preview.menu_scale()
    );
    assert!(edge.grab_focus());
    pointer.tap_key(gtk::gdk::Key::Down);
    settle();
    assert!(preview.menu_scale() > 0.5, "Down makes it taller");

    let (x, y) = screen_point(&mut pointer, &edge, (200.0, 3.0), (600, 700));
    pointer.move_to(x, y);
    pointer.double_tap(Button::Primary);
    wait_until("the whole menu at its own size again", || {
        (preview.menu_scale() - 1.0).abs() < f64::EPSILON
    });
    wait_until("its own height to be saved", || {
        settings.saved_preferences().menu_preview_height.is_none()
    });
    assert!((card_height() - opened).abs() < 1.0);
}

/// The preview's File, Folder, Empty space and Drive, the style's
/// Windows 10, Windows 11 and All commands, and the list's All, Files and
/// Folders are segments, on one line in the column and in the card at
/// every width.
///
/// parity: CMD-047, SET-019
#[gtk::test]
fn the_preview_and_the_list_offer_segments_at_every_width() {
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let switcher = descendants::<RadioCards>(&preview.body).remove(0);
    assert_eq!(switcher.options(), ["File", "Folder", "Empty space", "Drive"]);
    let section = settings.page.category_section(Category::MenusAndShortcuts);
    let filter = descendants::<RadioCards>(&section)
        .into_iter()
        .find(|segments| segments.options() == ["All", "Files", "Folders"])
        .expect("the list's filter");
    let style = super::segments_of(&settings.row("Right-click menu"));
    assert_eq!(style.options(), ["Windows 10", "Windows 11", "All commands"]);
    for width in [1280, 960, 670] {
        resize(&settings, width);
        wait_for(Duration::from_millis(80));
        if !host.is_in_columns() {
            preview.set_open(true);
        }
        settle();
        for (name, segments) in [("preview", &switcher), ("filter", &filter), ("style", &style)] {
            assert!(!super::segments::is_drop_down(segments), "{name} at {width}");
            assert_eq!(segments.height(), 30, "{name} on one line at {width}");
        }
    }
}

/// The menu drawn smaller keeps every letter whole at any scale: it is
/// drawn as a picture made at its own size, never as text through a
/// fractional scale, whose capitals GTK cut by their top row (at 75 %
/// the icon row's "Cut", "Copy", "Paste" and "Rename"). At its own size
/// it is drawn as it is.
///
/// parity: CMD-047
#[gtk::test]
fn the_smaller_menu_keeps_its_letters_whole() {
    use gtk::subclass::prelude::{ObjectSubclassIsExt, WidgetImpl};
    use ox_core::settings::PreferencesUpdate;
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    show_the_short_menu(&preview);
    resize_to(&settings, 670, 900);
    preview.set_open(true);
    settle();
    let bin = preview
        .picture()
        .downcast::<crate::scaled_bin::ScaledBin>()
        .expect("drawn smaller");
    let menu = bin.first_child().expect("the menu");
    let menu_height = menu.measure(gtk::Orientation::Vertical, -1).1;
    for percent in [100, 95, 90, 85, 80, 75, 70, 65, 60, 55, 50] {
        let own = (percent != 100).then(|| f64::from(menu_height * percent / 100));
        settings.page.save_preferences(PreferencesUpdate {
            menu_preview_height: Some(own),
            ..PreferencesUpdate::default()
        });
        wait_until("the menu's scale", || {
            (preview.menu_scale() - f64::from(percent) / 100.0).abs() < 0.02
        });
        settle();
        let drawn = gtk::Snapshot::new();
        WidgetImpl::snapshot(bin.imp(), &drawn);
        let nodes = drawn
            .to_node()
            .map(|node| String::from_utf8_lossy(&node.serialize()).into_owned())
            .unwrap_or_default();
        if percent < 100 {
            assert!(
                !nodes.contains("text {") && nodes.contains("texture-scale"),
                "{percent} %: drawn as a picture, no text through the scale"
            );
        }
    }
}

/// A sync client with a name as long as a client may give (40
/// characters, of wide letters) is drawn in the preview's column with its
/// name cut to 20, so the whole Windows 10 menu shows there (CMD-048).
///
/// parity: CMD-048
#[gtk::test]
fn a_long_client_name_keeps_the_classic_preview_in_its_column() {
    use crate::cloud_sync::fake_client::{FakeClient, MenuScript};
    use crate::cloud_sync::{connect, use_runtime_dir_for_tests};

    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let runtime = tempfile::tempdir().expect("a runtime folder");
    let synced = tempfile::tempdir().expect("a synced folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    // Wide letters, as wide as a name can be drawn.
    let name = "WWWWWWWWW WWWWWWWWW WWWWWWWWW WWWWWWWWWW";
    let client = FakeClient::start_with_menu(
        runtime.path(),
        "ExampleCloud",
        vec![synced.path().to_path_buf()],
        |_| None,
        MenuScript {
            protocol: Some("1.1"),
            strings: vec![format!("STRING:CONTEXT_MENU_TITLE:{name}")],
            ..MenuScript::default()
        },
    );
    connect(std::slice::from_ref(&client.socket));
    wait_until("the client's group", || {
        group(&settings, "Cloud storage").is_visible()
    });
    choices_of(&settings.row("Right-click menu")).choose_labelled("Windows 10");
    resize(&settings, 1280);
    wait_until("the column", || host.is_in_columns());
    wait_until("the client's row", || {
        drawn_rows(&preview).iter().any(|row| row.starts_with("WWW"))
    });
    let row = drawn_rows(&preview)
        .into_iter()
        .find(|row| row.starts_with("WWW"))
        .expect("the client's row");
    assert_eq!(row.chars().count(), 20, "{row}");
    assert!(row.ends_with('\u{2026}'), "{row}");
    settle();
    // The picture, as wide as the column leaves it, cuts off what of the
    // menu does not fit.
    let picture = preview.picture();
    let menu = picture.first_child().expect("the menu");
    let (_, _, room, _) = place_in(&host, &picture);
    let (_, _, menu_width, _) = place_in(&host, &menu);
    assert!(menu_width <= room + 0.5, "the menu {menu_width} wide in {room}");
    use_runtime_dir_for_tests(None);
}

/// File actions lists Rotate image, tagged Files: off in Compact actions,
/// on in All commands and the classic menu; turned on in Compact actions,
/// its choice is saved under its key, and Reset group forgets it
/// (CMD-049).
///
/// parity: CMD-049
#[gtk::test]
fn rotate_image_is_a_file_action_off_in_compact_actions() {
    let settings = SettingsTest::open();
    let row = || command_row(&settings, "Rotate image");
    let placement = || {
        settings
            .saved_preferences()
            .menu
            .placements
            .get("rotateImage")
            .copied()
    };
    assert!(descendants::<gtk::Label>(&row())
        .iter()
        .any(|label| label.text() == "Files"));
    assert!(!switch_of(&row()).is_active(), "off in Compact actions");
    switch_of(&row()).set_active(true);
    wait_until("Rotate image to be in the menu", || {
        placement() == Some(Placement::Menu)
    });
    wait_until("the row to say so", || row().is_changed());
    reset_of(&settings, "File actions").emit_clicked();
    wait_until("the choice to be forgotten", || placement().is_none());
    let style = choices_of(&settings.row("Right-click menu"));
    for (name, label) in [("All commands", "All commands"), ("classic", "Windows 10")] {
        style.choose_labelled(label);
        wait_until("the style's rows", || switch_of(&row()).is_active());
        wait_until("the page to hear of it", || {
            settings.page.imp().pending_saves.get() == 0
        });
        assert!(!row().is_changed(), "{name}: on by default");
    }
}

/// The colour `image` is drawn in: that of its most opaque pixel.
fn ink_of(image: &gtk::Image) -> [u8; 3] {
    let snapshot = gtk::Snapshot::new();
    let (width, height) = (f64::from(image.width()), f64::from(image.height()));
    gtk::WidgetPaintable::new(Some(image)).snapshot(&snapshot, width, height);
    let node = snapshot.to_node().expect("the glyph draws something");
    let renderer = image.native().and_then(|native| native.renderer());
    let texture = renderer.expect("a shown window").render_texture(node, None);
    let mut downloader = gtk::gdk::TextureDownloader::new(&texture);
    downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
    let (bytes, _) = downloader.download_bytes();
    let (pixels, _) = bytes.as_chunks::<4>();
    let ink = pixels.iter().max_by_key(|pixel| pixel[3]).expect("pixels");
    [ink[0], ink[1], ink[2]]
}

/// Each command's glyph in the list has the colour its row of the preview
/// draws it in, in the dark and the light theme: "Always keep on this
/// device" and the sync client's cloud Windows' blue, the others the
/// text's colour.
///
/// parity: CMD-047, CMD-048
#[gtk::test]
fn the_lists_glyphs_have_the_colours_of_the_menus_rows() {
    use std::collections::BTreeMap;

    use crate::cloud_sync::fake_client::{FakeClient, MenuScript};
    use crate::cloud_sync::{connect, use_runtime_dir_for_tests};
    use crate::test_support::harness::{skin, ThemeGuard};
    use ox_core::settings::{MenuUpdate, PreferencesUpdate, Theme};

    let _theme = ThemeGuard::keep();
    let settings = SettingsTest::open();
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let runtime = tempfile::tempdir().expect("a runtime folder");
    let synced = tempfile::tempdir().expect("a synced folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let client = FakeClient::start_with_menu(
        runtime.path(),
        "ExampleCloud",
        vec![synced.path().to_path_buf()],
        |_| None,
        MenuScript {
            protocol: Some("1.1"),
            strings: vec!["STRING:CONTEXT_MENU_TITLE:ExampleCloud".to_owned()],
            ..MenuScript::default()
        },
    );
    connect(std::slice::from_ref(&client.socket));
    // Every command in the menu itself, but "Free up space": it keeps the
    // client's submenu, whose row is not grayed as one without an answer.
    let placements = crate::window::MenuCommand::ALL
        .into_iter()
        .filter(|command| !matches!(command.key(), "syncClient" | "freeUpSpace"))
        .map(|command| (command.key().to_owned(), Placement::Menu));
    settings.test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            all_commands: Some(true),
            placements: Some(placements.collect()),
            sources: Some([("cloudExampleCloud".to_owned(), SourcePlacement::Submenu)].into()),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    wait_until("the client's group", || {
        group(&settings, "Cloud storage").is_visible()
    });

    // The edges of a small glyph blend, give or take rounding.
    let is_same = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 8);
    let glyph_of = |row: &gtk::Widget| {
        descendants::<gtk::Image>(row)
            .into_iter()
            .find(|image| image.is_mapped() && !image.has_css_class("menu-mark"))
    };
    let subjects = descendants::<RadioCards>(&preview.body).remove(0);
    for theme in [Theme::Dark, Theme::Light] {
        skin().set_theme(theme);
        let mut compared = BTreeMap::new();
        for subject in ["File", "Folder", "Empty space"] {
            subjects.choose_labelled(subject);
            wait_for(Duration::from_millis(400));
            for drawn in descendants::<gtk::ListBoxRow>(&preview.picture()) {
                let Some(title) = crate::window::menu_popover_row_label(&drawn) else {
                    continue;
                };
                let listed = settings
                    .page
                    .category_section(Category::MenusAndShortcuts)
                    .rows()
                    .into_iter()
                    .find(|row| row.is_mapped() && row.title_label().text() == title);
                let glyphs = listed
                    .and_then(|row| glyph_of(row.upcast_ref()))
                    .zip(glyph_of(drawn.upcast_ref()));
                // A program's own icon in the menu has its own colours.
                let Some((listed, drawn)) = glyphs.filter(|(a, b)| a.icon_name() == b.icon_name()) else {
                    continue;
                };
                let inks = (ink_of(&listed), ink_of(&drawn));
                assert!(
                    is_same(inks.0, inks.1),
                    "{theme:?} {title}: {inks:?} in the list and the menu"
                );
                compared.insert(title, inks.0);
            }
        }
        let ink = |title: &str| {
            *compared
                .get(title)
                .unwrap_or_else(|| panic!("{title}: {compared:?}"))
        };
        let blue = ink("ExampleCloud");
        assert!(is_same(ink("Always keep on this device"), blue), "{compared:?}");
        assert!(!is_same(ink("Copy as path"), blue), "{compared:?}");
        assert!(compared.len() >= 15, "{compared:?}");
    }
    client.quit();
    use_runtime_dir_for_tests(None);
}
