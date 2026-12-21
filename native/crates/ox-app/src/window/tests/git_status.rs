// SPDX-License-Identifier: AGPL-3.0-only
//! Git status in a folder of a Git repository: the Details view's column,
//! the badges on items' icons in every view, the status bar's branch, and
//! `git` never run while Settings has it off.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use gtk::prelude::*;
use ox_core::git::GitStatus;
use ox_core::settings::{GitColumnStyle, GitStatusDisplay, PreferencesUpdate};
use ox_core::tags::{self, TagColour};

use super::tiles_and_content::show;
use super::tooltip_hiding::{hover, shown_tooltip};
use crate::folder_view::cells::FileCell;
use crate::folder_view::details::GIT_STATUS_CELL_CLASS;
use crate::folder_view::grid::IconSize;
use crate::folder_view::sorting::SortColumn;
use crate::folder_view::TAG_DOTS_CLASS;
use crate::icons::Icon;
use crate::test_support::harness::{
    descendants, drawn, settle, wait_for_frames, wait_until, Drawn, Fixture, TestWindow,
};
use crate::test_support::pictures::png_sized;
use crate::test_support::pointer::Pointer;
use crate::window::folder_pane::FolderView;

/// Runs `git` with `arguments` in `folder`, as a fixture's author would.
fn git(folder: &Path, arguments: &[&str]) {
    assert!(runs_git(folder, arguments), "git {arguments:?}");
}

/// [`git`], true when git succeeded.
fn runs_git(folder: &Path, arguments: &[&str]) -> bool {
    Command::new("git")
        .args(["-c", "user.name=Demo", "-c", "user.email=demo@example.invalid"])
        .args(["-c", "init.defaultBranch=main", "-c", "commit.gpgsign=false"])
        .args(arguments)
        .current_dir(folder)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("git runs")
        .success()
}

/// A repository with one edited file, one new file and one unchanged
/// file, or `None` where `git` is not installed.
fn repository() -> Option<Fixture> {
    Command::new("git").arg("--version").output().ok()?;
    let fixture = Fixture::empty();
    let root = fixture.root();
    git(root, &["init", "-q"]);
    for name in ["Edited.txt", "Unchanged.txt"] {
        fs::write(root.join(name), "first").expect("a file");
    }
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "First"]);
    fs::write(root.join("Edited.txt"), "second").expect("an edit");
    fs::write(root.join("New.txt"), "new").expect("a new file");
    Some(fixture)
}

/// The Git status column's text for each listed name.
fn git_cells(test: &TestWindow) -> Vec<(String, String)> {
    let details = test.window.folder_pane().details();
    test.names()
        .into_iter()
        .zip(details.cell_texts(SortColumn::GitStatus, 100))
        .collect()
}

/// parity: VIEW-065
#[gtk::test]
fn a_repository_shows_each_items_status_and_its_branch() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details();
    wait_until("the Git status column", || details.shows_git_status_column());

    let cells = git_cells(&test);
    let status_of = |name: &str| {
        cells
            .iter()
            .find(|(shown, _)| shown == name)
            .map(|(_, status)| status.as_str())
    };
    assert_eq!(status_of("Edited.txt"), Some("Modified"));
    assert_eq!(status_of("New.txt"), Some("Untracked"));
    assert_eq!(status_of("Unchanged.txt"), Some(""));
    assert_eq!(
        test.window.status_bar().git_branch_text().as_deref(),
        Some("main")
    );
}

/// parity: VIEW-065
#[gtk::test]
fn git_never_runs_while_settings_has_git_status_off() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details();
    wait_until("the Git status column", || details.shows_git_status_column());

    show_git_status(&test, GitStatusDisplay::Off);
    assert!(!details.shows_git_status_column());
    assert_eq!(test.window.status_bar().git_branch_text(), None);
    let runs = ox_core::git::runs();
    test.activate("refresh", None);
    test.wait_for_listing("the folder listed again");
    settle();
    fs::write(fixture.root().join("Another.txt"), "x").expect("a change the watch sees");
    wait_until("the new file", || {
        test.names().iter().any(|name| name == "Another.txt")
    });
    settle();
    assert_eq!(ox_core::git::runs(), runs, "git ran while Git status was off");
    assert!(!details.shows_git_status_column());

    show_git_status(&test, GitStatusDisplay::Column);
    wait_until("the Git status column again", || {
        details.shows_git_status_column()
    });
}

