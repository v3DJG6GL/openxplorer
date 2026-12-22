// SPDX-License-Identifier: AGPL-3.0-only
//! The sync client's own menu in the context menus (DEV-018), in a real
//! window. The folder is treated as an `OpenVFS` mount, which no test can
//! mount, and reached through a link, or is a plain folder a client syncs
//! without virtual files; the client is a fake one on a socket in a
//! temporary folder (`crate::cloud_sync::fake_client`): no test reaches a
//! real client, the user's runtime folder or their settings.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use ox_core::cloud_files::sync::register_for_tests;
use ox_core::settings::{turn_on, MenuUpdate, Placement, PreferencesUpdate, SourcePlacement};

use super::cloud_status::{cloud_fixture, CloudFixture, OWNER};
use super::context_menus::position_of;
use super::file_ops_support::select_names;
use crate::cloud_sync::fake_client::{FakeClient, MenuLines, MenuReply, MenuScript};
use crate::cloud_sync::{use_runtime_dir_for_tests, MENU_ANSWER_WAIT};
use crate::test_support::harness::{settle, wait_for, wait_until, Fixture, TestWindow};
use crate::window::context_menu::client_menu::{command_target, parse_command_target};
use crate::window::context_menu::preview_menu;
use crate::window::menu_popover::{MenuAction, MenuEntry, MenuItem, MenuPopover, MenuStyle};
use crate::window::window_action::WindowAction;
use crate::window::PreviewSubject;

/// The fake client's name, as its texts give it.
const CLIENT: &str = "ExampleCloud";

/// The grayed row that stands for its menu.
fn grayed() -> String {
    format!("{CLIENT}…")
}

/// The menu the fake client offers for one item: its own texts, a grayed
/// line, its pin commands and a command for several items.
fn example_menu() -> MenuLines {
    Box::new(|paths: &[&str]| {
        if paths.len() > 1 {
            return vec![
                "MENU_ITEM:EXAMPLE_BULK::Archive them online".to_owned(),
                "MENU_ITEM:MAKE_ONLINE_ONLY::Free up local space".to_owned(),
            ];
        }
        vec![
            "MENU_ITEM:LOCKED_FILE_OWNER:d:Locked by Demo".to_owned(),
            "MENU_ITEM:SHARE::Share options".to_owned(),
            "MENU_ITEM:COPY_PRIVATE_LINK::Copy internal link".to_owned(),
            "MENU_ITEM:OPEN_PRIVATE_LINK::Open in browser".to_owned(),
            "MENU_ITEM:CURRENT_PIN:d:Currently available locally".to_owned(),
            "MENU_ITEM:MAKE_ONLINE_ONLY::Free up local space".to_owned(),
        ]
    })
}

/// A script with the client's name, protocol 1.1 and `menu`.
fn script_with(menu: MenuReply) -> MenuScript {
    MenuScript {
        protocol: Some("1.1"),
        strings: vec![
            format!("STRING:CONTEXT_MENU_TITLE:{CLIENT}"),
            "STRING:SHARE_MENU_TITLE:Share options".to_owned(),
        ],
        menu,
        delay: Duration::ZERO,
    }
}

/// A script with the client's name and [`example_menu`].
fn example_script() -> MenuScript {
    script_with(MenuReply::Items(example_menu()))
}

/// A cloud folder synced by a fake client that answers as `script` says,
/// and a window on it, through its link, once the client syncs it;
/// `None` where the temporary folder keeps no user attributes.
struct CloudMenuTest {
    test: TestWindow,
    client: FakeClient,
    cloud: CloudFixture,
    _runtime: tempfile::TempDir,
}

impl CloudMenuTest {
    fn start(script: MenuScript) -> Option<Self> {
        let cloud = cloud_fixture()?;
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        register_for_tests(&cloud.real(), OWNER).expect("registered");
        // A client knows nothing of links: it registers the real folder.
        let client = FakeClient::start_with_menu(
            runtime.path(),
            "ExampleCloud",
            vec![cloud.real()],
            |_| Some("OK".to_owned()),
            script,
        );
        let test = TestWindow::open(&cloud.uri(None));
        // Its commands in a section of their own, so the client's row is
        // in the menu itself rather than in App extensions › (CMD-048).
        test.change_preferences(&PreferencesUpdate {
            menu: MenuUpdate {
                sources: Some([(format!("cloud{CLIENT}"), SourcePlacement::Section)].into()),
                ..MenuUpdate::default()
            },
            ..PreferencesUpdate::default()
        });
        let agenda = cloud.real_of("Agenda.txt");
        wait_until("the client to sync the folder", || {
            crate::cloud_sync::owner_of(&agenda).is_some()
        });
        Some(Self {
            test,
            client,
            cloud,
            _runtime: runtime,
        })
    }

