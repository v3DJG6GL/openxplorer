// SPDX-License-Identifier: AGPL-3.0-only
//! Files a cloud client keeps online only (DEV-016): in a folder treated
//! as an `OpenVFS` mount, which no test can mount, nothing reads a file
//! whose attribute says it is online only, neither the listing, the
//! views, the Details pane, the Preview pane, the pane following the
//! pointer nor Quick preview, until the user presses "Download and
//! preview". An inotify watch on the fixture files sees every open.

use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::fs;

use ox_core::cloud_files::{self, OpenWatch, PretendedMount};
use ox_core::location::{file_uri, same_location};

use super::geometry::laid_out_with_details_pane;
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pictures::png_sized;
use crate::window::quick_preview::Shows;

/// The text of the fixture's text files.
const TEXT: &str = "Synthetic test data\n";

/// "Example projects", treated as an `OpenVFS` mount: "Agenda.txt" is
/// here, "Minutes.txt" and the picture "Harbor.png" are kept online only.
/// `None` where the temporary folder keeps no user attributes.
fn cloud_fixture() -> Option<(Fixture, PretendedMount)> {
    let fixture = Fixture::empty();
    if !cloud_files::keeps_user_attributes_for_tests(fixture.root()) {
        return None;
    }
    fixture.write("Agenda.txt");
    fixture.write("Minutes.txt");
    fs::write(fixture.path("Harbor.png"), png_sized(400, 200, 0x33_6699)).expect("the picture");
    cloud_files::mark_for_tests(&fixture.path("Agenda.txt"), 0, 0).expect("attribute");
    cloud_files::mark_for_tests(&fixture.path("Minutes.txt"), 1, 1).expect("attribute");
    cloud_files::mark_for_tests(&fixture.path("Harbor.png"), 1, 0).expect("attribute");
    let mount = cloud_files::pretend_openvfs_mount(fixture.root());
    Some((fixture, mount))
}

/// The files kept online only, watched.
fn watch_online_only(fixture: &Fixture) -> OpenWatch {
    OpenWatch::new(&[&fixture.path("Minutes.txt"), &fixture.path("Harbor.png")])
}

/// Listing the folder, showing it at Large icons, the Details pane, the
/// Preview pane and the pane following the pointer read no file kept
/// online only: the Preview pane says "Available when online" under the
/// file's icon with "Download and preview"; a file that is here previews
/// as anywhere. Pressing the button reads the file and shows its text.
///
/// parity: DEV-016
#[gtk::test]
fn the_preview_pane_reads_a_file_kept_online_only_only_when_asked() {
    let Some((fixture, _mount)) = cloud_fixture() else {
        return;
    };
    let watch = watch_online_only(&fixture);
    let test = laid_out_with_details_pane(&fixture.uri());
    test.activate("view", Some("large"));
    let pane = test.window.imp().details_pane.get();
    test.select_named("Harbor.png");
    test.select_named("Minutes.txt");
    wait_for(Duration::from_millis(400));
    assert!(!watch.opened(), "the listing, views or Details pane read a file");

    test.activate("preview-pane", None);
    wait_for_frames(&test.window, 2);
    test.select_named("Agenda.txt");
    wait_until("the text of a file that is here", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });
    test.select_named("Minutes.txt");
    wait_until("the online-only page", || {
        pane.online_only_message().as_deref() == Some("Available when online")
    });
    let page = pane.shown_online_page().expect("the page");
    assert!(
        descendants::<gtk::Box>(&page)
            .iter()
            .any(|chip| chip.has_css_class("cloud-chip") && chip.is_mapped()),
        "the cloud on the file's icon"
    );
    test.select_named("Harbor.png");
    wait_until("the online-only page of the picture", || {
        pane.online_only_button().is_some()
    });
    // The pane following the pointer describes the file under it.
    let position = test.position_of("Minutes.txt");
    let item = test.window.folder_pane().model().item(position).expect("listed");
    pane.set_hovered(Some(item));
    test.window.update_details_pane();
    wait_for(Duration::from_millis(400));
    assert!(pane.online_only_button().is_some(), "the hovered file waits too");
    assert!(!watch.opened(), "the Preview pane read a file kept online only");
    pane.set_hovered(None);
    test.window.update_details_pane();

    test.select_named("Minutes.txt");
    let button = pane.online_only_button().expect("Download and preview");
    let label = crate::window::widget_tree::descendants::<gtk::Label>(&button);
    assert_eq!(label[0].text(), "Download and preview");
    let _client = crate::online_only::tests_client::marks_downloads();
    button.emit_clicked();

    wait_until("the downloaded text", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });
    assert!(watch.opened(), "the download read the file");
}

