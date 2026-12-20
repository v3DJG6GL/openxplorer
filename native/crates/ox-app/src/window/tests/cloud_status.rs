// SPDX-License-Identifier: AGPL-3.0-only
//! Sync status in a folder a cloud client keeps (DEV-017): the Status
//! column, the emblems over icons and the menus' "Always keep on this
//! device" and "Free up space". The folder is treated as an `OpenVFS`
//! mount, which no test can mount, and reached through a link, as a
//! `~/Cloud` link to the real folder; the client is a fake one on a socket
//! in a temporary folder: no test reaches a real client. A plain folder a
//! client syncs without virtual files is on no mount and has no
//! attributes.

use std::path::{Path, PathBuf};

use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use ox_core::cloud_files::sync::{register_for_tests, CloudStatus};
use ox_core::cloud_files::{self, Pin, PretendedMount};

use super::context_menus::position_of;
use super::details_pane::{names, value};
use crate::cloud_sync::fake_client::FakeClient;
use crate::cloud_sync::use_runtime_dir_for_tests;
use crate::folder_view::cells::FileCell;
use crate::folder_view::details::shown_cloud_icons;
use crate::folder_view::item::FileItem;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{descendants, settle, wait_until, Fixture, TestWindow};

/// The registration's owner, a fictional client.
const OWNER: &str = "ExampleCloud:00000000-0000-4000-8000-000000000042";

/// A decomposed name (an e and a combining acute accent), which the
/// client would compose before reading it.
const DECOMPOSED: &str = "Cafe\u{301}.txt";

/// A cloud folder: its fixture, the mount pretended on its real folder
/// "Real cloud", and "Cloud", a link to it, which the tests open.
struct CloudFixture {
    fixture: Fixture,
    _mount: PretendedMount,
}

impl CloudFixture {
    /// The real folder.
    fn real(&self) -> PathBuf {
        std::fs::canonicalize(self.fixture.path("Real cloud")).expect("a real path")
    }

    /// The real path of the item `name` in it.
    fn real_of(&self, name: &str) -> PathBuf {
        self.real().join(name)
    }

    /// The location of the folder through its link, or of `name` in it.
    fn uri(&self, name: Option<&str>) -> String {
        let link = self.fixture.path("Cloud");
        ox_core::location::file_uri(&name.map_or(link.clone(), |name| link.join(name)))
    }
}

/// "Real cloud", treated as an `OpenVFS` mount and reached through the
/// link "Cloud": "Agenda.txt" is here, "Minutes.txt" online only,
/// "Budget.ods" always kept here, the folders "Photos" kept here always
/// and "Reports" not chosen, "Kept" kept here always with "Inside.txt",
/// which inherits that, and a file with a decomposed name. `None` where
/// the temporary folder keeps no user attributes.
fn cloud_fixture() -> Option<CloudFixture> {
    let fixture = Fixture::empty();
    if !ox_core::tags::keeps_user_attributes(fixture.root()) {
        return None;
    }
    let real = fixture.path("Real cloud");
    for folder in ["Photos", "Reports", "Kept"] {
        std::fs::create_dir_all(real.join(folder)).expect("a folder");
    }
    for name in [
        "Agenda.txt",
        "Minutes.txt",
        "Budget.ods",
        DECOMPOSED,
        "Kept/Inside.txt",
    ] {
        std::fs::write(real.join(name), "Synthetic test data\n").expect("a file");
    }
    std::os::unix::fs::symlink(&real, fixture.path("Cloud")).expect("a link");
    let mark = |name: &str, state, pin| {
        let path = if name.is_empty() {
            real.clone()
        } else {
            real.join(name)
        };
        cloud_files::mark_for_tests(&path, state, pin).expect("attribute");
    };
    mark("", 0, 0);
    mark("Agenda.txt", 0, 3);
    mark("Minutes.txt", 1, 3);
    mark("Budget.ods", 0, 2);
    mark(DECOMPOSED, 0, 3);
    mark("Photos", 0, 2);
    mark("Reports", 0, 3);
    mark("Kept", 0, 2);
    mark("Kept/Inside.txt", 0, 3);
    let mount = cloud_files::pretend_openvfs_mount(&real);
    Some(CloudFixture {
        fixture,
        _mount: mount,
    })
}

/// The Status column's text for `name`.
fn status_of(test: &TestWindow, name: &str) -> String {
    let details = test.window.folder_pane().details();
    let texts = details.cell_texts(SortColumn::Status, 100);
    let at = test
        .names()
        .iter()
        .position(|shown| shown == name)
        .expect("listed");
    texts[at].clone()
}

/// The icons of every Status cell on screen.
fn status_icons(test: &TestWindow) -> Vec<Vec<String>> {
    let view = test.window.folder_pane().view_widget();
    descendants::<gtk::Box>(&view)
        .into_iter()
        .filter(|cell| cell.has_css_class("cloud-status") && cell.is_mapped())
        .map(|cell| shown_cloud_icons(cell.upcast_ref()))
        .collect()
}

