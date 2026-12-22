// SPDX-License-Identifier: AGPL-3.0-only
//! What the setting under the pointer or the keyboard places, highlighted
//! in the right-click menu's preview (CMD-047).

use std::time::Duration;

use gtk::prelude::*;
use ox_core::settings::{MenuUpdate, Placement, PreferencesUpdate};

use super::super::menu_preview::MenuPreview;
use super::super::radio_cards::RadioCards;
use super::right_click_menu::{command_row, group, resize, resize_to, shown_host};
use super::{choices_of, segments_of, switch_of, SettingsTest};
use crate::cloud_sync::fake_client::{FakeClient, MenuReply, MenuScript};
use crate::cloud_sync::{connect, connected_clients, use_runtime_dir_for_tests};
use crate::test_support::harness::{descendants, settle, wait_for, wait_until};
use crate::test_support::pointer::{screen_point, Button, Pointer};

/// What is highlighted in `drawn`, a menu's picture or its submenu: the
/// first text of each row and strip button, from the top.
fn highlighted(drawn: &impl IsA<gtk::Widget>) -> Vec<String> {
    descendants::<gtk::Widget>(drawn)
        .into_iter()
        .filter(|part| part.has_css_class("setting-highlight"))
        .map(|part| descendants::<gtk::Label>(&part).remove(0).text().to_string())
        .collect()
}

/// Waits until `labels` are what the preview highlights in its menu.
fn expect_highlighted(preview: &MenuPreview, labels: &[&str]) {
    wait_until(&format!("{labels:?} to be highlighted"), || {
        highlighted(&preview.picture()) == labels
    });
}

/// Scrolls the settings to `setting` and puts the pointer on its title, at
/// the point returned.
fn point_at(settings: &SettingsTest, pointer: &mut Pointer, setting: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let window = &settings.test.window;
    // Again while the page is still laid out, as with the card just opened.
    wait_until("the setting in view", || {
        settings.page.scroll_to(setting.upcast_ref());
        wait_for(Duration::from_millis(60));
        let top = setting.compute_point(window, &gtk::graphene::Point::zero());
        #[expect(clippy::cast_precision_loss, reason = "a window's height")]
        let height = window.height() as f32;
        top.is_some_and(|top| (0.0..height - 24.0).contains(&top.y()))
    });
    let (x, y) = screen_point(pointer, setting, (60.0, 12.0), (600, 500));
    pointer.move_to(x, y);
    settle();
    (x, y)
}

/// Puts the pointer on none of the settings.
fn point_at_nothing(settings: &SettingsTest, pointer: &mut Pointer) {
    let (x, y) = screen_point(pointer, &settings.test.window, (4.0, 4.0), (600, 500));
    pointer.move_to(x, y);
    settle();
}

/// The preview's submenus shown.
fn submenus(preview: &MenuPreview) -> Vec<gtk::Popover> {
    descendants(&preview.picture())
}

