// SPDX-License-Identifier: AGPL-3.0-only
//! The Location tab of a standard folder in a real window: checking a new
//! location, applying it with consent, and moving the old folder's files
//! through the transfer engine. Every folder, `user-dirs.dirs` included,
//! lies in a temporary directory; `xdg-user-dirs-update` is simulated.

use std::fs;
use std::path::{Path, PathBuf};

use gtk::prelude::*;
use ox_core::folder_locations::{FolderRelocation, RelocationError, UserDirsUpdater};
use ox_core::location::file_uri;
use ox_core::places::{FolderLocations, KnownFolder};

use super::file_ops_support::{open_dialog, press_accelerator};
use super::item_dialogs::{check, dialog_over_properties, general, message_over, press};
use crate::integration::BraveDialog;
use crate::properties::{LocationPanel, PropertiesWindow};
use crate::test_support::harness::{descendants, wait_until, TestWindow};
use crate::window::menu_popover::MenuStyle;
use crate::window::sidebar::entries::RowTarget;

/// Writes the requested line into `user-dirs.dirs`, as the real tool does.
#[derive(Debug)]
struct WritingUpdater {
    user_dirs_file: PathBuf,
}

impl UserDirsUpdater for WritingUpdater {
    fn set_folder(&self, folder: KnownFolder, path: &Path) -> Result<(), RelocationError> {
        let line = format!("XDG_{}_DIR=\"{}\"\n", folder.xdg_key(), path.display());
        fs::write(&self.user_dirs_file, line).map_err(|_| RelocationError::UpdaterFailed)
    }
}

/// A home whose Documents folder holds a file, a folder and a file whose
/// name the new location already has, and an empty-but-one new location.
struct Folders {
    _root: tempfile::TempDir,
    home: PathBuf,
    config: PathBuf,
    documents: PathBuf,
    destination: PathBuf,
}

impl Folders {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("the test home has room for folders");
        let base = fs::canonicalize(root.path()).expect("the folder resolves");
        let home = base.join("home");
        let config = base.join("config");
        let documents = home.join("Documents");
        let destination = base.join("data").join("My documents");
        for folder in [&config, &documents.join("Taxes"), &destination] {
            fs::create_dir_all(folder).expect("the fixture folder is created");
        }
        fs::write(documents.join("plan.txt"), b"old plan").expect("a file");
        fs::write(documents.join("Taxes").join("2025.txt"), b"taxes").expect("a nested file");
        fs::write(documents.join("notes.txt"), b"old notes").expect("a conflicting file");
        fs::write(destination.join("notes.txt"), b"new notes").expect("the file already there");
        Self {
            _root: root,
            home,
            config,
            documents,
            destination,
        }
    }

    fn locations(&self) -> FolderLocations {
        FolderLocations::new(self.home.clone(), &self.config)
    }

    /// The relocation over these folders.
    fn relocation(&self, state: &Path) -> FolderRelocation {
        relocation(self.locations(), &self.config, state)
    }
}

/// The relocation over `locations`, whose `user-dirs.dirs` lies in
/// `config`. Its folders lie under the system's temporary folder and so
/// accept no temporary roots.
fn relocation(locations: FolderLocations, config: &Path, state: &Path) -> FolderRelocation {
    let updater = WritingUpdater {
        user_dirs_file: config.join("user-dirs.dirs"),
    };
    FolderRelocation::new(locations, state.to_owned())
        .with_updater(updater)
        .with_mount_reader(Box::new(|| Ok(Vec::new())))
        .with_temporary_roots(Vec::new())
}