/// The cloud emblems of the cells shown, by name.
fn emblems(test: &TestWindow, until: &str) -> Vec<(String, Option<CloudStatus>)> {
    let view = test.window.folder_pane().view_widget();
    wait_until("the cells to be bound", || {
        descendants::<FileCell>(&view)
            .iter()
            .any(|cell| cell.name() == until)
    });
    descendants::<FileCell>(&view)
        .iter()
        .map(|cell| (cell.name(), cell.emblems().cloud))
        .collect()
}

/// A client on a socket in `runtime` that registers only the folder's
/// real path, as a client knows nothing of links, and answers from
/// `answers` by name.
fn client_of(
    cloud: &CloudFixture,
    runtime: &Path,
    answers: &'static [(&'static str, &'static str)],
) -> FakeClient {
    FakeClient::start(runtime, "ExampleCloud", vec![cloud.real()], move |path| {
        answers
            .iter()
            .find(|(name, _)| path.ends_with(&format!("/{name}")))
            .map(|(_, status)| (*status).to_owned())
    })
}

/// Without a client, each item shows the state its attribute gives,
/// through the link too: the Status column shows, with an icon and its
/// name; a folder shows a status only when the user chose one, and an
/// item that inherits its folder's choice shows that. Details rows carry
/// no cloud emblem while the column shows, icon views do; a folder
/// elsewhere shows no Status column.
///
/// parity: DEV-017
#[gtk::test]
fn a_cloud_folder_shows_each_items_status_from_its_attribute() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let test = TestWindow::open(&cloud.uri(None));
    super::support::show_file_name_extensions(&test);
    let details = test.window.folder_pane().details();
    wait_until("the Status column", || details.shows_cloud_status_column());
    assert_eq!(status_of(&test, "Agenda.txt"), "Available on this device");
    assert_eq!(status_of(&test, "Minutes.txt"), "Available when online");
    assert_eq!(status_of(&test, "Budget.ods"), "Always available on this device");
    assert_eq!(status_of(&test, "Photos"), "Always available on this device");
    assert_eq!(
        status_of(&test, "Reports"),
        "",
        "a folder the user chose nothing for"
    );
    wait_until("the status icons", || status_icons(&test).len() >= 5);
    let icons: Vec<String> = status_icons(&test).into_iter().flatten().collect();
    assert!(icons.contains(&"ox-cloud-status-online-16-symbolic".to_owned()));
    assert!(icons.contains(&"ox-cloud-status-local-16-symbolic".to_owned()));
    assert!(icons.contains(&"ox-cloud-status-pinned-16-symbolic".to_owned()));
    for (name, emblem) in emblems(&test, "Minutes.txt") {
        assert_eq!(emblem, None, "{name}: the Status column shows it");
    }

    test.activate("view", Some("large"));
    for (name, emblem) in emblems(&test, "Minutes.txt") {
        let expected = match name.as_str() {
            "Agenda.txt" | DECOMPOSED => Some(CloudStatus::Local),
            "Minutes.txt" => Some(CloudStatus::OnlineOnly),
            "Reports" => None,
            _ => Some(CloudStatus::AlwaysLocal),
        };
        assert_eq!(emblem, expected, "{name}");
    }
    test.activate("view", Some("details"));

    test.window
        .navigate(&cloud.uri(Some("Kept")))
        .expect("the folder opens");
    wait_until("the inherited choice", || {
        test.names() == ["Inside.txt"] && status_of(&test, "Inside.txt") == "Always available on this device"
    });

    let elsewhere = Fixture::standard();
    test.window.navigate(&elsewhere.uri()).expect("the folder opens");
    wait_until("the Status column to hide", || {
        !details.shows_cloud_status_column() && !test.names().is_empty()
    });
}

