// SPDX-License-Identifier: AGPL-3.0-only
//! Share in the command bar, as Windows 11 has it between Rename and
//! Delete, in the Details pane and in the compact menu's strip: it opens
//! the share window, which lists the ways this computer has to share the
//! selected files. Its Email emails them through the desktop's Email
//! portal. A fake portal on a second connection to the test's private
//! session bus stands in for the desktop's, under its unique name, so no
//! real portal or email app is reached; a fake KDE Connect on that private
//! bus stands in for a paired phone, and a script in a temporary folder
//! for the Bluetooth sender.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, graphene};
use ox_core::integration::BluetoothSender;
use ox_core::settings::ContextMenu;

use super::command_bar::{clipboard_text, command_bar_controls};
use super::context_menus::{choose_menu_style, position_of};
use super::file_ops_support::{require_private_trash, select_names};
use super::geometry::{button_for, laid_out, laid_out_with_details_pane};
use super::properties_width::TextSizeGuard;
use crate::test_support::harness::{descendants, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::portal::{session_connection, EmailPortal, SettingsPortal};
use crate::window::menu_popover::MenuPopover;

/// Points `test`'s window at the portal called `portal` and waits until
/// it knows whether that portal can share.
pub(super) fn use_portal(test: &TestWindow, portal: &str) {
    test.window.follow_share_service(portal);
    wait_until("the window to ask the portal", || {
        test.window.share_service_checked(portal)
    });
    wait_for_frames(&test.window, 2);
}

/// The Share button of `test`'s command bar.
fn share_button(test: &TestWindow) -> gtk::Button {
    button_for(test, "win.share")
}

/// The share window of `test`, once it is open and laid out.
pub(super) fn open_share_window(test: &TestWindow) -> MenuPopover {
    wait_until("the share window to open", || {
        test.window.share_window().is_some_and(|menu| menu.is_mapped())
    });
    let menu = test.window.share_window().expect("the share window");
    wait_until("its rows", || menu.has_every_row());
    wait_for_frames(&test.window, 2);
    menu
}

/// Clicks Share in the command bar and waits for the share window.
fn share_from_the_command_bar(test: &TestWindow) -> MenuPopover {
    share_button(test).emit_clicked();
    open_share_window(test)
}

/// Chooses `label` in the open share window `menu`, which closes it, once
/// a late answer of a sync client no longer holds choices up.
pub(super) fn choose(test: &TestWindow, menu: &MenuPopover, label: &str) {
    let row = menu.row(label);
    assert!(row.is_sensitive(), "{label} can be chosen");
    wait_until("the rows to run", || !menu.rows_just_moved());
    row.emit_activate();
    wait_until("the share window to close", || !menu.is_visible());
    wait_for_frames(&test.window, 2);
}

/// The labels of the share window's rows, a section's heading in
/// brackets before its first row and a divider as `-`.
pub(super) fn share_rows(menu: &MenuPopover) -> Vec<String> {
    let headings: Vec<String> = descendants::<gtk::Label>(&menu.row_list())
        .into_iter()
        .filter(|label| label.has_css_class("menu-section-title"))
        .map(|label| label.label().to_string())
        .collect();
    let mut headings = headings.into_iter();
    let mut rows = Vec::new();
    for row in menu.rows() {
        let header = row.header();
        if header
            .as_ref()
            .is_some_and(|header| header.has_css_class("menu-section"))
        {
            rows.push(format!("[{}]", headings.next().expect("a heading per section")));
        } else if header.is_some() {
            rows.push("-".to_owned());
        }
        rows.push(crate::window::menu_popover::row_label(&row).unwrap_or_default());
    }
    rows
}

/// Where the share window points, in `widget`'s coordinates.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "widget coordinates are small"
)]
fn pointing_in(menu: &MenuPopover, widget: &impl IsA<gtk::Widget>) -> gdk::Rectangle {
    let (pointed, area) = menu.pointing_to();
    assert!(pointed, "the share window points somewhere");
    let pane = menu.parent().expect("the share window has its pane");
    let corner = pane
        .compute_point(
            widget,
            &gtk::graphene::Point::new(area.x() as f32, area.y() as f32),
        )
        .expect("the pane and the widget share the window");
    gdk::Rectangle::new(
        corner.x().round() as i32,
        corner.y().round() as i32,
        area.width(),
        area.height(),
    )
}

/// Asserts that the share window points at the whole of `button`, its
/// padding and border included, so their edges line up.
fn assert_opens_from(menu: &MenuPopover, button: &gtk::Button) {
    let pane = menu.parent().expect("the share window has its pane");
    let whole = button.compute_bounds(&pane).expect("a shown button");
    let (_, at) = menu.pointing_to();
    #[expect(clippy::cast_possible_truncation, reason = "widget coordinates are small")]
    let expected =
        [whole.x(), whole.y(), whole.width(), whole.height()].map(|measure| measure.round() as i32);
    assert_eq!([at.x(), at.y(), at.width(), at.height()], expected);
}

/// Where GTK drew the open share window `menu`, without its shadow, and
/// the area it is to stay in, both in the window's coordinates.
fn drawn_in_the_window(test: &TestWindow, menu: &MenuPopover) -> (graphene::Rect, graphene::Rect) {
    let window = test.window.upcast_ref::<gtk::Window>();
    let corner = crate::snapshot::open_menus(window)
        .into_iter()
        .find(|open| open.popover == *menu.upcast_ref::<gtk::Popover>())
        .expect("the share window is open")
        .corner;
    let frame = menu
        .first_child()
        .and_then(|frame| frame.compute_bounds(menu))
        .expect("the menu's frame")
        .offset_r(corner.x(), corner.y());
    let room = window
        .child()
        .and_then(|content| content.compute_bounds(window))
        .expect("the window's content");
    (frame, room)
}

