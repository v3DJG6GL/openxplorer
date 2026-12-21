// SPDX-License-Identifier: AGPL-3.0-only
//! The right-click menu on Menus & shortcuts: its style cards, the list
//! that customizes it, and its preview, a column beside the settings or a
//! card above them (CMD-046, CMD-047).

use std::time::Duration;

use gtk::prelude::*;
use ox_core::settings::{Placement, SourcePlacement};

use super::super::group::SettingsGroup;
use super::super::menu_preview::MenuPreview;
use super::super::pages::{Category, SettingsView};
use super::super::preview_host::{PreviewHost, COLUMN_WIDTH};
use super::super::radio_cards::RadioCards;
use super::super::row::SettingRow;
use super::{choices_of, switch_of, SettingsTest};
use crate::settings_page::windows_mode::PURE_WINDOWS_MODE;
use crate::test_support::harness::{descendants, settle, wait_for, wait_until};

/// The row of the command `title` that the menu style chosen offers.
fn command_row(settings: &SettingsTest, title: &str) -> SettingRow {
    settings
        .page
        .category_section(Category::MenusAndShortcuts)
        .rows()
        .into_iter()
        .rfind(|row| row.text().title == title && row.get_visible())
        .unwrap_or_else(|| panic!("the page lists {title}"))
}

