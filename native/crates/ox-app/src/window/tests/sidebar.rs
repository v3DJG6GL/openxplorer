// SPDX-License-Identifier: AGPL-3.0-only
//! The sidebar's behaviour: opening and reloading places, the highlight of
//! the open place, Quick access pins, drives that still have to be
//! mounted, and the resizer.

use std::fs;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};
use ox_core::location::{same_location, TRASH_URI};
use ox_core::settings::{
    BookmarkAction, BookmarkKind, BookmarkRequest, ContextMenu as ContextMenuChoice, PreferencesUpdate,
    Settings,
};

use super::file_ops_support::{is_enabled, open_dialog, wait_for_no_dialog};
use super::support::middle_click_at;
use crate::icons::{Art, ArtImage, Icon};
use crate::locations::Page;
use crate::test_support::harness::{
    capture, capture_with_menus, descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow,
    ThemeGuard,
};
use crate::window::menu_popover::{MenuEntry, MenuPopover, MenuStyle};
use crate::window::place_menus::PlaceMenu;
use crate::window::sidebar::entries::{RowLevel, RowTarget, Section, SidebarEntry};
use crate::window::sidebar::SidebarDropSpot;
use crate::window::{gestures, landing, WindowAction};

/// The sidebar row labelled `label`.
pub(super) fn row_named(test: &TestWindow, label: &str) -> gtk::ListBoxRow {
    let labels = test.window.sidebar().labels();
    let index = labels.iter().position(|shown| shown == label);
    let index = index.unwrap_or_else(|| panic!("{label} is in the sidebar: {labels:?}"));
    let index = i32::try_from(index).expect("a short sidebar");
    test.window
        .sidebar()
        .list()
        .row_at_index(index)
        .expect("a row for every label")
}

/// Waits until the sidebar shows a row labelled `label`.
fn wait_for_row(test: &TestWindow, label: &str) {
    wait_until(label, || {
        test.window.sidebar().labels().iter().any(|shown| shown == label)
    });
}

/// A window on the fixture with the fixture folder pinned.
fn with_fixture_pinned(fixture: &Fixture) -> TestWindow {
    let test = TestWindow::open(&fixture.uri());
    test.activate("pin-folder", None);
    wait_for_row(&test, "Example projects");
    test
}

/// The rows the app adds to Windows 11's navigation pane.
const MORE_ROWS: [&str; 3] = ["Recent files", "Recent locations", "Recycle Bin"];

/// The capacity bars drawn in the sidebar.
fn capacity_bars(test: &TestWindow) -> usize {
    descendants::<gtk::ProgressBar>(test.window.sidebar().list())
        .iter()
        .filter(|bar| bar.has_css_class("capacity"))
        .count()
}

/// By default the navigation pane keeps the app's own rows: a capacity
/// bar under each drive, and Recent files, Recent locations and the
/// Recycle Bin after Network. Turning "Show more items in the navigation
/// pane" off gives Windows 11's pane: Home, the pinned folders, This PC
/// with its drives, then Network, with no capacity bar and none of those
/// rows, while the Recycle Bin and Recent stay reachable from the address
/// bar. Turned on again, the rows come back.
///
/// parity: SIDE-001, SIDE-034
#[gtk::test]
fn the_navigation_pane_keeps_more_rows_by_default_and_a_setting_gives_windows_pane() {
    let fixture = Fixture::standard();
    let test = with_fixture_pinned(&fixture);
    let sidebar = test.window.sidebar();
    for row in MORE_ROWS {
        wait_for_row(&test, row);
    }
    wait_until("the capacity bar under Local Disk", || capacity_bars(&test) > 0);
    let labels = sidebar.labels();
    assert_eq!(&labels[labels.len() - 3..], MORE_ROWS, "after Network");

    test.set_more_navigation_pane_items(false);
    wait_until("the rows to go", || {
        !sidebar.labels().iter().any(|shown| shown == "Recycle Bin")
    });
    wait_for(std::time::Duration::from_millis(300));
    settle_frames(&test);
    let labels = sidebar.labels();
    let at = |label: &str| {
        labels
            .iter()
            .position(|shown| shown == label)
            .unwrap_or_else(|| panic!("{label} is in the sidebar: {labels:?}"))
    };
    assert_eq!(at("Home"), 0);
    assert!(at("Home") < at("Example projects"));
    assert!(at("Example projects") < at("This PC"));
    assert_eq!(
        at("Local Disk"),
        at("This PC") + 1,
        "the drives are under This PC"
    );
    assert!(at("Local Disk") < at("Network"));
    for row in MORE_ROWS {
        assert!(
            !labels.iter().any(|shown| shown == row),
            "{row} is not listed: {labels:?}"
        );
    }
    assert_eq!(capacity_bars(&test), 0, "no capacity bar under Local Disk");
    for typed in ["Recycle Bin", "Recent", "Recent locations"] {
        let uri = test.window.resolve_address(typed).expect("a place");
        test.window.navigate(&uri).expect("the place opens");
        wait_until(typed, || {
            test.window
                .current_uri()
                .is_some_and(|current| same_location(&current, &uri))
        });
    }

    test.set_more_navigation_pane_items(true);
    for row in MORE_ROWS {
        wait_for_row(&test, row);
    }
    wait_until("the capacity bar to come back", || capacity_bars(&test) > 0);
}

/// Lets freshly drawn rows finish their first frames.
fn settle_frames(test: &TestWindow) {
    wait_for_frames(&test.window, 3);
}

/// parity: SIDE-001
#[gtk::test]
fn quick_access_has_no_heading_and_this_pc_opens_from_its_name() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let sidebar = test.window.sidebar();
    let rows = descendants::<gtk::ListBoxRow>(sidebar.list());
    assert_eq!(rows.len(), sidebar.labels().len(), "every row is a place");
    let texts: Vec<String> = descendants::<gtk::Label>(sidebar)
        .iter()
        .map(|label| label.text().to_string())
        .collect();
    assert!(
        !texts.iter().any(|text| text.contains("Quick access")),
        "{texts:?}"
    );
    for group in ["This PC", "Network"] {
        let chevron = section_chevron(&test, group);
        assert_eq!(
            chevron.action_name().as_deref(),
            Some("win.toggle-sidebar-section"),
            "{group}'s chevron collapses its section, not the row's place"
        );
    }

    assert!(row_named(&test, "This PC").activate());
    test.wait_for_listing("This PC");

    assert_eq!(test.window.current_uri().as_deref(), Some(Page::ThisPc.uri()));
    assert!(sidebar.labels().contains(&"Local Disk".to_owned()));
}

/// The chevron button of the group head labelled `group`.
pub(super) fn section_chevron(test: &TestWindow, group: &str) -> gtk::Button {
    descendants::<gtk::Button>(&row_named(test, group))
        .into_iter()
        .find(|button| button.has_css_class("side-expander"))
        .unwrap_or_else(|| panic!("{group} has a chevron button"))
}

/// parity: SIDE-002
#[gtk::test]
fn clicking_the_open_place_reloads_it_and_clears_the_filter() {
    let fixture = Fixture::standard();
    let test = with_fixture_pinned(&fixture);
    test.search_for("notes");
    assert_eq!(test.names().len(), 2);
    fixture.write("Later.txt");

    assert!(row_named(&test, "Example projects").activate());
    test.wait_for_listing("the folder again");

    assert!(!test.window.is_searching());
    assert_eq!(test.window.search_box().entry().text(), "");
    wait_until("the new file", || test.names().contains(&"Later.txt".to_owned()));
    assert_eq!(test.window.current_uri(), Some(fixture.uri()));
}

