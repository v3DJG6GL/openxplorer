// SPDX-License-Identifier: AGPL-3.0-only
//! Quick preview's filmstrip (#42): the row of the items ← and → go
//! through under the card's controls, its current tile, a click, a drag
//! and the wheel, its keys, Ctrl+B and the bar's toggle, a short card,
//! "only files with a preview", Ctrl+Home and Ctrl+End, Fill window's pill
//! with its pin, and Settings and Pure Windows mode. Every file is a
//! fictional one the test writes.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk;
use gtk::prelude::*;

use super::enlarged_preview::{on_screen, press, press_with};
use super::icons::{pixel_rows, try_painted};
use super::narrow_windows::resize;
use super::preview_zoom::write_picture;
use crate::test_support::harness::{
    capture_in_both_themes, wait_for, wait_for_frames, wait_until, Fixture, TestWindow,
};
use crate::test_support::pointer::{screen_point, Button, Pointer};
use crate::window::preview_controls::PreviewControls;
use crate::window::widget_tree::descendants;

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

    // Caps Lock is no key held.
    pointer.tap_key(gdk::Key::Caps_Lock);
    pointer.tap_key(gdk::Key::space);
    pointer.tap_key(gdk::Key::Caps_Lock);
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

/// The plain wheel over the filmstrip goes through the files as ← and →
/// do, a notch down to the next one and up to the one before, stopping at
/// the ends; with Ctrl or Shift held it scrolls the row instead, showing
/// nothing new and zooming nothing; in the card and in Fill window
/// (owner, 2026-12-22, #80).
///
/// parity: PROP-012
#[gtk::test]
fn the_wheel_over_the_strip_steps_and_ctrl_scrolls_it() {
    let fixture = Fixture::empty();
    for at in 1..=30 {
        write_picture(&fixture, &format!("Beach {at:02}.png"), (64, 40));
    }
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1280, 960);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Beach 01.png")));
    wait_until("the filmstrip", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown)
    });
    let zoom = test.window.quick_preview_zoom().expect("the zoom");
    let scrolled = || test.window.quick_filmstrip().map_or(0.0, |strip| strip.scrolled);
    let mut pointer = Pointer::connect();
    for context in ["the card", "Fill window"] {
        let strip = test.window.quick_filmstrip().expect("the filmstrip");
        if context == "Fill window" {
            assert!(press(&test, gdk::Key::f));
            wait_until("the card fills the window", || {
                test.window
                    .quick_preview_layer()
                    .is_some_and(|layer| !layer.glides())
            });
            let layer = test.window.quick_preview_layer().expect("the layer");
            let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
            pointer.move_to(middle.0, middle.1);
            let rest = on_screen(&mut pointer, &strip.root, (0.5, 0.5));
            pointer.glide(middle, rest, 6);
            wait_until("the pill under the pointer", || !strip.root.has_css_class("idle"));
        } else {
            let (x, y) = on_screen(&mut pointer, &strip.root, (0.5, 0.5));
            pointer.move_to(x, y);
        }
        wait_for(Duration::from_millis(50));
        let first = shown(&test);
        pointer.tap(Button::WheelDown);
        pointer.tap(Button::WheelDown);
        wait_until(&format!("{context}: two files on"), || shown(&test) != first);
        wait_for(Duration::from_millis(300));
        let after = |name: &str, by: i32| {
            let at: i32 = name[6..8].parse().expect("a number");
            format!("Beach {:02}.png", at + by)
        };
        assert_eq!(shown(&test), after(&first, 2), "{context}: a file a notch");
        pointer.tap(Button::WheelUp);
        wait_until(&format!("{context}: one back"), || {
            shown(&test) == after(&first, 1)
        });
        wait_until(&format!("{context}: the strip follows"), || {
            current(&test) == Some(test.position_of(&shown(&test)))
        });

        let level = zoom.level();
        for key in [gdk::Key::Control_L, gdk::Key::Shift_L] {
            let before = scrolled();
            let on = shown(&test);
            pointer.hold_key(key);
            pointer.tap(Button::WheelDown);
            pointer.tap(Button::WheelDown);
            pointer.let_go_key(key);
            wait_until(&format!("{context}: {key:?} scrolls the row"), || {
                scrolled() > before
            });
            wait_for(Duration::from_millis(200));
            assert_eq!(shown(&test), on, "{context}: {key:?} shows nothing new");
            assert!(
                (zoom.level() - level).abs() < 0.001,
                "{context}: {key:?} zooms nothing"
            );
        }
    }

    // At the first file the wheel up goes nowhere.
    assert!(press_with(&test, gdk::Key::Home, gdk::ModifierType::CONTROL_MASK));
    wait_until("the first file", || shown(&test) == "Beach 01.png");
    pointer.tap(Button::WheelUp);
    wait_for(Duration::from_millis(300));
    assert_eq!(shown(&test), "Beach 01.png", "stops at the first");
}

/// Thirty pictures in a row wider than the card, Quick preview open on the
/// fifteenth, in the card or filling the window with the pill pinned, its
/// tile in the middle.
fn long_strip(fixture: &Fixture, fills: bool) -> TestWindow {
    for at in 1..=30 {
        write_picture(fixture, &format!("Beach {at:02}.png"), (64, 40));
    }
    let test = TestWindow::open(&fixture.uri());
    test.window.set_default_size(1280, 960);
    wait_for_frames(&test.window, 3);
    assert!(test.window.open_quick_preview(test.position_of("Beach 15.png")));
    wait_until("the filmstrip", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown)
    });
    if fills {
        assert!(press(&test, gdk::Key::f));
        wait_until("the card fills the window", || {
            test.window
                .quick_preview_layer()
                .is_some_and(|layer| !layer.glides())
        });
        test.window
            .quick_filmstrip()
            .expect("the filmstrip")
            .pin
            .set_active(true);
    }
    wait_until("the tile in the middle", || is_centred(&test, "Beach 15.png"));
    test
}

/// Where the tile of the file `name` starts and ends across the row, and
/// the row's width.
fn tile_ends(test: &TestWindow, name: &str) -> (f32, f32, f32) {
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let bounds = tile_named(test, name)
        .compute_bounds(&strip.root)
        .expect("the tile's place");
    #[expect(clippy::cast_precision_loss, reason = "a width on a screen")]
    let width = strip.root.width() as f32;
    (bounds.x(), bounds.x() + bounds.width(), width)
}

/// Whether the tile of `name` rests in the row's middle.
fn is_centred(test: &TestWindow, name: &str) -> bool {
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let has_it = strip
        .tiles
        .iter()
        .any(|(_, tile)| tile.label.as_deref() == Some(name) && tile.tile.is_mapped());
    has_it && !strip.glides && {
        let (start, end, width) = tile_ends(test, name);
        (f32::midpoint(start, end) - width / 2.0).abs() < 1.5
    }
}

