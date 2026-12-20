// SPDX-License-Identifier: AGPL-3.0-only
//! The share window's sync client section (CMD-037), in a real window.
//! Windows 11's share window lists `OneDrive`'s own Share options; whether
//! it lists a third-party client's is unverified, and the app keeps the
//! section in every mode by the owner's decision (2026-12-20). The folder is a plain one a fake client syncs without virtual
//! files, on a socket in a temporary folder
//! (`crate::cloud_sync::fake_client`): no test reaches a real client, the
//! user's runtime folder or their settings.

use std::path::PathBuf;
use std::time::Duration;

use gtk::prelude::*;
use ox_core::settings::{turn_on, ContextMenu};

use super::context_menus::{choose_menu_style, position_of};
use super::file_ops_support::select_names;
use super::share::{choose, open_share_window, share_rows};
use crate::cloud_sync::fake_client::{FakeClient, MenuReply, MenuScript};
use crate::cloud_sync::use_runtime_dir_for_tests;
use crate::test_support::harness::{settle, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::window::menu_popover::MenuPopover;
use crate::window::window_action::WindowAction;

/// The fake client's name, as its texts give it.
const CLIENT: &str = "ExampleCloud";

/// Its section's heading, as [`share_rows`] writes it.
fn heading() -> String {
    format!("[{CLIENT}]")
}

/// A folder in the synced folder, and one of the same name elsewhere.
const PROJECTS: &str = "Projects";

/// Why Share is grayed for a folder no sync client shares.
const NOT_SHAREABLE: &str = "Only files, or one folder a sync client syncs, can be shared.";

/// Why its rows are grayed for several files.
const ONE_AT_A_TIME: &str = "ExampleCloud shares one item at a time.";

/// A script with the client's name, protocol 1.1 and, for one path, its
/// share options among its other items, answered after `delay`; for
/// several paths it offers no share option, as the clients do.
fn script(delay: Duration) -> MenuScript {
    MenuScript {
        protocol: Some("1.1"),
        strings: vec![format!("STRING:CONTEXT_MENU_TITLE:{CLIENT}")],
        menu: MenuReply::Items(Box::new(|paths: &[&str]| {
            if paths.len() > 1 {
                return vec!["MENU_ITEM:EXAMPLE_BULK::Archive them online".to_owned()];
            }
            vec![
                "MENU_ITEM:LOCKED_FILE_OWNER:d:Locked by Demo".to_owned(),
                "MENU_ITEM:OPEN_PRIVATE_LINK::Open in browser".to_owned(),
                "MENU_ITEM:SHARE::Share options".to_owned(),
                "MENU_ITEM:COPY_PRIVATE_LINK::Copy internal link".to_owned(),
                "MENU_ITEM:EMAIL_PRIVATE_LINK:d:Send private link by email".to_owned(),
            ]
        })),
        delay,
    }
}

/// A plain folder a fake client syncs, another it does not, and a window
/// on the synced one once the client is found.
struct ShareClientTest {
    test: TestWindow,
    client: FakeClient,
    synced: PathBuf,
    other: PathBuf,
    _fixture: Fixture,
    _runtime: tempfile::TempDir,
}

impl ShareClientTest {
    fn start(script: MenuScript) -> Self {
        let fixture = Fixture::empty();
        let synced = std::fs::canonicalize(fixture.root())
            .expect("a real path")
            .join("Documents");
        let other = synced.with_file_name("Elsewhere");
        for folder in [&synced, &other] {
            std::fs::create_dir_all(folder).expect("a folder");
            for name in ["Report.odt", "Notes.txt"] {
                std::fs::write(folder.join(name), "Synthetic test data\n").expect("a file");
            }
            std::fs::create_dir_all(folder.join(PROJECTS)).expect("a folder in it");
        }
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        // Found through no mount, under the socket folder of one of the
        // ownCloud family's clients; its texts name it otherwise.
        let client = FakeClient::start_with_menu(
            runtime.path(),
            "Nextcloud",
            vec![synced.clone()],
            |_| Some("OK".to_owned()),
            script,
        );
        let test = TestWindow::open(&ox_core::location::file_uri(&synced));
        super::support::show_file_name_extensions(&test);
        let details = test.window.folder_pane().details();
        wait_until("the listing", || test.names().contains(&"Report.odt".to_owned()));
        wait_until("a sync folder", || details.shows_cloud_status_column());
        Self {
            test,
            client,
            synced,
            other,
            _fixture: fixture,
            _runtime: runtime,
        }
    }

    /// The menu-question lines the client got.
    fn questions(&self) -> Vec<String> {
        self.client
            .lines()
            .into_iter()
            .filter(|line| line.starts_with("GET_MENU_ITEMS:"))
            .collect()
    }

    /// The commands the client got, without questions.
    fn commands(&self) -> Vec<String> {
        self.client
            .lines()
            .into_iter()
            .filter(|line| {
                !line.starts_with("GET_")
                    && !line.starts_with("RETRIEVE_FILE_STATUS:")
                    && !line.starts_with("VERSION:")
            })
            .collect()
    }

    /// Selects `names` and runs Share, which opens the share window over
    /// the file list.
    fn share(&self, names: &[&str]) -> MenuPopover {
        select_names(&self.test, names);
        self.test.activate("share", None);
        open_share_window(&self.test)
    }

    /// The rows of the client's section in `menu`, from its heading on to
    /// the next divider or heading.
    fn section(menu: &MenuPopover) -> Vec<String> {
        share_rows(menu)
            .into_iter()
            .skip_while(|row| *row != heading())
            .skip(1)
            .take_while(|row| row != "-" && !row.starts_with('['))
            .collect()
    }
}

impl Drop for ShareClientTest {
    fn drop(&mut self) {
        if let Some(menu) = self.test.window.share_window() {
            menu.popdown();
        }
        settle();
        self.client.quit();
        use_runtime_dir_for_tests(None);
    }
}

/// One file of a synced folder: the share window lists the client's
/// section under its name, after Apps, with its Share options and its
/// internal link, its texts as it gives them, and its email row grayed as
/// it grays it; the client was asked about the file's path alone.
/// Choosing a row sends exactly its command for that path; opened again,
/// the window shows the client's recent answer at once.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn one_synced_file_lists_the_clients_share_options_and_sends_the_chosen_one() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let report = share.synced.join("Report.odt");
    let menu = share.share(&["Report.odt"]);
    let rows = share_rows(&menu);
    let apps = rows.iter().position(|row| row == "[Apps]").expect("Apps");
    assert_eq!(
        rows[apps..],
        [
            "[Apps]",
            "Email",
            &heading(),
            "Share options",
            "Copy internal link",
            "Send private link by email",
            "-",
            "Copy as path"
        ],
        "{rows:?}"
    );
    assert!(menu.row("Share options").is_sensitive());
    assert!(menu.row("Copy internal link").is_sensitive());
    assert!(!menu.row("Send private link by email").is_sensitive());
    assert_eq!(
        share.questions(),
        [format!("GET_MENU_ITEMS:{}", report.display())],
        "asked about the file alone"
    );
    choose(&share.test, &menu, "Copy internal link");
    let copied = format!("COPY_PRIVATE_LINK:{}", report.display());
    wait_until("the command to reach the client", || {
        share.client.lines().contains(&copied)
    });

    let menu = share.share(&["Report.odt"]);
    assert_eq!(
        ShareClientTest::section(&menu),
        [
            "Share options",
            "Copy internal link",
            "Send private link by email"
        ],
        "the recent answer, at once"
    );
    choose(&share.test, &menu, "Share options");
    let shared = format!("SHARE:{}", report.display());
    wait_until("Share options to reach the client", || {
        share.client.lines().contains(&shared)
    });
    assert_eq!(share.commands(), [copied, shared], "nothing else");
}

