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
use crate::cloud_sync::fake_client::FakeClient;
use crate::cloud_sync::use_runtime_dir_for_tests;
use crate::folder_view::cells::FileCell;
use crate::folder_view::details::shown_cloud_icons;
use crate::folder_view::item::FileItem;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{descendants, settle, wait_until, Fixture, TestWindow};

/// The registration's owner, a fictional client.
pub(super) const OWNER: &str = "ExampleCloud:00000000-0000-4000-8000-000000000042";

/// A decomposed name (an e and a combining acute accent), which the
/// client would compose before reading it.
pub(super) const DECOMPOSED: &str = "Cafe\u{301}.txt";

/// A cloud folder: its fixture, the mount pretended on its real folder
/// "Real cloud", and "Cloud", a link to it, which the tests open.
pub(super) struct CloudFixture {
    pub(super) fixture: Fixture,
    _mount: PretendedMount,
}

impl CloudFixture {
    /// The real folder.
    pub(super) fn real(&self) -> PathBuf {
        std::fs::canonicalize(self.fixture.path("Real cloud")).expect("a real path")
    }

    /// The real path of the item `name` in it.
    pub(super) fn real_of(&self, name: &str) -> PathBuf {
        self.real().join(name)
    }

    /// The location of the folder through its link, or of `name` in it.
    pub(super) fn uri(&self, name: Option<&str>) -> String {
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
pub(super) fn cloud_fixture() -> Option<CloudFixture> {
    let fixture = Fixture::empty();
    if !cloud_files::keeps_user_attributes_for_tests(fixture.root()) {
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
