// SPDX-License-Identifier: AGPL-3.0-only
//! Change Icon's Download (PROP-016): a folder icon from a web address,
//! fetched from a scripted server on 127.0.0.1, shown in the folder; and
//! "Get folder icons from the web", which Pure Windows mode turns off.

use std::fs;

use gtk::glib;
use gtk::prelude::*;

use super::item_dialogs::{button, button_label, group_box, press, sub_dialog, tab};
use crate::folder_view::cells::FileCell;
use crate::properties::PropertiesWindow;
use crate::test_support::harness::{descendants, wait_until, Fixture, TestWindow};
use crate::test_support::web_server::WebServer;

/// Saves `update` and waits until Change Icon follows "Get folder icons
/// from the web" as `on`.
fn save_preferences(test: &TestWindow, update: &ox_core::settings::PreferencesUpdate, on: bool) {
    ox_core::settings::Settings::open(test.settings_directory())
        .update_preferences(update)
        .expect("the settings file takes the choice");
    test.context.reload_settings();
    wait_until("the window to read the choice", || {
        crate::properties::web_icons_enabled() == on
    });
}

/// Opens Change Icon for the folder `Album` and answers it with the
/// Properties window under it.
fn open_change_icon(test: &TestWindow) -> (PropertiesWindow, PropertiesWindow) {
    test.select_named("Album");
    test.activate("properties", None);
    let window = test.wait_for_properties("Album Properties");
    let customize = group_box(&tab(&window, "customize"), "Folder icons");
    wait_until("the icon buttons", || {
        descendants::<gtk::Button>(&customize)
            .iter()
            .any(|button| button_label(button).as_deref() == Some("Change Icon..."))
    });
    press(&customize, "Change Icon...");
    let dialog = sub_dialog(&window, "Change Icon for Album Folder");
    (window, dialog)
}

/// Whether `dialog` offers Download.
fn offers_download(dialog: &PropertiesWindow) -> bool {
    descendants::<gtk::Button>(dialog)
        .iter()
        .any(|button| button_label(button).as_deref() == Some("Download"))
}

/// Change Icon offers a web address and Download while "Get folder icons
/// from the web" is on, its default; an icon downloaded joins the grid
/// chosen, OK and the tab's OK give it to the folder, and the folder
/// shows it. The icon is kept as a PNG of the app's in its own store,
/// never in the folder.
///
/// parity: PROP-016, PROP-044
#[gtk::test]
fn change_icon_downloads_a_folder_icon_from_the_web() {
    let server = WebServer::start();
    let pixbuf =
        gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 32, 32).expect("pixels");
    pixbuf.fill(0x1E_88_E5_FF);
    server.serve(
        "/icons/album.png",
        "image/png",
        pixbuf.save_to_bufferv("png", &[]).expect("a PNG"),
    );
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    wait_until("the setting to be read", crate::properties::web_icons_enabled);
    let (window, dialog) = open_change_icon(&test);
    assert!(offers_download(&dialog));
    let download = button(&dialog, "Download");
    assert!(!download.is_sensitive(), "nothing typed yet");
    let field = descendants::<gtk::Entry>(&dialog)
        .into_iter()
        .next()
        .expect("the address field");
    field.set_text(&server.url("/icons/album.png"));
    assert!(download.is_sensitive());
    download.emit_clicked();
    let grid = descendants::<gtk::FlowBox>(&dialog)
        .into_iter()
        .find(|grid| grid.has_css_class("properties-icon-grid"))
        .expect("the grid of icons");
    let chosen = || {
        grid.selected_children()
            .first()
            .and_then(WidgetExt::tooltip_text)
            .map(String::from)
    };
    wait_until("the downloaded icon", || {
        chosen().as_deref() == Some("Icon from 127.0.0.1")
    });
    assert_eq!(button_text(&dialog), "Download", "Stop turns back into Download");
    assert_eq!(server.asked(), ["/icons/album.png"]);
    dialog.ok_button().emit_clicked();
    wait_until("Change Icon to close", || dialog.is_closed());
    window.ok_button().emit_clicked();

    wait_until("the folder's new icon", || {
        descendants::<FileCell>(&test.window)
            .iter()
            .any(|cell| cell.name() == "Album" && cell.shows_custom_icon())
    });
    let stored = gtk::gio::File::for_uri(&fixture.uri_of("Album"))
        .query_info(
            "metadata::custom-icon",
            gtk::gio::FileQueryInfoFlags::NONE,
            gtk::gio::Cancellable::NONE,
        )
        .expect("metadata")
        .attribute_string("metadata::custom-icon")
        .expect("the folder has its icon");
    let path = gtk::gio::File::for_uri(&stored).path().expect("a local file");
    assert_eq!(path.parent(), Some(ox_core::web_icon::store_folder().as_path()));
    let bytes = fs::read(&path).expect("the icon is kept");
    assert!(bytes.starts_with(ox_core::web_icon::PNG_SIGNATURE));
    let names: Vec<String> = fs::read_dir(fixture.path("Album"))
        .expect("the folder")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.is_empty(), "nothing is written into the folder: {names:?}");
}