/// How far the row is scrolled.
fn scrolled(test: &TestWindow) -> f64 {
    test.window.quick_filmstrip().map_or(0.0, |strip| strip.scrolled)
}

/// Moves the pointer from the row up over the preview.
fn leave_strip(test: &TestWindow, pointer: &mut Pointer) {
    let layer = test.window.quick_preview_layer().expect("the layer");
    let above = on_screen(pointer, &layer, (0.5, 0.4));
    pointer.move_to(above.0, above.1);
}

/// A click on a tile leaves the row where it is, also one on a tile cut
/// off at the row's end, so that a second click lands on the same tile;
/// the tile comes to the middle once the pointer has left the row, and
/// only if another file shows by then. In the card and in Fill window
/// (owner, 2026-12-22). Real pointer.
///
/// parity: PROP-012
#[gtk::test]
fn the_strip_stays_under_the_pointer_and_centres_once_it_left() {
    for fills in [false, true] {
        let fixture = Fixture::empty();
        let test = long_strip(&fixture, fills);
        let mut pointer = Pointer::connect();

        // Only passing over it changes nothing.
        let before = scrolled(&test);
        let (x, y) = on_screen(&mut pointer, &tile_named(&test, "Beach 17.png"), (0.5, 0.5));
        pointer.move_to(x, y);
        wait_for(Duration::from_millis(100));
        leave_strip(&test, &mut pointer);
        wait_for(Duration::from_millis(400));
        assert!(
            (scrolled(&test) - before).abs() < 0.5,
            "fills {fills}: nothing clicked"
        );

        // The last tile that starts in the row is cut off at its end.
        let cut = (15..=30)
            .map(|at| format!("Beach {at:02}.png"))
            .take_while(|name| {
                // One past the row is bound, but not laid out.
                let (start, end, width) = tile_ends(&test, name);
                end > start && start < width - 8.0
            })
            .last()
            .expect("a tile at the end");
        let (start, end, width) = tile_ends(&test, &cut);
        assert!(
            end > width,
            "fills {fills}: {cut} is cut off: {start} to {end} of {width}"
        );
        let on = on_screen(
            &mut pointer,
            &tile_named(&test, &cut),
            (f64::from((width - start) / 2.0 / (end - start)), 0.5),
        );
        pointer.move_to(on.0, on.1);
        let picture = |step: &str| {
            let place = if fills { "fill" } else { "card" };
            capture_in_both_themes(&test.window, &format!("strip-{place}-{step}"));
        };
        picture("1-before-the-click");
        pointer.tap(Button::Primary);
        wait_until("the file clicked", || shown(&test) == cut);
        for _ in 0..12 {
            wait_for(Duration::from_millis(40));
            assert!(
                (scrolled(&test) - before).abs() < 0.5,
                "fills {fills}: the row moved under the pointer: {before} to {}",
                scrolled(&test)
            );
        }
        assert_eq!(current(&test), Some(test.position_of(&cut)), "the ring moved");
        pointer.tap(Button::Primary);
        wait_for(Duration::from_millis(400));
        assert_eq!(shown(&test), cut, "fills {fills}: a second click, the same file");
        picture("2-after-the-click");

        // Each place the row is at on its way.
        let places = Rc::new(RefCell::new(Vec::new()));
        let passed = Rc::clone(&places);
        let strip = test.window.quick_filmstrip().expect("the filmstrip");
        let row = descendants::<gtk::ListView>(&strip.root)[0]
            .hadjustment()
            .expect("the row scrolls");
        row.connect_value_changed(move |row| passed.borrow_mut().push(row.value()));
        leave_strip(&test, &mut pointer);
        wait_until(&format!("fills {fills}: {cut} toward the middle"), || {
            // The last tiles come as near it as the row goes.
            let strip = test.window.quick_filmstrip().expect("the filmstrip");
            !strip.glides && strip.scrolled > before + 100.0
        });
        let reached = scrolled(&test);
        assert!(
            places
                .borrow()
                .iter()
                .any(|place| (before + 5.0..reached - 5.0).contains(place)),
            "fills {fills}: it glides there: {:?}",
            places.borrow()
        );
        picture("3-the-pointer-left");
    }
}

/// With the pointer on the row, the wheel and ← → scroll it only as far
/// as the tile shown needs to be in view, clear of the fade; once the
/// pointer has left, it comes to the middle, at once with reduced motion.
/// Real pointer (owner, 2026-12-22).
///
/// parity: PROP-012
#[gtk::test]
fn the_wheel_and_the_arrows_only_reveal_under_the_pointer() {
    let fixture = Fixture::empty();
    let test = long_strip(&fixture, true);
    let mut pointer = Pointer::connect();
    let (x, y) = on_screen(&mut pointer, &tile_named(&test, "Beach 15.png"), (0.5, 0.5));
    pointer.move_to(x, y);
    wait_for(Duration::from_millis(50));
    let before = scrolled(&test);
    pointer.tap(Button::WheelDown);
    wait_until("the wheel's next file", || shown(&test) == "Beach 16.png");
    assert!(press(&test, gdk::Key::Right));
    wait_until("the key's next file", || shown(&test) == "Beach 17.png");
    wait_for(Duration::from_millis(400));
    assert!((scrolled(&test) - before).abs() < 0.5, "in view already");

    // On to the end of the row: it scrolls a little, never to the middle.
    for at in 18..=25 {
        let name = format!("Beach {at}.png");
        pointer.tap(Button::WheelDown);
        wait_until(&name, || shown(&test) == name);
        wait_for(Duration::from_millis(300));
        let (start, end, width) = tile_ends(&test, &name);
        assert!(
            start >= 23.0 && end <= width - 23.0,
            "{name} in view: {start} to {end} of {width}"
        );
    }
    let (_, end, width) = tile_ends(&test, "Beach 25.png");
    assert!(
        (end - (width - 30.0)).abs() < 1.5,
        "as far as needed: {end} of {width}"
    );

    let _still = super::tab_dragging::AnimationsOff::new();
    assert!(press(&test, gdk::Key::Left));
    wait_until("one back", || shown(&test) == "Beach 24.png");
    for _ in 0..5 {
        assert!(press(&test, gdk::Key::Left));
    }
    wait_until("Beach 19", || shown(&test) == "Beach 19.png");
    leave_strip(&test, &mut pointer);
    for _ in 0..5 {
        wait_for_frames(&test.window, 1);
        assert!(
            !test.window.quick_filmstrip().is_some_and(|strip| strip.glides),
            "no glide with reduced motion"
        );
    }
    wait_until("in the middle", || is_centred(&test, "Beach 19.png"));
}