/// The Details pane's full preview reads no file kept online only either:
/// it shows "Download and preview" above the file's name and Details,
/// for a text and a picture alike, the pane following the pointer too;
/// pressing it reads the file and shows its text there.
///
/// parity: DEV-016, PROP-011
#[gtk::test]
fn the_details_pane_offers_download_and_preview_and_reads_nothing_before() {
    let Some((fixture, _mount)) = cloud_fixture() else {
        return;
    };
    let watch = watch_online_only(&fixture);
    let test = laid_out_with_details_pane(&fixture.uri());
    let pane = test.window.imp().details_pane.get();
    assert!(pane.shows_full_preview(), "on by default");

    test.select_named("Agenda.txt");
    wait_until("the text of a file that is here", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });
    test.select_named("Minutes.txt");
    wait_until("the online-only page in the Details pane", || {
        pane.online_only_message().as_deref() == Some("Available when online")
    });
    assert!(pane.shows_full_preview_in_details() && pane.shows_properties());
    assert_eq!(pane.shown_name(), "Minutes");
    test.select_named("Harbor.png");
    wait_until("the online-only page of the picture", || {
        pane.online_only_button().is_some()
    });
    let position = test.position_of("Minutes.txt");
    let item = test.window.folder_pane().model().item(position).expect("listed");
    pane.set_hovered(Some(item));
    test.window.update_details_pane();
    wait_for(Duration::from_millis(400));
    assert!(pane.online_only_button().is_some(), "the hovered file waits too");
    pane.set_hovered(None);
    test.window.update_details_pane();
    assert!(!watch.opened(), "the Details pane read a file kept online only");

    test.select_named("Minutes.txt");
    wait_until("the online-only page again", || {
        pane.online_only_button().is_some()
    });
    let button = pane.online_only_button().expect("Download and preview");
    let _client = crate::online_only::tests_client::marks_downloads();
    button.emit_clicked();
    wait_until("the downloaded text in the Details pane", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });
    assert!(pane.shows_full_preview_in_details());
    assert!(watch.opened(), "the download read the file");
}

