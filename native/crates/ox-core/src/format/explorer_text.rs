// SPDX-License-Identifier: AGPL-3.0-only
//! Sizes, counts and dates as Windows 11's Properties window writes them:
//! `314 KB (322,003 bytes)`, `64 Files, 40 Folders` and
//! `Tuesday, October 20, 2026, 14:24:52`, always with the weekday for
//! Created and Modified, and with `Today` in place of the weekday for
//! today's date in Accessed.

use glib::DateTime;

use super::date_formats::Formats;
use super::SIZE_UNITS;

/// The long date after the weekday, as the user's language orders it.
const LONG_DATE: &str = crate::i18n::message_id("%B %-d, %Y");

/// `314 KB (322,003 bytes)`: the short size with three significant
/// digits, truncated as Explorer truncates them, then every byte.
pub fn exact_size_text(bytes: u64) -> String {
    let pattern = crate::i18n::ngettext("{short} ({bytes} byte)", "{short} ({bytes} bytes)", bytes);
    // The byte count stays with its unit; the short size joins its own.
    let pattern = pattern.replace("{bytes} ", "{bytes}\u{a0}");
    crate::i18n::format_message(
        &pattern,
        &[("short", &short_size(bytes)), ("bytes", &grouped(bytes))],
    )
}

/// A size as Explorer writes it in Properties before the parenthesis and
/// in its status bar: `1 byte`, `912 bytes`, `1.50 KB`, `15.4 MB`, `314
/// KB`. A size from 1000 of a unit up is written in the next unit (`0.97
/// MB`), as Explorer writes it, so it never has four digits. The status
/// bar, the details pane and an item's tooltip all write a size with it,
/// so one file has one size wherever it is shown outside the Size column.
pub fn short_size(bytes: u64) -> String {
    short_size_with(bytes, &Separators::current())
}

/// [`short_size`] with `separators`.
fn short_size_with(bytes: u64, separators: &Separators) -> String {
    let Some(unit) = SIZE_UNITS
        .iter()
        .rev()
        .find(|unit| u128::from(bytes) * 1024 >= u128::from(unit.bytes) * 1000)
        .filter(|_| bytes >= 1024)
    else {
        let pattern = crate::i18n::ngettext("{bytes} byte", "{bytes} bytes", bytes);
        return crate::i18n::format_message(
            &unbreakable(&pattern),
            &[("bytes", &grouped_with(bytes, &separators.thousands))],
        );
    };
    let symbol = crate::i18n::gettext_static(unit.symbol);
    let hundredths = u128::from(bytes) * 100 / u128::from(unit.bytes);
    let point = &separators.decimal;
    let value = if hundredths < 1000 {
        format!("{}{point}{:02}", hundredths / 100, hundredths % 100)
    } else if hundredths < 10_000 {
        format!("{}{point}{}", hundredths / 100, hundredths % 100 / 10)
    } else {
        (hundredths / 100).to_string()
    };
    let pattern = crate::i18n::gettext("{value} {unit}");
    crate::i18n::format_message(&unbreakable(&pattern), &[("value", &value), ("unit", symbol)])
}

/// `pattern`, the translation of a number and its unit such as
/// `{value} {unit}` or `{bytes} bytes`, with each space a no-break space,
/// so the number and its unit never wrap onto separate lines.
pub(crate) fn unbreakable(pattern: &str) -> String {
    pattern.replace(' ', "\u{a0}")
}

/// The decimal point and the thousands separator numbers are written
/// with. They come from the user's language, as its translators write
/// them; everything that writes a number takes them from here, so one
/// place changes when the C library's locale data is used instead.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Separators {
    decimal: String,
    thousands: String,
}

impl Separators {
    /// The separators of the user's language: `.` and `,` in English.
    fn current() -> Self {
        Self {
            decimal: crate::i18n::pgettext("decimal separator", "."),
            thousands: crate::i18n::pgettext("thousands separator", ","),
        }
    }
}

/// `27.5 GB free of 251 GB`: how much of a drive is free, in Explorer's
/// short sizes, as This PC writes it under a drive and the drive's
/// Properties under its ring. Both write it here, so a drive has one
/// capacity wherever it is shown.
pub fn free_of_text(free: u64, size: u64) -> String {
    crate::i18n::format_message(
        "{free} free of {size}",
        &[("free", &short_size(free)), ("size", &short_size(size))],
    )
}