/// Sets Settings' "Show Git status in repositories" to `display`.
fn show_git_status(test: &TestWindow, display: GitStatusDisplay) {
    test.change_preferences(&PreferencesUpdate {
        show_git_status: Some(display),
        ..Default::default()
    });
}

/// The widget of type `W` in `within` that shows the item called `name`,
/// and passes `wanted`.
fn cell_of<W: IsA<gtk::Widget>>(
    test: &TestWindow,
    within: &impl IsA<gtk::Widget>,
    name: &str,
    wanted: impl Fn(&W) -> bool,
) -> W {
    let owners = test.window.folder_pane().owners();
    descendants::<W>(within)
        .into_iter()
        .filter(|cell| wanted(cell))
        .find(|cell| owners.item_of(cell).is_some_and(|item| item.entry().name == name))
        .unwrap_or_else(|| panic!("a cell shows {name}"))
}

/// The Git status the icon of the item called `name` carries in the view
/// shown.
fn badge_of(test: &TestWindow, name: &str) -> Option<GitStatus> {
    let view = test.window.folder_pane().view_widget();
    cell_of::<FileCell>(test, &view, name, |_| true).emblems().git
}

/// The Git status column's cell of the item called `name`: whether it
/// shows its icon and its name.
fn git_cell_of(test: &TestWindow, name: &str) -> (bool, bool) {
    let details = test.window.folder_pane().details().clone();
    let cell = cell_of::<gtk::Box>(test, &details, name, |cell| {
        cell.has_css_class(GIT_STATUS_CELL_CLASS)
    });
    let icon = cell.first_child().expect("the icon");
    let text = cell
        .last_child()
        .and_downcast::<gtk::Inscription>()
        .expect("the name");
    let has_text = text.is_visible() && !text.text().unwrap_or_default().is_empty();
    (icon.is_visible(), has_text)
}

/// The column shows each changed item's icon and name by default, and
/// follows "Show the Git status column as": the icon alone, or the name
/// alone. A clean item's cell stays blank.
///
/// parity: VIEW-065
#[gtk::test]
fn the_git_status_column_follows_its_style() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details();
    wait_until("the Git status column", || details.shows_git_status_column());
    wait_until("the statuses drawn", || {
        git_cell_of(&test, "Edited.txt") == (true, true)
    });
    assert_eq!(git_cell_of(&test, "Unchanged.txt"), (false, false));

    for (style, shown) in [
        (GitColumnStyle::Icon, (true, false)),
        (GitColumnStyle::Text, (false, true)),
    ] {
        test.change_preferences(&PreferencesUpdate {
            git_column_style: Some(style),
            ..Default::default()
        });
        wait_until(&format!("the {style:?} style"), || {
            git_cell_of(&test, "Edited.txt") == shown
        });
        assert_eq!(git_cell_of(&test, "New.txt"), shown);
        assert_eq!(git_cell_of(&test, "Unchanged.txt"), (false, false));
    }
}

/// The pointer on a status in the column shows its name and what it means.
///
/// parity: VIEW-065
#[gtk::test]
fn the_pointer_on_a_git_status_says_what_it_means() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details().clone();
    wait_until("the statuses drawn", || {
        details.shows_git_status_column() && git_cell_of(&test, "Edited.txt") == (true, true)
    });
    let cell = cell_of::<gtk::Box>(&test, &details, "Edited.txt", |cell| {
        cell.has_css_class(GIT_STATUS_CELL_CLASS)
    });
    hover(&test, &mut Pointer::connect(), &cell, "the status");
    assert_eq!(
        shown_tooltip(&test).as_deref(),
        Some("Modified: Changed since the last commit, staged or not")
    );
}