/// Asserts that the open share window `menu` is drawn inside the window,
/// its left or right edge lined up with that of `button`, which opened it.
pub(super) fn assert_drawn_by(test: &TestWindow, menu: &MenuPopover, button: &gtk::Button) {
    let (drawn, room) = drawn_in_the_window(test, menu);
    assert!(room.contains_rect(&drawn), "{drawn:?} inside {room:?}");
    let whole = button.compute_bounds(&test.window).expect("a shown button");
    assert!(
        (drawn.x() - whole.x()).abs() <= 1.0
            || (drawn.x() + drawn.width() - whole.x() - whole.width()).abs() <= 1.0,
        "lined up with the button: {drawn:?} for {whole:?}"
    );
    let below = drawn.y() - whole.y() - whole.height();
    let above = whole.y() - drawn.y() - drawn.height();
    assert!(
        (below.max(above) - 4.0).abs() <= 1.0,
        "4 px below or above the button: {drawn:?} for {whole:?}"
    );
}

/// Where the row `label` of the open share window `menu` is drawn, in the
/// window's coordinates.
pub(super) fn drawn_row(test: &TestWindow, menu: &MenuPopover, label: &str) -> graphene::Rect {
    let (frame, _) = drawn_in_the_window(test, menu);
    menu.row(label)
        .compute_bounds(&menu.first_child().expect("the menu's frame"))
        .expect("a shown row")
        .offset_r(frame.x(), frame.y())
}

/// Opens the right-click menu on `name` and shares from its strip.
pub(super) fn share_from_the_strip(test: &TestWindow, name: &str) -> MenuPopover {
    choose_menu_style(test, ContextMenu::Win11);
    select_names(test, &[name]);
    test.window.right_click(Some(position_of(test, name)));
    let context = test.window.context_menu();
    wait_until("the right-click menu", || context.is_mapped());
    descendants::<gtk::Button>(&context)
        .into_iter()
        .find(|button| {
            button
                .tooltip_text()
                .is_some_and(|tooltip| tooltip.lines().next() == Some("Share"))
        })
        .expect("the strip's Share")
        .emit_clicked();
    let menu = open_share_window(test);
    assert!(!context.is_visible(), "the right-click menu closed");
    menu
}

/// Asserts that the row `label` of the share window `menu` is grayed and
/// says why, `reason`, under its label and to screen readers.
pub(super) fn assert_grayed(menu: &MenuPopover, label: &str, reason: &str) {
    assert!(!menu.row(label).is_sensitive(), "{label} is grayed");
    assert_eq!(menu.shown_reason_of(label).as_deref(), Some(reason));
    assert_eq!(menu.disabled_reason_of(label).as_deref(), Some(reason));
}

/// Share shows, as in Windows 11, also where no Email portal can take
/// files: one without Email, nobody answering, or Email version 1, which
/// takes no attachments. Its window then lists Email grayed, saying why
/// under its label, and asks no portal.
///
/// parity: CMD-037
#[gtk::test]
fn share_shows_without_an_email_portal_and_email_is_grayed_saying_why() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let button = share_button(&test);
    assert_eq!(button.tooltip_text().as_deref(), Some("Share"));
    let settings_only = SettingsPortal::serving(&[]);
    let first = EmailPortal::of_version(1, 0);
    for portal in [
        settings_only.name(),
        crate::window::share::NO_PORTAL.to_owned(),
        first.name(),
    ] {
        use_portal(&test, &portal);
        assert!(button.is_visible(), "{portal}: Share shows");
    }
    select_names(&test, &["Notes 2.txt"]);
    assert!(button.is_sensitive(), "a file can be shared");

    let menu = share_from_the_command_bar(&test);
    assert_grayed(&menu, "Email", "This desktop can't email files.");
    close(&menu);

    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    let menu = share_from_the_command_bar(&test);
    assert!(menu.row("Email").is_sensitive(), "a portal that takes files");
    assert_eq!(menu.shown_reason_of("Email"), None, "nothing to explain");
    close(&menu);

    // Mail recipient, which a key can run, still says why.
    use_portal(&test, &first.name());
    test.activate("share-by-email", None);
    let message = test.wait_for_dialog("the reason");
    assert_eq!(message.title(), "Share");
    assert!(first.calls().is_empty(), "version 1 is not asked");
}

/// Share opens the share window from the command bar's button, headed
/// by the file's name; its Email attaches the selected files, and nothing
/// else is asked.
///
/// parity: CMD-037
#[gtk::test]
fn share_opens_its_window_from_the_button_and_email_attaches_the_files() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    let button = share_button(&test);
    assert!(button.is_visible(), "the desktop can share by email");
    assert!(!button.is_sensitive(), "nothing is selected");
    // The neighbours by their actions, whatever Delete is labelled.
    let actions: Vec<Option<String>> = command_bar_controls(&test)
        .iter()
        .map(|control| {
            control
                .downcast_ref::<gtk::Button>()
                .and_then(ActionableExt::action_name)
                .map(|name| name.to_string())
        })
        .collect();
    let share = actions
        .iter()
        .position(|action| action.as_deref() == Some("win.share"))
        .expect("Share is shown");
    assert_eq!(
        actions[share - 1].as_deref(),
        Some("win.rename"),
        "after Rename, as in Windows 11"
    );
    assert_eq!(actions[share + 1].as_deref(), Some("win.trash"), "before Delete");

    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    assert_eq!(menu.heading_title().as_deref(), Some("Notes 2.txt"));
    assert_eq!(
        share_rows(&menu),
        ["[Apps]", "Email", "-", "Copy as path"],
        "no phone or Bluetooth sender in the tests; the app's own Copy as path"
    );
    assert_opens_from(&menu, &button);
    assert!(portal.calls().is_empty(), "opening the window asks no portal");
    close(&menu);

    select_names(&test, &["Notes 2.txt", "Résumé.txt"]);
    let menu = share_from_the_command_bar(&test);
    assert_eq!(menu.heading_title().as_deref(), Some("2 items"));
    choose(&test, &menu, "Email");
    wait_until("the portal to be asked", || !portal.calls().is_empty());

    let calls = portal.calls();
    assert_eq!(calls.len(), 1, "one email");
    assert_eq!(
        calls[0].options,
        ["attachment_fds", "handle_token"],
        "only the files: no address, subject or body"
    );
    let mut attachments = calls[0].attachments.clone();
    attachments.sort();
    let mut expected = vec![fixture.path("Notes 2.txt"), fixture.path("Résumé.txt")];
    expected.sort();
    assert_eq!(attachments, expected);
    wait_for_frames(&test.window, 3);
    assert_eq!(
        test.window.shown_message().as_str(),
        "Opening your email app…",
        "only that the email app opens"
    );
    assert!(test.shown_dialog().is_none(), "nothing to report");
}

