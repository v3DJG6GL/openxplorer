// SPDX-License-Identifier: AGPL-3.0-only
//! Renaming in place with check.py's display's real pointer and keyboard,
//! as in Windows 11 File Explorer: a click away from the name field, on
//! blank space or on another item, keeps the typed name (OPS-010), and a
//! slow second click on a tile's name starts a rename in the icon views
//! as it does in Details (OPS-011).

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::file_ops_support::{is_renaming_in_place, name_editor, select_names};
use super::renaming::press_in;
use crate::folder_view::cells::FileCell;
use crate::test_support::harness::{descendants, wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::held::{self, Hold};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::folder_pane::FolderPane;
use crate::window::session::PaneSide;

/// The views a rename in place is tried in: a list and a grid of tiles.
const VIEWS: [&str; 3] = ["details", "large", "medium"];

/// Whether the keyboard is in `field`.
fn has_keyboard(test: &TestWindow, field: &gtk::Entry) -> bool {
    GtkWindowExt::focus(&test.window).is_some_and(|focus| focus.is_ancestor(field) || focus == *field)
}

/// Clicks `point`, a point on the screen, with the real pointer, first
/// as a hand presses and lets go of a mouse button, then, with `quick`,
/// as a touchpad's tap does, the release right after the press.
fn click_at(pointer: &mut Pointer, (x, y): (i32, i32), quick: bool) {
    pointer.move_to(x, y);
    if quick {
        pointer.tap(Button::Primary);
    } else {
        pointer.press(Button::Primary);
        pointer.release(Button::Primary);
    }
}

/// The screen point `(x, y)` of `widget`, in its own coordinates.
fn point_in(pointer: &mut Pointer, widget: &impl IsA<gtk::Widget>, x: f64, y: f64) -> (i32, i32) {
    screen_point(pointer, widget, (x, y), (200, 200))
}

/// The drawn cell of the item called `name` in the active pane.
fn cell_of(test: &TestWindow, name: &str) -> FileCell {
    cell_in(test.window.folder_pane(), name)
}

/// The drawn cell of the item called `name` in `pane`.
fn cell_in(pane: &FolderPane, name: &str) -> FileCell {
    let find = || {
        descendants::<FileCell>(&pane.view_widget())
            .into_iter()
            .find(|cell| cell.is_drawable() && cell.width() > 0 && cell.name() == name)
    };
    wait_until(&format!("the view to show {name}"), || find().is_some());
    find().expect("wait_until returned only once it was drawn")
}

/// The label that shows the name in `cell`.
fn name_label(cell: &FileCell, name: &str) -> gtk::Label {
    descendants::<gtk::Label>(cell)
        .into_iter()
        .find(|label| label.is_drawable() && label.text() == name)
        .expect("the cell shows its name")
}

/// The middle of the text `label` draws, in its own coordinates: a tile
/// centers its name, a row's name starts at the left of a wider label.
fn text_middle(label: &gtk::Label) -> (f64, f64) {
    let (left, top) = label.layout_offsets();
    let (_, lines) = label.layout().pixel_extents();
    (
        f64::from(left + lines.x()) + f64::from(lines.width()) / 2.0,
        f64::from(top + lines.y()) + f64::from(lines.height()) / 2.0,
    )
}

/// The middle of `name`'s text in `pane`, on the screen.
fn name_point(pointer: &mut Pointer, pane: &FolderPane, name: &str) -> (i32, i32) {
    let label = name_label(&cell_in(pane, name), name);
    let (x, y) = text_middle(&label);
    point_in(pointer, &label, x, y)
}

/// Blank space in the view, on the screen: near its bottom right corner.
fn blank_point(pointer: &mut Pointer, test: &TestWindow) -> (i32, i32) {
    let list = test.window.folder_pane().view_widget();
    let (width, height) = (f64::from(list.width()), f64::from(list.height()));
    point_in(pointer, &list, width - 20.0, height - 20.0)
}

/// Starts renaming "Notes 2.txt" with F2 on the real keyboard in `view`
/// and types "plan" over the selected name, with extensions shown.
fn type_new_name(test: &TestWindow, pointer: &mut Pointer, view: &str) -> gtk::Entry {
    let shown = view.split(',').next().unwrap_or(view);
    test.activate("view", Some(shown));
    select_names(test, &["Notes 2.txt"]);
    test.window.folder_pane().focus_view();
    wait_for_frames(&test.window, 3);
    let inside = point_in(pointer, &test.window, 40.0, 40.0);
    pointer.move_to(inside.0, inside.1);
    pointer.tap_key(gdk::Key::F2);
    let field = name_editor(test);
    wait_until(&format!("{view}: the field takes the keyboard"), || {
        has_keyboard(test, &field) && field.selection_bounds() == Some((0, 7))
    });
    for key in [gdk::Key::p, gdk::Key::l, gdk::Key::a, gdk::Key::n] {
        pointer.tap_key(key);
    }
    wait_until(&format!("{view}: the typed name"), || field.text() == "plan.txt");
    field
}

/// A click on blank space in the view while a name is edited keeps the
/// typed name, as in Windows 11, where clicking away from the name box
/// renames the item: the list rebinding its rows for the cleared
/// selection used to close the field and lose the name. Nothing is
/// selected afterwards, as the click on blank space asked.
///
/// parity: OPS-010
#[gtk::test]
fn a_click_on_blank_space_keeps_the_typed_name() {
    let mut pointer = Pointer::connect();
    for (view, quick) in VIEWS.into_iter().flat_map(|view| [(view, false), (view, true)]) {
        let view = &format!("{view}, quick: {quick}");
        let fixture = Fixture::standard();
        let test = TestWindow::open(&fixture.uri());
        super::support::show_file_name_extensions(&test);
        type_new_name(&test, &mut pointer, view);
        let blank = blank_point(&mut pointer, &test);

        click_at(&mut pointer, blank, quick);

        wait_until(&format!("{view}: the rename"), || {
            fixture.path("plan.txt").is_file()
        });
        wait_until(&format!("{view}: the field to close"), || {
            !is_renaming_in_place(&test)
        });
        assert!(
            !fixture.path("Notes 2.txt").exists(),
            "{view}: the old name is gone"
        );
        wait_for(Duration::from_millis(300));
        assert!(
            test.selected_names().is_empty(),
            "{view}: the click on blank space selected nothing"
        );
    }
}

/// A click on another item while a name is edited keeps the typed name
/// and leaves the clicked item selected, as in Windows 11, so the next
/// command acts on the item the user clicked, not on the renamed one.
///
/// parity: OPS-010
#[gtk::test]
fn a_click_on_another_item_keeps_the_typed_name_and_selects_that_item() {
    let mut pointer = Pointer::connect();
    for (view, quick) in VIEWS.into_iter().flat_map(|view| [(view, false), (view, true)]) {
        let view = &format!("{view}, quick: {quick}");
        let fixture = Fixture::standard();
        let test = TestWindow::open(&fixture.uri());
        super::support::show_file_name_extensions(&test);
        type_new_name(&test, &mut pointer, view);
        let on_other = name_point(&mut pointer, test.window.folder_pane(), "Résumé.txt");

        click_at(&mut pointer, on_other, quick);

        wait_until(&format!("{view}: the rename"), || {
            fixture.path("plan.txt").is_file()
        });
        wait_until(&format!("{view}: the field to close"), || {
            !is_renaming_in_place(&test)
        });
        test.wait_for_listing("the listing again");
        wait_for(Duration::from_millis(300));
        assert_eq!(
            test.selected_names(),
            ["Résumé.txt"],
            "{view}: the clicked item stays selected"
        );
    }
}

/// Holds the next listing of the folder shown, as a slow share would.
fn hold_listing(test: &TestWindow) -> (Hold, String) {
    let key = held::listing_key(&test.window.current_uri().expect("a folder"));
    (held::hold(&key), key)
}

/// Lets the held listing end and waits until the folder shows `name`.
fn end_listing(test: &TestWindow, hold: Hold, name: &str) {
    drop(hold);
    wait_until(&format!("the folder to show {name}"), || {
        test.names().iter().any(|shown| shown == name)
    });
    test.wait_for_listing("the listing again");
    wait_for(Duration::from_millis(300));
}

/// The mouse button let go while the folder is listed again for the new
/// name: the list selects the clicked item only then, and the end of that
/// listing used to select the renamed one again, so the next Delete hit
/// the wrong file.
///
/// parity: OPS-010
#[gtk::test]
fn a_click_let_go_while_the_folder_is_listed_again_keeps_its_item_selected() {
    let mut pointer = Pointer::connect();
    for view in VIEWS {
        let fixture = Fixture::standard();
        let test = TestWindow::open(&fixture.uri());
        super::support::show_file_name_extensions(&test);
        type_new_name(&test, &mut pointer, view);
        let on_other = name_point(&mut pointer, test.window.folder_pane(), "Résumé.txt");
        let (hold, listing) = hold_listing(&test);

        pointer.move_to(on_other.0, on_other.1);
        pointer.press(Button::Primary);
        wait_until(&format!("{view}: the listing again to start"), || {
            held::waits(&listing) > 0
        });
        pointer.release(Button::Primary);
        wait_until(&format!("{view}: the click to select"), || {
            test.selected_names() == ["Résumé.txt"]
        });
        end_listing(&test, hold, "plan.txt");

        assert_eq!(
            test.selected_names(),
            ["Résumé.txt"],
            "{view}: the clicked item stays selected"
        );
    }
}

/// After Enter or Tab too, what the user selects while the folder is
/// listed again stays selected, with nothing renamed: a click on another
/// item, one on blank space, and the Down key.
///
/// parity: OPS-010, OPS-012
#[gtk::test]
fn a_selection_made_after_enter_or_tab_outlives_the_listing_again() {
    let mut pointer = Pointer::connect();
    for (key, then) in [gdk::Key::Return, gdk::Key::Tab]
        .into_iter()
        .flat_map(|key| ["item", "blank", "Down"].map(|then| (key, then)))
    {
        let case = &format!("{key:?}, then {then}");
        let fixture = Fixture::standard();
        let test = TestWindow::open(&fixture.uri());
        super::support::show_file_name_extensions(&test);
        type_new_name(&test, &mut pointer, "details");
        let pane = test.window.folder_pane();
        let on_other = name_point(&mut pointer, pane, "Résumé.txt");
        let blank = blank_point(&mut pointer, &test);
        let (hold, listing) = hold_listing(&test);
        pointer.tap_key(key);
        wait_until(&format!("{case}: the listing again to start"), || {
            held::waits(&listing) > 0
        });

        let chosen: &[&str] = match then {
            "item" => {
                click_at(&mut pointer, on_other, false);
                &["Résumé.txt"]
            }
            "blank" => {
                click_at(&mut pointer, blank, false);
                &[]
            }
            _ => {
                // From the item Tab went on to, or else the renamed one.
                pointer.tap_key(gdk::Key::Down);
                if key == gdk::Key::Tab {
                    &["Résumé.txt"]
                } else {
                    &["Notes 10.txt"]
                }
            }
        };
        wait_until(&format!("{case}: the selection"), || {
            test.selected_names() == chosen
        });
        end_listing(&test, hold, "plan.txt");

        assert_eq!(
            test.selected_names(),
            chosen,
            "{case}: the user's selection stays"
        );
        assert!(!is_renaming_in_place(&test), "{case}: nothing is renamed");
    }
}

/// A click on the item just renamed with Tab, still listed under its old
/// name, ends with that item selected under its new name, not with the
/// next one, which the next Delete would hit.
///
/// parity: OPS-012
#[gtk::test]
fn a_click_on_the_renamed_item_after_tab_selects_it_under_its_new_name() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    type_new_name(&test, &mut pointer, "details");
    let (hold, listing) = hold_listing(&test);
    pointer.tap_key(gdk::Key::Tab);
    wait_until("the listing again to start", || held::waits(&listing) > 0);
    assert_eq!(test.selected_names(), ["Notes 10.txt"], "Tab goes on at once");

    let on_renamed = name_point(&mut pointer, test.window.folder_pane(), "Notes 2.txt");
    click_at(&mut pointer, on_renamed, false);
    wait_until("the click to select", || test.selected_names() == ["Notes 2.txt"]);
    end_listing(&test, hold, "plan.txt");

    assert_eq!(test.selected_names(), ["plan.txt"]);
    assert!(!is_renaming_in_place(&test), "nothing more is renamed");
}

