// SPDX-License-Identifier: AGPL-3.0-only
//! The details columns' widths: where they start, what GTK is told and
//! what settings save.
//!
//! Ports `columnDefaults` and `applyColumnLayout` in `v2.0.0:desktop/ui/app.js`:
//! Name takes the remaining width until the user resizes it, the other
//! columns default to 176 (Date modified), 330 (Folder path), 135 (Type),
//! 130 (Size) and 90 (Extension) pixels, and saved widths are clamped to the limits the Python app uses (ox-core's [`Column::width_range`]).
//! The details view applies these widths and saves them after a resize.

use ox_core::settings::{Column, ColumnWidths};

use crate::folder_view::sorting::SortColumn;

/// The web list pads its column header and rows 14 pixels at both ends
/// (`.column-head{padding:0 14px}`), so its columns stop short of the
/// list's edges. GTK lays columns out across the whole column view, so
/// Name, the first column, holds those pixels at its start beyond the
/// table's inset ([`TABLE_INSET`]): it is that much wider than the width
/// saved in settings, and its title and cells pad for it. At its end the
/// table stops 4 pixels short of the pane (`columnview.files` in
/// folder-views.css), outside every column, so the last column's divider
/// is drawn at its end as every other's and its resize edge stays clear
/// of the pane's edge beside the list; Size, which held 14 there and drew
/// its divider 14 pixels before its end, holds none.
const EDGE_GUTTER: u32 = 14;

/// GTK's fixed width for a column without one, which shares the space.
const NO_FIXED_WIDTH: i32 = -1;

/// The settings column of a details column. The Recycle Bin's columns
/// share the width of the column they stand in for: Original location
/// that of Folder path, Date deleted that of Date modified.
pub(crate) const fn settings_column(column: SortColumn) -> Column {
    match column {
        SortColumn::Name => Column::Name,
        SortColumn::Modified | SortColumn::Deleted => Column::Modified,
        SortColumn::FolderPath | SortColumn::OriginalLocation => Column::ParentUri,
        SortColumn::Type => Column::Type,
        SortColumn::Size => Column::Size,
        SortColumn::Created => Column::Created,
        SortColumn::Extension => Column::Extension,
        SortColumn::Owner => Column::Owner,
        SortColumn::Permissions => Column::Permissions,
        SortColumn::GitStatus => Column::GitStatus,
        SortColumn::Tags => Column::Tags,
    }
}

/// How far the table stands in from the pane's left side
/// (`columnview.files { margin: 0 4px 0 12px }` in folder-views.css): the rows
/// span the table exactly, so a selected row's highlight and focus ring
/// are drawn whole at both ends, and the inset that used to be Name's
/// part of the list's padding is the table's.
const TABLE_INSET: u32 = 12;

/// The part of `column`'s width that is the list's start padding: Name
/// keeps what the table's inset does not already give it, so every
/// column starts where it did.
const fn edge_gutter(column: SortColumn) -> u32 {
    match column {
        SortColumn::Name => EDGE_GUTTER - TABLE_INSET,
        _ => 0,
    }
}

/// Width of a column nobody resized (`columnDefaults` in app.js). Name has
/// none: it takes the remaining space. Date modified shows the time too,
/// so it starts wider than the web app's 152 pixels, enough for
/// `12/31/2026 11:59 PM` at 125% text size. Size keeps the web app's 90
/// pixels here, but the view widens it to [`size_minimum`], measured in the
/// list's font, which is wider for a size such as `6,291,456 KB`.
const fn default_width(column: SortColumn) -> Option<u32> {
    match column {
        SortColumn::Name => None,
        SortColumn::Modified | SortColumn::Created | SortColumn::Deleted => Some(176),
        SortColumn::FolderPath | SortColumn::OriginalLocation => Some(330),
        SortColumn::Type => Some(135),
        SortColumn::Size | SortColumn::Extension => Some(90),
        SortColumn::GitStatus => Some(100),
        SortColumn::Owner | SortColumn::Permissions | SortColumn::Tags => Some(110),
    }
}

/// The width Windows 11 gives the Name column at 100% text, which Name
/// starts at with Settings' Fixed "Column widths in folders you haven't
/// resized".
pub(crate) const WINDOWS_NAME_WIDTH: u32 = 256;