/// The name in the share window's heading.
fn heading_name(menu: &MenuPopover) -> gtk::Label {
    descendants::<gtk::Label>(menu)
        .into_iter()
        .find(|label| label.has_css_class("menu-heading-title"))
        .expect("the heading's name")
}

/// A fictional file name far longer than the share window is wide.
const LONG_NAME: &str =
    "fictional-garden-club-planting-rota-for-the-spring-of-2027-minutes-and-notes-final-draft.json";

/// Opens the share window from the command bar for `name`, a file of
/// `fixture`, made first when it has none.
fn share_window_for(test: &TestWindow, fixture: &Fixture, name: &str) -> MenuPopover {
    if !test.names().iter().any(|shown| shown == name) {
        std::fs::write(fixture.path(name), b"Synthetic notes\n").expect("a file to share");
        wait_until("the new file", || test.names().iter().any(|shown| shown == name));
    }
    select_names(test, &[name]);
    let menu = share_from_the_command_bar(test);
    assert_eq!(menu.heading_title().as_deref(), Some(name));
    menu
}

/// Closes the share window `menu`.
fn close(menu: &MenuPopover) {
    menu.popdown();
    wait_until("the share window to close", || !menu.is_visible());
}

/// The rows, not the name, set the share window's width: a long name
/// leaves the window as wide as a short one does, and a short name stays on one
/// line, uncut.
///
/// parity: CMD-037
#[gtk::test]
fn a_long_name_leaves_the_share_window_as_wide_as_a_short_one() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let menu = share_window_for(&test, &fixture, "Notes 2.txt");
    let short_width = menu.width();
    let layout = heading_name(&menu).layout();
    assert_eq!(layout.line_count(), 1, "a short name stays on one line");
    assert!(!layout.is_ellipsized(), "a short name is shown whole");
    close(&menu);
    let menu = share_window_for(&test, &fixture, LONG_NAME);
    let long_width = menu.width();
    assert_eq!(
        long_width, short_width,
        "the rows set the width: {long_width} pixels for the long name, {short_width} for the short one"
    );
}

/// A name too long for the width the rows set wraps to two lines,
/// anywhere a file name can break and with no hyphen added, then its
/// middle gives way to an ellipsis with no gap after it, so its beginning
/// and its end, the type, stay in view, with or without spaces; screen
/// readers still hear the whole name.
///
/// parity: CMD-037
#[gtk::test]
fn a_long_name_wraps_to_two_lines_and_is_cut_in_the_middle_without_a_hyphen() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let spaced = LONG_NAME.replace('-', " ");
    let underscored = LONG_NAME.replace('-', "_");
    for long in [LONG_NAME, spaced.as_str(), underscored.as_str()] {
        let menu = share_window_for(&test, &fixture, long);
        let label = heading_name(&menu);
        let layout = label.layout();
        assert_eq!(layout.line_count(), 2, "{long}: two lines");
        assert!(
            !layout.is_ellipsized(),
            "{long}: not cut by Pango, which leaves a gap"
        );
        let hyphens = label
            .attributes()
            .expect("the name's attributes")
            .attributes()
            .into_iter()
            .find(|attribute| attribute.type_() == gtk::pango::AttrType::InsertHyphens)
            .and_then(|attribute| attribute.downcast::<gtk::pango::AttrInt>().ok())
            .map(|attribute| attribute.value());
        assert_eq!(hyphens, Some(0), "{long}: no hyphen added");
        let shown = label.text();
        let (head, tail) = shown.split_once('…').expect("an ellipsis");
        assert!(
            long.starts_with(head) && head.len() > 20,
            "{shown}: its beginning"
        );
        assert!(
            long.ends_with(tail) && tail.len() > ".json".len(),
            "{shown}: its end"
        );
        assert_eq!(
            menu.screen_reader_name().as_deref(),
            Some(format!("Share “{long}”").as_str()),
            "screen readers hear the whole name"
        );
        close(&menu);
    }
}

/// The heading's name starts where the rows' labels do.
///
/// parity: CMD-037
#[gtk::test]
fn the_heading_lines_up_with_the_rows_labels() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let menu = share_window_for(&test, &fixture, "Notes 2.txt");
    let start = |label: &gtk::Label| label.compute_bounds(&menu).expect("a shown label").x();
    let row = |text: &str| {
        descendants::<gtk::Label>(&menu.row_list())
            .into_iter()
            .find(|label| label.label() == text)
            .expect("the label")
    };
    for text in ["Email", "This desktop can't email files.", "Copy as path"] {
        assert!(
            (start(&heading_name(&menu)) - start(&row(text))).abs() < 0.5,
            "{text}: the heading at {}, the label at {}",
            start(&heading_name(&menu)),
            start(&row(text))
        );
    }
}