/// `1,234,567 bytes`, or `1 byte`: every byte, with the user's thousands
/// separator, as Properties writes a drive's space.
pub fn exact_bytes(bytes: u64) -> String {
    let pattern = crate::i18n::ngettext("{bytes} byte", "{bytes} bytes", bytes);
    crate::i18n::format_message(&unbreakable(&pattern), &[("bytes", &grouped(bytes))])
}

/// `1234567` as `1,234,567`, with the user's thousands separator.
pub fn grouped(value: u64) -> String {
    grouped_with(value, &Separators::current().thousands)
}

/// `value` in groups of three digits separated by `separator`.
fn grouped_with(value: u64, separator: &str) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3 * separator.len());
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push_str(separator);
        }
        text.push(digit);
    }
    text
}

/// `64 Files, 40 Folders`, as Explorer's Contains row says it, plural
/// even for one.
pub fn contents_text(files: u64, folders: u64) -> String {
    crate::i18n::format_message(
        "{files} Files, {folders} Folders",
        &[("files", &grouped(files)), ("folders", &grouped(folders))],
    )
}

/// `Tuesday, October 20, 2026, 14:24:52` for `time` seen at `now`, with
/// `Today` or `Yesterday` for the weekday of those days, and the long time
/// in `formats`: the Accessed row's text.
pub(super) fn long_date_time_with(time: &DateTime, now: &DateTime, formats: &Formats<'_>) -> Option<String> {
    let yesterday = now.add_days(-1).ok()?;
    let day = if time.ymd() == now.ymd() {
        Some(crate::i18n::gettext("Today"))
    } else if time.ymd() == yesterday.ymd() {
        Some(crate::i18n::gettext("Yesterday"))
    } else {
        None
    };
    day_date_time(day.as_deref(), time, formats)
}

/// `Monday, November 9, 2026, 4:02:34 PM` for `time`, always with its
/// weekday, even today and yesterday, and the long time in `formats`: the
/// Created and Modified rows' text, as Windows 11's Properties window
/// writes them.
pub(super) fn weekday_date_time_with(time: &DateTime, formats: &Formats<'_>) -> Option<String> {
    day_date_time(None, time, formats)
}

/// The long date of `time` and its long time. The long date is the
/// user's or the region's, whose weekday `day_word` replaces when given,
/// then a comma and the time, as Windows writes Properties' dates; or, in
/// the C locale, the interface's `{day}, {date}, {clock}`.
fn day_date_time(day_word: Option<&str>, time: &DateTime, formats: &Formats<'_>) -> Option<String> {
    let clock = formats.write(time, &formats.long_time())?;
    if formats.long_date().is_some() {
        let date = long_date_with(time, day_word, formats)?;
        return Some(format!("{date}, {clock}"));
    }
    let day = match day_word {
        Some(word) => word.to_owned(),
        None => super::format_time(time, "%A")?,
    };
    let date = super::format_time(time, &crate::i18n::gettext(LONG_DATE))?;
    Some(crate::i18n::format_message(
        "{day}, {date}, {clock}",
        &[("day", &day), ("date", &date), ("clock", &clock)],
    ))
}

/// The long date of `time` in `formats`, with `day_word` in place of the
/// weekday when given: the user's or the region's long date, else
/// [`interface_long_date`].
pub(super) fn long_date_with(
    time: &DateTime,
    day_word: Option<&str>,
    formats: &Formats<'_>,
) -> Option<String> {
    let pattern = formats
        .long_date()
        .map_or_else(interface_long_date, str::to_owned);
    let pattern = match day_word {
        Some(word) => with_day_word(&pattern, word),
        None => pattern,
    };
    formats.write(time, &pattern)
}

/// The long date in the interface's language, with its weekday: `%A, %B
/// %-d, %Y` in English.
pub(super) fn interface_long_date() -> String {
    format!("%A, {}", crate::i18n::gettext(LONG_DATE))
}

/// `pattern` with each weekday (`%A`, or `%a` abbreviated) replaced by
/// `word`, such as "Today"; a literal `%%` stays. A pattern without a
/// weekday, such as `en_GB`'s `%d %B %Y`, gets `word` and a comma in front,
/// so Today and Yesterday are still said: "Today, 05 March 2026".
fn with_day_word(pattern: &str, word: &str) -> String {
    let word = word.replace('%', "%%");
    let mut written = String::with_capacity(pattern.len() + word.len());
    let mut replaced = false;
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            written.push(character);
            continue;
        }
        match characters.next() {
            Some('A' | 'a') => {
                written.push_str(&word);
                replaced = true;
            }
            Some(other) => {
                written.push('%');
                written.push(other);
            }
            None => written.push('%'),
        }
    }
    if replaced {
        written
    } else {
        format!("{word}, {written}")
    }
}