/// The text size, in percent, at which `column`'s default width was
/// chosen: the dates' at 125%, which their default already fits, the
/// others' at 100%.
const fn default_fits_percent(column: SortColumn) -> f64 {
    match column {
        SortColumn::Modified | SortColumn::Created | SortColumn::Deleted => 125.0,
        _ => 100.0,
    }
}

/// The default width of `column` at a text drawn `scale` times its 100%
/// size: as much wider as the text is larger than the size the default
/// was chosen for, never narrower than the default, within the column's
/// limits. Size has its own measured minimum ([`size_minimum`]) and is
/// not scaled. `None` for Name, which fills the space.
pub(crate) fn scaled_default_width(column: SortColumn, scale: f64) -> Option<u32> {
    let width = default_width(column)?;
    if column == SortColumn::Size {
        return Some(width);
    }
    let growth = (scale * 100.0 / default_fits_percent(column)).max(1.0);
    let limits = width_limits(column);
    let scaled = (f64::from(width) * growth).round();
    Some(fitted_pixels(
        scaled.clamp(f64::from(*limits.start()), f64::from(*limits.end())),
    ))
}

/// The width `column` starts with: the saved width within the Python
/// app's limits, else its default. `None` lets Name fill the space.
pub(crate) fn start_width(column: SortColumn, saved: Option<&ColumnWidths>) -> Option<u32> {
    start_width_at(column, saved, 1.0)
}

/// [`start_width`] with text drawn `scale` times its 100% size: a column
/// without a saved width starts at [`scaled_default_width`]. A saved width
/// is a width at 100% and grows with the text, as Windows' scaling grows
/// a column with the rest of the layout.
pub(crate) fn start_width_at(column: SortColumn, saved: Option<&ColumnWidths>, scale: f64) -> Option<u32> {
    let limits = settings_column(column).width_range();
    let saved = saved.and_then(|widths| widths.get(settings_column(column)));
    let Some(saved) = saved else {
        return scaled_default_width(column, scale).map(|width| width.clamp(*limits.start(), *limits.end()));
    };
    Some(scaled_width(saved.clamp(*limits.start(), *limits.end()), scale))
}

/// `width`, a width at 100%, with text drawn `scale` times that size.
pub(crate) fn scaled_width(width: u32, scale: f64) -> u32 {
    fitted_pixels((f64::from(width) * scale).round())
}

/// The size the Size column fits whole at its narrowest and by default:
/// `9,999,999 KB`, 9.5 GB, as Windows' Size column writes it.
pub(crate) const SIZE_THAT_FITS: u64 = 9_999_999 * 1024;

/// The room Size's default keeps beside [`SIZE_THAT_FITS`]: as earlier
/// versions measured it, 12 pixels at the start and 26 at the end, 14 of
/// them the list's end gutter Size then held, and 2 more so rounding
/// never cuts the last digit. Kept, as earlier versions saved the default
/// with a folder's untouched view (`DetailsView::size_minimum`); with
/// Size's divider at its end it leaves the cell 9 pixels to spare.
const SIZE_TEXT_PADDING: i32 = 12 + 26 - 14 + 2;

/// The room a measured Size cell keeps beside its text, as a GTK fixed
/// width: the cell's 12 pixels at both ends (folder-views.css) and 2 so
/// rounding never cuts the last digit. As the last column the cell pads
/// only 4 at its end, so it needs less ([`measured_size_width_at`]). A
/// fit's `fit_padding` and the end gutter kept 44, which left Size 28
/// pixels of nothing before its figures.
pub(crate) const SIZE_CELL_ROOM: i32 = CELL_PADDING + CELL_PADDING + ROUNDING_ROOM;

/// A cell's padding at its end as the last column
/// (`cell:last-child { padding-right: 4px }` in folder-views.css).
const LAST_CELL_END_PADDING: i32 = 4;

/// The border GTK's own style draws at the start of every cell but a
/// row's first (`columnview > listview > row > cell:not(:first-child)`,
/// 1px, transparent), before its padding.
const CELL_START_BORDER: i32 = 1;

/// The room the last column's Size cell keeps beside its text: its
/// start border, its padding, 12 before the text and 4 after it, and 2
/// so rounding never cuts the last digit.
const LAST_SIZE_CELL_ROOM: i32 = CELL_START_BORDER + CELL_PADDING + LAST_CELL_END_PADDING + ROUNDING_ROOM;