/// With the folder's client on its socket, which knows the folder by its
/// real path: the app asks it for each item's status under that path,
/// shows syncing, waiting, shared and errors as it reports them, and a
/// folder it calls in step shows none; an item whose status changes has
/// its attribute read again. The menus offer "Always keep on this device"
/// (checked while kept so, by the item or its folder) and "Free up
/// space", which send their commands under the real paths; a name the
/// client cannot be given is refused, and the window says so.
///
/// parity: DEV-017
#[gtk::test]
fn a_cloud_folders_client_reports_statuses_and_takes_commands() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    register_for_tests(&cloud.real(), OWNER).expect("registered");
    let client = client_of(
        &cloud,
        runtime.path(),
        &[
            ("Minutes.txt", "SYNC"),
            ("Agenda.txt", "OK+SWM"),
            ("Budget.ods", "NEW"),
            ("Reports", "OK"),
            ("Photos", "OK"),
        ],
    );

    let test = TestWindow::open(&cloud.uri(None));
    super::support::show_file_name_extensions(&test);
    wait_until("the reported statuses", || {
        status_of(&test, "Minutes.txt") == "Syncing"
    });
    assert_eq!(status_of(&test, "Agenda.txt"), "Available on this device, Shared");
    assert_eq!(status_of(&test, "Budget.ods"), "Sync pending");
    assert_eq!(
        status_of(&test, "Reports"),
        "",
        "in step, but it may hold files online only"
    );
    let asked = client.lines();
    for name in ["Agenda.txt", "Minutes.txt", "Budget.ods", "Photos"] {
        let line = format!("RETRIEVE_FILE_STATUS:{}", cloud.real_of(name).display());
        assert!(asked.contains(&line), "{line}: {asked:?}");
    }
    assert!(
        asked.iter().all(|line| !line.contains("/Cloud/")),
        "never the link's path: {asked:?}"
    );

    let agenda = cloud.real_of("Agenda.txt");
    assert!(client.push(&format!("STATUS:ERROR:{}", agenda.display())));
    wait_until("the pushed error", || {
        status_of(&test, "Agenda.txt") == "Sync error"
    });
    wait_until("the error's icon", || {
        status_icons(&test).iter().any(|icons| {
            icons
                .first()
                .is_some_and(|icon| icon == "ox-cloud-status-error-16-symbolic")
        })
    });
    // The download ended: the client says so, and the attribute, read
    // again, says the file is here.
    let minutes = cloud.real_of("Minutes.txt");
    cloud_files::mark_for_tests(&minutes, 0, 3).expect("attribute");
    assert!(client.push(&format!("STATUS:OK:{}", minutes.display())));
    wait_until("the downloaded file", || {
        status_of(&test, "Minutes.txt") == "Available on this device"
    });

    // A file kept here always: the entry is checked and says how to undo it.
    test.window.right_click(Some(position_of(&test, "Budget.ods")));
    let menu = test.window.context_menu();
    let rows = menu.row_labels();
    assert!(
        rows.contains(&"Always keep on this device".to_owned()),
        "{rows:?}"
    );
    assert!(rows.contains(&"Free up space".to_owned()));
    assert!(menu
        .checked_labels()
        .contains(&"Always keep on this device".to_owned()));
    menu.click_row("Free up space");
    settle();
    let budget = cloud.real_of("Budget.ods");
    wait_until("Free up space to reach the client", || {
        client
            .lines()
            .contains(&format!("MAKE_ONLINE_ONLY:{}", budget.display()))
    });

    test.window.right_click(Some(position_of(&test, "Minutes.txt")));
    let menu = test.window.context_menu();
    assert!(!menu
        .checked_labels()
        .contains(&"Always keep on this device".to_owned()));
    menu.click_row("Always keep on this device");
    settle();
    wait_until("Always keep on this device to reach the client", || {
        client
            .lines()
            .contains(&format!("MAKE_AVAILABLE_LOCALLY:{}", minutes.display()))
    });

    // A name the client would compose before reading it is not sent.
    test.window.right_click(Some(position_of(&test, DECOMPOSED)));
    test.window.context_menu().click_row("Free up space");
    settle();
    wait_until("the refusal", || test.window.shown_message().contains(DECOMPOSED));
    assert!(client.lines().iter().all(|line| !line.contains("Cafe")));

    // In a folder kept here always, an item that inherits it shows checked
    // and grayed, as one kept here itself.
    test.window
        .navigate(&cloud.uri(Some("Kept")))
        .expect("the folder opens");
    wait_until("the folder kept here", || {
        test.names() == ["Inside.txt"] && status_of(&test, "Inside.txt") == "Always available on this device"
    });
    let kept_checked_and_grayed = || {
        test.window.right_click(Some(position_of(&test, "Inside.txt")));
        let menu = test.window.context_menu();
        assert!(menu
            .checked_labels()
            .contains(&"Always keep on this device".to_owned()));
        assert!(menu.disabled_reason_of("Always keep on this device").is_some());
        menu.popdown();
        settle();
    };
    kept_checked_and_grayed();

    // An item a reload or a listing brings in new has the folder's choice
    // and what the client said at once, before the folder is read again.
    let id = test.window.imp().session.borrow().active_id().expect("a tab");
    let store = test.window.tab_store(id).expect("its items");
    let listed = store.item(0).and_downcast::<FileItem>().expect("an item");
    let fresh = FileItem::new(listed.entry().clone());
    assert_ne!(fresh.cloud_pin(), Some(Pin::AlwaysLocal), "not yet");
    test.window.give_cloud_state_to(id, std::slice::from_ref(&fresh));
    assert_eq!(fresh.cloud_pin(), Some(Pin::AlwaysLocal));
    let merged = FileItem::new(listed.entry().clone());
    store.splice(0, 1, std::slice::from_ref(&merged));
    test.window.keep_cloud_state_after_reload(id);
    assert_eq!(merged.cloud_pin(), Some(Pin::AlwaysLocal));
    assert_eq!(status_of(&test, "Inside.txt"), "Always available on this device");
    kept_checked_and_grayed();

    // So does a reload, which keeps the status shown.
    std::fs::write(cloud.real_of("Kept/Inside.txt"), "Synthetic test data, longer\n").expect("a change");
    test.activate("refresh", None);
    wait_until("the reload", || {
        let item = store.item(0).and_downcast::<FileItem>().expect("an item");
        item != merged && item.cloud_pin() == Some(Pin::AlwaysLocal)
    });
    assert_eq!(status_of(&test, "Inside.txt"), "Always available on this device");
    kept_checked_and_grayed();

    // Once the client is gone, the menus offer neither, and the states
    // the attributes give stay.
    client.quit();
    wait_until("the client to be gone", || {
        crate::cloud_sync::owner_of(&minutes).is_none()
    });
    test.window.right_click(Some(position_of(&test, "Inside.txt")));
    let menu = test.window.context_menu();
    assert!(!menu.row_labels().contains(&"Free up space".to_owned()));
    menu.popdown();
    settle();
    use_runtime_dir_for_tests(None);
}

