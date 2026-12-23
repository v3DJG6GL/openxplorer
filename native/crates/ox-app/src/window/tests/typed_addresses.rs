// SPDX-License-Identifier: AGPL-3.0-only
//! Addresses typed as Windows 11 File Explorer takes them: a path between
//! double quotes, as "Copy as path" copies it, environment variables, Tab
//! through the suggestions, and one typed history shared by every window
//! and kept across restarts.

use std::fs;
use std::time::Duration;

use gtk::glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, glib};
use ox_core::network::NetworkError;
use ox_core::typed_addresses::{TypedAddresses, TYPED_ADDRESSES_FILE};

use crate::test_support::harness::{application, wait_for, wait_until, Fixture, TestWindow};
use crate::test_support::held;
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::address_bar::AddressMode;
use crate::window::session::Direction;
use crate::window::tests::file_ops_support::{dialog_over, open_dialog, wait_for_no_dialog};
use crate::window::tests::opening::{ask_to_run_scripts, write_programs};
use crate::window::BrowserWindow;

/// A fixture with a folder whose name has a space, as Copy as path quotes
/// it.
fn fixture_with_team_files() -> Fixture {
    let fixture = Fixture::standard();
    fs::create_dir(fixture.path("Team files")).expect("fixture subfolder");
    fs::write(fixture.path("Team files/Tone sample.mp3"), b"ID3").expect("fixture file");
    fixture
}

/// Submits `typed` in the address bar and waits until the tab shows
/// `uri`.
fn go_to(test: &TestWindow, typed: &str, uri: &str) {
    test.activate("location", None);
    test.window.submit_address(typed);
    wait_until(&format!("the address {typed}"), || {
        test.window.current_uri().as_deref() == Some(uri)
    });
}

/// The capture-phase key controller of the address entry, which the
/// suggestions list listens with.
fn list_keys(test: &TestWindow) -> gtk::EventControllerKey {
    let entry = test.window.address_bar().entry();
    entry
        .observe_controllers()
        .iter::<glib::Object>()
        .filter_map(Result::ok)
        .filter_map(|controller| controller.downcast::<gtk::EventControllerKey>().ok())
        .find(|keys| keys.propagation_phase() == gtk::PropagationPhase::Capture)
        .expect("the list's keys")
}

/// Presses `key` with `modifiers` on the list's keys; whether it was
/// taken.
fn press(keys: &gtk::EventControllerKey, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let no_keycode = 0_u32;
    keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &no_keycode, &modifiers])
}

/// A path between double quotes, as Copy as path puts it on the
/// clipboard, opens like the path itself; so does a place's name in
/// quotes. Windows 11 File Explorer's address bar takes both.
///
/// parity: NAV-033
#[gtk::test]
fn a_quoted_path_as_copy_as_path_gives_it_opens_the_folder() {
    let fixture = fixture_with_team_files();
    let test = TestWindow::open(&fixture.uri());
    test.wait_for_listing("the fixture");
    let team_files = fixture.path("Team files").display().to_string();

    go_to(&test, &format!("\"{team_files}\""), &fixture.uri_of("Team files"));
    assert_eq!(test.window.address_bar().mode(), AddressMode::Crumbs);
    go_to(&test, "\"Recycle Bin\"", ox_core::location::TRASH_URI);
    go_to(
        &test,
        &format!("  \"{team_files}/\"  "),
        &fixture.uri_of("Team files"),
    );

    let history = test.window.address_bar().typed_history();
    assert_eq!(
        history.first().map(String::as_str),
        Some(format!("\"{team_files}/\"").as_str()),
        "the history keeps what was typed"
    );
}