/// The width, in the pixels settings save, earlier versions gave a Size
/// text `text_width` pixels wide: the text and [`SIZE_CELL_ROOM`] less
/// the 14 pixels of the list's end gutter Size held beyond its saved
/// width, within the column's limits. Kept for Size's default
/// (`DetailsView::size_minimum`), which earlier versions saved with a
/// folder's untouched view; [`measured_size_width`] measures Size now.
pub(crate) fn size_room(text_width: i32) -> u32 {
    let limits = width_limits(SortColumn::Size);
    let gutter = i32::try_from(EDGE_GUTTER).unwrap_or_default();
    let wanted = u32::try_from(text_width + SIZE_CELL_ROOM - gutter).unwrap_or(0);
    wanted.clamp(*limits.start(), *limits.end())
}

/// The GTK fixed width that shows a Size text `text_width` pixels wide
/// whole: the text and [`SIZE_CELL_ROOM`], within the column's limits.
/// What a folder nobody resized measures Size by, and with
/// [`SIZE_THAT_FITS`]'s text the narrowest Size may get.
pub(crate) fn measured_size_width(text_width: i32) -> i32 {
    clamped_fixed_width(SortColumn::Size, text_width + SIZE_CELL_ROOM)
}

/// [`measured_size_width`] for Size shown `last`, the last column, whose
/// cell pads only 4 at its end: [`LAST_SIZE_CELL_ROOM`] beside the text,
/// 7 pixels less than [`SIZE_CELL_ROOM`], so they stand neither before
/// its figures nor past the list's end. Size measured this way is
/// measured again once it is no longer last, or becomes last
/// (`DetailsView::size_width_for`).
pub(crate) fn measured_size_width_at(text_width: i32, last: bool) -> i32 {
    if last {
        clamped_fixed_width(SortColumn::Size, text_width + LAST_SIZE_CELL_ROOM)
    } else {
        measured_size_width(text_width)
    }
}

/// The narrowest width Size may have, in the pixels settings save, when
/// [`SIZE_THAT_FITS`] is `text_width` pixels wide in the list's font:
/// the text and its padding, within the column's limits. A larger desktop
/// font or text size makes it wider, so the size is never cut short.
pub(crate) fn size_minimum(text_width: i32) -> u32 {
    let limits = width_limits(SortColumn::Size);
    let wanted = u32::try_from(text_width + SIZE_TEXT_PADDING).unwrap_or(0);
    wanted.clamp(*limits.start(), *limits.end())
}

/// GTK's fixed width for `column` starting `width` pixels wide: the width
/// and the column's end gutter, or [`NO_FIXED_WIDTH`] while Name fills the
/// space.
pub(crate) fn fixed_width(column: SortColumn, width: Option<u32>) -> i32 {
    let Some(width) = width else {
        return NO_FIXED_WIDTH;
    };
    i32::try_from(width + edge_gutter(column)).unwrap_or(NO_FIXED_WIDTH)
}

/// The width settings save for a column `fixed_width` pixels wide, or
/// `None` while it has no width of its own.
pub(crate) fn saved_width(column: SortColumn, fixed_width: i32) -> Option<f64> {
    let width = u32::try_from(fixed_width).ok().filter(|width| *width > 0)?;
    let without_gutter = width.saturating_sub(edge_gutter(column));
    Some(f64::from(without_gutter))
}

/// A cell's padding at each end (`columnview.files > listview > row >
/// cell` in folder-views.css).
const CELL_PADDING: i32 = 12;

/// The pixels a fit adds beside a measured text, so rounding never cuts
/// its last letter.
const ROUNDING_ROOM: i32 = 2;

/// The icon edge and the gap after it in a Name cell (`ROW_ICON_SIZE` in
/// details.rs, `ROW_ICON_GAP` in cells.rs).
const NAME_ICON_ROOM: i32 = 16 + 11;

/// Room a fitted column keeps beside its widest text, in the pixels
/// settings save, as its cells draw it: a cell's padding at both ends and
/// [`ROUNDING_ROOM`], and in Name its icon and the gap after it too, its
/// 2-pixel end gutter being part of its 14-pixel start. The folder
/// arrows' and the item check boxes' room is the view's to add
/// (`DetailsView::name_cell_extras`). `fitColumn` in app.js kept 30
/// pixels, 64 in Name, which left 4 to 11 pixels of nothing beside every
/// fitted text.
fn fit_padding(column: SortColumn) -> f64 {
    let room = match column {
        SortColumn::Name => CELL_PADDING + NAME_ICON_ROOM + CELL_PADDING + ROUNDING_ROOM,
        _ => CELL_PADDING + CELL_PADDING + ROUNDING_ROOM,
    };
    f64::from(room)
}