/// The pointer on a command's row highlights its row, its button of the
/// strip or the submenu it is in, which stays closed; on a group's
/// heading, all of the group's; on a source's row, all of the source's;
/// until it leaves. A hidden command and one of another kind of menu
/// highlight nothing, and the preview keeps its kind. In the column and in
/// the open card.
///
/// parity: CMD-047
#[gtk::test]
fn the_setting_under_the_pointer_is_highlighted_in_the_preview() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    let subjects = descendants::<RadioCards>(&preview.body).remove(0);
    let mut pointer = Pointer::connect();
    for (width, in_columns) in [(1400, true), (860, false)] {
        resize(&settings, width);
        wait_until("the page to be laid out", || host.is_in_columns() == in_columns);
        preview.set_open(true);
        wait_for(Duration::from_millis(100));
        for (title, labels) in [
            ("Open in new tab", &["Open in new tab"][..]),
            ("Rename", &["Rename"]),
            ("Duplicate", &["OpenXplorer"]),
            ("OpenXplorer's own commands", &["OpenXplorer"]),
            // A file's alone, and the preview shows a folder's menu.
            ("Extract here", &[]),
        ] {
            point_at(&settings, &mut pointer, &command_row(&settings, title));
            expect_highlighted(&preview, labels);
            assert!(submenus(&preview).is_empty(), "{title}: no submenu opens");
        }
        assert_eq!(subjects.selected(), 1, "still a folder's menu");
        subjects.choose_labelled("File");
        let app = command_row(&settings, "Share with");
        point_at(&settings, &mut pointer, &app);
        expect_highlighted(&preview, &["Share with"]);
        // Its switch off, the app is in the submenu.
        switch_of(&app).set_active(false);
        expect_highlighted(&preview, &["App extensions"]);
        let row = command_row(&settings, "Show app extensions submenu");
        point_at(&settings, &mut pointer, &row);
        expect_highlighted(&preview, &["App extensions"]);
        switch_of(&app).set_active(true);
        expect_highlighted(&preview, &[]);
        subjects.choose_labelled("Folder");

        let heading = group(&settings, "File actions").heading();
        point_at(&settings, &mut pointer, &heading);
        expect_highlighted(&preview, &["Copy as path", "Send to", "Create shortcut"]);
        point_at(
            &settings,
            &mut pointer,
            &group(&settings, "Primary actions").heading(),
        );
        expect_highlighted(&preview, &["Cut", "Copy", "Paste", "Rename", "Delete"]);
        point_at_nothing(&settings, &mut pointer);
        expect_highlighted(&preview, &[]);

        let hidden = command_row(&settings, "Copy as path");
        switch_of(&hidden).set_active(false);
        point_at(&settings, &mut pointer, &hidden);
        expect_highlighted(&preview, &[]);
        switch_of(&hidden).set_active(true);
        expect_highlighted(&preview, &["Copy as path"]);
        preview.set_open(false);
    }
}

/// Choosing where a command goes while the pointer stays on its row shows
/// it highlighted in its new place at once, and nothing once it is hidden.
/// A click takes the focus into the row, and its highlight still ends as
/// the pointer leaves.
///
/// parity: CMD-047
#[gtk::test]
fn a_command_moved_under_the_pointer_stays_highlighted() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize(&settings, 1400);
    let mut pointer = Pointer::connect();
    let row = command_row(&settings, "Duplicate");
    let from = point_at(&settings, &mut pointer, &row);
    expect_highlighted(&preview, &["OpenXplorer"]);
    for (place, labels) in [
        ("Menu", &["Duplicate"][..]),
        ("Hidden", &[]),
        ("Submenu", &["OpenXplorer"]),
    ] {
        let segment = segments_of(&row).segment_labelled(place);
        let (x, y) = screen_point(&mut pointer, &segment, (12.0, 12.0), from);
        pointer.move_to(x, y);
        pointer.tap(Button::Primary);
        expect_highlighted(&preview, labels);
    }
    // The service actions as rows of the menu.
    let group = group(&settings, "App extensions");
    let rows = group.rows().into_iter();
    let services = rows
        .filter(WidgetExt::get_visible)
        .find(|row| row.text().title == "Service actions")
        .expect("the service actions' row");
    point_at(&settings, &mut pointer, &services);
    expect_highlighted(&preview, &["Service actions"]);
    segments_of(&services).choose_labelled("Menu");
    expect_highlighted(&preview, &["Convert to PDF", "Configure service actions\u{2026}"]);
    point_at_nothing(&settings, &mut pointer);
    expect_highlighted(&preview, &[]);
}

/// The keyboard on a control highlights what its setting places, in the
/// submenu the user has open too; the pointer on another setting wins
/// while it is there.
///
/// parity: CMD-047
#[gtk::test]
fn the_keyboards_setting_is_highlighted_while_the_pointer_is_on_none() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize(&settings, 1400);
    let mut pointer = Pointer::connect();
    // The keyboard follows the pointer on the private display.
    point_at_nothing(&settings, &mut pointer);
    let before = segments_of(&command_row(&settings, "Show target"));
    before.segment_labelled("Submenu").grab_focus();
    settle();
    pointer.tap_key(gtk::gdk::Key::Tab);
    expect_highlighted(&preview, &["OpenXplorer"]);

    // The open submenu, which the pointer keeps open.
    let row = descendants::<gtk::ListBoxRow>(&preview.picture())
        .into_iter()
        .find(|row| row.has_css_class("setting-highlight"))
        .expect("the submenu's row");
    let (x, y) = screen_point(&mut pointer, &row, (40.0, 10.0), (600, 500));
    pointer.move_to(x, y);
    wait_until("the submenu to open", || !submenus(&preview).is_empty());
    assert_eq!(highlighted(&submenus(&preview)[0]), ["Duplicate"]);
    // Past New folder with selection, which one folder's menu has not.
    pointer.tap_key(gtk::gdk::Key::Tab);
    pointer.tap_key(gtk::gdk::Key::Tab);
    wait_until("the next setting's command in the submenu", || {
        submenus(&preview)
            .first()
            .is_some_and(|submenu| highlighted(submenu) == ["Calculate folder size"])
    });

    point_at(&settings, &mut pointer, &command_row(&settings, "Send to"));
    expect_highlighted(&preview, &["Send to"]);
    point_at_nothing(&settings, &mut pointer);
    expect_highlighted(&preview, &["OpenXplorer"]);
}

