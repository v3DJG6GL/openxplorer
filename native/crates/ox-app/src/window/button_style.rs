// SPDX-License-Identifier: AGPL-3.0-only
//! The filled button looks of the skin, beside the flat buttons of the
//! bars.
//!
//! Ports `.primary`, `.danger` and the bordered secondary buttons of
//! `v2.0.0:desktop/ui/style.css`, as `native/docs/ui-spec.md` §3.6 (E06, E07) and
//! §4.14 draw them; `resources/skin/base.css` and `dialogs.css` style the
//! classes.

use gtk::prelude::*;

use crate::icons::{self, Icon};

/// The chevron of a button that opens a menu or a list
/// (`.select .ico{width:12px}` in the mockup).
const CHEVRON_GLYPH: i32 = 12;

/// The inside of a button that opens a menu or a list: `label`, then the
/// bundled chevron, as GTK's own arrow comes from the desktop's icon
/// theme.
pub(crate) fn drop_down_content(label: &gtk::Label) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    content.append(label);
    content.append(&icons::image(Icon::ChevronDown16, CHEVRON_GLYPH));
    content
}

/// How a button that stands on its own is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonStyle {
    /// The one main action of a surface, on the accent colour, such as
    /// "Save"; in a dialog, the button Enter presses.
    Accent,
    /// A secondary action with a thin border, such as Open or Try again.
    Bordered,
    /// The red button of a destructive question, such as "Empty Recycle Bin".
    Danger,
}

impl ButtonStyle {
    /// The CSS class that gives a button this look.
    pub(crate) const fn css_class(self) -> &'static str {
        match self {
            ButtonStyle::Accent => "accent",
            ButtonStyle::Bordered => "bordered",
            ButtonStyle::Danger => "danger",
        }
    }
}