/// Several files: the client offers its share options for one item only,
/// so they are listed grayed, each saying why, and nothing is sent for
/// them, also when their action is run as a stale row would.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn several_files_list_the_clients_options_grayed_with_the_reason() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let menu = share.share(&["Notes.txt", "Report.odt"]);
    assert_eq!(
        ShareClientTest::section(&menu),
        [
            "Share options",
            "Copy internal link",
            "Send private link by email"
        ],
        "{:?}",
        share_rows(&menu)
    );
    for label in [
        "Share options",
        "Copy internal link",
        "Send private link by email",
    ] {
        assert!(!menu.row(label).is_sensitive(), "{label}");
        assert_eq!(menu.disabled_reason_of(label).as_deref(), Some(ONE_AT_A_TIME));
    }
    assert_eq!(share.questions().len(), 1, "one question, about one file");
    let target = menu
        .items()
        .into_iter()
        .find(|item| item.label == "Share options")
        .and_then(|item| item.target)
        .and_then(|target| target.str().map(str::to_owned))
        .expect("a target");
    WidgetExt::activate_action(
        &share.test.window,
        "win.share-through-sync-client",
        Some(&target.to_variant()),
    )
    .expect("the action");
    wait_for(Duration::from_millis(200));
    assert_eq!(share.commands(), Vec::<String>::new(), "nothing is sent");
}

