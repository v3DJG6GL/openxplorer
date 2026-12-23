// SPDX-License-Identifier: AGPL-3.0-only
//! What an extraction reports, and the names Extract here tries.
//!
//! Ports the end of `extractDialog` in `v2.0.0:desktop/ui/app.js` (ARC-011): a
//! failure opens "Extraction stopped" with the reason and the promise
//! that nothing was changed, and a success says how many files went into
//! which folder. Extract here (ARC-025) names the new folder after the
//! archive, then `<name> (2)`, `<name> (3)` and so on while a name is
//! taken; the extraction itself refuses a taken name, so no check can
//! race with another program.
//!
//! Links that cannot be extracted safely and special files are left out
//! rather than stopping the extraction (ARC-016), and items whose names
//! the destination cannot store get new ones (ARC-014, ARC-015); one
//! message then names them all, as compressing names what it left out
//! (ARC-023).

use ox_core::archive::{
    is_hidden_character, shown_member_name, ArchiveError, ExtractedFolder, LeftOutMemberReason,
};
use ox_core::system_error::SystemError;

use super::arrivals::NotArrived;
use super::compress::{items_message, name_and_reason};

/// The title of the dialog of a failed extraction.
pub(crate) const EXTRACTION_STOPPED: &str = crate::i18n::message_id("Extraction stopped");

/// How many names Extract here tries before it gives up.
const MAX_NAME_TRIES: u32 = 100;

/// The text of "Extraction stopped": the reason, then that the archive
/// and existing files were not touched, unless the reason is that the
/// archive changed.
pub(crate) fn extraction_failure_text(error: &ArchiveError) -> String {
    if *error == ArchiveError::Changed {
        return error.to_string();
    }
    ox_core::i18n::format_message(
        "{error}\n\nThe archive is unchanged. Existing files were not overwritten.",
        &[("error", &error.to_string())],
    )
}

/// The toast after an extraction: `Extracted 3 files into Assets.` The
/// folder's name may be the archive's own top folder (after
/// [`ox_core::archive::lift_single_folder`]), so it is shown as
/// [`shown_member_name`] makes it.
pub(crate) fn extraction_success_text(folder: &ExtractedFolder) -> String {
    let count = u64::try_from(folder.summary.file_count).unwrap_or(u64::MAX);
    let pattern = ox_core::i18n::ngettext(
        "Extracted {count} file into {name}.",
        "Extracted {count} files into {name}.",
        count,
    );
    ox_core::i18n::format_message(
        &pattern,
        &[
            ("count", &count.to_string()),
            ("name", &shown_member_name(&folder.name)),
        ],
    )
}

/// The title and text of the message after an extraction that gave items
/// new names (ARC-014, ARC-015) or left links or special files out
/// (ARC-016): it names each renamed item with its new name, then each one
/// left out and why, and counts any past the first 20 of either. `None`
/// when everything was extracted as it is. A name is shown as
/// [`shown_member_name`] makes it: hidden characters replaced and a long
/// one shortened in the middle, so no name breaks or reorders the list
/// or pushes it off the screen. `not_arrived` are the items that were
/// unpacked but did not reach the chosen folder. After the user cancelled,
/// the extraction not being `is_complete`, the message does not say that
/// the archive was extracted.
pub(crate) fn extraction_changes(
    folder: &ExtractedFolder,
    not_arrived: &[NotArrived],
    is_complete: bool,
) -> Option<(&'static str, String)> {
    let folder_name = shown_member_name(&folder.name);
    let renamed_pattern = if is_complete {
        crate::i18n::message_id(
            "{name} was extracted. These names may not work in this location, so they were changed:\n\n{items}",
        )
    } else {
        crate::i18n::message_id("These names may not work in this location, so they were changed:\n\n{items}")
    };
    let renamed = items_message(renamed_pattern, &folder_name, &folder.renamed, |item| {
        renamed_line(&item.name, item.new_name())
    });
    let left_out_pattern = if renamed.is_some() || !is_complete {
        crate::i18n::message_id("These items were not extracted:\n\n{items}")
    } else {
        crate::i18n::message_id("{name} was extracted without these items:\n\n{items}")
    };
    let left_out: Vec<String> = folder
        .left_out
        .iter()
        .map(|item| name_and_reason(&shown_member_name(&item.name), &left_out_reason(item.reason)))
        .chain(
            not_arrived
                .iter()
                .map(|item| name_and_reason(&shown_member_name(&item.name), &failure_reason(&item.reason))),
        )
        .collect();
    let left_out = items_message(left_out_pattern, &folder_name, &left_out, String::clone);
    match (renamed, left_out) {
        (Some(renamed), Some(left_out)) => Some((
            ox_core::i18n::gettext_static("Some items were renamed or not extracted"),
            format!("{renamed}\n\n{left_out}"),
        )),
        (Some(renamed), None) => Some((ox_core::i18n::gettext_static("Some items were renamed"), renamed)),
        (None, left_out) => left_out.map(|text| {
            (
                ox_core::i18n::gettext_static("Some items were not extracted"),
                text,
            )
        }),
    }
}