/// Badges mark a changed item's icon only while Settings shows badges, in
/// Details and in the other views, and never a clean item's; the column
/// shows only with the column, the branch with either, and Pure Windows
/// mode turns all of it off.
///
/// parity: VIEW-065
#[gtk::test]
fn badges_show_only_with_the_badge_choices_in_every_view() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details();
    wait_until("the Git status column", || details.shows_git_status_column());
    assert_eq!(
        badge_of(&test, "Edited.txt"),
        None,
        "no badge with the column alone"
    );

    show_git_status(&test, GitStatusDisplay::Badges);
    wait_until("the badges", || {
        badge_of(&test, "Edited.txt") == Some(GitStatus::Modified)
    });
    assert!(!details.shows_git_status_column(), "badges alone show no column");
    assert_eq!(badge_of(&test, "New.txt"), Some(GitStatus::Untracked));
    assert_eq!(badge_of(&test, "Unchanged.txt"), None, "a clean item has none");
    assert_eq!(
        test.window.status_bar().git_branch_text().as_deref(),
        Some("main")
    );

    show(&test, FolderView::Tiles);
    assert_eq!(badge_of(&test, "Edited.txt"), Some(GitStatus::Modified));
    assert_eq!(badge_of(&test, "Unchanged.txt"), None);

    show_git_status(&test, GitStatusDisplay::Both);
    show(&test, FolderView::Details);
    wait_until("the column with the badges", || details.shows_git_status_column());
    assert_eq!(badge_of(&test, "Edited.txt"), Some(GitStatus::Modified));

    show_git_status(&test, GitStatusDisplay::Column);
    wait_until("the badges to go", || badge_of(&test, "Edited.txt").is_none());
    assert!(details.shows_git_status_column());

    show_git_status(&test, GitStatusDisplay::Badges);
    wait_until("the badges again", || badge_of(&test, "Edited.txt").is_some());
    let preferences = test.context.settings_data().preferences;
    test.change_preferences(&ox_core::settings::turn_on(&preferences));
    assert_eq!(
        test.context.settings_data().preferences.show_git_status,
        GitStatusDisplay::Off
    );
    wait_until("Pure Windows mode to hide the badges", || {
        badge_of(&test, "Edited.txt").is_none()
    });
    assert!(!details.shows_git_status_column());
    assert_eq!(test.window.status_bar().git_branch_text(), None);
}

/// `pixels` as GTK gives bounds.
#[expect(clippy::cast_precision_loss, reason = "sizes of icons are small")]
fn logical(pixels: i32) -> f32 {
    pixels as f32
}

/// How many pixels `mark` changes between the pictures `with` it and
/// `without` it: none while something covers it.
fn pixels_of(mark: &gtk::Image, with: &Drawn, without: &Drawn) -> usize {
    let points = (0..mark.height()).flat_map(|y| (0..mark.width()).map(move |x| (x, y)));
    points
        .map(|(x, y)| (f64::from(x) + 0.5, f64::from(y) + 0.5))
        .filter(|&point| with.colour_at(mark, point) != without.colour_at(mark, point))
        .count()
}