/// A client started after the folder was opened, or started again, is
/// found without moving to another folder, and asked for the statuses of
/// the folder shown.
///
/// parity: DEV-017
#[gtk::test]
fn a_client_started_later_or_again_is_found() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    register_for_tests(&cloud.real(), OWNER).expect("registered");
    let test = TestWindow::open(&cloud.uri(None));
    super::support::show_file_name_extensions(&test);
    let details = test.window.folder_pane().details();
    wait_until("the Status column", || details.shows_cloud_status_column());
    assert_eq!(status_of(&test, "Minutes.txt"), "Available when online");

    let client = client_of(&cloud, runtime.path(), &[("Minutes.txt", "SYNC")]);
    wait_until("the client started later", || {
        status_of(&test, "Minutes.txt") == "Syncing"
    });
    client.quit();
    wait_until("the client to be gone", || {
        status_of(&test, "Minutes.txt") == "Available when online"
    });

    let again = client_of(&cloud, runtime.path(), &[("Minutes.txt", "ERROR")]);
    wait_until("the client started again", || {
        status_of(&test, "Minutes.txt") == "Sync error"
    });
    again.quit();
    settle();
    use_runtime_dir_for_tests(None);
}

/// The statuses of a folder of more items than are asked for at once are
/// asked for in parts, all of them, not only the first part.
///
/// parity: DEV-017
#[gtk::test]
fn a_large_cloud_folder_is_asked_for_in_parts() {
    const COUNT: usize = 5_100;
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let many = cloud.real_of("Many");
    std::fs::create_dir(&many).expect("a folder");
    for index in 0..COUNT {
        std::fs::write(many.join(format!("File {index}.txt")), "").expect("a file");
    }
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    register_for_tests(&cloud.real(), OWNER).expect("registered");
    let client = client_of(&cloud, runtime.path(), &[]);
    let test = TestWindow::open(&cloud.uri(Some("Many")));
    let asked = || {
        client
            .lines()
            .iter()
            .filter(|line| line.starts_with("RETRIEVE_FILE_STATUS:") && line.contains("/Many/File "))
            .collect::<std::collections::HashSet<_>>()
            .len()
    };
    wait_until("every item asked for", || asked() == COUNT);
    drop(test);
    client.quit();
    settle();
    use_runtime_dir_for_tests(None);
}