/// A Ctrl+click on another item while the folder is listed again adds it
/// to the renamed one: both stay selected.
///
/// parity: OPS-010
#[gtk::test]
fn a_ctrl_click_after_enter_keeps_the_renamed_item_selected_too() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    type_new_name(&test, &mut pointer, "details");
    let on_other = name_point(&mut pointer, test.window.folder_pane(), "Résumé.txt");
    let (hold, listing) = hold_listing(&test);
    pointer.tap_key(gdk::Key::Return);
    wait_until("the listing again to start", || held::waits(&listing) > 0);

    pointer.hold_key(gdk::Key::Control_L);
    click_at(&mut pointer, on_other, false);
    pointer.let_go_key(gdk::Key::Control_L);
    wait_until("the click to add", || {
        test.selected_names() == ["Notes 2.txt", "Résumé.txt"]
    });
    end_listing(&test, hold, "plan.txt");

    assert_eq!(test.selected_names(), ["plan.txt", "Résumé.txt"]);
}

/// A selection that changes without a key or a press while the folder is
/// listed again after Tab, whatever changed it, never has the name field
/// open on the item selected then.
///
/// parity: OPS-012
#[gtk::test]
fn a_selection_changed_without_input_after_tab_renames_nothing_more() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    type_new_name(&test, &mut pointer, "details");
    let (hold, listing) = hold_listing(&test);
    pointer.tap_key(gdk::Key::Tab);
    wait_until("the listing again to start", || held::waits(&listing) > 0);

    select_names(&test, &["Résumé.txt"]);
    end_listing(&test, hold, "plan.txt");

    assert_eq!(test.selected_names(), ["Résumé.txt"]);
    assert!(!is_renaming_in_place(&test), "nothing more is renamed");
}

