// SPDX-License-Identifier: AGPL-3.0-only
//! The widths the details columns get in a folder nobody resized,
//! worked out apart from GTK (VIEW-076): how wide a column's texts
//! typically are and how wide most of them are, how the columns share a
//! pane in Fit window, and whether a folder's saved widths are ones the
//! user gave it.
//!
//! A column is measured at two widths: the one that shows most of its
//! rows whole, the median of its texts ([`typical_width`]), and the one
//! most of its texts fit in, the 95th percentile ([`most_widths`]), so
//! one very long name does not widen it. In Fit window the columns after
//! Name get their typical widths and Name its typical width, then the
//! others grow to their 95th percentiles and their widest texts (a
//! column of paths past its 95th percentile only with the room left once
//! every name shows whole), and Name takes the room left: a narrower pane
//! takes the room from Name first, down to its typical width, before any
//! other column is cut.
//! When the pane is too narrow for the typical widths, Name gives up its
//! room first, down to its narrowest, then the other columns shrink by
//! shares of what they have above their own narrowest, the widest the
//! most, so the list scrolls sideways only when every column is at its
//! narrowest.
//!
//! [`super::details::DetailsView`] measures the columns and applies the
//! widths (`details/unresized.rs`); every width here is a GTK fixed
//! width, which for Name holds the start of the list's padding beyond
//! the table's inset ([`column_widths::fixed_width`]).

use ox_core::settings::{Column, ColumnWidths};

use crate::folder_view::column_widths;
use crate::folder_view::sorting::SortColumn;

/// One shown column's measured widths, as GTK fixed widths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ColumnNeed {
    /// The column.
    pub column: SortColumn,
    /// The width that shows most of its rows whole, the median of its
    /// texts, never narrower than [`Self::narrowest`] nor wider than
    /// [`Self::wanted`].
    pub typical: i32,
    /// The width most of its texts fit in, never narrower than its title,
    /// within its limits.
    pub wanted: i32,
    /// The width its widest text fits in, never narrower than
    /// [`Self::wanted`], within its limits.
    pub widest: i32,
    /// The narrowest it may get: its title, its lower limit, and for Size
    /// room for its text.
    pub narrowest: i32,
}

/// The width most of `widths` fit in: their 95th percentile, taken as
/// the lower of the two widths it falls between (numpy's "lower"
/// method), so the widest of two or more never decides it alone. 0 for
/// none.
pub(crate) fn most_widths(widths: Vec<i32>) -> i32 {
    percentile(widths, 95)
}

/// The width that shows most rows whole: the median of `widths`, the
/// lower of the two middle ones for an even count. 0 for none.
pub(crate) fn typical_width(widths: Vec<i32>) -> i32 {
    percentile(widths, 50)
}

/// The `percent`th percentile of `widths`, the lower of the two widths
/// it falls between. 0 for none.
fn percentile(mut widths: Vec<i32>, percent: usize) -> i32 {
    if widths.is_empty() {
        return 0;
    }
    widths.sort_unstable();
    let rank = (widths.len() - 1) * percent / 100;
    widths[rank]
}

/// `amount` pixels shared out among columns in proportion to `shares`,
/// each getting at most its share, one pixel at a time to the column
/// whose share is largest against the pixels it would then have, the
/// first of equals first (Jefferson's divisor method). So a pixel more
/// to share never takes one from a column: a pane one pixel wider never
/// narrows a column. `amount` must be below the sum of `shares`.
fn shares_of(amount: i64, shares: &[i64]) -> Vec<i64> {
    let mut parts = vec![0_i64; shares.len()];
    for _ in 0..amount {
        let mut next: Option<usize> = None;
        for (index, share) in shares.iter().enumerate() {
            if *share <= parts[index] {
                continue;
            }
            let better =
                next.is_none_or(|best| share * (parts[best] + 1) > shares[best] * (parts[index] + 1));
            if better {
                next = Some(index);
            }
        }
        let Some(index) = next else { break };
        parts[index] += 1;
    }
    parts
}