/// A plain folder a client syncs without virtual files (`~/Documents`), on
/// no mount and with no attributes, which the client registered through a
/// link: once the client starts, after the folder was opened, the folder
/// shows the Status column; an item the client calls in step, file or
/// folder, is on this device and one it leaves out is not synced, asked
/// about under the client's own name for the folder. The menus offer
/// neither "Always keep on this device" nor "Free up space", which are for
/// virtual files only. With Settings' "Show the Status column in folders
/// synced without virtual files" off, as in Windows, the column hides and
/// the Details rows' emblems show the status. Once the client quits, the
/// folder is a plain one again: the column hides and the icons carry no
/// status.
///
/// parity: DEV-017
#[gtk::test]
fn a_plain_folder_a_client_syncs_shows_its_status() {
    let fixture = Fixture::empty();
    let real = fixture.path("Data").join("Documents");
    std::fs::create_dir_all(real.join("Photos")).expect("a folder");
    for name in ["Report.odt", "Notes.txt", "Draft.txt"] {
        std::fs::write(real.join(name), "Synthetic test data\n").expect("a file");
    }
    let named = fixture.path("Documents");
    std::os::unix::fs::symlink(&real, &named).expect("a link");
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));

    let test = TestWindow::open(&ox_core::location::file_uri(&named));
    super::support::show_file_name_extensions(&test);
    let details = test.window.folder_pane().details();
    wait_until("the listing", || test.names().contains(&"Report.odt".to_owned()));
    settle();
    assert!(!details.shows_cloud_status_column(), "no client yet");

    // One of the ownCloud family's clients, found through no mount, which
    // names the folder by the link it was set up with.
    let client = FakeClient::start(runtime.path(), "Nextcloud", vec![named.clone()], |path| {
        let status = if path.ends_with("/Notes.txt") {
            "IGNORE"
        } else if path.ends_with("/Draft.txt") {
            "NOP"
        } else {
            "OK"
        };
        Some(status.to_owned())
    });
    wait_until("the Status column", || details.shows_cloud_status_column());
    let asked_for = |name: &str| format!("RETRIEVE_FILE_STATUS:{}", named.join(name).display());
    wait_until("every item asked about", || {
        let asked = client.lines();
        ["Report.odt", "Notes.txt", "Draft.txt", "Photos"]
            .iter()
            .all(|name| asked.contains(&asked_for(name)))
    });
    // The client answered each before it recorded the question: once the
    // answer about Draft.txt is kept, every answer was shown.
    let draft = std::fs::canonicalize(real.join("Draft.txt")).expect("a real path");
    wait_until("the answer about Draft.txt", || {
        crate::cloud_sync::reported(&draft).is_some()
    });
    wait_until("the reported statuses", || {
        status_of(&test, "Notes.txt") == "Not synced"
            && status_of(&test, "Report.odt") == "Available on this device"
            && status_of(&test, "Photos") == "Available on this device"
    });
    assert_eq!(
        status_of(&test, "Draft.txt"),
        "",
        "one the client knows nothing of"
    );
    let asked = client.lines();
    assert!(
        asked.iter().all(|line| !line.contains("/Data/")),
        "under the client's name for the folder: {asked:?}"
    );

    test.window.right_click(Some(position_of(&test, "Report.odt")));
    let menu = test.window.context_menu();
    let rows = menu.row_labels();
    assert!(
        !rows.contains(&"Always keep on this device".to_owned()),
        "{rows:?}"
    );
    assert!(!rows.contains(&"Free up space".to_owned()), "{rows:?}");
    menu.popdown();
    settle();
    // The commands, from the keyboard or elsewhere, send nothing either.
    test.activate("keep-on-device", None);
    test.activate("free-up-space", None);
    settle();
    assert!(
        client.lines().iter().all(|line| !line.starts_with("MAKE_")),
        "no command for a plain folder"
    );

    // Off, as in Windows, the column hides and the emblems over the
    // Details rows' icons show the status instead.
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        classic_sync_status_column: Some(false),
        ..Default::default()
    });
    wait_until("the Status column to hide", || {
        !details.shows_cloud_status_column()
    });
    wait_until("the emblems in Details", || {
        emblems(&test, "Report.odt")
            .iter()
            .any(|(name, emblem)| name == "Report.odt" && *emblem == Some(CloudStatus::Local))
    });
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        classic_sync_status_column: Some(true),
        ..Default::default()
    });
    wait_until("the Status column again", || details.shows_cloud_status_column());

    client.quit();
    wait_until("the Status column to hide", || {
        !details.shows_cloud_status_column()
    });
    test.activate("view", Some("large"));
    for (name, emblem) in emblems(&test, "Report.odt") {
        assert_eq!(emblem, None, "{name}");
    }
    use_runtime_dir_for_tests(None);
}

/// The Details pane's row called `name`, if it shows one.
fn pane_value(test: &TestWindow, name: &str) -> Option<String> {
    value(&test.window.details_pane().shown_properties(), name).map(str::to_owned)
}

/// The names of the Details pane's rows, top to bottom.
fn pane_names(test: &TestWindow) -> Vec<String> {
    let rows = test.window.details_pane().shown_properties();
    names(&rows).into_iter().map(str::to_owned).collect()
}

/// Selects `name` alone and waits until the Details pane's "Availability
/// status" reads `expected`.
fn select_and_expect(test: &TestWindow, name: &str, expected: Option<&str>) {
    test.select_named(name);
    let shown = || {
        pane_value(test, AVAILABILITY).as_deref() == expected && pane_names(test).contains(&"Type".to_owned())
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while !shown() && std::time::Instant::now() < deadline {
        settle();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let pane = test.window.details_pane();
    assert!(
        shown(),
        "{name}'s availability status, {expected:?}: the pane shows {:?} for {:?}, \
         visible {}, mode {:?}, selected {:?}",
        pane.shown_properties()
            .iter()
            .map(|row| format!("{}: {}", row.name, row.value))
            .collect::<Vec<_>>(),
        pane.shown_name(),
        pane.is_visible(),
        pane.mode(),
        test.selected_names(),
    );
}

/// Opens the Properties of `name`, shown with its extension, on its
/// Details tab, and returns its window.
fn open_details_tab(test: &TestWindow, name: &str) -> crate::properties::PropertiesWindow {
    test.select_named(name);
    test.activate("properties", None);
    let window = test.wait_for_properties(&format!("{name} Properties"));
    wait_until("the window to show", || window.is_mapped());
    settle();
    window.select_tab("details");
    window
}

/// Whether the Details tab of `window` shows the line `line` (`Name:
/// value`), once it is filled.
fn details_tab_shows(window: &crate::properties::PropertiesWindow, line: &str) -> bool {
    super::details_tab::lines(window)
        .iter()
        .any(|shown| shown == line)
}

/// Turns Settings' "Show the Status column in folders synced without
/// virtual files" on or off, once the file name extensions and the
/// Details pane shown are saved, so the saves do not cross: the window
/// follows the settings file read again.
fn show_classic_sync_status(test: &TestWindow, on: bool) {
    wait_until("the extensions and the pane to be saved", || {
        let saved = test.window.context().settings_data().preferences;
        saved.show_extensions && saved.show_details_pane
    });
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        classic_sync_status_column: Some(on),
        ..Default::default()
    });
}

