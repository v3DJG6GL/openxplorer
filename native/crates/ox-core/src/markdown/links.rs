// SPDX-License-Identifier: AGPL-3.0-only
//! What a link or a picture in a Markdown file may lead to. Everything not
//! named here leads nowhere: a link is then plain text, and a picture is
//! not loaded. Notepad on Windows opened every address a Markdown file
//! gave, programs among them (CVE-2026-20841).

use percent_encoding::percent_decode_str;
use pulldown_cmark::LinkType;

/// What a link names, before the document's headings are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Reference {
    /// An `http:`, `https:` or `mailto:` address.
    Web(String),
    /// A heading of the same document, by its name.
    Heading(String),
    /// A file by its path from the document's folder, never above it.
    File(String),
}

/// Where a picture is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureSource {
    /// In the document's folder or below, by its path from there. Its
    /// folders may still be symbolic links that lead out of it.
    File(String),
    /// On the server of this name. It is never loaded.
    Internet(String),
    /// Anywhere else, by its file name. It is never loaded.
    Elsewhere(String),
}

impl PictureSource {
    /// The file's name, or the server's.
    pub fn name(&self) -> &str {
        match self {
            Self::File(path) => path.rsplit('/').next().unwrap_or(path),
            Self::Internet(name) | Self::Elsewhere(name) => name,
        }
    }
}

/// The parts of a `mailto:` address that only fill in a message. Any other
/// may do more: some mail programs take `attach` as a file to send.
const MAIL_FIELDS: [&str; 5] = ["to", "cc", "bcc", "subject", "body"];

/// What the link to `address` names, or `None` when it leads nowhere.
pub(super) fn reference(kind: LinkType, address: &str) -> Option<Reference> {
    let address = address.trim();
    if address.is_empty() || !is_plain(address) {
        return None;
    }
    if kind == LinkType::Email {
        return mail_address(&format!("mailto:{address}"));
    }
    if let Some(name) = address.strip_prefix('#') {
        let name = percent_decode_str(name).decode_utf8().ok()?;
        return Some(Reference::Heading(name.to_lowercase()));
    }
    match scheme(address) {
        Some(scheme) if is_web(scheme) => {
            server(address)?;
            Some(Reference::Web(address.to_owned()))
        }
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto") => mail_address(address),
        Some(_) => None,
        None => file_below(address).map(Reference::File),
    }
}

/// Where the picture at `address` is.
pub(super) fn picture_source(address: &str) -> PictureSource {
    let address = address.trim();
    let is_on_server = scheme(address).is_some_and(is_web);
    if is_on_server || address.starts_with("//") {
        let full = if is_on_server {
            address.to_owned()
        } else {
            format!("https:{address}")
        };
        if let Some(server) = Some(full)
            .filter(|full| is_plain(full))
            .and_then(|full| server(&full))
        {
            return PictureSource::Internet(server);
        }
    } else if scheme(address).is_none() && is_plain(address) {
        if let Some(path) = file_below(address) {
            return PictureSource::File(path);
        }
    }
    let is_name = |character: &char| is_plain_character(*character);
    // A picture written into the document itself has no name.
    let path = if scheme(address).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data")) {
        ""
    } else {
        address.split(['?', '#']).next().unwrap_or("")
    };
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    let name = percent_decode_str(name).decode_utf8_lossy();
    PictureSource::Elsewhere(name.chars().filter(is_name).take(100).collect())
}

/// The name links give the heading `text`, as GitHub makes it: small
/// letters, numbers, `-` and `_`, with `-` for each space.
pub(super) fn heading_name(text: &str) -> String {
    text.trim()
        .chars()
        .filter(|character| character.is_alphanumeric() || matches!(character, ' ' | '-' | '_'))
        .map(|character| if character == ' ' { '-' } else { character })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `character` changes the direction of the text around it, which
/// can make an address read as another one.
fn is_direction_mark(character: char) -> bool {
    matches!(character, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Whether `character` is one an address may show: none that is invisible
/// or moves the text around it. A picture in place of a letter may have a
/// variation selector after it.
fn is_plain_character(character: char) -> bool {
    !character.is_control()
        && !is_direction_mark(character)
        && !matches!(
            character,
            '\u{ad}'
                | '\u{34f}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200d}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{2060}'..='\u{2064}'
                | '\u{3164}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fffc}'
                | '\u{e0000}'..='\u{e007f}'
        )
}

fn is_plain(address: &str) -> bool {
    address.chars().all(is_plain_character)
}

/// The scheme `address` starts with, as in `https:`. A Windows drive letter
/// is one too, so its path leads nowhere.
fn scheme(address: &str) -> Option<&str> {
    let end = address.find([':', '/', '?', '#'])?;
    let scheme = address[..end].trim();
    address[end..].starts_with(':').then_some(scheme)
}

fn is_web(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

/// The server of the web address `address`, or `None` when it names none,
/// is not a valid address, or may read as another one: with a user name
/// before the server, or with letters in it that look like others.
fn server(address: &str) -> Option<String> {
    let (_, rest) = address.split_once(':')?;
    // As it is written: GLib gives letters past ASCII as `xn--`.
    let written = rest.strip_prefix("//")?.split(['/', '?', '#']).next()?;
    if address.contains(['\\', ' ']) || !written.chars().all(is_server_character) {
        return None;
    }
    let uri = glib::Uri::parse(address, glib::UriFlags::NONE).ok()?;
    uri.host()
        .filter(|host| !host.is_empty())
        .map(|host| host.to_string())
}

fn is_server_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '[' | ']' | ':')
}

/// `address`, a `mailto:` one, when it only fills in a message: none of its
/// parts may begin another one in a mail program that reads them once more.
fn mail_address(address: &str) -> Option<Reference> {
    let is_one_line = |part: &str| !has_coded(part, &["%0a", "%0d"]);
    let is_recipient = |part: &str| is_one_line(part) && !has_coded(part, &["%3f", "%26"]);
    let (recipient, fields) = address.split_once('?').unwrap_or((address, ""));
    let only_fills_in = fields.split('&').filter(|field| !field.is_empty()).all(|field| {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        let known = MAIL_FIELDS.iter().find(|known| name.eq_ignore_ascii_case(known));
        known.is_some_and(|known| match *known {
            "body" => true,
            "subject" => is_one_line(value),
            _ => is_recipient(value),
        })
    });
    let is_valid = recipient.len() > "mailto:".len()
        && is_recipient(recipient)
        && only_fills_in
        && !address.contains([' ', '\\'])
        && glib::Uri::is_valid(address, glib::UriFlags::NONE).is_ok();
    is_valid.then(|| Reference::Web(address.to_owned()))
}

/// Whether `part` has one of the percent-coded `signs`.
fn has_coded(part: &str, signs: &[&str]) -> bool {
    let part = part.to_ascii_lowercase();
    signs.iter().any(|sign| part.contains(sign))
}

/// The path of the file `address` names from the document's folder, or
/// `None` when it leads out of that folder, to the folder itself, or is no
/// path of this kind.
fn file_below(address: &str) -> Option<String> {
    let path = address.split(['?', '#']).next()?;
    let path = percent_decode_str(path).decode_utf8().ok()?;
    if path.starts_with('/') || path.contains('\\') || !is_plain(&path) {
        return None;
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