/// While there are more tiles than fit, the row's scroll bar shows where in
/// it one is; dragged or clicked it scrolls the row and shows nothing new,
/// and only a file shown meanwhile comes to the middle once the pointer has
/// left; the wheel over it steps. With every tile in view there is none. In
/// the card and in Fill window. Real pointer (owner, 2026-12-22).
///
/// parity: PROP-012
#[gtk::test]
fn the_strips_scroll_bar_shows_where_one_is() {
    for fills in [false, true] {
        let fixture = Fixture::empty();
        let test = long_strip(&fixture, fills);
        let mut pointer = Pointer::connect();
        let strip = || test.window.quick_filmstrip().expect("the filmstrip");
        let bar = strip().bar;
        let picture = |step: &str| {
            let place = if fills { "fill" } else { "card" };
            capture_in_both_themes(&test.window, &format!("bar-{place}-{step}"));
        };
        wait_until("the scroll bar", || bar.is_mapped());
        wait_until("8 px taller", || strip().root.height() == 80);
        assert!(!bar.is_focusable(), "no Tab stop");
        let on = |test: &TestWindow| (shown(test), current(test));
        let first = on(&test);

        // Its handle dragged to the start, past the row's own end.
        let row = bar.adjustment();
        let handle = (row.value() + row.page_size() / 2.0) / row.upper();
        let held = on_screen(&mut pointer, &bar, (handle, 0.7));
        let start = on_screen(&mut pointer, &bar, (0.0, 0.7));
        pointer.move_to(held.0, held.1);
        pointer.press(Button::Primary);
        pointer.glide(held, start, 8);
        wait_until("at the start", || scrolled(&test) < 0.5);
        pointer.glide(start, (start.0, start.1 - 200), 4);
        pointer.release(Button::Primary);
        wait_for(Duration::from_millis(500));
        assert_eq!(on(&test), first, "fills {fills}: nothing new");
        assert!(scrolled(&test) < 0.5, "fills {fills}: it stays there");
        picture("at-the-start");

        // A click at its other end goes there.
        let end = on_screen(&mut pointer, &bar, (0.995, 0.7));
        pointer.move_to(end.0, end.1);
        pointer.tap(Button::Primary);
        wait_until("at the end", || {
            scrolled(&test) > row.upper() - row.page_size() - 60.0
        });
        assert_eq!(on(&test), first, "fills {fills}: nothing new");

        // The wheel over it steps, as over the tiles; then it settles.
        pointer.tap(Button::WheelDown);
        wait_until("the next file", || shown(&test) == "Beach 16.png");
        wait_for(Duration::from_millis(400));
        assert!(
            !is_centred(&test, "Beach 16.png"),
            "the pointer on the bar holds it"
        );
        leave_strip(&test, &mut pointer);
        wait_until("in the middle", || is_centred(&test, "Beach 16.png"));
        picture("in-the-middle");
        assert!(press_with(&test, gdk::Key::End, gdk::ModifierType::CONTROL_MASK));
        wait_until("the last file", || {
            shown(&test) == "Beach 30.png" && !strip().glides
        });
        wait_for(Duration::from_millis(400));
        assert!((row.value() + row.page_size() - row.upper()).abs() < 1.0);
        picture("at-the-end");

        // Held, the bar keeps the row, also off it with a file shown before
        // that is to come to the middle; let go, it comes.
        let handle = (row.value() + row.page_size() / 2.0) / row.upper();
        let held = on_screen(&mut pointer, &bar, (handle, 0.7));
        pointer.move_to(held.0, held.1);
        pointer.tap(Button::WheelUp);
        wait_until("the file before", || shown(&test) == "Beach 29.png");
        wait_for(Duration::from_millis(300));
        pointer.press(Button::Primary);
        pointer.glide(held, start, 8);
        pointer.glide(start, (start.0, start.1 - 200), 4);
        wait_for(Duration::from_millis(400));
        assert!(scrolled(&test) < 0.5, "fills {fills}: held at the start");
        pointer.release(Button::Primary);
        wait_until("the file shown", || scrolled(&test) > 300.0);
    }

    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    wait_for(Duration::from_millis(200));
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    assert!(!strip.bar.is_visible(), "every tile is in view");
    assert_eq!(strip.root.height(), 72);
    capture_in_both_themes(&test.window, "bar-card-all-fit");
    assert!(press(&test, gdk::Key::f));
    wait_for(Duration::from_millis(500));
    assert!(!strip.bar.is_visible(), "nor in the pill");
    capture_in_both_themes(&test.window, "bar-fill-all-fit");
}

/// The row hidden under the pointer (Ctrl+B) keeps nothing of it: shown
/// again, and with Quick preview closed and opened there again, the file
/// shown is in the middle. A drag that ends outside the row leaves the
/// tile clicked before it to come to the middle. Real pointer.
///
/// parity: PROP-012
#[gtk::test]
fn a_strip_hidden_under_the_pointer_comes_back_centred() {
    let fixture = Fixture::empty();
    let test = long_strip(&fixture, false);
    let mut pointer = Pointer::connect();
    let click = |pointer: &mut Pointer, name: &str| {
        let (x, y) = on_screen(pointer, &tile_named(&test, name), (0.5, 0.5));
        pointer.move_to(x, y);
        wait_for(Duration::from_millis(50));
        pointer.tap(Button::Primary);
        wait_until(name, || shown(&test) == name);
        wait_for(Duration::from_millis(300));
        assert!(!is_centred(&test, name), "{name} stays under the pointer");
        (x, y)
    };
    let strip_shows = |shows: bool| {
        assert!(press_with(&test, gdk::Key::b, gdk::ModifierType::CONTROL_MASK));
        wait_until("the filmstrip follows", || {
            test.window
                .quick_filmstrip()
                .is_some_and(|strip| strip.shown == shows)
        });
    };
    click(&mut pointer, "Beach 19.png");
    strip_shows(false);
    leave_strip(&test, &mut pointer);
    strip_shows(true);
    wait_until("the tile clicked in the middle", || {
        is_centred(&test, "Beach 19.png")
    });

    // Hidden, the pointer staying, another file shown meanwhile.
    click(&mut pointer, "Beach 16.png");
    strip_shows(false);
    assert!(press(&test, gdk::Key::Left));
    wait_until("the file before", || shown(&test) == "Beach 15.png");
    strip_shows(true);
    wait_until("the one shown in the middle", || {
        is_centred(&test, "Beach 15.png")
    });

    // Closed and opened again with the pointer where the row comes.
    click(&mut pointer, "Beach 17.png");
    assert!(press(&test, gdk::Key::Escape));
    wait_until("closed", || !test.window.shows_quick_preview());
    wait_for(Duration::from_millis(200));
    assert!(test.window.open_quick_preview(test.position_of("Beach 14.png")));
    wait_until("opened in the middle", || {
        test.window.quick_filmstrip().is_some_and(|strip| strip.shown) && is_centred(&test, "Beach 14.png")
    });

    // A drag out of the row: it settles as the button is let go.
    let from = click(&mut pointer, "Beach 18.png");
    let dragged = (from.0 + 60, from.1);
    pointer.press(Button::Primary);
    pointer.glide(from, dragged, 6);
    pointer.glide(dragged, (dragged.0, dragged.1 - 200), 6);
    wait_for(Duration::from_millis(300));
    assert!(!is_centred(&test, "Beach 18.png"), "the drag holds the row");
    pointer.release(Button::Primary);
    wait_until("in the middle after the drag", || {
        is_centred(&test, "Beach 18.png")
    });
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

/// A window on a folder of `count` pictures, with Quick preview filling it,
/// on the picture at `shown`.
fn filled_window(fixture: &Fixture, count: usize, shown: usize) -> TestWindow {
    for index in 0..count {
        write_picture(fixture, &format!("Beach {index:03}.png"), (64, 40));
    }
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 1280);
    let name = format!("Beach {shown:03}.png");
    assert!(test.window.open_quick_preview(test.position_of(&name)));
    // Its row settles in the card first, wider than the pill.
    wait_for_frames(&test.window, 6);
    assert!(press(&test, gdk::Key::f));
    wait_until("the card fills the window", || {
        test.window
            .quick_preview_layer()
            .is_some_and(|layer| !layer.glides())
    });
    wait_for_frames(&test.window, 6);
    test
}