/// Opening Documents' Properties shows the Location tab; a checked and
/// consented new location is applied, then Windows 11's question moves the
/// files, and a name the new folder has already is asked about and, when
/// skipped, stays in the old folder: no file is lost or overwritten.
///
/// parity: PROP-017, PROP-031
#[gtk::test]
fn the_location_tab_moves_documents_and_offers_to_move_its_files() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test =
        TestWindow::open_with_standard_folders(&file_uri(&folders.home), folders.locations(), |context| {
            context.use_folder_relocation(folders.relocation(&state));
        });
    test.activate("properties-of", Some(&file_uri(&folders.documents)));
    let panel = location_panel(&test);
    assert!(
        !panel.sync_brave_box().is_visible(),
        "Brave's box is for Downloads"
    );
    let field = panel.location_field();
    wait_until("the current location", || {
        field.text() == folders.documents.to_string_lossy().as_ref()
    });

    field.set_text(&folders.destination.to_string_lossy());
    press(&panel, "Check location");
    let checked = format!("Local folder · {}", folders.destination.display());
    wait_until("the check", || panel.status_text() == checked);
    assert!(!panel.can_apply(), "Apply waits for consent");
    panel.set_consent(true);
    assert!(panel.can_apply());
    press(&panel, "Apply location");

    let question = open_dialog(&test);
    assert_eq!(question.title_text(), "Move files");
    assert_eq!(question.button_labels(), ["Don't move", "Move files"]);
    let user_dirs = fs::read_to_string(folders.config.join("user-dirs.dirs")).expect("the new setting");
    assert!(user_dirs.contains(&folders.destination.display().to_string()));
    question.press("Move files");
    super::file_ops_support::answer_conflicts(&test, super::file_ops_support::ConflictAnswer::Skip);

    // The user chose Skip: as in Windows, no report follows.
    wait_until("the status", || {
        panel.status_text().contains("Some items stayed in")
    });
    assert!(
        super::file_ops_support::dialog_over(&test).is_none(),
        "nothing is reported about the skipped name"
    );
    let read = |path: PathBuf| fs::read_to_string(path).expect("the file is kept");
    assert_eq!(read(folders.destination.join("Taxes").join("2025.txt")), "taxes");
    assert_eq!(read(folders.destination.join("notes.txt")), "new notes");
    assert_eq!(read(folders.documents.join("notes.txt")), "old notes");
    assert!(!folders.documents.join("plan.txt").exists());
}

/// A checked and consented location is applied by the window's OK, as
/// by Apply location.
///
/// parity: PROP-017
#[gtk::test]
fn ok_applies_a_checked_and_consented_location() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test =
        TestWindow::open_with_standard_folders(&file_uri(&folders.home), folders.locations(), |context| {
            context.use_folder_relocation(folders.relocation(&state));
        });
    test.activate("properties-of", Some(&file_uri(&folders.documents)));
    let panel = location_panel(&test);
    let window = test.window.properties_windows().remove(0);
    let field = panel.location_field();
    wait_until("the current location", || {
        field.text() == folders.documents.to_string_lossy().as_ref()
    });
    field.set_text(&folders.destination.to_string_lossy());
    press(&panel, "Check location");
    wait_until("the check", || panel.status_text().starts_with("Local folder"));
    assert!(
        window.apply_button().is_sensitive(),
        "Apply takes a typed location"
    );
    panel.set_consent(true);
    assert!(window.apply_button().is_sensitive());

    window.ok_button().emit_clicked();

    let question = open_dialog(&test);
    assert_eq!(question.title_text(), "Move files");
    question.press("Don't move");
    let user_dirs = fs::read_to_string(folders.config.join("user-dirs.dirs")).expect("the new setting");
    assert!(user_dirs.contains(&folders.destination.display().to_string()));
    wait_until("the window to close", || window.is_closed());
}

/// A typed location, never checked, is checked and applied by the
/// window's OK when the consent box is ticked, as Windows applies a
/// typed Location on OK.
///
/// parity: PROP-017
#[gtk::test]
fn ok_checks_and_applies_a_typed_location() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test = open_documents(&folders, &state);
    let (window, panel) = typed_destination(&test, &folders);
    panel.set_consent(true);

    window.ok_button().emit_clicked();

    let question = open_dialog(&test);
    assert_eq!(question.title_text(), "Move files");
    question.press("Don't move");
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        folders.destination
    );
    wait_until("the window to close", || window.is_closed());
}

