// SPDX-License-Identifier: AGPL-3.0-only
//! Source code in the quick preview, coloured by `syntect` with its own
//! Sublime Text grammars and themes, which are pure Rust (`fancy-regex`,
//! no Oniguruma). The file is read and coloured off the main thread; the
//! main thread only puts the text and its colours in a read-only view.
//!
//! As the Preview pane reads text, at most [`CODE_LIMIT`] bytes and
//! [`LINE_LIMIT`] lines are shown, and a file with a NUL byte is no text.
//! Only the first [`COLOURED_LINES`] lines are coloured, so a long file
//! shows at once; the rest is plain.

use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gtk::gio;
use gtk::prelude::*;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Color, FontStyle, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// The most bytes of a file read, as the Preview pane's text page reads.
pub(super) const CODE_LIMIT: usize = 1024 * 1024;

/// The most lines shown, as the Preview pane's text page shows.
pub(super) const LINE_LIMIT: usize = 20_000;

/// The most lines coloured; the rest of a long file is plain.
pub(super) const COLOURED_LINES: usize = 5_000;

/// The most runs a line is coloured in; one with more, such as a long
/// list of numbers in a JSON file, is plain. GTK gets much slower with
/// each run it lays out in one line, which would freeze the window.
const LINE_RUNS: usize = 100;

/// The most runs coloured in all, give or take a line, so putting them in
/// the view takes no noticeable time; the rest is plain.
pub(super) const RUN_LIMIT: usize = 100_000;

/// How long a file is coloured; the rest of one whose lines are slow to
/// colour is plain.
pub(super) const COLOUR_TIME: Duration = Duration::from_secs(1);

/// The theme of a light window: dark text on white, as Visual Studio's.
const LIGHT_THEME: &str = "InspiredGitHub";

/// The theme of a dark window.
const DARK_THEME: &str = "base16-ocean.dark";

/// One coloured run of the text, in characters, as a text buffer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Run {
    /// The first character.
    pub start: i32,
    /// The character after the last.
    pub end: i32,
    /// Its colour.
    pub colour: (u8, u8, u8),
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
}

/// The text of a file and its colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Coloured {
    /// The text shown.
    pub text: String,
    /// The runs whose colour is not the theme's own text colour.
    pub runs: Vec<Run>,
    /// The name of the grammar, such as "Rust".
    pub syntax: String,
    /// The file went on past what is shown.
    pub truncated: bool,
}

/// `syntect`'s grammars, loaded once, off the main thread.
fn syntaxes() -> &'static SyntaxSet {
    static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();
    SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// `syntect`'s themes, loaded once.
fn themes() -> &'static ThemeSet {
    static THEMES: OnceLock<ThemeSet> = OnceLock::new();
    THEMES.get_or_init(ThemeSet::load_defaults)
}

/// The grammar found by `key`, a file's extension or its whole name, or
/// the name a Markdown file gives the language of its code; plain text
/// when none is known.
fn syntax_for(key: &str) -> &'static SyntaxReference {
    let syntaxes = syntaxes();
    syntaxes
        .find_syntax_by_extension(key)
        .or_else(|| syntaxes.find_syntax_by_extension(&key.to_ascii_lowercase()))
        .or_else(|| syntaxes.find_syntax_by_token(key))
        .unwrap_or_else(|| syntaxes.find_syntax_plain_text())
}

