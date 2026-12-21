// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview's filmstrip (#42): the row of the items ← and → go
//! through under the card's controls, its current tile, a click, a drag
//! and the wheel, its keys, Ctrl+B and the bar's toggle, a short card,
//! "only files with a preview", Ctrl+Home and Ctrl+End, Fill window's pill
//! with its pin, and Settings and Pure Windows mode. Every file is a
//! fictional one the test writes.

use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::{on_screen, press, press_with};
use super::preview_zoom::write_picture;
use crate::test_support::harness::{wait_for, wait_for_frames, wait_until, Fixture, TestWindow};
use crate::test_support::pointer::{Button, Pointer};
use crate::window::preview_controls::PreviewControls;

/// A folder of three pictures, a text, a subfolder and a ZIP, in a window
/// tall enough for the filmstrip, with Quick preview open on
/// "Beach 2.png".
fn strip_window(fixture: &Fixture) -> TestWindow {
    for name in ["Beach 1.png", "Beach 2.png", "Beach 3.png"] {
        write_picture(fixture, name, (640, 400));
    }
    std::fs::write(fixture.path("Packing list.txt"), "Synthetic test data\n").unwrap();
    std::fs::create_dir(fixture.path("Postcards")).unwrap();
    std::fs::write(fixture.path("Ferry tickets.zip"), b"PK\x05\x06").unwrap();
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1280, 960);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Beach 2.png")));
    wait_until("the filmstrip", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown)
    });
    test
}

/// The tile of the file `name`, as bound now.
fn tile_named(test: &TestWindow, name: &str) -> gtk::Overlay {
    test.window
        .quick_filmstrip()
        .and_then(|strip| {
            strip
                .tiles
                .into_iter()
                .find(|(_, tile)| tile.label.as_deref() == Some(name))
        })
        .map(|(_, tile)| tile.tile)
        .expect("the tile")
}

/// The name of the file the card shows.
fn shown(test: &TestWindow) -> String {
    test.window.quick_preview_name().unwrap_or_default()
}

/// The filmstrip's current tile, from 0.
fn current(test: &TestWindow) -> Option<u32> {
    test.window.quick_filmstrip().and_then(|strip| strip.current)
}

/// "n of m" in the bar.
fn place(test: &TestWindow) -> String {
    test.window
        .with_quick_preview_controls(PreviewControls::position_text)
        .unwrap_or_default()
}

/// The filmstrip shows every item under the card's controls, the one
/// shown ringed, each tile named by its file and described by its kind; a
/// folder and a file without a thumbnail show their icon, a picture its
/// thumbnail with its type icon. ← and → move the ring along.
///
/// parity: PROP-012
#[gtk::test]
fn the_filmstrip_shows_the_items_and_rings_the_one_shown() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    assert!(strip.docked, "docked in the card");
    assert_eq!(strip.count, 6, "every item");
    let at = test.position_of("Beach 2.png");
    assert_eq!(strip.current, Some(at), "the file shown is current");
    assert_eq!(place(&test), format!("{} of 6", at + 1));
    let tiles = strip.tiles;
    let tile_of = |name: &str| {
        tiles
            .iter()
            .find(|(_, tile)| tile.label.as_deref() == Some(name))
            .map_or_else(
                || panic!("a tile for {name}: {tiles:?}"),
                |(_, tile)| tile.clone(),
            )
    };
    let folder = tile_of("Postcards");
    assert_eq!(folder.description.as_deref(), Some("Folder"));
    assert!(
        !folder.thumbnail && !folder.badge && !folder.play,
        "a folder's icon alone"
    );
    assert!(
        tile_of("Beach 1.png")
            .description
            .is_some_and(|text| text.contains(" · ")),
        "a file's kind and size"
    );
    wait_until("a picture's thumbnail", || {
        test.window.quick_filmstrip().is_some_and(|strip| {
            strip
                .tiles
                .iter()
                .any(|(_, tile)| tile.label.as_deref() == Some("Beach 1.png") && tile.thumbnail && tile.badge)
        })
    });

    assert!(
        test.window.quick_filmstrip_described().starts_with("Items in "),
        "{}",
        test.window.quick_filmstrip_described()
    );

    assert!(press(&test, gdk::Key::Right));
    wait_until("the next file", || current(&test) == Some(at + 1));
    assert_eq!(place(&test), format!("{} of 6", at + 2));

    // With motion reduced the ring's tile comes to the middle at once.
    let _still = super::tab_dragging::AnimationsOff::new();
    assert!(press(&test, gdk::Key::Left));
    wait_until("back", || current(&test) == Some(at));
    for _ in 0..3 {
        wait_for_frames(&test.window, 1);
        assert!(
            !test.window.quick_filmstrip().is_some_and(|strip| strip.glides),
            "no glide"
        );
    }
}