/// Opened from anywhere in the window, the share window stays inside it:
/// its left edge at the button's, else its right edge at the button's
/// right, else against the window's edge; above a button low in the
/// window.
///
/// parity: CMD-037
#[gtk::test]
fn the_share_window_stays_inside_the_window() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    select_names(&test, &["Notes 2.txt"]);
    let pane = test.window.folder_pane().clone();
    let (width, height) = (pane.width(), pane.height());
    let areas = [
        (10, 40, gtk::PositionType::Bottom),
        (width - 120, 40, gtk::PositionType::Bottom),
        (width - 120, height - 40, gtk::PositionType::Top),
    ];
    for (x, y, side) in areas {
        let area = gdk::Rectangle::new(x, y, 90, 32);
        test.window.remember_share_anchor(pane.upcast_ref(), Some(area));
        test.activate("share", None);
        let menu = open_share_window(&test);
        crate::test_support::harness::wait_for(crate::window::MENU_OPENING_MOTION);
        let (drawn, room) = drawn_in_the_window(&test, &menu);
        assert!(
            room.contains_rect(&drawn),
            "({x}, {y}): {drawn:?} inside {room:?}"
        );
        assert_eq!(menu.position(), side, "({x}, {y})");
        close(&menu);
    }
}

/// The Details pane's Share opens the window from its own button,
/// without the heading, which would repeat the file's name and icon the
/// pane shows just above it (the owner's decision, 2026-12-20); screen
/// readers still hear the window named by the file, and the keyboard
/// starts on its first row.
///
/// parity: CMD-037, PROP-009
#[gtk::test]
fn the_details_panes_share_opens_the_window_from_its_button() {
    let fixture = Fixture::standard();
    let test = laid_out_with_details_pane(&fixture.uri());
    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    let reads = test.window.details_pane().media_reads();
    select_names(&test, &["Résumé.txt"]);
    wait_until("the pane to offer Share", || {
        test.window.details_pane().shows_share()
    });
    wait_for_frames(&test.window, 3);
    let button = descendants::<gtk::Button>(test.window.details_pane())
        .into_iter()
        .find(|button| button.action_name().as_deref() == Some("win.share"))
        .expect("the pane's Share");
    // The pane lays out again as the file's properties and preview come
    // in, which moves Share: the window opens where Share is once the
    // pane has read the file's preview and loaded and drawn them.
    wait_until("the pane to load the file", || {
        let pane = test.window.details_pane();
        pane.media_reads() > reads && pane.has_loaded()
    });
    wait_for_frames(&test.window, 3);
    button.emit_clicked();
    let menu = open_share_window(&test);
    assert_eq!(menu.heading_title(), None, "no heading under the pane's name");
    assert!(
        !descendants::<gtk::Label>(&menu)
            .iter()
            .any(|label| label.has_css_class("menu-heading-title") && label.is_drawable()),
        "no heading drawn"
    );
    assert_eq!(
        menu.screen_reader_name().as_deref(),
        Some("Share “Résumé.txt”"),
        "screen readers still hear what is shared"
    );
    assert_opens_from(&menu, &button);
    assert_drawn_by(&test, &menu, &button);
    let focus = gtk::prelude::GtkWindowExt::focus(&test.window).expect("a focused widget");
    assert_eq!(
        focus
            .downcast::<gtk::ListBoxRow>()
            .ok()
            .and_then(|row| crate::window::menu_popover::row_label(&row)),
        share_rows(&menu).into_iter().find(|row| !row.starts_with('[')),
        "the keyboard starts on the first row"
    );
    close(&menu);

    // From the command bar the heading names the file again.
    let menu = share_from_the_command_bar(&test);
    assert_eq!(menu.heading_title().as_deref(), Some("Résumé.txt"));
}

/// The heading's name is drawn at the rows' text size, semibold, as
/// Windows 11's share window draws the file's name in its body text, not
/// at a larger title size.
///
/// parity: CMD-037
#[gtk::test]
fn the_heading_is_drawn_at_the_rows_text_size_in_semibold() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    let size = |label: &gtk::Label| label.pango_context().font_description().expect("a font").size();
    let heading = heading_name(&menu);
    let row = descendants::<gtk::Label>(&menu.row("Email"))
        .into_iter()
        .find(|label| label.label() == "Email")
        .expect("the row's label");
    assert_eq!(
        size(&heading),
        size(&row),
        "the heading is drawn at the rows' size"
    );
    assert_eq!(
        heading
            .pango_context()
            .font_description()
            .expect("a font")
            .weight(),
        gtk::pango::Weight::Semibold
    );
}

/// The compact menu's Share opens the window where the menu was, and a
/// menu or the keyboard (the command palette, a key the user gave it)
/// opens it over the file list, centred.
///
/// parity: CMD-037, CMD-008
#[gtk::test]
fn the_strip_opens_it_where_the_menu_was_and_a_command_over_the_list() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let menu = share_from_the_strip(&test, "Notes 2.txt");
    let (_, point) = test.window.context_menu().pointing_to();
    let view = test.window.folder_pane().input_widget();
    let at = pointing_in(&menu, &view);
    assert_eq!((at.x(), at.y()), (point.x(), point.y()), "where the menu was");
    close(&menu);

    test.activate("share", None);
    let menu = open_share_window(&test);
    assert_eq!(menu.halign(), gtk::Align::Center, "centred");
    let pane = test.window.folder_pane();
    let at = pointing_in(&menu, pane);
    assert_eq!((at.x(), at.width()), (0, pane.width()), "across the file list");
    let height = menu.child().expect("the rows").height();
    assert!(
        (at.y() - (pane.height() - height) / 2).abs() <= 1,
        "halfway down: {} for a window {height} high in a list {} high",
        at.y(),
        pane.height()
    );
}