/// A file outside any synced folder, with the client running, has no
/// client section, and the client is asked nothing.
///
/// parity: CMD-037
#[gtk::test]
fn a_file_outside_synced_folders_has_no_client_section() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let other = ox_core::location::file_uri(&share.other);
    share.test.window.navigate(&other).expect("the folder opens");
    wait_until("the other folder", || {
        share.test.window.current_uri() == Some(other.clone())
            && share.test.names().contains(&"Report.odt".to_owned())
    });
    let menu = share.share(&["Report.odt"]);
    wait_for(Duration::from_millis(200));
    let rows = share_rows(&menu);
    assert!(!rows.iter().any(|row| row.contains(CLIENT)), "{rows:?}");
    assert!(share.questions().is_empty(), "nothing is asked");
}

/// A client that is not running has no section, and nothing is asked.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_client_not_running_has_no_section() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let report = share.synced.join("Report.odt");
    share.client.quit();
    wait_until("the client to be gone", || {
        crate::cloud_sync::owner_of(&report).is_none()
    });
    let menu = share.share(&["Report.odt"]);
    wait_for(Duration::from_millis(200));
    let rows = share_rows(&menu);
    assert!(!rows.iter().any(|row| row.contains(CLIENT)), "{rows:?}");
    assert!(share.questions().is_empty(), "nothing is asked");
}

/// Pure Windows mode, which takes the client's submenu out of the Windows
/// 11 context menu, keeps the share window's section, by the owner's
/// decision (2026-12-20).
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn pure_windows_mode_keeps_the_clients_section() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let preferences = share.test.context.settings_data().preferences;
    share.test.change_preferences(&turn_on(&preferences));
    let preferences = share.test.context.settings_data().preferences;
    assert!(!preferences.sync_client_menu);
    assert!(!preferences.own_menu_commands);
    let menu = share.share(&["Report.odt"]);
    let rows = share_rows(&menu);
    assert!(rows.contains(&heading()), "{rows:?}");
    assert_eq!(
        ShareClientTest::section(&menu),
        [
            "Share options",
            "Copy internal link",
            "Send private link by email"
        ]
    );
    assert!(!rows.contains(&"Copy as path".to_owned()), "{rows:?}");
}

/// A client slower than the window waits for: the window shows with a
/// grayed "<client>…" row in the section, which its answer fills in, the
/// rows above staying where they are and the keyboard staying on the row
/// it was on.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_late_answer_fills_in_the_clients_section() {
    let share = ShareClientTest::start(script(Duration::from_millis(400)));
    let menu = share.share(&["Report.odt"]);
    let waiting = format!("{CLIENT}…");
    let rows = share_rows(&menu);
    assert_eq!(
        ShareClientTest::section(&menu),
        std::slice::from_ref(&waiting),
        "{rows:?}"
    );
    assert!(!menu.row(&waiting).is_sensitive());
    assert_eq!(
        menu.disabled_reason_of(&waiting).as_deref(),
        Some("Waiting for the sync client")
    );
    let email = menu.row("Email");
    if email.is_sensitive() {
        assert!(email.grab_focus());
    }
    let above: Vec<String> = rows
        .iter()
        .take_while(|row| **row != heading())
        .cloned()
        .collect();
    wait_until("the answer filled in", || {
        ShareClientTest::section(&menu)
            == [
                "Share options",
                "Copy internal link",
                "Send private link by email",
            ]
    });
    let rows = share_rows(&menu);
    assert_eq!(rows[..above.len()], above, "the rows above stay");
    assert!(menu.is_visible());
    assert_centred(&share.test, &menu);
    if email.is_sensitive() {
        assert_keyboard_on(&menu, "Email");
    }
    choose(&share.test, &menu, "Share options");
    let shared = format!("SHARE:{}", share.synced.join("Report.odt").display());
    wait_until("Share options to reach the client", || {
        share.client.lines().contains(&shared)
    });
}

