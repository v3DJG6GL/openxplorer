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
//! rather than stopping the extraction (ARC-016); a message then names
//! each one and why, as compressing names what it left out (ARC-023).

use ox_core::archive::{shown_member_name, ArchiveError, ExtractedFolder, LeftOutMemberReason};

/// The title of the dialog of a failed extraction.
pub(crate) const EXTRACTION_STOPPED: &str = crate::i18n::message_id("Extraction stopped");

/// How many names Extract here tries before it gives up.
const MAX_NAME_TRIES: u32 = 100;

/// The title of the message after an extraction that left items out.
pub(crate) const ITEMS_NOT_EXTRACTED: &str = crate::i18n::message_id("Some items were not extracted");

/// How many left-out items the message names before it counts the rest.
const MAX_NAMED_LEFT_OUT: usize = 20;

/// The text of "Extraction stopped": the reason, then that the archive
/// and existing files were not touched.
pub(crate) fn extraction_failure_text(error: &ArchiveError) -> String {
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

/// The message after an extraction that left links or special files out
/// (ARC-016): it names each one and why, then counts any past the first
/// 20. `None` when nothing was left out. A name is shown as
/// [`shown_member_name`] makes it: hidden characters replaced and a long
/// one shortened in the middle, so no name breaks or reorders the list
/// or pushes it off the screen.
pub(crate) fn extraction_left_out_text(folder: &ExtractedFolder) -> Option<String> {
    if folder.left_out.is_empty() {
        return None;
    }
    let mut lines: Vec<String> = folder
        .left_out
        .iter()
        .take(MAX_NAMED_LEFT_OUT)
        .map(|item| {
            ox_core::i18n::format_message(
                "{name} ({reason})",
                &[
                    ("name", &shown_member_name(&item.name)),
                    ("reason", &left_out_reason(item.reason)),
                ],
            )
        })
        .collect();
    let more = folder.left_out.len().saturating_sub(MAX_NAMED_LEFT_OUT);
    if more > 0 {
        lines.push(ox_core::i18n::format_message(
            "…and {count} more.",
            &[("count", &more.to_string())],
        ));
    }
    Some(ox_core::i18n::format_message(
        "{name} was extracted without these items:\n\n{items}",
        &[
            ("name", &shown_member_name(&folder.name)),
            ("items", &lines.join("\n")),
        ],
    ))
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
        };
        assert_eq!(extraction_left_out_text(&folder), None);

        folder.left_out = vec![
            item("maps/escape", LeftOutMemberReason::UnsafeLink),
            item("tools/pipe", LeftOutMemberReason::SpecialFile),
        ];
        assert_eq!(
            extraction_left_out_text(&folder).as_deref(),
            Some(
                "tidewater was extracted without these items:\n\n\
                 maps/escape (a link to a place outside the extracted folder)\n\
                 tools/pipe (a special file, which holds no data)"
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
        let text = extraction_left_out_text(&folder).expect("a message");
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
        let text = extraction_left_out_text(&folder).expect("a message");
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
        let text = extraction_left_out_text(&folder).expect("a message");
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

    /// parity: ARC-011
    #[test]
    fn a_failure_says_the_zip_and_existing_files_are_untouched() {
        let text = extraction_failure_text(&ArchiveError::DestinationExists);

        assert!(
            text.ends_with("\n\nThe archive is unchanged. Existing files were not overwritten."),
            "{text}"
        );
    }
}