/// Grows `widths` towards `targets` by up to `spare` pixels in all, by
/// shares of what each lacks, and gives back the pixels left.
fn grow_towards(widths: &mut [i64], targets: &[i64], spare: i64) -> i64 {
    let lack: Vec<i64> = widths
        .iter()
        .zip(targets)
        .map(|(width, target)| (target - width).max(0))
        .collect();
    let lacking: i64 = lack.iter().sum();
    if lacking == 0 || spare <= 0 {
        return spare.max(0);
    }
    let growth = if lacking <= spare {
        lack
    } else {
        shares_of(spare, &lack)
    };
    for (width, growth) in widths.iter_mut().zip(growth) {
        *width += growth;
    }
    (spare - lacking).max(0)
}

/// Fit window: the widths of the columns `others`, those after Name,
/// in a pane `room` pixels wide, where Name, measured as `name`, takes
/// the room they leave. No column after Name is cut short while Name
/// has more than its typical width:
///
/// 1. the others get their typical widths and Name its narrowest;
/// 2. Name grows to its typical width, the median of its names;
/// 3. the others grow towards their wanted widths;
/// 4. then towards their widest texts, so every type and date shows
///    whole, but for a column of paths ([`shows_paths`]);
/// 5. Name grows until every name shows whole;
/// 6. a column of paths grows towards its longest path;
/// 7. Name takes the rest.
///
/// Read the other way, a pane getting narrower takes the room from Name
/// first, down to its typical width, then from the others' room beyond
/// their typical widths. Each step shares out what is left by shares of
/// what each column lacks. When the pane is too narrow for step 1, the others give up
/// shares of what they have above their own narrowest, each in
/// proportion to it, so the widest give the most; when even their
/// narrowest widths leave Name too little, they keep those and the list
/// scrolls sideways. Each comes back in `others`' order.
pub(crate) fn fit_window(others: &[ColumnNeed], name: &ColumnNeed, room: i32) -> Vec<(SortColumn, i32)> {
    let typical: i64 = others.iter().map(|need| i64::from(need.typical)).sum();
    let for_others = i64::from(room) - i64::from(name.narrowest);
    let deficit = typical - for_others;
    let back = |widths: Vec<i64>| -> Vec<(SortColumn, i32)> {
        others
            .iter()
            .zip(widths)
            .map(|(need, width)| (need.column, i32::try_from(width).unwrap_or(need.typical)))
            .collect()
    };
    if deficit > 0 {
        let slack: Vec<i64> = others
            .iter()
            .map(|need| i64::from((need.typical - need.narrowest).max(0)))
            .collect();
        if slack.iter().sum::<i64>() <= deficit {
            return others
                .iter()
                .map(|need| (need.column, need.narrowest.min(need.typical)))
                .collect();
        }
        let shrink = shares_of(deficit, &slack);
        return back(
            others
                .iter()
                .zip(shrink)
                .map(|(need, shrink)| i64::from(need.typical) - shrink)
                .collect(),
        );
    }
    let name_growth = i64::from((name.typical - name.narrowest).max(0));
    let mut spare = -deficit - name_growth;
    let mut widths: Vec<i64> = others.iter().map(|need| i64::from(need.typical)).collect();
    let wanted: Vec<i64> = others.iter().map(|need| i64::from(need.wanted)).collect();
    spare = grow_towards(&mut widths, &wanted, spare);
    let widest = |need: &ColumnNeed| i64::from(need.widest);
    let but_paths: Vec<i64> = others
        .iter()
        .map(|need| {
            if shows_paths(need.column) {
                i64::from(need.wanted)
            } else {
                widest(need)
            }
        })
        .collect();
    spare = grow_towards(&mut widths, &but_paths, spare);
    spare -= i64::from((name.widest - name.typical).max(0));
    let all: Vec<i64> = others.iter().map(widest).collect();
    grow_towards(&mut widths, &all, spare);
    back(widths)
}

/// Whether `column` shows the folders items are in (a search's Folder,
/// the Recycle Bin's Original location): one item deep in a tree has a
/// path far longer than most, which is no reason to take Name's room, so
/// Fit window widens such a column past the width most of its paths fit in
/// only once every name shows whole.
const fn shows_paths(column: SortColumn) -> bool {
    matches!(column, SortColumn::FolderPath | SortColumn::OriginalLocation)
}