/// A highlighted row outside the preview's part in view is scrolled into
/// it, the settings staying where they are, and the pointer leaving
/// scrolls nothing.
///
/// parity: CMD-047
#[gtk::test]
fn a_highlighted_row_out_of_view_is_scrolled_to() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    // As low as the window gets.
    resize_to(&settings, 1400, 635);
    wait_until("the column", || host.is_in_columns());
    let shown = preview.column.vadjustment();
    let page = host.first_child().and_downcast::<gtk::ScrolledWindow>();
    let page = page.expect("the settings scroll").vadjustment();
    let mut pointer = Pointer::connect();
    let is_in_view = |label: &str| {
        let row = descendants::<gtk::ListBoxRow>(&preview.picture())
            .into_iter()
            .find(|row| crate::window::menu_popover_row_label(row).as_deref() == Some(label))
            .expect("the menu has the row");
        let bounds = row.compute_bounds(&preview.column).expect("laid out");
        #[expect(clippy::cast_precision_loss, reason = "a window's height")]
        let height = preview.column.height() as f32;
        bounds.y() >= 0.0 && bounds.y() + bounds.height() <= height
    };
    assert!(!is_in_view("OpenXplorer"));
    let row = command_row(&settings, "Duplicate");
    let from = point_at(&settings, &mut pointer, &row);
    let settings_at = page.value();
    wait_until("the submenu's row in view", || is_in_view("OpenXplorer"));
    assert!(shown.value() > 0.0);
    // Moved up into the menu, by the row's own segment.
    let segment = segments_of(&row).segment_labelled("Menu");
    let (x, y) = screen_point(&mut pointer, &segment, (12.0, 12.0), from);
    pointer.move_to(x, y);
    settle();
    shown.set_value(0.0);
    pointer.tap(Button::Primary);
    expect_highlighted(&preview, &["Duplicate"]);
    wait_until("its new row in view", || is_in_view("Duplicate"));
    #[expect(clippy::float_cmp, reason = "nothing set it")]
    let stayed = page.value() == settings_at;
    assert!(stayed, "the settings stay under the pointer");
    let scrolled = shown.value();
    point_at_nothing(&settings, &mut pointer);
    #[expect(clippy::float_cmp, reason = "nothing set it")]
    let stayed = shown.value() == scrolled;
    assert!(stayed, "nothing scrolls back");
}

/// The switches above and below the list highlight what they add or move:
/// the strip's buttons, also as rows, Show more options and Properties;
/// their group's heading, all of it. What the menu shown does not have
/// highlights nothing.
///
/// parity: CMD-047
#[gtk::test]
fn the_other_switches_highlight_what_they_add_or_move() {
    let settings = SettingsTest::open();
    let style = |label: &str| choices_of(&settings.row("Right-click menu")).choose_labelled(label);
    style("Windows 11");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize(&settings, 1400);
    let mut pointer = Pointer::connect();
    let mut expect = |title: &str, labels: &[&str]| {
        point_at(&settings, &mut pointer, &settings.row(title));
        expect_highlighted(&preview, labels);
    };
    let strip = ["Cut", "Copy", "Paste", "Rename", "Delete"];
    expect("Buttons in the right-click menu", &strip);
    expect("Service actions", &["Service actions"]);
    expect("Right-click menu", &[]);
    expect("Shift+F10 opens the classic menu", &[]);
    expect("Arrange primary actions inline", &strip);
    expect(
        "Move Properties to the bottom of the context menu",
        &["Properties"],
    );
    // No client is connected.
    expect("Keep cloud storage actions in their own section", &[]);
    let more = settings.row("Show more options");
    switch_of(&more).set_active(false);
    expect("Show more options", &[]);
    switch_of(&more).set_active(true);
    expect("Show more options", &["Show more options"]);
    // The buttons as rows are the strip's no more.
    switch_of(&settings.row("Arrange primary actions inline")).set_active(true);
    expect("Arrange primary actions inline", &strip);
    expect("Buttons in the right-click menu", &[]);
    style("All commands");
    expect("Show OpenXplorer's own commands in menus", &["OpenXplorer"]);
    expect("Show more options", &[]);
    style("Windows 11");
    let heading = group(&settings, "Additional options").heading();
    point_at(&settings, &mut pointer, &heading);
    let all = [&strip[..], &["Properties", "Show more options"]].concat();
    expect_highlighted(&preview, &all);
}