/// Checks Fill window's pill: `wanted` wide, or as wide as the window
/// allows, centred, the pin on its top-right corner, its tiles in it and
/// the current one whole, in the middle.
fn assert_pill(test: &TestWindow, wanted: i32, context: &str) {
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let layer = test.window.quick_preview_layer().expect("the layer");
    let (x, y, width, _) = strip.place.expect("placed");
    let wanted = wanted.min(960).min(layer.width() - 24);
    assert_eq!(width, wanted, "{context}: its width");
    assert_eq!(
        strip.root.width() + 2,
        width,
        "{context}: drawn as wide, in its border"
    );
    assert_eq!(x, (layer.width() - width) / 2, "{context}: centred");
    let corner = (f64::from(x + width - 16), f64::from(y - 4));
    wait_until(&format!("{context}: the pin on its corner"), || {
        let pin = strip.pin.compute_bounds(&layer).expect("the pin");
        (f64::from(pin.x()), f64::from(pin.y())) == corner
    });
    let inside = |tile: &gtk::Overlay| {
        tile.is_mapped()
            && tile.compute_bounds(&strip.root).is_some_and(|bounds| {
                bounds.x() >= 0.0 && f64::from(bounds.x() + bounds.width()) <= f64::from(strip.root.width())
            })
    };
    let whole: Vec<u32> = strip
        .tiles
        .iter()
        .filter(|(_, tile)| inside(&tile.tile))
        .map(|(position, _)| *position)
        .collect();
    let least = usize::try_from(width / 60).unwrap_or_default().saturating_sub(1);
    assert!(whole.len() >= least, "{context}: its tiles show: {whole:?}");
    assert!(
        strip.current.is_some_and(|current| whole.contains(&current)),
        "{context}: the current tile, {:?}, among {whole:?}",
        strip.current
    );
    // In the middle, unless the row ends before that.
    let row = descendants::<gtk::ScrolledWindow>(&strip.root)[0].hadjustment();
    let most = row.upper() - row.page_size();
    if row.value() > 1.0 && row.value() < most - 1.0 {
        let tile = strip
            .tiles
            .iter()
            .find(|(position, _)| Some(*position) == strip.current);
        let bounds = tile
            .and_then(|(_, tile)| tile.tile.compute_bounds(&strip.root))
            .expect("the tile");
        let middle = f64::from(bounds.x() + bounds.width() / 2.0);
        let off = middle - f64::from(strip.root.width()) / 2.0;
        assert!(off.abs() < 2.0, "{context}: {off} px off the middle");
    }
}

/// Fill window's pill is as wide as its tiles, up to 960 px and the window
/// less its edges, with 2, 5 and 184 files, and as the window is resized;
/// a real pointer resting anywhere in it, also at its ends, shows it.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_pill_is_as_wide_as_its_tiles_and_shows_under_a_resting_pointer() {
    // A tile and its gap, and the row's own padding and the border.
    let tiles = |count: i32| count * 60 + 12 + 2;
    for (count, shown, wanted) in [
        (2, 1, tiles(2)),
        (5, 2, tiles(5)),
        (184, 6, tiles(184)),
        (184, 90, tiles(184)),
    ] {
        let context = format!("{count} files, on {shown}");
        let fixture = Fixture::empty();
        let test = filled_window(&fixture, count, shown);
        assert_pill(&test, wanted, &context);
        let layer = test.window.quick_preview_layer().expect("the layer");
        let strip = test.window.quick_filmstrip().expect("the filmstrip");
        let mut pointer = Pointer::connect();
        let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
        for along in [0.02, 0.5, 0.98] {
            pointer.move_to(middle.0, middle.1);
            wait_until("faded", || strip.root.has_css_class("idle"));
            let rest = on_screen(&mut pointer, &strip.root, (along, 0.5));
            pointer.glide(middle, rest, 6);
            wait_until("shown under the pointer at rest", || {
                !strip.root.has_css_class("idle")
            });
            assert!(!strip.pin.has_css_class("idle"), "{context}: with its pin");
        }
    }
}

/// The pill follows the window's width, the files it goes through and its
/// toggle: narrower, its current tile stays in view.
///
/// parity: PROP-012
#[gtk::test]
fn fill_windows_pill_follows_the_window_the_files_and_its_toggle() {
    let fixture = Fixture::empty();
    for index in 0..30 {
        std::fs::write(fixture.path(&format!("Zipped {index:03}.zip")), b"PK\x05\x06").unwrap();
    }
    let test = filled_window(&fixture, 5, 4);
    let tiles = |count: i32| count * 60 + 12 + 2;
    assert_pill(&test, tiles(35), "every file");

    resize(&test, 820);
    wait_for_frames(&test.window, 6);
    assert_pill(&test, tiles(35), "in a narrower window");

    test.change_preferences(&ox_core::settings::PreferencesUpdate {
        quick_preview_only_previewable: Some(true),
        ..ox_core::settings::PreferencesUpdate::default()
    });
    wait_until("the pictures alone", || {
        test.window
            .quick_filmstrip()
            .is_some_and(|strip| strip.count == 5)
    });
    wait_for_frames(&test.window, 6);
    assert_pill(&test, tiles(5), "only files with a preview");
    assert!(press(&test, gdk::Key::Right));
    wait_for(Duration::from_millis(400));
    assert_pill(&test, tiles(5), "after a step");

    for shown in [false, true] {
        assert!(press_with(&test, gdk::Key::b, gdk::ModifierType::CONTROL_MASK));
        wait_until("the toggle", || {
            test.window
                .quick_filmstrip()
                .is_some_and(|strip| strip.shown == shown)
        });
    }
    wait_for_frames(&test.window, 6);
    assert_pill(&test, tiles(5), "turned on again in Fill window");
}