/// parity: SIDE-003
#[gtk::test]
fn the_open_place_is_highlighted_and_every_row_is_titled_with_its_path() {
    let fixture = Fixture::standard();
    let test = with_fixture_pinned(&fixture);
    let pin = row_named(&test, "Example projects");
    assert!(pin.is_selected());
    // The path is the row's description; as in Windows 11, the row shows
    // a tooltip only while its name is cut short.
    assert_eq!(pin.tooltip_text(), None);

    test.window.sidebar().select(&format!("{}/", fixture.uri()));
    assert!(pin.is_selected(), "a trailing slash is the same place");
    test.window.sidebar().select(&fixture.uri_of("Documents"));
    assert!(pin.is_selected(), "the closest place holding it (SIDE-004)");
    test.window.sidebar().select("sftp://elsewhere/home");
    assert!(!pin.is_selected(), "no place holds it");
}

/// A pin on a share shows the network pipe titled "Network share" and
/// the pin mark; a middle-click opens a pin in a background tab.
///
/// parity: SIDE-005, SIDE-015
#[gtk::test]
fn pins_show_the_pin_mark_and_open_in_a_background_tab_on_a_middle_click() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let mut python_app = Settings::open(test.settings_directory());
    for (uri, label) in [("smb://nas/work", "Work"), (fixture.uri().as_str(), "Projects")] {
        python_app
            .bookmark(
                BookmarkAction::Add,
                BookmarkKind::Pin,
                &BookmarkRequest::new(uri, label),
            )
            .expect("the settings file takes a pin");
    }
    test.activate("refresh", None);
    wait_for_row(&test, "Work");

    let work = row_named(&test, "Work");
    let art = descendants::<ArtImage>(&work)
        .into_iter()
        .find(|image| matches!(image.art(), Some(Art::Network(_))))
        .expect("a share pin shows the network pipe");
    assert_eq!(
        art.tooltip_text(),
        None,
        "Windows shows no tooltip on the pane's glyphs"
    );
    let pin_marks = descendants::<gtk::Image>(&work)
        .into_iter()
        .filter(|image| image.has_css_class("pin"))
        .count();
    assert_eq!(pin_marks, 1);

    // Rows are found by position once they are laid out.
    wait_until("the rows to be laid out", || {
        let y = test.window.sidebar().middle_of("Projects");
        test.window.sidebar().location_at(y).is_some()
    });
    let y = test.window.sidebar().middle_of("Projects");
    middle_click_at(test.window.sidebar().list(), (5.0, y));

    assert_eq!(test.window.tab_count(), 2);
    assert_eq!(
        test.window.current_uri(),
        Some(fixture.uri()),
        "the new tab stays behind"
    );

    // SIDE-015: Ctrl+click opens a place in a background tab too.
    ctrl_click_at(test.window.sidebar().list(), (5.0, y));
    assert_eq!(test.window.tab_count(), 3);
    assert_eq!(test.window.current_uri(), Some(fixture.uri()));
}

/// The colours of the fixtures' icon pictures.
const RED: [u8; 4] = [0xff, 0, 0, 0xff];
const BLUE: [u8; 4] = [0, 0, 0xff, 0xff];

/// Writes a 2 by 2 picture of `colour` called `name` into `fixture`;
/// answers its location.
fn icon_picture(fixture: &Fixture, name: &str, colour: [u8; 4]) -> String {
    let pixels = glib::Bytes::from_owned(colour.repeat(4));
    gdk::MemoryTexture::new(2, 2, gdk::MemoryFormat::R8g8b8a8, &pixels, 8)
        .save_to_png(fixture.path(name))
        .expect("an icon picture");
    fixture.uri_of(name)
}

/// The colour of the top left pixel of the picture `art` shows in place
/// of its art, if it shows one.
fn custom_icon_colour(art: &ArtImage) -> Option<[u8; 4]> {
    if !art.shows_user_icon() {
        return None;
    }
    let texture = art.picture().paintable()?.downcast::<gdk::Texture>().ok()?;
    let mut downloader = gdk::TextureDownloader::new(&texture);
    downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, _) = downloader.download_bytes();
    bytes.get(..4)?.try_into().ok()
}

/// Stores `icon` as the custom icon of the folder at `folder`, or none,
/// without telling any window.
fn store_custom_icon(folder: &str, icon: Option<String>) {
    let done = std::rc::Rc::new(std::cell::Cell::new(false));
    let finished = std::rc::Rc::clone(&done);
    let target = folder.to_owned();
    glib::spawn_future_local(async move {
        crate::properties::set_custom_icon(&target, icon)
            .await
            .expect("the metadata is stored");
        finished.set(true);
    });
    wait_until("the icon to be stored", || done.get());
}

/// Stores `icon` as the custom icon of the folder at `folder`, or none,
/// and announces it as OK on the Customize tab does.
fn give_custom_icon(test: &TestWindow, folder: &str, icon: Option<String>) {
    store_custom_icon(folder, icon);
    test.window.announce_item_icon(folder);
}

/// The image under `root` that shows the custom icon of the folder at
/// `folder`, if any.
fn art_following(root: &impl IsA<gtk::Widget>, folder: &str) -> Option<ArtImage> {
    descendants::<ArtImage>(root)
        .into_iter()
        .find(|art| art.custom_icon_of().as_deref() == Some(folder))
}

/// A pinned folder with a custom icon shows it on its Quick access pin
/// and its Home tile, as Windows 11 draws a folder's own icon there; a
/// new icon chosen in its Properties replaces it on both, and Restore
/// Default brings back the plain folder.
///
/// parity: PROP-016, SIDE-005, HOME-013
#[gtk::test]
fn a_pin_and_its_home_tile_show_the_folders_custom_icon() {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let (star, moon) = (
        icon_picture(&fixture, "Star.png", RED),
        icon_picture(&fixture, "Moon.png", BLUE),
    );
    let album = fixture.uri_of("Album");
    let test = TestWindow::open(&fixture.uri());
    give_custom_icon(&test, &album, Some(star));
    super::home_page::open_quick_access_on_home(&test, true);
    test.activate("pin-location", Some(&album));
    wait_for_row(&test, "Album");
    test.activate("home", None);
    let pin = || {
        descendants::<ArtImage>(&row_named(&test, "Album"))
            .into_iter()
            .next()
            .expect("the pin's art")
    };
    let tile = || {
        let page = test.window.folder_pane().landing();
        descendants::<ArtImage>(&crate::window::home_page::tile_named(page, "Album"))
            .into_iter()
            .next()
            .expect("the tile's art")
    };
    let shown = |colour: Option<[u8; 4]>| {
        custom_icon_colour(&pin()) == colour && custom_icon_colour(&tile()) == colour
    };
    wait_until("the custom icon on the pin and the tile", || shown(Some(RED)));

    give_custom_icon(&test, &album, Some(moon));
    wait_until("the new icon on the pin and the tile", || shown(Some(BLUE)));

    give_custom_icon(&test, &album, None);
    wait_until("the plain folder again", || shown(None));
    assert_eq!(pin().art(), Some(Art::Folder));
}

