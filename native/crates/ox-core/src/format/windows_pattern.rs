// SPDX-License-Identifier: AGPL-3.0-only
//! Date and time patterns in Windows' syntax, as Settings › Time & language
//! › Region › Change formats and the Control Panel's "Customize Format"
//! dialog take them, translated to the `strftime` form `glib::DateTime`
//! writes.
//!
//! The letters are Windows' (`GetDateFormatEx` and `GetTimeFormatEx`, "Day,
//! Month, Year, and Era Format Pictures" and "Hour, Minute, and Second
//! Format Pictures" on learn.microsoft.com): `d`, `dd`, `ddd`, `dddd` for
//! the day and the weekday, `M`, `MM`, `MMM`, `MMMM` for the month, `yy`
//! and `yyyy` for the year, `H`, `HH`, `h`, `hh`, `m`, `mm`, `s`, `ss` for
//! the clock and `tt` for AM or PM. Text in single quotes is written as it
//! is, and inside it two single quotes write one, as Windows reads them
//! (Wine's `get_pattern_len` and `get_date_format` read them the same way):
//! `'o''clock'` writes `o'clock`, `''''` writes one quote, and `''` on
//! its own is empty quoted text that writes nothing. Any other character but an ASCII
//! letter is written as it is too, as Windows writes the separators; an
//! unquoted letter Windows has no meaning for is refused here, so a typo
//! never shows as text. A date pattern takes only date letters and a time
//! pattern only clock letters, as each of Windows' fields does.
//!
//! `MMMM` is the month's name as written in a date with a day (`%B`, the
//! genitive in Slavic languages, as Windows writes it), and on its own
//! (`%OB`) in a pattern without a day number, as in `MMMM yyyy`.

/// The longest pattern accepted, in characters: Windows' own limit for a
/// date or time format (`LOCALE_SSHORTDATE` and the others allow 80).
pub const MAX_PATTERN_CHARS: usize = 80;

/// Whether a pattern writes a date or a clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternKind {
    /// Days, months, years and weekdays: `d`, `M` and `y`.
    Date,
    /// Hours, minutes, seconds and AM or PM: `H`, `h`, `m`, `s` and `t`.
    Time,
}

/// Why a typed pattern cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternError {
    /// Nothing was typed.
    Empty,
    /// Longer than [`MAX_PATTERN_CHARS`].
    TooLong,
    /// A quote opens text that no quote closes.
    OpenQuote,
    /// Letters that are no pattern, such as `Q` or `yyy`, outside quotes.
    UnknownLetters(String),
    /// Clock letters in a date pattern, such as `HH`.
    TimeInDate(String),
    /// Date letters in a time pattern, such as `dd`.
    DateInTime(String),
    /// No letter that writes a part of the date or time.
    NoField,
    /// A line break, tab or other control character.
    ControlCharacter,
    /// A character that turns the direction of the text around, such as
    /// U+202E RIGHT-TO-LEFT OVERRIDE, which would make the dates around it
    /// read differently from what they are.
    DirectionCharacter,
}

impl PatternError {
    /// What Settings says under the field, in the interface's language.
    pub fn message(&self) -> String {
        match self {
            Self::Empty => crate::i18n::gettext("Type a pattern, such as dd.MM.yyyy."),
            Self::TooLong => crate::i18n::gettext("The pattern is too long."),
            Self::OpenQuote => crate::i18n::gettext("A quote (') opens text that no quote closes."),
            Self::UnknownLetters(letters) => crate::i18n::format_message(
                "“{letters}” is not a pattern. Put other text in single quotes.",
                &[("letters", letters)],
            ),
            Self::TimeInDate(letters) => crate::i18n::format_message(
                "“{letters}” is part of a time, not a date.",
                &[("letters", letters)],
            ),
            Self::DateInTime(letters) => crate::i18n::format_message(
                "“{letters}” is part of a date, not a time.",
                &[("letters", letters)],
            ),
            Self::NoField => crate::i18n::gettext("The pattern writes nothing of the date or time."),
            Self::ControlCharacter => crate::i18n::gettext("The pattern holds a line break or tab."),
            Self::DirectionCharacter => {
                crate::i18n::gettext("The pattern holds a character that changes the direction of text.")
            }
        }
    }
}

