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

use super::tiles_and_content::show;
use crate::folder_view::cells::FileCell;
use crate::folder_view::details::GIT_STATUS_CELL_CLASS;
use crate::folder_view::sorting::SortColumn;
use crate::test_support::harness::{descendants, settle, wait_until, Fixture, TestWindow};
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