/// Opened on several selected items, the filmstrip has those alone and
/// says so.
///
/// parity: PROP-012
#[gtk::test]
fn opened_on_a_selection_the_filmstrip_has_it_alone() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    assert!(press(&test, gdk::Key::Escape));
    test.select_named("Beach 1.png");
    test.window
        .folder_pane()
        .model()
        .selection()
        .select_item(test.position_of("Beach 3.png"), false);
    assert!(test.window.open_quick_preview(test.position_of("Beach 1.png")));
    wait_until("two items", || {
        test.window
            .quick_filmstrip()
            .is_some_and(|strip| strip.count == 2)
    });
    assert_eq!(test.window.quick_filmstrip_described(), "Selected items");
    assert!(press(&test, gdk::Key::Right));
    wait_until("the other selected file", || shown(&test) == "Beach 3.png");
}

/// A click on a tile shows its file; a press that moves more than 4 px,
/// sideways or not, drags the row and shows nothing new.
///
/// parity: PROP-012
#[gtk::test]
fn a_click_on_a_tile_shows_its_file_and_a_drag_does_not() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let mut pointer = Pointer::connect();
    wait_for_frames(&test.window, 3);
    let first = tile_named(&test, "Beach 1.png");
    let middle = on_screen(&mut pointer, &first, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1);
    pointer.press(Button::Primary);
    pointer.glide(middle, (middle.0 + 40, middle.1), 6);
    pointer.release(Button::Primary);
    wait_for_frames(&test.window, 3);
    assert_eq!(shown(&test), "Beach 2.png", "a drag shows nothing new");

    // Up and down count too: a press that slips 10 px is no click.
    let first = tile_named(&test, "Beach 1.png");
    let middle = on_screen(&mut pointer, &first, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1 - 5);
    wait_for(Duration::from_millis(50));
    pointer.press(Button::Primary);
    pointer.glide((middle.0, middle.1 - 5), (middle.0, middle.1 + 5), 5);
    pointer.release(Button::Primary);
    wait_for(Duration::from_millis(300));
    assert_eq!(shown(&test), "Beach 2.png", "a drag down shows nothing new");

    let first = tile_named(&test, "Beach 1.png");
    let middle = on_screen(&mut pointer, &first, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1);
    wait_for(Duration::from_millis(50));
    pointer.tap(Button::Primary);
    wait_until("the file clicked", || shown(&test) == "Beach 1.png");
    assert_eq!(current(&test), Some(test.position_of("Beach 1.png")));
}