/// Without the consent box, the window's OK says to tick it and keeps the
/// window open, changing nothing; Cancel then drops the typed location,
/// as Windows' Cancel does.
///
/// parity: PROP-017
#[gtk::test]
fn ok_without_consent_says_so_and_cancel_drops_the_typed_location() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test = open_documents(&folders, &state);
    let (window, _panel) = typed_destination(&test, &folders);

    window.ok_button().emit_clicked();

    let message = message_over(&window);
    assert_eq!(
        message.message_text(),
        "Tick ‘Change the system folder location; leave existing files in place.’ to apply the new location."
    );
    message.press("OK");
    assert!(!window.is_closed(), "the window stays open");
    window.press("Cancel");
    wait_until("the window to close", || window.is_closed());
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        folders.documents
    );
}

/// The current location written another way, with a trailing `/` or as
/// `~/Documents`, is no change for the window's Apply; another folder is.
///
/// parity: PROP-017
#[gtk::test]
fn the_current_location_written_another_way_is_no_change() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test = open_documents(&folders, &state);
    let (window, panel) = typed_destination(&test, &folders);
    assert!(window.apply_button().is_sensitive(), "another folder");
    let field = panel.location_field();
    for same in [
        format!("{}/", folders.documents.display()),
        "~/Documents".to_owned(),
    ] {
        field.set_text(&same);
        assert!(
            !window.apply_button().is_sensitive(),
            "{same} is where Documents is"
        );
    }
}

/// OK on a typed folder that fails its check says why and keeps the
/// window open, writing nothing.
///
/// parity: PROP-017
#[gtk::test]
fn ok_on_a_failed_check_keeps_the_window_and_the_setting() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test = open_documents(&folders, &state);
    let (window, panel) = typed_destination(&test, &folders);
    let nowhere = folders.home.join("Gone").join("Deeper");
    panel.location_field().set_text(&nowhere.to_string_lossy());
    panel.set_consent(true);

    window.ok_button().emit_clicked();

    let message = message_over(&window);
    assert_ne!(panel.status_text(), "");
    assert_eq!(message.message_text(), panel.status_text());
    message.press("OK");
    assert!(!window.is_closed(), "the window stays open");
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        folders.documents
    );
}

/// OK's own check of a missing folder asks Create Folder: Yes creates
/// it and applies it; No writes nothing, keeps the window open and shows
/// no second message.
///
/// parity: PROP-017
#[gtk::test]
fn ok_offers_to_create_a_missing_typed_folder() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test = open_documents(&folders, &state);
    let (window, panel) = typed_destination(&test, &folders);
    let records = folders.home.join("Records");
    panel.location_field().set_text(&records.to_string_lossy());
    panel.set_consent(true);

    window.ok_button().emit_clicked();
    let question = message_over(&window);
    assert_eq!(question.title_text(), "Create Folder");
    question.press("No");
    wait_until("OK to finish", || window.ok_button().is_sensitive());
    assert!(dialog_over_properties(&window).is_none(), "no second message");
    assert!(!window.is_closed(), "the window stays open");
    assert!(!records.exists());
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        folders.documents
    );

    window.ok_button().emit_clicked();
    message_over(&window).press("Yes");
    open_dialog(&test).press("Don't move");
    wait_until("the window to close", || window.is_closed());
    assert!(records.is_dir(), "OK created the folder");
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        records
    );
}

