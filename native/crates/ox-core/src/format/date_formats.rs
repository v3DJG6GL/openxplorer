// SPDX-License-Identifier: AGPL-3.0-only
//! The four formats dates and times are written in, as Windows names them
//! in Region > "Change formats": the short date and short time of the file
//! list, and the long date and long time of Properties.
//!
//! Each follows the user's regional format (`LC_TIME`, which KDE's
//! Formats and GNOME's Region settings set), as Windows Explorer follows
//! the user's Regional format, until Settings > Files & folders gives it
//! a pattern of the user's own, in Windows' syntax
//! ([`super::windows_pattern`]). A pattern applies to every view as soon
//! as it is set ([`set_date_formats`]); views compare
//! [`date_formats_generation`] to know when to write their dates again.
//!
//! In the regional format, month and weekday names come from that format,
//! as Windows takes them from its regional format whatever the display
//! language; in the C locale they come from the interface's language. The
//! desktop's 12-hour or 24-hour clock ([`super::ClockFormat`]) moves the
//! region's times; a custom time pattern says its own clock.

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock};

use glib::DateTime;

use super::locale_pattern::{self, ClockFormat, LocalePatterns};
use super::windows_pattern::{self, PatternError, PatternKind, Piece};

/// One of the four formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatKind {
    /// The file list's date: `26.11.2026`.
    ShortDate,
    /// Properties' date: `Donnerstag, 26. November 2026`.
    LongDate,
    /// The file list's time: `15:45`.
    ShortTime,
    /// Properties' time, with seconds: `15:45:07`.
    LongTime,
}

impl FormatKind {
    /// Every format, in the order Windows lists them.
    pub const ALL: [Self; 4] = [Self::ShortDate, Self::LongDate, Self::ShortTime, Self::LongTime];

    /// Whether the format writes a date or a time.
    pub fn pattern_kind(self) -> PatternKind {
        match self {
            Self::ShortDate | Self::LongDate => PatternKind::Date,
            Self::ShortTime | Self::LongTime => PatternKind::Time,
        }
    }

    /// The preference key the format is saved under.
    pub fn key(self) -> &'static str {
        match self {
            Self::ShortDate => "shortDateFormat",
            Self::LongDate => "longDateFormat",
            Self::ShortTime => "shortTimeFormat",
            Self::LongTime => "longTimeFormat",
        }
    }
}

/// The user's own patterns, in Windows' syntax; an empty one follows the
/// regional format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DateFormats {
    /// The short date, such as `dd.MM.yyyy`.
    pub short_date: String,
    /// The long date, such as `dddd, d. MMMM yyyy`.
    pub long_date: String,
    /// The short time, such as `HH:mm`.
    pub short_time: String,
    /// The long time, such as `HH:mm:ss`.
    pub long_time: String,
}

impl DateFormats {
    /// The pattern of `kind`.
    pub fn get(&self, kind: FormatKind) -> &str {
        match kind {
            FormatKind::ShortDate => &self.short_date,
            FormatKind::LongDate => &self.long_date,
            FormatKind::ShortTime => &self.short_time,
            FormatKind::LongTime => &self.long_time,
        }
    }
}

/// The user's patterns as `strftime` patterns; `None` follows the region.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct CustomPatterns {
    short_date: Option<String>,
    long_date: Option<String>,
    short_time: Option<String>,
    long_time: Option<String>,
}

impl CustomPatterns {
    /// Every format follows the region.
    const NONE: Self = Self {
        short_date: None,
        long_date: None,
        short_time: None,
        long_time: None,
    };

    /// `formats` translated; an empty or invalid pattern follows the
    /// region.
    pub(super) fn from_formats(formats: &DateFormats) -> Self {
        let translated = |kind: FormatKind| {
            let pattern = formats.get(kind);
            if pattern.is_empty() {
                return None;
            }
            windows_pattern::windows_to_strftime(pattern, kind.pattern_kind()).ok()
        };
        Self {
            short_date: translated(FormatKind::ShortDate),
            long_date: translated(FormatKind::LongDate),
            short_time: translated(FormatKind::ShortTime),
            long_time: translated(FormatKind::LongTime),
        }
    }
}