/// A folder with a custom icon shows it on its row of the folder tree,
/// on its tab and on its Properties' General tab, as Windows draws a
/// folder's own icon there; a new icon chosen in its Properties replaces
/// it on all three, and Restore Default brings back the plain folder.
///
/// parity: PROP-016, SIDE-028
#[gtk::test]
fn the_folder_tree_the_tab_and_properties_show_the_folders_custom_icon() {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let (star, moon) = (
        icon_picture(&fixture, "Star.png", RED),
        icon_picture(&fixture, "Moon.png", BLUE),
    );
    let album = fixture.uri_of("Album");
    let test = TestWindow::open(&album);
    // The fixture's temporary folder plays the home folder, so the tree
    // starts there and never lists the real disk.
    test.window.imp().locations.borrow_mut().home = fixture.root().parent().map(Into::into);
    give_custom_icon(&test, &album, Some(star));
    test.activate("folder-tree", None);
    test.activate("folder-tree-option", Some("expand-to-current"));
    wait_until("the tree to show the folder", || {
        test.window
            .folder_tree()
            .selected_uri()
            .is_some_and(|uri| same_location(&uri, &album))
    });
    test.window
        .open_properties_of(&album, crate::properties::PropertiesTab::General);
    let properties = test.wait_for_properties("Album Properties");
    let shown = |colour: Option<[u8; 4]>| {
        let tree: gtk::Widget = test.window.folder_tree().clone().upcast();
        let tab: gtk::Widget = test.window.tab_strip().clone().upcast();
        let header: gtk::Widget = properties.clone().upcast();
        [tree, tab, header]
            .iter()
            .all(|root| art_following(root, &album).is_some_and(|art| custom_icon_colour(&art) == colour))
    };
    wait_until("the custom icon on the tree, the tab and the header", || {
        shown(Some(RED))
    });

    give_custom_icon(&test, &album, Some(moon));
    wait_until("the new icon on the tree, the tab and the header", || {
        shown(Some(BLUE))
    });

    give_custom_icon(&test, &album, None);
    wait_until("the plain folder on the tree, the tab and the header", || {
        shown(None)
    });
    properties.close();
}

/// An image moved on to another folder while the icon of the folder it
/// showed was still being read, as a recycled row of the folder tree is,
/// never shows that icon.
///
/// parity: PROP-016
#[gtk::test]
fn an_image_moved_on_to_another_folder_drops_the_icon_still_coming() {
    let fixture = Fixture::standard();
    let star = icon_picture(&fixture, "Star.png", RED);
    for name in ["Album", "Trips"] {
        fs::create_dir(fixture.path(name)).expect("a folder");
    }
    let (album, trips) = (fixture.uri_of("Album"), fixture.uri_of("Trips"));
    store_custom_icon(&album, Some(star));
    let art = ArtImage::new(Art::Folder, 16);

    crate::folder_view::show_custom_icon(&art, &album);
    crate::folder_view::show_custom_icon(&art, &trips);

    wait_for(std::time::Duration::from_millis(1500));
    assert_eq!(custom_icon_colour(&art), None, "Trips has no icon");
    crate::folder_view::show_custom_icon(&art, &album);
    wait_until("Album's icon", || custom_icon_colour(&art) == Some(RED));
}

/// A tab or row drawn anew for a folder whose custom icon was read
/// before shows it at once, never the plain folder for a moment.
///
/// parity: PROP-016
#[gtk::test]
fn an_image_drawn_anew_shows_the_icon_read_before_at_once() {
    let fixture = Fixture::standard();
    let star = icon_picture(&fixture, "Star.png", RED);
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let album = fixture.uri_of("Album");
    store_custom_icon(&album, Some(star));
    let first = ArtImage::new(Art::Folder, 16);
    crate::folder_view::show_custom_icon(&first, &album);
    wait_until("the icon read", || custom_icon_colour(&first) == Some(RED));

    let again = ArtImage::new(Art::Folder, 16);
    crate::folder_view::show_custom_icon(&again, &album);

    assert_eq!(custom_icon_colour(&again), Some(RED), "drawn at once");
}

/// A folder anywhere but on this computer is never read for a custom
/// icon, as the file list reads none there.
///
/// parity: PROP-016
#[gtk::test]
fn a_folder_elsewhere_is_never_read_for_a_custom_icon() {
    let art = ArtImage::new(Art::Folder, 16);
    for uri in [
        "smb://server.example/share/Folder",
        "sftp://host.example/home/demo",
        "trash:///",
        "network:///",
    ] {
        crate::folder_view::show_custom_icon(&art, uri);
        assert_eq!(art.custom_icon_of(), None, "{uri}");
    }
}

/// A new custom icon reaches every browser window, not only the one
/// whose Properties gave it.
///
/// parity: PROP-016
#[gtk::test]
fn a_new_custom_icon_reaches_every_window() {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let star = icon_picture(&fixture, "Star.png", RED);
    let album = fixture.uri_of("Album");
    let test = TestWindow::open(&fixture.uri());
    let beside = test.open_beside(&album);
    let tab = || art_following(beside.window.tab_strip(), &album);
    wait_until("the other window's tab to follow the folder", || tab().is_some());

    give_custom_icon(&test, &album, Some(star));

    wait_until("the other window's tab to show the icon", || {
        tab().is_some_and(|art| custom_icon_colour(&art) == Some(RED))
    });
    beside.window.close();
}

/// On a folder's General tab, its custom icon comes before the picture
/// chosen for folders in File icons (LOOK-029), which comes back with
/// Restore Default, as the file list draws them; a new custom icon takes
/// its place again while the window is open.
///
/// parity: PROP-016, LOOK-029
#[gtk::test]
fn the_general_tab_puts_the_custom_icon_before_the_picture_for_folders() {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Album")).expect("a folder");
    let (star, moon) = (
        icon_picture(&fixture, "Star.png", RED),
        icon_picture(&fixture, "Moon.png", BLUE),
    );
    let album = fixture.uri_of("Album");
    let test = TestWindow::open(&fixture.uri());
    test.context.change_settings(
        Box::new(move |settings| settings.set_file_icon("folder", Some(&moon)).map(|_| ())),
        |result| result.expect("the picture is saved"),
    );
    let entry = ox_core::entry::inspect(&album, None).expect("the folder");
    wait_until("the picture for folders", || {
        crate::icons::file_icons::picture_for(&entry).is_some()
    });
    store_custom_icon(&album, Some(star.clone()));
    test.window
        .open_properties_of(&album, crate::properties::PropertiesTab::General);
    let properties = test.wait_for_properties("Album Properties");
    let header = || art_following(&properties, &album).expect("the header follows the folder");
    // Both pictures are read; the custom icon stays.
    wait_until("the custom icon", || custom_icon_colour(&header()) == Some(RED));
    wait_for(std::time::Duration::from_millis(500));
    assert_eq!(
        custom_icon_colour(&header()),
        Some(RED),
        "before the picture for folders"
    );

    give_custom_icon(&test, &album, None);
    wait_until("the picture for folders", || {
        custom_icon_colour(&header()) == Some(BLUE)
    });

    give_custom_icon(&test, &album, Some(star));
    wait_until("the custom icon again", || {
        custom_icon_colour(&header()) == Some(RED)
    });
    properties.close();
}

/// Ctrl+clicks `list` at `point` as far as its Ctrl+click gesture goes.
fn ctrl_click_at(list: &gtk::ListBox, point: (f64, f64)) {
    let controllers = list.observe_controllers();
    let gesture = controllers
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|controller| controller.downcast::<gtk::GestureClick>().ok())
        .find(|gesture| gesture.propagation_phase() == gtk::PropagationPhase::Capture)
        .expect("the sidebar has a Ctrl+click gesture");
    let (x, y) = point;
    gestures::hold_modifiers_for_tests(Some(gdk::ModifierType::CONTROL_MASK));
    gesture.emit_by_name::<()>("pressed", &[&1_i32, &x, &y]);
    gesture.emit_by_name::<()>("released", &[&1_i32, &x, &y]);
    gestures::hold_modifiers_for_tests(None);
}