/// Regression: a folder's contents, and a file's preview, covered the
/// marks on its icon in Tiles and from Medium icons up. In every view the
/// Git badge, the lock and the link are drawn over whatever the icon
/// shows, the badge just outside the bottom-right corner of it.
///
/// The three are of one size and never on one another.
///
/// parity: VIEW-065, VIEW-074, LOOK-017
#[gtk::test]
fn no_view_covers_a_folders_marks() {
    use std::os::unix::fs::PermissionsExt;
    let Some(fixture) = repository() else { return };
    let root = fixture.root();
    // Room for every marked item without scrolling, in Extra large too.
    for name in ["Edited.txt", "New.txt", "Unchanged.txt"] {
        fs::remove_file(root.join(name)).expect("a file less");
    }
    git(root, &["commit", "-q", "-a", "-m", "Emptied"]);
    for folder in ["Docs", "Locked"] {
        fs::create_dir(root.join(folder)).expect("a folder");
        fs::write(root.join(folder).join("page.txt"), "first").expect("a file in it");
    }
    std::os::unix::fs::symlink("Docs", root.join("Shortcut")).expect("a link");
    fs::write(root.join("Photo.png"), png_sized(120, 160, 0x20_60a0)).expect("a picture");
    for (target, link) in [("Locked", "Locked link"), ("Photo.png", "Photo link.png")] {
        std::os::unix::fs::symlink(target, root.join(link)).expect("a link");
    }
    git(root, &["add", "."]);
    let mode = |mode| fs::set_permissions(root.join("Locked"), fs::Permissions::from_mode(mode));
    mode(0o555).expect("a folder nobody can change");
    let test = TestWindow::open(&fixture.uri());
    test.change_preferences(&PreferencesUpdate {
        show_extensions: Some(true),
        show_git_status: Some(GitStatusDisplay::Badges),
        ..Default::default()
    });

    let views = [
        (FolderView::Details, 0),
        (FolderView::Compact, 0),
        (FolderView::Icons(IconSize::SMALL), 0),
        (FolderView::Content, 0),
        (FolderView::Tiles, 48),
        (FolderView::Icons(IconSize::MEDIUM), 48),
        (FolderView::Icons(IconSize::LARGE), 96),
        (FolderView::Icons(IconSize::EXTRA_LARGE), 256),
    ];
    for (view, contents_edge) in views {
        let place = view.as_str();
        show(&test, view);
        let widget = test.window.folder_pane().view_widget();
        let cell = |name: &str| cell_of::<FileCell>(&test, &widget, name, |_| true);
        for name in [
            "Docs",
            "Locked",
            "Shortcut",
            "Photo.png",
            "Locked link",
            "Photo link.png",
        ] {
            wait_until(&format!("{name}'s badge in {place}"), || {
                cell(name).emblems().git == Some(GitStatus::Added)
            });
        }
        if contents_edge > 0 {
            wait_until(&format!("the folders' contents in {place}"), || {
                ["Docs", "Locked"]
                    .iter()
                    .all(|name| cell(name).shown_folder_contents().is_some())
            });
            wait_until(&format!("the previews in {place}"), || {
                ["Photo.png", "Photo link.png"]
                    .iter()
                    .all(|name| cell(name).shows_custom_icon())
            });
        }
        let (link, lock) = if contents_edge > 48 {
            (Icon::Link, Icon::ShieldLock)
        } else {
            (Icon::Link12Filled, Icon::LockClosed12Filled)
        };
        let mark = |name: &str, icon: Icon| {
            descendants::<gtk::Image>(&cell(name))
                .into_iter()
                .find(|mark| mark.icon_name().as_deref() == Some(icon.name()))
                .unwrap_or_else(|| panic!("{name}'s {icon:?} in {place}"))
        };
        let badge = |name: &'static str| (mark(name, Icon::AddCircleFilled), name);
        let marks = [
            badge("Docs"),
            badge("Locked"),
            badge("Shortcut"),
            badge("Photo.png"),
            badge("Locked link"),
            badge("Photo link.png"),
            (mark("Locked", lock), "Locked"),
            (mark("Locked link", lock), "Locked link"),
            (mark("Shortcut", link), "Shortcut"),
            (mark("Locked link", link), "Locked link"),
            (mark("Photo link.png", link), "Photo link.png"),
        ];
        let with = drawn(&test.window);
        for (mark, _) in &marks {
            mark.set_opacity(0.0);
        }
        let without = drawn(&test.window);
        for (mark, _) in &marks {
            mark.set_opacity(1.0);
        }
        for (mark, name) in &marks {
            let edge = usize::try_from(mark.pixel_size()).expect("a size");
            let seen = pixels_of(mark, &with, &without);
            let icon = mark.icon_name();
            assert!(
                seen * 4 > edge * edge,
                "{name}'s {icon:?} in {place}: {seen} pixels"
            );
        }
        // The marks of one item are of one size and their symbols apart.
        for (index, (mark, name)) in marks.iter().enumerate() {
            let symbol = |mark: &gtk::Image| {
                let bounds = mark.compute_bounds(&widget).expect("a shown mark");
                assert!(
                    (bounds.width() - bounds.height()).abs() < 0.1,
                    "{name} in {place}"
                );
                let plate = (bounds.width() - logical(mark.pixel_size())) / 2.0;
                bounds.inset_r(plate, plate)
            };
            for (other, _) in marks[index + 1..].iter().filter(|(_, owner)| owner == name) {
                assert_eq!(mark.pixel_size(), other.pixel_size(), "{name} in {place}");
                let meet = symbol(mark).intersection(&symbol(other));
                assert!(meet.is_none(), "{name} in {place}: {meet:?}");
            }
        }
        if contents_edge > 0 {
            for (name, width) in [("Docs", contents_edge), ("Photo.png", contents_edge * 3 / 4)] {
                let cell = cell(name);
                let badge = badge(name).0.compute_bounds(&cell).expect("a shown badge");
                let icon = cell.icon_bounds().expect("a shown icon");
                let beyond =
                    |end: f32, centre: f32, side: i32| f64::from(end - centre) - f64::from(side) / 2.0;
                let right = beyond(badge.x() + badge.width(), icon.center().x(), width);
                let bottom = beyond(badge.y() + badge.height(), icon.center().y(), contents_edge);
                assert!((right - 3.0).abs() < 1.0, "{name} in {place}: {right} right");
                assert!((bottom - 3.0).abs() < 1.0, "{name} in {place}: {bottom} down");
            }
        }
    }
    show_git_status(&test, GitStatusDisplay::Off);
    let widget = test.window.folder_pane().view_widget();
    let emblems = || cell_of::<FileCell>(&test, &widget, "Locked link", |_| true).emblems();
    wait_until("the lock and the link alone", || emblems().git.is_none());
    assert!(emblems().link && emblems().read_only);
    mode(0o755).expect("a folder the fixture can remove");
}

