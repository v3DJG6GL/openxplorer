// SPDX-License-Identifier: AGPL-3.0-only
//! A cloud client's own menu for items in its folders (DEV-018), as the
//! ownCloud family's desktop clients (Nextcloud, `OpenCloud`, ownCloud and
//! their branded builds) offer it to file managers through the socket
//! [`super::sync`] describes:
//!
//! - `GET_STRINGS:` asks for the client's texts, answered by
//!   `STRING:<key>:<text>` lines between `GET_STRINGS:BEGIN` and
//!   `GET_STRINGS:END`; `CONTEXT_MENU_TITLE` names the client's submenu,
//!   such as "Nextcloud";
//! - `GET_MENU_ITEMS:<paths>`, the paths parted by the record separator,
//!   is answered by `MENU_ITEM:<command>:<flags>:<text>` lines between
//!   `GET_MENU_ITEMS:BEGIN` and `GET_MENU_ITEMS:END`, `d` among the flags
//!   for an item shown grayed; the text may hold colons;
//! - choosing an item sends `<command>:<paths>` for the same paths.
//!
//! The answers carry no request number: a client answers its questions in
//! the order they were asked. Everything a client sends is untrusted text:
//! a text is cleaned of control, bidirectional and invisible characters and
//! cut short ([`clean_text`]), a menu keeps at most [`MAX_MENU_ITEMS`]
//! items, and only a command made of capitals, digits and underscores that
//! is not one of the protocol's own questions is ever sent back
//! ([`is_sendable_command`]). The protocol is reimplemented here from its
//! description; no client code is used.

/// The most items kept of one menu; the rest are dropped.
pub const MAX_MENU_ITEMS: usize = 32;

/// The longest item text shown, in characters; a longer one is cut short.
pub const MAX_ITEM_TEXT: usize = 80;

/// The longest client name shown, in characters.
pub const MAX_TITLE: usize = 40;

/// The longest command sent back.
const MAX_COMMAND: usize = 48;

/// The key of the client's name for its submenu.
const CONTEXT_MENU_TITLE: &str = "CONTEXT_MENU_TITLE";

/// The questions of the protocol itself, never sent as a menu's command:
/// their answers would be taken for another question's.
const QUESTIONS: [&str; 5] = [
    "GET_MENU_ITEMS",
    "GET_STRINGS",
    "RETRIEVE_FILE_STATUS",
    "RETRIEVE_FOLDER_STATUS",
    "VERSION",
];

/// The question that asks for the menu of some paths.
pub const GET_MENU_ITEMS: &str = "GET_MENU_ITEMS";

/// The question that asks for the client's texts, a line of its own.
pub const GET_STRINGS_LINE: &str = "GET_STRINGS:\n";

/// One item of a client's menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedItem {
    /// What choosing it sends, such as `SHARE` or `COPY_PRIVATE_LINK`.
    pub command: String,
    /// It can be chosen; a grayed item only says something, such as who
    /// locked a file.
    pub enabled: bool,
    /// What it says, cleaned ([`clean_text`]).
    pub text: String,
}

impl OfferedItem {
    /// The item a `MENU_ITEM:` line's `rest` (after `MENU_ITEM:`) offers;
    /// `None` for one without a text, or an enabled one whose command may
    /// not be sent.
    pub fn parse(rest: &str) -> Option<Self> {
        let mut parts = rest.splitn(3, ':');
        let command = parts.next()?;
        let flags = parts.next()?;
        let text = clean_text(parts.next()?, MAX_ITEM_TEXT)?;
        let enabled = !flags.contains('d');
        if enabled && !is_sendable_command(command) {
            return None;
        }
        let command = if is_sendable_command(command) {
            command.to_owned()
        } else {
            // Grayed and never sent: what it was called does not matter.
            String::new()
        };
        Some(Self {
            command,
            enabled,
            text,
        })
    }
}

/// The client's name for its submenu that a `STRING:` line's `rest` (after
/// `STRING:`) gives, cleaned; `None` for any other text.
pub fn parse_title(rest: &str) -> Option<String> {
    let (key, text) = rest.split_once(':')?;
    if key != CONTEXT_MENU_TITLE {
        return None;
    }
    clean_text(text, MAX_TITLE)
}

/// Whether `command` may be sent back to a client: 1 to 48 capitals,
/// digits and underscores, starting with a capital, and neither one of the
/// protocol's questions nor one of the test hooks some builds answer
/// (`ASYNC_…`).
pub fn is_sendable_command(command: &str) -> bool {
    let mut chars = command.chars();
    let starts_well = chars.next().is_some_and(|first| first.is_ascii_uppercase());
    starts_well
        && command.len() <= MAX_COMMAND
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !command.starts_with("ASYNC_")
        && !QUESTIONS.contains(&command)
}

/// Whether `c` is left out of a client's text: control characters, the
/// marks and isolates that turn text around, invisible spaces and joiners
/// that hide what a text says, line and paragraph separators and tag
/// characters. The joiners some scripts need (U+200C, U+200D) stay.
fn is_left_out(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
                | '\u{FFF9}'..='\u{FFFB}'
                | '\u{E0000}'..='\u{E007F}'
        )
}