/// With the keyboard in the filmstrip, ← and → move it between the tiles
/// without showing their files; Space shows the file of the tile it is
/// on, and Enter opens it and closes Quick preview (§9). Real keys.
///
/// parity: PROP-012
#[gtk::test]
fn the_strips_keys_move_between_tiles_space_shows_and_enter_opens() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let mut pointer = Pointer::connect();
    test.window.present();
    // The private display's keyboard follows the pointer.
    let (x, y) = on_screen(&mut pointer, &tile_named(&test, "Beach 2.png"), (0.5, 0.5));
    pointer.move_to(x, y);
    test.window.focus_quick_filmstrip();
    let on_tile = |name: &str| {
        let tile = tile_named(&test, name);
        gtk::prelude::GtkWindowExt::focus(&test.window).is_some_and(|focus| tile.is_ancestor(&focus))
    };
    wait_until("the keyboard on the current tile", || on_tile("Beach 2.png"));
    let at = test.position_of("Beach 2.png");

    pointer.tap_key(gdk::Key::Right);
    wait_until("the next tile", || on_tile("Beach 3.png"));
    wait_for(Duration::from_millis(200));
    assert_eq!(shown(&test), "Beach 2.png", "→ in the strip shows nothing new");
    assert_eq!(current(&test), Some(at));

    pointer.tap_key(gdk::Key::space);
    wait_until("Space shows it", || shown(&test) == "Beach 3.png");
    assert!(on_tile("Beach 3.png"), "the keyboard stays on its tile");

    // To the folder, then Enter opens it.
    let folder = test.position_of("Postcards");
    let here = test.position_of("Beach 3.png");
    let (key, steps) = if folder < here {
        (gdk::Key::Left, here - folder)
    } else {
        (gdk::Key::Right, folder - here)
    };
    for _ in 0..steps {
        pointer.tap_key(key);
    }
    wait_until("the folder's tile", || on_tile("Postcards"));
    assert_eq!(shown(&test), "Beach 3.png");
    pointer.tap_key(gdk::Key::Return);
    wait_until("closed", || !test.window.shows_quick_preview());
    wait_until("the folder opened", || {
        test.window.current_uri().as_deref() == Some(fixture.uri_of("Postcards").as_str())
    });
}

/// The tiles ask their thumbnails by the folder views' rules: with
/// Folder Options' "Always show icons, never thumbnails", a picture's
/// tile keeps its icon too (§5).
///
/// parity: PROP-012
#[gtk::test]
fn with_thumbnails_off_the_tiles_keep_their_icons() {
    let fixture = Fixture::empty();
    for name in ["Beach 1.png", "Beach 2.png", "Beach 3.png"] {
        write_picture(&fixture, name, (640, 400));
    }
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1280, 960);
    let mut options = test.context.settings_data().preferences.view_options;
    options.show_previews = false;
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        view_options: Some(options),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    wait_until("thumbnails off", || {
        !test.window.folder_pane().owners().previews().shown
    });
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Beach 2.png")));
    wait_until("the three tiles", || {
        test.window
            .quick_filmstrip()
            .is_some_and(|strip| strip.shown && strip.tiles.len() == 3)
    });
    // Longer than a tile waits before it asks for its thumbnail.
    wait_for(Duration::from_millis(800));
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    assert!(
        strip.tiles.iter().all(|(_, tile)| !tile.thumbnail),
        "icons only: {:?}",
        strip.tiles
    );
}

/// The plain wheel over the filmstrip scrolls it sideways and shows
/// nothing new (Gwenview #508393).
///
/// parity: PROP-012
#[gtk::test]
fn the_wheel_scrolls_the_strip_and_shows_nothing_new() {
    let fixture = Fixture::empty();
    for at in 1..=30 {
        std::fs::write(
            fixture.path(&format!("Note {at:02}.txt")),
            "Synthetic test data\n",
        )
        .unwrap();
    }
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1280, 960);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Note 01.txt")));
    wait_until("the filmstrip", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown)
    });
    let mut pointer = Pointer::connect();
    let (x, y) = on_screen(&mut pointer, &tile_named(&test, "Note 03.txt"), (0.5, 0.5));
    pointer.move_to(x, y);
    wait_for(Duration::from_millis(50));
    let scrolled = || test.window.quick_filmstrip().map_or(0.0, |strip| strip.scrolled);
    let before = scrolled();
    pointer.tap(Button::WheelDown);
    pointer.tap(Button::WheelDown);
    wait_until("the row scrolled", || scrolled() > before);
    wait_for(Duration::from_millis(200));
    assert_eq!(shown(&test), "Note 01.txt", "the file shown stays");
}