/// A WAV recording of `seconds` of silence: 8 kHz, one 8-bit channel.
pub(super) fn silence(seconds: u32) -> Vec<u8> {
    let length = 8000 * seconds;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + length).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000_u32.to_le_bytes());
    wav.extend(8000_u32.to_le_bytes());
    wav.extend(b"\x01\0\x08\0data");
    wav.extend(length.to_le_bytes());
    wav.resize(wav.len() + length as usize, 0x80);
    wav
}

/// A window on a picture, a text, a PDF, a video and a song, one of each
/// kind Quick preview shows its own way.
pub(super) fn kinds_window(fixture: &Fixture) -> TestWindow {
    write_picture(fixture, "A Harbor.png", (640, 400));
    let lines = "Synthetic test data\n".repeat(200);
    std::fs::write(fixture.path("B Notes.txt"), lines).unwrap();
    let colours = [(200, 40, 40), (40, 200, 40), (40, 40, 200)];
    crate::test_support::pdfs::write(&fixture.path("C Report.pdf"), &colours);
    super::preview_player::write_clip(&fixture.path("D Ferry.ogv"), 30);
    std::fs::write(fixture.path("E Song.wav"), silence(30)).unwrap();
    write_picture(fixture, "F Pier.png", (640, 400));
    let test = TestWindow::open(&fixture.uri());
    resize(&test, 1280);
    super::support::show_file_name_extensions(&test);
    test
}

/// The ways to step to another file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Arrow,
    AltArrow,
    Button,
    Tile,
    CtrlEnd,
}

/// Space closes the card after stepping to any kind of file, in any way,
/// in the card and in Fill window, with the real keyboard and pointer: no
/// button or tile merely clicked keeps it (#59).
///
/// parity: PROP-012
#[gtk::test]
fn space_closes_after_every_way_of_stepping() {
    let _pdfs = crate::thumbnails::documents::UsedPdfSandbox::new();
    let fixture = Fixture::empty();
    let test = kinds_window(&fixture);
    let names = test.names();
    let mut pointer = Pointer::connect();
    // Over the window, which then has the private display's keyboard.
    let middle = on_screen(&mut pointer, &test.window, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1);
    let mut stays = Vec::new();
    for fills in [false, true] {
        for way in [
            Step::Arrow,
            Step::AltArrow,
            Step::Button,
            Step::Tile,
            Step::CtrlEnd,
        ] {
            for from in 0..names.len() - 1 {
                let to = if way == Step::CtrlEnd {
                    names.len() - 1
                } else {
                    from + 1
                };
                let context = format!("{way:?} to {}, Fill window: {fills}", names[to]);
                assert!(test.window.open_quick_preview(test.position_of(&names[from])));
                let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
                fill.set_active(fills);
                let layer = test.window.quick_preview_layer().expect("the layer");
                wait_until("laid out", || !layer.glides());
                wait_for(Duration::from_millis(100));
                match way {
                    Step::Arrow => pointer.tap_key(gdk::Key::Right),
                    Step::AltArrow | Step::CtrlEnd => {
                        let (held, key) = if way == Step::AltArrow {
                            (gdk::Key::Alt_L, gdk::Key::Right)
                        } else {
                            (gdk::Key::Control_L, gdk::Key::End)
                        };
                        pointer.hold_key(held);
                        pointer.tap_key(key);
                        pointer.let_go_key(held);
                    }
                    Step::Button | Step::Tile => {
                        let target: gtk::Widget = if way == Step::Tile {
                            tile_named(&test, &names[to]).upcast()
                        } else {
                            let (_, next) = test
                                .window
                                .with_quick_preview_controls(PreviewControls::step_buttons)
                                .expect("the controls");
                            next.upcast()
                        };
                        // Again from there: the floating bar may settle
                        // once the pointer is in its band.
                        let at = on_screen(&mut pointer, &target, (0.5, 0.5));
                        pointer.move_to(at.0, at.1);
                        wait_for(Duration::from_millis(400));
                        let middle = (f64::from(target.width()) / 2.0, f64::from(target.height()) / 2.0);
                        let at = screen_point(&mut pointer, &target, middle, at);
                        pointer.move_to(at.0, at.1);
                        wait_for(Duration::from_millis(50));
                        pointer.tap(Button::Primary);
                    }
                }
                wait_until(&context, || shown(&test) == names[to]);
                wait_for(Duration::from_millis(100));
                pointer.tap_key(gdk::Key::space);
                wait_for(Duration::from_millis(50));
                if test.window.shows_quick_preview() {
                    let focus = GtkWindowExt::focus(&test.window);
                    stays.push(format!("{context}: {:?}", focus.map(|focus| focus.type_())));
                    test.window.close_quick_preview();
                }
            }
        }
    }
    assert!(stays.is_empty(), "Space left it open:\n{}", stays.join("\n"));
}

/// Space on a tile reached with the keyboard shows its file, and a second
/// Space, on the file shown, closes the card.
///
/// parity: PROP-012
#[gtk::test]
fn space_on_the_file_shown_closes_from_the_filmstrip_too() {
    let fixture = Fixture::empty();
    let test = strip_window(&fixture);
    let before = shown(&test);
    test.window.focus_quick_filmstrip();
    let mut keyboard = Pointer::connect();
    let layer = test.window.quick_preview_layer().expect("the layer");
    let middle = on_screen(&mut keyboard, &layer, (0.5, 0.4));
    keyboard.move_to(middle.0, middle.1);
    keyboard.tap_key(gdk::Key::Right);
    wait_for(Duration::from_millis(100));
    assert_eq!(shown(&test), before, "→ moves between the tiles alone");
    keyboard.tap_key(gdk::Key::space);
    wait_until("the tile's file", || shown(&test) != before);
    wait_for(Duration::from_millis(100));
    keyboard.tap_key(gdk::Key::space);
    wait_until("the card to close", || !test.window.shows_quick_preview());
}