/// Waits until `menu`, a share window opened over the file list, is
/// centred on it for the rows it has now.
fn assert_centred(test: &TestWindow, menu: &MenuPopover) {
    let pane = test.window.folder_pane();
    let content = menu.child().expect("the rows");
    wait_until("the share window centred for its rows", || {
        wait_for_frames(&test.window, 1);
        let (pointed, area) = menu.pointing_to();
        pointed && (area.y() - (pane.height() - content.height()) / 2).abs() <= 1
    });
}

/// A script whose client answers, after `delay`, with `items` for any
/// path.
fn script_offering(delay: Duration, items: &'static [&'static str]) -> MenuScript {
    MenuScript {
        protocol: Some("1.1"),
        strings: vec![format!("STRING:CONTEXT_MENU_TITLE:{CLIENT}")],
        menu: MenuReply::Items(Box::new(move |_: &[&str]| {
            items.iter().map(|item| (*item).to_owned()).collect()
        })),
        delay,
    }
}

/// Waits until the client's row, still "<client>…", is grayed for `why`,
/// and checks that the section keeps its heading and that row alone.
fn assert_grayed_for(share: &ShareClientTest, menu: &MenuPopover, why: &str) {
    let waiting = format!("{CLIENT}…");
    wait_until("the row to say why it is grayed", || {
        menu.disabled_reason_of(&waiting).as_deref() == Some(why)
    });
    let rows = share_rows(menu);
    assert!(rows.contains(&heading()), "the heading stays: {rows:?}");
    assert_eq!(
        ShareClientTest::section(menu),
        std::slice::from_ref(&waiting),
        "{rows:?}"
    );
    assert!(!menu.row(&waiting).is_sensitive());
    assert!(menu.is_visible());
    assert_eq!(share.commands(), Vec::<String>::new(), "nothing is sent");
}

/// A late answer with one share option puts it in the grayed row's place
/// under the client's heading.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_late_single_option_keeps_the_sections_heading() {
    let share = ShareClientTest::start(script_offering(
        Duration::from_millis(400),
        &[
            "MENU_ITEM:OPEN_PRIVATE_LINK::Open in browser",
            "MENU_ITEM:SHARE::Share options",
        ],
    ));
    let menu = share.share(&["Report.odt"]);
    let waiting = format!("{CLIENT}…");
    assert_eq!(ShareClientTest::section(&menu), std::slice::from_ref(&waiting));
    // The keyboard on the row below the section stays on it.
    assert!(menu.row("Copy as path").grab_focus());
    wait_until("the answer filled in", || {
        ShareClientTest::section(&menu) == ["Share options"]
    });
    assert_keyboard_on(&menu, "Copy as path");
    let rows = share_rows(&menu);
    assert!(rows.contains(&heading()), "{rows:?}");
    assert!(menu.row("Share options").is_sensitive());
    assert_centred(&share.test, &menu);
}

/// A client that never answers, one whose late answer offers nothing to
/// share, and one that quits while the window waits for it leave the
/// grayed row under the client's heading, saying why.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_late_answer_without_options_keeps_the_grayed_row_and_heading() {
    let mut silent = script(Duration::ZERO);
    silent.menu = MenuReply::Silent;
    let share = ShareClientTest::start(silent);
    let menu = share.share(&["Report.odt"]);
    assert_grayed_for(&share, &menu, "The sync client did not answer");
    drop(share);

    let share = ShareClientTest::start(script_offering(
        Duration::from_millis(400),
        &["MENU_ITEM:OPEN_PRIVATE_LINK::Open in browser"],
    ));
    let menu = share.share(&["Report.odt"]);
    assert_grayed_for(&share, &menu, "The sync client offers nothing here");
    drop(share);

    let share = ShareClientTest::start(script(Duration::from_millis(800)));
    let menu = share.share(&["Report.odt"]);
    assert_eq!(
        ShareClientTest::section(&menu),
        [format!("{CLIENT}…")],
        "still waiting"
    );
    share.client.quit();
    assert_grayed_for(&share, &menu, "The sync client did not answer");
}