impl std::fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message())
    }
}

impl std::error::Error for PatternError {}

/// One part of a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Piece {
    /// A pattern letter and how many times it is repeated: `('d', 2)` is
    /// `dd`.
    Field(char, usize),
    /// Text written as it is.
    Literal(String),
}

/// Whether `letter` is one of Windows' date letters.
fn is_date_letter(letter: char) -> bool {
    matches!(letter, 'd' | 'M' | 'y')
}

/// Whether `letter` is one of Windows' clock letters.
fn is_time_letter(letter: char) -> bool {
    matches!(letter, 'H' | 'h' | 'm' | 's' | 't')
}

/// Whether `letter` repeated `count` times is a pattern this app writes.
fn is_known_field(letter: char, count: usize) -> bool {
    match letter {
        'd' | 'M' => (1..=4).contains(&count),
        'y' => matches!(count, 2 | 4),
        'H' | 'h' | 'm' | 's' => (1..=2).contains(&count),
        't' => count == 2,
        _ => false,
    }
}

/// Reads `pattern`, in Windows' syntax, as a pattern of `kind`.
///
/// # Errors
///
/// Why the pattern cannot be used: see [`PatternError`].
pub(super) fn parse(pattern: &str, kind: PatternKind) -> Result<Vec<Piece>, PatternError> {
    if pattern.trim().is_empty() {
        return Err(PatternError::Empty);
    }
    if pattern.chars().count() > MAX_PATTERN_CHARS {
        return Err(PatternError::TooLong);
    }
    if pattern.contains(char::is_control) {
        return Err(PatternError::ControlCharacter);
    }
    if pattern.contains(is_direction_override) {
        return Err(PatternError::DirectionCharacter);
    }
    let mut pieces = Vec::new();
    let mut characters = pattern.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '\'' {
            let mut text = String::new();
            loop {
                match characters.next() {
                    None => return Err(PatternError::OpenQuote),
                    Some('\'') if characters.peek() == Some(&'\'') => {
                        characters.next();
                        text.push('\'');
                    }
                    Some('\'') => break,
                    Some(other) => text.push(other),
                }
            }
            push_literal(&mut pieces, &text);
            continue;
        }
        if !character.is_ascii_alphabetic() {
            push_literal(&mut pieces, character.encode_utf8(&mut [0; 4]));
            continue;
        }
        let mut count = 1;
        while characters.peek() == Some(&character) {
            characters.next();
            count += 1;
        }
        let letters = character.to_string().repeat(count);
        if !is_known_field(character, count) {
            return Err(PatternError::UnknownLetters(letters));
        }
        match kind {
            PatternKind::Date if is_time_letter(character) => return Err(PatternError::TimeInDate(letters)),
            PatternKind::Time if is_date_letter(character) => return Err(PatternError::DateInTime(letters)),
            _ => pieces.push(Piece::Field(character, count)),
        }
    }
    if !pieces.iter().any(|piece| matches!(piece, Piece::Field(..))) {
        return Err(PatternError::NoField);
    }
    Ok(pieces)
}