/// Apply, then OK, changes the location once.
///
/// parity: PROP-017
#[gtk::test]
fn apply_then_ok_changes_the_location_once() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test = open_documents(&folders, &state);
    let (window, panel) = typed_destination(&test, &folders);
    panel.set_consent(true);
    let backups = || fs::read_dir(state.join("location-backups")).map_or(0, Iterator::count);

    window.apply_button().emit_clicked();
    open_dialog(&test).press("Don't move");
    wait_until("the change", || {
        panel.status_text().starts_with("Location updated")
    });
    assert!(!window.apply_button().is_sensitive(), "nothing left to apply");
    assert_eq!(backups(), 1);
    window.ok_button().emit_clicked();
    wait_until("the window to close", || window.is_closed());

    assert!(
        super::file_ops_support::dialog_over(&test).is_none(),
        "no second question"
    );
    assert_eq!(backups(), 1, "one change only");
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        folders.destination
    );
}

/// A window over `folders`' home whose standard folders move through
/// their relocation, with state in `state`.
fn open_documents(folders: &Folders, state: &Path) -> TestWindow {
    TestWindow::open_with_standard_folders(&file_uri(&folders.home), folders.locations(), |context| {
        context.use_folder_relocation(folders.relocation(state));
    })
}

/// Documents' Properties with the new destination typed in, unchecked.
fn typed_destination(test: &TestWindow, folders: &Folders) -> (PropertiesWindow, LocationPanel) {
    test.activate("properties-of", Some(&file_uri(&folders.documents)));
    let panel = location_panel(test);
    let window = test.window.properties_windows().remove(0);
    let field = panel.location_field();
    wait_until("the current location", || {
        field.text() == folders.documents.to_string_lossy().as_ref()
    });
    assert!(!window.apply_button().is_sensitive(), "nothing typed yet");
    field.set_text(&folders.destination.to_string_lossy());
    (window, panel)
}

/// Read-only on General, applied with a new location by the same OK,
/// reaches the files before Location moves them: they arrive read-only.
///
/// parity: PROP-003, PROP-017
#[gtk::test]
fn read_only_reaches_the_files_before_location_moves_them() {
    use std::os::unix::fs::PermissionsExt;

    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test =
        TestWindow::open_with_standard_folders(&file_uri(&folders.home), folders.locations(), |context| {
            context.use_folder_relocation(folders.relocation(&state));
        });
    test.activate("properties-of", Some(&file_uri(&folders.documents)));
    let panel = location_panel(&test);
    let window = test.window.properties_windows().remove(0);
    let field = panel.location_field();
    wait_until("the current location", || {
        field.text() == folders.documents.to_string_lossy().as_ref()
    });
    field.set_text(&folders.destination.to_string_lossy());
    press(&panel, "Check location");
    wait_until("the check", || panel.status_text().starts_with("Local folder"));
    panel.set_consent(true);
    check(&general(&window), "Read-only (Only applies to files in folder)").set_active(true);

    window.ok_button().emit_clicked();
    super::item_dialogs::answer_attribute_changes(
        &window,
        "Apply changes to this folder, subfolders and files",
        "OK",
    );

    open_dialog(&test).press("Move files");
    super::file_ops_support::answer_conflicts(&test, super::file_ops_support::ConflictAnswer::Skip);
    wait_until("the window to close", || window.is_closed());
    let mode = |path: PathBuf| fs::metadata(path).expect("the file").permissions().mode() & 0o777;
    assert_eq!(mode(folders.destination.join("plan.txt")), 0o444);
    assert_eq!(mode(folders.destination.join("Taxes").join("2025.txt")), 0o444);
}

/// Brave's follow-up shows for Downloads only, starts unticked and, when
/// ticked, opens Brave's own dialog for the new folder after Apply.
///
/// parity: PROP-018
#[gtk::test]
fn a_ticked_brave_follow_up_opens_brave_s_dialog_after_moving_downloads() {
    let folders = Folders::new();
    let state = folders.home.join(".config-state");
    let test =
        TestWindow::open_with_standard_folders(&file_uri(&folders.home), folders.locations(), |context| {
            context.use_folder_relocation(folders.relocation(&state));
        });
    let downloads = folders.home.join("Downloads");
    fs::create_dir(&downloads).expect("the Downloads folder is created");
    test.activate("properties-of", Some(&file_uri(&downloads)));
    let panel = location_panel(&test);
    let sync_brave = panel.sync_brave_box();
    assert!(sync_brave.is_visible() && !sync_brave.is_active());

    sync_brave.set_active(true);
    let field = panel.location_field();
    wait_until("the current location", || !field.text().is_empty());
    field.set_text(&folders.destination.to_string_lossy());
    press(&panel, "Check location");
    wait_until("the check", || panel.status_text().starts_with("Local folder"));
    panel.set_consent(true);
    press(&panel, "Apply location");

    wait_until("Brave's dialog", || brave_dialog(&test).is_some());
    brave_dialog(&test).expect("it is open").close();
}