/// Another item selected after Tab but before the rename is done, as on a
/// slow share, stays selected, and Tab renames nothing more.
///
/// parity: OPS-012
#[gtk::test]
fn a_selection_made_before_tabs_rename_is_done_is_kept() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let field = type_new_name(&test, &mut pointer, "details");

    // Both before the main loop runs again, and so before the rename ends.
    press_in(&field, gdk::Key::Tab, gdk::ModifierType::empty());
    select_names(&test, &["Résumé.txt"]);
    wait_until("the folder to show plan.txt", || {
        test.names().iter().any(|name| name == "plan.txt")
    });
    test.wait_for_listing("the listing again");
    wait_for(Duration::from_millis(300));

    assert_eq!(test.selected_names(), ["Résumé.txt"]);
    assert!(!is_renaming_in_place(&test), "nothing more is renamed");
}

/// A click on an item in the other pane while a name is edited keeps the
/// typed name and leaves the clicked item selected there.
///
/// parity: OPS-010
#[gtk::test]
fn a_click_in_the_other_pane_keeps_the_typed_name_and_selects_there() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    test.activate("split-view", None);
    test.wait_for_listing("the other pane");
    test.window.activate_pane(PaneSide::Start);
    type_new_name(&test, &mut pointer, "details");
    let renamed = test.window.pane_on(PaneSide::Start).clone();
    let clicked = test.window.pane_on(PaneSide::End).clone();
    let on_other = name_point(&mut pointer, &clicked, "Résumé.txt");
    let (hold, listing) = hold_listing(&test);

    pointer.move_to(on_other.0, on_other.1);
    pointer.press(Button::Primary);
    wait_until("the listing again to start", || held::waits(&listing) > 0);
    pointer.release(Button::Primary);
    wait_until("the click to select", || test.selected_names() == ["Résumé.txt"]);
    end_listing(&test, hold, "plan.txt");

    assert!(test.window.is_active_pane(&clicked), "the clicked pane is active");
    assert_eq!(test.selected_names(), ["Résumé.txt"]);
    let model = renamed.model();
    wait_until("the pane renamed in to show the new name", || {
        (0..model.n_items()).any(|position| model.name_at(position).as_deref() == Some("plan.txt"))
    });
}