/// The group headed `title`.
fn group(settings: &SettingsTest, title: &str) -> SettingsGroup {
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
fn shown_host(settings: &SettingsTest) -> PreviewHost {
    settings
        .page
        .show_view(SettingsView::Category(Category::MenusAndShortcuts));
    let host = descendants::<PreviewHost>(&settings.page).into_iter().next();
    let host = host.expect("the page has its preview");
    wait_until("the page to be laid out", || host.width() > 0);
    host
}

/// Makes the window `width` by 900 pixels, narrower than it opens too.
fn resize(settings: &SettingsTest, width: i32) {
    let window = &settings.test.window;
    window.set_size_request(480, 470);
    // The window's frame takes 8 pixels.
    window.set_default_size(width + 8, 900);
    wait_until("the window's width", || window.width() == width);
    settle();
}

/// The commands the preview draws.
fn drawn_rows(preview: &MenuPreview) -> Vec<String> {
    descendants::<gtk::ListBoxRow>(&preview.body)
        .iter()
        .filter_map(crate::window::menu_popover_row_label)
        .collect()
}

/// Where `widget` is in `host`: its left, top, width and height.
fn place_in(host: &impl IsA<gtk::Widget>, widget: &impl IsA<gtk::Widget>) -> (f32, f32, f32, f32) {
    let bounds = widget.compute_bounds(host).expect("laid out on the page");
    (bounds.x(), bounds.y(), bounds.width(), bounds.height())
}

/// A choice that is one style's default is still kept for the others:
/// Duplicate "In the menu" in All commands, then "Hidden" in Compact
/// actions (its default there) stays hidden back in All commands.
///
/// parity: CMD-047
#[gtk::test]
fn a_choice_that_is_one_styles_default_is_kept_for_the_others() {
    use ox_core::settings::Placement;
    let settings = SettingsTest::open();
    let style = choices_of(&settings.row("Right-click menu"));
    let duplicate = || choices_of(&command_row(&settings, "Duplicate"));
    let placement = || {
        settings
            .saved_preferences()
            .menu
            .placements
            .get("duplicate")
            .copied()
    };

    style.choose_labelled("Windows 11 · All commands");
    wait_until("All commands", || settings.saved_preferences().menu.all_commands);
    duplicate().choose_labelled("In the menu");
    wait_until("Duplicate in the menu", || placement() == Some(Placement::Menu));
    style.choose_labelled("Windows 11 · Compact actions (default)");
    wait_until("Compact actions", || {
        !settings.saved_preferences().menu.all_commands
    });
    duplicate().choose_labelled("Hidden");
    wait_until("Duplicate hidden", || placement() == Some(Placement::Hidden));
    style.choose_labelled("Windows 11 · All commands");
    wait_until("All commands again", || {
        settings.saved_preferences().menu.all_commands
    });
    assert_eq!(duplicate().chosen_label(), "Hidden");
    let saved = settings.saved_preferences();
    let layout = crate::window::RightClickLayout::from_preferences(
        &saved,
        crate::window::MenuArrangement::AllCommands,
    );
    assert_eq!(
        layout.placement(crate::window::MenuCommand::Duplicate, true),
        Placement::Hidden,
        "the All commands menu leaves it out"
    );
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
    choices_of(&row("Duplicate")).choose_labelled("In the menu");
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
    choices_of(&row("Service actions")).choose_labelled("In their own section");
    wait_until("the service actions to have their section", || {
        settings.saved_preferences().menu.sources.get("services") == Some(&SourcePlacement::Section)
    });
    // Read again from the file, as after a restart.
    settings.test.context.reload_settings();
    settings.page.show_current_preferences();
    assert_eq!(choices_of(&row("Duplicate")).chosen_label(), "In the menu");
    assert!(switch_of(&row("Send to")).is_active());

    // The classic menu is flat: every command is a switch, and the
    // sources' rows are hidden.
    let sources = group(&settings, "Where each source goes");
    assert!(sources.is_visible());
    let style = choices_of(&settings.row("Right-click menu"));
    style.choose_labelled("Windows 10 · Classic");
    wait_until("the classic rows", || !sources.is_visible());
    switch_of(&row("Duplicate"));
    style.choose_labelled("Windows 11 · Compact actions (default)");
    wait_until("the compact rows", || sources.is_visible());
    assert_eq!(choices_of(&row("Duplicate")).options().len(), 3);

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
    for row in descendants::<gtk::ListBoxRow>(&preview.body) {
        assert!(!row.can_focus() || !row.is_focusable() || !row.grab_focus());
    }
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
    let widths = (480..=widest).rev().step_by(80);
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
/// scroll, open it takes half of the page at most, and a setting the
/// keyboard moves to never ends up under it.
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
    let half = host.height() as f32 / 2.0;
    assert!(card_height() <= half + 1.0, "{} of {half}", card_height());
    let adjustment = scroller.vadjustment();
    adjustment.set_value(900.0);
    wait_until("the card to stay at the top", || {
        place_in(&host, &preview.card).1.abs() < 0.5
    });
    preview.header.emit_clicked();
    assert!(!preview.is_open());

    let cut = switch_of(&command_row(&settings, "Cut"));
    cut.grab_focus();
    settle();
    let cut_top = || place_in(&host, &cut).1;
    adjustment.set_value(adjustment.value() + f64::from(cut_top()));
    settle();
    switch_of(&command_row(&settings, "Copy")).grab_focus();
    cut.grab_focus();
    wait_until("the setting to come out from under the card", || {
        let (_, card_top, _, card_height) = place_in(&host, &preview.card);
        cut_top() >= card_top + card_height
    });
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
/// the menu's left, and takes it away again; the picture takes no keyboard.
///
/// parity: CMD-047
#[gtk::test]
fn hovering_the_preview_shows_a_submenu_that_runs_nothing() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("Windows 11 · All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    preview.set_open(true);
    let submenus = || -> Vec<gtk::Popover> { descendants(&preview.body) };
    wait_until("the menu to be drawn", || {
        !descendants::<gtk::ListBox>(&preview.body).is_empty()
    });
    let list = descendants::<gtk::ListBox>(&preview.body).remove(0);
    let row = descendants::<gtk::Label>(&list)
        .into_iter()
        .find(|label| label.text() == "Send to")
        .and_then(|label| label.ancestor(gtk::ListBoxRow::static_type()))
        .expect("the menu has Send to");
    wait_until("the menu to be laid out", || place_in(&list, &row).1 > 0.0);
    let middle = place_in(&list, &row).1 + 4.0;
    let controllers = list.observe_controllers();
    let motion = (0..controllers.n_items())
        .find_map(|index| {
            controllers
                .item(index)
                .and_downcast::<gtk::EventControllerMotion>()
        })
        .expect("the rows follow the pointer");
    assert_eq!(submenus().len(), 0);

    motion.emit_by_name::<()>("motion", &[&20.0_f64, &f64::from(middle)]);
    assert_eq!(submenus().len(), 1);
    assert_eq!(submenus()[0].position(), gtk::PositionType::Left);
    assert!(!submenus()[0].can_target());
    assert!(!list.child_focus(gtk::DirectionType::TabForward));

    motion.emit_by_name::<()>("leave", &[]);
    assert_eq!(submenus().len(), 0);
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