/// The file at `path`, read and coloured as `key`'s grammar, in the
/// colours of a `dark` window or a light one; `None` when it is no plain
/// file or no text, or the read was cancelled. Blocks.
pub(super) fn read_code(
    path: &Path,
    key: &str,
    dark: bool,
    cancellable: &gio::Cancellable,
) -> Option<Coloured> {
    let file = super::open_plain_file(path)?;
    let mut bytes = Vec::new();
    file.take(u64::try_from(CODE_LIMIT).unwrap_or(u64::MAX) + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if cancellable.is_cancelled() {
        return None;
    }
    let (text, truncated) = decode(&bytes)?;
    let start = Instant::now();
    let stop = || cancellable.is_cancelled() || start.elapsed() > COLOUR_TIME;
    Some(colour(&text, truncated, key, dark, stop))
}

/// The text of `bytes`, the first bytes of a file, cut to whole lines
/// within [`CODE_LIMIT`] and [`LINE_LIMIT`], and whether the file goes
/// on; `None` for a binary file (a NUL byte). A UTF-8 byte-order mark is
/// dropped; a few invalid bytes show as replacement characters.
pub(super) fn decode(bytes: &[u8]) -> Option<(String, bool)> {
    let mut truncated = bytes.len() > CODE_LIMIT;
    let bytes = &bytes[..bytes.len().min(CODE_LIMIT)];
    if bytes.contains(&0) {
        return None;
    }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let mut text = String::from_utf8_lossy(bytes).into_owned();
    if truncated {
        // The last line was cut by the limit.
        if let Some(end) = text.rfind('\n') {
            text.truncate(end + 1);
        }
    }
    if let Some((end, _)) = text.match_indices('\n').nth(LINE_LIMIT - 1) {
        truncated |= end + 1 < text.len();
        text.truncate(end + 1);
    }
    Some((text, truncated))
}

/// How `text` ends its lines, as Notepad names it: "CRLF", "CR" or "LF".
pub(super) fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "CRLF"
    } else if text.contains('\r') {
        "CR"
    } else {
        "LF"
    }
}

/// How the text and code shown are encoded: nothing else is read as text.
pub(super) const ENCODING: &str = "UTF-8";

/// The bar's caption of a text or code, as Notepad's status bar says it:
/// "UTF-8 · LF · 23 lines" (V1).
pub(super) fn caption(text: &str) -> String {
    let lines = u64::try_from(text.lines().count()).unwrap_or_default();
    let count = ox_core::i18n::format_message(
        &ox_core::i18n::ngettext("{count} line", "{count} lines", lines),
        &[("count", &lines.to_string())],
    );
    format!("{ENCODING} · {} · {count}", line_ending(text))
}

