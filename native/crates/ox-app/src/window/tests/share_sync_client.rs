// SPDX-License-Identifier: AGPL-3.0-only
//! The share window's sync client section (CMD-037), in a real window.
//! Windows 11's share window lists OneDrive's own Share options; whether
//! it lists a third-party client's is unverified, and the app keeps the
//! section in every mode by the owner's decision (2026-12-20). The folder is a plain one a fake client syncs without virtual
//! files, on a socket in a temporary folder
//! (`crate::cloud_sync::fake_client`): no test reaches a real client, the
//! user's runtime folder or their settings.

use std::path::PathBuf;
use std::time::Duration;

use gtk::prelude::*;
use ox_core::settings::turn_on;

use super::file_ops_support::select_names;
use super::share::{choose, open_share_window, share_rows};
use crate::cloud_sync::fake_client::{FakeClient, MenuReply, MenuScript};
use crate::cloud_sync::use_runtime_dir_for_tests;
use crate::test_support::harness::{settle, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::window::menu_popover::MenuPopover;

/// The fake client's name, as its texts give it.
const CLIENT: &str = "ExampleCloud";

/// Its section's heading, as [`share_rows`] writes it.
fn heading() -> String {
    format!("[{CLIENT}]")
}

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