/// Runs the client's share option `target` through the window's action,
/// as D-Bus or a stale row could, and waits a moment.
fn run_target(share: &ShareClientTest, target: &str) {
    WidgetExt::activate_action(
        &share.test.window,
        "win.share-through-sync-client",
        Some(&target.to_variant()),
    )
    .expect("the action");
    wait_for(Duration::from_millis(200));
}

/// The target of the row labelled `label` of `menu`.
fn target_of(menu: &MenuPopover, label: &str) -> String {
    menu.items()
        .into_iter()
        .find(|item| item.label == label)
        .and_then(|item| item.target)
        .and_then(|target| target.str().map(str::to_owned))
        .expect("a target")
}

/// A share option runs only from the open window it is drawn in: once the
/// window closed, also with the same file selected, or for another
/// selection, it sends nothing, and neither does an item of the client's
/// menu that is not a share option, nor a malformed target.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_share_option_runs_only_from_its_open_window() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let menu = share.share(&["Report.odt"]);
    let copy = target_of(&menu, "Copy internal link");
    let (number, _) = copy.split_once(':').expect("a menu number");
    // Item 1 of the client's menu is "Open in browser", not a share option.
    run_target(&share, &format!("{number}:1"));
    for bad in [
        "",
        ":",
        "x:y",
        "18446744073709551615:99999999999",
        "1:-1",
        "1:0:0",
    ] {
        run_target(&share, bad);
    }
    assert_eq!(share.commands(), Vec::<String>::new(), "nothing is sent");

    menu.popdown();
    wait_until("the share window to close", || !menu.is_visible());
    settle();
    run_target(&share, &copy);
    assert_eq!(
        share.commands(),
        Vec::<String>::new(),
        "nothing once the window closed"
    );

    // Opened again, then the selection changes under it.
    let menu = share.share(&["Report.odt"]);
    let copy = target_of(&menu, "Copy internal link");
    select_names(&share.test, &["Notes.txt"]);
    run_target(&share, &copy);
    assert_eq!(
        share.commands(),
        Vec::<String>::new(),
        "nothing for another selection"
    );
    menu.popdown();
    wait_until("the share window to close", || !menu.is_visible());
    settle();
    select_names(&share.test, &["Report.odt"]);
    run_target(&share, &copy);
    assert_eq!(
        share.commands(),
        Vec::<String>::new(),
        "nothing once that window closed"
    );
}

/// Checks that the keyboard is on `menu`'s row labelled `label`.
fn assert_keyboard_on(menu: &MenuPopover, label: &str) {
    let focused = menu
        .row_list()
        .focus_child()
        .and_downcast::<gtk::ListBoxRow>()
        .expect("the keyboard is in the window");
    assert_eq!(
        crate::window::menu_popover::row_label(&focused).as_deref(),
        Some(label),
        "the keyboard stays on its row"
    );
}

/// Whether Share can run for the selection: the command bar's button.
fn share_enabled(share: &ShareClientTest) -> bool {
    super::geometry::button_for(&share.test, "win.share").is_sensitive()
}

/// Selects `names` and waits until Share is `enabled` for them.
fn select_until_share(share: &ShareClientTest, names: &[&str], enabled: bool) {
    select_names(&share.test, names);
    wait_until("Share to follow the selection", || {
        share_enabled(share) == enabled
    });
}

/// The labels of the right-click menu's strip and rows on `name`, in the
/// menu style `style`.
fn menu_on(share: &ShareClientTest, name: &str, style: ContextMenu) -> (Vec<String>, Vec<String>) {
    choose_menu_style(&share.test, style);
    share
        .test
        .window
        .right_click(Some(position_of(&share.test, name)));
    let menu = share.test.window.context_menu();
    wait_until("the menu to show", || menu.is_visible());
    let labels = (menu.strip_labels(), menu.row_labels());
    menu.popdown();
    settle();
    labels
}