/// The Location tab of the Properties window `test` opened.
fn location_panel(test: &TestWindow) -> LocationPanel {
    wait_until("the Properties window", || {
        !test.window.properties_windows().is_empty()
    });
    let window = test.window.properties_windows().remove(0);
    let panels = descendants::<LocationPanel>(&window);
    panels
        .into_iter()
        .next()
        .expect("a standard folder has a Location tab")
}

/// Brave's download-folder dialog over `test`'s window, if one shows.
fn brave_dialog(test: &TestWindow) -> Option<BraveDialog> {
    let toplevels = gtk::Window::list_toplevels().into_iter();
    let mut dialogs = toplevels.filter_map(|window| window.downcast::<BraveDialog>().ok());
    dialogs.find(|dialog| dialog.transient_for().as_ref() == Some(test.window.upcast_ref()))
}

/// A home whose `user-dirs.dirs` holds `lines`, with a Videos folder of
/// its own, as `xdg-user-dirs-update` leaves it after the other folders
/// went missing at login.
struct StandardFolders {
    _root: tempfile::TempDir,
    home: PathBuf,
    config: PathBuf,
}

impl StandardFolders {
    fn new(lines: &str) -> Self {
        let root = tempfile::tempdir().expect("the test home has room for folders");
        let base = fs::canonicalize(root.path()).expect("the folder resolves");
        let home = base.join("home");
        let config = base.join("config");
        for folder in [&config, &home.join("Videos")] {
            fs::create_dir_all(folder).expect("the fixture folder is created");
        }
        fs::write(config.join("user-dirs.dirs"), lines).expect("user-dirs.dirs is written");
        Self {
            _root: root,
            home,
            config,
        }
    }

    fn locations(&self) -> FolderLocations {
        FolderLocations::new(self.home.clone(), &self.config)
    }

    /// A window on the home folder whose standard folders are these, once
    /// it has read them.
    fn open(&self, state: &Path) -> TestWindow {
        let relocation = relocation(self.locations(), &self.config, state);
        let test =
            TestWindow::open_with_standard_folders(&file_uri(&self.home), self.locations(), |context| {
                context.use_folder_relocation(relocation);
            });
        let configured = self.locations().read_paths().quick_access_places();
        wait_until("the configured standard folders", || {
            test.window.context().known_folders() == configured
        });
        test
    }
}

/// Opens the Properties of the Quick access row `label` from its menu, as
/// the user does, and returns the window that shows them.
fn properties_from_pin(test: &TestWindow, label: &str) -> PropertiesWindow {
    let before = test.window.properties_windows();
    wait_until("the pin's menu", || {
        let menu = test.window.sidebar().right_click_row(label);
        let shown = menu.is_visible() && menu.row_labels().iter().any(|row| row == "Properties");
        if !shown {
            menu.popdown();
        }
        shown
    });
    let menu = test.window.sidebar().right_click_row(label);
    menu.click_row("Properties");
    wait_until("the Properties window", || {
        test.window
            .properties_windows()
            .iter()
            .any(|window| !before.contains(window))
    });
    let windows = test.window.properties_windows();
    windows
        .into_iter()
        .find(|window| !before.contains(window))
        .expect("a new Properties window")
}

/// The Location tab of `window`, if it has one.
fn location_tab(window: &PropertiesWindow) -> Option<LocationPanel> {
    descendants::<LocationPanel>(window).into_iter().next()
}