const AVAILABILITY: &str = "Availability status";
const SHARING: &str = "Sharing status";

/// Without a client, the Details pane names each item's sync state as the
/// Status column does, from its attribute, after Windows' own rows:
/// "Availability status" reads "Available on this device", "Available
/// when online" or "Always available on this device", an item that
/// inherits its folder's choice takes it, and a folder the user chose
/// nothing for has no such row; nothing is shared. Several items have no
/// rows at all, as for the other properties; a folder elsewhere names no
/// state. Properties' Details tab names it too, its folder's choice
/// included.
///
/// parity: DEV-017, PROP-009, PROP-034
#[gtk::test]
fn the_details_pane_names_each_items_availability_status() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let test = TestWindow::open(&cloud.uri(None));
    super::support::show_file_name_extensions(&test);
    test.open_details_pane();
    wait_until("the Details pane", || test.window.details_pane().is_visible());
    wait_until("the Status column", || {
        test.window.folder_pane().details().shows_cloud_status_column()
    });

    select_and_expect(&test, "Agenda.txt", Some("Available on this device"));
    let names = pane_names(&test);
    assert_eq!(
        names.last().map(String::as_str),
        Some(AVAILABILITY),
        "after Windows' own rows: {names:?}"
    );
    let modified = names.iter().position(|name| name == "Date modified");
    assert!(modified.is_some(), "{names:?}");
    assert_eq!(pane_value(&test, SHARING), None, "nothing is shared");
    select_and_expect(&test, "Minutes.txt", Some("Available when online"));
    select_and_expect(&test, "Budget.ods", Some("Always available on this device"));
    select_and_expect(&test, "Photos", Some("Always available on this device"));
    select_and_expect(&test, "Reports", None);

    super::file_ops_support::select_names(&test, &["Agenda.txt", "Budget.ods"]);
    wait_until("several items", || {
        test.window.details_pane().shown_name() == "2 items selected"
    });
    assert_eq!(
        pane_value(&test, AVAILABILITY),
        None,
        "several items have no rows"
    );

    let properties = open_details_tab(&test, "Minutes.txt");
    wait_until("the Details tab's availability", || {
        details_tab_shows(&properties, "Availability status: Available when online")
    });
    properties.close();

    test.window
        .navigate(&cloud.uri(Some("Kept")))
        .expect("the folder opens");
    wait_until("the listing", || test.names() == ["Inside.txt"]);
    select_and_expect(&test, "Inside.txt", Some("Always available on this device"));
    let properties = open_details_tab(&test, "Inside.txt");
    wait_until("the folder's choice in the Details tab", || {
        details_tab_shows(
            &properties,
            "Availability status: Always available on this device",
        )
    });
    properties.close();

    let elsewhere = Fixture::standard();
    test.window.navigate(&elsewhere.uri()).expect("the folder opens");
    wait_until("the listing", || test.names().contains(&"Notes 2.txt".to_owned()));
    select_and_expect(&test, "Notes 2.txt", None);
    use_runtime_dir_for_tests(None);
}