/// `%NAME%`, as in Windows, its name in any case, and `$NAME` or
/// `${NAME}` stand for the environment variable's value; an unset one is
/// looked up as typed.
///
/// parity: NAV-033
#[gtk::test]
fn environment_variables_in_a_typed_address_are_expanded() {
    let fixture = fixture_with_team_files();
    std::env::set_var("OX_TEST_TYPED_ROOT", fixture.root());
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.wait_for_listing("Documents");
    let team_files = fixture.uri_of("Team files");

    go_to(&test, "%OX_TEST_TYPED_ROOT%/Team files", &team_files);
    go_to(&test, "~", &ox_core::location::file_uri(&glib::home_dir()));
    go_to(&test, "$OX_TEST_TYPED_ROOT/Team files", &team_files);
    go_to(&test, "~", &ox_core::location::file_uri(&glib::home_dir()));
    go_to(&test, "\"${OX_TEST_TYPED_ROOT}/Team files\"", &team_files);
    // A %NAME% finds a variable named in another case, as in Windows.
    std::env::set_var("Ox_Test_Typed_Mixed", fixture.root());
    go_to(&test, "~", &ox_core::location::file_uri(&glib::home_dir()));
    go_to(&test, "%OX_TEST_TYPED_MIXED%/Team files", &team_files);

    test.activate("location", None);
    test.window.submit_address("%OX_TEST_NOT_SET%/Team files");
    wait_until("the not-found box", || test.window.has_open_dialog());
    assert_eq!(test.window.current_uri(), Some(team_files));
}

/// Types the path of `name`, an item of `fixture`, into the address bar
/// and presses Enter.
fn type_path(test: &TestWindow, fixture: &Fixture, name: &str) {
    test.activate("location", None);
    test.window
        .submit_address(&fixture.path(name).display().to_string());
}

/// The typed path of a program asks "Run this program?" as a double-click
/// on it does: Cancel and Escape do nothing and Run runs it. The address
/// goes to the typed history. The program used to open at once, which only
/// reached Open with.
///
/// parity: OPEN-008, NAV-033
#[gtk::test]
fn a_typed_program_asks_before_it_runs() {
    let fixture = Fixture::standard();
    write_programs(&fixture);
    let test = TestWindow::open(&fixture.uri());
    test.context.record_runs();

    type_path(&test, &fixture, "tool");
    let dialog = open_dialog(&test);
    assert_eq!(dialog.title_text(), "Run this program?");
    assert_eq!(dialog.button_labels(), ["Cancel", "Open", "Run"]);
    dialog.press("Cancel");
    wait_for_no_dialog(&test);
    type_path(&test, &fixture, "tool");
    // Escape closes the dialog window.
    open_dialog(&test).close();
    wait_for_no_dialog(&test);
    wait_for(Duration::from_millis(200));
    assert!(test.context.recorded_launches().is_empty(), "nothing opened");
    assert!(test.context.recorded_runs().is_empty(), "nothing ran");

    type_path(&test, &fixture, "tool");
    open_dialog(&test).press("Run");
    wait_until("the program to run", || {
        test.context.recorded_runs() == [fixture.uri_of("tool")]
    });
    assert!(
        test.context.recorded_launches().is_empty(),
        "Run does not open it"
    );
    assert_eq!(test.window.current_uri(), Some(fixture.uri()), "the tab stays");
    assert_eq!(
        test.window.address_bar().typed_history(),
        [fixture.path("tool").display().to_string()]
    );
}

/// A typed script asks only with "Running programs and scripts" on, and an
/// ordinary file never does. Open, the default, opens it and Run runs it.
///
/// parity: OPEN-008
#[gtk::test]
fn a_typed_script_asks_only_when_the_settings_say_so() {
    let fixture = Fixture::standard();
    write_programs(&fixture);
    let test = TestWindow::open(&fixture.uri());
    test.context.record_runs();

    type_path(&test, &fixture, "tidy.sh");
    wait_until("the script to open", || {
        test.context.recorded_launches() == [fixture.uri_of("tidy.sh")]
    });
    ask_to_run_scripts(&test);
    type_path(&test, &fixture, "Notes 2.txt");
    wait_until("the text file to open", || {
        test.context.recorded_launches().len() == 2
    });
    assert!(dialog_over(&test).is_none(), "neither asked");

    type_path(&test, &fixture, "tidy.sh");
    let dialog = open_dialog(&test);
    assert_eq!(dialog.title_text(), "Run this program?");
    dialog.press_primary();
    wait_until("the script to open again", || {
        test.context.recorded_launches().len() == 3
    });
    assert!(test.context.recorded_runs().is_empty(), "Open does not run it");
    wait_for_no_dialog(&test);
    type_path(&test, &fixture, "tidy.sh");
    open_dialog(&test).press("Run");
    wait_until("the script to run", || {
        test.context.recorded_runs() == [fixture.uri_of("tidy.sh")]
    });
    assert_eq!(test.context.recorded_launches().len(), 3, "Run does not open it");
}