/// The Quick access row `label`: where it leads.
fn row_location(test: &TestWindow, label: &str) -> Option<String> {
    test.window
        .sidebar()
        .entries_for_tests()
        .into_iter()
        .find(|entry| entry.label == label)
        .and_then(|entry| match entry.target {
            RowTarget::Location(uri) => Some(uri),
            _ => None,
        })
}

/// Documents set to the home folder as `line` writes it, Pictures too:
/// each row still opens the home folder under its own name, as Windows
/// follows a known folder's path, and each opens its own Properties, with
/// its Location tab saying where it points. The home folder's own
/// Properties are not Documents'. Restore default offers to create the
/// missing `~/Documents`, which then applies.
fn a_standard_folder_set_to_home_keeps_its_location_tab(line: &str) {
    let folders = StandardFolders::new(&format!(
        "XDG_DOCUMENTS_DIR=\"{line}\"\nXDG_PICTURES_DIR=\"$HOME\"\nXDG_VIDEOS_DIR=\"$HOME/Videos\"\n"
    ));
    let state = folders.home.join(".config-state");
    let test = folders.open(&state);
    let home = file_uri(&folders.home);
    assert_eq!(row_location(&test, "Documents"), Some(home.clone()));
    assert_eq!(row_location(&test, "Pictures"), Some(home.clone()));

    let documents = properties_from_pin(&test, "Documents");
    assert_eq!(documents.title().as_deref(), Some("Documents Properties"));
    let panel = location_tab(&documents).expect("Documents has its Location tab");
    let field = panel.location_field();
    wait_until("the current location", || {
        field.text() == folders.home.to_string_lossy().as_ref()
    });
    let default = folders.home.join("Documents");
    assert_eq!(
        panel.status_text(),
        format!(
            "Documents is set to your home folder. Restore default sets it back to {}. \
             Linux sets a standard folder to your home folder when its folder is missing at login.",
            default.display()
        )
    );

    let pictures = properties_from_pin(&test, "Pictures");
    assert_ne!(pictures, documents, "Pictures has a window of its own");
    assert_eq!(pictures.title().as_deref(), Some("Pictures Properties"));
    assert!(location_tab(&pictures).is_some(), "Pictures has its Location tab");
    pictures.close();

    let before = test.window.properties_windows();
    test.activate("properties-of", Some(&home));
    let new_window = || {
        let windows = test.window.properties_windows();
        windows.into_iter().find(|window| !before.contains(window))
    };
    wait_until("the home folder's Properties", || new_window().is_some());
    let home_window = new_window().expect("the home folder's window");
    assert_ne!(home_window.title().as_deref(), Some("Documents Properties"));
    assert!(
        location_tab(&home_window).is_none(),
        "the home folder is no standard folder"
    );
    home_window.close();

    press(&panel, "Restore default");
    assert_eq!(field.text(), default.to_string_lossy().as_ref());
    press(&panel, "Check location");
    let question = message_over(&documents);
    assert_eq!(question.title_text(), "Create Folder");
    question.press("Yes");
    let checked = format!("New folder, created when you apply · {}", default.display());
    wait_until("the check", || panel.status_text() == checked);
    assert!(
        !default.exists(),
        "as in Windows, the folder is made on Apply, not by the question"
    );
    panel.set_consent(true);
    press(&panel, "Apply location");
    wait_until("the change", || {
        panel.status_text() == "Location updated. Configuration backed up. No files moved."
    });
    assert!(default.is_dir(), "Apply created the default folder");
    let paths = folders.locations().read_paths();
    assert_eq!(paths.path(KnownFolder::Documents), default);
    assert!(
        super::file_ops_support::dialog_over(&test).is_none(),
        "nothing moves out of home"
    );
}