/// `raw`, a client's text, as it may be shown: without the characters
/// [`is_left_out`] names, each run of spaces made one, trimmed, and cut to
/// `max_chars` characters with an ellipsis; `None` when nothing is left.
pub fn clean_text(raw: &str, max_chars: usize) -> Option<String> {
    let mut cleaned = String::new();
    let mut chars = 0;
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_whitespace() {
            pending_space = !cleaned.is_empty();
            continue;
        }
        if is_left_out(c) {
            continue;
        }
        if pending_space {
            cleaned.push(' ');
            chars += 1;
            pending_space = false;
        }
        if chars >= max_chars {
            // Cut short: the last character gives way to the ellipsis.
            let cut = cleaned
                .char_indices()
                .nth(max_chars.saturating_sub(1))
                .map_or(cleaned.len(), |(at, _)| at);
            cleaned.truncate(cut);
            let trimmed = cleaned.trim_end().len();
            cleaned.truncate(trimmed);
            cleaned.push('…');
            return Some(cleaned);
        }
        cleaned.push(c);
        chars += 1;
    }
    (!cleaned.is_empty()).then_some(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client's menu items read as what they offer: a grayed item by its
    /// `d` flag, a text holding colons whole; an item without a text, or an
    /// enabled one whose command may not be sent, is dropped.
    ///
    /// parity: DEV-018
    #[test]
    fn menu_items_read_as_what_they_offer() {
        assert_eq!(
            OfferedItem::parse("SHARE::Share options"),
            Some(OfferedItem {
                command: "SHARE".into(),
                enabled: true,
                text: "Share options".into()
            })
        );
        assert_eq!(
            OfferedItem::parse("LOCKED_FILE_OWNER:d:Locked by Demo: 10:00"),
            Some(OfferedItem {
                command: "LOCKED_FILE_OWNER".into(),
                enabled: false,
                text: "Locked by Demo: 10:00".into()
            })
        );
        let grayed = OfferedItem::parse("odd name:d:Resharing this file is not allowed").expect("an item");
        assert!(!grayed.enabled);
        assert_eq!(grayed.command, "", "a grayed item's odd command is never kept");
        for line in [
            "SHARE::",
            "SHARE::\u{202E}\u{200B}",
            "SHARE",
            "SHARE:",
            "share::Lower case",
            "ASYNC_TRIGGER_MENU_ACTION::Test hook",
            "GET_MENU_ITEMS::Ask again",
            "V2/HYDRATE_FILE::Slash",
            "RM -RF::Space",
        ] {
            assert_eq!(OfferedItem::parse(line), None, "{line:?}");
        }
    }

    /// Only short commands of capitals, digits and underscores are sent
    /// back, never one of the protocol's questions or a test hook.
    ///
    /// parity: DEV-018
    #[test]
    fn only_plain_commands_are_sent_back() {
        for command in [
            "SHARE",
            "COPY_PRIVATE_LINK",
            "OPEN_PRIVATE_LINK",
            "LOCK_FILE",
            "E2E1",
        ] {
            assert!(is_sendable_command(command), "{command}");
        }
        let long = "A".repeat(MAX_COMMAND + 1);
        for command in [
            "",
            "_SHARE",
            "1SHARE",
            "Share",
            "SHARE:",
            "SHARE\n",
            "V2/X",
            "ASYNC_LIST_WIDGETS",
            "GET_STRINGS",
            "RETRIEVE_FILE_STATUS",
            long.as_str(),
        ] {
            assert!(!is_sendable_command(command), "{command:?}");
        }
    }

    /// A client's text loses control, bidirectional and invisible
    /// characters, keeps one space between words and is cut short with an
    /// ellipsis; a text of nothing but such characters is none.
    ///
    /// parity: DEV-018
    #[test]
    fn a_clients_text_is_cleaned_and_cut_short() {
        assert_eq!(
            clean_text("Open in browser", 80).as_deref(),
            Some("Open in browser")
        );
        assert_eq!(
            clean_text("\u{1b}Copy\u{0}\u{7}  internal\tlink\r\n", 80).as_deref(),
            Some("Copy internal link")
        );
        assert_eq!(
            clean_text("\u{202E}txt.exe\u{202C}\u{2066}x\u{2069}\u{200B}\u{FEFF}", 80).as_deref(),
            Some("txt.exex")
        );
        assert_eq!(clean_text("\u{E0041}\u{E0042}", 80), None, "tag characters");
        assert_eq!(clean_text("  \u{200E}\u{0}  ", 80), None);
        assert_eq!(
            clean_text("می\u{200C}خواهم", 80).as_deref(),
            Some("می\u{200C}خواهم"),
            "the joiners scripts need stay"
        );
        let long = "Ä".repeat(10_000);
        let cut = clean_text(&long, MAX_ITEM_TEXT).expect("a text");
        assert_eq!(cut.chars().count(), MAX_ITEM_TEXT);
        assert!(cut.ends_with('…'));
        assert_eq!(clean_text("abcdef", 6).as_deref(), Some("abcdef"));
        assert_eq!(clean_text("abcdefg", 6).as_deref(), Some("abcde…"));
        assert_eq!(
            clean_text("abcd efg", 6).as_deref(),
            Some("abcd…"),
            "no space before the ellipsis"
        );
    }

    /// The client's name comes from its `CONTEXT_MENU_TITLE` text only.
    ///
    /// parity: DEV-018
    #[test]
    fn the_clients_name_comes_from_its_title_text() {
        assert_eq!(
            parse_title("CONTEXT_MENU_TITLE:ExampleCloud").as_deref(),
            Some("ExampleCloud")
        );
        assert_eq!(
            parse_title("CONTEXT_MENU_TITLE:Example: Cloud").as_deref(),
            Some("Example: Cloud")
        );
        assert_eq!(parse_title("SHARE_MENU_TITLE:Share options"), None);
        assert_eq!(parse_title("CONTEXT_MENU_TITLE:\u{1b}\u{202E}"), None);
        let long = format!("CONTEXT_MENU_TITLE:{}", "x".repeat(500));
        assert_eq!(
            parse_title(&long).map(|title| title.chars().count()),
            Some(MAX_TITLE)
        );
    }
}