/// parity: SIDE-007
#[gtk::test]
fn only_folders_are_pinned_one_request_at_a_time_and_not_from_pages() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.window
        .folder_model()
        .select_only(test.position_of("Notes 2.txt"));
    test.activate("pin-selected", None);
    assert_eq!(
        test.window.shown_message().as_str(),
        "Only folders and network shares can be pinned. Select folders only."
    );

    test.activate("pin-folder", None);
    assert!(test.window.imp().pinning.get(), "the first request runs");
    test.window
        .pin_dropped(&[fixture.uri_of("Documents")], None)
        .expect("a folder can be dropped");
    wait_for_row(&test, "Example projects");
    wait_until("the request to end", || !test.window.imp().pinning.get());
    let pins = test.context.settings_data().pins;
    assert_eq!(pins.len(), 1, "the drop during the first request was ignored");

    test.window.navigate(Page::ThisPc.uri()).expect("a page");
    test.wait_for_listing("This PC");
    assert!(!is_enabled(&test, "pin-folder"), "a page cannot be pinned");
}

/// parity: SIDE-008
#[gtk::test]
fn dragging_a_pin_before_another_moves_it_there() {
    let fixture = Fixture::standard();
    for name in ["Alpha", "Beta"] {
        fs::create_dir(fixture.path(name)).expect("fixture folder");
    }
    let test = TestWindow::open(&fixture.uri());
    let (alpha, beta) = (fixture.uri_of("Alpha"), fixture.uri_of("Beta"));
    test.window
        .pin_dropped(&[alpha.clone(), beta.clone()], None)
        .expect("folders can be dropped");
    wait_for_row(&test, "Beta");
    wait_until("the first drop to end", || !test.window.imp().pinning.get());
    let order = |test: &TestWindow| {
        let labels = test.window.sidebar().labels();
        let alpha = labels.iter().position(|label| label == "Alpha");
        let beta = labels.iter().position(|label| label == "Beta");
        (alpha, beta)
    };
    let (Some(first), Some(second)) = order(&test) else {
        panic!("both pins are shown");
    };
    assert_eq!(second, first + 1);

    test.window
        .pin_dropped(&[beta], Some(alpha))
        .expect("a pin can be dropped");
    wait_until("the new order", || {
        let (alpha, beta) = order(&test);
        beta < alpha
    });
    assert_eq!(test.context.settings_data().pins.len(), 2, "the pin moved");
}

/// A volume that still has to be mounted mounts when clicked, but a
/// middle-click or a drag does nothing on it; a drop on it mounts it and
/// goes into its root (DEV-010), and a mounted drive takes drops.
///
/// A mounted drive's row shows a capacity bar under its name.
///
/// parity: SIDE-016, SIDE-018
#[gtk::test]
fn a_volume_to_mount_is_not_dragged_and_a_drop_mounts_it() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    wait_for_frames(&test.window, 3);
    let sidebar = test.window.sidebar();
    let local_disk = sidebar.middle_of("Local Disk");
    assert_eq!(sidebar.location_at(local_disk).as_deref(), Some("file:///"));
    assert!(sidebar.drop_spot_at(local_disk).is_some());
    wait_until("Local Disk's capacity bar", || {
        let bars = descendants::<gtk::ProgressBar>(&row_named(&test, "Local Disk"));
        bars.iter()
            .any(|bar| bar.has_css_class("capacity") && bar.tooltip_text().is_none())
    });

    let volume = SidebarEntry {
        section: Section::ThisPc,
        level: RowLevel::Child,
        label: "Backup".into(),
        icon: Art::Glyph(Icon::HardDrive),
        target: RowTarget::MountVolume("uuid-1".into()),
        tooltip: "Backup".into(),
        pinned: false,
        menu: None,
        eject: None,
        expander: None,
    };
    sidebar.set_entries(vec![volume]);
    wait_for_frames(&test.window, 3);
    let row = sidebar.list().row_at_index(0).expect("the volume's row");
    let middle = sidebar.middle_of("Backup");

    assert_eq!(row.action_name().as_deref(), Some("win.mount-volume"));
    assert_eq!(sidebar.location_at(middle), None, "nothing to open or drag");
    assert_eq!(
        sidebar.drop_spot_at(middle),
        Some(SidebarDropSpot::Volume {
            index: 0,
            id: "uuid-1".into()
        })
    );
}

/// parity: SIDE-023, ACC-001, ACC-006
#[gtk::test]
fn the_resizer_is_a_titled_separator_that_the_keys_move() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let resizer = test.window.sidebar_resizer();
    let handle = test.window.sidebar_handle();
    assert_eq!(resizer.accessible_role(), gtk::AccessibleRole::Separator);
    // As Windows' pane divider, no tooltip.
    assert_eq!(handle.tooltip_text(), None);
    assert_eq!(resizer.tooltip_text(), None);
    assert!(resizer.grab_focus(), "the resizer is a Tab stop");
    assert!(handle.has_css_class("keyboard-focus"), "focus lights the handle");
    let workspace = test.window.workspace();
    assert_eq!(workspace.position(), 210);

    assert!(test.window.resize_sidebar_by_key(gdk::Key::Right, true));
    assert_eq!(workspace.position(), 250);
    assert!(test.window.resize_sidebar_by_key(gdk::Key::Left, false));
    assert_eq!(workspace.position(), 240);
    wait_until("the width to be saved", || {
        test.context.settings_data().preferences.sidebar_width == Some(240)
    });
    assert!(test.window.resize_sidebar_by_key(gdk::Key::Home, false));
    assert_eq!(workspace.position(), 210);
    for _ in 0..10 {
        test.window.resize_sidebar_by_key(gdk::Key::Left, true);
    }
    assert_eq!(workspace.position(), 140, "never narrower than 140");
    assert!(resizer.request_value(300.0), "a screen reader can set the width");
    assert_eq!(workspace.position(), 300);

    test.window.sidebar().list().grab_focus();
    assert!(!handle.has_css_class("keyboard-focus"));
    workspace.emit_cycle_handle_focus(false);
    let focused = GtkWindowExt::focus(&test.window);
    assert_eq!(
        focused.as_ref(),
        Some(resizer.upcast_ref::<gtk::Widget>()),
        "F8 reaches the resizer"
    );
}

/// parity: SIDE-024
#[gtk::test]
fn the_navigation_pane_hides_and_a_places_button_lists_its_places() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let places = test.window.places_button().clone();
    assert!(!places.is_visible(), "no Places button beside the pane");

    test.activate("sidebar", None);

    assert!(!test.window.sidebar().is_visible());
    assert!(!test.window.sidebar_resizer().is_visible());
    assert!(places.is_visible());
    wait_until("the choice to be saved", || {
        test.context.settings_data().preferences.hide_sidebar
    });
    places.popup();
    let menu = places
        .popover()
        .and_downcast::<MenuPopover>()
        .expect("the places menu");
    let labels = menu.row_labels();
    assert!(labels.contains(&"Home".to_owned()), "{labels:?}");
    assert!(labels.contains(&"Local Disk".to_owned()), "{labels:?}");
    places.popdown();

    // Windows 11 leaves no button in the hidden pane's place.
    let offer = |on: bool| ox_core::settings::PreferencesUpdate {
        show_places_button: Some(on),
        ..ox_core::settings::PreferencesUpdate::default()
    };
    test.change_preferences(&offer(false));
    assert!(!test.window.sidebar().is_visible());
    assert!(!places.is_visible());
    test.change_preferences(&offer(true));
    assert!(places.is_visible());

    test.activate("sidebar", None);
    assert!(test.window.sidebar().is_visible());
    assert!(!places.is_visible());
}