/// `XDG_DOCUMENTS_DIR="$HOME/"`, as `xdg-user-dirs-update` writes a
/// folder missing at login.
///
/// parity: PROP-017, PROP-031
#[gtk::test]
fn documents_set_to_home_with_a_slash_keeps_its_location_tab() {
    a_standard_folder_set_to_home_keeps_its_location_tab("$HOME/");
}

/// `XDG_DOCUMENTS_DIR="$HOME"`.
///
/// parity: PROP-017, PROP-031
#[gtk::test]
fn documents_set_to_home_keeps_its_location_tab() {
    a_standard_folder_set_to_home_keeps_its_location_tab("$HOME");
}

/// A standard folder set to a folder that is not there keeps its Location
/// tab, which says so, and a folder of its own shows its path alone.
///
/// parity: PROP-017
#[gtk::test]
fn a_missing_standard_folder_keeps_its_location_tab_and_a_present_one_is_unchanged() {
    let folders = StandardFolders::new("XDG_MUSIC_DIR=\"$HOME/Gone\"\nXDG_VIDEOS_DIR=\"$HOME/Videos\"\n");
    let state = folders.home.join(".config-state");
    let test = folders.open(&state);

    let music = properties_from_pin(&test, "Music");
    assert_eq!(music.title().as_deref(), Some("Music Properties"));
    let panel = location_tab(&music).expect("Music has its Location tab");
    let field = panel.location_field();
    let gone = folders.home.join("Gone");
    wait_until("the current location", || {
        field.text() == gone.to_string_lossy().as_ref()
    });
    assert_eq!(
        panel.status_text(),
        format!(
            "Music is set to a folder that does not exist. Restore default sets it back to {}.",
            folders.home.join("Music").display()
        )
    );

    let videos = properties_from_pin(&test, "Videos");
    assert_eq!(videos.title().as_deref(), Some("Videos Properties"));
    let panel = location_tab(&videos).expect("Videos has its Location tab");
    let field = panel.location_field();
    let path = folders.home.join("Videos");
    wait_until("the current location", || {
        field.text() == path.to_string_lossy().as_ref()
    });
    assert_eq!(panel.status_text(), "");
}

/// With Documents set to the home folder, Alt+Enter on its row in the
/// navigation pane opens Documents' own Properties, with its Location tab,
/// as the row's menu says; Previous versions on the row's classic menu
/// brings that same window forward on its Previous versions tab, never
/// the home folder's.
///
/// parity: PROP-017, SIDE-014
#[gtk::test]
fn alt_enter_and_previous_versions_on_a_pin_at_home_open_the_standard_folders_window() {
    let folders = StandardFolders::new("XDG_DOCUMENTS_DIR=\"$HOME/\"\nXDG_VIDEOS_DIR=\"$HOME/Videos\"\n");
    let state = folders.home.join(".config-state");
    let test = folders.open(&state);
    assert_eq!(row_location(&test, "Documents"), Some(file_uri(&folders.home)));
    let sidebar = test.window.sidebar();

    sidebar.focus_row_for_tests("Documents");
    assert!(press_accelerator(sidebar.list(), "<Alt>Return"), "Alt+Enter runs");
    wait_until("a Properties window", || {
        !test.window.properties_windows().is_empty()
    });
    let windows = test.window.properties_windows();
    let [documents] = windows.as_slice() else {
        panic!("one Properties window, not {}", windows.len());
    };
    assert_eq!(documents.title().as_deref(), Some("Documents Properties"));
    assert!(
        location_tab(documents).is_some(),
        "Documents has its Location tab"
    );
    documents.select_tab("general");

    let menu = sidebar.right_click_row("Documents");
    menu.click_row("Show more options");
    wait_until("the classic menu", || {
        menu.style() == MenuStyle::Classic && menu.is_visible()
    });
    menu.click_row("Previous versions");
    wait_until("the Previous versions tab", || {
        documents.selected_tab().as_deref() == Some("versions") || test.window.properties_windows().len() > 1
    });
    let windows = test.window.properties_windows();
    let titles: Vec<_> = windows.iter().map(GtkWindowExt::title).collect();
    assert_eq!(
        windows.as_slice(),
        std::slice::from_ref(documents),
        "one window: {titles:?}"
    );
    assert_eq!(documents.selected_tab().as_deref(), Some("versions"));
}