/// Quick preview reads no file kept online only: a picture says
/// "Available when online" with "Download and preview", which reads it
/// and shows it; a text file goes to the Preview pane's page, which says
/// the same.
///
/// parity: DEV-016
#[gtk::test]
fn quick_preview_reads_a_file_kept_online_only_only_when_asked() {
    let Some((fixture, _mount)) = cloud_fixture() else {
        return;
    };
    let watch = watch_online_only(&fixture);
    let test = TestWindow::open(&fixture.uri());

    assert!(test.window.open_quick_preview(test.position_of("Minutes.txt")));
    assert_eq!(test.window.quick_preview_kind(), Some("pane"));
    let pane = test.window.quick_preview_pane().expect("the Preview pane's page");
    wait_until("the online-only page", || pane.online_only_button().is_some());

    assert!(test.window.open_quick_preview(test.position_of("Harbor.png")));
    assert_eq!(test.window.quick_preview_kind(), Some("online-only"));
    let (note, button) = test
        .window
        .quick_preview_online_only()
        .expect("the online-only page");
    assert_eq!(note, "Available when online");
    wait_for(Duration::from_millis(400));
    assert!(!watch.opened(), "Quick preview read a file kept online only");

    let _client = crate::online_only::tests_client::marks_downloads();
    button.emit_clicked();

    wait_until("the downloaded picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    assert_eq!(test.window.quick_preview_kind(), Some("picture"));
    assert!(watch.opened(), "the download read the file");
}

/// Quick preview's filmstrip reads no file kept online only for its
/// tile: the picture shows its icon and is described "Available when
/// online" (#42).
///
/// parity: DEV-016, PROP-012
#[gtk::test]
fn quick_previews_filmstrip_reads_no_file_kept_online_only() {
    let Some((fixture, _mount)) = cloud_fixture() else {
        return;
    };
    let watch = watch_online_only(&fixture);
    let test = TestWindow::open(&fixture.uri());
    // Tall enough for the filmstrip.
    test.window.set_default_size(1280, 960);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Agenda.txt")));
    wait_until("the three tiles", || {
        test.window
            .quick_filmstrip()
            .is_some_and(|strip| strip.shown && strip.tiles.len() == 3)
    });
    // Longer than a tile waits before it asks for its thumbnail.
    wait_for(Duration::from_millis(800));
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let (_, harbor) = strip
        .tiles
        .iter()
        .find(|(_, tile)| tile.label.as_deref() == Some("Harbor.png"))
        .expect("the picture's tile");
    assert!(!harbor.thumbnail, "its icon, not its picture");
    assert_eq!(harbor.description.as_deref(), Some("Available when online"));
    assert!(!watch.opened(), "the filmstrip read a file kept online only");
}

/// A PDF that GIO could type only by reading it.
const PDF: &[u8] = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n1 0 obj\n<<>>\nendobj\ntrailer << >>\n%%EOF\n";

/// A file downloaded with "Download and preview" whose space the cloud
/// client frees up again is not read again when it is selected again:
/// the Preview pane offers the download once more.
///
/// parity: DEV-016
#[gtk::test]
fn a_file_whose_space_was_freed_up_again_is_not_read_again() {
    let Some((fixture, _mount)) = cloud_fixture() else {
        return;
    };
    let test = laid_out_with_details_pane(&fixture.uri());
    let pane = test.window.imp().details_pane.get();
    test.activate("preview-pane", None);
    wait_for_frames(&test.window, 2);
    test.select_named("Minutes.txt");
    wait_until("the online-only page", || pane.online_only_button().is_some());
    // Kept to the end: the app still remembers the download.
    let _client = crate::online_only::tests_client::marks_downloads();
    pane.online_only_button().expect("the button").emit_clicked();
    wait_until("the downloaded text", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });

    // The client frees up the file's space again.
    cloud_files::mark_for_tests(&fixture.path("Minutes.txt"), 1, 1).expect("attribute");
    let watch = OpenWatch::new(&[&fixture.path("Minutes.txt")]);
    test.select_named("Agenda.txt");
    wait_until("the text of a file that is here", || {
        pane.preview_text().as_deref() == Some(TEXT)
    });
    test.select_named("Minutes.txt");
    wait_until("the online-only page again", || {
        pane.online_only_button().is_some()
    });
    wait_for(Duration::from_millis(300));

    assert!(!watch.opened(), "a file kept online only again was read again");
}

/// Rows that carry no cloud state, as a Recent files row or a search
/// result read from the index, or rows listed before the client marked
/// their files, are read by nothing either: the readers ask the file
/// system first, and the Preview pane and Quick preview then offer
/// "Download and preview", an archive and a picture included, with
/// network previews on.
///
/// parity: DEV-016
#[gtk::test]
fn a_row_that_says_nothing_of_its_state_is_not_read() {
    let fixture = Fixture::empty();
    if !cloud_files::keeps_user_attributes_for_tests(fixture.root()) {
        return;
    }
    fixture.write("Minutes.txt");
    fs::write(fixture.path("Prices.csv"), "Item,Price\nTea,3\n").expect("fixture file");
    fs::write(
        fixture.path("Bundle.zip"),
        b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
    )
    .expect("fixture file");
    fs::write(fixture.path("Harbor.png"), png_sized(400, 200, 0x33_6699)).expect("the picture");
    let test = laid_out_with_details_pane(&fixture.uri());
    wait_for(Duration::from_millis(300));
    // Listed as an ordinary folder; then the client marks the files.
    let files = ["Minutes.txt", "Prices.csv", "Bundle.zip", "Harbor.png"].map(|name| fixture.path(name));
    for file in &files {
        cloud_files::mark_for_tests(file, 1, 0).expect("attribute");
    }
    // The rows hear of the new attributes before the folder is a mount,
    // so they keep saying nothing of the files' state.
    wait_for(Duration::from_millis(300));
    let _mount = cloud_files::pretend_openvfs_mount(fixture.root());
    let watch = OpenWatch::new(&files.iter().map(std::path::PathBuf::as_path).collect::<Vec<_>>());
    let pane = test.window.imp().details_pane.get();

    test.activate("preview-pane", None);
    wait_for_frames(&test.window, 2);
    // The picture first, so no earlier page can answer for it.
    for name in ["Harbor.png", "Minutes.txt"] {
        test.select_named(name);
        let selected = test.window.folder_model().selected_items();
        assert!(
            !selected[0].entry().is_online_only(),
            "{name}'s row says nothing of its state"
        );
        wait_until(&format!("{name}'s online-only page"), || {
            pane.online_only_message().as_deref() == Some("Available when online")
        });
    }
    for name in ["Prices.csv", "Bundle.zip"] {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        wait_until("Quick preview's online-only page", || {
            test.window.quick_preview_online_only().is_some()
        });
    }
    wait_for(Duration::from_millis(300));

    assert!(!watch.opened(), "a row without a state had its file read");
}

