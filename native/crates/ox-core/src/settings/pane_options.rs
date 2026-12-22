// SPDX-License-Identifier: AGPL-3.0-only
//! The details pane's own options (PROP-010, PROP-011), as the context
//! menu of Dolphin's Information panel offers them: which fields it
//! shows, whether dates are condensed, and whether audio and video start
//! by themselves; and how long the pointer rests on an item before the
//! Details and Preview panes describe it ([`PaneHoverDelay`]).

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

/// How long the pointer rests on an item before the Details and Preview
/// panes describe it instead of the selection
/// (`preferences.paneHoverDelay`, PROP-010), as Dolphin's Information
/// panel waits before it shows the item under the pointer. Windows 11's
/// panes follow only the selection: [`PaneHoverDelay::Off`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
pub enum PaneHoverDelay {
    /// The panes follow only the selection, as Windows' do.
    #[serde(rename = "off")]
    Off,
    /// A quarter of a second, the owner's default.
    #[default]
    #[serde(rename = "250")]
    Ms250,
    /// Half a second.
    #[serde(rename = "500")]
    Ms500,
    /// One second.
    #[serde(rename = "1000")]
    Ms1000,
}

impl PaneHoverDelay {
    /// Every choice, in display order.
    pub const ALL: [PaneHoverDelay; 4] = [
        PaneHoverDelay::Off,
        PaneHoverDelay::Ms250,
        PaneHoverDelay::Ms500,
        PaneHoverDelay::Ms1000,
    ];

    /// The value stored in `settings.json`.
    pub const fn as_str(self) -> &'static str {
        match self {
            PaneHoverDelay::Off => "off",
            PaneHoverDelay::Ms250 => "250",
            PaneHoverDelay::Ms500 => "500",
            PaneHoverDelay::Ms1000 => "1000",
        }
    }

    /// The choice stored as `key`, or `None` for anything else.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.as_str() == key)
    }

    /// How long the pointer rests on an item before the panes describe
    /// it; `None` when they never do.
    pub const fn duration(self) -> Option<Duration> {
        match self {
            PaneHoverDelay::Off => None,
            PaneHoverDelay::Ms250 => Some(Duration::from_millis(250)),
            PaneHoverDelay::Ms500 => Some(Duration::from_millis(500)),
            PaneHoverDelay::Ms1000 => Some(Duration::from_millis(1000)),
        }
    }

    /// Whether this is the default, which is not stored.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde passes the field by reference"
    )]
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The delay for the preferences `values` of a settings file written
    /// before it existed: the default for everybody who never chose, as in
    /// a new installation (the owner's rule, 2026-12-20); only a stored
    /// `detailsPaneOptions.followHover` of `false` is
    /// [`PaneHoverDelay::Off`].
    pub(super) fn before_the_delay(values: &serde_json::Map<String, Value>) -> Self {
        let follows = values
            .get("detailsPaneOptions")
            .and_then(|options| options.get("followHover"));
        if follows == Some(&Value::Bool(false)) {
            Self::Off
        } else {
            Self::default()
        }
    }
}

/// How the details pane behaves. Stored as `detailsPaneOptions`, which
/// the Python app does not read. Whether the pane follows the pointer
/// was its `followHover` before it became [`PaneHoverDelay`], which
/// reads that key from a file written before it
/// ([`PaneHoverDelay::before_the_delay`]); it is no longer written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsPaneOptions {
    /// The names of the fields the user turned off, such as `Size`.
    pub hidden_fields: Vec<String>,
    /// Dates show the day only; off (the default, as Windows' pane
    /// shows them), they add the time.
    pub condensed_dates: bool,
    /// Audio and video start playing when previewed.
    pub auto_play: bool,
}

impl DetailsPaneOptions {
    /// Whether these are the options of a new installation.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the field `name` is shown.
    pub fn shows(&self, name: &str) -> bool {
        !self.hidden_fields.iter().any(|hidden| hidden == name)
    }