/// Patterns for formats that follow the region, for [`Formats::region`].
static NO_CUSTOM: CustomPatterns = CustomPatterns::NONE;

/// The patterns [`set_date_formats`] set last.
static CUSTOM: RwLock<CustomPatterns> = RwLock::new(CustomPatterns::NONE);

/// Counts the changes [`set_date_formats`] made.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Writes every later date and time in `formats`: each pattern given, and
/// the regional format for each empty one. An invalid pattern follows the
/// region too. Returns whether anything changed.
pub fn set_date_formats(formats: &DateFormats) -> bool {
    let custom = CustomPatterns::from_formats(formats);
    let mut current = CUSTOM.write().unwrap_or_else(PoisonError::into_inner);
    if *current == custom {
        return false;
    }
    *current = custom;
    GENERATION.fetch_add(1, Ordering::Relaxed);
    true
}

/// How many times [`set_date_formats`] changed the formats: a view that
/// wrote its dates at another count writes them again.
pub fn date_formats_generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Whether `pattern` may be saved as the format of `kind`: empty, which
/// follows the region, or a valid pattern.
///
/// # Errors
///
/// Why the pattern cannot be used.
pub fn check_date_format(pattern: &str, kind: FormatKind) -> Result<(), PatternError> {
    if pattern.is_empty() {
        return Ok(());
    }
    windows_pattern::parse(pattern, kind.pattern_kind()).map(|_| ())
}

/// Runs `write` with the formats in effect: the process's regional format,
/// the desktop's clock and the user's patterns.
pub(super) fn with_formats<R>(write: impl FnOnce(&Formats<'_>) -> R) -> R {
    let custom = CUSTOM.read().unwrap_or_else(PoisonError::into_inner);
    let formats = Formats {
        patterns: locale_pattern::current(),
        clock: super::clock_format(),
        custom: &custom,
    };
    write(&formats)
}

/// The patterns one date is written with.
#[derive(Debug, Clone, Copy)]
pub(super) struct Formats<'a> {
    /// The regional format's patterns.
    pub(super) patterns: &'a LocalePatterns,
    /// The clock the region's times are moved to.
    pub(super) clock: ClockFormat,
    /// The user's own patterns.
    pub(super) custom: &'a CustomPatterns,
}

impl<'a> Formats<'a> {
    /// The regional format's `patterns` on `clock`, without patterns of
    /// the user's own.
    pub(super) fn region(patterns: &'a LocalePatterns, clock: ClockFormat) -> Self {
        Self {
            patterns,
            clock,
            custom: &NO_CUSTOM,
        }
    }

    /// The short date's `strftime` pattern.
    pub(super) fn short_date(&self) -> &str {
        self.custom.short_date.as_deref().unwrap_or(&self.patterns.date)
    }

    /// The long date's pattern with its weekday, the user's or the
    /// region's; `None` when the interface's language writes it.
    pub(super) fn long_date(&self) -> Option<&str> {
        self.custom
            .long_date
            .as_deref()
            .or(self.patterns.long_date.as_deref())
    }

    /// The short time's pattern: the user's, or the region's clock time
    /// without seconds on the desktop's clock.
    pub(super) fn short_time(&self) -> Cow<'_, str> {
        match &self.custom.short_time {
            Some(pattern) => Cow::Borrowed(pattern),
            None => Cow::Owned(super::without_seconds(&self.patterns.time_on(self.clock))),
        }
    }

    /// The long time's pattern: the user's, or the region's clock time
    /// on the desktop's clock.
    pub(super) fn long_time(&self) -> Cow<'_, str> {
        match &self.custom.long_time {
            Some(pattern) => Cow::Borrowed(pattern),
            None => Cow::Owned(self.patterns.time_on(self.clock)),
        }
    }

    /// `time` written with the `strftime` `pattern`, with the regional
    /// format's month and weekday names, or the interface's in the C
    /// locale; spaces around it, as a missing AM/PM text leaves, go.
    pub(super) fn write(&self, time: &DateTime, pattern: &str) -> Option<String> {
        let text = if self.patterns.region {
            time.format(pattern).ok().map(String::from)
        } else {
            super::format_time(time, pattern)
        }?;
        let trimmed = text.trim();
        Some(if trimmed.len() == text.len() {
            text
        } else {
            trimmed.to_owned()
        })
    }
}