#[cfg(test)]
mod tests {
    use super::super::locale_pattern::{ClockFormat, LocalePatterns};
    use super::*;

    /// A number and its unit never wrap apart: a no-break space joins them,
    /// so a narrow Details pane never shows "251" with "GB" on the next
    /// line. Other spaces still let a long value wrap.
    #[test]
    fn numbers_and_units_are_joined_by_a_no_break_space() {
        let joined = '\u{a0}';
        assert_eq!(short_size(2_048), format!("2.00{joined}KB"));
        assert_eq!(short_size(20), format!("20{joined}bytes"));
        assert_eq!(short_size(1), format!("1{joined}byte"));
        assert_eq!(
            free_of_text(29_313_744_896, 269_509_197_824),
            format!("27.3{joined}GB free of 251{joined}GB")
        );
        assert_eq!(
            exact_size_text(322_003),
            format!("314{joined}KB (322,003{joined}bytes)")
        );
        assert_eq!(exact_bytes(1_234_567), format!("1,234,567{joined}bytes"));
        assert_eq!(
            super::super::column_size_text(Some(2_345 * 1024)),
            format!("2,345{joined}KB")
        );
    }

    /// The size reads as Explorer's: three significant digits, truncated,
    /// and every byte in brackets.
    ///
    /// parity: PROP-003
    #[test]
    fn sizes_read_as_explorer_writes_them() {
        assert_eq!(exact_size_text(322_003), "314\u{a0}KB (322,003\u{a0}bytes)");
        assert_eq!(exact_size_text(323_584), "316\u{a0}KB (323,584\u{a0}bytes)");
        assert_eq!(
            exact_size_text(16_154_811),
            "15.4\u{a0}MB (16,154,811\u{a0}bytes)"
        );
        assert_eq!(
            exact_size_text(16_281_600),
            "15.5\u{a0}MB (16,281,600\u{a0}bytes)"
        );
        assert_eq!(exact_size_text(1_536), "1.50\u{a0}KB (1,536\u{a0}bytes)");
        assert_eq!(exact_size_text(20), "20\u{a0}bytes (20\u{a0}bytes)");
        assert_eq!(exact_size_text(0), "0\u{a0}bytes (0\u{a0}bytes)");
        assert_eq!(exact_size_text(1_023_999), "999\u{a0}KB (1,023,999\u{a0}bytes)");
        assert_eq!(exact_size_text(1_024_000), "0.97\u{a0}MB (1,024,000\u{a0}bytes)");
    }

    /// One byte is written in the singular, as every other count is.
    ///
    /// parity: PROP-003
    #[test]
    fn one_byte_is_one_byte() {
        assert_eq!(short_size(1), "1\u{a0}byte");
        assert_eq!(short_size(0), "0\u{a0}bytes");
        assert_eq!(short_size(2), "2\u{a0}bytes");
        assert_eq!(exact_size_text(1), "1\u{a0}byte (1\u{a0}byte)");
    }

    /// Numbers take the language's separators: a German translation's
    /// `,` and `.` give `15,4 MB (16.154.811 bytes)`.
    ///
    /// parity: PROP-003
    #[test]
    fn sizes_take_the_languages_separators() {
        let german = Separators {
            decimal: ",".to_owned(),
            thousands: ".".to_owned(),
        };
        assert_eq!(short_size_with(16_154_811, &german), "15,4\u{a0}MB");
        assert_eq!(short_size_with(1_536, &german), "1,50\u{a0}KB");
        assert_eq!(grouped_with(16_154_811, &german.thousands), "16.154.811");
        assert_eq!(grouped_with(1_234_567, "\u{202f}"), "1\u{202f}234\u{202f}567");
        assert_eq!(
            Separators::current(),
            Separators {
                decimal: ".".to_owned(),
                thousands: ",".to_owned()
            },
            "English without a translation"
        );
    }

    /// parity: PROP-004
    #[test]
    fn contents_count_files_and_folders_as_explorer_does() {
        assert_eq!(contents_text(64, 40), "64 Files, 40 Folders");
        assert_eq!(contents_text(1, 0), "1 Files, 0 Folders");
        assert_eq!(contents_text(12_345, 1), "12,345 Files, 1 Folders");
    }