/// A pasted program or script is shown in its folder: it neither asks nor
/// opens nor runs, whatever the settings say.
///
/// parity: NAV-032, OPEN-008
#[gtk::test]
fn a_pasted_program_is_only_shown_in_its_folder() {
    let fixture = Fixture::standard();
    write_programs(&fixture);
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.context.record_runs();
    ask_to_run_scripts(&test);

    for name in ["tool", "tidy.sh"] {
        test.window
            .go_to_pasted_address(&fixture.path(name).display().to_string());
        wait_until("the program selected in its folder", || {
            test.window.folder_pane().model().selected_uris() == [fixture.uri_of(name)]
        });
        wait_for(Duration::from_millis(200));
        assert!(dialog_over(&test).is_none(), "{name} asks nothing");
    }
    assert!(test.context.recorded_launches().is_empty(), "nothing opened");
    assert!(test.context.recorded_runs().is_empty(), "nothing ran");
}

/// A typed `.desktop` link goes where it points, as a double-click on it
/// does.
///
/// parity: OPEN-009, NAV-033
#[gtk::test]
fn a_typed_desktop_link_goes_where_it_points() {
    let fixture = Fixture::standard();
    let link = format!(
        "[Desktop Entry]\nType=Link\nName=Documents\nURL={}\n",
        fixture.uri_of("Documents")
    );
    fs::write(fixture.path("Documents link.desktop"), link).expect("the fixture is writable");
    let test = TestWindow::open(&fixture.uri());

    type_path(&test, &fixture, "Documents link.desktop");

    wait_until("the linked folder", || {
        test.window.current_uri() == Some(fixture.uri_of("Documents"))
    });
    assert!(
        test.context.recorded_launches().is_empty(),
        "the link file is not opened"
    );
}

/// A typed broken shortcut asks "Problem with Shortcut", as a double-click
/// on it does; the address was refused, so it is not in the typed history.
///
/// parity: OPEN-028, NAV-033, NAV-043
#[gtk::test]
fn a_typed_broken_shortcut_says_so() {
    let fixture = Fixture::standard();
    let broken = fixture.path("Old plan.txt - Shortcut");
    std::os::unix::fs::symlink(fixture.path("Old plan.txt"), &broken).expect("link");
    let test = TestWindow::open(&fixture.uri());

    type_path(&test, &fixture, "Old plan.txt - Shortcut");

    let dialog = open_dialog(&test);
    assert_eq!(dialog.title_text(), "Problem with Shortcut");
    dialog.press("No");
    wait_for_no_dialog(&test);
    assert!(fs::symlink_metadata(&broken).is_ok(), "No keeps the shortcut");
    assert!(
        test.window.address_bar().typed_history().is_empty(),
        "a refused address is not remembered"
    );
}

/// Puts `uri` on a share that is not mounted: `window` mounts it when it
/// lists it.
fn put_on_unmounted_share(window: &BrowserWindow, uri: &str) {
    held::unmount(uri);
    let uri = uri.to_owned();
    window.network().answer_mounts_with(move || {
        held::mount(&uri);
        Ok(())
    });
}