/// `time` in the format `kind` with `formats`.
pub(super) fn text_in(formats: &Formats<'_>, kind: FormatKind, time: &DateTime) -> Option<String> {
    match kind {
        FormatKind::ShortDate => formats.write(time, formats.short_date()),
        FormatKind::LongDate => super::explorer_text::long_date_with(time, None, formats),
        FormatKind::ShortTime => formats.write(time, &formats.short_time()),
        FormatKind::LongTime => formats.write(time, &formats.long_time()),
    }
}

/// Now, in the format `kind` as the regional format writes it, for
/// Settings' "Follow region" choice.
pub fn region_sample(kind: FormatKind) -> String {
    let Ok(now) = super::now_local() else {
        return String::new();
    };
    with_formats(|formats| {
        let region = Formats::region(formats.patterns, formats.clock);
        text_in(&region, kind, &now).unwrap_or_default()
    })
}

/// Now, written with `pattern`, in Windows' syntax, as the format `kind`:
/// the example Settings shows under a pattern being typed.
///
/// # Errors
///
/// Why the pattern cannot be used, also for an empty one.
pub fn pattern_sample(pattern: &str, kind: FormatKind) -> Result<String, PatternError> {
    let strftime = windows_pattern::windows_to_strftime(pattern, kind.pattern_kind())?;
    let Ok(now) = super::now_local() else {
        return Ok(String::new());
    };
    let custom = custom_with(kind, strftime);
    with_formats(|formats| {
        let formats = Formats {
            custom: &custom,
            ..*formats
        };
        Ok(text_in(&formats, kind, &now).unwrap_or_default())
    })
}

/// Patterns with only `kind` given, as `strftime`.
fn custom_with(kind: FormatKind, strftime: String) -> CustomPatterns {
    let mut custom = CustomPatterns::default();
    let slot = match kind {
        FormatKind::ShortDate => &mut custom.short_date,
        FormatKind::LongDate => &mut custom.long_date,
        FormatKind::ShortTime => &mut custom.short_time,
        FormatKind::LongTime => &mut custom.long_time,
    };
    *slot = Some(strftime);
    custom
}

/// The regional format's pattern of `kind` in Windows' syntax, such as
/// `dd.MM.yyyy`; empty when it has no Windows form.
pub fn region_pattern(kind: FormatKind) -> String {
    with_formats(|formats| {
        region_pieces(&Formats::region(formats.patterns, formats.clock), kind)
            .map(|pieces| windows_pattern::to_windows(&pieces))
            .unwrap_or_default()
    })
}

/// The region's pattern of `kind` in `formats`, as pieces.
fn region_pieces(formats: &Formats<'_>, kind: FormatKind) -> Option<Vec<Piece>> {
    let pattern: Cow<'_, str> = match kind {
        FormatKind::ShortDate => Cow::Borrowed(formats.short_date()),
        FormatKind::LongDate => formats.long_date().map_or_else(
            || Cow::Owned(super::explorer_text::interface_long_date()),
            Cow::Borrowed,
        ),
        FormatKind::ShortTime => formats.short_time(),
        FormatKind::LongTime => formats.long_time(),
    };
    windows_pattern::from_strftime(&pattern)
}

/// The patterns Settings offers for `kind` beside "Follow region", in
/// Windows' syntax, made from the regional format's own as Windows offers
/// variants of it: other padding and a two-digit year for the short date
/// (and ISO 8601), the long date without its weekday, and the other clocks
/// for times. The region's own pattern is not repeated.
pub fn format_presets(kind: FormatKind) -> Vec<String> {
    with_formats(|formats| presets_of(&Formats::region(formats.patterns, formats.clock), kind))
}

