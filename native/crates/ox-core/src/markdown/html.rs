// SPDX-License-Identifier: AGPL-3.0-only
//! The words of HTML in a Markdown file. No tag has an effect but a line
//! break; comments, scripts and styles are left out.

/// A piece of a block of HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Words {
    /// Words between tags.
    Text(String),
    /// `<br>`.
    LineBreak,
    /// A tag that starts or ends a paragraph, a list item or a table row.
    Paragraph,
}

/// The elements whose text is no words.
const WITHOUT_WORDS: [&str; 5] = ["script", "style", "template", "svg", "math"];

/// The elements that stand among words; every other starts a paragraph.
const AMONG_WORDS: [&str; 26] = [
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "del", "dfn", "em", "font", "i", "img", "ins", "kbd",
    "label", "mark", "q", "s", "small", "span", "strong", "sub", "sup", "u", "var",
];

/// The entities decoded in HTML; any other stays as written.
const ENTITIES: [(&str, char); 14] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{a0}'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("hellip", '…'),
    ("ndash", '–'),
    ("mdash", '—'),
    ("middot", '·'),
    ("times", '×'),
];

/// The name of the tag `html`, and whether it is an end tag. Empty for a
/// comment.
pub(super) fn tag(html: &str) -> (&str, bool) {
    let inside = html.strip_prefix('<').unwrap_or(html);
    let name = inside.strip_prefix('/');
    let is_end = name.is_some();
    let name = name.unwrap_or(inside);
    let end = name
        .find(|character: char| !character.is_ascii_alphanumeric() && character != '-')
        .unwrap_or(name.len());
    (&name[..end], is_end)
}

/// The element `name` when its text is no words.
pub(super) fn without_words(name: &str) -> Option<&'static str> {
    WITHOUT_WORDS
        .into_iter()
        .find(|hidden| hidden.eq_ignore_ascii_case(name))
}

/// The words of a block of `html`. Reads each character once.
pub(super) fn words(html: &str) -> Vec<Words> {
    let mut pieces = Vec::new();
    let mut hidden: Option<&'static str> = None;
    let mut rest = html;
    while !rest.is_empty() {
        let (text, from_tag) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
        if hidden.is_none() {
            push_text(&mut pieces, text);
        }
        let end = tag_end(from_tag);
        let (html, after) = from_tag.split_at(end);
        rest = after;
        if html.is_empty() {
            continue;
        }
        let (name, is_end) = tag(html);
        if let Some(element) = hidden {
            if is_end && name.eq_ignore_ascii_case(element) {
                hidden = None;
            }
        } else if html == "<" {
            // No tag: the sign itself.
            push_text(&mut pieces, html);
        } else if name.eq_ignore_ascii_case("br") {
            pieces.push(Words::LineBreak);
        } else if !is_end && without_words(name).is_some() {
            hidden = without_words(name);
        } else if !name.is_empty() && !AMONG_WORDS.iter().any(|among| among.eq_ignore_ascii_case(name)) {
            pieces.push(Words::Paragraph);
        }
    }
    pieces
}

/// The length of the tag, comment or declaration `html` starts with: 1 when
/// it is a mere `<`, and all of it when it has no end.
fn tag_end(html: &str) -> usize {
    let ends_with = |end: &str| html.find(end).map_or(html.len(), |at| at + end.len());
    if html.is_empty() {
        0
    } else if html.starts_with("<!--") {
        ends_with("-->")
    } else if html.starts_with("<![CDATA[") {
        ends_with("]]>")
    } else if html.starts_with("<?") {
        ends_with("?>")
    } else if !html[1..].starts_with(|next: char| next.is_ascii_alphabetic() || matches!(next, '/' | '!')) {
        1
    } else {
        let mut quote = None;
        for (index, character) in html.char_indices() {
            match (quote, character) {
                (None, '>') => return index + 1,
                (None, '"' | '\'') => quote = Some(character),
                (Some(open), character) if open == character => quote = None,
                _ => {}
            }
        }
        html.len()
    }
}

/// Adds `text`, its entities decoded and each run of white space one space.
fn push_text(pieces: &mut Vec<Words>, text: &str) {
    let follows_text = matches!(pieces.last(), Some(Words::Text(_)));
    let mut words = String::with_capacity(text.len());
    // Space at the start of a paragraph or line shows nothing.
    let mut after_space = !follows_text;
    if let Some(Words::Text(before)) = pieces.last() {
        after_space = before.ends_with(' ');
    }
    let mut rest = text;
    while let Some(character) = rest.chars().next() {
        let (character, length) = if character == '&' {
            entity(rest).unwrap_or((character, 1))
        } else {
            (character, character.len_utf8())
        };
        rest = &rest[length..];
        let is_space = character.is_ascii_whitespace();
        if !(is_space && after_space) {
            words.push(if is_space { ' ' } else { character });
        }
        after_space = is_space;
    }
    if words.is_empty() {
        return;
    }
    if let Some(Words::Text(before)) = pieces.last_mut() {
        before.push_str(&words);
    } else {
        pieces.push(Words::Text(words));
    }
}

/// The character the entity at the start of `text` stands for, and the
/// entity's length.
fn entity(text: &str) -> Option<(char, usize)> {
    // The longest, `&#x10FFFF;`, has 10 characters.
    let end = text.bytes().take(10).position(|byte| byte == b';')?;
    let name = text.get(1..end)?;
    let character = if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(number) => u32::from_str_radix(number, 16).ok()?,
            None => number.parse().ok()?,
        };
        char::from_u32(code)?
    } else {
        ENTITIES.iter().find(|(known, _)| *known == name)?.1
    };
    Some((character, end + 1))
}