/// Waits until `window` shows `fixture`'s folder with only `name`
/// selected, and checks that nothing opened, ran or asked.
fn assert_only_shown(test: &TestWindow, window: &BrowserWindow, fixture: &Fixture, name: &str) {
    wait_until("the file selected in its folder, or opened", || {
        let is_shown = window.current_uri() == Some(fixture.uri())
            && window.folder_pane().model().selected_uris() == [fixture.uri_of(name)];
        is_shown || !test.context.recorded_launches().is_empty()
    });
    wait_for(Duration::from_millis(200));
    assert!(!window.has_open_dialog(), "{name} asks nothing");
    assert!(test.context.recorded_launches().is_empty(), "nothing opened");
    assert!(test.context.recorded_runs().is_empty(), "nothing ran");
}

/// The typed address of a file on a share that is not mounted yet opens
/// as a double-click on the file does, once the share is mounted: a
/// program asks, an ordinary file opens.
///
/// parity: OPEN-008, NAV-033, NET-004
#[gtk::test]
fn a_typed_program_on_a_share_to_mount_asks_before_it_runs() {
    let fixture = Fixture::standard();
    write_programs(&fixture);
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.context.record_runs();

    put_on_unmounted_share(&test.window, &fixture.uri_of("tool"));
    type_path(&test, &fixture, "tool");
    let dialog = open_dialog(&test);
    assert_eq!(dialog.title_text(), "Run this program?");
    assert_eq!(test.window.current_uri(), Some(fixture.uri()), "its folder shows");
    dialog.press("Run");
    wait_until("the program to run", || {
        test.context.recorded_runs() == [fixture.uri_of("tool")]
    });
    assert!(
        test.context.recorded_launches().is_empty(),
        "Run does not open it"
    );
    wait_for_no_dialog(&test);

    put_on_unmounted_share(&test.window, &fixture.uri_of("Notes 2.txt"));
    type_path(&test, &fixture, "Notes 2.txt");
    wait_until("the text file to open", || {
        test.context.recorded_launches() == [fixture.uri_of("Notes 2.txt")]
    });
}

/// A pasted file on a share that is not mounted yet is only shown in its
/// folder, as any pasted file. It used to open once the share was mounted.
///
/// parity: NAV-032, NET-004
#[gtk::test]
fn a_pasted_file_on_a_share_to_mount_is_only_shown_in_its_folder() {
    let fixture = Fixture::standard();
    write_programs(&fixture);
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.context.record_runs();

    for name in ["Notes 2.txt", "tool"] {
        put_on_unmounted_share(&test.window, &fixture.uri_of(name));
        test.window
            .go_to_pasted_address(&fixture.path(name).display().to_string());
        assert_only_shown(&test, &test.window, &fixture, name);
    }
}

/// A file another program hands over from a share that is not mounted yet
/// opens without a question, as one on this computer does: no other
/// program can bring up "Run this program?".
///
/// parity: NAV-041, OPEN-008
#[gtk::test]
fn a_file_from_another_app_on_a_share_to_mount_opens_without_a_question() {
    let fixture = Fixture::standard();
    write_programs(&fixture);
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    ask_to_run_scripts(&test);

    put_on_unmounted_share(&test.window, &fixture.uri_of("tidy.sh"));
    test.window.open_locations(vec![fixture.uri_of("tidy.sh")]);

    wait_until("the script to open", || {
        test.context.recorded_launches() == [fixture.uri_of("tidy.sh")]
    });
    assert!(!test.window.has_open_dialog(), "nothing asked");
}

/// Only what the user just asked for opens a file: Try again after a share
/// could not be mounted, Back to such an address, and a window restored
/// with it show the file in its folder.
///
/// parity: NAV-040, NET-004, TAB-053
#[gtk::test]
fn trying_again_going_back_and_restoring_open_no_file() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.context.record_runs();
    let notes = fixture.uri_of("Notes 2.txt");
    let fail_to_open = || {
        held::unmount(&notes);
        test.window
            .network()
            .answer_mounts_with(|| Err(NetworkError::NotAFolder));
        type_path(&test, &fixture, "Notes 2.txt");
        wait_until("the share's error", || test.window.load_error().is_some());
    };

    fail_to_open();
    let saved = test.window.saved_session().expect("a tab to save");
    put_on_unmounted_share(&test.window, &notes);
    test.window.refresh();
    assert_only_shown(&test, &test.window, &fixture, "Notes 2.txt");

    fail_to_open();
    test.window
        .navigate(&fixture.uri_of("Documents"))
        .expect("a folder");
    test.wait_for_listing("Documents");
    put_on_unmounted_share(&test.window, &notes);
    test.window.go_history(Direction::Backward);
    assert_only_shown(&test, &test.window, &fixture, "Notes 2.txt");

    let restored = BrowserWindow::new(&application(), test.window.context());
    put_on_unmounted_share(&restored, &notes);
    restored.restore_session(&saved);
    assert_only_shown(&test, &restored, &fixture, "Notes 2.txt");
    restored.destroy();
}

