// SPDX-License-Identifier: AGPL-3.0-only
//! Every page of Settings at the widths a window takes: no title is cut
//! short, a chevron or a single switch stays at the right of its title,
//! and no page is wider than its window.

use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::super::group::SettingsGroup;
use super::super::pages::{Category, SettingsView, Subpage};
use super::super::row::SettingRow;
use super::SettingsTest;
use crate::test_support::harness::{descendants, wait_for, wait_until};

/// The narrowest window, a narrow one, and either side of where the page
/// changes its layout.
const WIDTHS: [i32; 5] = [670, 760, 960, 961, 1200];

/// Wide enough for more than a page of the greatest width.
const WIDE: i32 = 1260;

/// Whether `control` stays beside its title at every width.
fn is_small(control: &gtk::Widget) -> bool {
    control.is::<gtk::Switch>() || control.has_css_class("page-chevron")
}

/// parity: SET-019
#[gtk::test]
fn no_settings_title_is_cut_and_small_controls_stay_beside_it() {
    let settings = SettingsTest::open();
    settings.test.start_search_cache();
    settings.test.index_folder(&settings.fixture.uri());
    let categories = Category::ALL.into_iter().map(SettingsView::Category);
    let subpages = Subpage::ALL.into_iter().map(SettingsView::Subpage);
    let views: Vec<SettingsView> = categories.chain(subpages).collect();
    let window = &settings.test.window;
    let mut problems = Vec::new();
    for width in WIDTHS {
        // The window's frame takes 8 pixels.
        window.set_default_size(width + 8, 800);
        wait_until("the window's width", || window.width() == width);
        for view in &views {
            settings.page.show_view(*view);
            // A few frames, for the page shown to be laid out.
            wait_for(Duration::from_millis(80));
            let pages = &settings.page.imp().pages;
            let shown = pages.visible_child().expect("a page shows");
            let name = view.as_str();
            for group in descendants::<SettingsGroup>(&shown)
                .into_iter()
                .filter(WidgetExt::is_mapped)
            {
                let bounds = group.compute_bounds(window).expect("in the window");
                let right = bounds.x() + bounds.width();
                // The page keeps a margin at its right.
                #[expect(clippy::cast_precision_loss, reason = "a window's width")]
                if right > (width - 8) as f32 {
                    problems.push(format!("{width} {name}: ends at {right}"));
                }
            }
            for row in descendants::<SettingRow>(&shown)
                .into_iter()
                .filter(WidgetExt::is_mapped)
            {
                let title = row.title_label();
                if title.layout().is_ellipsized() {
                    problems.push(format!("{width} {name}: {:?} is cut", title.text()));
                }
                let controls = row.controls();
                let shown_controls: Vec<_> = controls.iter().filter(|control| control.is_mapped()).collect();
                if shown_controls.is_empty() || !shown_controls.iter().all(|control| is_small(control)) {
                    continue;
                }
                let bounds = |widget: &gtk::Widget| widget.compute_bounds(&row).expect("in the row");
                let title_right = {
                    let bounds = bounds(title.upcast_ref());
                    bounds.x() + bounds.width()
                };
                if bounds(shown_controls[0]).x() < title_right {
                    problems.push(format!(
                        "{width} {name}: {:?} has its control under it",
                        title.text()
                    ));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Search results in a window wider than a page: each page's part is as
/// tall as its rows take at the page's own width, so its last card shows
/// whole.
///
/// parity: SET-019
#[gtk::test]
fn search_results_in_a_wide_window_show_their_last_card_whole() {
    let settings = SettingsTest::open();
    let window = &settings.test.window;
    window.set_default_size(WIDE + 8, 800);
    wait_until("the window's width", || window.width() == WIDE);
    settings.page.imp().search_entry.set_text("menu");
    wait_for(Duration::from_millis(80));
    let sections = settings.shown_sections();
    assert!(sections.len() > 1, "several pages have matches");
    for section in sections {
        // The section's own margins count in what it asks for, not here.
        let rows = section.first_child().expect("a page has its column");
        let needed = rows.measure(gtk::Orientation::Vertical, rows.width()).1;
        assert!(
            rows.height() >= needed,
            "{} of {needed} px at {} wide",
            rows.height(),
            rows.width()
        );
    }
}