/// No border is drawn round the content as Quick preview opens with Space
/// and steps with the real keyboard; it shows once Tab brings the keyboard
/// to the content, and goes with the next step.
///
/// parity: PROP-012
#[gtk::test]
fn only_tab_draws_the_border_round_the_content() {
    let _pdfs = crate::thumbnails::documents::UsedPdfSandbox::new();
    let fixture = Fixture::empty();
    let test = kinds_window(&fixture);
    let names = test.names();
    let mut pointer = Pointer::connect();
    let middle = on_screen(&mut pointer, &test.window, (0.5, 0.5));
    pointer.move_to(middle.0, middle.1);
    // The border as painted, along the content's top.
    let drawn = || {
        wait_for_frames(&test.window, 2);
        let body = test.window.quick_preview_body().expect("the body");
        let texture = std::cell::RefCell::new(None);
        wait_until("the content drawn", || {
            texture.replace(try_painted(&body));
            texture.borrow().is_some()
        });
        let rows = pixel_rows(&texture.take().expect("drawn"));
        let accent = [0xc0, 0x67, 0x00, 0xff];
        [2, 3, 5]
            .iter()
            .all(|part| rows[1][rows[1].len() / part] == accent)
    };
    let ring = |context: &str| {
        assert!(!drawn(), "a border drawn: {context}");
        assert!(!test.window.quick_preview_ring(), "a border: {context}");
    };
    for fills in [false, true] {
        super::quick_preview::focus_item(&test, 0);
        pointer.tap_key(gdk::Key::space);
        wait_until("Space to open it", || test.window.shows_quick_preview());
        let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
        if fill.is_active() != fills {
            pointer.tap_key(gdk::Key::f);
        }
        ring("opened");
        for name in &names[1..] {
            pointer.tap_key(gdk::Key::Right);
            wait_until(name, || shown(&test) == *name);
            ring(name);
        }
        pointer.hold_key(gdk::Key::Shift_L);
        for _ in 0..40 {
            pointer.tap_key(gdk::Key::Tab);
            if test.window.quick_preview_ring() {
                break;
            }
        }
        pointer.let_go_key(gdk::Key::Shift_L);
        assert!(test.window.quick_preview_ring(), "Tab shows it: {fills}");
        assert!(drawn(), "Tab draws it: {fills}");
        pointer.tap_key(gdk::Key::Left);
        ring("stepped after Tab");
        pointer.tap_key(gdk::Key::Escape);
        wait_until("closed", || !test.window.shows_quick_preview());
    }
}

/// Fill window opens with its three bars, pinned or not, both as it is
/// switched on and as Quick preview opens in it; those not pinned fade 3
/// seconds later, but not the one the real pointer rests on, unmoved.
///
/// parity: PROP-012
#[gtk::test]
fn fill_window_opens_with_its_bars_shown() {
    let fixture = Fixture::empty();
    let test = kinds_window(&fixture);
    let mut pointer = Pointer::connect();
    let middle = on_screen(&mut pointer, &test.window, (0.5, 0.45));
    pointer.move_to(middle.0, middle.1);
    assert!(test.window.open_quick_preview(1));
    wait_for_frames(&test.window, 6);
    let (header, _, title_pin) = test.window.quick_preview_chrome().expect("the chrome");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    let strip = test.window.quick_filmstrip().expect("the filmstrip").root;
    let bars: [&gtk::Widget; 3] = [header.upcast_ref(), bar.upcast_ref(), &strip.clone().upcast()];
    let shown = || bars.map(|bar| !bar.has_css_class("idle"));

    let watch = |context: &str| {
        wait_for_frames(&test.window, 6);
        assert_eq!(shown(), [true; 3], "{context}: all at first");
        wait_for(Duration::from_millis(2000));
        assert_eq!(shown(), [true; 3], "{context}: for 3 seconds");
        wait_until("they fade", || !shown()[1]);
        wait_for(Duration::from_millis(100));
    };
    pointer.tap_key(gdk::Key::f);
    watch("switched on");
    assert_eq!(shown(), [true, false, false], "the title bar is pinned");
    title_pin.set_active(false);
    pointer.tap_key(gdk::Key::Escape);
    wait_until("closed", || !test.window.shows_quick_preview());

    assert!(test.window.open_quick_preview(2));
    watch("opened in it");
    assert_eq!(shown(), [false; 3], "none is pinned");
    let on_strip = on_screen(&mut pointer, &strip, (0.4, 0.5));
    pointer.tap_key(gdk::Key::Escape);
    wait_until("closed", || !test.window.shows_quick_preview());

    pointer.move_to(on_strip.0, on_strip.1);
    wait_for(Duration::from_millis(100));
    assert!(test.window.open_quick_preview(1));
    wait_for(Duration::from_millis(4000));
    assert_eq!(shown(), [false, false, true], "the pointer is on the filmstrip");
}

/// In Fill window the Details strip ends 12 px above the pinned pill over
/// the controls, and keeps that place as the pill glides down to the
/// hidden controls' place, rather than growing after it (#66).
///
/// parity: PROP-012
#[gtk::test]
fn the_details_strip_keeps_its_place_as_the_pinned_pill_glides_down() {
    let fixture = Fixture::empty();
    let test = filled_window(&fixture, 40, 20);
    let mut pointer = Pointer::connect();
    let layer = test.window.quick_preview_layer().expect("the layer");
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let (_, controls_pin, _) = test.window.quick_preview_chrome().expect("the chrome");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    let bounds = |widget: &gtk::Widget| widget.compute_bounds(&layer).expect("placed");
    let middle = on_screen(&mut pointer, &layer, (0.4, 0.4));
    pointer.move_to(middle.0, middle.1);
    assert!(press(&test, gdk::Key::i));
    let (_, details) = test.window.quick_preview_strip().expect("the Details strip");
    strip.pin.set_active(true);
    controls_pin.set_active(true);
    let pill = || bounds(strip.root.upcast_ref());
    let over_controls = || (bounds(bar.upcast_ref()).y() - pill().y() - pill().height() - 8.0).abs() < 0.5;
    wait_until("the pill over the controls", over_controls);
    // The strip slides in.
    wait_for(Duration::from_millis(600));
    let place = bounds(details.upcast_ref());
    assert!(
        (place.y() + place.height() - (pill().y() - 12.0)).abs() < 0.5,
        "12 above the pill: {place:?}, the pill at {}",
        pill().y()
    );
    controls_pin.set_active(false);
    wait_until("the pill at the controls' place", || {
        bar.has_css_class("idle")
            && (f64::from(layer.height()) - f64::from(pill().y() + pill().height()) - 12.0).abs() < 0.5
    });
    wait_for_frames(&test.window, 3);
    assert_eq!(bounds(details.upcast_ref()), place, "the strip keeps its place");
}