/// [`format_presets`] for the regional format in `formats`.
fn presets_of(formats: &Formats<'_>, kind: FormatKind) -> Vec<String> {
    let region = region_pieces(formats, kind).unwrap_or_default();
    let mut variants: Vec<Vec<Piece>> = Vec::new();
    match kind {
        FormatKind::ShortDate => {
            for width in [0, 2, 1] {
                let numbers = if width == 0 {
                    region.clone()
                } else {
                    windows_pattern::with_number_width(&region, width)
                };
                variants.push(windows_pattern::with_short_year(&numbers));
                variants.push(numbers);
            }
            if let Ok(iso) = windows_pattern::parse("yyyy-MM-dd", PatternKind::Date) {
                variants.push(iso);
            }
        }
        FormatKind::LongDate => variants.push(windows_pattern::without_weekday(&region)),
        FormatKind::ShortTime | FormatKind::LongTime => {
            for hour in [('H', 2), ('H', 1), ('h', 1), ('h', 2)] {
                variants.push(windows_pattern::with_hour(&region, hour));
            }
        }
    }
    let own = windows_pattern::to_windows(&region);
    let mut presets: Vec<String> = Vec::new();
    for variant in variants {
        let pattern = windows_pattern::to_windows(&variant);
        let usable = windows_pattern::parse(&pattern, kind.pattern_kind()).is_ok();
        if usable && pattern != own && !presets.contains(&pattern) {
            presets.push(pattern);
        }
    }
    presets
}

/// In which order a short date writes the day, the month and the year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateOrder {
    /// `11/26/2026`.
    MonthDayYear,
    /// `26.11.2026`.
    DayMonthYear,
    /// `2026-11-26`.
    YearMonthDay,
}

/// The order of the short date in effect, which a date typed into the
/// search box follows.
pub fn short_date_order() -> DateOrder {
    with_formats(|formats| order_of(formats.short_date()))
}

/// The order of the `strftime` short date `pattern`; month first when it
/// cannot be told.
pub(super) fn order_of(pattern: &str) -> DateOrder {
    let pieces = windows_pattern::from_strftime(pattern).unwrap_or_default();
    let at = |letter: char| {
        pieces.iter().position(|piece| match piece {
            Piece::Field('d', count) => letter == 'd' && *count <= 2,
            Piece::Field(field, _) => *field == letter,
            Piece::Literal(_) => false,
        })
    };
    match (at('d'), at('M'), at('y')) {
        (Some(day), Some(month), Some(year)) if year < day && year < month => DateOrder::YearMonthDay,
        (Some(day), Some(month), _) if day < month => DateOrder::DayMonthYear,
        _ => DateOrder::MonthDayYear,
    }
}

/// The Date modified texts of the 28th of each month of 2026 at 23:59,
/// which name every month and weekday: the widest of them is as wide as
/// a date column's text gets, in the formats in effect.
pub fn column_date_samples() -> Vec<String> {
    let zone = super::local_zone();
    let times = (1..=12).filter_map(|month| DateTime::new(&zone, 2026, month, 28, 23, 59, 59.0).ok());
    let times: Vec<DateTime> = times.collect();
    with_formats(|formats| {
        times
            .iter()
            .filter_map(|time| super::format_date_short_time_with(time, formats))
            .collect()
    })
}

/// `time` as a medium date, such as `26. Nov. 2026`: the regional
/// format's long date without its weekday and with the month abbreviated,
/// or `interface_pattern`, a `strftime` pattern in the interface's
/// language, where the region has no long date.
pub fn medium_date_text(time: &DateTime, interface_pattern: &str) -> Option<String> {
    with_formats(|formats| match &formats.patterns.medium_date {
        Some(pattern) => formats.write(time, pattern),
        None => super::format_time(time, interface_pattern),
    })
}

#[cfg(test)]
mod tests {
    use super::super::locale_pattern::LocaleSamples;
    use super::*;