/// Whether `character` overrides or isolates the direction of text: the
/// embeddings and overrides U+202A to U+202E and the isolates U+2066 to
/// U+2069.
fn is_direction_override(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Appends `text` to `pieces`, joined to a literal before it.
fn push_literal(pieces: &mut Vec<Piece>, text: &str) {
    if let Some(Piece::Literal(last)) = pieces.last_mut() {
        last.push_str(text);
    } else if !text.is_empty() {
        pieces.push(Piece::Literal(text.to_owned()));
    }
}

/// `pieces` as a `strftime` pattern for `glib::DateTime::format`.
pub(super) fn to_strftime(pieces: &[Piece]) -> String {
    let has_day_number = pieces
        .iter()
        .any(|piece| matches!(piece, Piece::Field('d', 1 | 2)));
    let mut pattern = String::new();
    for piece in pieces {
        match piece {
            Piece::Literal(text) => pattern.push_str(&text.replace('%', "%%")),
            Piece::Field(letter, count) => pattern.push_str(conversion(*letter, *count, has_day_number)),
        }
    }
    pattern
}

/// The `strftime` conversion of a field; `has_day_number` chooses the
/// month's name inside a date (`%B`) or on its own (`%OB`).
fn conversion(letter: char, count: usize, has_day_number: bool) -> &'static str {
    match (letter, count) {
        ('d', 1) => "%-d",
        ('d', 2) => "%d",
        ('d', 3) => "%a",
        ('d', _) => "%A",
        ('M', 1) => "%-m",
        ('M', 2) => "%m",
        ('M', 3) => "%b",
        ('M', _) if has_day_number => "%B",
        ('M', _) => "%OB",
        ('y', 2) => "%y",
        ('y', _) => "%Y",
        ('H', 1) => "%-H",
        ('H', _) => "%H",
        ('h', 1) => "%-I",
        ('h', _) => "%I",
        ('m', 1) => "%-M",
        ('m', _) => "%M",
        ('s', 1) => "%-S",
        ('s', _) => "%S",
        _ => "%p",
    }
}

/// `pattern`, in Windows' syntax, as a `strftime` pattern.
///
/// # Errors
///
/// Why the pattern cannot be used: see [`PatternError`].
pub fn windows_to_strftime(pattern: &str, kind: PatternKind) -> Result<String, PatternError> {
    parse(pattern, kind).map(|pieces| to_strftime(&pieces))
}

/// Reads a `strftime` pattern of the kind this app derives from the
/// locale (`%d.%m.%Y`, `%-I:%M:%S %p`) back into pieces; `None` for a
/// conversion Windows' syntax has no letter for.
pub(super) fn from_strftime(pattern: &str) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut characters = pattern.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            push_literal(&mut pieces, character.encode_utf8(&mut [0; 4]));
            continue;
        }
        let mut next = characters.next()?;
        let unpadded = next == '-';
        if unpadded {
            next = characters.next()?;
        }
        if next == 'O' {
            next = characters.next()?;
            if next != 'B' {
                return None;
            }
        }
        let width = |padded: usize| if unpadded { 1 } else { padded };
        let field = match next {
            '%' => {
                push_literal(&mut pieces, "%");
                continue;
            }
            'd' => ('d', width(2)),
            'e' => ('d', 1),
            'a' => ('d', 3),
            'A' => ('d', 4),
            'm' => ('M', width(2)),
            'b' | 'h' => ('M', 3),
            'B' => ('M', 4),
            'y' => ('y', 2),
            'Y' => ('y', 4),
            'H' => ('H', width(2)),
            'k' => ('H', 1),
            'I' => ('h', width(2)),
            'l' => ('h', 1),
            'M' => ('m', width(2)),
            'S' => ('s', width(2)),
            'p' | 'P' => ('t', 2),
            _ => return None,
        };
        pieces.push(Piece::Field(field.0, field.1));
    }
    Some(pieces)
}

/// `pieces` in Windows' syntax: text with ASCII letters or quotes is
/// quoted, as Windows quotes it.
pub(super) fn to_windows(pieces: &[Piece]) -> String {
    let mut pattern = String::new();
    for piece in pieces {
        match piece {
            Piece::Field(letter, count) => pattern.push_str(&letter.to_string().repeat(*count)),
            Piece::Literal(text) if text.contains(|c: char| c.is_ascii_alphabetic() || c == '\'') => {
                pattern.push('\'');
                pattern.push_str(&text.replace('\'', "''"));
                pattern.push('\'');
            }
            Piece::Literal(text) => pattern.push_str(text),
        }
    }
    pattern
}