    /// The options stored in `value`; a missing or mistyped option keeps
    /// its default, and `None` when `value` is not an object. The legacy
    /// `followHover` is read by [`PaneHoverDelay::before_the_delay`].
    pub fn from_json(value: &Value) -> Option<Self> {
        let values = value.as_object()?;
        let defaults = Self::default();
        let flag = |key: &str, default: bool| values.get(key).and_then(Value::as_bool).unwrap_or(default);
        let hidden_fields = values
            .get("hiddenFields")
            .and_then(Value::as_array)
            .map(|names| {
                names
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            hidden_fields,
            condensed_dates: flag("condensedDates", defaults.condensed_dates),
            auto_play: flag("autoPlay", defaults.auto_play),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// parity: PROP-010
    #[test]
    fn pane_options_round_trip_and_ignore_mistyped_values() {
        let options = DetailsPaneOptions {
            hidden_fields: vec!["Size".to_owned()],
            condensed_dates: true,
            auto_play: true,
        };
        let stored = serde_json::to_value(&options).expect("serialises");

        assert_eq!(DetailsPaneOptions::from_json(&stored), Some(options));
        let odd = DetailsPaneOptions::from_json(&json!({"followHover": "yes", "hiddenFields": [1, "Type"]}))
            .expect("an object");
        assert!(!odd.condensed_dates);
        assert!(!odd.shows("Type") && odd.shows("Size"));
        assert_eq!(DetailsPaneOptions::from_json(&json!([])), None);
        assert!(
            stored.get("followHover").is_none(),
            "the legacy switch is not written: {stored}"
        );
    }

    /// The delay is stored by its key; preferences from before it
    /// existed give the default delay, unless they hold the pane's old
    /// switch off.
    ///
    /// parity: PROP-010
    #[test]
    fn the_hover_delay_reads_its_key_or_the_old_switch() {
        for delay in PaneHoverDelay::ALL {
            assert_eq!(serde_json::to_value(delay).unwrap(), json!(delay.as_str()));
            assert_eq!(PaneHoverDelay::from_key(delay.as_str()), Some(delay));
        }
        assert_eq!(PaneHoverDelay::default(), PaneHoverDelay::Ms250);
        assert_eq!(PaneHoverDelay::Off.duration(), None);
        assert_eq!(
            PaneHoverDelay::Ms1000.duration(),
            Some(Duration::from_millis(1000))
        );
        let read = |value: Value| {
            super::super::preferences::PreferencesUpdate::from_json(&value)
                .expect("an object")
                .pane_hover_delay
        };
        assert_eq!(read(json!({})), None);
        assert_eq!(
            read(json!({"paneHoverDelay": "500"})),
            Some(PaneHoverDelay::Ms500)
        );
        assert_eq!(read(json!({"paneHoverDelay": "fast"})), None, "an unknown delay");
        assert_eq!(
            read(json!({"detailsPaneOptions": {"followHover": true}})),
            None,
            "the old switch is read only from a file written before"
        );

        let before = |value: Value| PaneHoverDelay::before_the_delay(value.as_object().unwrap());
        for never_refused in [
            json!({}),
            json!({"detailsPaneOptions": {"hiddenFields": ["Size"]}}),
            json!({"detailsPaneOptions": {"followHover": "yes"}}),
            json!({"detailsPaneOptions": {"followHover": true}}),
            json!({"detailsPaneOptionsMenu": false, "detailsPaneOptions": {"followHover": true}}),
        ] {
            assert_eq!(
                before(never_refused.clone()),
                PaneHoverDelay::Ms250,
                "{never_refused}"
            );
        }
        assert_eq!(
            before(json!({"detailsPaneOptions": {"followHover": false}})),
            PaneHoverDelay::Off
        );
    }

    /// Every delay reads back as written; the default is not stored, as in
    /// a new installation's file. The legacy switch is never written.
    ///
    /// parity: PROP-010
    #[test]
    fn preferences_write_the_delay_and_never_the_legacy_switch() {
        use super::super::preferences::{Preferences, PreferencesUpdate};

        let read = |stored: Value| {
            let mut preferences = Preferences::default();
            preferences.apply(&PreferencesUpdate::from_json(&stored).expect("an object"));
            preferences
        };
        for delay in PaneHoverDelay::ALL {
            let preferences = Preferences {
                pane_hover_delay: delay,
                ..Preferences::default()
            };
            let stored = serde_json::to_value(&preferences).expect("serialises");
            let key = (delay != PaneHoverDelay::Ms250).then(|| json!(delay.as_str()));
            assert_eq!(stored.get("paneHoverDelay"), key.as_ref());
            assert_eq!(read(stored).pane_hover_delay, delay, "read back");
        }
        let preferences = Preferences {
            details_pane_options: DetailsPaneOptions {
                condensed_dates: true,
                ..DetailsPaneOptions::default()
            },
            ..Preferences::default()
        };
        let stored = serde_json::to_value(&preferences).expect("serialises");
        assert_eq!(
            stored["detailsPaneOptions"],
            json!({"hiddenFields": [], "condensedDates": true, "autoPlay": false})
        );
    }

    /// Pure Windows mode turns following the pointer off, as Windows'
    /// panes follow only the selection, and puts the delay back after.
    ///
    /// parity: PROP-010
    #[test]
    fn pure_windows_mode_turns_following_the_pointer_off() {
        use super::super::preferences::Preferences;
        use super::super::windows_mode::{turn_off, turn_on};

        let mut preferences = Preferences {
            pane_hover_delay: PaneHoverDelay::Ms500,
            ..Preferences::default()
        };
        let on = turn_on(&preferences);
        assert_eq!(on.pane_hover_delay, Some(PaneHoverDelay::Off));
        preferences.apply(&on);
        assert_eq!(preferences.pane_hover_delay, PaneHoverDelay::Off);
        preferences.apply(&turn_off(&preferences));
        assert_eq!(preferences.pane_hover_delay, PaneHoverDelay::Ms500);
    }
}