    /// The long date names the weekday, or Today and Yesterday, and keeps
    /// the seconds.
    ///
    /// parity: PROP-003
    #[test]
    fn long_dates_read_as_explorer_writes_them() {
        let twenty_four = LocalePatterns {
            date: "%m/%d/%Y".to_owned(),
            time: "%H:%M:%S".to_owned(),
            has_day_period: false,
            ..LocalePatterns::c_locale()
        };
        let at = |month, day, hour| DateTime::from_utc(2026, month, day, hour, 24, 52.0).expect("a date");
        let now = at(10, 31, 16);
        let formats = Formats::region(&twenty_four, ClockFormat::Locale);
        let text = |time: &DateTime| long_date_time_with(time, &now, &formats);
        assert_eq!(
            text(&at(10, 20, 14)).as_deref(),
            Some("Tuesday, October 20, 2026, 14:24:52")
        );
        assert_eq!(
            text(&at(10, 31, 9)).as_deref(),
            Some("Today, October 31, 2026, 09:24:52")
        );
        assert_eq!(
            text(&at(10, 30, 9)).as_deref(),
            Some("Yesterday, October 30, 2026, 09:24:52")
        );
    }

    /// A long date without a weekday still says Today and Yesterday, in
    /// front of the date, and a date before them has no word added.
    ///
    /// parity: LOOK-026
    #[test]
    fn a_long_date_without_a_weekday_still_says_today() {
        let british = LocalePatterns {
            date: "%d/%m/%Y".to_owned(),
            time: "%H:%M:%S".to_owned(),
            has_day_period: false,
            long_date: Some("%d %B %Y".to_owned()),
            ..LocalePatterns::c_locale()
        };
        let at = |month, day, hour| DateTime::from_utc(2026, month, day, hour, 24, 52.0).expect("a date");
        let now = at(3, 5, 16);
        let formats = Formats::region(&british, ClockFormat::Locale);
        let text = |time: &DateTime| long_date_time_with(time, &now, &formats);
        assert_eq!(
            text(&at(3, 5, 9)).as_deref(),
            Some("Today, 05 March 2026, 09:24:52")
        );
        assert_eq!(
            text(&at(3, 4, 9)).as_deref(),
            Some("Yesterday, 04 March 2026, 09:24:52")
        );
        assert_eq!(text(&at(3, 1, 9)).as_deref(), Some("01 March 2026, 09:24:52"));
        assert_eq!(
            with_day_word("%a %d %B", "Today"),
            "Today %d %B",
            "the short weekday"
        );
        assert_eq!(with_day_word("%%A %d", "Today"), "Today, %%A %d", "a literal %A");
    }

    /// Created and Modified always name the weekday, even for today and
    /// yesterday, as Windows 11's Properties window writes them, on a
    /// 12-hour clock and on a 24-hour clock.
    ///
    /// parity: PROP-038
    #[test]
    fn created_and_modified_always_name_the_weekday() {
        let twelve_hour = LocalePatterns {
            date: "%-m/%-d/%Y".to_owned(),
            time: "%-I:%M:%S %p".to_owned(),
            has_day_period: true,
            ..LocalePatterns::c_locale()
        };
        let at = |year, month, day, hour, minute, second: f64| {
            DateTime::from_utc(year, month, day, hour, minute, second).expect("a date")
        };
        let text =
            |time: &DateTime, clock| weekday_date_time_with(time, &Formats::region(&twelve_hour, clock));
        let cases = [
            (
                at(2026, 11, 9, 16, 2, 34.0),
                "Monday, November 9, 2026, 4:02:34 PM",
            ),
            (
                at(2026, 11, 8, 16, 38, 11.0),
                "Sunday, November 8, 2026, 4:38:11 PM",
            ),
            (
                at(2026, 11, 4, 16, 38, 11.0),
                "Wednesday, November 4, 2026, 4:38:11 PM",
            ),
            (at(2025, 3, 14, 9, 30, 0.0), "Friday, March 14, 2025, 9:30:00 AM"),
        ];
        for (time, expected) in &cases {
            assert_eq!(text(time, ClockFormat::Locale).as_deref(), Some(*expected));
        }
        assert_eq!(
            text(&cases[0].0, ClockFormat::TwentyFourHour).as_deref(),
            Some("Monday, November 9, 2026, 16:02:34"),
            "the 24-hour choice is kept"
        );
    }
}
