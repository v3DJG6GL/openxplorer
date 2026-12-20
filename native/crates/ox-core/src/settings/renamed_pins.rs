// SPDX-License-Identifier: AGPL-3.0-only
//! Quick access pins following a renamed folder (SIDE-005).
//!
//! Windows 11 keeps a pinned folder pinned when it is renamed: the pin
//! goes on naming it under its new name, in its place. A pin of the
//! folder itself, or of a folder inside it, gets the new address; its
//! label follows the new name when it was the folder's own name, and a
//! label the user gave it (Edit…) is kept. The Quick access order the
//! user dragged into place follows as well, so the pin keeps its place.
//! The file keeps its format: only the addresses change.

use super::labels::{bookmark_fallback_label, pin_fallback_label};
use super::model::{Bookmark, SettingsData};
use crate::location::{safe_label, without_user};

/// `uri` as `settings.json` keeps a location: canonical, with Python's
/// escapes (`Plans%20%28old%29` for GIO's `Plans%20(old)`), and without
/// a user name (SAFE-010), also an SMB address's user, which GIO may give
/// (`smb://ada@nas/…`, `smb://WORK;ada@nas/…`) and the location rules
/// refuse, and without SMB's own port, 445 (`smb://nas:445/…` is
/// `smb://nas/…`); `None` for an address they refuse otherwise.
pub fn kept_location(uri: &str) -> Option<String> {
    super::stored_location::normalise(&smb_server_only(uri)).ok()
}

/// Whether `pins`, the user's Quick access pins, hold the folder at
/// `uri` or a folder inside it: a rename of it moves a pin.
pub fn pins_within(pins: &[Bookmark], uri: &str) -> bool {
    kept_location(uri)
        .is_some_and(|folder| pins.iter().any(|pin| moved(&pin.uri, &folder, &folder).is_some()))
}