/// One folder of a synced folder: Share is enabled in the command bar, the
/// Details pane and the right-click menus, as Windows 11 offers `OneDrive`'s
/// Share for a folder `OneDrive` syncs. Its window lists the client's
/// section, asked about the folder's path, and Copy as path, but neither
/// Devices nor Apps, which take files only; choosing an option sends it
/// for the folder.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_synced_folder_is_shared_through_its_client() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let projects = share.synced.join(PROJECTS);
    share.test.open_details_pane();
    select_until_share(&share, &[PROJECTS], true);
    wait_until("the Details pane to offer Share", || {
        share.test.window.details_pane().shows_share()
    });
    let (strip, _) = menu_on(&share, PROJECTS, ContextMenu::Win11);
    assert!(strip.contains(&"Share".to_owned()), "{strip:?}");
    let (_, rows) = menu_on(&share, PROJECTS, ContextMenu::Win10);
    assert!(rows.contains(&"Share".to_owned()), "{rows:?}");

    // The right-click menus asked for the client's own submenu.
    let asked = share.questions().len();
    select_names(&share.test, &[PROJECTS]);
    share.test.activate("share", None);
    let menu = open_share_window(&share.test);
    assert_eq!(menu.heading_title().as_deref(), Some(PROJECTS));
    assert_eq!(
        share_rows(&menu),
        [
            heading().as_str(),
            "Share options",
            "Copy internal link",
            "Send private link by email",
            "-",
            "Copy as path"
        ]
    );
    assert_eq!(
        share.questions()[asked..],
        [format!("GET_MENU_ITEMS:{}", projects.display())],
        "asked about the folder"
    );
    choose(&share.test, &menu, "Share options");
    let shared = format!("SHARE:{}", projects.display());
    wait_until("Share options to reach the client", || {
        share.client.lines().contains(&shared)
    });
}

/// A folder no sync client syncs, a folder among several items, and a
/// synced folder whose client is not running keep Share grayed, as
/// Windows does for a folder, saying why; the client is asked nothing.
///
/// parity: CMD-037
#[gtk::test]
fn other_folders_keep_share_grayed() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    select_until_share(&share, &[PROJECTS, "Report.odt"], false);
    assert_eq!(
        share.test.window.disabled_reason(WindowAction::Share),
        Some(NOT_SHAREABLE)
    );
    assert!(!share.test.window.details_pane().shows_share());
    let (strip, _) = menu_on(&share, PROJECTS, ContextMenu::Win11);
    assert!(!strip.contains(&"Share".to_owned()), "{strip:?}");
    // The right-click menu asked for the client's own submenu.
    let asked = share.questions().len();

    let other = ox_core::location::file_uri(&share.other);
    share.test.window.navigate(&other).expect("the folder opens");
    wait_until("the other folder", || {
        share.test.window.current_uri() == Some(other.clone())
            && share.test.names().contains(&PROJECTS.to_owned())
    });
    select_until_share(&share, &[PROJECTS], false);
    assert_eq!(
        share.test.window.disabled_reason(WindowAction::Share),
        Some(NOT_SHAREABLE)
    );

    let synced = ox_core::location::file_uri(&share.synced);
    share.test.window.navigate(&synced).expect("the folder opens");
    wait_until("the synced folder", || {
        share.test.window.current_uri() == Some(synced.clone())
            && share.test.names().contains(&PROJECTS.to_owned())
    });
    select_until_share(&share, &[PROJECTS], true);
    // Asked before the client quits, while it could still hear a question.
    assert_eq!(share.questions().len(), asked, "Share asks nothing");
    let projects = share.synced.join(PROJECTS);
    share.client.quit();
    wait_until("the client to be gone", || {
        crate::cloud_sync::owner_of(&projects).is_none()
    });
    wait_until("Share grayed once the client went", || !share_enabled(&share));
    select_until_share(&share, &[PROJECTS], false);
}