/// A connected client's source row highlights the client's rows, and the
/// heading of the sources all of theirs.
///
/// parity: CMD-047, CMD-048
#[gtk::test]
fn a_clients_source_and_the_sources_heading_are_highlighted() {
    let settings = SettingsTest::open();
    choices_of(&settings.row("Right-click menu")).choose_labelled("All commands");
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize(&settings, 1400);
    let client = Client::connect(MenuReply::Silent);
    let sources = group(&settings, "Where each source goes");
    let first = || sources.rows().remove(0);
    wait_until("the client's source row", || {
        first().title_label().text() == "ExampleCloud"
    });
    let mut pointer = Pointer::connect();
    point_at(&settings, &mut pointer, &first());
    expect_highlighted(&preview, &["ExampleCloud"]);
    let section = settings.row("Keep cloud storage actions in their own section");
    point_at(&settings, &mut pointer, &section);
    expect_highlighted(&preview, &["ExampleCloud"]);
    point_at(&settings, &mut pointer, &sources.heading());
    expect_highlighted(&preview, &["ExampleCloud", "Service actions", "OpenXplorer"]);
    client.quit();
}

/// A client that connects, answers its menu and quits while the keyboard
/// is on a setting of its commands: the highlight follows what the preview
/// draws of it each time. (Its groups that come move the setting away from
/// under a pointer.)
///
/// parity: CMD-047, CMD-048
#[gtk::test]
fn a_clients_rows_are_highlighted_as_they_come_and_go() {
    let settings = SettingsTest::open();
    settings.test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            all_commands: Some(true),
            placements: Some([("syncClient".to_owned(), Placement::Menu)].into_iter().collect()),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    let host = shown_host(&settings);
    let preview = host.preview().clone();
    resize(&settings, 1400);
    let mut pointer = Pointer::connect();
    point_at_nothing(&settings, &mut pointer);
    switch_of(&settings.row("Show more options")).grab_focus();
    settle();
    pointer.tap_key(gtk::gdk::Key::Tab);
    let section = switch_of(&settings.row("Keep cloud storage actions in their own section"));
    wait_until("the keyboard on the setting", || section.has_focus());
    expect_highlighted(&preview, &[]);
    let (answer, answers) = std::sync::mpsc::channel::<()>();
    let client = Client::connect(MenuReply::Items(Box::new(move |_: &[&str]| {
        let _ = answers.recv();
        vec!["MENU_ITEM:SHARE::Share options".to_owned()]
    })));
    expect_highlighted(&preview, &["ExampleCloud"]);
    answer.send(()).expect("the client waits to answer");
    // Its commands as rows, and the submenu of the others.
    wait_until("the row of its answer", || {
        highlighted(&preview.picture()).contains(&"Share options".to_owned())
    });
    client.quit();
    expect_highlighted(&preview, &[]);
}

/// The fictional sync client, connected, and its folders.
struct Client {
    client: FakeClient,
    _folders: [tempfile::TempDir; 2],
}

impl Client {
    /// Connects it; it answers `menu` when asked for its menu.
    fn connect(menu: MenuReply) -> Self {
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
                menu,
                ..MenuScript::default()
            },
        );
        connect(std::slice::from_ref(&client.socket));
        Self {
            client,
            _folders: [runtime, synced],
        }
    }

    /// Quits it, once the app noticed.
    fn quit(self) {
        self.client.quit();
        wait_until("the client to go", || connected_clients().is_empty());
        use_runtime_dir_for_tests(None);
    }
}