/// Pinned while the controls are not, Fill window's pill sits at the hidden
/// controls' place, 12 px from the bottom, and glides above them as they
/// show and back as they hide, its pin with it; it never moves from under
/// the real pointer (#66).
///
/// parity: PROP-012
#[gtk::test]
fn a_pinned_pill_takes_the_hidden_controls_place() {
    let fixture = Fixture::empty();
    let test = filled_window(&fixture, 40, 20);
    let mut pointer = Pointer::connect();
    let layer = test.window.quick_preview_layer().expect("the layer");
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let (_, controls_pin, _) = test.window.quick_preview_chrome().expect("the chrome");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    let bounds = |widget: &gtk::Widget| widget.compute_bounds(&layer).expect("placed");
    let top = || bounds(strip.root.upcast_ref()).y();
    let from_bottom = || {
        let pill = bounds(strip.root.upcast_ref());
        f64::from(layer.height()) - f64::from(pill.y() + pill.height())
    };
    let bar_shows = || !bar.has_css_class("idle");
    let is_low = || (from_bottom() - 12.0).abs() < 0.5;
    let is_high = || {
        let pill = bounds(strip.root.upcast_ref());
        (bounds(bar.upcast_ref()).y() - pill.y() - pill.height() - 8.0).abs() < 0.5
    };
    let goes = |what: &str, low: bool| {
        wait_until(what, || {
            bar_shows() != low && if low { is_low() } else { is_high() }
        });
        assert!(
            (bounds(strip.pin.upcast_ref()).y() - top() + 4.0).abs() < 0.5,
            "{what}: its pin"
        );
        assert!(!strip.root.has_css_class("idle"), "{what}: it shows");
    };
    let stays = |what: &str, millis: u64, low: bool| {
        wait_for(Duration::from_millis(millis));
        assert!(
            bar_shows() != low && if low { is_low() } else { is_high() },
            "{what}"
        );
    };

    // It starts above the controls and glides down as they fade.
    let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
    pointer.move_to(middle.0, middle.1);
    strip.pin.set_active(true);
    wait_for_frames(&test.window, 3);
    goes("first above the controls", false);
    let high = top();
    let between = std::cell::Cell::new(false);
    wait_until("down", || {
        between.set(between.get() || (top() > high + 1.0 && from_bottom() > 13.0));
        is_low()
    });
    assert!(between.get(), "it glides");
    goes("at the controls' place", true);

    // On it, come from above, no controls show; a tile's click and the
    // arrows step without moving it.
    let on_pill = on_screen(&mut pointer, &strip.root, (0.45, 0.5));
    pointer.glide((on_pill.0, on_pill.1 - 200), on_pill, 20);
    stays("the pointer on it", 600, true);
    let before = shown(&test);
    pointer.tap(Button::Primary);
    wait_until("the tile's file", || shown(&test) != before);
    stays("clicked", 500, true);
    for (at, key) in [(on_pill, gdk::Key::Right), (middle, gdk::Key::Left)] {
        pointer.move_to(at.0, at.1);
        let before = shown(&test);
        pointer.tap_key(key);
        wait_until("a step", || shown(&test) != before);
        stays("stepped", 400, true);
    }

    // The edge below it brings the controls; on the pill above them they
    // stay, and fade 3 seconds after the pointer leaves both.
    pointer.move_to(on_pill.0, on_pill.1);
    let edge = on_screen(&mut pointer, &layer, (0.45, 0.995));
    pointer.glide(on_pill, edge, 6);
    goes("up from the bottom edge", false);
    let on_high = on_screen(&mut pointer, &strip.root, (0.45, 0.5));
    pointer.glide(edge, on_high, 12);
    stays("the pointer on it above the controls", 3600, false);
    pointer.move_to(middle.0, middle.1);
    stays("just after it left", 2000, false);
    goes("down again", true);
    // Beside it too.
    let side = on_screen(&mut pointer, &layer, (0.03, 0.97));
    pointer.move_to(side.0, side.1);
    goes("up from beside it", false);
    pointer.move_to(middle.0, middle.1);
    goes("down after that", true);
    // And the keyboard in them.
    let in_bar = || GtkWindowExt::focus(&test.window).is_some_and(|focus| focus.is_ancestor(&bar));
    for _ in 0..30 {
        if in_bar() {
            break;
        }
        pointer.tap_key(gdk::Key::Tab);
        wait_for(Duration::from_millis(30));
    }
    assert!(in_bar(), "Tab reaches the controls");
    goes("up for the keyboard", false);
    test.window.quick_preview_body().expect("the body").grab_focus();
    goes("down without it", true);

    // The window's size.
    resize(&test, 1000);
    goes("in a narrower window", true);
    let pill = bounds(strip.root.upcast_ref());
    let off = pill.x() + pill.width() / 2.0 - bounds(layer.upcast_ref()).width() / 2.0;
    assert!(off.abs() <= 1.0, "in the middle: {off}");

    // Each pin.
    controls_pin.set_active(true);
    goes("up over pinned controls", false);
    controls_pin.set_active(false);
    goes("down as they are let go", true);
    let pin = on_screen(&mut pointer, &strip.pin, (0.5, 0.5));
    pointer.move_to(pin.0, pin.1);
    wait_for(Duration::from_millis(400));
    pointer.tap(Button::Primary);
    wait_until("unpinned", || !strip.pin.is_active());
    stays("let go under the pointer", 600, true);
    let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
    pointer.move_to(middle.0, middle.1);
    wait_until("it fades", || strip.root.has_css_class("idle") && is_high());
    let on_pill = on_screen(&mut pointer, &strip.root, (0.45, 0.2));
    pointer.move_to(on_pill.0, on_pill.1);
    wait_until("its hover place, above", || !strip.root.has_css_class("idle"));
    assert!(is_high());
    let pin = on_screen(&mut pointer, &strip.pin, (0.5, 0.5));
    pointer.glide(on_pill, pin, 10);
    pointer.tap(Button::Primary);
    wait_until("pinned", || strip.pin.is_active());
    wait_for(Duration::from_millis(500));
    assert!(is_high(), "not from under the pointer");
    pointer.move_to(middle.0, middle.1);
    goes("down once the pointer left", true);
}

/// The frames `test`'s window draws in a second at rest.
fn frames_in_a_second(test: &TestWindow) -> u32 {
    let clock = test.window.frame_clock().expect("the window is drawn");
    let frames = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = std::rc::Rc::clone(&frames);
    let handler = clock.connect_after_paint(move |_| count.set(count.get() + 1));
    wait_for(Duration::from_secs(1));
    clock.disconnect(handler);
    frames.get()
}

