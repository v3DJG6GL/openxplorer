// SPDX-License-Identifier: AGPL-3.0-only
//! Tabs that show a previous version: Browse, the tab marker and the
//! banner (PROP-021, PROP-022).
//!
//! Ports Browse of `renderVersionsPanel`, `snapshotFor`, the snapshot part
//! of `renderTabs` and `renderSnapshotBanner` in `v2.0.0:desktop/ui/app.js`.
//! Browse opens a snapshot folder in a new foreground tab tagged with the
//! snapshot; a tab inside a snapshot, tagged or found by its location,
//! gets the amber edge and "Previous version" badge, and the banner under
//! the command bar describes it while its tab is in front. Settings ›
//! Appearance can leave both out (`markPreviousVersions`), as Windows 11
//! shows a previous version as a plain folder; it stays read-only. The
//! same setting has a snapshot's own folder on a server that lists empty
//! say it may not be ready yet, rather than that it is empty (PROP-042).

use gtk::subclass::prelude::*;
use ox_core::location::is_server_location;
use ox_core::versions::{snapshot_location, SnapshotLocation};

use crate::properties::SnapshotTarget;

use super::empty_page::EmptyState;
use super::watch_state::interval_text;

use super::session::{TabId, TabPlacement};
use super::tab_strip::TabView;
use super::BrowserWindow;

impl BrowserWindow {
    /// Opens a snapshot folder in a new tab, tagged with its snapshot
    /// (Browse).
    pub(crate) fn browse_snapshot(&self, target: SnapshotTarget) {
        self.refresh_snapshot_roots();
        if let Err(error) = self.open_tab(&target.uri, TabPlacement::Foreground) {
            self.show_message(&error.to_string());
            return;
        }
        let Some(tab) = self.imp().session.borrow().active_id() else {
            return;
        };
        let snapshot = SnapshotLocation::Snapshot {
            root: target.root,
            name: target.label,
        };
        self.imp()
            .item_dialogs
            .snapshot_tabs
            .borrow_mut()
            .push((tab, snapshot));
        self.render_location();
    }

    /// The snapshot tab `id` shows, if any: the one Browse tagged it with
    /// while it stays inside it, else the one its location is in
    /// (`snapshotFor`).
    fn snapshot_of_tab(&self, id: TabId, uri: &str) -> Option<SnapshotLocation> {
        let tagged = self
            .imp()
            .item_dialogs
            .snapshot_tabs
            .borrow()
            .iter()
            .find(|(tab, snapshot)| *tab == id && is_within(uri, snapshot.root()))
            .map(|(_, snapshot)| snapshot.clone());
        tagged.or_else(|| snapshot_location(uri, &self.imp().locations.borrow().snapshot_roots))
    }

    /// Whether Settings marks the tabs that show a previous version.
    fn marks_previous_versions(&self) -> bool {
        self.context().settings_data().preferences.mark_previous_versions
    }

    /// Marks the tabs that show a previous version.
    pub(super) fn mark_snapshot_tabs(&self, views: &mut [TabView]) {
        if !self.marks_previous_versions() {
            return;
        }
        let uris: Vec<(TabId, String)> = {
            let session = self.imp().session.borrow();
            session
                .tabs()
                .iter()
                .map(|tab| (tab.id, tab.uri().to_owned()))
                .collect()
        };
        for view in views.iter_mut() {
            let uri = uris
                .iter()
                .find(|(id, _)| *id == view.id)
                .map(|(_, uri)| uri.as_str());
            let snapshot = uri.and_then(|uri| self.snapshot_of_tab(view.id, uri));
            if let Some(snapshot) = snapshot {
                view.tooltip.push_str(" · ");
                view.tooltip
                    .push_str(ox_core::i18n::gettext_static("Previous version"));
                view.tooltip.push_str(" · ");
                view.tooltip.push_str(snapshot.label());
                view.previous_version = Some(snapshot.label().to_owned());
            }
        }
    }

    /// Shows the banner when the active tab is inside a snapshot.
    pub(super) fn show_snapshot_banner(&self) {
        let active = self
            .imp()
            .session
            .borrow()
            .active()
            .map(|tab| (tab.id, tab.uri().to_owned()));
        let snapshot = active
            .filter(|_| self.marks_previous_versions())
            .and_then(|(id, uri)| self.snapshot_of_tab(id, &uri));
        self.snapshot_banner().show_snapshot(snapshot.as_ref());
    }