/// The narrowest a title of the Name column's content may be
/// (`button.name-title { min-width: 115px }` in folder-views.css): GTK
/// keeps Name's title at least this wide, with its padding and border,
/// however little room the other columns leave it.
pub(crate) const NAME_TITLE_MIN_WIDTH: i32 = 115;

/// The width `column` may have, without its end gutter.
pub(crate) fn width_limits(column: SortColumn) -> std::ops::RangeInclusive<u32> {
    settings_column(column).width_range()
}

/// `fixed_width`, a GTK fixed width the user dragged `column` to, kept
/// within the column's limits (`setColumnWidth` in app.js).
pub(crate) fn clamped_fixed_width(column: SortColumn, fixed_width: i32) -> i32 {
    let limits = width_limits(column);
    let gutter = i32::try_from(edge_gutter(column)).unwrap_or_default();
    let low = i32::try_from(*limits.start()).unwrap_or(i32::MAX);
    let high = i32::try_from(*limits.end()).unwrap_or(i32::MAX);
    (fixed_width - gutter).clamp(low, high) + gutter
}

/// The GTK fixed width that fits `column` to a text `text` pixels wide,
/// as every fit measures it: [`fitted_width`] and the end gutter, and
/// for Size [`measured_size_width`], its cell's own padding, since the
/// end gutter is part of that padding.
pub(crate) fn fitted_fixed_width(column: SortColumn, text: f64) -> i32 {
    if column == SortColumn::Size {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a text's width in pixels, far within i32"
        )]
        let text = text.ceil() as i32;
        return measured_size_width(text);
    }
    fixed_width(column, Some(fitted_width(column, text)))
}