/// The file conflict window's Compare info reads nothing of a file kept
/// online only that is in the way: its type is taken from its name.
///
/// parity: DEV-016
#[gtk::test]
fn comparing_a_name_conflict_reads_no_file_kept_online_only() {
    use super::name_conflicts::{button, conflict_window, question_window};

    let fixture = Fixture::standard();
    if !cloud_files::keeps_user_attributes_for_tests(fixture.root()) {
        return;
    }
    let destination = fixture.path("minutes");
    fs::write(&destination, PDF).expect("fixture file");
    cloud_files::mark_for_tests(&destination, 1, 1).expect("attribute");
    fs::write(fixture.path("Documents/minutes"), b"Another file\n").expect("fixture file");
    let _mount = cloud_files::pretend_openvfs_mount(fixture.root());
    let test = TestWindow::open(&fixture.uri_of("Documents"));
    test.select_named("minutes");
    test.activate("copy", None);
    test.activate("go-to", Some(&fixture.uri()));
    wait_until("the fixture's folder", || {
        !test.window.is_loading() && test.names().iter().any(|name| name == "Documents")
    });
    wait_for(Duration::from_millis(300));
    let watch = OpenWatch::new(&[&destination]);

    test.activate("paste", None);
    let progress = question_window(&test);
    button(&progress, "Compare info for both files").emit_clicked();
    let _conflicts = conflict_window(&progress);
    wait_for(Duration::from_millis(800));

    assert!(
        !watch.opened(),
        "the conflict window read the file kept online only"
    );
}