/// Regression: a tall photo's preview filled its row, so its marks stood
/// in the middle of it. It is as high as an icon, and the Git badge ends
/// just under it.
///
/// parity: VIEW-065, LOOK-017
#[gtk::test]
fn a_tall_photo_is_as_high_as_an_icon_in_every_row() {
    let Some(fixture) = repository() else { return };
    let photo = png_sized(90, 195, 0x20_60a0);
    fs::write(fixture.root().join("Tall.png"), photo).expect("a picture");
    let test = TestWindow::open(&fixture.uri());
    test.change_preferences(&PreferencesUpdate {
        show_extensions: Some(true),
        show_git_status: Some(GitStatusDisplay::Badges),
        ..Default::default()
    });
    let small = FolderView::Icons(IconSize::SMALL);
    for view in [FolderView::Details, FolderView::Compact, small] {
        let place = view.as_str();
        show(&test, view);
        let widget = test.window.folder_pane().view_widget();
        let cell = || cell_of::<FileCell>(&test, &widget, "Tall.png", |_| true);
        wait_until(&format!("the preview and its badge in {place}"), || {
            cell().shows_custom_icon() && cell().emblems().git.is_some()
        });
        wait_for_frames(&test.window, 3);
        let cell = cell();
        let pictures = descendants::<gtk::Picture>(&cell).into_iter();
        let mut pictures = pictures.filter(gtk::Picture::is_visible);
        let picture = pictures.next().expect("the preview");
        let picture = picture.compute_bounds(&cell).expect("a shown preview");
        let icon = cell.icon_bounds().expect("the icon's place");
        let bottom = |bounds: &gtk::graphene::Rect| bounds.y() + bounds.height();
        let beyond = [icon.y() - picture.y(), bottom(&picture) - bottom(&icon)];
        assert!(
            beyond.iter().all(|beyond| (0.0..=1.0).contains(beyond)),
            "{place}: {beyond:?} beyond the icon"
        );
        let marks = descendants::<gtk::Image>(&cell).into_iter();
        let untracked = Icon::QuestionCircle12.name();
        let mut badges = marks.filter(|mark| mark.icon_name().as_deref() == Some(untracked));
        let badge = badges.next().expect("the badge");
        let badge = badge.compute_bounds(&cell).expect("a shown badge");
        let under = bottom(&badge) - bottom(&icon);
        assert!((under - 2.0).abs() < 1.0, "{place}: {under} under the photo");
    }
}