/// The column of the view that stands for each saved column.
const fn shown_for(column: Column) -> SortColumn {
    match column {
        Column::Name => SortColumn::Name,
        Column::Modified => SortColumn::Modified,
        Column::ParentUri => SortColumn::FolderPath,
        Column::Type => SortColumn::Type,
        Column::Size => SortColumn::Size,
        Column::Created => SortColumn::Created,
        Column::Extension => SortColumn::Extension,
        Column::Owner => SortColumn::Owner,
        Column::Permissions => SortColumn::Permissions,
        Column::GitStatus => SortColumn::GitStatus,
        Column::Tags => SortColumn::Tags,
    }
}

/// `pixels` at text drawn `scale` times its 100% size, back at 100%, as
/// the view saves a width.
fn at_100(pixels: u32, scale: f64) -> f64 {
    (f64::from(pixels) / scale).round()
}

/// The widths columns had untouched in earlier versions, at 100% text,
/// which those versions saved with the rest of a folder's view: 2.0.0's
/// Date modified of 152 pixels (git e0286b27) with Type 135 and Size 90,
/// and the web and Python apps' 152, 135 and 78. Other columns had the
/// defaults of today.
const EARLIER_DEFAULTS: [&[(SortColumn, u32)]; 2] = [
    &[
        (SortColumn::Modified, 152),
        (SortColumn::Type, 135),
        (SortColumn::Size, 90),
    ],
    &[
        (SortColumn::Modified, 152),
        (SortColumn::Type, 135),
        (SortColumn::Size, 78),
    ],
];