/// Ctrl+B and the title bar's toggle hide and show the filmstrip, and save the
/// choice; Ctrl+Home and Ctrl+End go to the first and the last item.
///
/// parity: PROP-012
#[gtk::test]
fn ctrl_b_hides_the_filmstrip_and_ctrl_home_and_end_go_to_the_ends() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let saved = |test: &TestWindow| test.context.settings_data().preferences.quick_preview_filmstrip;
    assert!(press_with(&test, gdk::Key::b, gdk::ModifierType::CONTROL_MASK));
    wait_until("hidden", || {
        test.window.quick_filmstrip().is_some_and(|strip| !strip.shown)
    });
    wait_until("saved", || !saved(&test));
    let toggle = test.window.quick_preview_strip_toggle().expect("the toggle");
    assert!(!toggle.is_active());
    assert_eq!(toggle.tooltip_text().as_deref(), Some("Show filmstrip (Ctrl+B)"));
    toggle.set_active(true);
    wait_until("shown again", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown)
    });
    wait_until("saved again", || saved(&test));

    assert!(press_with(&test, gdk::Key::End, gdk::ModifierType::CONTROL_MASK));
    wait_until("the last item", || current(&test) == Some(5));
    assert!(press_with(&test, gdk::Key::Home, gdk::ModifierType::CONTROL_MASK));
    wait_until("the first item", || current(&test) == Some(0));
}

/// The filmstrip's toggle sits in the title bar between "only files with
/// a preview" and Details, in the card and in Fill window, pressed while
/// the strip shows; with a single file neither shows (owner, 2026-12-21).
///
/// parity: PROP-012
#[gtk::test]
fn the_filmstrips_toggle_is_in_the_title_bar() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let toggle = test.window.quick_preview_strip_toggle().expect("the toggle");
    let filter = test.window.quick_preview_only_previewable().expect("the filter");
    for context in ["the card", "Fill window"] {
        assert!(toggle.is_mapped() && toggle.is_active(), "{context}");
        assert_eq!(
            toggle.prev_sibling().as_ref(),
            Some(filter.upcast_ref()),
            "{context}"
        );
        assert!(toggle.has_css_class("quick-preview-icon-button"), "{context}");
        assert!(press_with(&test, gdk::Key::f, gdk::ModifierType::empty()));
        wait_for(Duration::from_millis(300));
    }

    let single = Fixture::empty();
    single.write("Alone.txt");
    let test = TestWindow::open(&single.uri());
    assert!(test.window.open_quick_preview(0));
    wait_for(Duration::from_millis(300));
    for toggle in [
        test.window.quick_preview_strip_toggle(),
        test.window.quick_preview_only_previewable(),
    ] {
        assert!(!toggle.expect("the toggle").is_visible(), "one file");
    }
}

/// In a card shorter than 560 px the filmstrip folds away and its toggle,
/// off, says it needs a taller window.
///
/// parity: PROP-012
#[gtk::test]
fn a_short_card_folds_the_filmstrip_and_its_toggle_says_why() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    test.window.set_default_size(1280, 560);
    wait_until("folded", || {
        test.window.quick_filmstrip().is_some_and(|strip| !strip.shown)
    });
    let toggle = test.window.quick_preview_strip_toggle().expect("the toggle");
    assert!(!toggle.is_sensitive());
    assert_eq!(
        toggle.tooltip_text().as_deref(),
        Some("Show filmstrip (needs a taller window)")
    );
    test.window.set_default_size(1280, 960);
    wait_until("back", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown)
    });
    assert!(toggle.is_sensitive());
}