/// The dots of colour tags stand in the bottom right corner of an icon,
/// and in the free top left one while Settings shows Git badges, on every
/// item: also one that carries no badge. Right to left, the corners swap
/// sides.
///
/// parity: VIEW-065
#[gtk::test]
fn tag_dots_leave_their_corner_to_the_git_badges() {
    let Some(fixture) = repository() else { return };
    let names = ["Edited.txt", "Unchanged.txt"];
    for name in names {
        if let Err(error) = tags::set_colour(&fixture.path(name), TagColour::Red, true) {
            eprintln!("skipped: the test folder keeps no colour tags ({error})");
            return;
        }
    }
    let test = TestWindow::open(&fixture.uri());
    let medium = FolderView::Icons(IconSize::MEDIUM);
    for (display, badges) in [
        (GitStatusDisplay::Badges, true),
        (GitStatusDisplay::Column, false),
        (GitStatusDisplay::Both, true),
    ] {
        test.change_preferences(&PreferencesUpdate {
            show_git_status: Some(display),
            colour_tags: Some(true),
            ..Default::default()
        });
        for view in [FolderView::Tiles, FolderView::Content, medium] {
            let place = format!("{} with {display:?}", view.as_str());
            show(&test, view);
            let widget = test.window.folder_pane().view_widget();
            let dots = |name: &str| {
                let cell = cell_of::<FileCell>(&test, &widget, name, |_| true);
                let boxes = descendants::<gtk::Box>(&cell).into_iter();
                let mut dots = boxes.filter(|widget| widget.has_css_class(TAG_DOTS_CLASS));
                dots.next().expect("a cell has room for dots")
            };
            wait_until(&format!("the dots in {place}"), || {
                names.iter().all(|name| dots(name).is_visible())
                    && badge_of(&test, "Edited.txt").is_some() == badges
            });
            wait_for_frames(&test.window, 2);
            for name in names {
                let dots = dots(name);
                let frame = dots.parent().expect("the icon's frame");
                let corner = || {
                    let dots = dots.compute_bounds(&frame).expect("shown dots").center();
                    let middle = |length: i32| logical(length) / 2.0;
                    let (across, down) = (middle(frame.width()), middle(frame.height()));
                    (dots.x() < across, dots.y() < down)
                };
                assert_eq!(corner(), (badges, badges), "{name} in {place}");
                dots.set_direction(gtk::TextDirection::Rtl);
                wait_for_frames(&test.window, 2);
                assert_eq!(corner(), (!badges, badges), "{name} in {place}, right to left");
                dots.set_direction(gtk::TextDirection::None);
            }
        }
    }
}