    /// The menu-question lines the client got.
    fn menu_questions(&self) -> Vec<String> {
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

    /// Right-clicks the item called `name`, or blank space with `None`,
    /// and returns the menu once it shows.
    fn right_click(&self, name: Option<&str>) -> MenuPopover {
        self.test
            .window
            .right_click(name.map(|name| position_of(&self.test, name)));
        let menu = self.test.window.context_menu();
        wait_until("the menu to show", || menu.is_visible());
        menu
    }
}

impl Drop for CloudMenuTest {
    fn drop(&mut self) {
        self.test.window.context_menu().popdown();
        settle();
        use_runtime_dir_for_tests(None);
    }
}

/// The menu number the items of `submenu` carry.
fn menu_number(submenu: &MenuPopover) -> u64 {
    submenu
        .entries()
        .iter()
        .find_map(|entry| match entry {
            MenuEntry::Item(item) => item
                .target
                .as_ref()
                .and_then(|target| target.str())
                .and_then(parse_command_target)
                .map(|(menu, _)| menu),
            MenuEntry::Divider => None,
        })
        .expect("an item with a target")
}

/// Runs the client's item `index` of the menu drawn as `number`, as a
/// stale row would.
fn run_item(test: &TestWindow, number: u64, index: usize) {
    WidgetExt::activate_action(
        &test.window,
        "win.sync-client-command",
        Some(&command_target(number, index).to_variant()),
    )
    .expect("the action");
}

/// The client's submenu shows in the Windows 11 menu and, behind Show more
/// options, in the classic one: named and filled as the client says, its
/// grayed line grayed, without its own pin rows where the menu lists
/// "Always keep on this device" and "Free up space". Choosing an item
/// sends exactly its command for the right-clicked item's real path;
/// several items are asked about and sent together; the folder's blank
/// space has the client's menu for the folder.
///
/// parity: DEV-018
#[gtk::test]
fn the_clients_menu_is_in_both_menus_and_sends_what_it_offered() {
    let Some(cloud) = CloudMenuTest::start(example_script()) else {
        return;
    };
    let agenda = cloud.cloud.real_of("Agenda.txt");
    let menu = cloud.right_click(Some("Agenda.txt"));
    assert_eq!(menu.style(), MenuStyle::Compact);
    wait_until("the client's submenu", || {
        menu.row_labels().contains(&CLIENT.to_owned())
    });
    let rows = menu.row_labels();
    let free = rows
        .iter()
        .position(|row| row == "Free up space")
        .expect("DEV-017's rows");
    assert_eq!(rows.get(free + 1).map(String::as_str), Some(CLIENT), "{rows:?}");
    assert_eq!(
        cloud.menu_questions(),
        [format!("GET_MENU_ITEMS:{}", agenda.display())],
        "asked about the real path"
    );
    let submenu = menu.open_submenu_of(CLIENT);
    assert_eq!(
        submenu.row_labels(),
        [
            "Locked by Demo",
            "Share options",
            "Copy internal link",
            "Open in browser"
        ]
    );
    assert!(!submenu.row("Locked by Demo").is_sensitive());
    assert!(submenu.row("Share options").is_sensitive());
    submenu.click_row("Copy internal link");
    settle();
    let sent = format!("COPY_PRIVATE_LINK:{}", agenda.display());
    wait_until("the command to reach the client", || {
        cloud.client.lines().contains(&sent)
    });
    assert!(!menu.is_visible(), "choosing closes the menus");

    // The classic menu behind Show more options has it too, at once from
    // the answer just given.
    cloud.right_click(Some("Agenda.txt"));
    cloud.test.window.show_more_options();
    let classic = cloud.test.window.context_menu();
    assert_eq!(classic.style(), MenuStyle::Classic);
    assert!(
        classic.row_labels().contains(&CLIENT.to_owned()),
        "{:?}",
        classic.row_labels()
    );
    let submenu = classic.open_submenu_of(CLIENT);
    submenu.click_row("Share options");
    settle();
    let shared = format!("SHARE:{}", agenda.display());
    wait_until("Share options to reach the client", || {
        cloud.client.lines().contains(&shared)
    });
    assert_eq!(cloud.commands(), [sent, shared], "nothing else");

    // Several items: one question and one command for them all.
    select_names(&cloud.test, &["Agenda.txt", "Minutes.txt"]);
    let menu = cloud.right_click(Some("Minutes.txt"));
    wait_until("the client's submenu", || {
        menu.row_labels().contains(&CLIENT.to_owned())
    });
    let both = format!(
        "{}\u{1e}{}",
        agenda.display(),
        cloud.cloud.real_of("Minutes.txt").display()
    );
    assert!(cloud.menu_questions().contains(&format!("GET_MENU_ITEMS:{both}")));
    let submenu = menu.open_submenu_of(CLIENT);
    assert_eq!(submenu.row_labels(), ["Archive them online"]);
    submenu.click_row("Archive them online");
    settle();
    let bulk = format!("EXAMPLE_BULK:{both}");
    wait_until("the command for both", || cloud.client.lines().contains(&bulk));

    // Blank space: the client's menu for the folder.
    let menu = cloud.right_click(None);
    wait_until("the folder's client submenu", || {
        menu.row_labels().contains(&CLIENT.to_owned())
    });
    assert!(cloud
        .menu_questions()
        .contains(&format!("GET_MENU_ITEMS:{}", cloud.cloud.real().display())));
    // In the section the fixture puts its commands in (CMD-048).
    let rows = menu.row_labels();
    let client = rows.iter().position(|row| row == CLIENT).expect("listed");
    assert_eq!(rows.get(client - 1).map(String::as_str), Some("-"), "{rows:?}");
    assert_eq!(rows.get(client + 1).map(String::as_str), Some("-"), "{rows:?}");
}

/// A name the client would read as another's (a decomposed one, which it
/// composes first) is never asked about, and its menu has no client row.
///
/// parity: DEV-018
#[gtk::test]
fn an_item_the_client_would_misread_gets_no_client_menu() {
    let Some(cloud) = CloudMenuTest::start(example_script()) else {
        return;
    };
    let decomposed = super::cloud_status::DECOMPOSED;
    let menu = cloud.right_click(Some(decomposed));
    wait_for(Duration::from_millis(200));
    assert!(
        !menu.row_labels().iter().any(|row| row.starts_with(CLIENT)),
        "{:?}",
        menu.row_labels()
    );
    menu.popdown();
    settle();
    select_names(&cloud.test, &["Agenda.txt", decomposed]);
    let menu = cloud.right_click(Some("Agenda.txt"));
    wait_for(Duration::from_millis(200));
    assert!(!menu.row_labels().iter().any(|row| row.starts_with(CLIENT)));
    assert!(cloud.menu_questions().is_empty(), "nothing is asked");
}

/// A hostile client's texts are cleaned and cut short and its menu kept
/// to 32 items; a command it did not offer, or offered grayed, is never
/// sent.
///
/// parity: DEV-018
#[gtk::test]
fn a_hostile_clients_texts_are_cleaned_and_its_menu_kept_short() {
    let hostile: MenuLines = Box::new(|_: &[&str]| {
        let mut lines = vec![
            format!("MENU_ITEM:SHARE::{}", "W".repeat(10_000)),
            "MENU_ITEM:COPY_PRIVATE_LINK::Copy\u{1b}\u{7} \u{202E}knil\u{202C}\u{200B} link\t\r".to_owned(),
            "MENU_ITEM:ASYNC_TRIGGER_MENU_ACTION::A test hook".to_owned(),
            "MENU_ITEM:DELETE_ITEM:d:Grayed delete".to_owned(),
        ];
        lines.extend((0..500).map(|index| format!("MENU_ITEM:EXAMPLE_{index}::Item {index}")));
        lines
    });
    let Some(cloud) = CloudMenuTest::start(MenuScript {
        strings: vec!["STRING:CONTEXT_MENU_TITLE:Example\u{7}\u{202E}\u{2066}Cloud\u{200B}\n".to_owned()],
        ..script_with(MenuReply::Items(hostile))
    }) else {
        return;
    };
    let menu = cloud.right_click(Some("Agenda.txt"));
    wait_until("the client's submenu", || {
        menu.row_labels().contains(&CLIENT.to_owned())
    });
    let submenu = menu.open_submenu_of(CLIENT);
    let rows = submenu.row_labels();
    assert_eq!(rows.len(), 32, "at most 32 items");
    let long = &rows[0];
    assert_eq!(long.chars().count(), 80);
    assert!(long.ends_with('…'));
    assert_eq!(rows[1], "Copy knil link");
    assert_eq!(rows[2], "Grayed delete", "the test hook is dropped");
    assert!(!submenu.row("Grayed delete").is_sensitive());
    assert!(rows.iter().all(|row| !row
        .chars()
        .any(|c| c.is_control() || ('\u{202A}'..='\u{202E}').contains(&c))));
    // A grayed item is not sent even when its action is run by hand.
    run_item(&cloud.test, menu_number(&submenu), 2);
    submenu.click_row("Item 0");
    settle();
    let agenda = cloud.cloud.real_of("Agenda.txt");
    let item = format!("EXAMPLE_0:{}", agenda.display());
    wait_until("Item 0 to reach the client", || {
        cloud.client.lines().contains(&item)
    });
    assert_eq!(cloud.commands(), [item]);
}

/// The client reorders its items from one answer to the next, as
/// Nextcloud's does when a file's lock changes: the row shows the recent
/// answer at once, a newer one is not drawn while the client's submenu is
/// open, an item chosen there runs what it says, an item of a menu drawn
/// before is refused, and the newer answer is drawn once the submenu
/// closes.
///
/// parity: DEV-018
#[gtk::test]
fn an_item_runs_what_its_row_says_when_the_client_reorders() {
    let answers = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&answers);
    let reordering: MenuLines = Box::new(move |_: &[&str]| {
        let mut lines = vec![
            "MENU_ITEM:COPY_PRIVATE_LINK::Copy internal link".to_owned(),
            "MENU_ITEM:SHARE::Share options".to_owned(),
            "MENU_ITEM:DELETE_ITEM::Delete online".to_owned(),
        ];
        if counted.fetch_add(1, Ordering::SeqCst) % 2 == 1 {
            lines.reverse();
        }
        lines
    });
    let Some(cloud) = CloudMenuTest::start(MenuScript {
        delay: Duration::from_millis(150),
        ..script_with(MenuReply::Items(reordering))
    }) else {
        return;
    };
    let first = ["Copy internal link", "Share options", "Delete online"];
    let menu = cloud.right_click(Some("Agenda.txt"));
    wait_until("the client's submenu", || {
        menu.row_labels().contains(&CLIENT.to_owned())
    });
    menu.popdown();
    settle();