/// Stops watching every folder, as on a share that sends no change
/// notices: only the app itself lists one again.
fn stop_watching(test: &TestWindow) {
    test.window
        .imp()
        .session
        .borrow_mut()
        .change_panes(|tab| tab.watch = None);
}

/// Whether `pane` shows an item called `name`.
fn shows(pane: &FolderPane, name: &str) -> bool {
    let model = pane.model();
    (0..model.n_items()).any(|position| model.name_at(position).as_deref() == Some(name))
}

/// The names selected in `pane`.
fn selected_in(pane: &FolderPane) -> Vec<String> {
    let items = pane.model().selected_items();
    items.iter().map(|item| item.entry().name.clone()).collect()
}

/// The pane a name was typed in is listed again when the click that
/// commits it lands in the other pane, whose own item stays selected: a
/// share without change notices kept showing the old name. The other pane
/// shows another folder, or the same one.
///
/// parity: OPS-010, VIEW-059
#[gtk::test]
fn a_click_in_the_other_pane_lists_the_pane_renamed_in_again() {
    let mut pointer = Pointer::connect();
    for (folder, clicked) in [("Documents", "report.txt"), ("", "Résumé.txt")] {
        let fixture = Fixture::standard();
        fixture.write("Documents/report.txt");
        let test = TestWindow::open(&fixture.uri());
        super::support::show_file_name_extensions(&test);
        test.activate("split-view", None);
        test.wait_for_listing("the other pane");
        if !folder.is_empty() {
            test.window.navigate(&fixture.uri_of(folder)).expect("a folder");
            test.wait_for_listing("the other pane's folder");
        }
        test.window.activate_pane(PaneSide::Start);
        let renamed = test.window.pane_on(PaneSide::Start).clone();
        type_new_name(&test, &mut pointer, "details");
        let on_other = name_point(&mut pointer, test.window.pane_on(PaneSide::End), clicked);
        stop_watching(&test);

        click_at(&mut pointer, on_other, false);
        wait_until(
            &format!("{folder:?}: the new name in the pane renamed in"),
            || shows(&renamed, "plan.txt") && !shows(&renamed, "Notes 2.txt"),
        );
        wait_for(Duration::from_millis(300));

        assert_eq!(
            selected_in(&renamed),
            ["plan.txt"],
            "{folder:?}: still selected there"
        );
        assert_eq!(test.selected_names(), [clicked], "{folder:?}: the clicked item");
        let same = folder.is_empty();
        let active = test.window.folder_pane();
        assert_eq!(
            shows(active, "plan.txt"),
            same,
            "{folder:?}: the active pane is current"
        );
    }
}