/// `text` coloured as `key`'s grammar, until `cancelled` says to stop.
pub(super) fn colour(
    text: &str,
    truncated: bool,
    key: &str,
    dark: bool,
    cancelled: impl Fn() -> bool,
) -> Coloured {
    let syntax = syntax_for(key);
    let themes = themes();
    let theme: &Theme = themes
        .themes
        .get(if dark { DARK_THEME } else { LIGHT_THEME })
        .or_else(|| themes.themes.values().next())
        .expect("syntect ships its default themes");
    let plain = theme.settings.foreground.unwrap_or(Color::BLACK);
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut runs = Vec::new();
    let mut offset: i32 = 0;
    let mut stopped = false;
    for (number, line) in LinesWithEndings::from(text).enumerate() {
        let length = i32::try_from(line.chars().count()).unwrap_or(i32::MAX);
        stopped = stopped || runs.len() >= RUN_LIMIT || cancelled();
        let colours_line = number < COLOURED_LINES && !stopped;
        if colours_line {
            if let Ok(pieces) = highlighter.highlight_line(line, syntaxes()) {
                let mut start = offset;
                let before = runs.len();
                for (style, piece) in pieces {
                    let end = start.saturating_add(i32::try_from(piece.chars().count()).unwrap_or(i32::MAX));
                    let bold = style.font_style.contains(FontStyle::BOLD);
                    let italic = style.font_style.contains(FontStyle::ITALIC);
                    let colour = style.foreground;
                    let is_plain = colour.r == plain.r && colour.g == plain.g && colour.b == plain.b;
                    if (!is_plain || bold || italic) && !piece.trim().is_empty() {
                        runs.push(Run {
                            start,
                            end,
                            colour: (colour.r, colour.g, colour.b),
                            bold,
                            italic,
                        });
                    }
                    start = end;
                }
                if runs.len() - before > LINE_RUNS {
                    runs.truncate(before);
                }
            }
        }
        offset = offset.saturating_add(length);
    }
    Coloured {
        text: text.to_owned(),
        runs,
        syntax: syntax.name.clone(),
        truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Code is coloured by its grammar: a Rust keyword and a string get
    /// colours of their own, which differ in a dark window.
    #[test]
    fn code_is_coloured_by_its_grammar() {
        let text = "fn main() {\n    let greeting = \"hello\";\n}\n";
        let light = colour(text, false, "rs", false, || false);
        assert_eq!(light.syntax, "Rust");
        assert_eq!(light.text, text);
        let keyword = light
            .runs
            .iter()
            .find(|run| run.start == 0)
            .expect("`fn` is coloured");
        assert_eq!(keyword.end, 2);
        let string_start = i32::try_from(text[..text.find('"').unwrap()].chars().count()).unwrap();
        assert!(
            light
                .runs
                .iter()
                .any(|run| run.start <= string_start && run.end > string_start),
            "the string is coloured: {:?}",
            light.runs
        );
        let dark = colour(text, false, "rs", true, || false);
        assert_ne!(light.runs, dark.runs, "a dark window has its own colours");
        let plain = colour(text, false, "no-such-language", false, || false);
        assert_eq!(plain.syntax, "Plain Text");
    }

    /// Line endings are named as Notepad names them, and the caption
    /// counts the lines.
    #[test]
    fn line_endings_are_named() {
        assert_eq!(line_ending("a\r\nb\r\n"), "CRLF");
        assert_eq!(line_ending("a\rb"), "CR");
        assert_eq!(line_ending("a\nb\n"), "LF");
        assert_eq!(line_ending(""), "LF");
        assert_eq!(caption("a\r\nb\r\n"), "UTF-8 · CRLF · 2 lines");
        assert_eq!(caption("one"), "UTF-8 · LF · 1 line");
    }

    /// A line of too many runs, which would freeze the window, is plain;
    /// the lines around it keep their colours.
    #[test]
    fn a_line_of_too_many_runs_is_plain() {
        let numbers = |count: usize| format!("[{}1]\n", "1,".repeat(count - 1));
        let coloured = |line: String| {
            let runs = colour(&format!("[1]\n{line}[2]\n"), false, "json", false, || false).runs;
            assert_eq!(runs.first().map(|run| run.start), Some(1));
            let last = 4 + i32::try_from(line.len()).unwrap() + 1;
            assert_eq!(runs.last().map(|run| run.start), Some(last));
            runs.len() - 2
        };
        assert_eq!(coloured(numbers(LINE_RUNS)), LINE_RUNS);
        assert_eq!(coloured(numbers(LINE_RUNS + 1)), 0);

        let many = numbers(LINE_RUNS).repeat(RUN_LIMIT / LINE_RUNS + 2);
        let runs = colour(&many, false, "json", false, || false).runs;
        assert_eq!(runs.len(), RUN_LIMIT, "in all");
    }

    /// Colouring asks at every line whether to stop, and the rest of the
    /// text is plain; so is the rest of a file slow to colour.
    #[test]
    fn colouring_stops_at_the_next_line() {
        let asked = std::cell::Cell::new(0);
        let runs = colour("[1]\n[2]\n[3]\n[4]\n", false, "json", false, || {
            asked.set(asked.get() + 1);
            asked.get() > 2
        })
        .runs;
        assert_eq!(runs.iter().map(|run| run.start).collect::<Vec<_>>(), [1, 5]);

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Slow.cs");
        let slow = "_".repeat(800) + "\n";
        std::fs::write(&path, format!("int a;\n{}int b;\n", slow.repeat(30))).unwrap();
        let code = read_code(&path, "cs", false, &gio::Cancellable::new()).unwrap();
        assert!(code.text.ends_with("int b;\n"));
        assert_eq!(code.runs.len(), 1, "only the first line: {:?}", code.runs);
    }

    /// A binary file is no code; a long one is cut to whole lines and
    /// says it goes on; a byte-order mark is dropped.
    #[test]
    fn code_is_read_within_limits() {
        assert_eq!(decode(b"\x7fELF\0\0"), None);
        assert_eq!(
            decode(b"\xEF\xBB\xBFx = 1\n"),
            Some(("x = 1\n".to_owned(), false))
        );
        let long = "line\n".repeat(LINE_LIMIT + 10);
        let (text, truncated) = decode(long.as_bytes()).unwrap();
        assert!(truncated);
        assert_eq!(text.lines().count(), LINE_LIMIT);
        let wide = "x".repeat(CODE_LIMIT - 3) + "\nmore than the limit";
        let (text, truncated) = decode(wide.as_bytes()).unwrap();
        assert!(truncated && text.ends_with('\n'));
    }
}