/// Only a typed address that opens a folder marks the tab for its first
/// item to take the keyboard once listed: one that opens a file, or names
/// nothing, leaves no mark, so the next folder the tab goes to some other
/// way is not taken for the typed one. The tab used to be marked before
/// the address was looked up.
///
/// parity: SEL-020, NAV-033
#[gtk::test]
fn only_a_typed_folder_marks_its_first_item_for_the_keyboard() {
    use gtk::subclass::prelude::*;
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    test.wait_for_listing("the fixture");
    let marked = || {
        let session = test.window.imp().session.borrow();
        session
            .active()
            .is_some_and(|tab| tab.first_item_focus != crate::window::session::FirstItemFocus::None)
    };

    test.activate("location", None);
    let notes = fixture.path("Notes 2.txt").display().to_string();
    test.window.submit_address(&notes);
    wait_until("the typed file to open", || {
        test.context.recorded_launches() == [fixture.uri_of("Notes 2.txt")]
    });
    let after_a_file = marked();
    test.activate("location", None);
    test.window.submit_address("%OX_TEST_NOT_SET%/nowhere");
    wait_until("the not-found box", || test.window.has_open_dialog());
    let after_nothing = marked();

    assert!(!after_a_file, "a typed file marks nothing");
    assert!(!after_nothing, "an address that names nothing marks nothing");
}

/// A landing page typed into the address bar, This PC here, lists no
/// items, so it leaves no request for a first item behind: the folder
/// opened from it next some other way keeps the keyboard where a plain
/// navigation leaves it, without the typed folder's ring on its first
/// item. The request used to stay on the tab until the next folder was
/// listed.
///
/// parity: SEL-020, NAV-033
#[gtk::test]
fn a_typed_landing_page_leaves_no_first_item_request_behind() {
    use gtk::subclass::prelude::*;
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.wait_for_listing("Documents");
    let requested = || {
        let session = test.window.imp().session.borrow();
        session
            .active()
            .is_some_and(|tab| tab.first_item_focus != crate::window::session::FirstItemFocus::None)
    };

    go_to(&test, "This PC", crate::locations::Page::ThisPc.uri());
    let on_the_page = requested();
    test.window.navigate(&fixture.uri()).expect("the fixture");
    test.wait_for_listing("the fixture");
    wait_for(Duration::from_millis(200));

    assert!(!on_the_page, "the page asks nothing of a later listing");
    assert_eq!(
        test.window.imp().ringed_item.get(),
        None,
        "the folder opened next rings no first item"
    );
}