/// Opened over the file list for a name of medium length, one line at
/// the window's least width though two at the rows' own width, the share
/// window still sits halfway down the list: its height is measured at the
/// width it is drawn at. Pure Windows mode leaves Email its only row, so
/// the rows are narrower than the menus' least width, and at 150% text two
/// lines of the name are taller than its icon; the names grow a character
/// at a time, so several fall between those widths whatever the font.
///
/// parity: CMD-037
#[gtk::test]
fn a_medium_name_keeps_the_window_centred_over_the_list() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);
    let skin = crate::test_support::harness::skin();
    let _restore = TextSizeGuard(skin.text_size());
    skin.set_text_size(crate::text_size::TextSize::from_percent(150));
    wait_for_frames(&test.window, 3);
    let names: Vec<String> = (0..15)
        .map(|more| format!("Quarterly report{}.docx", "s".repeat(more)))
        .collect();
    for name in &names {
        let name = name.as_str();
        let menu = share_window_for_command(&test, &fixture, name);
        let pane = test.window.folder_pane();
        let at = pointing_in(&menu, pane);
        let height = menu.child().expect("the rows").height();
        assert!(
            (at.y() - (pane.height() - height) / 2).abs() <= 1,
            "{name}: halfway down: {} for a window {height} high in a list {} high",
            at.y(),
            pane.height()
        );
        close(&menu);
    }
}

/// Opens the share window for `name`, a file of `fixture` made first, by
/// the Share command, over the file list.
fn share_window_for_command(test: &TestWindow, fixture: &Fixture, name: &str) -> MenuPopover {
    std::fs::write(fixture.path(name), b"Synthetic notes\n").expect("a file to share");
    wait_until("the new file", || test.names().iter().any(|shown| shown == name));
    select_names(test, &[name]);
    test.activate("share", None);
    let menu = open_share_window(test);
    assert_eq!(menu.halign(), gtk::Align::Center, "centred");
    assert_eq!(menu.heading_title().as_deref(), Some(name));
    menu
}

/// Share is grayed for a folder, saying only files can be shared, and
/// its window opens for files of the Recycle Bin and of Recent files,
/// sharing the files they stand for.
///
/// parity: CMD-037
#[gtk::test]
fn share_takes_files_recycled_files_and_recent_files_but_no_folders() {
    require_private_trash();
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    let button = share_button(&test);

    select_names(&test, &["Documents"]);
    assert!(!button.is_sensitive(), "a folder alone");
    assert_eq!(
        test.window
            .disabled_reason(crate::window::window_action::WindowAction::Share),
        Some("Only files, or one folder a sync client syncs, can be shared.")
    );
    select_names(&test, &["Documents", "Notes 2.txt"]);
    assert!(!button.is_sensitive(), "a folder among files");
    select_names(&test, &["Notes 2.txt"]);
    assert!(button.is_sensitive(), "one file");

    // A recycled file, by its file in the trash folder.
    let name = format!("Shared from the bin {}.txt", std::process::id());
    std::fs::write(fixture.path(&name), b"Synthetic notes\n").expect("a file to recycle");
    gio::File::for_path(fixture.path(&name))
        .trash(None::<&gio::Cancellable>)
        .expect("the private Trash takes the file");
    test.activate("go-to", Some(ox_core::location::TRASH_URI));
    wait_until("the recycled file", || test.names().contains(&name));
    select_names(&test, &[name.as_str()]);
    let menu = share_from_the_command_bar(&test);
    assert_eq!(menu.heading_title().as_deref(), Some(name.as_str()));
    choose(&test, &menu, "Email");
    wait_until("the portal to be asked", || portal.calls().len() == 1);
    let attached = portal.calls()[0].attachments.clone();
    assert_eq!(attached.len(), 1);
    assert!(
        attached[0].ends_with(format!("Trash/files/{name}")),
        "{attached:?}"
    );

    // A Recent row, by the file it stands for.
    let recent = format!("Shared from Recent {}.txt", std::process::id());
    std::fs::write(fixture.path(&recent), b"Synthetic notes\n").expect("a recent file");
    crate::app_context::add_to_desktop_history(&fixture.uri_of(&recent), "text/plain");
    test.activate("go-to", Some(ox_core::location::RECENT_URI));
    wait_until("the recent file", || test.names().contains(&recent));
    select_names(&test, &[recent.as_str()]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Email");
    wait_until("the portal to be asked again", || portal.calls().len() == 2);
    assert_eq!(portal.calls()[1].attachments, [fixture.path(&recent)]);
}

/// parity: CMD-037
#[gtk::test]
fn a_failed_email_shows_the_error_and_cancelling_shows_nothing() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let failing = EmailPortal::answering(2);
    use_portal(&test, &failing.name());
    select_names(&test, &["Notes 2.txt"]);

    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Email");
    // A failure is a message to read, in a dialog of its own.
    let dialog = test.wait_for_dialog("the error");
    let shown = super::item_dialogs::texts(&dialog);
    assert!(
        shown.contains(
            &"No email app is set up, so the email could not be written. Choose an email app in your \
              desktop's settings, then share again."
                .to_owned()
        ),
        "{shown:?}"
    );
    super::item_dialogs::press(&dialog, "OK");

    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let cancelled = EmailPortal::answering(1);
    use_portal(&test, &cancelled.name());
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Email");
    wait_until("the portal to be asked", || !cancelled.calls().is_empty());
    wait_for_frames(&test.window, 3);
    assert!(test.shown_dialog().is_none(), "the user chose to");
}

/// One email takes at most 16 files, as one D-Bus message carries at
/// most 16 file descriptors: the share window grays Email out with the
/// reason, and Mail recipient, which emails at once, refuses them before
/// the portal is asked.
///
/// parity: CMD-037, CMD-038
#[gtk::test]
fn more_files_than_an_email_takes_are_refused_with_a_reason() {
    let fixture = Fixture::with_files(17);
    let test = laid_out(&fixture.uri());
    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    test.window.folder_model().select_all();

    let menu = share_from_the_command_bar(&test);
    assert_eq!(menu.heading_title().as_deref(), Some("17 items"));
    assert_grayed(&menu, "Email", "One email takes up to 16 files.");
    menu.popdown();

    test.activate("share-by-email", None);
    wait_until("the reason", || !test.window.shown_message().is_empty());
    assert_eq!(
        test.window.shown_message().as_str(),
        "Share can attach up to 16 files to one email."
    );
    assert!(portal.calls().is_empty(), "the portal is not asked");
}