/// One way a folder's saved widths can all be untouched defaults: those
/// of one text size, or one earlier version's.
#[derive(Clone, Copy)]
enum Untouched {
    /// The defaults at a text drawn this many times its 100% size, saved
    /// back at 100%.
    AtScale(f64),
    /// An earlier version's defaults.
    Earlier(&'static [(SortColumn, u32)]),
}

impl Untouched {
    /// The widths `column` had untouched this way, at 100%: Name's
    /// Windows width, Size's widened to `size_minimum` at text `scale`.
    fn widths(self, column: SortColumn, scale: f64, size_minimum: u32) -> Vec<f64> {
        if column == SortColumn::Name {
            return vec![f64::from(column_widths::WINDOWS_NAME_WIDTH)];
        }
        let earlier = match self {
            Self::Earlier(widths) => widths.iter().find(|(shown, _)| *shown == column),
            Self::AtScale(_) => None,
        };
        if let Some((_, width)) = earlier {
            return vec![f64::from(*width)];
        }
        let Some(default) = column_widths::start_width(column, None) else {
            return Vec::new();
        };
        let at = match self {
            Self::AtScale(at) => at,
            Self::Earlier(_) => 1.0,
        };
        let scaled = column_widths::scaled_default_width(column, at).unwrap_or(default);
        let mut widths = vec![at_100(scaled, at)];
        if column == SortColumn::Size {
            widths.extend([f64::from(default), at_100(default.max(size_minimum), scale)]);
        }
        widths
    }
}

/// Whether `saved` holds a width the user gave a column, rather than
/// widths the columns had untouched and an earlier version saved with the
/// rest of the folder's view. They are untouched only when one
/// explanation covers every saved column, give or take a pixel of
/// rounding: the defaults at one text size the app offers or at text
/// `scale` (Size's widened to `size_minimum`, Name's Windows width), or
/// one earlier version's defaults. Any other folder is one the user
/// resized.
pub(crate) fn has_widths_of_the_users(saved: &ColumnWidths, scale: f64, size_minimum: u32) -> bool {
    let explanations = ox_core::settings::TEXT_SIZES
        .into_iter()
        .map(|percent| Untouched::AtScale(f64::from(percent) / 100.0))
        .chain([Untouched::AtScale(scale)])
        .chain(EARLIER_DEFAULTS.into_iter().map(Untouched::Earlier));
    let saved: Vec<(SortColumn, u32)> = Column::ALL
        .into_iter()
        .filter_map(|column| Some((shown_for(column), saved.get(column)?)))
        .collect();
    !explanations.into_iter().any(|explanation| {
        saved.iter().all(|(column, width)| {
            explanation
                .widths(*column, scale, size_minimum)
                .into_iter()
                .any(|untouched| (untouched - f64::from(*width)).abs() <= 1.0)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A column whose texts are all about as wide.
    fn need(column: SortColumn, wanted: i32, narrowest: i32) -> ColumnNeed {
        ColumnNeed {
            column,
            typical: wanted,
            wanted,
            widest: wanted,
            narrowest,
        }
    }

    /// A column most of whose rows show whole at `typical`, most of whose
    /// texts fit `wanted` and whose widest fits `widest`.
    fn need_at(column: SortColumn, typical: i32, wanted: i32, widest: i32, narrowest: i32) -> ColumnNeed {
        ColumnNeed {
            column,
            typical,
            wanted,
            widest,
            narrowest,
        }
    }

    /// A column whose widest text is `widest` wide.
    fn need_to(column: SortColumn, wanted: i32, widest: i32, narrowest: i32) -> ColumnNeed {
        ColumnNeed {
            widest,
            ..need(column, wanted, narrowest)
        }
    }

    /// Name, as wide as `wanted` and never narrower than `narrowest`.
    fn name(wanted: i32, narrowest: i32) -> ColumnNeed {
        need(SortColumn::Name, wanted, narrowest)
    }

    /// One very long name among twenty or more does not decide how wide
    /// Name gets: the 95th percentile does; nor does the widest of two.
    ///
    /// parity: VIEW-076
    #[test]
    fn a_column_is_as_wide_as_most_of_its_texts() {
        let mut names = vec![100; 39];
        names.push(2_000);
        assert_eq!(most_widths(names), 100, "one long name among 40");
        let spread: Vec<i32> = (1..=100).collect();
        assert_eq!(most_widths(spread), 95);
        assert_eq!(
            most_widths(vec![80, 500]),
            80,
            "the widest of two never decides alone"
        );
        assert_eq!(most_widths(vec![120]), 120);
        assert_eq!(most_widths(Vec::new()), 0);
        let shuffled = vec![30, 10, 20, 50, 40];
        assert_eq!(most_widths(shuffled), 40, "the order does not matter");
    }

    /// A column's typical width is the median of its texts, the lower of
    /// the two middle ones: forty folders' "File folder" decide it, not
    /// the files' long types.
    ///
    /// parity: VIEW-076
    #[test]
    fn a_columns_typical_width_shows_most_rows_whole() {
        let mut types = vec![80; 40];
        types.extend([200; 25]);
        assert_eq!(typical_width(types.clone()), 80);
        assert_eq!(most_widths(types), 200);
        assert_eq!(typical_width(vec![10, 30, 20, 40]), 20);
        assert_eq!(typical_width(vec![70]), 70);
        assert_eq!(typical_width(Vec::new()), 0);
    }

    /// A search's Folder and the Recycle Bin's Original location grow to
    /// the width most of their paths fit in, then only with the room left
    /// once every name shows whole, to their longest path; a longer one
    /// still takes no room from the names or the other columns. Type grows
    /// to its longest type before Name, as without a column of paths.
    ///
    /// parity: VIEW-076
    #[test]
    fn a_column_of_paths_outgrows_most_of_its_paths_once_every_name_shows() {
        let name = need_at(SortColumn::Name, 250, 330, 405, 142);
        let types = need_at(SortColumn::Type, 95, 194, 199, 70);
        for column in [SortColumn::FolderPath, SortColumn::OriginalLocation] {
            let path_in = |room: i32, longest: i32| {
                let widths = fit_window(&[need_at(column, 200, 320, longest, 100), types], &name, room);
                assert_eq!(widths[1], (SortColumn::Type, 199), "in {room}");
                assert!(widths[0].1 + 199 <= room - name.typical, "in {room}");
                widths[0].1
            };
            assert_eq!(path_in(2_000, 900), 900, "Name takes the rest");
            assert_eq!(path_in(900 + 199 + 405, 900), 900, "every text whole");
            assert_eq!(path_in(900 + 199 + 404, 900), 899, "the names first");
            assert_eq!(path_in(320 + 199 + 405, 900), 320, "just every name whole");
            assert_eq!(path_in(800, 900), 320, "the names cut short");
            assert_eq!(path_in(1_200, 1_600), 1_200 - 199 - 405, "an extreme path");
        }
        assert_eq!(fit_window(&[types], &name, 2_000), [(SortColumn::Type, 199)]);
    }

    /// The owner's home folder narrowed (2026-12-20): Name's names are
    /// long, its median 250 and most of them 330 wide, while Type shows
    /// "File folder" at 95 and its longest type at 199. Type is never cut
    /// while Name has more than its typical width: the room a narrower
    /// pane takes comes from Name first, down to its median, and only
    /// then from Type's room beyond "File folder". Size keeps its need.
    ///
    /// parity: VIEW-076
    #[test]
    fn name_gives_way_to_its_median_before_another_column_is_cut() {
        let others = [
            need_at(SortColumn::Modified, 128, 128, 128, 124),
            need_at(SortColumn::Type, 95, 194, 199, 70),
            need_at(SortColumn::Size, 70, 70, 70, 70),
        ];
        let name = need_at(SortColumn::Name, 250, 330, 405, 142);
        let name_width = |widths: &[(SortColumn, i32)], room: i32| {
            room - widths.iter().map(|(_, width)| width).sum::<i32>()
        };
        // The owner's narrow pane, 632 wide: Name keeps its median and
        // Type has the rest, all but its longest types whole.
        let widths = fit_window(&others, &name, 632);
        assert_eq!(
            widths,
            [
                (SortColumn::Modified, 128),
                (SortColumn::Type, 184),
                (SortColumn::Size, 70)
            ]
        );
        assert_eq!(name_width(&widths, 632), 250);
        // Exactly room for Name's median and every type.
        let widths = fit_window(&others, &name, 647);
        assert_eq!(widths[1], (SortColumn::Type, 199));
        assert_eq!(name_width(&widths, 647), 250);
        // 50 less: Type gives up room towards "File folder", Name keeps
        // its median.
        let widths = fit_window(&others, &name, 597);
        assert_eq!(widths[1], (SortColumn::Type, 149));
        assert_eq!(name_width(&widths, 597), 250);
        // Room only for the typical widths and Name's median: Type shows
        // "File folder", Name its median.
        let widths = fit_window(&others, &name, 543);
        assert_eq!(widths[1], (SortColumn::Type, 95));
        assert_eq!(name_width(&widths, 543), 250);
        // Less: Name gives way below its median before Type goes below
        // "File folder".
        let widths = fit_window(&others, &name, 500);
        assert_eq!(widths[1], (SortColumn::Type, 95));
        assert_eq!(name_width(&widths, 500), 207);
        // A wide pane: Name takes the rest.
        let widths = fit_window(&others, &name, 1_000);
        assert_eq!(widths[1], (SortColumn::Type, 199));
        assert_eq!(name_width(&widths, 1_000), 603);
        for room in (420..1_000).step_by(7) {
            let widths = fit_window(&others, &name, room);
            let cut = widths
                .iter()
                .zip(&others)
                .any(|((_, width), need)| *width < need.widest);
            assert!(
                !cut || name_width(&widths, room) <= name.typical,
                "a column cut while Name has {} in {room}",
                name_width(&widths, room)
            );
            assert!(widths
                .iter()
                .zip(&others)
                .all(|((_, width), need)| *width <= need.widest));
        }
    }

    /// Too narrow for the typical widths, Name gives way first, down to
    /// its narrowest, then the others shrink from their typical widths.
    ///
    /// parity: VIEW-076
    #[test]
    fn too_narrow_the_others_shrink_from_their_typical_widths() {
        let others = [
            need_at(SortColumn::Modified, 128, 128, 128, 108),
            need_at(SortColumn::Type, 120, 194, 199, 80),
        ];
        // 20 pixels short of 248 beside Name's 142: shares of 20 and 40
        // above the narrowest; the equal claim on the last pixel goes to
        // the first.
        let widths = fit_window(&others, &name(293, 142), 370);
        assert_eq!(widths, [(SortColumn::Modified, 121), (SortColumn::Type, 107)]);
    }

    /// With room to spare, every column gets the width it wants, and Name
    /// takes the rest.
    ///
    /// parity: VIEW-076
    #[test]
    fn with_room_every_column_gets_its_width_and_name_the_rest() {
        let others = [
            need(SortColumn::Modified, 150, 100),
            need(SortColumn::Type, 120, 80),
            need(SortColumn::Size, 110, 100),
        ];
        let widths = fit_window(&others, &name(142, 142), 1_000);
        assert_eq!(
            widths,
            [
                (SortColumn::Modified, 150),
                (SortColumn::Type, 120),
                (SortColumn::Size, 110)
            ]
        );
        let name = 1_000 - widths.iter().map(|(_, width)| width).sum::<i32>();
        assert_eq!(name, 620, "the room left is Name's");
    }

    /// Too narrow, Name gives up its room first, down to its narrowest;
    /// then the others shrink by shares of what they have above their
    /// narrowest, the widest the most, and the pixels add up exactly.
    ///
    /// parity: VIEW-076
    #[test]
    fn too_narrow_name_gives_way_first_then_the_widest_others() {
        let others = [
            need(SortColumn::Modified, 200, 100),
            need(SortColumn::Type, 130, 80),
            need(SortColumn::Size, 110, 100),
        ];
        // 440 wanted and Name's 142 fit 582 exactly: nothing shrinks.
        assert_eq!(
            fit_window(&others, &name(142, 142), 582),
            [
                (SortColumn::Modified, 200),
                (SortColumn::Type, 130),
                (SortColumn::Size, 110)
            ]
        );
        // 32 pixels short: shares of 100, 50 and 10 above the narrowest.
        let widths = fit_window(&others, &name(142, 142), 550);
        assert_eq!(
            widths,
            [
                (SortColumn::Modified, 180),
                (SortColumn::Type, 120),
                (SortColumn::Size, 108)
            ]
        );
        assert_eq!(widths.iter().map(|(_, width)| width).sum::<i32>(), 550 - 142);
        for ((_, width), need) in widths.iter().zip(&others) {
            assert!(*width >= need.narrowest && *width <= need.wanted);
        }
    }

    /// When even their narrowest widths leave Name too little, the
    /// columns keep their narrowest, never less, and the list scrolls.
    ///
    /// parity: VIEW-076
    #[test]
    fn never_narrower_than_a_columns_narrowest() {
        let others = [
            need(SortColumn::Modified, 200, 100),
            need(SortColumn::Type, 130, 80),
        ];
        assert_eq!(
            fit_window(&others, &name(142, 142), 200),
            [(SortColumn::Modified, 100), (SortColumn::Type, 80)]
        );
        // A column whose title is wider than its texts wants its title.
        let titled = [need(SortColumn::Extension, 90, 90)];
        assert_eq!(
            fit_window(&titled, &name(142, 142), 100),
            [(SortColumn::Extension, 90)]
        );
    }

    /// Size, measured as wide as its widest size at its narrowest too,
    /// never gives way: in a pane too narrow, the others shrink and Size
    /// keeps every size whole.
    ///
    /// parity: VIEW-076
    #[test]
    fn a_column_as_narrow_as_its_widest_text_never_gives_way() {
        let others = [
            need(SortColumn::Modified, 150, 100),
            need(SortColumn::Type, 130, 80),
            need(SortColumn::Size, 96, 96),
        ];
        let widths = fit_window(&others, &name(142, 142), 500);
        assert_eq!(widths[2], (SortColumn::Size, 96));
        assert_eq!(widths.iter().map(|(_, width)| width).sum::<i32>(), 500 - 142);
        let squeezed = fit_window(&others, &name(142, 142), 300);
        assert_eq!(
            squeezed,
            [
                (SortColumn::Modified, 100),
                (SortColumn::Type, 80),
                (SortColumn::Size, 96)
            ]
        );
    }

    /// The same columns and room always give the same widths, whatever
    /// the order of equal shares.
    ///
    /// parity: VIEW-076
    #[test]
    fn the_distribution_is_deterministic() {
        let others = [
            need(SortColumn::Modified, 150, 100),
            need(SortColumn::Type, 150, 100),
            need(SortColumn::Size, 150, 100),
        ];
        let first = fit_window(&others, &name(142, 142), 590);
        for _ in 0..10 {
            assert_eq!(fit_window(&others, &name(142, 142), 590), first);
        }
        // 2 pixels short among three equal shares: the first two give one.
        assert_eq!(
            first,
            [
                (SortColumn::Modified, 149),
                (SortColumn::Type, 149),
                (SortColumn::Size, 150)
            ]
        );
    }

    /// A pane one pixel wider never makes a column narrower, whether the
    /// columns shrink, Name grows or the others grow towards their
    /// widest; the pixels always add up to the room.
    ///
    /// parity: VIEW-076
    #[test]
    fn a_wider_pane_never_narrows_a_column() {
        let others = [
            need_at(SortColumn::Modified, 128, 140, 151, 101),
            need_at(SortColumn::Type, 95, 194, 233, 70),
            need_at(SortColumn::Size, 97, 103, 117, 91),
            need_at(SortColumn::Extension, 90, 97, 131, 83),
            need_at(SortColumn::FolderPath, 150, 210, 700, 140),
        ];
        let name = need_at(SortColumn::Name, 210, 293, 405, 142);
        let mut before = fit_window(&others, &name, 300);
        for room in 301..2_000 {
            let widths = fit_window(&others, &name, room);
            for ((column, width), (_, was)) in widths.iter().zip(&before) {
                assert!(
                    width >= was,
                    "{column:?} narrowed from {was} to {width} at {room}"
                );
            }
            let taken: i32 = widths.iter().map(|(_, width)| width).sum();
            let floor: i32 = others.iter().map(|need| need.narrowest).sum();
            if taken > floor {
                assert!(
                    room - taken >= name.narrowest,
                    "Name keeps its narrowest at {room}"
                );
            }
            before = widths;
        }
    }

    /// Widths an earlier version saved with a folder's view, the
    /// defaults of columns nobody touched, are not the user's; any other
    /// width is.
    ///
    /// parity: VIEW-076
    #[test]
    fn only_widths_other_than_the_defaults_are_the_users() {
        let defaults = ColumnWidths {
            modified: Some(176),
            file_type: Some(135),
            size: Some(104),
            ..ColumnWidths::default()
        };
        assert!(!has_widths_of_the_users(&defaults, 1.0, 104));
        assert!(!has_widths_of_the_users(&ColumnWidths::default(), 1.0, 104));
        let windows_name = ColumnWidths {
            name: Some(256),
            ..defaults.clone()
        };
        assert!(!has_widths_of_the_users(&windows_name, 1.0, 104));
        // Not 220, Date modified's default saved at 80% text.
        let dragged = ColumnWidths {
            modified: Some(230),
            ..defaults.clone()
        };
        assert!(has_widths_of_the_users(&dragged, 1.0, 104));
        let named = ColumnWidths {
            name: Some(400),
            ..defaults
        };
        assert!(has_widths_of_the_users(&named, 1.0, 104));
        // At 150% text, Date modified's default, 211 pixels, saves as
        // 141, which at 100% would be the user's.
        let large = ColumnWidths {
            modified: Some(141),
            ..ColumnWidths::default()
        };
        assert!(!has_widths_of_the_users(&large, 1.5, 104));
        assert!(
            !has_widths_of_the_users(&large, 1.0, 104),
            "saved at 150% text, read at 100%"
        );
        assert!(!has_widths_of_the_users(
            &ColumnWidths {
                modified: Some(176),
                ..ColumnWidths::default()
            },
            1.5,
            104
        ));
    }

    /// The defaults of earlier versions, and the defaults at any text
    /// size the app offers, are no widths of the user's either.
    ///
    /// parity: VIEW-076
    #[test]
    fn earlier_versions_defaults_at_any_text_size_are_not_the_users() {
        let web = ColumnWidths {
            modified: Some(152),
            file_type: Some(135),
            size: Some(78),
            ..ColumnWidths::default()
        };
        assert!(!has_widths_of_the_users(&web, 1.0, 104));
        assert!(!has_widths_of_the_users(&web, 2.0, 104));
        for percent in ox_core::settings::TEXT_SIZES {
            let scale = f64::from(percent) / 100.0;
            let modified =
                column_widths::scaled_default_width(SortColumn::Modified, scale).expect("a default");
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a small positive width"
            )]
            let at_100 = at_100(modified, scale) as u32;
            let saved = ColumnWidths {
                modified: Some(at_100),
                ..ColumnWidths::default()
            };
            assert!(
                !has_widths_of_the_users(&saved, 1.0, 104),
                "Date modified's default saved at {percent}%"
            );
        }
        let dragged = ColumnWidths {
            modified: Some(300),
            ..web
        };
        assert!(has_widths_of_the_users(&dragged, 1.0, 104));
    }

    /// In a small folder whose one long type the 95th percentile leaves
    /// out, room to spare beyond Name's own width goes to that column
    /// first, up to its widest text, and the rest to Name.
    ///
    /// parity: VIEW-076
    #[test]
    fn spare_room_shows_the_widest_texts_whole_before_name_grows() {
        let others = [
            need(SortColumn::Modified, 150, 100),
            need_to(SortColumn::Type, 120, 300, 80),
            need(SortColumn::Size, 110, 100),
        ];
        // Name wants 200: 1,000 leaves 420 to spare, more than Type lacks.
        assert_eq!(
            fit_window(&others, &name(200, 142), 1_000),
            [
                (SortColumn::Modified, 150),
                (SortColumn::Type, 300),
                (SortColumn::Size, 110)
            ]
        );
        // 650 leaves 70 to spare: all of it goes to Type.
        assert_eq!(
            fit_window(&others, &name(200, 142), 650),
            [
                (SortColumn::Modified, 150),
                (SortColumn::Type, 190),
                (SortColumn::Size, 110)
            ]
        );
        // Between Name's narrowest and its own width, as before: the
        // others keep their wanted widths and Name the rest.
        assert_eq!(
            fit_window(&others, &name(200, 142), 560),
            [
                (SortColumn::Modified, 150),
                (SortColumn::Type, 120),
                (SortColumn::Size, 110)
            ]
        );
    }

    /// Two columns lacking room share what is spare by what each lacks,
    /// the pixels adding up exactly.
    ///
    /// parity: VIEW-076
    #[test]
    fn spare_room_is_shared_by_what_each_column_lacks() {
        let others = [
            need_to(SortColumn::Modified, 150, 250, 100),
            need_to(SortColumn::Type, 120, 170, 80),
        ];
        // 31 to spare against 100 and 50 lacking: 20 + 10, one more to
        // the column that lacks the most.
        let widths = fit_window(&others, &name(200, 142), 501);
        assert_eq!(widths, [(SortColumn::Modified, 171), (SortColumn::Type, 130)]);
        assert_eq!(widths.iter().map(|(_, width)| width).sum::<i32>(), 501 - 200);
    }

    /// Saved widths count as untouched only when one text size, or one
    /// earlier version, explains them all: Date modified's 80% default
    /// beside Type's 100% one is a folder the user resized.
    ///
    /// parity: VIEW-076
    #[test]
    fn one_text_size_must_explain_every_saved_width() {
        let at_80 = ColumnWidths {
            modified: Some(220),
            file_type: Some(169),
            ..ColumnWidths::default()
        };
        assert!(!has_widths_of_the_users(&at_80, 1.0, 104), "all at 80%");
        let mixed = ColumnWidths {
            modified: Some(220),
            file_type: Some(135),
            ..ColumnWidths::default()
        };
        assert!(has_widths_of_the_users(&mixed, 1.0, 104), "80% and 100% mixed");
        let mixed_earlier = ColumnWidths {
            modified: Some(152),
            size: Some(104),
            file_type: Some(169),
            ..ColumnWidths::default()
        };
        assert!(
            has_widths_of_the_users(&mixed_earlier, 1.0, 104),
            "an earlier version's Date modified beside an 80% Type"
        );
    }
}