/// `uri` without the user an SMB address names before its server, and
/// without SMB's default port.
fn smb_server_only(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix("smb://") else {
        return uri.to_owned();
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let server = authority.rsplit_once('@').map_or(authority, |(_, server)| server);
    let server = server.strip_suffix(":445").unwrap_or(server);
    format!("smb://{server}{path}")
}

/// Has `settings`' pins and Quick access order follow the rename of the
/// folder at `from` to `to`; true when anything changed. Both are read as
/// the file keeps locations ([`kept_location`]), so a pin is found
/// whatever escapes or user name GIO gives, and the new address is saved
/// without a user name.
pub(super) fn follow_rename(settings: &mut SettingsData, from: &str, to: &str) -> bool {
    let (Some(from), Some(to)) = (kept_location(from), kept_location(to)) else {
        return false;
    };
    if from == to {
        return false;
    }
    // The pins that move, by their old address: only their places in the
    // order follow, so a standard folder Quick access shows on its own
    // keeps its place even when it is the folder renamed.
    let mut renamed: Vec<(String, String)> = Vec::new();
    let mut pins: Vec<Bookmark> = Vec::with_capacity(settings.pins.len());
    for pin in &settings.pins {
        let pin = match moved(&pin.uri, &from, &to) {
            Some(uri) => {
                renamed.push((pin.uri.clone(), uri.clone()));
                Bookmark {
                    label: followed_label(&pin.label, &pin.uri, &uri),
                    uri,
                }
            }
            None => pin.clone(),
        };
        // A folder merged into one that is pinned already is pinned once.
        if !pins.iter().any(|kept| kept.uri == pin.uri) {
            pins.push(pin);
        }
    }
    if renamed.is_empty() {
        return false;
    }
    let mut order: Vec<String> = Vec::with_capacity(settings.quick_order.len());
    for uri in &settings.quick_order {
        let uri = renamed
            .iter()
            .find(|(old, _)| old == uri)
            .map_or_else(|| uri.clone(), |(_, new)| new.clone());
        if !order.contains(&uri) {
            order.push(uri);
        }
    }
    settings.pins = pins;
    settings.quick_order = order;
    true
}

/// Where `kept` is once the folder at `from` is at `to`: `to` for the
/// folder itself, the same place under `to` for an item inside it, `None`
/// for anything else.
fn moved(kept: &str, from: &str, to: &str) -> Option<String> {
    let key = without_user(kept);
    if key == from {
        return Some(to.to_owned());
    }
    let inside = format!("{}/", from.trim_end_matches('/'));
    key.strip_prefix(&inside)
        .map(|rest| format!("{}/{rest}", to.trim_end_matches('/')))
}

/// The label of a pin moved from `from` to `to`: the folder's new name
/// when `label` was its old name, given by the app, or `label` itself, one
/// the user gave it.
fn followed_label(label: &str, from: &str, to: &str) -> String {
    let fallback = if label == bookmark_fallback_label(from) {
        bookmark_fallback_label(to)
    } else if label == pin_fallback_label(from) {
        pin_fallback_label(to)
    } else {
        return label.to_owned();
    };
    safe_label(&fallback, &fallback).unwrap_or_else(|_| label.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(uri: &str, label: &str) -> Bookmark {
        Bookmark {
            uri: uri.to_owned(),
            label: label.to_owned(),
        }
    }

    /// A renamed folder's pin, and a pin of a folder inside it, follow it
    /// in place, a label of the user's own is kept and one that was the
    /// folder's name becomes the new name; other pins, and a folder whose
    /// name only starts like it, are left alone; the Quick access order
    /// follows. Every scheme alike.
    /// parity: SIDE-005, OPS-008
    #[test]
    fn pins_follow_a_renamed_folder_in_place() {
        let mut settings = SettingsData {
            pins: vec![
                pin("file:///home/ada/Notes", "Notes"),
                pin("davs://cloud.example/remote.php/dav/files/ada/Scans", "Scans"),
                pin(
                    "davs://cloud.example/remote.php/dav/files/ada/Scans/2026",
                    "This year",
                ),
                pin(
                    "davs://cloud.example/remote.php/dav/files/ada/Scans%20old",
                    "Scans old",
                ),
                pin("sftp://nas.example/srv/Plans", "Plans"),
            ],
            quick_order: vec![
                "file:///home/ada/Notes".into(),
                "davs://cloud.example/remote.php/dav/files/ada/Scans/2026".into(),
                "davs://cloud.example/remote.php/dav/files/ada/Scans".into(),
            ],
            ..SettingsData::default()
        };

        let changed = follow_rename(
            &mut settings,
            "davs://cloud.example/remote.php/dav/files/ada/Scans",
            "davs://cloud.example/remote.php/dav/files/ada/Scan%20folder",
        );

        assert!(changed);
        assert_eq!(
            settings.pins,
            [
                pin("file:///home/ada/Notes", "Notes"),
                pin(
                    "davs://cloud.example/remote.php/dav/files/ada/Scan%20folder",
                    "Scan folder"
                ),
                pin(
                    "davs://cloud.example/remote.php/dav/files/ada/Scan%20folder/2026",
                    "This year"
                ),
                pin(
                    "davs://cloud.example/remote.php/dav/files/ada/Scans%20old",
                    "Scans old"
                ),
                pin("sftp://nas.example/srv/Plans", "Plans"),
            ]
        );
        assert_eq!(
            settings.quick_order,
            [
                "file:///home/ada/Notes",
                "davs://cloud.example/remote.php/dav/files/ada/Scan%20folder/2026",
                "davs://cloud.example/remote.php/dav/files/ada/Scan%20folder",
            ]
        );

        assert!(follow_rename(
            &mut settings,
            "sftp://nas.example/srv/Plans",
            "sftp://nas.example/srv/Drawings"
        ));
        assert_eq!(
            settings.pins[4],
            pin("sftp://nas.example/srv/Drawings", "Drawings")
        );
    }

    /// A pin whose label the user gave keeps it; nothing changes for a
    /// rename that touches no pin, and a folder merged into a pinned one
    /// leaves one pin.
    /// parity: SIDE-005
    #[test]
    fn a_custom_label_stays_and_unrelated_renames_change_nothing() {
        let mut settings = SettingsData {
            pins: vec![
                pin("smb://nas.example/team/Reports", "Monthly reports"),
                pin("smb://nas.example/team/Archive", "Archive"),
            ],
            ..SettingsData::default()
        };
        let before = settings.clone();
        assert!(!follow_rename(
            &mut settings,
            "smb://nas.example/team/Other",
            "smb://nas.example/team/Else"
        ));
        assert_eq!(settings, before);

        assert!(follow_rename(
            &mut settings,
            "smb://nas.example/team/Reports",
            "smb://nas.example/team/Reports%202026"
        ));
        assert_eq!(
            settings.pins[0],
            pin("smb://nas.example/team/Reports%202026", "Monthly reports")
        );

        assert!(follow_rename(
            &mut settings,
            "smb://nas.example/team/Archive",
            "smb://nas.example/team/Reports%202026"
        ));
        assert_eq!(
            settings.pins,
            [pin("smb://nas.example/team/Reports%202026", "Monthly reports")]
        );
    }

    /// GIO's form of an address finds the pin the file keeps in Python's
    /// form, and a user name GIO gives, SMB's too, is never saved: the new
    /// address is kept without it (SAFE-010).
    /// parity: SIDE-005, SAFE-010
    #[test]
    fn gio_addresses_find_their_pins_and_no_user_name_is_saved() {
        let mut settings = SettingsData {
            pins: vec![
                pin("file:///home/ada/Plans%20%28old%29", "Plans (old)"),
                pin("sftp://nas.example/srv/Plans", "Plans"),
                pin("davs://cloud.example/files/Scans", "Scans"),
                pin("smb://nas.example/team/Reports", "Reports"),
            ],
            quick_order: vec!["file:///home/ada/Plans%20%28old%29".into()],
            ..SettingsData::default()
        };
        assert!(pins_within(&settings.pins, "file:///home/ada/Plans%20(old)"));
        assert!(pins_within(&settings.pins, "smb://WORK;ada@nas.example/team"));
        assert!(pins_within(&settings.pins, "smb://nas.example:445/team/Reports"));
        assert!(!pins_within(
            &settings.pins,
            "smb://nas.example:4450/team/Reports"
        ));
        assert!(!pins_within(&settings.pins, "file:///home/ada/Music"));

        assert!(follow_rename(
            &mut settings,
            "file:///home/ada/Plans%20(old)",
            "file:///home/ada/Plans%20(new)"
        ));
        assert_eq!(
            settings.pins[0],
            pin("file:///home/ada/Plans%20%28new%29", "Plans (new)")
        );
        assert_eq!(settings.quick_order, ["file:///home/ada/Plans%20%28new%29"]);

        assert!(follow_rename(
            &mut settings,
            "sftp://ada@nas.example/srv/Plans",
            "sftp://ada@nas.example/srv/Drawings"
        ));
        assert!(follow_rename(
            &mut settings,
            "davs://ada@cloud.example/files/Scans",
            "davs://ada@cloud.example/files/Scanned"
        ));
        assert!(follow_rename(
            &mut settings,
            "smb://WORK;ada@nas.example:445/team/Reports",
            "smb://ada@nas.example:445/team/Monthly"
        ));
        let uris: Vec<&str> = settings.pins.iter().map(|pin| pin.uri.as_str()).collect();
        assert_eq!(
            uris,
            [
                "file:///home/ada/Plans%20%28new%29",
                "sftp://nas.example/srv/Drawings",
                "davs://cloud.example/files/Scanned",
                "smb://nas.example/team/Monthly",
            ]
        );
        assert!(uris.iter().all(|uri| !uri.contains('@')), "{uris:?}");
    }

    /// A standard folder Quick access shows on its own keeps its place in
    /// the order when it is renamed: only the user's pins in it move.
    /// parity: SIDE-005
    #[test]
    fn a_standard_folder_keeps_its_place_in_the_order() {
        let mut settings = SettingsData {
            pins: vec![pin("file:///home/ada/Music/Rock", "Rock")],
            quick_order: vec![
                "file:///home/ada/Music".into(),
                "file:///home/ada/Music/Rock".into(),
            ],
            ..SettingsData::default()
        };
        assert!(follow_rename(
            &mut settings,
            "file:///home/ada/Music",
            "file:///home/ada/Tunes"
        ));
        assert_eq!(
            settings.quick_order,
            ["file:///home/ada/Music", "file:///home/ada/Tunes/Rock"]
        );
        assert!(!pins_within(&[], "file:///home/ada/Music"), "no pin, no change");
    }
}