/// Fills the add or edit dialog's Label and Location and saves.
fn answer_place_dialog(test: &TestWindow, label: &str, location: &str) {
    let dialog = open_dialog(test);
    let fields = descendants::<gtk::Entry>(&dialog);
    let [label_field, location_field] = fields.as_slice() else {
        panic!("the dialog asks for a label and a location: {}", fields.len());
    };
    label_field.set_text(label);
    location_field.set_text(location);
    let answer = if dialog.title_text() == "Add entry" {
        "Add"
    } else {
        "Save"
    };
    dialog.press(answer);
    wait_for_no_dialog(test);
}

/// "Add entry…" on empty space pins any location without going there;
/// "Edit…" on a pin renames and moves it in place.
///
/// parity: SIDE-031, SIDE-011
#[gtk::test]
fn add_entry_pins_a_typed_location_and_edit_changes_it_in_place() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let menu = test
        .window
        .sidebar()
        .menu_entries_at(100_000.0)
        .expect("a menu on empty space");
    // After Windows' own items (Show This PC … Expand to current folder).
    let add = menu.iter().find_map(|entry| match entry {
        MenuEntry::Item(item) if item.action == WindowAction::AddPlace.into() => Some(item),
        _ => None,
    });
    assert_eq!(add.map(|item| item.label.as_str()), Some("Add entry…"));

    test.activate("add-place", None);
    answer_place_dialog(&test, "Docs", &fixture.path("Documents").to_string_lossy());
    wait_for_row(&test, "Docs");
    assert_eq!(test.window.current_uri(), Some(fixture.uri()), "the window stays");

    test.activate("edit-pin", Some(&fixture.uri_of("Documents")));
    answer_place_dialog(&test, "Projects", &fixture.uri());
    wait_for_row(&test, "Projects");
    let labels = test.window.sidebar().labels();
    assert!(!labels.contains(&"Docs".to_owned()), "{labels:?}");
    let pins = test.context.settings_data().pins;
    assert_eq!(pins.len(), 1, "{pins:?}");
    assert!(same_location(&pins[0].uri, &fixture.uri()));
}

/// Closing "Add entry…" while the location is checked adds nothing.
///
/// parity: SIDE-031
#[gtk::test]
fn closing_add_entry_during_the_check_saves_no_pin() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.activate("add-place", None);
    let dialog = open_dialog(&test);
    let fields = descendants::<gtk::Entry>(&dialog);
    fields[1].set_text(&fixture.path("Documents").to_string_lossy());

    dialog.press("Add");
    // One step at a time, so the check cannot finish before the close.
    let context = gtk::glib::MainContext::default();
    while !dialog.is_busy() {
        context.iteration(true);
    }
    dialog.close();

    wait_for_no_dialog(&test);
    wait_for(std::time::Duration::from_millis(300));
    assert!(test.context.settings_data().pins.is_empty());
    assert!(test.window.start_pinning(), "the pin request ended");
}

/// parity: SIDE-012
#[gtk::test]
fn the_icon_size_chosen_on_empty_space_redraws_the_rows_and_is_saved() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let menu = test
        .window
        .sidebar()
        .menu_entries_at(100_000.0)
        .expect("a menu on empty space");
    let sizes: Vec<String> = menu
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item(item) if item.action == WindowAction::SidebarIconSize.into() => {
                Some(item.label.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        sizes,
        [
            "Automatic icon size",
            "Small icons",
            "Medium icons",
            "Large icons",
            "Huge icons"
        ]
    );
    let home_icon_width = || {
        let image = descendants::<ArtImage>(&row_named(&test, "Home"))
            .into_iter()
            .next()
            .expect("Home has an icon");
        image.measure(gtk::Orientation::Horizontal, -1).0
    };
    let automatic = home_icon_width();

    test.activate("sidebar-icon-size", Some("48"));

    assert!(
        home_icon_width() >= 48,
        "{automatic} grew to {}",
        home_icon_width()
    );
    wait_until("the size to be saved", || {
        test.context.settings_data().preferences.sidebar_icon_size == 48
    });
}

/// "Hide section" hides a group for good and "Hide" one place;
/// "Show all entries" lists them dimmed with "Show section" and "Show",
/// as it does a hidden standard folder.
///
/// parity: SIDE-010
#[gtk::test]
fn hidden_sections_and_places_are_listed_dimmed_and_shown_again() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let sidebar = test.window.sidebar();
    let menu_labels = |label: &str| {
        // Rows redrawn a moment ago are found by position once laid out.
        wait_for_frames(&test.window, 3);
        let menu = sidebar.right_click_row(label);
        let labels = menu.row_labels();
        menu.popdown();
        labels
    };
    assert!(menu_labels("This PC").contains(&"Hide section \u{201c}This PC\u{201d}".to_owned()));
    assert!(menu_labels("Recycle Bin").contains(&"Hide".to_owned()));
    // Settings > Appearance > "Show more items in the navigation pane
    // menus" off, as in Windows: only This PC and Network keep Hide
    // section, and empty space has Windows' four items.
    let more_items = |on: bool| {
        let update = ox_core::settings::PreferencesUpdate {
            more_navigation_pane_menu_items: Some(on),
            ..ox_core::settings::PreferencesUpdate::default()
        };
        test.change_preferences(&update);
    };
    more_items(false);
    assert_eq!(
        menu_labels("Recycle Bin")
            .iter()
            .filter(|label| label.starts_with("Hide"))
            .count(),
        0
    );
    assert!(menu_labels("This PC").contains(&"Hide section \u{201c}This PC\u{201d}".to_owned()));
    let empty_space = sidebar.menu_entries_at(100_000.0).expect("a menu on empty space");
    assert_eq!(
        empty_space.len(),
        4,
        "Show This PC, Show Network, Show all folders, Expand"
    );
    more_items(true);
    let known = test.context.known_folders();
    let folder = known
        .iter()
        .find(|place| sidebar.labels().contains(&place.label))
        .expect("Quick access lists the standard folders");

    test.activate("hide-section", Some("thisPc"));
    test.activate("hide-place", Some(TRASH_URI));
    test.activate("unpin", Some(&folder.uri));
    wait_until("the hidden rows to go", || {
        let labels = sidebar.labels();
        ["This PC", "Local Disk", "Recycle Bin", folder.label.as_str()]
            .iter()
            .all(|hidden| !labels.iter().any(|label| label == hidden))
    });
    assert!(
        sidebar.labels().contains(&"Recent files".to_owned()),
        "only the one place"
    );

    test.activate("sidebar-show-all", None);
    let this_pc = row_named(&test, "This PC");
    assert!(this_pc.has_css_class("hidden-place"), "dimmed");
    assert_eq!(menu_labels("This PC"), ["Show section \u{201c}This PC\u{201d}"]);
    for place in [folder.label.as_str(), "Recycle Bin"] {
        assert!(row_named(&test, place).has_css_class("hidden-place"), "{place}");
        assert_eq!(menu_labels(place), ["Show"]);
    }
    test.activate("show-place", Some(&folder.uri));
    test.activate("show-place", Some(TRASH_URI));
    wait_until("the places to be shown", || {
        [folder.label.as_str(), "Recycle Bin"]
            .iter()
            .all(|place| !row_named(&test, place).has_css_class("hidden-place"))
    });
    test.activate("show-section", Some("thisPc"));
    wait_until("This PC to be shown", || {
        !row_named(&test, "This PC").has_css_class("hidden-place")
    });
    test.activate("sidebar-show-all", None);
    assert!(sidebar.labels().contains(&"Local Disk".to_owned()));
    let preferences = test.context.settings_data().preferences;
    assert!(preferences.hidden_sidebar_sections.is_empty());
    assert!(preferences.hidden_sidebar_places.is_empty());
}