    /// The patterns of `locale` from glibc's samples of the reference time.
    fn region(locale: &str, date: &str, time: &str, day_period: &str) -> LocalePatterns {
        LocalePatterns::from_samples(&LocaleSamples {
            date: date.to_owned(),
            time: time.to_owned(),
            day_period: day_period.to_owned(),
            zone: "CET".to_owned(),
            locale: locale.to_owned(),
        })
    }

    /// `de_CH`, as glibc 2.39 and `GLib` write the reference time. glibc's
    /// `de_CH` has no AM or PM text, so `GLib`'s `%p` writes its own `PM`,
    /// as it does for every locale without one.
    fn swiss() -> LocalePatterns {
        region("de_CH.UTF-8", "22.11.2033", "13:44:55", "PM")
    }

    /// `en_US`, as glibc 2.39 writes the reference time.
    fn american() -> LocalePatterns {
        region("en_US.UTF-8", "11/22/2033", "01:44:55 PM", "PM")
    }

    /// `en_GB`, as glibc 2.39 writes the reference time.
    fn british() -> LocalePatterns {
        region("en_GB.UTF-8", "22/11/33", "13:44:55", "pm")
    }

    /// Thursday, 26 November 2026, 15:45:07 UTC.
    fn november_26() -> DateTime {
        DateTime::from_utc(2026, 11, 26, 15, 45, 7.0).expect("a date")
    }

    /// `time` in each format with `formats`.
    fn texts(formats: &Formats<'_>, time: &DateTime) -> [String; 4] {
        FormatKind::ALL.map(|kind| text_in(formats, kind, time).unwrap_or_default())
    }

    /// The region's numbers and clock: `26.11.2026` and `15:45` in
    /// `de_CH`, `26/11/2026` in `en_GB`, `11/26/2026` and `3:45 PM` in
    /// `en_US`. The C library's names are the region's, so these use the
    /// test process's C locale names, which are English.
    ///
    /// parity: LOOK-026
    #[test]
    fn region_formats_follow_lc_time() {
        let time = november_26();
        let swiss = swiss();
        let [short_date, _, short_time, long_time] =
            texts(&Formats::region(&swiss, ClockFormat::Locale), &time);
        assert_eq!(
            (short_date.as_str(), short_time.as_str()),
            ("26.11.2026", "15:45")
        );
        assert_eq!(long_time, "15:45:07");
        let british = british();
        let [short_date, ..] = texts(&Formats::region(&british, ClockFormat::Locale), &time);
        assert_eq!(short_date, "26/11/2026");
        let american = american();
        let [short_date, _, short_time, long_time] =
            texts(&Formats::region(&american, ClockFormat::Locale), &time);
        assert_eq!(short_date, "11/26/2026");
        assert_eq!(
            (short_time.as_str(), long_time.as_str()),
            ("3:45 PM", "3:45:07 PM")
        );
        let c = LocalePatterns::c_locale();
        let [short_date, long_date, ..] = texts(&Formats::region(&c, ClockFormat::Locale), &time);
        assert_eq!(short_date, "11/26/2026", "the C locale, unchanged");
        assert_eq!(
            long_date, "Thursday, November 26, 2026",
            "the interface's long date"
        );
    }

    /// The region's long date: its order, and the weekday written as the
    /// region writes it (`Thursday` here, as the test process's C library
    /// runs in the C locale; `Donnerstag` in `de_CH`).
    ///
    /// parity: LOOK-026
    #[test]
    fn long_dates_take_the_regions_order() {
        let time = november_26();
        let long = |patterns: &LocalePatterns| {
            text_in(
                &Formats::region(patterns, ClockFormat::Locale),
                FormatKind::LongDate,
                &time,
            )
        };
        assert_eq!(long(&swiss()).as_deref(), Some("Thursday, 26. November 2026"));
        assert_eq!(long(&british()).as_deref(), Some("26 November 2026"));
        assert_eq!(long(&american()).as_deref(), Some("Thursday, November 26, 2026"));
        let medium = |patterns: &LocalePatterns| {
            let formats = Formats::region(patterns, ClockFormat::Locale);
            formats.write(&time, patterns.medium_date.as_deref()?)
        };
        assert_eq!(medium(&swiss()).as_deref(), Some("26. Nov 2026"));
        assert_eq!(medium(&american()).as_deref(), Some("Nov 26, 2026"));
    }