/// For a folder the client's section is all the window has, so a client
/// that offers nothing to share for it, or does not answer, leaves its
/// grayed row under its heading, saying why, also before the window shows.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_folders_section_stays_grayed_when_the_client_offers_nothing() {
    let share = ShareClientTest::start(script_offering(
        Duration::ZERO,
        &["MENU_ITEM:OPEN_PRIVATE_LINK::Open in browser"],
    ));
    select_until_share(&share, &[PROJECTS], true);
    share.test.activate("share", None);
    let menu = open_share_window(&share.test);
    assert_grayed_for(&share, &menu, "The sync client offers nothing here");
    assert!(!share_rows(&menu).contains(&"[Apps]".to_owned()));
    menu.popdown();
    settle();
    drop(share);

    let mut silent = script(Duration::ZERO);
    silent.menu = MenuReply::Silent;
    let share = ShareClientTest::start(silent);
    select_until_share(&share, &[PROJECTS], true);
    share.test.activate("share", None);
    let menu = open_share_window(&share.test);
    assert_grayed_for(&share, &menu, "The sync client did not answer");
}

/// Pure Windows mode keeps Share for a synced folder and its window's
/// client section, by the owner's decision (2026-12-20); Copy as path,
/// one of the app's own commands, is left out.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn pure_windows_mode_shares_a_synced_folder() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let preferences = share.test.context.settings_data().preferences;
    share.test.change_preferences(&turn_on(&preferences));
    select_until_share(&share, &[PROJECTS], true);
    share.test.activate("share", None);
    let menu = open_share_window(&share.test);
    assert_eq!(
        share_rows(&menu),
        [
            heading().as_str(),
            "Share options",
            "Copy internal link",
            "Send private link by email"
        ]
    );
}

/// A client that never answers is asked nothing more once its questions
/// wait unanswered, yet Share stays enabled for its folder: each time the
/// window opens, also past that and in Pure Windows mode, it lists the
/// client's grayed row under its heading, saying why, never nothing.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn a_silent_clients_folder_window_is_never_empty() {
    let mut silent = script(Duration::ZERO);
    silent.menu = MenuReply::Silent;
    let share = ShareClientTest::start(silent);
    select_until_share(&share, &[PROJECTS], true);
    for round in 1..=6 {
        share.test.activate("share", None);
        let menu = open_share_window(&share.test);
        assert_grayed_for(&share, &menu, "The sync client did not answer");
        menu.popdown();
        wait_until("the share window to close", || !menu.is_visible());
        settle();
        assert!(share_enabled(&share), "Share stays enabled, round {round}");
    }
    assert!(
        share.questions().len() < 6,
        "a silent client is asked nothing more: {:?}",
        share.questions()
    );

    let preferences = share.test.context.settings_data().preferences;
    share.test.change_preferences(&turn_on(&preferences));
    select_until_share(&share, &[PROJECTS], true);
    share.test.activate("share", None);
    let menu = open_share_window(&share.test);
    assert_grayed_for(&share, &menu, "The sync client did not answer");
    assert_eq!(
        share_rows(&menu),
        [heading(), format!("{CLIENT}…")],
        "the section alone"
    );
}

/// A client that says it answers menu questions only after its folder is
/// shown: Share for a folder it syncs follows, grayed until then.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn share_follows_a_clients_late_version() {
    let mut late = script(Duration::ZERO);
    late.protocol = None;
    let share = ShareClientTest::start(late);
    select_until_share(&share, &["Report.odt"], true);
    select_until_share(&share, &[PROJECTS], false);
    assert_eq!(
        share.test.window.disabled_reason(WindowAction::Share),
        Some(NOT_SHAREABLE)
    );
    assert!(share.client.push("VERSION:9.9.9:1.1"));
    wait_until("Share enabled once the client answers menu questions", || {
        share_enabled(&share)
    });
}

/// A link in the synced folder to a folder elsewhere keeps Share grayed,
/// saying why, as its folder may be one the client does not sync; the
/// client is asked nothing for Share.
///
/// parity: CMD-037
#[gtk::test]
fn a_linked_folder_keeps_share_grayed() {
    const LINKED: &str = "Linked";
    let share = ShareClientTest::start(script(Duration::ZERO));
    std::os::unix::fs::symlink(share.other.join(PROJECTS), share.synced.join(LINKED))
        .expect("a link to a folder elsewhere");
    wait_until("the link listed", || {
        share.test.names().contains(&LINKED.to_owned())
    });
    select_until_share(&share, &[PROJECTS], true);
    let asked = share.questions().len();
    select_until_share(&share, &[LINKED], false);
    assert_eq!(
        share.test.window.disabled_reason(WindowAction::Share),
        Some(NOT_SHAREABLE)
    );
    assert!(!share.test.window.details_pane().shows_share());
    share.test.activate("share", None);
    wait_for(Duration::from_millis(200));
    assert!(
        !share
            .test
            .window
            .share_window()
            .is_some_and(|menu| menu.is_visible()),
        "no share window opens"
    );
    assert_eq!(share.questions().len(), asked, "nothing is asked");
}