/// A pinned pill that goes while it glides, switched off with Ctrl+B or in
/// a window too short for it, stops: the window is not drawn on and on.
///
/// parity: PROP-012
#[gtk::test]
fn a_pill_switched_off_as_it_glides_draws_no_more() {
    let fixture = Fixture::empty();
    let test = filled_window(&fixture, 40, 20);
    let mut pointer = Pointer::connect();
    let layer = test.window.quick_preview_layer().expect("the layer");
    let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
    let edge = on_screen(&mut pointer, &layer, (0.03, 0.97));
    let strip = || test.window.quick_filmstrip().expect("the filmstrip");
    pointer.move_to(middle.0, middle.1);
    strip().pin.set_active(true);
    let mut drawn = Vec::new();
    for way in ["Ctrl+B", "a short window"] {
        wait_until("at the bottom", || {
            let (_, y, _, height) = strip().place.expect("placed");
            y + height + 12 == layer.height() && !test.window.quick_filmstrip_glides()
        });
        pointer.move_to(edge.0, edge.1);
        wait_until("on its way", || test.window.quick_filmstrip_glides());
        if way == "Ctrl+B" {
            assert!(press_with(&test, gdk::Key::b, gdk::ModifierType::CONTROL_MASK));
        } else {
            test.window.set_default_size(1280, 460);
        }
        wait_until("gone", || !strip().shown);
        pointer.move_to(middle.0, middle.1);
        // The controls fade first.
        wait_for(Duration::from_millis(4500));
        drawn.push((
            way,
            test.window.quick_filmstrip_glides(),
            frames_in_a_second(&test),
        ));
        if way == "Ctrl+B" {
            assert!(press_with(&test, gdk::Key::b, gdk::ModifierType::CONTROL_MASK));
            wait_until("back", || strip().shown);
        }
    }
    assert!(
        drawn.iter().all(|(_, moves, frames)| !moves && *frames < 10),
        "{drawn:?}"
    );
}

/// The pill stays under the pointer as a click on a tile goes from a
/// picture to a video, whose controls are taller, or back: a second click
/// is on the pill too, not on the position below. It takes its place above
/// the controls once the pointer leaves it.
///
/// parity: PROP-012
#[gtk::test]
fn the_pill_stays_under_the_pointer_between_kinds() {
    let fixture = Fixture::empty();
    let test = kinds_window(&fixture);
    let mut pointer = Pointer::connect();
    let mut moved = Vec::new();
    for pinned in [true, false] {
        for (from, to) in [(0, 3), (3, 0)] {
            assert!(test.window.open_quick_preview(from));
            let (_, _, _, fill) = test.window.quick_preview_header().expect("the header");
            fill.set_active(true);
            let layer = test.window.quick_preview_layer().expect("the layer");
            let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
            pointer.move_to(middle.0, middle.1);
            wait_for(Duration::from_millis(800));
            let strip = test.window.quick_filmstrip().expect("the filmstrip");
            strip.pin.set_active(pinned);
            wait_for(Duration::from_millis(300));
            let tile = strip.tiles.iter().find(|(index, _)| *index == to);
            let tile = tile.expect("its tile").1.tile.clone();
            let at = on_screen(&mut pointer, &tile, (0.5, 0.5));
            pointer.glide((at.0, at.1 - 100), at, 10);
            wait_for(Duration::from_millis(600));
            let top = || strip.root.compute_bounds(&layer).expect("placed").y();
            let before = top();
            pointer.tap(Button::Primary);
            wait_for(Duration::from_millis(900));
            assert_eq!(current(&test), Some(to));
            moved.push((pinned, from, top() - before));
            pointer.move_to(middle.0, middle.1);
            wait_until("above the controls", || {
                let place = test.window.quick_controls_place().expect("placed");
                let height = strip.root.height() + 2;
                (f64::from(top()) - f64::from(place.1 - 8 - height)).abs() < 2.0
                    || strip.root.has_css_class("idle")
            });
            test.window.close_quick_preview();
            wait_for(Duration::from_millis(300));
        }
    }
    assert!(moved.iter().all(|(_, _, by)| by.abs() < 0.5), "{moved:?}");
}

/// An unpinned pill at the hidden controls' place fades there, without
/// gliding up; it shows above them the next time.
///
/// parity: PROP-012
#[gtk::test]
fn an_unpinned_pill_fades_where_it_is() {
    let fixture = Fixture::empty();
    let test = filled_window(&fixture, 40, 20);
    let mut pointer = Pointer::connect();
    let layer = test.window.quick_preview_layer().expect("the layer");
    let strip = test.window.quick_filmstrip().expect("the filmstrip");
    let from_bottom = || {
        let pill = strip.root.compute_bounds(&layer).expect("placed");
        f64::from(layer.height()) - f64::from(pill.y() + pill.height())
    };
    let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
    pointer.move_to(middle.0, middle.1);
    strip.pin.set_active(true);
    wait_until("at the bottom", || (from_bottom() - 12.0).abs() < 0.5);
    let pin = on_screen(&mut pointer, &strip.pin, (0.5, 0.5));
    pointer.move_to(pin.0, pin.1);
    wait_for(Duration::from_millis(500));
    pointer.tap(Button::Primary);
    wait_until("unpinned", || !strip.pin.is_active());
    pointer.move_to(middle.0, middle.1);
    wait_until("it fades", || strip.root.has_css_class("idle"));
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(200) {
        assert!((from_bottom() - 12.0).abs() < 0.5, "{} up", from_bottom());
        wait_for(Duration::from_millis(16));
    }
    wait_until("its place above, unseen", || from_bottom() > 60.0);
    assert!(strip.root.has_css_class("idle"));
}

/// The pointer passing over a hidden bar's band as the controls' 3 seconds
/// end has not rested there: the bar stays hidden until it has.
///
/// parity: PROP-012
#[gtk::test]
fn a_bar_waits_for_the_pointer_to_rest_as_the_controls_fade() {
    let fixture = Fixture::empty();
    let test = filled_window(&fixture, 40, 20);
    let mut pointer = Pointer::connect();
    let layer = test.window.quick_preview_layer().expect("the layer");
    let (header, _, title_pin) = test.window.quick_preview_chrome().expect("the chrome");
    let bar = test
        .window
        .with_quick_preview_controls(|controls| controls.widget().clone())
        .expect("the bar");
    title_pin.set_active(false);
    let middle = on_screen(&mut pointer, &layer, (0.5, 0.4));
    let top = on_screen(&mut pointer, &layer, (0.5, 0.03));
    let bottom = on_screen(&mut pointer, &layer, (0.03, 0.97));
    pointer.move_to(middle.0, middle.1);
    wait_until("all hidden", || {
        header.has_css_class("idle") && bar.has_css_class("idle")
    });
    pointer.move_to(bottom.0, bottom.1);
    wait_until("the controls", || !bar.has_css_class("idle"));
    pointer.move_to(middle.0, middle.1);
    wait_for(Duration::from_millis(2850));
    pointer.move_to(top.0, top.1);
    let arrived = std::time::Instant::now();
    wait_until("the controls fade", || bar.has_css_class("idle"));
    let faded = arrived.elapsed();
    if faded < Duration::from_millis(250) {
        assert!(header.has_css_class("idle"), "after {faded:?} at the top");
    }
    wait_until("rested", || !header.has_css_class("idle"));
}