/// This PC's menu, as Windows 11's navigation pane lists it: Collapse
/// (Expand while collapsed), Open in new tab, Open in new window, Add a
/// network location, Map network drive…, Disconnect network drive, then
/// the app's Hide section and Show more options. Network's is the same
/// without Add a network location. Properties is left out where the test session has no system
/// information app, as in "…". The items run their commands: Collapse
/// folds the section and Map network drive… opens Windows' dialog.
///
/// parity: SIDE-001, SIDE-033, NET-001
#[gtk::test]
fn this_pc_and_network_menus_list_windows_items_in_its_order() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    assert!(
        crate::integration::system_information().is_none(),
        "the test session has no system information app"
    );
    let sidebar = test.window.sidebar();
    let menu_labels = |label: &str| {
        wait_for_frames(&test.window, 3);
        let menu = sidebar.right_click_row(label);
        let labels = menu.row_labels();
        menu.popdown();
        labels
    };
    assert_eq!(
        menu_labels("This PC"),
        [
            "Collapse",
            "Open in new tab",
            "Open in new window",
            "Add a network location",
            "Map network drive…",
            "Disconnect network drive",
            "-",
            "Hide section \u{201c}This PC\u{201d}",
            "-",
            "Show more options",
        ]
    );
    // Network starts collapsed, as in Windows 11 (SIDE-035).
    assert_eq!(
        menu_labels("Network"),
        [
            "Expand",
            "Open in new tab",
            "Open in new window",
            "Map network drive…",
            "Disconnect network drive",
            "-",
            "Hide section \u{201c}Network\u{201d}",
            "-",
            "Show more options",
        ]
    );
    let menu = sidebar.right_click_row("This PC");
    let actions: Vec<(String, Option<String>)> = menu
        .items()
        .into_iter()
        .map(|item| {
            let target = item.target.as_ref().and_then(glib::Variant::get::<String>);
            (item.label, target)
        })
        .collect();
    menu.popdown();
    let this_pc = Page::ThisPc.uri().to_owned();
    assert_eq!(actions[1], ("Open in new tab".to_owned(), Some(this_pc.clone())));
    assert_eq!(actions[2], ("Open in new window".to_owned(), Some(this_pc)));

    let menu = sidebar.right_click_row("This PC");
    menu.popup();
    assert!(
        !menu.row("Disconnect network drive").is_sensitive(),
        "no network drive is connected"
    );
    menu.click_row("Collapse");
    wait_until("This PC to collapse", || sidebar.section_is_collapsed("thisPc"));
    assert_eq!(menu_labels("This PC")[0], "Expand");
    let menu = sidebar.right_click_row("This PC");
    menu.popup();
    menu.click_row("Expand");
    wait_until("This PC to expand", || !sidebar.section_is_collapsed("thisPc"));

    let menu = sidebar.right_click_row("This PC");
    menu.popup();
    menu.click_row("Map network drive…");
    let dialog = super::network::open_form_dialog();
    assert_eq!(dialog.title_text(), "Map network drive");
    dialog.press("Cancel");
}

/// Every sidebar menu takes the file list's right-click menu: the same
/// popover in the same style, so the same width, padding, rows, icon
/// column and dividers. In Windows 11's compact style This PC, Network
/// and the Recycle Bin show Rename and Delete greyed out in the icon
/// strip, as Windows greys This PC's; Local Disk shows a drive's Copy and
/// Rename, Copy enabled and Rename greyed out, as on This PC's tiles; a
/// folder the user pinned shows the file list's Cut, Copy, Paste, Rename
/// and Delete, each where it can run on the row's location. "Show more
/// options" opens the classic menu in its place, with the strip's
/// commands as rows, and the Settings choice of the classic menu opens it
/// at once.
///
/// parity: SIDE-014, SIDE-033, CMD-008
#[gtk::test]
fn sidebar_menus_take_the_file_menus_style_strip_and_show_more_options() {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Pinned strip")).expect("fixture subfolder");
    let test = TestWindow::open(&fixture.uri_of("Pinned strip"));
    test.activate("pin-folder", None);
    wait_until("the pin", || {
        test.window
            .sidebar()
            .labels()
            .contains(&"Pinned strip".to_owned())
    });
    test.window.navigate(&fixture.uri()).expect("the fixture");
    test.wait_for_listing("the fixture");
    let sidebar = test.window.sidebar();
    let strip_of = |label: &str| {
        wait_for_frames(&test.window, 3);
        let menu = sidebar.right_click_row(label);
        menu.popup();
        wait_for_frames(&test.window, 2);
        let style = menu.style();
        let strip = menu.strip_states();
        let last = menu.row_labels().last().cloned();
        menu.popdown();
        (style, strip, last)
    };

    test.window.right_click(Some(0));
    let file_menu = test.window.context_menu();
    let file_style = file_menu.style();
    file_menu.popdown();
    assert_eq!(file_style, MenuStyle::Compact);

    let greyed = vec![("Rename".to_owned(), false), ("Delete".to_owned(), false)];
    for label in ["This PC", "Network", "Recycle Bin"] {
        let (style, strip, last) = strip_of(label);
        assert_eq!(style, file_style, "{label}");
        assert_eq!(strip, greyed, "{label}");
        assert_eq!(last.as_deref(), Some("Show more options"), "{label}");
    }
    // A drive's strip is Windows 11's, Copy and Rename; Copy copies the
    // drive for a paste to make a shortcut to it, and Rename is greyed out.
    let (style, strip, _) = strip_of("Local Disk");
    assert_eq!(style, file_style);
    assert_eq!(
        strip,
        vec![("Copy".to_owned(), true), ("Rename".to_owned(), false)]
    );
    let (_, strip, _) = strip_of("Pinned strip");
    let can = |name: &str| strip.iter().any(|(shown, on)| shown == name && *on);
    assert!(
        can("Cut") && can("Copy") && can("Rename") && can("Delete"),
        "{strip:?}"
    );

    let menu = sidebar.right_click_row("This PC");
    menu.popup();
    menu.click_row("Show more options");
    wait_until("the classic menu", || {
        menu.style() == MenuStyle::Classic && menu.is_visible()
    });
    let rows = menu.row_labels();
    assert!(menu.strip_labels().is_empty());
    assert!(!rows.contains(&"Show more options".to_owned()), "{rows:?}");
    for command in ["Rename", "Delete"] {
        assert!(!menu.row(command).is_sensitive(), "{command}");
    }
    menu.popdown();

    let classic = PreferencesUpdate {
        context_menu: Some(ContextMenuChoice::Win10),
        ..PreferencesUpdate::default()
    };
    Settings::open(test.settings_directory())
        .update_preferences(&classic)
        .expect("the settings file takes the choice");
    test.context.reload_settings();
    wait_until("the classic style", || {
        test.context.settings_data().preferences.context_menu == ContextMenuChoice::Win10
    });
    let (style, strip, last) = strip_of("Local Disk");
    assert_eq!(style, MenuStyle::Classic);
    assert!(strip.is_empty());
    assert_ne!(last.as_deref(), Some("Show more options"));
}