/// Each of the client's rows says what it did once the client took it:
/// Copy internal link "Asking <client> for the link…", as the client
/// copies the link only once its server answered, Share options
/// "Opening <client>…";
/// Pure Windows mode, which turns off the app's confirmations of finished
/// actions, says nothing. A client that quit since the window listed its
/// rows says it could not be asked, in every mode.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn the_clients_rows_say_what_they_did() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    let said = |message: &str| {
        wait_until(message, || share.test.window.shown_message() == message);
    };
    let menu = share.share(&["Report.odt"]);
    choose(&share.test, &menu, "Copy internal link");
    said("Asking ExampleCloud for the link…");
    let menu = share.share(&["Report.odt"]);
    choose(&share.test, &menu, "Share options");
    said("Opening ExampleCloud…");

    let windows = turn_on(&share.test.context.settings_data().preferences);
    share.test.change_preferences(&windows);
    share.test.window.hide_message();
    let menu = share.share(&["Report.odt"]);
    choose(&share.test, &menu, "Copy internal link");
    let copied = format!("COPY_PRIVATE_LINK:{}", share.synced.join("Report.odt").display());
    wait_until("the command to reach the client again", || {
        share
            .client
            .lines()
            .iter()
            .filter(|line| **line == copied)
            .count()
            == 2
    });
    wait_for_frames(&share.test.window, 3);
    assert_eq!(
        share.test.window.shown_message().as_str(),
        "",
        "Pure Windows mode says nothing"
    );

    let menu = share.share(&["Report.odt"]);
    let target = target_of(&menu, "Share options");
    share.client.quit();
    let report = share.synced.join("Report.odt");
    wait_until("the client to be forgotten", || {
        crate::cloud_sync::owner_of(&report).is_none()
    });
    run_target(&share, &target);
    said("ExampleCloud could not be asked to share it. Check that it is running, then share again.");
}

/// The share window's Copy as path for a synced folder copies the
/// folder's path and says so.
///
/// parity: CMD-037, CLIP-012
#[gtk::test]
fn a_synced_folders_copy_as_path_copies_the_folder() {
    let share = ShareClientTest::start(script(Duration::ZERO));
    select_until_share(&share, &[PROJECTS], true);
    share.test.activate("share", None);
    let menu = open_share_window(&share.test);
    choose(&share.test, &menu, "Copy as path");
    wait_until("Path copied.", || {
        share.test.window.shown_message() == "Path copied."
    });
    let copied = gtk::glib::MainContext::default()
        .block_on(share.test.window.clipboard().read_text_future())
        .ok()
        .flatten()
        .map(|text| text.to_string());
    let folder = format!("\"{}\"", share.synced.join(PROJECTS).display());
    assert_eq!(copied.as_deref(), Some(folder.as_str()));
}

/// The client's email row says "Opening your email app…", as Email does,
/// once the client took the command for the one file.
///
/// parity: CMD-037, DEV-018
#[gtk::test]
fn the_clients_email_row_says_it_opens_the_email_app() {
    const EMAIL_ROW: &[&str] = &["MENU_ITEM:EMAIL_PRIVATE_LINK::Send private link by email"];
    let share = ShareClientTest::start(script_offering(Duration::ZERO, EMAIL_ROW));
    let menu = share.share(&["Report.odt"]);
    assert_eq!(ShareClientTest::section(&menu), ["Send private link by email"]);
    choose(&share.test, &menu, "Send private link by email");
    let emailed = format!("EMAIL_PRIVATE_LINK:{}", share.synced.join("Report.odt").display());
    wait_until("the command to reach the client", || {
        share.client.lines().contains(&emailed)
    });
    wait_until("Opening your email app…", || {
        share.test.window.shown_message() == "Opening your email app…"
    });
}
