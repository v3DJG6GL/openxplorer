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

use ox_core::archive::{shown_member_name, ArchiveError, ExtractedFolder};

/// The title of the dialog of a failed extraction.
pub(crate) const EXTRACTION_STOPPED: &str = crate::i18n::message_id("Extraction stopped");

/// How many names Extract here tries before it gives up.
const MAX_NAME_TRIES: u32 = 100;

/// The text of "Extraction stopped": the reason, then that the archive
/// and existing files were not touched.
pub(crate) fn extraction_failure_text(error: &ArchiveError) -> String {
    ox_core::i18n::format_message(
        "{error}\n\nThe archive is unchanged. Existing files were not overwritten.",
        &[("error", &error.to_string())],
    )
}

/// The toast after an extraction: `Extracted 3 files into Assets.`
pub(crate) fn extraction_success_text(folder: &ExtractedFolder) -> String {
    let count = u64::try_from(folder.summary.file_count).unwrap_or(u64::MAX);
    let pattern = ox_core::i18n::ngettext(
        "Extracted {count} file into {name}.",
        "Extracted {count} files into {name}.",
        count,
    );
    ox_core::i18n::format_message(&pattern, &[("count", &count.to_string()), ("name", &folder.name)])
}

/// `old → new`, with each name in a direction of its own (U+2068 to
/// U+2069) and the line from left to right (U+200E), so a right-to-left
/// name neither swaps the two nor moves the arrow.
pub(crate) fn renamed_line(name: &str, new_name: &str) -> String {
    let isolated = |name| format!("\u{2068}{}\u{2069}", shown_member_name(name));
    let line = ox_core::i18n::format_message(
        "{name} → {new_name}",
        &[("name", &isolated(name)), ("new_name", &isolated(new_name))],
    );
    format!("\u{200e}{line}")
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