/// With the folder's client running, the Details pane names what it says:
/// "Sharing status: Shared" under the availability of an item shared with
/// or by the user, "Not synced" for one it leaves out, and "Syncing"; and
/// it follows the client while the item stays selected, as the Status
/// column does: a download that ends, a sync error, a share. Properties'
/// Details tab names the same and follows it too. Once the client quits,
/// the attribute's state stays and nothing is shared.
///
/// parity: DEV-017, PROP-009, PROP-034
#[gtk::test]
fn the_details_pane_follows_what_the_client_says() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    register_for_tests(&cloud.real(), OWNER).expect("registered");
    let client = client_of(
        &cloud,
        runtime.path(),
        &[
            ("Agenda.txt", "OK+SWM"),
            ("Minutes.txt", "SYNC"),
            ("Budget.ods", "IGNORE"),
        ],
    );
    let test = TestWindow::open(&cloud.uri(None));
    super::support::show_file_name_extensions(&test);
    test.open_details_pane();
    wait_until("the Details pane", || test.window.details_pane().is_visible());
    wait_until("the reported statuses", || {
        status_of(&test, "Minutes.txt") == "Syncing"
    });

    select_and_expect(&test, "Agenda.txt", Some("Available on this device"));
    assert_eq!(pane_value(&test, SHARING).as_deref(), Some("Shared"));
    let names = pane_names(&test);
    assert_eq!(
        &names[names.len() - 2..],
        [AVAILABILITY, SHARING],
        "availability, then sharing, after Windows' own rows"
    );
    select_and_expect(&test, "Budget.ods", Some("Not synced"));
    select_and_expect(&test, "Minutes.txt", Some("Syncing"));

    // The download ends while the file stays selected.
    let minutes = cloud.real_of("Minutes.txt");
    cloud_files::mark_for_tests(&minutes, 0, 3).expect("attribute");
    assert!(client.push(&format!("STATUS:OK:{}", minutes.display())));
    wait_until("the downloaded file in the pane", || {
        pane_value(&test, AVAILABILITY).as_deref() == Some("Available on this device")
    });
    assert_eq!(test.selected_names(), ["Minutes.txt"]);
    // It is freed up again: the client syncs it, then calls it in step.
    assert!(client.push(&format!("STATUS:SYNC:{}", minutes.display())));
    wait_until("the sync in the pane", || {
        pane_value(&test, AVAILABILITY).as_deref() == Some("Syncing")
    });
    cloud_files::mark_for_tests(&minutes, 1, 3).expect("attribute");
    assert!(client.push(&format!("STATUS:OK:{}", minutes.display())));
    wait_until("the freed-up file in the pane", || {
        pane_value(&test, AVAILABILITY).as_deref() == Some("Available when online")
    });
    // Shared.
    assert!(client.push(&format!("STATUS:OK+SWM:{}", minutes.display())));
    wait_until("the share in the pane", || {
        pane_value(&test, SHARING).as_deref() == Some("Shared")
    });

    let properties = open_details_tab(&test, "Agenda.txt");
    wait_until("the Details tab's sync state", || {
        details_tab_shows(&properties, "Availability status: Available on this device")
            && details_tab_shows(&properties, "Sharing status: Shared")
    });
    let agenda = cloud.real_of("Agenda.txt");
    assert!(client.push(&format!("STATUS:ERROR:{}", agenda.display())));
    wait_until("the Details tab to follow the client", || {
        details_tab_shows(&properties, "Availability status: Sync error")
            && !details_tab_shows(&properties, "Sharing status: Shared")
    });
    properties.close();
    wait_until("the pane's error", || {
        test.window.details_pane().is_visible()
            && test.selected_names() == ["Agenda.txt"]
            && pane_value(&test, AVAILABILITY).as_deref() == Some("Sync error")
    });

    client.quit();
    wait_until("the attribute's state once the client is gone", || {
        pane_value(&test, AVAILABILITY).as_deref() == Some("Available on this device")
            && pane_value(&test, SHARING).is_none()
    });
    use_runtime_dir_for_tests(None);
}

/// In a plain folder a client syncs without virtual files, the Details
/// pane names an item's state while Settings' "Show the Status column in
/// folders synced without virtual files" is on, "Not synced" for one the
/// client leaves out, and none while it is off, as Pure Windows mode sets
/// it: Windows names only a Cloud Files provider's states. Properties'
/// Details tab follows the same setting. In a virtual files folder the
/// setting changes nothing.
///
/// parity: DEV-017, PROP-009
#[gtk::test]
fn a_plain_folders_sync_state_shows_in_the_details_pane_while_its_setting_is_on() {
    let fixture = Fixture::empty();
    let real = fixture.path("Documents");
    std::fs::create_dir_all(&real).expect("a folder");
    for name in ["Report.odt", "Notes.txt"] {
        std::fs::write(real.join(name), "Synthetic test data\n").expect("a file");
    }
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let client = FakeClient::start(runtime.path(), "Nextcloud", vec![real.clone()], |path| {
        Some(
            if path.ends_with("/Notes.txt") {
                "IGNORE"
            } else {
                "OK"
            }
            .to_owned(),
        )
    });
    let test = TestWindow::open(&ox_core::location::file_uri(&real));
    super::support::show_file_name_extensions(&test);
    test.open_details_pane();
    wait_until("the Details pane", || test.window.details_pane().is_visible());
    let details = test.window.folder_pane().details();
    wait_until("the Status column", || details.shows_cloud_status_column());
    wait_until("the reported statuses", || {
        status_of(&test, "Notes.txt") == "Not synced"
            && status_of(&test, "Report.odt") == "Available on this device"
    });

    select_and_expect(&test, "Notes.txt", Some("Not synced"));
    select_and_expect(&test, "Report.odt", Some("Available on this device"));
    let properties = open_details_tab(&test, "Report.odt");
    wait_until("the Details tab's availability", || {
        details_tab_shows(&properties, "Availability status: Available on this device")
    });
    properties.close();

    show_classic_sync_status(&test, false);
    wait_until("the row to go with the setting", || {
        pane_value(&test, AVAILABILITY).is_none() && pane_names(&test).contains(&"Type".to_owned())
    });
    let properties = open_details_tab(&test, "Report.odt");
    wait_until("the Details tab's rows", || {
        details_tab_shows(&properties, "Name: Report.odt")
    });
    assert!(
        super::details_tab::lines(&properties)
            .iter()
            .all(|line| !line.starts_with(AVAILABILITY)),
        "{:?}",
        super::details_tab::lines(&properties)
    );
    properties.close();

    show_classic_sync_status(&test, true);
    wait_until("the row again", || {
        pane_value(&test, AVAILABILITY).as_deref() == Some("Available on this device")
    });
    client.quit();
    wait_until("no state once the client is gone", || {
        pane_value(&test, AVAILABILITY).is_none()
    });
    use_runtime_dir_for_tests(None);
}