/// Several items named together, too: the pane they are in is listed
/// again after a click in the other pane, whose item stays selected.
///
/// parity: OPS-050, VIEW-059
#[gtk::test]
fn a_click_in_the_other_pane_lists_the_pane_of_several_renamed_items_again() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    test.activate("split-view", None);
    test.wait_for_listing("the other pane");
    test.window.activate_pane(PaneSide::Start);
    let renamed = test.window.pane_on(PaneSide::Start).clone();
    let field = name_two_items(&test);
    let on_other = name_point(&mut pointer, test.window.pane_on(PaneSide::End), "Résumé.txt");
    stop_watching(&test);
    assert!(has_keyboard(&test, &field), "the field has the keyboard");

    click_at(&mut pointer, on_other, false);
    wait_until("the new names in the pane renamed in", || {
        shows(&renamed, "plan (2).txt")
    });
    wait_for(Duration::from_millis(300));

    assert_eq!(selected_in(&renamed), ["plan (1).txt", "plan (2).txt"]);
    assert_eq!(test.selected_names(), ["Résumé.txt"], "the clicked item");
}

/// Another tab shown before the rename is done keeps its selection, and
/// the tab renamed in shows the new name, selected, when it is back.
///
/// parity: OPS-010
#[gtk::test]
fn a_tab_left_before_its_rename_is_done_shows_the_new_name() {
    let mut pointer = Pointer::connect();
    let fixture = Fixture::standard();
    fixture.write("Documents/report.txt");
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let renamed = test.active_tab().expect("a tab");
    test.window
        .add_tab(&fixture.uri_of("Documents"))
        .expect("a folder");
    test.wait_for_listing("the other tab");
    select_names(&test, &["report.txt"]);
    let other = test.active_tab().expect("a tab");
    test.window.switch_tab(renamed);
    let field = type_new_name(&test, &mut pointer, "details");
    stop_watching(&test);

    // Both before the main loop runs again, and so before the rename ends.
    field.emit_activate();
    test.window.switch_tab(other);
    wait_until("the rename", || fixture.path("plan.txt").is_file());
    wait_for(Duration::from_millis(300));
    assert_eq!(test.selected_names(), ["report.txt"], "the tab in front");

    test.window.switch_tab(renamed);
    wait_until("the new name", || {
        test.names().iter().any(|name| name == "plan.txt")
    });
    test.wait_for_listing("the tab renamed in");
    assert_eq!(test.selected_names(), ["plan.txt"]);
}