/// While Settings shows Git badges, one to seven dots on an icon stay on
/// it, each half under the one before, and clear of the name; three are
/// clear of the lock. With item check boxes on, a tile's dots start beside
/// the box, shown or not. With badges off they stand side by side.
///
/// parity: VIEW-065, SEL-014
#[gtk::test]
fn tag_dots_overlap_beside_git_badges_and_stay_off_the_name() {
    use std::os::unix::fs::PermissionsExt;
    let Some(fixture) = repository() else { return };
    let tagged = [("Edited.txt", 1), ("New.txt", 3), ("Unchanged.txt", 7)];
    for (name, count) in tagged {
        for colour in &TagColour::ALL[..count] {
            if let Err(error) = tags::set_colour(&fixture.path(name), *colour, true) {
                eprintln!("skipped: the test folder keeps no colour tags ({error})");
                return;
            }
        }
    }
    let locked = fs::Permissions::from_mode(0o444);
    fs::set_permissions(fixture.path("New.txt"), locked).expect("a locked file");
    let test = TestWindow::open(&fixture.uri());
    let medium = FolderView::Icons(IconSize::MEDIUM);
    let left = |bounds: &gtk::graphene::Rect| bounds.x();
    let right = |bounds: &gtk::graphene::Rect| bounds.x() + bounds.width();
    for (display, checks) in [
        (GitStatusDisplay::Badges, false),
        (GitStatusDisplay::Badges, true),
        (GitStatusDisplay::Column, true),
    ] {
        let badges = display.shows_badges();
        test.change_preferences(&PreferencesUpdate {
            show_git_status: Some(display),
            colour_tags: Some(true),
            show_extensions: Some(true),
            selection_marker: Some(checks),
            ..Default::default()
        });
        for view in [FolderView::Tiles, FolderView::Content, medium] {
            show(&test, view);
            let widget = test.window.folder_pane().view_widget();
            let cell = |name: &str| cell_of::<FileCell>(&test, &widget, name, |_| true);
            let dots = |name: &str| {
                let boxes = descendants::<gtk::Box>(&cell(name)).into_iter();
                let mut boxes = boxes.filter(|dots| dots.has_css_class(TAG_DOTS_CLASS));
                boxes.next().expect("a cell has room for dots")
            };
            wait_until("the dots", || {
                tagged.iter().all(|(name, _)| dots(name).is_visible())
                    && badge_of(&test, "Edited.txt").is_some() == badges
            });
            wait_for_frames(&test.window, 3);
            for (name, count) in tagged {
                let place = format!("{name} in {} with {display:?}, {checks}", view.as_str());
                let (cell, dots) = (cell(name), dots(name));
                let frame = dots.parent().expect("the icon's frame");
                let bounds = |widget: &gtk::Widget| widget.compute_bounds(&frame).expect("a shown widget");
                let shown: Vec<_> = descendants::<gtk::Box>(&dots)
                    .iter()
                    .filter(|dot| dot.has_css_class("tag-dot"))
                    .map(|dot| bounds(dot.upcast_ref()))
                    .collect();
                assert_eq!(shown.len(), count, "{place}");
                let step = if badges { 4.0 } else { 10.0 };
                for pair in shown.windows(2) {
                    assert_eq!(left(&pair[1]) - left(&pair[0]), step, "{place}");
                }
                if !badges {
                    continue;
                }
                if let Some(next) = dots.first_child().and_then(|dot| dot.next_sibling()) {
                    let first = dots.first_child().expect("the first dot");
                    let picture = drawn(&test.window);
                    let over_the_next = picture.colour_at(&next, (1.5, 4.0));
                    let first = picture.colour_at(&first, (4.0, 4.0));
                    assert_eq!(over_the_next, first, "{place}: the first dot is on top");
                }
                let (start, end) = (left(&shown[0]), right(&shown[count - 1]));
                assert!(end <= logical(frame.width()), "{place}: to {end}");
                let on_tile = view == medium;
                if !on_tile {
                    assert_eq!(start, 0.0, "{place}");
                    let names = descendants::<gtk::Label>(&cell).into_iter();
                    let mut names = names.filter(|label| label.text() == name);
                    let label = names.next().expect("the name");
                    assert!(end < left(&bounds(label.upcast_ref())), "{place}: to {end}");
                }
                if name == "New.txt" {
                    let marks = descendants::<gtk::Image>(&cell).into_iter();
                    let lock = Icon::LockClosed12Filled.name();
                    let mut locks = marks.filter(|mark| mark.icon_name().as_deref() == Some(lock));
                    let lock = locks.next().expect("the lock");
                    let plate = bounds(lock.upcast_ref());
                    // The symbol starts inside its plate.
                    let symbol = plate.center().x() - logical(lock.pixel_size()) / 2.0;
                    let clear = end <= symbol;
                    assert!(on_tile && checks || clear, "{place}: {end}, {symbol}");
                }
                if on_tile && checks {
                    let boxes = descendants::<gtk::CheckButton>(&cell);
                    let check = boxes.first().expect("the check box");
                    // The box itself is inside 4 pixels that take clicks.
                    let reach = 4.0;
                    let gap = start - (right(&bounds(check.upcast_ref())) - reach);
                    assert_eq!(gap, 3.0, "{place}");
                    let mut mirrored = descendants::<gtk::Widget>(&dots);
                    mirrored.extend([check.clone().upcast(), dots.clone().upcast()]);
                    for widget in mirrored {
                        widget.set_direction(gtk::TextDirection::Rtl);
                    }
                    wait_for_frames(&test.window, 3);
                    let first = dots.first_child().expect("the first dot");
                    let gap = left(&bounds(check.upcast_ref())) + reach - right(&bounds(&first));
                    assert_eq!(gap, 3.0, "{place}, right to left");
                }
            }
        }
    }
    let writable = fs::Permissions::from_mode(0o644);
    fs::set_permissions(fixture.path("New.txt"), writable).expect("a file to remove");
}

/// With Badges chosen in a folder outside any repository, a repository
/// opened next shows its badges and its branch.
///
/// parity: VIEW-065
#[gtk::test]
fn badges_show_when_a_repository_opens_with_badges_on() {
    let Some(fixture) = repository() else { return };
    let other = Fixture::empty();
    let test = TestWindow::open(&other.uri());
    show_git_status(&test, GitStatusDisplay::Badges);
    test.show(&fixture.uri());
    wait_until("the badges of the repository opened", || {
        badge_of(&test, "Edited.txt") == Some(GitStatus::Modified)
    });
    assert_eq!(
        test.window.status_bar().git_branch_text().as_deref(),
        Some("main")
    );
}