/// GTK's portal backend writes each attachment's path into a `mailto:`
/// address unescaped, where a name like `report&bcc=…` would add a
/// recipient: such a file is refused by name before the portal is asked.
///
/// parity: CMD-037
#[gtk::test]
fn a_file_the_email_address_would_misread_is_refused_by_name() {
    let fixture = Fixture::standard();
    let name = "report&bcc=someone@example.invalid";
    std::fs::write(fixture.path(name), "report").expect("the file");
    let test = laid_out(&fixture.uri());
    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    select_names(&test, &[name]);

    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Email");
    // A refusal is a message to read, in a dialog of its own.
    let dialog = test.wait_for_dialog("the reason");
    let reason = format!(
        "“{name}” cannot be attached to an email because its path has &, #, ?, % or a \
         control character, which the email app could misread. Rename or move it, then share it again."
    );
    let shown = super::item_dialogs::texts(&dialog);
    assert!(shown.contains(&reason), "{shown:?}");
    assert!(
        test.window.shown_message().is_empty(),
        "nothing says the email app opens"
    );
    assert!(portal.calls().is_empty(), "the portal is not asked");
}

/// A compact window hides Share with Cut and Rename, and a wider one
/// shows it again.
///
/// parity: CMD-037, LOOK-022
#[gtk::test]
fn a_compact_window_hides_share() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let portal = EmailPortal::answering(0);
    use_portal(&test, &portal.name());
    let button = share_button(&test);

    test.window.set_default_size(672, 720);
    wait_until("the compact width", || test.window.width() <= 680);
    wait_for_frames(&test.window, 3);
    assert!(!button.is_visible(), "hidden in a compact window");
    test.window.set_default_size(1320, 720);
    wait_until("the wide width", || test.window.width() >= 1300);
    wait_for_frames(&test.window, 3);
    assert!(button.is_visible(), "back in a wide window");
}

/// KDE Connect's part the app calls: its daemon's paired devices, a
/// device's plugins and the share plugin's `shareUrl`.
const KDE_CONNECT_XML: &str = r#"<node>
  <interface name="org.kde.kdeconnect.daemon">
    <method name="deviceNames">
      <arg type="b" name="onlyReachable" direction="in"/>
      <arg type="b" name="onlyPaired" direction="in"/>
      <arg type="a{ss}" name="names" direction="out"/>
    </method>
  </interface>
  <interface name="org.kde.kdeconnect.device">
    <method name="hasPlugin">
      <arg type="s" name="name" direction="in"/>
      <arg type="b" name="loaded" direction="out"/>
    </method>
  </interface>
  <interface name="org.kde.kdeconnect.device.share">
    <method name="shareUrl">
      <arg type="s" name="url" direction="in"/>
    </method>
  </interface>
</node>"#;

/// How the fake KDE Connect answers `shareUrl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhoneAnswer {
    /// It takes the file at once.
    Take,
    /// It answers only once the test releases the call.
    Hold,
    /// It refuses the file with a D-Bus error.
    Refuse,
}

/// A KDE Connect daemon on the test's private session bus, under its
/// well-known name, with one paired, reachable phone, "Test phone", that
/// takes files ([`PhoneAnswer`]); it records the addresses shared with
/// it. Dropping it leaves the bus, which gives the name back.
struct FakeKdeConnect {
    connection: gio::DBusConnection,
    registrations: Vec<gio::RegistrationId>,
    shared: Rc<RefCell<Vec<String>>>,
    answer: Rc<Cell<PhoneAnswer>>,
    held: Rc<RefCell<Vec<gio::DBusMethodInvocation>>>,
}

impl FakeKdeConnect {
    fn start() -> Self {
        let connection = session_connection();
        let node = gio::DBusNodeInfo::for_xml(KDE_CONNECT_XML).expect("the interface XML is valid");
        let shared = Rc::new(RefCell::new(Vec::new()));
        let interface = |name: &str| node.lookup_interface(name).expect("declared");
        let mut registrations = Vec::new();
        registrations.push(
            connection
                .register_object("/modules/kdeconnect", &interface("org.kde.kdeconnect.daemon"))
                .method_call(|_, _, _, _, _, _, invocation| {
                    let names = HashMap::from([("test1".to_owned(), "Test phone".to_owned())]);
                    invocation.return_value(Some(&(names,).to_variant()));
                })
                .build()
                .expect("the daemon is exported"),
        );
        registrations.push(
            connection
                .register_object(
                    "/modules/kdeconnect/devices/test1",
                    &interface("org.kde.kdeconnect.device"),
                )
                .method_call(|_, _, _, _, _, parameters, invocation| {
                    let plugin = parameters.child_value(0).get::<String>().unwrap_or_default();
                    invocation.return_value(Some(&(plugin == "kdeconnect_share",).to_variant()));
                })
                .build()
                .expect("the device is exported"),
        );
        let recorded = Rc::clone(&shared);
        let answer = Rc::new(Cell::new(PhoneAnswer::Take));
        let held = Rc::new(RefCell::new(Vec::new()));
        let (answering, holding) = (Rc::clone(&answer), Rc::clone(&held));
        registrations.push(
            connection
                .register_object(
                    "/modules/kdeconnect/devices/test1/share",
                    &interface("org.kde.kdeconnect.device.share"),
                )
                .method_call(move |_, _, _, _, _, parameters, invocation| {
                    if let Some(url) = parameters.child_value(0).get::<String>() {
                        recorded.borrow_mut().push(url);
                    }
                    match answering.get() {
                        PhoneAnswer::Take => invocation.return_value(None),
                        PhoneAnswer::Hold => holding.borrow_mut().push(invocation),
                        PhoneAnswer::Refuse => invocation
                            .return_dbus_error("org.kde.kdeconnect.Error", "The phone refused the file"),
                    }
                })
                .build()
                .expect("the share plugin is exported"),
        );
        let reply = connection
            .call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "RequestName",
                Some(&("org.kde.kdeconnect", 4_u32).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                5_000,
                gio::Cancellable::NONE,
            )
            .expect("the private bus answers");
        assert_eq!(reply.get::<(u32,)>(), Some((1,)), "the fake owns the name");
        Self {
            connection,
            registrations,
            shared,
            answer,
            held,
        }
    }