/// `pieces` without the weekday (`ddd` or `dddd`) and the separator that
/// joined it to the rest, the month's name abbreviated and the day without
/// a leading zero: the medium date of a long date, `d. MMM yyyy` for
/// `dddd, d. MMMM yyyy` and `d MMM yyyy` for `en_GB`'s `dd MMMM yyyy`, as
/// Windows and CLDR write a medium date ("5 Sep 2026").
pub(super) fn medium_of(pieces: &[Piece]) -> Vec<Piece> {
    let mut medium = without_weekday(pieces);
    for piece in &mut medium {
        match piece {
            Piece::Field('M', count) => *count = (*count).min(3),
            Piece::Field('d', count) => *count = 1,
            _ => {}
        }
    }
    medium
}

/// `pieces` without the weekday and the separator that joined it to the
/// rest, everything else as it was: `d. MMMM yyyy` for
/// `dddd, d. MMMM yyyy`.
pub(super) fn without_weekday(pieces: &[Piece]) -> Vec<Piece> {
    let mut kept: Vec<Piece> = pieces.to_vec();
    if let Some(at) = kept
        .iter()
        .position(|piece| matches!(piece, Piece::Field('d', 3 | 4)))
    {
        kept.remove(at);
        let is_separator = |piece: &Piece| {
            matches!(piece, Piece::Literal(text)
                if text.chars().all(|c| c.is_whitespace() || c.is_ascii_punctuation()))
        };
        if at < kept.len() && is_separator(&kept[at]) {
            kept.remove(at);
        } else if at > 0 && at == kept.len() && is_separator(&kept[at - 1]) {
            kept.remove(at - 1);
        }
    }
    kept
}

/// `pieces` with the day and month numbers written as `width` digits at
/// least (`1` drops a leading zero, `2` keeps it); names stay.
pub(super) fn with_number_width(pieces: &[Piece], width: usize) -> Vec<Piece> {
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Field(letter @ ('d' | 'M'), 1 | 2) => Piece::Field(*letter, width),
            other => other.clone(),
        })
        .collect()
}

/// `pieces` with a two-digit year in place of a four-digit one.
pub(super) fn with_short_year(pieces: &[Piece]) -> Vec<Piece> {
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Field('y', _) => Piece::Field('y', 2),
            other => other.clone(),
        })
        .collect()
}