/// `old → new`, with each name in a direction of its own (U+2068 to
/// U+2069) and the line from left to right (U+200E), so a right-to-left
/// name neither swaps the two nor moves the arrow.
fn renamed_line(name: &str, new_name: &str) -> String {
    let isolated = |name| format!("\u{2068}{}\u{2069}", shown_member_name(name));
    let line = ox_core::i18n::format_message(
        "{name} → {new_name}",
        &[("name", &isolated(name)), ("new_name", &isolated(new_name))],
    );
    format!("\u{200e}{line}")
}

/// `reason`, why an unpacked item did not arrive, without the path of the
/// item a system error names first: that is in the private folder, and the
/// line names the item itself.
fn failure_reason(reason: &str) -> String {
    let sentence = reason.rsplit_once(": ").map_or(reason, |(_, sentence)| sentence);
    let said = SystemError::from_sentence(sentence).map_or(reason, |_| sentence);
    said.replace(is_hidden_character, "\u{fffd}")
}

/// Why an item was not extracted, in a few words.
fn left_out_reason(reason: LeftOutMemberReason) -> String {
    match reason {
        LeftOutMemberReason::UnsafeLink => {
            ox_core::i18n::gettext("a link to a place outside the extracted folder")
        }
        LeftOutMemberReason::UnreadableLink => ox_core::i18n::gettext("a link whose target cannot be read"),
        LeftOutMemberReason::SpecialFile => ox_core::i18n::gettext("a special file, which holds no data"),
        LeftOutMemberReason::LinkIntoExistingFolder => {
            ox_core::i18n::gettext("a link, which is only extracted into a new folder")
        }
        LeftOutMemberReason::LinkToRenamedItem => ox_core::i18n::gettext("a link to a renamed item"),
        LeftOutMemberReason::LinkToLeftOutItem => {
            ox_core::i18n::gettext("a link to an item that was not extracted")
        }
        LeftOutMemberReason::LinkNotCreated => ox_core::i18n::gettext("a link this location cannot store"),
    }
}