    fn shared(&self) -> Vec<String> {
        self.shared.borrow().clone()
    }

    /// Answers the next calls with `answer`.
    fn answer(&self, answer: PhoneAnswer) {
        self.answer.set(answer);
    }

    /// Whether a call waits for its answer.
    fn holds_a_call(&self) -> bool {
        !self.held.borrow().is_empty()
    }

    /// Answers the calls held, the files taken.
    fn release(&self) {
        for invocation in self.held.borrow_mut().drain(..) {
            invocation.return_value(None);
        }
    }
}

impl Drop for FakeKdeConnect {
    fn drop(&mut self) {
        for registration in self.registrations.drain(..) {
            let _ = self.connection.unregister_object(registration);
        }
        let _ = self.connection.close_sync(gio::Cancellable::NONE);
    }
}

/// A phone paired with KDE Connect is listed under Devices by its name and
/// gets the files; in Pure Windows mode too, as Windows 11's share window
/// lists a phone linked with Phone Link, while Copy as path, which
/// Windows' window lacks, and Share with's phones, which Windows' menu
/// lacks, are left out there.
///
/// parity: CMD-037, CMD-041
#[gtk::test]
fn a_paired_phone_is_listed_and_gets_the_files_in_pure_windows_mode_too() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let phone = paired_phone(&test);
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    assert_eq!(
        share_rows(&menu),
        ["[Devices]", "Test phone", "[Apps]", "Email", "-", "Copy as path"]
    );
    choose(&test, &menu, "Test phone");
    wait_until("the phone to get the file", || !phone.shared().is_empty());
    assert_eq!(phone.shared(), [fixture.uri_of("Notes 2.txt")]);

    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);
    assert!(!test.context.settings_data().preferences.own_menu_commands);
    let menu = share_from_the_command_bar(&test);
    assert_eq!(share_rows(&menu), ["[Devices]", "Test phone", "[Apps]", "Email"]);
    close(&menu);
    test.window.right_click(Some(position_of(&test, "Notes 2.txt")));
    let context = test.window.context_menu();
    wait_until("the right-click menu", || context.is_mapped());
    let rows = context.row_labels();
    let share_with = context
        .items()
        .into_iter()
        .find(|item| item.label == "Share with");
    assert!(
        share_with.is_none_or(|item| item.submenu.iter().all(|entry| !matches!(
            entry,
            crate::window::menu_popover::MenuEntry::Item(row) if row.label == "Test phone"
        ))),
        "Share with lists no phone in Pure Windows mode: {rows:?}"
    );
    context.popdown();
}

/// "Bluetooth device…" starts the desktop's Bluetooth sender with the
/// selected files' paths, the sender asking for the device.
///
/// parity: CMD-037, CMD-038
#[gtk::test]
fn bluetooth_device_starts_the_sender_with_the_files() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let bin = tempfile::tempdir().expect("a folder for the fake sender");
    let sender = bin.path().join("bluetooth-sendto");
    let sent = bin.path().join("sent");
    std::fs::write(
        &sender,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}.part' && mv '{0}.part' '{0}'\n",
            sent.display()
        ),
    )
    .expect("the fake sender");
    std::fs::set_permissions(&sender, std::fs::Permissions::from_mode(0o755)).expect("executable");
    test.context
        .use_bluetooth_sender(Some((BluetoothSender::Gnome, sender.clone())));

    select_names(&test, &["Notes 2.txt", "Résumé.txt"]);
    let menu = share_from_the_command_bar(&test);
    assert_eq!(
        share_rows(&menu),
        [
            "[Devices]",
            "Bluetooth device…",
            "[Apps]",
            "Email",
            "-",
            "Copy as path"
        ]
    );
    choose(&test, &menu, "Bluetooth device…");
    wait_until("the sender to start", || sent.exists());
    let arguments = std::fs::read_to_string(&sent).expect("the sender's arguments");
    let mut files: Vec<&str> = arguments.lines().skip(1).collect();
    files.sort_unstable();
    assert_eq!(arguments.lines().next(), Some("--"), "{arguments}");
    let mut expected = [
        fixture.path("Notes 2.txt").display().to_string(),
        fixture.path("Résumé.txt").display().to_string(),
    ];
    expected.sort();
    assert_eq!(files, expected);
}

/// The keyboard reaches the window's rows, Escape closes it, and the
/// keyboard goes back to the button that opened it.
///
/// parity: CMD-037, ACC-009
#[gtk::test]
fn escape_closes_the_share_window_and_the_keyboard_goes_back() {
    use crate::test_support::pointer::{screen_point, Pointer};

    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    test.window.present();
    select_names(&test, &["Notes 2.txt"]);
    let mut pointer = Pointer::connect();
    let (x, y) = screen_point(&mut pointer, &test.window, (300.0, 300.0), (300, 300));
    pointer.move_to(x, y);
    wait_until("the window to have the keyboard", || test.window.is_active());
    let button = share_button(&test);
    button.grab_focus();
    wait_until("Share to have the keyboard", || button.has_focus());

    pointer.tap_key(gdk::Key::space);
    let menu = open_share_window(&test);
    let focus = gtk::prelude::GtkWindowExt::focus(&test.window).expect("a focused widget");
    assert!(focus.is_ancestor(&menu.row_list()), "the keyboard is in the rows");
    assert_eq!(
        crate::window::menu_popover::row_label(
            &focus
                .downcast::<gtk::ListBoxRow>()
                .expect("a row has the keyboard")
        )
        .as_deref(),
        Some("Copy as path"),
        "the first row that can run, as this desktop can't email"
    );
    pointer.tap_key(gdk::Key::Escape);
    wait_until("Escape to close it", || !menu.is_visible());
    wait_until("the keyboard back on Share", || button.has_focus());

    // Also with no row that can run: in Pure Windows mode, without a
    // phone or a Bluetooth sender, on a desktop that can't email.
    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);
    let button = share_button(&test);
    button.grab_focus();
    wait_until("Share to have the keyboard again", || button.has_focus());
    pointer.tap_key(gdk::Key::space);
    let menu = open_share_window(&test);
    assert_eq!(share_rows(&menu), ["[Apps]", "Email"]);
    assert_grayed(&menu, "Email", "This desktop can't email files.");
    pointer.tap_key(gdk::Key::Escape);
    wait_until("Escape to close it again", || !menu.is_visible());
    wait_until("the keyboard back on Share again", || button.has_focus());
}

