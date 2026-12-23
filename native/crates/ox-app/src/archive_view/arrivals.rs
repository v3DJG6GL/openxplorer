// SPDX-License-Identifier: AGPL-3.0-only
//! What of an archive reached a folder that already existed (ARC-012,
//! ARC-016). The archive is unpacked into a private folder, whose items
//! are then moved in; whatever is left there is deleted with it. An item
//! the user skipped, or that failed, is therefore only in the archive,
//! and one with a new name has it only if it arrived.

use std::collections::{HashMap, HashSet};

use gtk::gio;
use gtk::prelude::*;
use ox_core::archive::ExtractedFolder;
use ox_core::transfer::TransferResult;

/// An unpacked item that failed to arrive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotArrived {
    /// Its path in the archive.
    pub(crate) name: String,
    /// Why.
    pub(crate) reason: String,
}

/// The path `path` and the folders above it, the longest first.
fn upwards(path: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(path), |path| path.rsplit_once('/').map(|(folder, _)| folder))
}

/// Compares `folder`, the private folder an archive was unpacked into,
/// with `result`, that of moving its items on: keeps of its renamed items
/// those that arrived, each with the name it has now, and returns the
/// items that failed to arrive. An entry inside a folder is returned by
/// itself, unless the whole folder failed.
pub(crate) fn settle_arrivals(folder: &mut ExtractedFolder, result: &TransferResult) -> Vec<NotArrived> {
    let unpacked = gio::File::for_uri(&folder.uri);
    let path_of = |uri: &str| {
        let path = unpacked.relative_path(&gio::File::for_uri(uri))?;
        path.into_os_string().into_string().ok()
    };
    let missing: Vec<(String, &str)> = result
        .failures
        .iter()
        .filter(|failure| !failure.arrived)
        .filter_map(|failure| Some((path_of(&failure.uri)?, failure.reason.as_str())))
        .collect();
    let missing_paths: HashSet<&str> = missing.iter().map(|(path, _)| path.as_str()).collect();
    let is_missing = |path: &str| upwards(path).any(|path| missing_paths.contains(path));

    let archive_names: HashMap<&str, &str> = folder
        .renamed
        .iter()
        .map(|item| (item.new_path.as_str(), item.name.as_str()))
        .collect();
    // Below the last renamed folder every name is the archive's.
    let archive_name = |path: &str| {
        let renamed = upwards(path).find_map(|above| Some((above, archive_names.get(above)?)));
        renamed.map_or_else(
            || path.to_owned(),
            |(above, name)| format!("{name}{}", &path[above.len()..]),
        )
    };
    let not_arrived = missing
        .iter()
        .filter(|(path, _)| path.rsplit_once('/').is_none_or(|(above, _)| !is_missing(above)))
        .map(|(path, reason)| NotArrived {
            name: archive_name(path),
            reason: (*reason).to_owned(),
        })
        .collect();

    // Each item that was moved, with where it is now.
    let mut arrived: HashMap<String, Option<String>> = result
        .landed
        .iter()
        .filter_map(|landed| {
            let name = gio::File::for_uri(&landed.destination).basename()?;
            Some((path_of(&landed.source)?, name.into_os_string().into_string().ok()))
        })
        .collect();
    let late_failures = result.failures.iter().filter(|failure| failure.arrived);
    arrived.extend(late_failures.filter_map(|failure| Some((path_of(&failure.uri)?, None))));
    // A folder merged into one of its name arrived with its first item.
    let merged: HashSet<&str> = arrived.keys().flat_map(|path| upwards(path)).collect();
    let mut renamed = std::mem::take(&mut folder.renamed);
    renamed.retain_mut(|item| {
        let has_arrived = merged.contains(item.new_path.as_str())
            || upwards(&item.new_path).any(|path| arrived.contains_key(path));
        if !has_arrived || is_missing(&item.new_path) {
            return false;
        }
        if let Some(Some(name)) = arrived.get(&item.new_path) {
            item.new_path = match item.new_path.rsplit_once('/') {
                Some((above, _)) => format!("{above}/{name}"),
                None => name.clone(),
            };
        }
        true
    });
    folder.renamed = renamed;
    not_arrived
}

#[cfg(test)]
mod tests {
    use ox_core::archive::{ExtractionSummary, RenamedMember};
    use ox_core::transfer::{Landed, TransferFailure};

    use super::*;

    const UNPACKED: &str = "file:///home/demo/Harbor/.private";