/// A resize saves the other columns' widths but none for the Git status
/// column at its style's default, so a folder shown after the style
/// changed, in its own saved style, gives the column the new style's
/// width.
///
/// parity: VIEW-065
#[gtk::test]
fn a_styles_width_lasts_into_the_next_folder_shown() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    test.change_preferences(&PreferencesUpdate {
        per_folder_views: Some(true),
        ..Default::default()
    });
    let details = test.window.folder_pane().details();
    wait_until("the Git status column", || details.shows_git_status_column());
    details.set_column_width(SortColumn::Type, 200);
    let saved_widths = || {
        test.context
            .settings_data()
            .preferences
            .view_for(&fixture.uri())
            .column_widths
    };
    wait_until("the widths to be saved", || {
        saved_widths().and_then(|widths| widths.file_type) == Some(200)
    });
    assert_eq!(saved_widths().and_then(|widths| widths.git_status), None);

    test.change_preferences(&PreferencesUpdate {
        git_column_style: Some(GitColumnStyle::Icon),
        ..Default::default()
    });
    assert_eq!(details.width_on_screen(SortColumn::GitStatus), 70);
    let other = Fixture::empty();
    test.window.navigate(&other.uri()).expect("another folder");
    wait_until("the column to go", || !details.shows_git_status_column());
    test.window.navigate(&fixture.uri()).expect("the repository");
    test.wait_for_listing("the repository listed again");
    let details = test.window.folder_pane().details();
    wait_until("the Git status column again", || {
        details.shows_git_status_column()
    });
    assert_eq!(details.width_on_screen(SortColumn::GitStatus), 70);
}

/// A change of "Show the Git status column as" reaches every window: each
/// draws its cells in the new style and refits its column.
///
/// parity: VIEW-065
#[gtk::test]
fn a_style_change_reaches_every_window() {
    let Some(fixture) = repository() else { return };
    let test = TestWindow::open(&fixture.uri());
    let beside = test.open_beside(&fixture.uri());
    for window in [&test, &beside] {
        let details = window.window.folder_pane().details();
        wait_until("the Git status column", || details.shows_git_status_column());
        wait_until("the statuses drawn", || {
            git_cell_of(window, "Edited.txt") == (true, true)
        });
    }

    test.change_preferences(&PreferencesUpdate {
        git_column_style: Some(GitColumnStyle::Text),
        ..Default::default()
    });
    for window in [&test, &beside] {
        wait_until("the Text style in each window", || {
            git_cell_of(window, "Edited.txt") == (false, true)
        });
        let details = window.window.folder_pane().details();
        assert_eq!(details.width_on_screen(SortColumn::GitStatus), 112);
    }
    beside.window.close();
}

/// A repository whose `Merged.txt` both branches changed, merged with
/// the conflict left to resolve, or `None` where `git` is not installed.
fn conflicted_repository() -> Option<Fixture> {
    Command::new("git").arg("--version").output().ok()?;
    let fixture = Fixture::empty();
    let root = fixture.root();
    git(root, &["init", "-q"]);
    fs::write(root.join("Merged.txt"), "first").expect("a file");
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "First"]);
    git(root, &["checkout", "-q", "-b", "other"]);
    fs::write(root.join("Merged.txt"), "other").expect("an edit");
    git(root, &["commit", "-q", "-am", "Other"]);
    git(root, &["checkout", "-q", "main"]);
    fs::write(root.join("Merged.txt"), "main").expect("another edit");
    git(root, &["commit", "-q", "-am", "Main"]);
    assert!(
        !runs_git(root, &["merge", "-q", "other"]),
        "the merge stops at the conflict"
    );
    Some(fixture)
}

/// "Size column to fit" leaves room for the icon in Icon and text, so
/// the longest status's name, "Conflicted", shows whole.
///
/// parity: VIEW-065
#[gtk::test]
fn a_fitted_git_status_column_shows_conflicted_whole() {
    let Some(fixture) = conflicted_repository() else {
        return;
    };
    let test = TestWindow::open(&fixture.uri());
    let details = test.window.folder_pane().details().clone();
    wait_until("the Git status column", || details.shows_git_status_column());
    let name = || {
        let is_git_cell = |cell: &gtk::Box| cell.has_css_class(GIT_STATUS_CELL_CLASS);
        let cell = cell_of::<gtk::Box>(&test, &details, "Merged.txt", is_git_cell);
        cell.last_child()
            .and_downcast::<gtk::Inscription>()
            .expect("the name")
    };
    wait_until("the conflict drawn", || {
        name().text().as_deref() == Some("Conflicted")
    });

    let before = name().width();
    assert!(before > 0, "the name is drawn");
    details.fit_column(SortColumn::GitStatus);
    wait_until("the fitted column drawn", || name().width() != before);
    let text = name();
    let needed = text.create_pango_layout(Some("Conflicted")).pixel_size().0;
    assert!(text.width() >= needed, "{} of {needed} pixels", text.width());
}