/// A virtual files folder names its items' states in the Details pane
/// with Settings' "Show the Status column in folders synced without
/// virtual files" off, as Pure Windows mode sets it: Windows' Details
/// pane names a Cloud Files provider's states.
///
/// parity: DEV-017, PROP-009
#[gtk::test]
fn a_virtual_files_folder_names_its_states_in_pure_windows_mode() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let test = TestWindow::open(&cloud.uri(None));
    super::support::show_file_name_extensions(&test);
    test.open_details_pane();
    wait_until("the Details pane", || test.window.details_pane().is_visible());
    wait_until("the Status column", || {
        test.window.folder_pane().details().shows_cloud_status_column()
    });
    show_classic_sync_status(&test, false);
    assert!(
        test.window.folder_pane().details().shows_cloud_status_column(),
        "the setting is for folders without virtual files"
    );
    select_and_expect(&test, "Minutes.txt", Some("Available when online"));
    use_runtime_dir_for_tests(None);
}

/// Properties' Details tab of a file that inherits its folder's choice
/// reads that choice again with the file's attribute once its client says
/// the file changed: a folder no longer kept always leaves the file
/// "Available on this device", not what the folder chose when the window
/// opened.
///
/// parity: DEV-017, PROP-034
#[gtk::test]
fn the_details_tab_reads_the_folders_choice_again() {
    let Some(cloud) = cloud_fixture() else {
        return;
    };
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    register_for_tests(&cloud.real(), OWNER).expect("registered");
    let client = client_of(&cloud, runtime.path(), &[("Inside.txt", "OK")]);
    let test = TestWindow::open(&cloud.uri(Some("Kept")));
    super::support::show_file_name_extensions(&test);
    wait_until("the listing", || test.names() == ["Inside.txt"]);
    let inside = cloud.real_of("Kept/Inside.txt");
    wait_until("the client's answer", || {
        crate::cloud_sync::reported(&inside).is_some()
    });
    let properties = open_details_tab(&test, "Inside.txt");
    wait_until("the folder's choice", || {
        details_tab_shows(
            &properties,
            "Availability status: Always available on this device",
        )
    });

    // The folder is no longer kept always: the client syncs the file,
    // then calls it in step.
    cloud_files::mark_for_tests(&cloud.real_of("Kept"), 0, 0).expect("attribute");
    assert!(client.push(&format!("STATUS:SYNC:{}", inside.display())));
    wait_until("the sync", || {
        details_tab_shows(&properties, "Availability status: Syncing")
    });
    assert!(client.push(&format!("STATUS:OK:{}", inside.display())));
    wait_until("the folder's new choice", || {
        details_tab_shows(&properties, "Availability status: Available on this device")
    });
    properties.close();
    client.quit();
    use_runtime_dir_for_tests(None);
}

/// Properties' Details tab of a file in a plain folder, opened while no
/// client runs, names the file's state once a client starts and claims
/// the folder (without virtual files), without being opened again: the
/// tab hears the client connect and asks it for the file's status.
///
/// parity: DEV-017, PROP-034
#[gtk::test]
fn the_details_tab_hears_a_client_that_starts_later() {
    let fixture = Fixture::empty();
    let real = fixture.path("Documents");
    std::fs::create_dir_all(&real).expect("a folder");
    std::fs::write(real.join("Report.odt"), "Synthetic test data\n").expect("a file");
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    let test = TestWindow::open(&ox_core::location::file_uri(&real));
    super::support::show_file_name_extensions(&test);
    wait_until("the listing", || test.names() == ["Report.odt"]);
    let properties = open_details_tab(&test, "Report.odt");
    wait_until("the Details tab's rows", || {
        details_tab_shows(&properties, "Name: Report.odt")
    });
    assert!(
        super::details_tab::lines(&properties)
            .iter()
            .all(|line| !line.starts_with(AVAILABILITY)),
        "no client, no state"
    );

    let client = FakeClient::start(runtime.path(), "Nextcloud", vec![real.clone()], |_| {
        Some("OK".to_owned())
    });
    wait_until("the client's state in the open tab", || {
        details_tab_shows(&properties, "Availability status: Available on this device")
    });
    properties.close();
    client.quit();
    use_runtime_dir_for_tests(None);
}