    // The recent answer shows at once, and its submenu opens before the
    // newer answer comes.
    let menu = cloud.right_click(Some("Agenda.txt"));
    assert!(
        menu.row_labels().contains(&CLIENT.to_owned()),
        "{:?}",
        menu.row_labels()
    );
    let submenu = menu.open_submenu_of(CLIENT);
    assert_eq!(submenu.row_labels(), first);
    let drawn_first = menu_number(&submenu);
    wait_until("the newer answer", || answers.load(Ordering::SeqCst) == 2);
    wait_for(Duration::from_millis(300));
    assert_eq!(menu.open_submenu_menu().as_ref(), Some(&submenu), "still open");
    assert_eq!(submenu.row_labels(), first, "not drawn under the pointer");

    // Closed, the submenu opens again on the newer answer.
    menu.close_submenu();
    let client_items = || -> Vec<String> {
        menu.items()
            .into_iter()
            .find(|item| item.label == CLIENT)
            .map(|item| {
                item.submenu
                    .iter()
                    .filter_map(|entry| match entry {
                        MenuEntry::Item(item) => Some(item.label.clone()),
                        MenuEntry::Divider => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    wait_until("the newer answer drawn", || {
        client_items() == ["Delete online", "Share options", "Copy internal link"]
    });
    // The first menu's Copy internal link, at 0, is Delete online in the
    // newer one: a row of the first menu is refused.
    run_item(&cloud.test, drawn_first, 0);
    wait_for(Duration::from_millis(100));
    assert_eq!(
        cloud.commands(),
        Vec::<String>::new(),
        "a row of a menu drawn before"
    );
    menu.popdown();
    settle();

    // Chosen in a submenu that opened before the client reordered: Copy
    // internal link, at 2 in the shown menu, is Delete online at 2 in the
    // newer one.
    let menu = cloud.right_click(Some("Agenda.txt"));
    let submenu = menu.open_submenu_of(CLIENT);
    assert_eq!(
        submenu.row_labels(),
        ["Delete online", "Share options", "Copy internal link"]
    );
    wait_until("the third answer", || answers.load(Ordering::SeqCst) == 3);
    wait_for(Duration::from_millis(300));
    submenu.click_row("Copy internal link");
    settle();
    let agenda = cloud.cloud.real_of("Agenda.txt");
    let copied = format!("COPY_PRIVATE_LINK:{}", agenda.display());
    wait_until("the command", || cloud.client.lines().contains(&copied));
    wait_for(Duration::from_millis(100));
    assert_eq!(cloud.commands(), [copied], "never Delete online");
}

/// A slow client: the menu waits only a moment, then shows with a grayed
/// "<client>…" that the answer fills in where it is. No row comes or
/// goes: the keyboard stays on its row and every access key stays; an
/// answer that comes while another submenu is open is drawn once it
/// closes.
///
/// parity: DEV-018
#[gtk::test]
fn a_slow_clients_row_is_filled_in_where_it_is() {
    let Some(cloud) = CloudMenuTest::start(MenuScript {
        delay: Duration::from_millis(300),
        ..example_script()
    }) else {
        return;
    };
    let opened = Instant::now();
    let menu = cloud.right_click(None);
    assert!(
        opened.elapsed() < Duration::from_millis(250),
        "{:?}",
        opened.elapsed()
    );
    assert!(menu.row_labels().contains(&grayed()), "{:?}", menu.row_labels());
    assert!(!menu.row(&grayed()).is_sensitive());
    assert_eq!(
        menu.disabled_reason_of(&grayed()).as_deref(),
        Some("Waiting for the sync client")
    );
    let rows = menu.row_labels();
    let at = rows.iter().position(|row| *row == grayed()).expect("the row");
    // Another submenu open as the answer comes: drawn once it closes.
    let other = menu
        .items()
        .into_iter()
        .find(|item| !item.submenu.is_empty())
        .expect("a submenu")
        .label;
    menu.open_submenu_of(&other);
    wait_for(Duration::from_millis(500));
    assert_eq!(menu.row_labels(), rows, "not drawn while a submenu is open");
    menu.close_submenu();
    wait_until("the row filled in", || menu.row_labels()[at] == CLIENT);
    let mut filled = rows.clone();
    filled[at] = CLIENT.to_owned();
    assert_eq!(menu.row_labels(), filled, "no row came or went");
    assert!(menu.row(CLIENT).is_sensitive());
    menu.popdown();
    settle();

    // The classic menu, with the keyboard on a row below the client's.
    select_names(&cloud.test, &["Minutes.txt"]);
    cloud.test.window.open_context_menu_from_keyboard();
    let compact = cloud.test.window.context_menu();
    wait_until("the menu to show", || compact.is_visible());
    cloud.test.window.show_more_options();
    let classic = cloud.test.window.context_menu();
    wait_until("the classic menu", || {
        classic.style() == MenuStyle::Classic && classic.is_visible()
    });
    let rows = classic.row_labels();
    let at = rows
        .iter()
        .position(|row| *row == grayed())
        .expect("the grayed row");
    let keys = classic.access_key_letters();
    let below = classic
        .rows()
        .into_iter()
        .skip(at + 1)
        .find(WidgetExt::is_sensitive)
        .expect("a row below");
    assert!(below.grab_focus());
    wait_until("the row filled in", || classic.row_labels()[at] == CLIENT);
    assert_eq!(classic.row_labels().len(), rows.len(), "no row came or went");
    assert_eq!(classic.access_key_letters(), keys, "every access key stays");
    let focus = gtk::prelude::RootExt::focus(&cloud.test.window);
    assert!(
        focus.is_some_and(|focus| focus == *below.upcast_ref::<gtk::Widget>() || focus.is_ancestor(&below)),
        "the keyboard stays on its row"
    );
}

/// Runs the main loop for `duration` a step at a time, so a callback that
/// keeps adding itself again cannot hold the test up for ever, as
/// [`settle`] would.
fn run_for(duration: Duration) {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        gtk::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A menu whose rows were replaced while the client's row waited, as by
/// the folder menu's "View" shown in its place, or by any other rows, is
/// left alone when the answer comes: it gains no client row, and the
/// answer is drawn at most once, never over and over while idle.
///
/// parity: DEV-018
#[gtk::test]
fn a_menu_whose_rows_were_replaced_takes_no_late_answer() {
    use crate::window::cloud_menu::client_row_draws;

    let Some(cloud) = CloudMenuTest::start(MenuScript {
        delay: Duration::from_millis(300),
        ..example_script()
    }) else {
        return;
    };
    // "View" in place of the folder menu, while the client's row waits.
    let menu = cloud.right_click(None);
    assert!(menu.row_labels().contains(&grayed()), "{:?}", menu.row_labels());
    WidgetExt::activate_action(&cloud.test.window, "win.show-view-menu", None).expect("the action");
    let rows = menu.row_labels();
    assert!(!rows.iter().any(|row| row.starts_with(CLIENT)), "{rows:?}");
    let draws = client_row_draws();
    run_for(Duration::from_millis(700));
    assert_eq!(menu.row_labels(), rows, "the late answer adds nothing");
    assert_eq!(client_row_draws(), draws, "nothing is drawn");
    menu.popdown();
    settle();

    // Other rows set in its place.
    select_names(&cloud.test, &["Minutes.txt"]);
    let menu = cloud.right_click(Some("Minutes.txt"));
    assert!(menu.row_labels().contains(&grayed()), "{:?}", menu.row_labels());
    let others: Vec<MenuEntry> = menu
        .entries()
        .into_iter()
        .filter(|entry| !matches!(entry, MenuEntry::Item(item) if item.label.starts_with(CLIENT)))
        .collect();
    menu.set_entries(others);
    let rows = menu.row_labels();
    let draws = client_row_draws();
    run_for(Duration::from_millis(700));
    assert_eq!(menu.row_labels(), rows);
    assert!(
        client_row_draws() - draws <= 1,
        "{} draws",
        client_row_draws() - draws
    );
}

/// A client that offers nothing for an item, or never answers, leaves
/// its row grayed for the menu's life, saying why; a client that went
/// has no row, and nothing is asked of it.
///
/// parity: DEV-018
#[gtk::test]
fn a_client_that_offers_nothing_or_never_answers_keeps_its_row_grayed() {
    let Some(cloud) = CloudMenuTest::start(script_with(MenuReply::Items(Box::new(|_: &[&str]| Vec::new()))))
    else {
        return;
    };
    let menu = cloud.right_click(Some("Agenda.txt"));
    wait_until("the answer", || {
        menu.disabled_reason_of(&grayed()).as_deref() == Some("The sync client offers nothing here")
    });
    drop(cloud);

    let Some(cloud) = CloudMenuTest::start(script_with(MenuReply::Silent)) else {
        return;
    };
    let menu = cloud.right_click(Some("Agenda.txt"));
    let rows = menu.row_labels();
    assert!(rows.contains(&grayed()), "{rows:?}");
    wait_for(MENU_ANSWER_WAIT);
    wait_until("no answer", || {
        menu.disabled_reason_of(&grayed()).as_deref() == Some("The sync client did not answer")
    });
    assert_eq!(menu.row_labels(), rows, "the row stays");
    assert!(menu.is_visible());
    menu.popdown();
    settle();

    let agenda = cloud.cloud.real_of("Agenda.txt");
    cloud.client.quit();
    wait_until("the client to be gone", || {
        crate::cloud_sync::owner_of(&agenda).is_none()
    });
    let asked = cloud.menu_questions().len();
    let menu = cloud.right_click(Some("Agenda.txt"));
    let rows = menu.row_labels();
    assert!(!rows.iter().any(|row| row.starts_with(CLIENT)), "{rows:?}");
    assert_eq!(cloud.menu_questions().len(), asked, "nothing is asked");
}

/// Labels of `entries`, a divider as "-".
fn labels_of(entries: &[MenuEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(item) => item.label.clone(),
            MenuEntry::Divider => "-".to_owned(),
        })
        .collect()
}

/// A row of the client's, with its submenu's rows after " › ".
fn described(item: &MenuItem) -> String {
    if item.submenu.is_empty() {
        item.label.clone()
    } else {
        format!("{} \u{203a} {}", item.label, labels_of(&item.submenu).join(" | "))
    }
}

/// What `entries`, a menu's rows, show of the sync client (CMD-048): each
/// of its rows, with its submenu's after " › ", one in another submenu
/// after that submenu's name, and whether they stand in a section of their
/// own.
fn cloud_part(entries: &[MenuEntry]) -> (Vec<String>, bool) {
    let is_cloud = |item: &MenuItem| {
        [
            WindowAction::SyncClientMenu,
            WindowAction::SyncClientCommand,
            WindowAction::KeepOnDevice,
            WindowAction::FreeUpSpace,
        ]
        .into_iter()
        .any(|action| item.action == MenuAction::Window(action))
    };
    let mut rows = Vec::new();
    let mut alone = true;
    for group in entries.split(|entry| matches!(entry, MenuEntry::Divider)) {
        let items: Vec<&MenuItem> = group
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item),
                MenuEntry::Divider => None,
            })
            .collect();
        let cloud: Vec<&MenuItem> = items.iter().copied().filter(|item| is_cloud(item)).collect();
        for item in items.iter().filter(|item| !is_cloud(item)) {
            for inner in item.submenu.iter().filter_map(|entry| match entry {
                MenuEntry::Item(inner) if is_cloud(inner) => Some(inner),
                _ => None,
            }) {
                rows.push(format!("{} \u{203a} {}", item.label, described(inner)));
            }
        }
        if cloud.is_empty() {
            continue;
        }
        alone &= cloud.len() == items.len();
        rows.extend(cloud.into_iter().map(described));
    }
    (rows, alone)
}

/// The client's own rows for one item, as [`example_menu`] offers them
/// beside "Always keep on this device" and "Free up space".
const OWN_ROWS: &str = "Locked by Demo | Share options | Copy internal link | Open in browser";

/// Right-clicks Agenda.txt and returns what the menu shows of the client
/// once its answer is drawn.
fn clients_part_of_the_menu(cloud: &CloudMenuTest) -> (Vec<String>, bool) {
    let menu = cloud.right_click(Some("Agenda.txt"));
    wait_until("the client's answer", || {
        let (rows, _) = cloud_part(&menu.entries());
        rows.iter().any(|row| row.contains("Share options"))
    });
    let part = cloud_part(&menu.entries());
    menu.popdown();
    settle();
    part
}

/// The client's commands go where "Where each source goes" and "Cloud
/// storage" put them, in the right-click menu and in Settings' preview
/// alike, built by the same code: in the client's submenu, named as it
/// names itself, with "Always keep on this device" and "Free up space"
/// after its own; in a section of their own; mixed in with Windows'; the
/// client's own as rows of the menu; or hidden, its client then asked
/// nothing, the classic menu too.
///
/// parity: CMD-048
#[gtk::test]
fn the_clients_commands_go_where_settings_put_them_in_the_menu_and_its_preview() {
    let Some(cloud) = CloudMenuTest::start(example_script()) else {
        return;
    };
    let keep = "Always keep on this device";
    let free = "Free up space";
    let cases: [(SourcePlacement, Option<Placement>, Vec<String>, bool); 4] = [
        (
            SourcePlacement::Submenu,
            None,
            vec![format!("{CLIENT} \u{203a} {OWN_ROWS} | - | {keep} | {free}")],
            true,
        ),
        (
            SourcePlacement::Section,
            None,
            vec![
                keep.to_owned(),
                free.to_owned(),
                format!("{CLIENT} \u{203a} {OWN_ROWS}"),
            ],
            true,
        ),
        // Compact actions has it in App extensions ›, as Windows 11 has
        // what other apps add.
        (
            SourcePlacement::Mixed,
            None,
            vec![
                keep.to_owned(),
                free.to_owned(),
                format!("App extensions \u{203a} {CLIENT} \u{203a} {OWN_ROWS}"),
            ],
            false,
        ),
        (
            SourcePlacement::Section,
            Some(Placement::Menu),
            [keep, free]
                .into_iter()
                .chain(OWN_ROWS.split(" | "))
                .map(str::to_owned)
                .collect(),
            true,
        ),
    ];
    for (source, own, rows, alone) in cases {
        let preferences = cloud.test.context.settings_data().preferences;
        let mut placements = preferences.menu.placements.clone();
        placements.remove("syncClient");
        placements.extend(own.map(|own| ("syncClient".to_owned(), own)));
        cloud.test.change_preferences(&PreferencesUpdate {
            menu: MenuUpdate {
                sources: Some([(format!("cloud{CLIENT}"), source)].into()),
                placements: Some(placements),
                ..MenuUpdate::default()
            },
            ..PreferencesUpdate::default()
        });
        let shown = clients_part_of_the_menu(&cloud);
        assert_eq!(shown, (rows.clone(), alone), "{source:?} {own:?}");
        let preferences = cloud.test.context.settings_data().preferences;
        let (preview, _) = preview_menu(&preferences, PreviewSubject::File);
        assert_eq!(
            cloud_part(&preview.entries),
            (rows, alone),
            "the preview of {source:?} {own:?}"
        );
    }

    // Hidden, the client is asked nothing, and the classic menu has no row
    // of it either.
    let preferences = cloud.test.context.settings_data().preferences;
    let mut placements = preferences.menu.placements.clone();
    placements.insert("syncClient".to_owned(), Placement::Hidden);
    cloud.test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            placements: Some(placements),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    let asked = cloud.menu_questions().len();
    let menu = cloud.right_click(Some("Agenda.txt"));
    wait_for(Duration::from_millis(200));
    let (rows, _) = cloud_part(&menu.entries());
    assert_eq!(rows, [keep, free], "{:?}", menu.row_labels());
    cloud.test.window.show_more_options();
    let classic = cloud.test.window.context_menu();
    wait_for(Duration::from_millis(200));
    assert!(!classic.row_labels().iter().any(|row| row.starts_with(CLIENT)));
    classic.popdown();
    settle();
    assert_eq!(cloud.menu_questions().len(), asked, "nothing is asked");
    let preferences = cloud.test.context.settings_data().preferences;
    let (preview, _) = preview_menu(&preferences, PreviewSubject::File);
    assert_eq!(cloud_part(&preview.entries).0, [keep, free]);
}

/// In Pure Windows mode the client's commands follow Windows' "Keep cloud
/// storage actions in their own section" alone, whatever was chosen for
/// them: while it is off, as it starts, "Always keep on this device" and
/// "Free up space" are among Windows' commands and the client's submenu in
/// App extensions ›; while it is on, all three are in a section of their
/// own.
///
/// parity: CMD-048
#[gtk::test]
fn pure_windows_mode_puts_the_clients_commands_where_windows_cloud_switch_says() {
    let Some(cloud) = CloudMenuTest::start(example_script()) else {
        return;
    };
    cloud.test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            sources: Some([(format!("cloud{CLIENT}"), SourcePlacement::Submenu)].into()),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    let preferences = cloud.test.context.settings_data().preferences;
    cloud.test.change_preferences(&turn_on(&preferences));
    let preferences = cloud.test.context.settings_data().preferences;
    assert!(!preferences.menu.use_custom_menu && !preferences.menu.cloud_section);
    let keep = "Always keep on this device".to_owned();
    let free = "Free up space".to_owned();
    let client = format!("{CLIENT} \u{203a} {OWN_ROWS}");
    let in_app_extensions = format!("App extensions \u{203a} {client}");
    assert_eq!(
        clients_part_of_the_menu(&cloud),
        (vec![keep.clone(), free.clone(), in_app_extensions], false)
    );
    cloud.test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            cloud_section: Some(true),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    assert_eq!(clients_part_of_the_menu(&cloud), (vec![keep, free, client], true));
}

/// The client's row and its items are reached with the keyboard and named
/// for screen readers by their texts: Right opens the submenu on its first
/// item that can be chosen, and the row says it opens one.
///
/// parity: DEV-018
#[gtk::test]
fn the_clients_menu_is_reached_with_the_keyboard_and_named() {
    let Some(cloud) = CloudMenuTest::start(example_script()) else {
        return;
    };
    select_names(&cloud.test, &["Agenda.txt"]);
    cloud.test.window.open_context_menu_from_keyboard();
    let menu = cloud.test.window.context_menu();
    wait_until("the client's submenu", || {
        menu.is_visible() && menu.row_labels().contains(&CLIENT.to_owned())
    });
    let row = menu.row(CLIENT);
    assert!(gtk::test_accessible_has_property(
        &row,
        gtk::AccessibleProperty::Label
    ));
    assert!(gtk::test_accessible_has_property(
        &row,
        gtk::AccessibleProperty::HasPopup
    ));
    assert_eq!(
        crate::window::menu_popover::row_label(&row).as_deref(),
        Some(CLIENT)
    );
    assert!(row.grab_focus(), "the keyboard reaches the row");
    assert!(menu.press_in_list(gtk::gdk::Key::Right));
    let submenu = menu
        .open_submenu_menu()
        .expect("Right opens the client's submenu");
    wait_until("the submenu", || submenu.is_mapped());
    let focused = submenu
        .row_list()
        .focus_child()
        .and_downcast::<gtk::ListBoxRow>()
        .expect("the keyboard is in the submenu");
    assert_eq!(
        crate::window::menu_popover::row_label(&focused).as_deref(),
        Some("Share options"),
        "the first item that can be chosen"
    );
    for row in submenu.rows() {
        assert!(gtk::test_accessible_has_property(
            &row,
            gtk::AccessibleProperty::Label
        ));
    }
    assert!(submenu.press_in_list(gtk::gdk::Key::Left));
    assert!(menu.open_submenu_menu().is_none(), "Left closes it");
}

/// In a plain folder a client syncs without virtual files (`~/Documents`),
/// which it registered through a link, the client's submenu shows as in a
/// folder of virtual files: the client is asked about an item, and sent
/// the command chosen, under its own name for the folder, never the real
/// path the link leads to; the folder's blank space has its menu for the
/// folder, so named. Such a client offers no pin commands there, and the
/// menu lists neither "Always keep on this device" nor "Free up space".
///
/// parity: DEV-018
#[gtk::test]
fn a_classic_folders_client_menu_names_paths_as_the_client_does() {
    let fixture = Fixture::empty();
    let real = fixture.path("Data").join("Documents");
    std::fs::create_dir_all(&real).expect("a folder");
    for name in ["Report.odt", "Notes.txt"] {
        std::fs::write(real.join(name), "Synthetic test data\n").expect("a file");
    }
    let named = fixture.path("Documents");
    std::os::unix::fs::symlink(&real, &named).expect("a link");
    let runtime = tempfile::tempdir().expect("a runtime folder");
    use_runtime_dir_for_tests(Some(runtime.path()));
    // One of the ownCloud family's clients, found through no mount, as
    // Nextcloud names itself, with no MAKE_* items in a classic folder.
    let client = FakeClient::start_with_menu(
        runtime.path(),
        "Nextcloud",
        vec![named.clone()],
        |_| Some("OK".to_owned()),
        MenuScript {
            protocol: Some("1.1"),
            strings: vec!["STRING:CONTEXT_MENU_TITLE:Nextcloud".to_owned()],
            menu: MenuReply::Items(Box::new(|_: &[&str]| {
                vec![
                    "MENU_ITEM:SHARE::Share options".to_owned(),
                    "MENU_ITEM:COPY_PRIVATE_LINK::Copy internal link".to_owned(),
                ]
            })),
            delay: Duration::ZERO,
        },
    );
    let test = TestWindow::open(&ox_core::location::file_uri(&named));
    // Its row in the menu itself, rather than in App extensions › (CMD-048).
    test.change_preferences(&PreferencesUpdate {
        menu: MenuUpdate {
            sources: Some([("cloudNextcloud".to_owned(), SourcePlacement::Section)].into()),
            ..MenuUpdate::default()
        },
        ..PreferencesUpdate::default()
    });
    super::support::show_file_name_extensions(&test);
    let details = test.window.folder_pane().details();
    wait_until("the listing", || test.names().contains(&"Report.odt".to_owned()));
    wait_until("a classic sync folder", || details.shows_cloud_status_column());
    let questions = || -> Vec<String> {
        client
            .lines()
            .into_iter()
            .filter(|line| line.starts_with("GET_MENU_ITEMS:"))
            .collect()
    };

    test.window.right_click(Some(position_of(&test, "Report.odt")));
    let menu = test.window.context_menu();
    wait_until("the client's submenu", || {
        menu.is_visible() && menu.row_labels().contains(&"Nextcloud".to_owned())
    });
    let rows = menu.row_labels();
    assert!(
        !rows.contains(&"Always keep on this device".to_owned()),
        "{rows:?}"
    );
    assert!(!rows.contains(&"Free up space".to_owned()), "{rows:?}");
    assert_eq!(
        questions(),
        [format!("GET_MENU_ITEMS:{}", named.join("Report.odt").display())],
        "asked under the client's name for the folder"
    );
    let submenu = menu.open_submenu_of("Nextcloud");
    assert_eq!(submenu.row_labels(), ["Share options", "Copy internal link"]);
    submenu.click_row("Copy internal link");
    settle();
    let sent = format!("COPY_PRIVATE_LINK:{}", named.join("Report.odt").display());
    wait_until("the command to reach the client", || {
        client.lines().contains(&sent)
    });

    // Blank space: the client's menu for the folder, as it named it.
    test.window.right_click(None);
    let menu = test.window.context_menu();
    wait_until("the folder's client submenu", || {
        menu.is_visible() && menu.row_labels().contains(&"Nextcloud".to_owned())
    });
    assert!(
        questions().contains(&format!("GET_MENU_ITEMS:{}", named.display())),
        "{:?}",
        questions()
    );
    let lines = client.lines();
    assert!(
        lines.iter().all(|line| !line.contains("/Data/")),
        "never the real path: {lines:?}"
    );
    assert!(
        lines.iter().all(|line| !line.starts_with("MAKE_")),
        "no pin command: {lines:?}"
    );
    menu.popdown();
    settle();
    client.quit();
    use_runtime_dir_for_tests(None);
}
