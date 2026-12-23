// SPDX-License-Identifier: AGPL-3.0-only
//! Recent locations: the folders visited lately, newest first, listed
//! like a folder (SIDE-026).
//!
//! Dolphin lists them from the desktop's activity history
//! (`recentlyused:/locations`). The native app reads the desktop's
//! recently used list, `recently-used.xbel`, where every folder it lists
//! after a navigation is recorded (OPEN-025), through `GtkRecentManager`.
//! That honours the desktop's privacy settings: with "remember recent
//! files" off the list is empty, and entries older than the desktop's
//! maximum age are left out. "Clear recent locations" removes the folders
//! from that list and leaves the recent files alone.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use ox_core::entry::{self, Entry, EntryError};
use ox_core::integration::FOLDER_CONTENT_TYPE;
use ox_core::location::{is_server_location, is_smb_share_root, LocationContext};
use ox_core::places::{NetworkKind, NetworkLocation};

use crate::places::{is_share_connected, network_row};
use crate::volumes::VolumeRow;

/// The most folders the list shows.
const MAX_RECENT_LOCATIONS: usize = 500;

/// How long a folder's place may take to describe it: the list shows
/// without a server that is slower.
#[cfg(not(test))]
const ANSWER_TIME: Duration = Duration::from_millis(500);
/// Tests share the machine with many others.
#[cfg(test)]
const ANSWER_TIME: Duration = Duration::from_secs(10);

/// The folders of the desktop's recently used list, newest visit first,
/// within the desktop's privacy settings.
pub(crate) fn recent_folder_uris() -> Vec<String> {
    recent_folders_with_time()
        .into_iter()
        .map(|(uri, _)| uri)
        .collect()
}

/// 返回桌面最近使用列表中的文件夹及其访问时间（Unix 秒），按最近访问倒序排列并遵守隐私策略。
fn recent_folders_with_time() -> Vec<(String, i64)> {
    let policy = crate::app_context::desktop_recent_policy();
    if !policy.remember {
        return Vec::new();
    }
    let mut folders: Vec<gtk::RecentInfo> = gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter(|info| info.mime_type() == FOLDER_CONTENT_TYPE)
        .filter(|info| {
            policy
                .max_age_days
                .is_none_or(|days| u64::try_from(info.age()).is_ok_and(|age| age <= days))
        })
        .collect();
    folders.sort_by_key(|info| std::cmp::Reverse(last_used(info)));
    newest_of_each_with(
        folders
            .iter()
            .map(|info| (info.uri().to_string(), last_used(info))),
        |(uri, _)| uri.as_str(),
    )
    .take(MAX_RECENT_LOCATIONS)
    .collect()
}

/// When `info`'s folder was last used. Recording a folder again moves only
/// GTK's `modified` on, and other programs may move only `visited`.
fn last_used(info: &gtk::RecentInfo) -> i64 {
    info.modified().to_unix().max(info.visited().to_unix())
}

/// 按 SMB 大小写不敏感规则对同一位置的多个拼写去重，保留最先出现（最新访问）的项。
fn newest_of_each_with<T>(
    items: impl Iterator<Item = T>,
    uri_of: impl Fn(&T) -> &str,
) -> impl Iterator<Item = T> {
    let mut seen = HashSet::new();
    items.filter(move |item| {
        let uri = uri_of(item);
        let key = match ox_core::places::network_key(uri) {
            Ok(key) if ox_core::location::is_smb_location(uri) => format!("{key:?}"),
            _ => uri.to_owned(),
        };
        seen.insert(key)
    })
}

/// `uris`, newest first, each folder once: two spellings of one SMB folder
/// that differ only in case (`smb://nas/Private` and `smb://nas/private`,
/// as a share typed and the share mounted spell it) are one folder, as SMB
/// names ignore case, and its newest visit stands for it.
#[cfg(test)]
fn newest_of_each(uris: impl Iterator<Item = String>) -> impl Iterator<Item = String> {
    newest_of_each_with(uris, String::as_str)
}

/// What Recent locations needs to know of the network to list its folders:
/// which are on it, their icons and whether they are connected.
#[derive(Debug, Clone, Default)]
pub(crate) struct NetworkPlaces {
    /// Which locations are on the network, and their names.
    pub(crate) locations: LocationContext,
    /// The Network list, for the icons.
    pub(crate) rows: Vec<NetworkLocation>,
    /// What is mounted now.
    pub(crate) volumes: Vec<VolumeRow>,
}