/// The width that fits `column` to its widest text, `widest_text` pixels,
/// within the column's limits (`fitColumn`).
pub(crate) fn fitted_width(column: SortColumn, widest_text: f64) -> u32 {
    let limits = width_limits(column);
    let wanted = (widest_text + fit_padding(column)).ceil();
    let low = f64::from(*limits.start());
    let high = f64::from(*limits.end());
    // Clamped to the limits, so the value fits a `u32`.
    let fitted = wanted.clamp(low, high);
    fitted_pixels(fitted)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the width is clamped to the column limits first"
)]
fn fitted_pixels(width: f64) -> u32 {
    width as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// parity: VIEW-028
    #[test]
    fn unsaved_columns_start_at_the_python_defaults() {
        assert_eq!(start_width(SortColumn::Name, None), None);
        assert_eq!(start_width(SortColumn::Modified, None), Some(176));
        assert_eq!(start_width(SortColumn::FolderPath, None), Some(330));
        assert_eq!(start_width(SortColumn::Type, None), Some(135));
        assert_eq!(start_width(SortColumn::Size, None), Some(90));
    }

    /// parity: VIEW-028
    #[test]
    fn saved_widths_are_used_within_their_limits() {
        let saved = ColumnWidths {
            name: Some(300),
            modified: Some(40),
            size: Some(5000),
            ..ColumnWidths::default()
        };
        assert_eq!(start_width(SortColumn::Name, Some(&saved)), Some(300));
        assert_eq!(start_width(SortColumn::Modified, Some(&saved)), Some(100));
        assert_eq!(start_width(SortColumn::Size, Some(&saved)), Some(600));
        assert_eq!(start_width(SortColumn::Type, Some(&saved)), Some(135));
    }

    /// parity: VIEW-028
    #[test]
    fn a_dragged_column_stops_at_its_limits() {
        assert_eq!(clamped_fixed_width(SortColumn::Name, 40), 140 + 2);
        assert_eq!(clamped_fixed_width(SortColumn::Name, 400), 400);
        assert_eq!(clamped_fixed_width(SortColumn::Modified, 2000), 1000);
        assert_eq!(clamped_fixed_width(SortColumn::Type, 10), 80);
        assert_eq!(clamped_fixed_width(SortColumn::Size, 900), 600);
    }

    /// Ported from `fitColumn` in `v2.0.0:desktop/ui/app.js`: the widest text and
    /// the room its cell keeps beside it, never below or above the
    /// column's limits.
    ///
    /// parity: VIEW-029
    #[test]
    fn a_fitted_column_holds_its_widest_text_within_its_limits() {
        // Name: 12 at each end, the 16-pixel icon, its 11-pixel gap, 2
        // for rounding; the others: 12 at each end and 2 for rounding.
        assert_eq!(fitted_width(SortColumn::Name, 200.4), 254);
        assert_eq!(fitted_width(SortColumn::Type, 90.0), 116);
        assert_eq!(
            fitted_width(SortColumn::Size, 10.0),
            70,
            "never below the minimum"
        );
        assert_eq!(
            fitted_width(SortColumn::Modified, 5000.0),
            1000,
            "never above the maximum"
        );
    }

    #[test]
    fn the_end_columns_hold_the_lists_padding() {
        assert_eq!(fixed_width(SortColumn::Name, None), NO_FIXED_WIDTH);
        assert_eq!(fixed_width(SortColumn::Name, Some(300)), 302);
        assert_eq!(fixed_width(SortColumn::Modified, Some(152)), 152);
        assert_eq!(
            fixed_width(SortColumn::Size, Some(90)),
            90,
            "Size's divider is at its end, the list's end outside it"
        );
    }

    /// parity: VIEW-028
    #[test]
    fn saved_widths_leave_out_the_end_columns_padding() {
        assert_eq!(saved_width(SortColumn::Size, 90), Some(90.0));
        assert_eq!(saved_width(SortColumn::Name, 302), Some(300.0));
        assert_eq!(saved_width(SortColumn::Type, 135), Some(135.0));
        assert_eq!(
            saved_width(SortColumn::Name, -1),
            None,
            "Name still fills the space"
        );
    }

    /// Larger text widens the default widths by as much as the text grew
    /// past the size each default was chosen for; smaller text keeps them.
    ///
    /// parity: ACC-012, VIEW-028
    #[test]
    fn default_widths_grow_with_the_text() {
        assert_eq!(scaled_default_width(SortColumn::Type, 1.0), Some(135));
        assert_eq!(scaled_default_width(SortColumn::Type, 2.0), Some(270));
        assert_eq!(scaled_default_width(SortColumn::Type, 0.8), Some(135));
        assert_eq!(scaled_default_width(SortColumn::Modified, 1.25), Some(176));
        assert_eq!(scaled_default_width(SortColumn::Modified, 2.0), Some(282));
        assert_eq!(
            scaled_default_width(SortColumn::Size, 2.0),
            Some(90),
            "Size is measured"
        );
        assert_eq!(scaled_default_width(SortColumn::Name, 2.0), None);
        assert_eq!(start_width_at(SortColumn::Type, None, 2.0), Some(270));
        let saved = ColumnWidths {
            file_type: Some(150),
            ..ColumnWidths::default()
        };
        assert_eq!(
            start_width_at(SortColumn::Type, Some(&saved), 2.0),
            Some(300),
            "a saved width is one at 100% and grows with the text"
        );
    }

    /// A Size column measured for a folder nobody resized holds its text
    /// and its cell's padding, without the 28 pixels of nothing a fit
    /// keeps, within its limits.
    ///
    /// parity: VIEW-076
    #[test]
    fn a_measured_size_holds_its_text_and_its_cells_padding() {
        // 12 at both ends and 2 for rounding, as a GTK fixed width.
        assert_eq!(measured_size_width(100), 126);
        assert_eq!(
            size_room(100),
            112,
            "as earlier versions saved it, without the end gutter Size held"
        );
        // A fit gives Size the same, and other columns the same room.
        assert_eq!(fitted_fixed_width(SortColumn::Size, 99.5), 126);
        assert_eq!(fitted_fixed_width(SortColumn::Type, 100.0), 126);
        // Never below the column's 70 pixels.
        assert_eq!(measured_size_width(10), 70);
        assert_eq!(
            measured_size_width_at(100, true),
            119,
            "the last column pads 4 at its end, not 12"
        );
        assert_eq!(measured_size_width_at(100, false), 126);
        assert_eq!(measured_size_width_at(10, true), 70, "within its limits");
        let most = i32::try_from(*width_limits(SortColumn::Size).end()).expect("a small width");
        assert_eq!(measured_size_width(2_000), most);
    }

    /// Size's narrowest width is its measured text and padding, never
    /// below the Python app's 70 pixels nor above its 600.
    ///
    /// parity: VIEW-028
    #[test]
    fn size_holds_its_measured_text() {
        assert_eq!(size_minimum(80), 106);
        assert_eq!(size_minimum(10), 70);
        assert_eq!(size_minimum(900), 600);
    }
}