/// Starts the fake KDE Connect for `test` and waits until the app follows
/// its phone.
fn paired_phone(test: &TestWindow) -> FakeKdeConnect {
    let phone = FakeKdeConnect::start();
    wait_until("the app to find the phone", || {
        test.context
            .phones()
            .iter()
            .any(|found| found.name == "Test phone")
    });
    phone
}

/// Waits until the window's toast says `message`.
fn wait_for_message(test: &TestWindow, message: &str) {
    wait_until(message, || test.window.shown_message() == message);
}

/// A phone says "Sending to <phone>…" once KDE Connect took the request,
/// not before, as Email says "Opening your email app…": nothing reports
/// that the files were sent, as KDE Connect's shareUrl returns once the
/// request is queued. Pure Windows mode, which turns off the app's
/// confirmations of finished actions, says nothing.
///
/// parity: CMD-037
#[gtk::test]
fn a_phone_says_sending_once_kde_connect_took_the_request() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let phone = paired_phone(&test);
    phone.answer(PhoneAnswer::Hold);
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Test phone");
    wait_until("KDE Connect to be asked", || phone.holds_a_call());
    wait_for_frames(&test.window, 3);
    assert_eq!(
        test.window.shown_message().as_str(),
        "",
        "nothing until the request is taken"
    );
    phone.release();
    wait_for_message(&test, "Sending to Test phone…");

    let windows = ox_core::settings::turn_on(&test.context.settings_data().preferences);
    test.change_preferences(&windows);
    assert!(!test.context.settings_data().preferences.confirm_finished_actions);
    test.window.hide_message();
    phone.answer(PhoneAnswer::Take);
    let answers = crate::window::send_to::phone_answers();
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Test phone");
    wait_until("the window to handle KDE Connect's answer", || {
        crate::window::send_to::phone_answers() > answers
    });
    assert_eq!(phone.shared().len(), 2, "the phone got the file again");
    wait_for_frames(&test.window, 3);
    assert_eq!(
        test.window.shown_message().as_str(),
        "",
        "Pure Windows mode says nothing"
    );
}

/// A phone that does not take the files says why, never "Sending".
///
/// parity: CMD-037, CMD-038
#[gtk::test]
fn a_phone_that_refuses_the_files_says_why() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let phone = paired_phone(&test);
    phone.answer(PhoneAnswer::Refuse);
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Test phone");
    wait_for_message(
        &test,
        "The files could not be sent to the phone. Check that it is connected, then send them again.",
    );
    wait_for_frames(&test.window, 3);
    assert_ne!(test.window.shown_message().as_str(), "Sending to Test phone…");
}

/// "Bluetooth device…" says "Opening Bluetooth…" once the sender started,
/// as Email says "Opening your email app…"; a sender that cannot start
/// says so.
///
/// parity: CMD-037, CMD-038
#[gtk::test]
fn bluetooth_says_it_is_opening_or_why_it_cannot() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    let bin = tempfile::tempdir().expect("a folder for the fake sender");
    let sender = bin.path().join("bluetooth-sendto");
    std::fs::write(&sender, "#!/bin/sh\nexit 0\n").expect("the fake sender");
    std::fs::set_permissions(&sender, std::fs::Permissions::from_mode(0o755)).expect("executable");
    test.context
        .use_bluetooth_sender(Some((BluetoothSender::Gnome, sender.clone())));
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Bluetooth device…");
    wait_for_message(&test, "Opening Bluetooth…");

    // A sender that is gone cannot start.
    std::fs::remove_file(&sender).expect("the sender removed");
    test.window.hide_message();
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Bluetooth device…");
    wait_for_message(&test, "The Bluetooth sender could not be started.");
}

/// The share window's Copy as path says "Path copied." for one item and
/// "Paths copied." for several, where the command bar's and the menus'
/// Copy as path say nothing, as Windows Explorer's.
///
/// parity: CMD-037, CLIP-012
#[gtk::test]
fn the_share_windows_copy_as_path_says_path_or_paths_copied() {
    let fixture = Fixture::standard();
    let test = laid_out(&fixture.uri());
    select_names(&test, &["Notes 2.txt"]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Copy as path");
    wait_for_message(&test, "Path copied.");
    let one = format!("\"{}\"", fixture.path("Notes 2.txt").display());
    assert_eq!(clipboard_text(&test).as_deref(), Some(one.as_str()));

    select_names(&test, &["Notes 2.txt", "Résumé.txt"]);
    let menu = share_from_the_command_bar(&test);
    choose(&test, &menu, "Copy as path");
    wait_for_message(&test, "Paths copied.");
    assert_eq!(clipboard_text(&test).map(|text| text.lines().count()), Some(2));

    test.window.hide_message();
    test.activate("copy-path", None);
    wait_for_frames(&test.window, 3);
    assert_eq!(
        test.window.shown_message().as_str(),
        "",
        "the command's own Copy as path says nothing"
    );
}