impl NetworkPlaces {
    /// Whether the folder at `uri` is on a server that is not connected,
    /// which is not asked about it: that could wait for the server or ask
    /// for a password.
    fn is_unconnected(&self, uri: &str) -> bool {
        is_server_location(uri) && !is_share_connected(uri, &self.volumes)
    }

    /// The Network row whose icon the folder at `uri` shows: its own, else
    /// that of a share, as [`crate::icons::Art::for_smb_location`] gives a
    /// folder inside one; `None` for a folder that is not on the network.
    fn row_for(&self, uri: &str) -> Option<Box<NetworkLocation>> {
        self.locations.is_network_location(uri).then(|| {
            Box::new(
                network_row(&self.rows, uri)
                    .cloned()
                    .unwrap_or_else(|| NetworkLocation {
                        uri: uri.to_owned(),
                        label: String::new(),
                        is_saved: false,
                        is_connected: true,
                        kind: NetworkKind::Share,
                    }),
            )
        })
    }

    /// The row of the folder at `uri`, visited at `visited`: as `answer`
    /// describes it, or by its address alone where nobody was asked or
    /// answered in time, or a server could not say. `None` for a folder
    /// that is gone, and for one of this computer that cannot be read.
    fn row(&self, uri: &str, visited: i64, answer: Answer) -> Option<Entry> {
        let mut entry = match answer {
            Some(Ok(entry)) if entry.is_dir => entry,
            Some(Ok(_) | Err(EntryError::NotFound(_) | EntryError::NotDirectory(_))) => return None,
            Some(Err(_)) if !self.locations.is_network_location(uri) => return None,
            Some(Err(_)) | None => Entry::unread_folder(uri.to_owned(), self.locations.title_for(uri)),
        };
        if is_smb_share_root(uri) {
            // One name for a share, connected or not.
            entry.name = self.locations.title_for(uri);
        }
        // 使用最近记录的访问时间而非目录自身的 mtime/atime，使最近位置按访问先后排序。
        entry.meta.recent_used = Some(visited);
        entry.meta.network_row = self.row_for(uri);
        Some(entry)
    }
}

/// What a visited folder's place said about it; `None` where its server was
/// not asked, or its place did not answer in time.
type Answer = Option<Result<Entry, EntryError>>;