    /// What an empty listing of tab `id` says when its location is a
    /// previous version's own folder on a server (PROP-042): the server
    /// may not have made the snapshot readable yet, as ZFS mounts one
    /// only once it is used and Samba lists it empty until then, or it
    /// may really be empty. `None` elsewhere, and while Settings leaves
    /// previous versions unmarked, as Windows 11 shows an empty folder.
    pub(super) fn empty_snapshot_state(&self, id: TabId) -> Option<EmptyState> {
        if !self.marks_previous_versions() {
            return None;
        }
        let (uri, rechecks) = {
            let session = self.imp().session.borrow();
            let tab = session.tab(id)?;
            let rechecks = tab.watch.as_ref().is_some_and(|watch| !watch.is_live());
            (tab.uri().to_owned(), rechecks)
        };
        let snapshot = self.snapshot_of_tab(id, &uri);
        let checks_every = rechecks.then(|| interval_text(self.fallback_seconds()));
        empty_snapshot_page(&uri, snapshot.as_ref(), checks_every)
    }

    /// Reads the known snapshot collections again, which mark tabs and
    /// the banner.
    pub(super) fn refresh_snapshot_roots(&self) {
        let roots = self.context().previous_versions().snapshot_roots();
        self.imp().locations.borrow_mut().snapshot_roots = roots;
    }
}

/// The page an empty listing of `uri` shows when `uri` is the own folder
/// of the previous version `snapshot` on a server; `None` for a folder
/// below it, which ZFS has already made readable, and for a folder on
/// this computer, which ZFS makes readable as it is opened.
/// `checks_every` is how often the folder is listed again by itself.
fn empty_snapshot_page(
    uri: &str,
    snapshot: Option<&SnapshotLocation>,
    checks_every: Option<String>,
) -> Option<EmptyState> {
    let Some(SnapshotLocation::Snapshot { root, .. }) = snapshot else {
        return None;
    };
    let is_own_folder = root.trim_end_matches('/') == uri.trim_end_matches('/');
    (is_server_location(uri) && is_own_folder).then_some(EmptyState::EmptySnapshot { checks_every })
}

/// True when `uri` is `root` or lies below it (`within` in
/// `snapshot-meta.js`).
fn is_within(uri: &str, root: &str) -> bool {
    let root = root.trim_end_matches('/');
    let uri_trimmed = uri.trim_end_matches('/');
    uri_trimmed == root || uri.starts_with(&format!("{root}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// parity: PROP-021
    #[test]
    fn a_tagged_root_covers_its_folder_and_what_is_below_it_only() {
        let root = "smb://nas/share/.snapshot/daily.2026-09-05";

        assert!(is_within(root, root));
        assert!(is_within(&format!("{root}/Projects"), root));
        assert!(!is_within("smb://nas/share/.snapshot/daily.2026-09-050", root));
    }

    /// parity: PROP-042
    #[test]
    fn only_an_empty_snapshots_own_folder_on_a_server_may_not_be_ready() {
        let page = |uri: &str| {
            let snapshot = snapshot_location(uri, &[]);
            empty_snapshot_page(uri, snapshot.as_ref(), Some("30 seconds".to_owned()))
        };
        let expected = Some(EmptyState::EmptySnapshot {
            checks_every: Some("30 seconds".to_owned()),
        });
        let root = "smb://nas/share/media/.zfs/snapshot/auto-2026-12-19_23-00";
        assert_eq!(page(root), expected);
        assert_eq!(page(&format!("{root}/")), expected);
        assert_eq!(page("sftp://nas/srv/.snapshot/daily.2026-09-05"), expected);
        assert_eq!(page("smb://nas/share/@GMT-2026.09.05-18.00.00"), expected);
        // A folder inside a snapshot is read once the snapshot is.
        assert_eq!(page(&format!("{root}/Photos")), None);
        // The collection, a live folder and a snapshot on this computer
        // are what they list.
        assert_eq!(page("smb://nas/share/media/.zfs/snapshot"), None);
        assert_eq!(page("smb://nas/share/media"), None);
        assert_eq!(
            page("file:///srv/media/.zfs/snapshot/auto-2026-12-19_23-00"),
            None
        );
        // Without a timer, the page offers Try again only.
        let snapshot = snapshot_location(root, &[]);
        assert_eq!(
            empty_snapshot_page(root, snapshot.as_ref(), None),
            Some(EmptyState::EmptySnapshot { checks_every: None })
        );
    }
}