/// A tab on the folder a search result is in, shown before the rename of
/// that result is done, shows the new name too, also without change
/// notices, and keeps its own selection.
///
/// parity: OPS-010, SRCH-042
#[gtk::test]
fn the_folder_of_a_renamed_search_result_shows_the_new_name() {
    let fixture = Fixture::standard();
    fixture.write("Documents/report.txt");
    let test = super::search_history::window_with_notes(&fixture);
    super::support::show_file_name_extensions(&test);
    test.activate("view", Some("details"));
    let results = test.active_tab().expect("a tab");
    test.window
        .add_tab(&fixture.uri_of("Documents"))
        .expect("a folder");
    test.wait_for_listing("the result's folder");
    select_names(&test, &["report.txt"]);
    let folder = test.active_tab().expect("a tab");
    test.window.switch_tab(results);
    test.search_for("notes");
    wait_until("the results", || test.names() == super::search_history::RESULTS);
    select_names(&test, &["notes inside.txt"]);
    test.activate("rename", None);
    let field = name_editor(&test);
    field.set_text("plan.txt");
    stop_watching(&test);

    // Both before the main loop runs again, and so before the rename ends.
    field.emit_activate();
    test.window.switch_tab(folder);
    wait_until("the new name", || test.names() == ["plan.txt", "report.txt"]);
    wait_for(Duration::from_millis(300));

    assert_eq!(test.selected_names(), ["report.txt"]);
}

/// Show in folder for another item before the rename is done ends with
/// that item selected, in a new tab or in the one renamed in: the end of
/// the rename used to list the folder again without it.
///
/// parity: OPS-010, INT-014
#[gtk::test]
fn show_in_folder_before_a_rename_is_done_selects_its_item() {
    for several in [false, true] {
        for (folder, wanted) in [("Documents", "report.txt"), ("", "Résumé.txt")] {
            let case = &format!("several {several}, in {folder:?}");
            let fixture = Fixture::standard();
            fixture.write("Documents/report.txt");
            let test = TestWindow::open(&fixture.uri());
            super::support::show_file_name_extensions(&test);
            let renamed = test.active_tab().expect("a tab");
            let (field, new_name) = if several {
                (name_two_items(&test), "plan (2).txt")
            } else {
                test.activate("view", Some("details"));
                select_names(&test, &["Notes 2.txt"]);
                test.activate("rename", None);
                name_editor(&test).set_text("plan.txt");
                (name_editor(&test), "plan.txt")
            };
            stop_watching(&test);
            let shown = fixture.path(folder).join(wanted);
            let shown = gtk::gio::File::for_path(shown).uri();
            let hold = held::hold(&held::listing_key(&fixture.uri_of(folder)));

            // Both before the main loop runs again, and so before the
            // rename ends, which it does while the folder is listed.
            field.emit_activate();
            test.window.show_item_in_folder(&shown);
            wait_until(&format!("{case}: the rename"), || {
                fixture.path(new_name).is_file()
            });
            wait_for(Duration::from_millis(300));
            drop(hold);
            test.wait_for_listing("the item's folder");
            wait_for(Duration::from_millis(300));

            assert_eq!(test.selected_names(), [wanted], "{case}: the item asked for");
            test.window.switch_tab(renamed);
            wait_until(&format!("{case}: the new name"), || {
                shows(test.window.folder_pane(), new_name)
            });
        }
    }
}

/// Another item selected while several are renamed, as on a slow share,
/// stays the selected one.
///
/// parity: OPS-050
#[gtk::test]
fn a_selection_made_before_several_renames_are_done_is_kept() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let field = name_two_items(&test);

    // Both before the main loop runs again, and so before the renames end.
    field.emit_activate();
    select_names(&test, &["Résumé.txt"]);
    wait_until("the new names", || {
        test.names().iter().any(|name| name == "plan (2).txt")
    });
    test.wait_for_listing("the listing again");
    wait_for(Duration::from_millis(300));

    assert_eq!(test.selected_names(), ["Résumé.txt"]);
}