/// Every view, the Details pane, Properties, the Preview pane and Quick
/// preview read nothing of files kept online only of any kind.
///
/// parity: DEV-016
#[gtk::test]
fn no_view_pane_or_window_reads_a_file_kept_online_only() {
    let fixture = Fixture::empty();
    if !cloud_files::keeps_user_attributes_for_tests(fixture.root()) {
        return;
    }
    let minutes = fixture.path("minutes");
    fs::write(&minutes, PDF).expect("fixture file");
    let harbor = fixture.path("Harbor.png");
    fs::write(&harbor, png_sized(400, 200, 0x33_6699)).expect("the picture");
    let clip = fixture.path("Clip.mp3");
    fs::write(&clip, b"ID3\x03\x00\x00\x00\x00\x00\x00 not really audio").expect("fixture file");
    let bundle = fixture.path("Bundle.zip");
    fs::write(&bundle, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").expect("fixture file");
    for file in [&minutes, &harbor, &clip, &bundle] {
        cloud_files::mark_for_tests(file, 1, 0).expect("attribute");
    }
    let _mount = cloud_files::pretend_openvfs_mount(fixture.root());
    let watch = OpenWatch::new(&[&minutes, &harbor, &clip, &bundle]);
    let names = ["minutes", "Harbor.png", "Clip.mp3", "Bundle.zip"];
    let test = laid_out_with_details_pane(&fixture.uri());
    for view in [
        "details",
        "content",
        "tiles",
        "extra-large",
        "large",
        "medium",
        "small",
        "compact",
    ] {
        test.activate("view", Some(view));
        wait_for_frames(&test.window, 3);
        wait_for(Duration::from_millis(300));
        assert!(!watch.opened(), "view {view} read a file");
        for name in names {
            test.select_named(name);
            wait_for(Duration::from_millis(250));
            assert!(
                !watch.opened(),
                "view {view}, the Details pane of {name} read a file"
            );
        }
    }
    for (name, title) in [
        ("Harbor.png", "Harbor Properties"),
        ("minutes", "minutes Properties"),
        ("Clip.mp3", "Clip Properties"),
    ] {
        test.select_named(name);
        test.activate("properties", None);
        let window = test.wait_for_properties(title);
        wait_for(Duration::from_millis(800));
        assert!(!watch.opened(), "Properties of {name} read a file");
        window.close();
        wait_for(Duration::from_millis(100));
    }
    test.activate("preview-pane", None);
    for name in names {
        test.select_named(name);
        wait_for(Duration::from_millis(400));
        assert!(!watch.opened(), "the Preview pane of {name} read a file");
    }
    for name in names {
        assert!(test.window.open_quick_preview(test.position_of(name)));
        wait_for(Duration::from_millis(400));
        assert!(!watch.opened(), "Quick preview of {name} read a file");
    }
}

/// The folder tree, expanded to a folder in a cloud folder, reads no file
/// kept online only there.
///
/// parity: DEV-016
#[gtk::test]
fn the_folder_tree_reads_no_file_kept_online_only() {
    let fixture = Fixture::empty();
    if !cloud_files::keeps_user_attributes_for_tests(fixture.root()) {
        return;
    }
    let cloud = fixture.path("Cloud");
    fs::create_dir_all(cloud.join("Sub")).expect("fixture folder");
    let minutes = cloud.join("minutes");
    fs::write(&minutes, PDF).expect("fixture file");
    cloud_files::mark_for_tests(&minutes, 1, 1).expect("attribute");
    let _mount = cloud_files::pretend_openvfs_mount(&cloud);
    let watch = OpenWatch::new(&[&minutes]);
    let sub = file_uri(&cloud.join("Sub"));
    let test = TestWindow::open(&sub);
    test.window.imp().locations.borrow_mut().home = fixture.root().parent().map(Into::into);
    test.activate("folder-tree", None);
    test.activate("folder-tree-option", Some("expand-to-current"));
    let tree = test.window.folder_tree();
    wait_until("the tree selects the folder shown", || {
        tree.selected_uri().is_some_and(|uri| same_location(&uri, &sub))
    });
    wait_for(Duration::from_millis(500));

    assert!(!watch.opened(), "the folder tree read a file kept online only");
}

/// A picture shown in Quick preview whose space the cloud client frees
/// up afterwards is not read again when it is zoomed: the sharper
/// picture a zoom decodes asks the file system first (VIEW-078).
///
/// parity: DEV-016, VIEW-078
#[gtk::test]
fn zooming_quick_preview_reads_no_picture_kept_online_only_since() {
    let Some((fixture, _mount)) = cloud_fixture() else {
        return;
    };
    let photo = fixture.path("Pier.png");
    fs::write(&photo, png_sized(3200, 2400, 0x33_6699)).expect("the picture");
    cloud_files::mark_for_tests(&photo, 0, 0).expect("attribute");
    let test = TestWindow::open(&fixture.uri());
    assert!(test.window.open_quick_preview(test.position_of("Pier.png")));
    wait_until("the picture", || {
        test.window.quick_preview_shows() == Some(Shows::Picture)
    });
    wait_for_frames(&test.window, 2);

    // The client frees up its space.
    cloud_files::mark_for_tests(&photo, 1, 1).expect("attribute");
    let watch = OpenWatch::new(&[&photo]);
    let zoom = test.window.quick_preview_zoom().expect("installed");
    assert!(zoom.zoom_in());
    assert!(zoom.zoom_in());
    assert!(zoom.zoom_in());
    wait_for(Duration::from_millis(900));

    assert!(!watch.opened(), "zooming read a file kept online only");
}