/// A PNG of one colour, `size` pixels square.
fn png(size: i32, rgba: u32) -> Vec<u8> {
    let pixbuf =
        gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, size, size).expect("pixels");
    pixbuf.fill(rgba);
    pixbuf.save_to_bufferv("png", &[]).expect("a PNG")
}

/// The icons in the app's icon store.
fn stored_icons() -> std::collections::HashSet<std::path::PathBuf> {
    fs::read_dir(ox_core::web_icon::store_folder()).map_or_else(
        |_| std::collections::HashSet::new(),
        |entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|extension| extension == "png"))
                .collect()
        },
    )
}

/// Downloads `url` in the Change Icon `dialog` and waits for its tile to
/// be chosen; answers the icon the download added to the store.
fn download_in(dialog: &PropertiesWindow, url: &str) -> std::path::PathBuf {
    let before = stored_icons();
    let field = descendants::<gtk::Entry>(dialog)
        .into_iter()
        .next()
        .expect("the address field");
    field.set_text(url);
    button(dialog, "Download").emit_clicked();
    wait_until("the download", || stored_icons().len() > before.len());
    wait_until("Download again", || button_text(dialog) == "Download");
    stored_icons()
        .difference(&before)
        .next()
        .cloned()
        .expect("a new icon")
}

/// Cancel after a download leaves no icon behind in the store: no folder
/// was given it.
///
/// parity: PROP-044
#[gtk::test]
fn cancel_after_a_download_leaves_no_icon_behind() {
    let server = WebServer::start();
    server.serve("/icons/kiwi.png", "image/png", png(20, 0x55_8B_2F_FF));
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    wait_until("the setting to be read", crate::properties::web_icons_enabled);
    let (window, dialog) = open_change_icon(&test);
    let icon = download_in(&dialog, &server.url("/icons/kiwi.png"));
    assert!(icon.exists());
    dialog.close();
    wait_until("Change Icon to close", || dialog.is_closed());
    wait_until("the unused icon to go", || !icon.exists());
    window.close();
}

/// OK keeps the icon chosen, which the folder then shows, and drops the
/// other downloads of the dialog; the chosen one stays once the window is
/// closed.
///
/// parity: PROP-044
#[gtk::test]
fn ok_keeps_the_chosen_download_and_drops_the_others() {
    let server = WebServer::start();
    server.serve("/icons/plum.png", "image/png", png(20, 0x6A_1B_9A_FF));
    server.serve("/icons/sand.png", "image/png", png(20, 0xF9_A8_25_FF));
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    wait_until("the setting to be read", crate::properties::web_icons_enabled);
    let (window, dialog) = open_change_icon(&test);
    let dropped = download_in(&dialog, &server.url("/icons/plum.png"));
    let chosen = download_in(&dialog, &server.url("/icons/sand.png"));
    dialog.ok_button().emit_clicked();
    wait_until("Change Icon to close", || dialog.is_closed());
    wait_until("the other download to go", || !dropped.exists());
    assert!(chosen.exists(), "the Customize tab holds the icon chosen");
    window.ok_button().emit_clicked();
    wait_until("the window to close", || window.is_closed());
    wait_until("the folder's new icon", || {
        descendants::<FileCell>(&test.window)
            .iter()
            .any(|cell| cell.name() == "Album" && cell.shows_custom_icon())
    });
    assert!(chosen.exists(), "the folder's icon is kept");
}