/// The folder names Extract here tries, in order: `name`, `name (2)`, …
pub(crate) fn unique_folder_names(name: &str) -> impl Iterator<Item = String> + '_ {
    let first = std::iter::once(name.to_owned());
    let numbered = (2..=MAX_NAME_TRIES).map(move |number| format!("{name} ({number})"));
    first.chain(numbered)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// parity: ARC-025
    #[test]
    fn extract_here_tries_the_name_then_numbered_names() {
        let names: Vec<String> = unique_folder_names("Assets").take(3).collect();

        assert_eq!(names, ["Assets", "Assets (2)", "Assets (3)"]);
    }

    /// Each link or special file left out is named with its reason; past
    /// 20 the rest are counted.
    ///
    /// parity: ARC-016
    #[test]
    fn left_out_items_are_named_with_their_reasons_then_counted() {
        use ox_core::archive::{ExtractionSummary, LeftOutMember};
        let item = |name: &str, reason| LeftOutMember {
            name: name.to_owned(),
            reason,
        };
        let mut folder = ExtractedFolder {
            uri: "file:///home/demo/Downloads/tidewater".to_owned(),
            name: "tidewater".to_owned(),
            archive_uri: "file:///home/demo/Downloads/tidewater.zip".to_owned(),
            destination_uri: "file:///home/demo/Downloads".to_owned(),
            summary: ExtractionSummary::default(),
            left_out: Vec::new(),
            renamed: Vec::new(),
        };
        assert_eq!(extraction_changes(&folder, &[], true), None);
        let message = |folder: &ExtractedFolder| extraction_changes(folder, &[], true).expect("a message");

        folder.left_out = vec![
            item("maps/escape", LeftOutMemberReason::UnsafeLink),
            item("tools/pipe", LeftOutMemberReason::SpecialFile),
        ];
        assert_eq!(
            message(&folder),
            (
                "Some items were not extracted",
                "tidewater was extracted without these items:\n\n\
                 maps/escape (a link to a place outside the extracted folder)\n\
                 tools/pipe (a special file, which holds no data)"
                    .to_owned()
            )
        );

        folder.left_out = (0..23)
            .map(|number| {
                item(
                    &format!("icons/{number}.svg"),
                    LeftOutMemberReason::LinkNotCreated,
                )
            })
            .collect();
        let (_, text) = message(&folder);
        assert!(
            text.ends_with("icons/19.svg (a link this location cannot store)\n…and 3 more."),
            "{text}"
        );

        let long = format!("maps/{}", "x".repeat(200));
        folder.left_out = vec![
            item(
                "maps/\u{202e}gpj.exe\u{2028}next",
                LeftOutMemberReason::UnsafeLink,
            ),
            item("maps/a\u{85}b", LeftOutMemberReason::UnsafeLink),
            item(&long, LeftOutMemberReason::UnsafeLink),
        ];
        let (_, text) = message(&folder);
        let lines: Vec<&str> = text.lines().skip(2).collect();
        assert_eq!(lines.len(), 3, "no name breaks the list: {text}");
        assert!(
            lines[0].starts_with("maps/\u{fffd}gpj.exe\u{fffd}next ("),
            "{text}"
        );
        assert!(lines[1].starts_with("maps/a\u{fffd}b ("), "{text}");
        let shown_long = lines[2].split(" (").next().expect("a name");
        assert_eq!(shown_long.chars().count(), 80, "{text}");
        assert!(
            shown_long.starts_with("maps/x") && shown_long.contains('…'),
            "{text}"
        );

        // After lifting, the folder is the archive's own top folder, whose
        // name the archive chose.
        folder.name = "tide\u{202e}gpj.exe".to_owned();
        let (_, text) = message(&folder);
        assert!(
            text.starts_with("tide\u{fffd}gpj.exe was extracted without these items:"),
            "{text}"
        );
        folder.summary.file_count = 2;
        assert_eq!(
            extraction_success_text(&folder),
            "Extracted 2 files into tide\u{fffd}gpj.exe."
        );
    }

    /// Renamed items are listed with their old and new names, and with
    /// items left out in one message; either list is counted past 20.
    ///
    /// parity: ARC-014, ARC-016
    #[test]
    fn renamed_items_are_listed_alone_or_with_those_left_out() {
        use ox_core::archive::{ExtractionSummary, LeftOutMember, RenamedMember};
        let renamed = |number: usize| RenamedMember {
            name: format!("logs/day:{number}.txt"),
            new_path: format!("logs/day_{number}.txt"),
        };
        let mut folder = ExtractedFolder {
            uri: "file:///home/demo/Harbor/tidewater".to_owned(),
            name: "tidewater".to_owned(),
            archive_uri: "file:///home/demo/Downloads/tidewater.zip".to_owned(),
            destination_uri: "file:///home/demo/Harbor".to_owned(),
            summary: ExtractionSummary::default(),
            left_out: Vec::new(),
            renamed: vec![renamed(1), renamed(2)],
        };
        let list = "tidewater was extracted. These names may not work in this location, \
                    so they were changed:\n\n\
                    \u{200e}\u{2068}logs/day:1.txt\u{2069} → \u{2068}day_1.txt\u{2069}\n\
                    \u{200e}\u{2068}logs/day:2.txt\u{2069} → \u{2068}day_2.txt\u{2069}";
        assert_eq!(
            extraction_changes(&folder, &[], true),
            Some(("Some items were renamed", list.to_owned()))
        );

        folder.left_out.push(LeftOutMember {
            name: "logs/latest".to_owned(),
            reason: LeftOutMemberReason::LinkToRenamedItem,
        });
        assert_eq!(
            extraction_changes(&folder, &[], true),
            Some((
                "Some items were renamed or not extracted",
                format!(
                    "{list}\n\nThese items were not extracted:\n\nlogs/latest (a link to a renamed item)"
                )
            ))
        );

        folder.renamed = (0..23).map(renamed).collect();
        folder.left_out.clear();
        let (_, text) = extraction_changes(&folder, &[], true).expect("a message");
        assert!(
            text.ends_with("day:19.txt\u{2069} → \u{2068}day_19.txt\u{2069}\n…and 3 more."),
            "{text}"
        );
    }

    /// parity: ARC-011
    #[test]
    fn a_failure_says_the_zip_and_existing_files_are_untouched() {
        let changed = extraction_failure_text(&ArchiveError::Changed);
        assert_eq!(changed, "This archive changed while it was read. Open it again.");
        let text = extraction_failure_text(&ArchiveError::DestinationExists);

        assert!(
            text.ends_with("\n\nThe archive is unchanged. Existing files were not overwritten."),
            "{text}"
        );
    }
}