/// Tab with the suggestions shown puts the next one into the address, as
/// Tab completes a path in Windows' address bar, and Shift+Tab the one
/// before; without suggestions Tab moves focus as usual.
///
/// parity: NAV-030
#[gtk::test]
fn tab_takes_the_next_suggestion_and_shift_tab_the_one_before() {
    let fixture = Fixture::standard();
    fixture.write("Notes 3.txt");
    let test = TestWindow::open(&fixture.uri());
    test.wait_for_listing("the fixture");
    let address = test.window.address_bar();
    let keys = list_keys(&test);
    test.activate("location", None);
    assert!(
        !press(&keys, gdk::Key::Tab, gdk::ModifierType::empty()),
        "Tab moves on without a list"
    );
    let base = format!("{}/", fixture.root().display());
    let typed = format!("{base}No");
    address.entry().set_text(&typed);
    address.entry().set_position(-1);
    wait_until("the suggestions", || address.suggestions_shown());
    let first = format!("{base}Notes 2.txt");
    let second = format!("{base}Notes 3.txt");
    assert_eq!(address.suggestion_rows()[..2], [first.clone(), second.clone()]);

    assert!(press(&keys, gdk::Key::Tab, gdk::ModifierType::empty()));
    assert_eq!(address.entry().text(), first);
    assert!(press(&keys, gdk::Key::Tab, gdk::ModifierType::empty()));
    assert_eq!(address.entry().text(), second);
    assert!(press(
        &keys,
        gdk::Key::ISO_Left_Tab,
        gdk::ModifierType::SHIFT_MASK
    ));
    assert_eq!(address.entry().text(), first, "Shift+Tab goes back");
    assert!(address.suggestions_shown(), "the list stays open");
    assert!(address.entry().has_focus() || address.entry().focus_child().is_some());
    address.entry().emit_by_name::<()>("activate", &[]);
    wait_until("the chosen file opened", || {
        test.context.recorded_launches() == [fixture.uri_of("Notes 2.txt")]
    });
}

/// Every window lists the same typed addresses, most recent first, and a
/// new window, as after a restart, still lists them: Windows keeps them
/// for the user. Clear history forgets them everywhere and on disk.
///
/// parity: NAV-043
#[gtk::test]
fn typed_addresses_are_shared_by_every_window_and_kept_for_the_next_start() {
    let fixture = fixture_with_team_files();
    let first = TestWindow::open(&fixture.uri());
    first.wait_for_listing("the fixture");
    let second = first.open_beside(&fixture.uri());
    let team_files = fixture.path("Team files").display().to_string();
    let documents = fixture.path("Documents").display().to_string();

    go_to(&first, &team_files, &fixture.uri_of("Team files"));
    go_to(&second, &documents, &fixture.uri_of("Documents"));

    for window in [&first, &second] {
        assert_eq!(
            window.window.address_bar().typed_history(),
            [documents.clone(), team_files.clone()]
        );
    }
    let kept = TypedAddresses::open(first.settings_directory());
    assert_eq!(kept.addresses(), [documents.clone(), team_files.clone()]);

    let stored = first.settings_directory().join(TYPED_ADDRESSES_FILE);
    let restarted = TestWindow::open_prepared(&fixture.uri(), |context| {
        fs::copy(&stored, context.settings_directory().join(TYPED_ADDRESSES_FILE))
            .expect("the history is copied into the new settings");
    });
    restarted.activate("address-history", None);
    assert_eq!(
        restarted.window.address_bar().suggestion_rows(),
        [documents, team_files],
        "a new start lists them"
    );

    first.window.clear_explorer_history();
    assert!(second.window.address_bar().typed_history().is_empty());
    assert!(TypedAddresses::open(first.settings_directory())
        .addresses()
        .is_empty());
}

/// The screen point of the middle of `widget`.
fn on_screen(pointer: &mut Pointer, widget: &impl IsA<gtk::Widget>) -> (i32, i32) {
    let middle = (f64::from(widget.width()) / 2.0, f64::from(widget.height()) / 2.0);
    screen_point(pointer, widget, middle, (8, 8))
}