/// With "only files with a preview", ← → the filmstrip and "n of m" skip
/// the folder and the ZIP; the title bar's filter says so and turns it
/// off again.
///
/// parity: PROP-012
#[gtk::test]
fn only_files_with_a_preview_skips_folders_and_archives() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let filter = test.window.quick_preview_only_previewable().expect("the filter");
    assert!(
        filter.is_visible() && !filter.is_active(),
        "off, with several files"
    );
    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        quick_preview_only_previewable: Some(true),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    wait_until("four files", || {
        test.window
            .quick_filmstrip()
            .is_some_and(|strip| strip.count == 4)
    });
    assert!(filter.is_active());
    let labels: Vec<String> = test
        .window
        .quick_filmstrip()
        .expect("the filmstrip")
        .tiles
        .into_iter()
        .filter_map(|(_, tile)| tile.label)
        .collect();
    assert!(
        !labels
            .iter()
            .any(|name| name == "Postcards" || name == "Ferry tickets.zip"),
        "{labels:?}"
    );
    assert!(place(&test).ends_with(" of 4"), "{}", place(&test));
    assert_eq!(shown(&test), "Beach 2.png", "the file shown stays");

    filter.set_active(false);
    wait_until("every item", || {
        test.window
            .quick_filmstrip()
            .is_some_and(|strip| strip.count == 6)
    });
    assert!(place(&test).ends_with(" of 6"));
    wait_until("saved", || {
        !test
            .context
            .settings_data()
            .preferences
            .quick_preview_only_previewable
    });
}

/// In Fill window the filmstrip floats as a pill over the preview with its
/// own pin; it shows once the pointer has rested in its band and fades
/// after it leaves, unless pinned.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_filmstrip_floats_with_its_pin() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    assert!(press(&test, gdk::Key::f));
    wait_for_frames(&test.window, 4);
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    assert!(strip.shown && !strip.docked, "a pill over the preview");
    let pin = strip.pin.clone();
    assert!(pin.is_visible() && strip.place.is_some(), "placed, with its pin");
    assert_eq!(pin.tooltip_text().as_deref(), Some("Keep the filmstrip shown"));
    let layer = test.window.quick_preview_layer().expect("the layer");
    // Away from every band it fades.
    test.window
        .quick_pointer_moved(f64::from(layer.width()) / 2.0, f64::from(layer.height()) / 2.0);
    wait_until("faded", || strip.root.has_css_class("idle"));
    // Rested over the pill, it shows.
    let bounds = strip.root.compute_bounds(&layer).expect("placed");
    let (x, y) = (
        f64::from(bounds.x() + bounds.width() / 2.0),
        f64::from(bounds.y() + bounds.height() / 2.0),
    );
    test.window.quick_pointer_moved(x, y);
    wait_until("shown", || !strip.root.has_css_class("idle"));
    pin.set_active(true);
    test.window
        .quick_pointer_moved(f64::from(layer.width()) / 2.0, f64::from(layer.height()) / 2.0);
    wait_for(Duration::from_millis(3500));
    assert!(!strip.root.has_css_class("idle"), "pinned, it stays");
    assert_eq!(pin.tooltip_text().as_deref(), Some("Let the filmstrip hide"));
}

/// Off in Settings, as Pure Windows mode turns it, the card has no
/// filmstrip and the filter does not show.
///
/// parity: PROP-012
#[gtk::test]
fn without_the_setting_there_is_no_filmstrip() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    // Pure Windows mode turns both off.
    test.change_preferences(&ox_core::settings::turn_on(
        &test.context.settings_data().preferences,
    ));
    wait_until("no filmstrip", || {
        test.window.quick_filmstrip().is_some_and(|strip| !strip.shown)
    });
    let toggle = test.window.quick_preview_strip_toggle().expect("the toggle");
    assert!(!toggle.is_active());
    assert!(
        !test
            .context
            .settings_data()
            .preferences
            .quick_preview_only_previewable
    );
}
