// SPDX-License-Identifier: AGPL-3.0-only
//! The Fit button (#64): one button that shows what a click gives, as in
//! Edge and Chrome, in Quick preview's bar and in the panes' pill. Pages go
//! between Fit width and Fit page, whose icons' arrows point the way the
//! page then fills, an upright page or, when all of them are wide, a wide
//! one; a picture and a video between "1:1", their own size,
//! and Fit, whose icon is an upright page when it then fills the room's
//! height and a wide one when it fills the width; a table's columns between
//! Fit contents and Fit window.

use gtk::prelude::*;
use ox_core::i18n::gettext;

use super::{set_tip, GLYPH};
use crate::icons::{self, Icon};

/// What a click on the Fit button gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) enum FitAction {
    /// A picture's or a video's own size.
    ActualSize,
    /// A text's own size.
    TextSize,
    /// All of a picture or a video, which then fills the room's height, or
    /// else its width.
    Whole { fills_height: bool },
    /// Pages as wide as the room; all of them `wide` themselves or not.
    Width { wide: bool },
    /// Pages shown whole.
    Page { wide: bool },
    /// A table's columns each as wide as their contents.
    Contents,
    /// A table's columns all in the room, cut short.
    Window,
}

impl FitAction {
    /// The icon at `glyph` px, but for an own size, which is "1:1".
    fn icon(self, glyph: i32) -> Option<Icon> {
        let small = glyph <= GLYPH;
        Some(match self {
            Self::ActualSize | Self::TextSize => return None,
            Self::Whole { fills_height: true } if small => Icon::DocumentFit16,
            Self::Whole { fills_height: true } => Icon::DocumentFit20,
            Self::Whole { fills_height: false } if small => Icon::PageFit16,
            Self::Whole { fills_height: false } => Icon::PageFit20,
            Self::Width { wide: false } if small => Icon::FitWidthPortrait16,
            Self::Width { wide: false } => Icon::FitWidthPortrait20,
            Self::Width { wide: true } if small => Icon::FitWidthLandscape16,
            // Quick preview's bar alone has a table's two, at 20 px.
            Self::Width { wide: true } | Self::Window => Icon::FitWidthLandscape20,
            Self::Page { wide: false } if small => Icon::FitPagePortrait16,
            Self::Page { wide: false } => Icon::FitPagePortrait20,
            Self::Page { wide: true } if small => Icon::FitPageLandscape16,
            Self::Page { wide: true } => Icon::FitPageLandscape20,
            Self::Contents => Icon::TextColumnTwo,
        })
    }

    /// The tooltip, and without its key the accessible name.
    fn tip(self) -> String {
        match self {
            Self::ActualSize => gettext("Actual size (Ctrl+1)"),
            Self::TextSize => gettext("Reset text size (Ctrl+0)"),
            Self::Whole { .. } => gettext("Fit (Ctrl+0)"),
            Self::Width { .. } => gettext("Fit width (Ctrl+0)"),
            Self::Page { .. } => gettext("Fit page (Ctrl+0)"),
            Self::Contents => gettext("Fit contents (Ctrl+0)"),
            Self::Window => gettext("Fit window (Ctrl+0)"),
        }
    }

    /// Has `button` say this, its icon at `glyph` px.
    pub(in crate::window) fn show_on(self, button: &gtk::Button, glyph: i32) {
        set_tip(button, &self.tip());
        let Some(icon) = self.icon(glyph) else {
            if button.label().as_deref() != Some("1:1") {
                button.set_label("1:1");
            }
            return;
        };
        let shown = button.child().and_downcast::<gtk::Image>();
        let is_shown = shown.is_some_and(|image| image.icon_name().as_deref() == Some(icon.name()));
        if !is_shown {
            button.set_child(Some(&icons::image(icon, glyph)));
        }
    }
}

/// What the Fit button `button` shows, for tests: "1:1" or its icon's name.
#[cfg(test)]
pub(in crate::window) fn face_of(button: &gtk::Button) -> String {
    let icon = button.child().and_downcast::<gtk::Image>();
    icon.and_then(|image| image.icon_name())
        .or_else(|| button.label())
        .unwrap_or_default()
        .to_string()
}