    /// The URI of the unpacked item at `path`.
    fn unpacked(path: &str) -> String {
        gio::File::for_uri(UNPACKED).child(path).uri().to_string()
    }

    /// The item at `path`, now called `name` in the chosen folder.
    fn landed(path: &str, name: &str) -> Landed {
        Landed {
            source: unpacked(path),
            destination: gio::File::for_uri("file:///home/demo/Harbor")
                .child(name)
                .uri()
                .to_string(),
        }
    }

    fn failure(path: &str, arrived: bool) -> TransferFailure {
        TransferFailure {
            uri: unpacked(path),
            reason: "Access is denied.".to_owned(),
            arrived,
        }
    }

    /// The renamed items that arrived, as `old > new`, and the items that
    /// did not, when moving gives `result`.
    fn settled(renamed: &[(&str, &str)], result: &TransferResult) -> (Vec<String>, Vec<String>) {
        let mut folder = ExtractedFolder {
            uri: UNPACKED.to_owned(),
            name: "Harbor".to_owned(),
            archive_uri: "file:///home/demo/Downloads/tidewater.tar".to_owned(),
            destination_uri: "file:///home/demo/Harbor".to_owned(),
            summary: ExtractionSummary::default(),
            left_out: Vec::new(),
            renamed: renamed
                .iter()
                .map(|(name, new_path)| RenamedMember {
                    name: (*name).to_owned(),
                    new_path: (*new_path).to_owned(),
                })
                .collect(),
        };
        let not_arrived = settle_arrivals(&mut folder, result);
        (
            folder
                .renamed
                .iter()
                .map(|item| format!("{} > {}", item.name, item.new_name()))
                .collect(),
            not_arrived.into_iter().map(|item| item.name).collect(),
        )
    }

    /// Only items that arrived are renamed items, under the names they
    /// have now: not one the user skipped or that failed.
    ///
    /// parity: ARC-014, ARC-016
    #[test]
    fn a_renamed_item_is_listed_only_when_it_arrived() {
        let renamed = [
            ("readme.txt", "readme (2).txt"),
            ("logs/10:30.txt", "logs/10_30.txt"),
            ("skipped:1", "skipped_1"),
            ("failed:1", "failed_1"),
            ("failed:1/deep:1", "failed_1/deep_1"),
            ("merged:1", "merged_1"),
            ("merged:1/a:1", "merged_1/a_1"),
            ("merged:1/b:1", "merged_1/b_1"),
            ("late:1", "late_1"),
        ];
        let result = TransferResult {
            landed: vec![
                landed("readme (2).txt", "readme (2) (2).txt"),
                landed("logs", "logs"),
                landed("merged_1/a_1", "a_1"),
            ],
            skipped: vec![unpacked("skipped_1"), unpacked("merged_1/b_1")],
            failures: vec![failure("failed_1", false), failure("late_1", true)],
            ..TransferResult::default()
        };

        let (arrived, not_arrived) = settled(&renamed, &result);

        assert_eq!(
            arrived,
            [
                "readme.txt > readme (2) (2).txt",
                "logs/10:30.txt > 10_30.txt",
                "merged:1 > merged_1",
                "merged:1/a:1 > a_1",
                "late:1 > late_1",
            ]
        );
        assert_eq!(not_arrived, ["failed:1"]);
    }

    /// An item that did not arrive is named by its path in the archive,
    /// one below a renamed folder too; what is inside a folder that failed
    /// as a whole is not named again, and what is in a folder that arrived
    /// without it is.
    ///
    /// parity: ARC-016, OPS-047
    #[test]
    fn items_that_did_not_arrive_are_named_as_in_the_archive() {
        let renamed = [("x:y", "x_y"), ("x:y/a:b", "x_y/a_b")];
        let result = TransferResult {
            landed: vec![landed("x_y", "x_y"), landed("notes", "notes")],
            failures: vec![
                failure("x_y/a_b/plan: 1.txt", false),
                failure("notes/deep/one.txt", false),
                failure("notes/deep", false),
                failure("notes/two.txt", false),
            ],
            ..TransferResult::default()
        };

        let (arrived, not_arrived) = settled(&renamed, &result);

        assert_eq!(arrived, ["x:y > x_y", "x:y/a:b > a_b"]);
        assert_eq!(
            not_arrived,
            ["x:y/a:b/plan: 1.txt", "notes/deep", "notes/two.txt"]
        );
    }
}