/// With a real pointer, Ctrl held as a crumb is dragged onto another
/// tab copies its folder there and opens no tab, as a Ctrl+drag of a
/// folder does; a Ctrl+click without a drag still opens the crumb in a
/// background tab (NAV-019).
///
/// parity: DND-001, NAV-019
#[gtk::test]
fn a_real_ctrl_drag_of_a_crumb_copies_its_folder_and_opens_no_tab() {
    let fixture = fixture_with_team_files();
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.window
        .add_tab(&fixture.uri_of("Team files"))
        .expect("a second tab");
    wait_until("Team files", || {
        test.window.current_uri() == Some(fixture.uri_of("Team files"))
    });
    test.wait_for_listing("Team files");
    crate::test_support::harness::wait_for_frames(&test.window, 3);
    let crumb = test
        .window
        .address_bar()
        .crumb_buttons()
        .pop()
        .expect("the Team files crumb");
    let from = on_screen(&mut pointer, &crumb);
    let documents_tab = crate::window::widget_tree::children(&test.window.tab_strip().tab_list())
        .next()
        .expect("the Documents tab");
    let to = on_screen(&mut pointer, &documents_tab);

    pointer.move_to(from.0, from.1);
    pointer.hold_key(gdk::Key::Control_L);
    pointer.press(Button::Primary);
    pointer.glide(from, (from.0 + 12, from.1 + 12), 4);
    pointer.glide((from.0 + 12, from.1 + 12), to, 12);
    wait_for(Duration::from_millis(600));
    pointer.release(Button::Primary);
    pointer.let_go_key(gdk::Key::Control_L);

    wait_until("the copy", || {
        fixture.path("Documents/Team files/Tone sample.mp3").is_file()
    });
    assert!(
        fixture.path("Team files/Tone sample.mp3").is_file(),
        "copied, not moved"
    );
    wait_for(Duration::from_millis(300));
    assert_eq!(test.window.tab_count(), 2, "the drag opened no tab");

    pointer.move_to(from.0, from.1);
    pointer.hold_key(gdk::Key::Control_L);
    pointer.press(Button::Primary);
    pointer.release(Button::Primary);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("the Ctrl+click's tab", || test.window.tab_count() == 3);
    assert_eq!(
        test.window.current_uri(),
        Some(fixture.uri_of("Team files")),
        "in the background"
    );
}

/// A home with the standard folders, a folder elsewhere holding its own
/// Documents, and its settings folder.
struct KnownFolderHome {
    _root: tempfile::TempDir,
    home: std::path::PathBuf,
    config: std::path::PathBuf,
    work: std::path::PathBuf,
}

impl KnownFolderHome {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("the test home has room");
        let base = fs::canonicalize(root.path()).expect("the folder resolves");
        let home = base.join("home");
        let config = base.join("config");
        let work = base.join("work");
        for folder in [
            "Desktop",
            "Documents/Letters",
            "Downloads",
            "Music",
            "Pictures",
            "Videos",
        ] {
            fs::create_dir_all(home.join(folder)).expect("a folder");
        }
        fs::create_dir_all(work.join("Documents")).expect("a folder");
        fs::create_dir_all(&config).expect("a folder");
        fs::write(home.join("Music/Tone sample.mp3"), b"ID3").expect("a file");
        Self {
            _root: root,
            home,
            config,
            work,
        }
    }

    fn locations(&self) -> ox_core::places::FolderLocations {
        ox_core::places::FolderLocations::new(self.home.clone(), &self.config)
    }

    fn uri_of(&self, name: &str) -> String {
        ox_core::location::file_uri(&self.home.join(name))
    }
}

/// The crumbs' labels.
fn crumb_labels(test: &TestWindow) -> Vec<String> {
    let crumbs = test.window.address_bar().crumb_buttons();
    crumbs
        .iter()
        .filter_map(|crumb| crumb.label().map(String::from))
        .collect()
}

/// As in Windows 11 File Explorer (checked on build 26200), typing
/// "Documents" in another folder opens the user's Documents, and the
/// address bar shows it as one "Documents" crumb; so for Desktop,
/// Downloads, Music, Pictures and Videos, in any case. The standard
/// folder wins over a folder of that name in the current folder. Its
/// subfolders' crumbs start at it.
///
/// parity: NAV-033, NAV-024
#[gtk::test]
fn typing_a_standard_folder_name_opens_it_and_its_crumbs_start_there() {
    let home = KnownFolderHome::new();
    let work = ox_core::location::file_uri(&home.work);
    let test = TestWindow::open_with_standard_folders(&work, home.locations(), |_| {});
    test.wait_for_listing("work");

    go_to(&test, "Documents", &home.uri_of("Documents"));
    assert_eq!(crumb_labels(&test), ["Documents"]);
    test.show(&home.uri_of("Documents/Letters"));
    assert_eq!(crumb_labels(&test), ["Documents", "Letters"]);
    for (typed, folder) in [
        ("music", "Music"),
        ("  Downloads  ", "Downloads"),
        ("PICTURES", "Pictures"),
        ("Videos", "Videos"),
        ("Desktop", "Desktop"),
    ] {
        go_to(&test, typed, &home.uri_of(folder));
        assert_eq!(crumb_labels(&test), [folder], "{typed}");
    }
    let history = test.window.address_bar().typed_history();
    assert_eq!(history.first().map(String::as_str), Some("Desktop"));
}

