// SPDX-License-Identifier: AGPL-3.0-only
//! Settings › Files & folders › "Show the item under the pointer in the
//! Details and Preview panes" (PROP-010): the delay before the panes
//! describe the item the pointer rests on, which the panes' own menu
//! turns off and on again.

use ox_core::settings::PaneHoverDelay;

use super::{choices_of, SettingsTest};
use crate::test_support::harness::wait_until;

const TITLE: &str = "Show the item under the pointer in the Details and Preview panes";

/// The row starts at the default, saves the delay chosen, and shows the
/// panes' menu turning it off and back on with that delay.
///
/// parity: PROP-010
#[gtk::test]
fn the_hover_row_saves_the_delay_and_follows_the_panes_menu() {
    let settings = SettingsTest::open();
    let row = settings.row(TITLE);
    assert_eq!(choices_of(&row).chosen_label(), "After 250 ms (default)");

    choices_of(&row).choose_labelled("After 1 second");
    wait_until("one second saved", || {
        settings.saved_preferences().pane_hover_delay == PaneHoverDelay::Ms1000
    });

    // The pane's menu item "Show the item under the pointer".
    settings
        .test
        .activate("details-pane-option", Some("follow-hover"));
    wait_until("the row to show Off", || choices_of(&row).chosen_label() == "Off");
    assert_eq!(settings.saved_preferences().pane_hover_delay, PaneHoverDelay::Off);
    settings
        .test
        .activate("details-pane-option", Some("follow-hover"));
    wait_until("the row to show the last delay again", || {
        choices_of(&row).chosen_label() == "After 1 second"
    });
    assert_eq!(
        settings.saved_preferences().pane_hover_delay,
        PaneHoverDelay::Ms1000
    );
}