/// Restore Default keeps a downloaded icon that another folder still
/// shows.
///
/// parity: PROP-044
#[gtk::test]
fn restore_default_keeps_an_icon_another_folder_shows() {
    let server = WebServer::start();
    server.serve("/icons/teal.png", "image/png", png(20, 0x00_89_7B_FF));
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    fs::create_dir(fixture.path("Trips")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    wait_until("the setting to be read", crate::properties::web_icons_enabled);
    let (window, dialog) = open_change_icon(&test);
    let icon = download_in(&dialog, &server.url("/icons/teal.png"));
    dialog.ok_button().emit_clicked();
    wait_until("Change Icon to close", || dialog.is_closed());
    window.ok_button().emit_clicked();
    wait_until("the window to close", || window.is_closed());
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let finished = std::rc::Rc::clone(&done);
    let (trips, uri) = (
        fixture.uri_of("Trips"),
        gtk::gio::File::for_path(&icon).uri().to_string(),
    );
    glib::spawn_future_local(async move {
        crate::properties::set_custom_icon(&trips, Some(uri))
            .await
            .expect("the metadata is stored");
        finished.set(true);
    });
    wait_until("Trips to take the icon", || done.get());

    test.select_named("Album");
    test.activate("properties", None);
    let window = test.wait_for_properties("Album Properties");
    let customize = group_box(&tab(&window, "customize"), "Folder icons");
    wait_until("Restore Default", || {
        button(&customize, "Restore Default").is_visible()
    });
    press(&customize, "Restore Default");
    window.ok_button().emit_clicked();
    wait_until("the window to close", || window.is_closed());
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(500) {
        glib::MainContext::default().iteration(false);
    }
    assert!(icon.exists(), "Trips still shows it");
}

/// The label of the download's button.
fn button_text(dialog: &PropertiesWindow) -> String {
    descendants::<gtk::Button>(dialog)
        .iter()
        .filter_map(|button| button.label().map(String::from))
        .find(|label| label == "Download" || label == "Stop")
        .expect("the download button")
}

/// A refused download says why under the field, and adds nothing.
///
/// parity: PROP-016, PROP-044
#[gtk::test]
fn change_icon_says_why_a_download_was_refused() {
    let server = WebServer::start();
    server.serve("/notes.txt", "text/plain", "Fictional notes, not a picture.");
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    wait_until("the setting to be read", crate::properties::web_icons_enabled);
    let (window, dialog) = open_change_icon(&test);
    let tiles = descendants::<gtk::FlowBoxChild>(&dialog).len();
    let field = descendants::<gtk::Entry>(&dialog)
        .into_iter()
        .next()
        .expect("the address field");
    field.set_text(&server.url("/notes.txt"));
    field.emit_activate();
    let status = || {
        descendants::<gtk::Label>(&dialog)
            .into_iter()
            .find(|label| label.has_css_class("web-icon-status") && label.is_visible())
    };
    wait_until("the refusal", || {
        status().is_some_and(|label| label.has_css_class("dialog-error"))
    });
    assert_eq!(
        status().expect("shown").label(),
        "This address doesn't lead to a picture that can be used as an icon."
    );
    assert_eq!(descendants::<gtk::FlowBoxChild>(&dialog).len(), tiles);
    assert!(
        button(&dialog, "Download").is_sensitive(),
        "another try is possible"
    );
    field.set_text("file:///etc/hostname");
    field.emit_activate();
    wait_until("the address refused", || {
        status().is_some_and(|label| label.label().starts_with("Type a web address"))
    });
    assert_eq!(server.asked(), ["/notes.txt"]);
    dialog.close();
    window.close();
}

/// Download reads Stop while a download runs, with a progress ring;
/// Stop ends it and adds nothing, and Cancel ends one still running.
///
/// parity: PROP-016, PROP-044
#[gtk::test]
fn stop_and_cancel_end_a_download() {
    let server = WebServer::start();
    server.stay_silent("/slow.png");
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    wait_until("the setting to be read", crate::properties::web_icons_enabled);
    let (window, dialog) = open_change_icon(&test);
    let tiles = descendants::<gtk::FlowBoxChild>(&dialog).len();
    let field = descendants::<gtk::Entry>(&dialog)
        .into_iter()
        .next()
        .expect("the address field");
    field.set_text(&server.url("/slow.png"));
    button(&dialog, "Download").emit_clicked();
    assert_eq!(button_text(&dialog), "Stop");
    assert!(!field.is_sensitive(), "the address waits while it downloads");
    let ring = descendants::<crate::progress_ring::ProgressRing>(&dialog)
        .into_iter()
        .next()
        .expect("a progress ring");
    assert!(ring.is_visible());
    wait_until("the request", || server.asked() == ["/slow.png"]);
    button(&dialog, "Stop").emit_clicked();
    assert_eq!(button_text(&dialog), "Download");
    assert!(!ring.is_visible());
    assert!(field.is_sensitive());
    // The stopped download ends without a word or a tile.
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_millis(500) {
        glib::MainContext::default().iteration(false);
    }
    assert_eq!(descendants::<gtk::FlowBoxChild>(&dialog).len(), tiles);
    assert!(!descendants::<gtk::Label>(&dialog)
        .iter()
        .any(|label| label.has_css_class("web-icon-status") && label.is_visible()));

    button(&dialog, "Download").emit_clicked();
    assert_eq!(button_text(&dialog), "Stop");
    dialog.close();
    wait_until("Change Icon to close", || dialog.is_closed());
    window.close();
}

/// With "Get folder icons from the web" off, and with Pure Windows mode
/// on, Change Icon has no web address or Download, as Windows' has
/// none.
///
/// parity: PROP-016, PROP-044
#[gtk::test]
fn change_icon_offers_no_download_when_off_or_like_windows() {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let test = TestWindow::open(&fixture.uri());
    let off = ox_core::settings::PreferencesUpdate {
        web_folder_icons: Some(false),
        ..ox_core::settings::PreferencesUpdate::default()
    };
    save_preferences(&test, &off, false);
    let (window, dialog) = open_change_icon(&test);
    assert!(!offers_download(&dialog));
    assert_eq!(descendants::<gtk::Entry>(&dialog).len(), 0, "no address field");
    dialog.close();
    window.close();

    let on = ox_core::settings::PreferencesUpdate {
        web_folder_icons: Some(true),
        ..ox_core::settings::PreferencesUpdate::default()
    };
    save_preferences(&test, &on, true);
    let like_windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    assert_eq!(like_windows.web_folder_icons, Some(false));
    save_preferences(&test, &like_windows, false);
    let (window, dialog) = open_change_icon(&test);
    assert!(!offers_download(&dialog));
    dialog.close();
    window.close();
    glib::MainContext::default().iteration(false);
}
