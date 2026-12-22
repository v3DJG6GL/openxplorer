// SPDX-License-Identifier: AGPL-3.0-only
//! Settings > Appearance > Columns > "Column header style" (VIEW-014): how
//! the Details view draws its sorted column's title. The app's own style,
//! the default, is the owner's: a chevron after the bright title, in the
//! accent with a line under it for any sort but Name ascending. Windows'
//! draws Windows 11 File Explorer's: only a small gray chevron centered
//! over the column, above its title, which keeps its color.
//!
//! With Windows' style the window carries [`WINDOWS_CLASS`] and
//! `resources/skin/folder-views.css` draws it; a class on the window
//! reaches every pane's titles at once, and nothing is rebuilt.

use gtk::prelude::*;
use ox_core::settings::ColumnHeaderStyle;

use super::widget_tree::toggle_class;
use super::window_action::WindowAction;
use super::BrowserWindow;

/// The window's class while its column titles follow Windows' style.
pub(crate) const WINDOWS_CLASS: &str = "windows-column-headers";

/// The window's class while no line runs under its column titles, as in
/// Windows 11 (Settings > Appearance > Columns > "Show a line under column
/// titles" off).
const NO_TITLE_LINE_CLASS: &str = "no-column-title-line";

impl BrowserWindow {
    /// Draws the column titles in the style the preferences say, at start
    /// and whenever Settings or another window changes it.
    pub(super) fn follow_column_header_style_preference(&self) {
        let style = self.context().settings_data().preferences.column_header_style;
        let windows = style == ColumnHeaderStyle::Windows;
        if self.has_css_class(WINDOWS_CLASS) == windows {
            return;
        }
        toggle_class(self, WINDOWS_CLASS, windows);
        // The sorted title gains or loses the room for its sort arrow,
        // which Windows' titles draw above the label (VIEW-076).
        for pane in self.folder_panes() {
            pane.details().measure_sorted_title_again();
        }
    }

    /// Gives the columns of folders nobody resized the widths the
    /// preferences say ("Column widths in folders you haven't resized"),
    /// in every pane (VIEW-076).
    ///
    /// A folder kept fitting the window by "Size All Columns to Fit
    /// Window" gets them too while Settings leave the app's own column
    /// items out, as Pure Windows mode does.
    pub(super) fn follow_column_widths_preference(&self) {
        let preferences = self.context().settings_data().preferences;
        let choice = preferences.unresized_column_widths;
        let aside = !preferences.more_sort_and_column_items;
        // The command is the app's own: off with the app's own column
        // items, as in Pure Windows mode, also for a key the user gave it.
        self.set_action_enabled(WindowAction::FitColumnsToWindow, !aside);
        for pane in self.folder_panes() {
            pane.details().set_unresized_widths(choice);
            pane.details().set_aside_fit_window(aside);
        }
    }

    /// Draws or leaves out the line under the column titles, as the
    /// preferences say, at start and whenever Settings changes it.
    pub(super) fn follow_column_title_line_preference(&self) {
        let line = self.context().settings_data().preferences.column_title_line;
        toggle_class(self, NO_TITLE_LINE_CLASS, !line);
    }

    /// The style the window draws its column titles in, for tests.
    #[cfg(test)]
    pub(crate) fn column_header_style(&self) -> ColumnHeaderStyle {
        if self.has_css_class(WINDOWS_CLASS) {
            ColumnHeaderStyle::Windows
        } else {
            ColumnHeaderStyle::OpenXplorer
        }
    }
}