/// Windows 11's navigation pane has no button below its list; the Python
/// app's "Map network drive" button is gone, and the list and the folder
/// tree reach the pane's foot.
///
/// parity: SIDE-001, NET-001
#[gtk::test]
fn nothing_is_pinned_below_the_navigation_pane() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let sidebar = test.window.sidebar();
    let maps = descendants::<gtk::Button>(sidebar).into_iter().any(|button| {
        button.action_name().as_deref() == Some(&*WindowAction::MapNetworkLocation.detailed_name())
    });
    assert!(!maps, "no Map network drive button");
    let last = sidebar.last_child().expect("the pane has its panes");
    assert!(last.is::<gtk::Paned>(), "the list and the folder tree come last");
}

/// The navigation pane without a button below its list, and the file
/// list's right-click menu beside the sidebar's menus (This PC, Network,
/// Local Disk, a pinned folder, the Recycle Bin, and This PC's classic
/// menu), each open over the window, light and dark: with
/// `OX_NATIVE_CAPTURE_DIR` set, saved there as `native-sidebar-*.png`
/// and `native-menu-<row>-*.png` for visual review. Without it, they only
/// prove the menus open in both themes.
#[gtk::test]
fn the_sidebar_and_its_menus_are_captured_light_and_dark() {
    let _theme = ThemeGuard::keep();
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Projects")).expect("fixture subfolder");
    let test = TestWindow::open(&fixture.uri_of("Projects"));
    test.activate("pin-folder", None);
    wait_until("the pin", || {
        test.window.sidebar().labels().contains(&"Projects".to_owned())
    });
    test.window.navigate(&fixture.uri()).expect("the fixture");
    test.wait_for_listing("the fixture");
    // Tall enough to show the pane's foot below This PC and Network, and
    // the menus opened there whole.
    test.window.set_default_size(960, 900);
    wait_until("the taller window", || test.window.height() >= 860);
    let rows = [
        ("this-pc", "This PC"),
        ("network", "Network"),
        ("local-disk", "Local Disk"),
        ("pinned", "Projects"),
        ("recycle-bin", "Recycle Bin"),
    ];
    for theme in ["light", "dark"] {
        test.activate("theme", Some(theme));
        capture(&test.window, &format!("native-sidebar-{theme}.png"));
        test.window.folder_model().select_only(0);
        test.window.right_click(Some(0));
        let file_menu = test.window.context_menu();
        capture_with_menus(&test.window, &format!("native-menu-file-{theme}.png"));
        file_menu.popdown();
        wait_until("the file menu to close", || !file_menu.is_mapped());
        for (name, label) in rows {
            wait_for_frames(&test.window, 3);
            let menu = test.window.sidebar().right_click_row(label);
            capture_with_menus(&test.window, &format!("native-menu-{name}-{theme}.png"));
            if name == "this-pc" {
                menu.click_row("Show more options");
                wait_until("the classic menu", || {
                    menu.style() == MenuStyle::Classic && menu.is_mapped()
                });
                capture_with_menus(&test.window, &format!("native-menu-this-pc-classic-{theme}.png"));
            }
            menu.popdown();
            wait_until("the menu to close", || !menu.is_mapped());
        }
    }
}

/// With the desktop's file history off, Recent files leaves the sidebar
/// and the app forgets the files it recorded; it comes back with the
/// history. Runs only on the in-memory settings backend of the test
/// session, never on the user's.
///
/// parity: SAFE-022
#[gtk::test]
fn recent_files_follow_the_desktop_history_setting() {
    if std::env::var("GSETTINGS_BACKEND").as_deref() != Ok("memory") {
        return;
    }
    let Some(privacy) = gtk::gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup("org.gnome.desktop.privacy", true))
        .map(|_| gtk::gio::Settings::new("org.gnome.desktop.privacy"))
    else {
        return;
    };
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let opened = ox_core::settings::RecentEntry {
        uri: fixture.uri_of("Notes 2.txt"),
        name: "Notes 2.txt".to_owned(),
        type_label: "Text".to_owned(),
        is_dir: false,
        size: 20,
        modified: 1,
        opened: Some(1),
    };
    Settings::open(test.settings_directory())
        .remember_open(opened)
        .expect("the test settings take it");
    test.context.reload_settings();
    let recent_files = || test.context.settings_data().recent.len();
    wait_until("the recent file to be read", || recent_files() == 1);
    let shows_recent = || {
        test.window
            .sidebar()
            .labels()
            .contains(&"Recent files".to_owned())
    };
    wait_for_frames(&test.window, 3);
    let menu = test.window.sidebar().right_click_row("Recent files");
    let labels = menu.row_labels();
    menu.popdown();

    privacy
        .set_boolean("remember-recent-files", false)
        .expect("the memory backend takes it");
    wait_until("Recent files to leave the sidebar", || !shows_recent());
    wait_until("the recent file to be forgotten", || recent_files() == 0);
    privacy.reset("remember-recent-files");
    wait_until("Recent files to come back", shows_recent);

    assert!(labels.contains(&"Clear recent files".to_owned()), "{labels:?}");
}

/// The Recent files row opens GIO's `recent:///`, which lists the files
/// the desktop used lately; a row's menu has Windows' Open file location,
/// which opens the file's folder with it selected.
///
/// parity: SIDE-026
#[gtk::test]
fn recent_files_opens_and_open_file_location_selects_the_file_in_its_folder() {
    use super::context_menus::position_of;
    use crate::app_context::add_to_desktop_history;
    use ox_core::location::RECENT_URI;

    super::file_ops_support::require_private_trash();
    let schemes = gtk::gio::Vfs::default().supported_uri_schemes();
    assert!(
        schemes.iter().any(|scheme| scheme == "recent"),
        "this test needs GVfs with its Recent backend; found {schemes:?}"
    );
    let fixture = Fixture::standard();
    fs::write(fixture.path("Documents/plan.txt"), b"Synthetic plan\n").expect("fixture file");
    let test = TestWindow::open(&fixture.uri());
    add_to_desktop_history(&fixture.uri_of("Documents/plan.txt"), "text/plain");

    assert!(row_named(&test, "Recent files").activate());
    wait_until("Recent files", || {
        test.window.current_uri().as_deref() == Some(RECENT_URI) && !test.window.is_loading()
    });
    wait_until("the recent file", || test.names() == ["plan.txt"]);
    test.window.right_click(Some(position_of(&test, "plan.txt")));
    let menu = test.window.context_menu();
    let rows = menu.row_labels();
    assert!(rows.contains(&"Open".to_owned()), "{rows:?}");
    assert!(rows.contains(&"Open file location".to_owned()), "{rows:?}");
    menu.popdown();

    test.activate("open-file-location", None);

    test.wait_for_listing("the file's folder");
    assert_eq!(test.window.current_uri(), Some(fixture.uri_of("Documents")));
    assert_eq!(test.selected_names(), ["plan.txt"]);
}