    /// A pattern of the user's own wins over the region's and over the
    /// desktop's clock; an empty or invalid one follows the region.
    ///
    /// parity: LOOK-026
    #[test]
    fn custom_patterns_override_the_region() {
        let time = november_26();
        let american = american();
        let custom = CustomPatterns::from_formats(&DateFormats {
            short_date: "dd.MM.yy".to_owned(),
            long_date: "d MMMM yyyy (ddd)".to_owned(),
            short_time: "HH'h'mm".to_owned(),
            long_time: "not a pattern".to_owned(),
        });
        let formats = Formats {
            patterns: &american,
            clock: ClockFormat::TwelveHour,
            custom: &custom,
        };
        let [short_date, long_date, short_time, long_time] = texts(&formats, &time);
        assert_eq!(short_date, "26.11.26", "a two-digit year the user asked for");
        assert_eq!(long_date, "26 November 2026 (Thu)");
        assert_eq!(short_time, "15h45", "the custom clock wins over the desktop's");
        assert_eq!(long_time, "3:45:07 PM", "an invalid pattern follows the region");
        assert_eq!(
            super::super::format_date_short_time_with(&time, &formats).as_deref(),
            Some("26.11.26 15h45")
        );
        assert_eq!(
            CustomPatterns::from_formats(&DateFormats::default()),
            CustomPatterns::NONE
        );
    }

    /// The presets are the region's pattern in other paddings, years and
    /// clocks, never the region's own again.
    #[test]
    fn presets_vary_the_regions_pattern() {
        let swiss = swiss();
        let presets = |kind| presets_of(&Formats::region(&swiss, ClockFormat::Locale), kind);
        assert_eq!(
            presets(FormatKind::ShortDate),
            ["dd.MM.yy", "d.M.yy", "d.M.yyyy", "yyyy-MM-dd"]
        );
        assert_eq!(presets(FormatKind::LongDate), ["d. MMMM yyyy"]);
        assert_eq!(presets(FormatKind::ShortTime), ["H:mm", "h:mm tt", "hh:mm tt"]);
        assert_eq!(
            presets(FormatKind::LongTime),
            ["H:mm:ss", "h:mm:ss tt", "hh:mm:ss tt"]
        );
        let american = american();
        let short_dates = presets_of(
            &Formats::region(&american, ClockFormat::Locale),
            FormatKind::ShortDate,
        );
        assert_eq!(short_dates, ["M/d/yy", "MM/dd/yy", "MM/dd/yyyy", "yyyy-MM-dd"]);
    }

    /// The day comes first in a short date that writes it first.
    #[test]
    fn the_short_date_tells_its_order() {
        assert_eq!(order_of("%d.%m.%Y"), DateOrder::DayMonthYear);
        assert_eq!(order_of("%-m/%-d/%Y"), DateOrder::MonthDayYear);
        assert_eq!(order_of("%Y-%m-%d"), DateOrder::YearMonthDay);
        assert_eq!(order_of("%Y年%m月%d日"), DateOrder::YearMonthDay);
        assert_eq!(order_of("%a %d %b %y"), DateOrder::DayMonthYear);
        assert_eq!(order_of("%j"), DateOrder::MonthDayYear);
    }

    /// Empty follows the region and may be saved; a broken pattern may not.
    #[test]
    fn only_valid_patterns_may_be_saved() {
        assert_eq!(check_date_format("", FormatKind::ShortDate), Ok(()));
        assert_eq!(check_date_format("dd.MM.yyyy", FormatKind::ShortDate), Ok(()));
        assert!(check_date_format("dd.MM.yyyy", FormatKind::ShortTime).is_err());
        assert!(check_date_format("dd 'x", FormatKind::LongDate).is_err());
    }
}
