// SPDX-License-Identifier: AGPL-3.0-only
//! What Quick preview's card keeps as its own controls left it (#43): Fill
//! window's pins, how a document's pages lie and how wide a table's columns
//! are.

use serde::Serialize;
use serde_json::Value;

/// The card's pins, page layout and table columns, for every window and after a restart
/// (owner, 2026-12-20). Stored as `quickPreviewOptions`, only once changed.
/// Part of the owner's exception for Quick preview, which Windows lacks,
/// so no line of `WINDOWS_SETTINGS`.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a toggle of the card with a state of its own"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickPreviewOptions {
    /// Fill window keeps the controls shown.
    pub controls_pinned: bool,
    /// Fill window keeps the title bar shown, as at first.
    pub title_bar_pinned: bool,
    /// Fill window keeps the filmstrip shown.
    pub filmstrip_pinned: bool,
    /// A document's pages lie two side by side.
    pub two_pages: bool,
    /// A document's pages are fitted to their height, not their width.
    pub fit_page: bool,
    /// A table's columns share the window's width, cut short, rather than
    /// each being as wide as its contents.
    pub table_fits_window: bool,
}

impl Default for QuickPreviewOptions {
    fn default() -> Self {
        Self {
            controls_pinned: false,
            title_bar_pinned: true,
            filmstrip_pinned: false,
            two_pages: false,
            fit_page: false,
            table_fits_window: false,
        }
    }
}

impl QuickPreviewOptions {
    /// Whether these are the options of a new installation.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The options stored in `value`; a missing or mistyped option keeps
    /// its default, and `None` when `value` is not an object.
    pub fn from_json(value: &Value) -> Option<Self> {
        let values = value.as_object()?;
        let defaults = Self::default();
        let flag = |key: &str, default: bool| values.get(key).and_then(Value::as_bool).unwrap_or(default);
        Some(Self {
            controls_pinned: flag("controlsPinned", defaults.controls_pinned),
            title_bar_pinned: flag("titleBarPinned", defaults.title_bar_pinned),
            filmstrip_pinned: flag("filmstripPinned", defaults.filmstrip_pinned),
            two_pages: flag("twoPages", defaults.two_pages),
            fit_page: flag("fitPage", defaults.fit_page),
            table_fits_window: flag("tableFitsWindow", defaults.table_fits_window),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::settings::{turn_on, Preferences, PreferencesUpdate};

    /// The options are stored only once changed, read back as stored, and
    /// a mistyped one keeps its default; Pure Windows mode leaves them.
    #[test]
    fn quick_preview_options_are_stored_once_changed_and_stay_in_pure_windows_mode() {
        let mut preferences = Preferences::default();
        let stored = serde_json::to_value(&preferences).expect("serialises");
        assert!(stored.get("quickPreviewOptions").is_none(), "{stored}");

        let options = QuickPreviewOptions {
            controls_pinned: true,
            title_bar_pinned: false,
            filmstrip_pinned: true,
            two_pages: true,
            fit_page: true,
            table_fits_window: true,
        };
        preferences.apply(&PreferencesUpdate {
            quick_preview_options: Some(options),
            ..PreferencesUpdate::default()
        });
        let stored = serde_json::to_value(&preferences).expect("serialises");
        let mut read = Preferences::default();
        read.apply(&PreferencesUpdate::from_json(&stored).expect("an object"));
        assert_eq!(read.quick_preview_options, options);
        read.apply(&turn_on(&read));
        assert_eq!(read.quick_preview_options, options, "part of the card kept there");

        assert_eq!(
            QuickPreviewOptions::from_json(&json!({"titleBarPinned": "no", "twoPages": true})),
            Some(QuickPreviewOptions {
                two_pages: true,
                ..QuickPreviewOptions::default()
            })
        );
        assert_eq!(QuickPreviewOptions::from_json(&json!([])), None);
    }
}