/// Recent locations lists the folders of the desktop's recently used list
/// that still exist, honours the desktop's "remember recent files"
/// setting, and its Clear forgets them.
///
/// parity: SIDE-026
#[gtk::test]
fn recent_locations_lists_visited_folders_and_clear_forgets_them() {
    use crate::app_context::add_to_desktop_history;
    use crate::folder_view::recent_locations::recent_folder_uris;
    use ox_core::integration::FOLDER_CONTENT_TYPE;
    use ox_core::location::RECENT_LOCATIONS_URI;

    super::file_ops_support::require_private_trash();
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Projects")).expect("fixture subfolder");
    let test = TestWindow::open(&fixture.uri());
    assert!(test
        .window
        .sidebar()
        .labels()
        .contains(&"Recent locations".to_owned()));
    add_to_desktop_history(&fixture.uri_of("Documents"), FOLDER_CONTENT_TYPE);
    add_to_desktop_history(&fixture.uri_of("Projects"), FOLDER_CONTENT_TYPE);
    add_to_desktop_history(&fixture.uri_of("Notes 2.txt"), "text/plain");

    test.activate("go-to", Some(RECENT_LOCATIONS_URI));
    wait_until("Recent locations", || {
        test.window.current_uri().as_deref() == Some(RECENT_LOCATIONS_URI) && !test.window.is_loading()
    });
    wait_until("the recent folders", || {
        let names = test.names();
        names.contains(&"Documents".to_owned()) && names.contains(&"Projects".to_owned())
    });
    assert!(
        !test.names().contains(&"Notes 2.txt".to_owned()),
        "files are not locations"
    );
    let settings = gtk::Settings::default().expect("the display's settings");
    settings.set_gtk_recent_files_enabled(false);
    let while_private = recent_folder_uris();
    settings.set_gtk_recent_files_enabled(true);
    test.activate("clear-recent-locations", None);

    assert!(
        while_private.is_empty(),
        "the desktop's privacy setting is honoured"
    );
    assert!(recent_folder_uris().is_empty());
    wait_until("the cleared list", || test.names().is_empty());
}

/// The Recycle Bin's menu is as wide as its longest row, so "Hide section
/// “Recent files and Recycle Bin”" reads in full rather than cut off.
///
/// parity: SIDE-010
#[gtk::test]
fn the_recycle_bin_menu_is_as_wide_as_its_longest_row() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    let sidebar = test.window.sidebar();
    wait_for_frames(&test.window, 3);

    let menu = sidebar.right_click_row("Recycle Bin");
    wait_for_frames(&test.window, 3);
    let labels = descendants::<gtk::Label>(&menu);
    let menu_width = menu.width();
    menu.popdown();

    let hide_section = labels
        .iter()
        .find(|label| label.label().starts_with("Hide section"))
        .expect("the Hide section row");
    assert!(
        !hide_section.layout().is_ellipsized(),
        "{:?} is cut off in a menu {menu_width} pixels wide",
        hide_section.label()
    );
}

#[gtk::test]
fn connected_network_row_shows_capacity_bar_when_enabled_and_disconnected_does_not() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    wait_for_frames(&test.window, 3);
    let sidebar = test.window.sidebar();
    sidebar.set_capacity_bars(true);

    let mount_entry = SidebarEntry {
        section: Section::ThisPc,
        level: RowLevel::Child,
        label: "Mounted Share".into(),
        icon: Art::SHARE,
        target: RowTarget::Location(fixture.uri()),
        tooltip: fixture.root().to_string_lossy().into_owned(),
        pinned: false,
        menu: Some(PlaceMenu::Network(ox_core::places::NetworkLocation {
            uri: fixture.uri(),
            label: "Mounted Share".into(),
            is_saved: false,
            is_connected: true,
            kind: ox_core::places::NetworkKind::Mount,
        })),
        eject: None,
        expander: None,
    };
    let disconnected_entry = SidebarEntry {
        section: Section::ThisPc,
        level: RowLevel::Child,
        label: "Offline Share".into(),
        icon: Art::SHARE,
        target: RowTarget::Location("smb://example.invalid/offline".into()),
        tooltip: "\\\\example.invalid\\offline".into(),
        pinned: false,
        menu: Some(PlaceMenu::Network(ox_core::places::NetworkLocation {
            uri: "smb://example.invalid/offline".into(),
            label: "Offline Share".into(),
            is_saved: true,
            is_connected: false,
            kind: ox_core::places::NetworkKind::Share,
        })),
        eject: None,
        expander: None,
    };
    sidebar.set_entries(vec![mount_entry, disconnected_entry]);

    wait_until("Mounted Share 的容量条", || {
        let bars = descendants::<gtk::ProgressBar>(&row_named(&test, "Mounted Share"));
        bars.iter().any(|bar| bar.has_css_class("capacity"))
    });
    wait_for_frames(&test.window, 2);
    let offline_bars = descendants::<gtk::ProgressBar>(&row_named(&test, "Offline Share"));
    assert!(
        offline_bars.is_empty(),
        "未连接的共享不应显示容量条: {offline_bars:?}"
    );
}

#[gtk::test]
fn fstab_mount_appears_once_in_sidebar_and_under_network_locations_on_this_pc() {
    use ox_core::places::StableMount;

    let fixture = Fixture::standard();
    let mount_dir = fixture.path("nas-mount");
    fs::create_dir(&mount_dir).expect("mount dir");
    let mount_uri = ox_core::location::file_uri(&mount_dir);

    let test = TestWindow::open(Page::ThisPc.uri());
    // 等启动时的卷监视器与初始 mountinfo 刷新完成，避免后台回调覆盖测试注入的挂载状态。
    wait_until("volume monitor ready", || {
        crate::volume_monitor::ready().is_some()
    });
    wait_for_frames(&test.window, 3);

    // 模拟 GIO 卷监视器同时暴露该 fstab 挂载，以及后台读取到的 stable_mounts。
    test.window.imp().volumes.replace(vec![crate::volumes::VolumeRow {
        label: "nas-mount".into(),
        kind: crate::volumes::VolumeKind::Drive,
        state: crate::volumes::VolumeState::Mounted {
            uri: mount_uri.clone(),
            controls: crate::volumes::MountControls::UNMOUNTABLE,
        },
    }]);
    test.context.network().replace_stable_mounts(vec![StableMount {
        path: mount_dir,
        label: String::new(),
        filesystem: "cifs".into(),
    }]);
    test.window.render_places();

    wait_until("fstab 挂载在侧边栏和此电脑显示", || {
        let labels = test.window.sidebar().labels();
        labels.iter().filter(|l| l.as_str() == "nas-mount").count() == 1
    });

    // 侧边栏只出现一次且带弹出按钮和容量条。
    let sidebar_rows = test.window.sidebar().entries_for_tests();
    let nas_entries: Vec<_> = sidebar_rows
        .iter()
        .filter(|entry| entry.label == "nas-mount")
        .collect();
    assert_eq!(nas_entries.len(), 1);
    assert!(nas_entries[0].eject.is_some());
    assert!(matches!(nas_entries[0].icon, Art::Network(_)));
    wait_until("侧边栏 fstab 行容量条", || {
        descendants::<gtk::ProgressBar>(&row_named(&test, "nas-mount"))
            .iter()
            .any(|bar| bar.has_css_class("capacity"))
    });

    // 此电脑“网络位置”分组包含它，而“设备和驱动器”不包含它。
    let landing = test.window.folder_pane().landing();
    assert_eq!(
        landing::section_titles(landing),
        ["Devices and drives", "Network locations"]
    );
    let groups = landing::tile_groups(landing);
    assert_eq!(groups.len(), 2);
    let drive_names: Vec<_> = groups[0]
        .1
        .iter()
        .map(|tile| tile.widget_name().to_string())
        .collect();
    let network_names: Vec<_> = groups[1]
        .1
        .iter()
        .map(|tile| tile.widget_name().to_string())
        .collect();
    assert!(!drive_names.contains(&mount_uri), "{drive_names:?}");
    assert!(network_names.contains(&mount_uri), "{network_names:?}");
    wait_until("此电脑网络磁贴容量条", || {
        descendants::<gtk::ProgressBar>(&groups[1].1[0])
            .iter()
            .any(|bar| bar.has_css_class("capacity"))
    });

    // 右键菜单包含“Disconnect”。
    let menu = test.window.sidebar().right_click_row("nas-mount");
    let labels = menu.row_labels();
    menu.popdown();
    assert!(labels.contains(&"Disconnect".to_owned()), "{labels:?}");
}