/// Starts renaming "Notes 2.txt" and "Notes 10.txt" together in Details,
/// with "plan.txt" typed.
fn name_two_items(test: &TestWindow) -> gtk::Entry {
    test.activate("view", Some("details"));
    select_names(test, &["Notes 2.txt", "Notes 10.txt"]);
    test.window.folder_pane().focus_view();
    wait_for_frames(&test.window, 3);
    test.activate("rename", None);
    let field = name_editor(test);
    field.set_text("plan.txt");
    field
}

/// A slow second click on the name of the only selected item renames it
/// in place in the icon views too, whose names are centered under the
/// icon: the click used to be measured against a name starting at the
/// tile's left edge, so a click on the middle of the text missed it.
///
/// parity: OPS-011
#[gtk::test]
fn a_slow_second_click_on_a_tiles_name_renames_it() {
    let fixture = Fixture::standard();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    let mut pointer = Pointer::connect();
    let interval = gtk::Settings::default()
        .map_or(400, |settings| settings.gtk_double_click_time())
        .unsigned_abs();
    for view in ["details", "large", "medium"] {
        test.activate("view", Some(view));
        select_names(&test, &["Notes 2.txt"]);
        let cell = cell_of(&test, "Notes 2.txt");
        let label = name_label(&cell, "Notes 2.txt");
        wait_for_frames(&test.window, 3);
        let (x, y) = text_middle(&label);
        let middle = point_in(&mut pointer, &label, x, y);

        click_at(&mut pointer, middle, false);
        wait_until(&format!("{view}: the rename in place"), || {
            is_renaming_in_place(&test)
        });

        let field = name_editor(&test);
        assert_eq!(field.text(), "Notes 2.txt", "{view}: the name to edit");
        pointer.tap_key(gdk::Key::Escape);
        wait_until(&format!("{view}: Escape ends it"), || {
            !is_renaming_in_place(&test)
        });
        // The next view's first click is not the second of a double-click.
        wait_for(Duration::from_millis(u64::from(interval) * 2));
    }
}

/// F2 on the selected item scrolled out of the view's sight scrolls it
/// back and renames it in place where the user sees it. GTK keeps rows
/// just outside the visible area alive, and the name field used to open
/// in such a row, out of sight, taking what the user typed. F2 is the
/// real key.
///
/// parity: OPS-010
#[gtk::test]
fn f2_on_an_item_scrolled_out_of_sight_scrolls_it_back_to_rename() {
    let fixture = Fixture::with_files(80);
    let mut pointer = Pointer::connect();
    let test = TestWindow::open(&fixture.uri());
    super::support::show_file_name_extensions(&test);
    select_names(&test, &["file 0000.txt"]);
    let view = test.window.folder_pane().view_widget();
    let scrolled = view
        .clone()
        .dynamic_cast::<gtk::Scrollable>()
        .expect("the view scrolls")
        .vadjustment()
        .expect("the view has a vertical adjustment");
    // Just far enough that the first row is out of sight while GTK keeps it.
    scrolled.set_value(200.0);
    wait_for_frames(&test.window, 5);
    test.window.folder_pane().focus_view();
    let inside = point_in(&mut pointer, &test.window, 40.0, 40.0);
    pointer.move_to(inside.0, inside.1);

    pointer.tap_key(gdk::Key::F2);
    let field = name_editor(&test);
    wait_for_frames(&test.window, 5);

    assert_eq!(field.text(), "file 0000.txt");
    let bounds = field.compute_bounds(&view).expect("the field is in the view");
    assert!(
        f64::from(bounds.y()) >= 0.0 && f64::from(bounds.y() + bounds.height()) <= f64::from(view.height()),
        "the field is in sight: {bounds:?} in a view {} high",
        view.height()
    );
    assert!(super::file_ops_support::dialog_over(&test).is_none(), "no dialog");
    pointer.tap_key(gdk::Key::Escape);
    wait_until("the rename to end", || !is_renaming_in_place(&test));
}