/// Restore default, Check location and Yes to "Create Folder", then
/// Properties closed without applying: no folder is left behind, as in
/// Windows, which creates it only on OK or Apply. The same steps ended
/// with the window's OK create it and apply the change.
///
/// parity: PROP-017, PROP-031
#[gtk::test]
fn a_new_folder_is_created_by_ok_and_never_by_closing() {
    let folders = StandardFolders::new("XDG_DOCUMENTS_DIR=\"$HOME/\"\nXDG_VIDEOS_DIR=\"$HOME/Videos\"\n");
    let state = folders.home.join(".config-state");
    let test = folders.open(&state);
    let default = folders.home.join("Documents");
    let checked = format!("New folder, created when you apply · {}", default.display());
    let check_new_folder = |window: &PropertiesWindow| {
        let panel = location_tab(window).expect("Documents has its Location tab");
        let field = panel.location_field();
        wait_until("the current location", || {
            field.text() == folders.home.to_string_lossy().as_ref()
        });
        press(&panel, "Restore default");
        press(&panel, "Check location");
        message_over(window).press("Yes");
        wait_until("the check", || panel.status_text() == checked);
        panel
    };

    let documents = properties_from_pin(&test, "Documents");
    check_new_folder(&documents);
    documents.close();
    wait_until("the window to close", || {
        test.window.properties_windows().is_empty()
    });
    assert!(!default.exists(), "closing without applying creates nothing");
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        folders.home
    );

    let documents = properties_from_pin(&test, "Documents");
    let panel = check_new_folder(&documents);
    assert!(!default.exists());
    panel.set_consent(true);
    documents.ok_button().emit_clicked();
    wait_until("the change", || {
        folders.locations().read_paths().path(KnownFolder::Documents) == default
    });
    assert!(default.is_dir(), "OK created the folder");
    wait_until("the window to close", || documents.is_closed());
}

/// Documents set to the home folder, with `~/Documents` there: the path
/// typed in, checked, consented and applied by Apply location is written
/// to `user-dirs.dirs`, and Documents' Properties opened again, or in a
/// new window, show it.
///
/// parity: PROP-017
#[gtk::test]
fn a_typed_location_applied_from_home_shows_when_properties_open_again() {
    let folders = StandardFolders::new("XDG_DOCUMENTS_DIR=\"$HOME\"\nXDG_VIDEOS_DIR=\"$HOME/Videos\"\n");
    let documents = folders.home.join("Documents");
    fs::create_dir(&documents).expect("the folder is created");
    let state = folders.home.join(".config-state");
    let test = folders.open(&state);
    let shown_location = |test: &TestWindow| {
        let window = properties_from_pin(test, "Documents");
        let field = location_tab(&window)
            .expect("Documents has its Location tab")
            .location_field();
        wait_until("the current location", || !field.text().is_empty());
        (window, field.text().to_string())
    };

    let (window, _) = shown_location(&test);
    let panel = location_tab(&window).expect("Documents has its Location tab");
    panel.location_field().set_text(&documents.to_string_lossy());
    press(&panel, "Check location");
    wait_until("the check", || panel.status_text().starts_with("Local folder"));
    panel.set_consent(true);
    press(&panel, "Apply location");
    wait_until("the change", || {
        panel.status_text().starts_with("Location updated")
    });
    assert_eq!(
        folders.locations().read_paths().path(KnownFolder::Documents),
        documents
    );
    window.close();
    wait_until("the window to close", || window.is_closed());

    let (window, shown) = shown_location(&test);
    assert_eq!(shown, documents.to_string_lossy());
    window.close();
    let (window, shown) = shown_location(&folders.open(&state));
    assert_eq!(shown, documents.to_string_lossy());
    window.close();
}