#[cfg(test)]
thread_local! {
    /// The folders asked about, for [`asked_about`].
    static ASKED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The folders asked about since the last call, for tests.
#[cfg(test)]
pub(crate) fn asked_about() -> Vec<String> {
    ASKED.take()
}

/// Asks about the folder at `uri` for at most [`ANSWER_TIME`].
async fn ask(uri: &str) -> Answer {
    #[cfg(test)]
    ASKED.with_borrow_mut(|asked| asked.push(uri.to_owned()));
    let file = gio::File::for_uri(uri);
    let query = file.query_info_future(
        entry::ATTRIBUTES,
        gio::FileQueryInfoFlags::NONE,
        glib::Priority::DEFAULT,
    );
    match glib::future_with_timeout(ANSWER_TIME, query).await {
        Ok(Ok(info)) => Some(Ok(entry::entry_from_info(&file, &info))),
        Ok(Err(error)) => Some(Err(EntryError::from(error))),
        Err(_) => None,
    }
}

/// The rows of `folders`, asking about all of them at once.
async fn rows_of(folders: Vec<(String, i64)>, network: &Rc<NetworkPlaces>) -> Vec<Entry> {
    let asked: Vec<_> = folders
        .into_iter()
        .map(|(uri, visited)| {
            let network = Rc::clone(network);
            glib::spawn_future_local(async move {
                let answer = ask(&uri).await;
                let mut entry = network.row(&uri, visited, answer)?;
                // Its colour tags, read off the main thread, as a listing
                // reads them.
                if ox_core::tags::enabled() {
                    entry.meta.colour_tags = gio::spawn_blocking(move || ox_core::tags::load(&uri))
                        .await
                        .ok()
                        .flatten();
                }
                Some(entry)
            })
        })
        .collect();
    let mut rows = Vec::with_capacity(asked.len());
    for row in asked {
        rows.extend(row.await.ok().flatten());
    }
    rows
}

/// Lists the recent folders: those of this computer that still exist and
/// those on servers that are not connected at once, then those on
/// connected servers as soon as these answered, or did not in time.
pub(crate) async fn list_recent_locations(network: NetworkPlaces, on_batch: impl Fn(Vec<Entry>)) {
    let network = Rc::new(network);
    let (unconnected, reachable): (Vec<_>, Vec<_>) = recent_folders_with_time()
        .into_iter()
        .partition(|(uri, _)| network.is_unconnected(uri));
    let (connected, local): (Vec<_>, Vec<_>) = reachable
        .into_iter()
        .partition(|(uri, _)| network.locations.is_network_location(uri));
    let unread = unconnected
        .iter()
        .filter_map(|(uri, visited)| network.row(uri, *visited, None));
    let mut first: Vec<Entry> = unread.collect();
    first.extend(rows_of(local, &network).await);
    if !show_rows(first, &on_batch) {
        return;
    }
    show_rows(rows_of(connected, &network).await, &on_batch);
}

/// Hands `rows` to `on_batch`, unless the desktop stopped remembering what
/// was used while they were read; whether it still does.
fn show_rows(rows: Vec<Entry>, on_batch: &impl Fn(Vec<Entry>)) -> bool {
    let remembers = crate::app_context::desktop_recent_policy().remember;
    if remembers && !rows.is_empty() {
        on_batch(rows);
    }
    remembers
}

/// Removes every folder from the desktop's recently used list; its files
/// stay. Tests clear only a private data folder (native/tools/check.py).
pub(crate) fn clear_recent_locations() {
    #[cfg(test)]
    if !gtk::glib::user_data_dir().starts_with(std::env::temp_dir()) {
        return;
    }
    let manager = gtk::RecentManager::default();
    for info in manager.items() {
        if info.mime_type() == FOLDER_CONTENT_TYPE {
            // An item another program removed meanwhile is already gone.
            let _ = manager.remove_item(&info.uri());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::Art;
    use crate::test_support::folder_entry;

    /// Network places with `rows` in the Network list and nothing mounted.
    fn network(rows: Vec<NetworkLocation>) -> NetworkPlaces {
        NetworkPlaces {
            rows,
            ..NetworkPlaces::default()
        }
    }

    /// A folder that is gone is left out wherever it was, one of this
    /// computer that cannot be read too; one whose server did not answer
    /// is listed by its address.
    ///
    /// parity: SIDE-026
    #[test]
    fn only_a_server_that_does_not_answer_leaves_a_folder_listed() {
        let places = network(Vec::new());
        let share = "smb://harbornas.local/projects/Plans";
        let local = "file:///home/ana/Plans";
        let gone = || Some(Err(EntryError::NotFound("gone".to_owned())));
        let unreadable = || Some(Err(EntryError::Failed("no answer".to_owned())));
        for uri in [share, local] {
            assert!(places.row(uri, 1, gone()).is_none(), "{uri}");
        }
        assert!(places.row(local, 1, unreadable()).is_none());
        for answer in [unreadable(), None] {
            let entry = places.row(share, 7, answer).expect("a row");
            assert_eq!((entry.name.as_str(), entry.uri.as_str()), ("Plans", share));
            assert!(entry.is_dir);
            assert_eq!(entry.meta.recent_used, Some(7));
        }
    }

    /// A folder on the network shows the icon of its Network row, a mapped
    /// drive as a drive, and one inside a share the share's; a folder of
    /// this computer keeps its own.
    ///
    /// parity: SIDE-026
    #[test]
    fn network_folders_show_the_icons_of_the_network() {
        let mapped = NetworkLocation {
            uri: "smb://harbornas.local/media".to_owned(),
            label: "Media (M:)".to_owned(),
            is_saved: true,
            is_connected: true,
            kind: NetworkKind::Share,
        };
        let places = network(vec![mapped.clone()]);
        let art = |uri: &str| {
            let answer = Some(Ok(folder_entry("Plans")));
            Art::usual_for_entry(&places.row(uri, 1, answer).expect("a row"))
        };
        assert_eq!(art("smb://harbornas.local/media"), Art::for_network_row(&mapped));
        assert_ne!(Art::for_network_row(&mapped), Art::SHARE);
        assert_eq!(art("smb://harbornas.local/media/Films"), Art::SHARE);
        assert_eq!(art("file:///home/ana/Plans"), Art::Folder);
        assert_eq!(Art::usual_for_entry(&folder_entry("Plans")), Art::Folder);
    }

    /// Recent locations lists a share once however its case was spelled,
    /// at its newest visit; local folders keep their case.
    ///
    /// parity: SIDE-026
    #[test]
    fn a_share_spelled_in_two_cases_is_listed_once() {
        let uris = [
            "smb://harbornas.local/private",
            "file:///home/ana/Plans",
            "smb://harbornas.local/Private",
            "file:///home/ana/plans",
        ];

        let listed: Vec<String> = newest_of_each(uris.iter().map(|uri| (*uri).to_owned())).collect();

        assert_eq!(
            listed,
            [
                "smb://harbornas.local/private",
                "file:///home/ana/Plans",
                "file:///home/ana/plans"
            ]
        );
    }
}