/// The address bar's first icon is the root of the location's chain, as
/// Windows 11 draws it (reference shots of build 26200): This PC's
/// monitor before Downloads ("[monitor] › Downloads", no This PC crumb)
/// and before a folder outside the home folder, Home's house before a
/// folder inside the home folder that is no standard folder, and the
/// monitor before This PC and the Recycle Bin.
///
/// parity: NAV-025
#[gtk::test]
fn the_address_bars_icon_is_the_root_of_the_location() {
    let home = KnownFolderHome::new();
    std::fs::create_dir(home.home.join("Projects")).expect("a folder");
    let test = TestWindow::open_with_standard_folders(&home.uri_of("Downloads"), home.locations(), |_| {});
    test.wait_for_listing("Downloads");
    let bar = test.window.address_bar();
    let monitor = Some("ox-desktop-20-symbolic".to_owned());
    let house = Some("ox-home-20-symbolic".to_owned());

    assert_eq!(bar.shown_icon_name(), monitor, "Downloads");
    assert_eq!(crumb_labels(&test), ["Downloads"]);
    test.show(&home.uri_of("Documents/Letters"));
    assert_eq!(bar.shown_icon_name(), monitor, "inside Documents");
    test.show(&ox_core::location::file_uri(&home.work));
    assert_eq!(bar.shown_icon_name(), monitor, "outside the home folder");
    test.show(crate::locations::Page::ThisPc.uri());
    assert_eq!(bar.shown_icon_name(), monitor, "This PC");
    test.show(ox_core::location::TRASH_URI);
    assert_eq!(bar.shown_icon_name(), monitor, "the Recycle Bin");
    test.show(&ox_core::location::file_uri(&glib::home_dir()));
    assert_eq!(bar.shown_icon_name(), house, "the home folder");
}

/// While an address is typed, the list under it offers the typed
/// addresses that start with the text, before the folder's names, as
/// Windows' address bar does; so the history is reachable without the
/// button Windows does not have.
///
/// parity: NAV-043, NAV-030
#[gtk::test]
fn typing_offers_the_typed_addresses_that_start_with_the_text() {
    let fixture = fixture_with_team_files();
    let test = TestWindow::open(&fixture.uri());
    test.wait_for_listing("the fixture");
    let address = test.window.address_bar();
    let team = fixture.path("Team files").display().to_string();
    go_to(&test, &team, &fixture.uri_of("Team files"));
    go_to(&test, "Recycle Bin", ox_core::location::TRASH_URI);

    test.activate("location", None);
    let entry = address.entry();
    entry.set_text("rec");
    entry.set_position(-1);
    wait_until("the matching typed address", || address.suggestions_shown());
    assert_eq!(address.suggestion_rows(), ["Recycle Bin"]);

    let typed = format!("{}/", fixture.root().display());
    entry.set_text(&typed);
    entry.set_position(-1);
    wait_until("the names", || {
        address.suggestion_rows().len() > 1 && address.suggestion_rows()[0] == team
    });
    let rows = address.suggestion_rows();
    assert_eq!(rows[0], team, "the typed address first");
    assert_eq!(
        rows.iter()
            .filter(|row| **row == team || **row == format!("{team}/"))
            .count(),
        1,
        "once, not again as a name"
    );
}