/// `pieces` on a clock whose hour is `hour` (`('H', 2)` for `HH`, `('h',
/// 1)` for `h`): a 12-hour hour gains `tt` after the time when it has
/// none, and a 24-hour one loses it with the space before it.
pub(super) fn with_hour(pieces: &[Piece], hour: (char, usize)) -> Vec<Piece> {
    let mut clock: Vec<Piece> = pieces
        .iter()
        .map(|piece| match piece {
            Piece::Field('H' | 'h', _) => Piece::Field(hour.0, hour.1),
            other => other.clone(),
        })
        .collect();
    let day_period = clock
        .iter()
        .position(|piece| matches!(piece, Piece::Field('t', _)));
    match (hour.0, day_period) {
        ('h', None) => {
            push_literal(&mut clock, " ");
            clock.push(Piece::Field('t', 2));
        }
        ('H', Some(at)) => {
            clock.remove(at);
            let is_space = |piece: &Piece| matches!(piece, Piece::Literal(text) if text.trim().is_empty());
            if at < clock.len() && at == 0 && is_space(&clock[at]) {
                clock.remove(at);
            } else if at > 0 && is_space(&clock[at - 1]) {
                clock.remove(at - 1);
            }
        }
        _ => {}
    }
    clock
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows' letters become the `strftime` conversions that write the
    /// same text, and quoted text stays as it is.
    #[test]
    fn windows_patterns_translate_to_strftime() {
        let date = |pattern: &str| windows_to_strftime(pattern, PatternKind::Date);
        let time = |pattern: &str| windows_to_strftime(pattern, PatternKind::Time);
        assert_eq!(date("dd.MM.yyyy").as_deref(), Ok("%d.%m.%Y"));
        assert_eq!(date("d.M.yy").as_deref(), Ok("%-d.%-m.%y"));
        assert_eq!(date("M/d/yyyy").as_deref(), Ok("%-m/%-d/%Y"));
        assert_eq!(date("yyyy-MM-dd").as_deref(), Ok("%Y-%m-%d"));
        assert_eq!(date("dddd, d. MMMM yyyy").as_deref(), Ok("%A, %-d. %B %Y"));
        assert_eq!(date("ddd dd-MMM-yy").as_deref(), Ok("%a %d-%b-%y"));
        assert_eq!(date("MMMM yyyy").as_deref(), Ok("%OB %Y"), "the month on its own");
        assert_eq!(date("d' de 'MMMM' de 'yyyy").as_deref(), Ok("%-d de %B de %Y"));
        assert_eq!(date("yyyy'年'M'月'd'日'").as_deref(), Ok("%Y年%-m月%-d日"));
        assert_eq!(
            date("yyyy年M月d日").as_deref(),
            Ok("%Y年%-m月%-d日"),
            "no letters to quote"
        );
        assert_eq!(date("dd''''yy").as_deref(), Ok("%d'%y"), "a quoted quote");
        assert_eq!(
            date("dd''yy").as_deref(),
            Ok("%d%y"),
            "empty quoted text, as Windows"
        );
        assert_eq!(
            date("dd 'it''s'").as_deref(),
            Ok("%d it's"),
            "two quotes inside write one"
        );
        assert_eq!(date("'It''s' dd").as_deref(), Ok("It's %d"));
        assert_eq!(date("dd%MM").as_deref(), Ok("%d%%%m"), "a percent sign is text");
        assert_eq!(time("HH:mm").as_deref(), Ok("%H:%M"));
        assert_eq!(time("H:mm:ss").as_deref(), Ok("%-H:%M:%S"));
        assert_eq!(time("h:mm:ss tt").as_deref(), Ok("%-I:%M:%S %p"));
        assert_eq!(time("hh.m.s").as_deref(), Ok("%I.%-M.%-S"));
        assert_eq!(time("HH' h 'mm").as_deref(), Ok("%H h %M"));
    }

    /// A pattern that cannot be used says why.
    #[test]
    fn invalid_patterns_say_why() {
        let date = |pattern: &str| windows_to_strftime(pattern, PatternKind::Date);
        let time = |pattern: &str| windows_to_strftime(pattern, PatternKind::Time);
        assert_eq!(date(""), Err(PatternError::Empty));
        assert_eq!(date("   "), Err(PatternError::Empty));
        assert_eq!(date(&"d".repeat(81)), Err(PatternError::TooLong));
        assert_eq!(date("dd 'of MM"), Err(PatternError::OpenQuote));
        assert_eq!(
            date("dd.MM.yyy"),
            Err(PatternError::UnknownLetters("yyy".to_owned()))
        );
        assert_eq!(
            date("ddddd"),
            Err(PatternError::UnknownLetters("ddddd".to_owned()))
        );
        assert_eq!(
            date("dd of MM"),
            Err(PatternError::UnknownLetters("o".to_owned()))
        );
        assert_eq!(
            date("dd.MM.yyyy HH"),
            Err(PatternError::TimeInDate("HH".to_owned()))
        );
        assert_eq!(time("HH:mm dd"), Err(PatternError::DateInTime("dd".to_owned())));
        assert_eq!(time("H:mm t"), Err(PatternError::UnknownLetters("t".to_owned())));
        assert_eq!(time("hhh"), Err(PatternError::UnknownLetters("hhh".to_owned())));
        assert_eq!(date("'text'"), Err(PatternError::NoField));
        assert_eq!(date("./-"), Err(PatternError::NoField));
        assert_eq!(date("dd\tMM"), Err(PatternError::ControlCharacter));
        assert_eq!(date("dd'\u{202e}'MM"), Err(PatternError::DirectionCharacter));
        assert_eq!(date("dd\u{2066}.MM"), Err(PatternError::DirectionCharacter));
        assert!(date("dd.MM.yyyy HH").unwrap_err().message().contains("HH"));
    }

    /// The locale's patterns read back into Windows' syntax.
    #[test]
    fn strftime_patterns_read_back_as_windows_patterns() {
        let windows = |pattern: &str| from_strftime(pattern).map(|pieces| to_windows(&pieces));
        assert_eq!(windows("%d.%m.%Y").as_deref(), Some("dd.MM.yyyy"));
        assert_eq!(windows("%-m/%-d/%Y").as_deref(), Some("M/d/yyyy"));
        assert_eq!(windows("%-I:%M:%S %p").as_deref(), Some("h:mm:ss tt"));
        assert_eq!(windows("%H:%M").as_deref(), Some("HH:mm"));
        assert_eq!(windows("%d'%y").as_deref(), Some("dd''''yy"), "a quote, quoted");
        assert_eq!(
            windows_to_strftime("dd''''yy", PatternKind::Date).as_deref(),
            Ok("%d'%y")
        );
        assert_eq!(windows("%Y年%m月%d日").as_deref(), Some("yyyy年MM月dd日"));
        assert_eq!(windows("%A, %-d de %B").as_deref(), Some("dddd, d' de 'MMMM"));
        assert_eq!(windows("%d%%%m").as_deref(), Some("dd%MM"));
        assert_eq!(windows("%j"), None);
        for pattern in ["dd.MM.yyyy", "dddd, d' de 'MMMM' de 'yyyy", "h:mm tt"] {
            let kind = if pattern.contains('h') {
                PatternKind::Time
            } else {
                PatternKind::Date
            };
            let pieces = parse(pattern, kind).expect("a pattern");
            assert_eq!(to_windows(&pieces), pattern, "round trip");
        }
    }

    /// A long date's medium form drops the weekday and abbreviates the
    /// month; the presets change padding, year and clock.
    #[test]
    fn variants_of_a_pattern_change_only_their_part() {
        let date = |pattern: &str| parse(pattern, PatternKind::Date).expect("a date pattern");
        let time = |pattern: &str| parse(pattern, PatternKind::Time).expect("a time pattern");
        assert_eq!(to_windows(&medium_of(&date("dddd, d. MMMM yyyy"))), "d. MMM yyyy");
        assert_eq!(to_windows(&medium_of(&date("dddd, MMMM d, yyyy"))), "MMM d, yyyy");
        assert_eq!(to_windows(&medium_of(&date("d MMMM yyyy dddd"))), "d MMM yyyy");
        assert_eq!(to_windows(&medium_of(&date("dd MMMM yyyy"))), "d MMM yyyy");
        assert_eq!(
            to_windows(&without_weekday(&date("dddd, d. MMMM yyyy"))),
            "d. MMMM yyyy"
        );
        assert_eq!(to_windows(&with_number_width(&date("dd.MM.yyyy"), 1)), "d.M.yyyy");
        assert_eq!(to_windows(&with_number_width(&date("M/d/yyyy"), 2)), "MM/dd/yyyy");
        assert_eq!(to_windows(&with_short_year(&date("dd.MM.yyyy"))), "dd.MM.yy");
        assert_eq!(to_windows(&with_hour(&time("HH:mm"), ('h', 1))), "h:mm tt");
        assert_eq!(to_windows(&with_hour(&time("h:mm:ss tt"), ('H', 2))), "HH:mm:ss");
        assert_eq!(to_windows(&with_hour(&time("tt h:mm"), ('H', 1))), "H:mm");
        assert_eq!(to_windows(&with_hour(&time("HH:mm"), ('H', 1))), "H:mm");
    }
}
