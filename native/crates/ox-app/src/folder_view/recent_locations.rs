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

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gtk::prelude::*;
use gtk::{gio, glib};
use ox_core::entry::{self, Entry, EntryError};
use ox_core::integration::FOLDER_CONTENT_TYPE;
use ox_core::location::{is_server_location, is_smb_server, is_smb_share_root, LocationContext};
use ox_core::places::{NetworkKind, NetworkLocation};

use super::loader::Listing;
use crate::places::{is_share_connected, network_row};
use crate::thumbnails::Slots;
use crate::volumes::VolumeRow;

/// The most folders the list shows.
const MAX_RECENT_LOCATIONS: usize = 500;

/// How long a mount may say nothing before the list shows its folders by
/// their address alone. Their rows follow once it answers.
const ANSWER_TIME: Duration = Duration::from_millis(500);

/// How often the list shows the rows that arrived.
const SHOWN_EVERY: Duration = Duration::from_millis(100);

/// How many folders of one mount are asked about at once. One that hangs
/// keeps this many of GIO's threads and no more, however often the list is
/// opened, and holds up no folder elsewhere.
const ASKED_AT_ONCE: usize = 4;

thread_local! {
    /// The slots of each mount, by [`mount_of`].
    static ASKING: RefCell<HashMap<String, Rc<Slots>>> = RefCell::default();
    /// The listings that wait for each folder being asked, by its address.
    static ANSWERING: RefCell<HashMap<String, Vec<Asker>>> = RefCell::default();
}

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
    /// folder inside one, with the red cross while the share is not
    /// connected; `None` for a folder that is not on the network.
    fn row_for(&self, uri: &str) -> Option<Box<NetworkLocation>> {
        self.locations.is_network_location(uri).then(|| {
            Box::new(
                network_row(&self.rows, uri)
                    .cloned()
                    .unwrap_or_else(|| NetworkLocation {
                        uri: uri.to_owned(),
                        label: String::new(),
                        is_saved: false,
                        is_connected: is_smb_server(uri) || !self.is_unconnected(uri),
                        kind: if is_smb_server(uri) {
                            NetworkKind::Server
                        } else {
                            NetworkKind::Share
                        },
                    }),
            )
        })
    }

    /// The row of the folder at `uri`, visited at `visited`: as `answer`
    /// describes it, or by its address alone where nobody was asked or
    /// answered yet, or a server could not say. `None` for a folder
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
/// not asked, or its place did not answer yet.
type Answer = Option<Result<Entry, EntryError>>;

#[cfg(test)]
thread_local! {
    /// The folders asked about, for [`asked_about`].
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// How long each answer takes, for [`answer_after`].
    static DELAY: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
    /// A mount point besides those of this computer, for [`pretend_mount_at`].
    static PRETENDED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The folders asked about since the last call, for tests.
#[cfg(test)]
pub(crate) fn asked_about() -> Vec<String> {
    ASKED.take()
}

/// Has every folder answer only after `delay`, as on a slow disk, for tests.
#[cfg(test)]
pub(crate) fn answer_after(delay: Duration) {
    DELAY.set(delay);
}

/// Takes `path` for a mount point, for tests.
#[cfg(test)]
pub(crate) fn pretend_mount_at(path: Option<PathBuf>) {
    PRETENDED.replace(path);
}

/// The mount points of this computer, from the kernel's table, which waits
/// for no disk.
fn mount_points() -> HashSet<PathBuf> {
    let points = ox_core::sizes::read_mount_points().unwrap_or_default();
    #[cfg(test)]
    let points = points
        .into_iter()
        .chain(PRETENDED.with_borrow(Clone::clone))
        .collect();
    points
}

/// The mount the folder at `uri` is on: the deepest of `points` above it,
/// or its server. A link on the way is not followed, as that could wait.
fn mount_of(uri: &str, points: &HashSet<PathBuf>) -> String {
    if let Some(path) = gio::File::for_uri(uri)
        .path()
        .filter(|_| uri.starts_with("file:"))
    {
        let mount = path.ancestors().find(|above| points.contains(*above));
        return mount.unwrap_or(Path::new("/")).to_string_lossy().into_owned();
    }
    uri.splitn(4, '/').take(3).collect::<Vec<_>>().join("/")
}

/// Asks the folder at `uri` what it is, with its colour tags, which are
/// read off the main thread as a listing reads them.
async fn ask(uri: &str) -> Result<Entry, EntryError> {
    #[cfg(test)]
    {
        ASKED.with_borrow_mut(|asked| asked.push(uri.to_owned()));
        glib::timeout_future(DELAY.get()).await;
        crate::test_support::held::wait_while_held(&crate::test_support::held::lookup_key(uri)).await;
    }
    let file = gio::File::for_uri(uri);
    let info = file
        .query_info_future(
            entry::ATTRIBUTES,
            gio::FileQueryInfoFlags::NONE,
            glib::Priority::DEFAULT,
        )
        .await?;
    let mut entry = entry::entry_from_info(&file, &info);
    if ox_core::tags::enabled() {
        let uri = uri.to_owned();
        entry.meta.colour_tags = gio::spawn_blocking(move || ox_core::tags::load(&uri))
            .await
            .ok()
            .flatten();
    }
    Ok(entry)
}

/// The folders of one mount that have not answered yet.
struct Mount {
    /// Each folder's visit, by its address.
    waiting: HashMap<String, i64>,
    /// When the mount last answered. A folder is asked as soon as another
    /// answered, so this is also when the oldest question was asked.
    heard: Instant,
    /// Asks the folders in turn; dropping it stops that.
    _asking: Listing,
}

/// Whether the folder at `uri` is being asked already, for a listing that
/// may be left by now; its answer then goes to `answers` too. A link can
/// lead to a mount that hangs, so asking again would take another of the
/// slots of the mount the link is on.
fn is_being_asked(uri: &str, key: &str, answers: &Sender<Told>) -> bool {
    ANSWERING.with_borrow_mut(|answering| {
        let Some(listings) = answering.get_mut(uri) else {
            return false;
        };
        listings.retain(|(_, listing)| !listing.is_closed());
        listings.push((key.to_owned(), answers.clone()));
        true
    })
}

impl Mount {
    /// Asks `folders` in the order given, [`ASKED_AT_ONCE`] at a time and
    /// none that is still being asked, and sends `answers` each with `key`
    /// and its address.
    fn ask(key: &str, folders: Vec<(String, i64)>, answers: &Sender<Told>) -> Self {
        let slots = ASKING.with_borrow_mut(|asking| {
            let slots = asking.entry(key.to_owned());
            Rc::clone(slots.or_insert_with(|| Rc::new(Slots::new(ASKED_AT_ONCE))))
        });
        let (key, answers) = (key.to_owned(), answers.clone());
        let uris: Vec<String> = folders
            .iter()
            .filter(|(uri, _)| !is_being_asked(uri, &key, &answers))
            .map(|(uri, _)| uri.clone())
            .collect();
        let asking = Listing::spawn(async move {
            for uri in uris {
                let slot = slots.take().await;
                // Another listing may have asked it meanwhile.
                if is_being_asked(&uri, &key, &answers) {
                    continue;
                }
                let listing = (key.clone(), answers.clone());
                ANSWERING.with_borrow_mut(|answering| answering.insert(uri.clone(), vec![listing]));
                // On its own: GIO's thread waits for a mount that hangs
                // also after the list was left, so its slot stays taken.
                glib::spawn_future_local(async move {
                    let answer = ask(&uri).await;
                    drop(slot);
                    let listings = ANSWERING.with_borrow_mut(|answering| answering.remove(&uri));
                    for (key, answers) in listings.unwrap_or_default() {
                        let _ = answers.try_send((key, uri.clone(), answer.clone()));
                    }
                });
            }
        });
        Self {
            waiting: folders.into_iter().collect(),
            heard: Instant::now(),
            _asking: asking,
        }
    }
}

/// A folder's answer, with its mount and its address.
type Told = (String, String, Result<Entry, EntryError>);

/// A listing that waits for a folder: the folder's mount as the listing
/// knows it, and where the answer goes.
type Asker = (String, Sender<Told>);

/// The next answer, if one comes before `until`.
async fn next_answer(answers: &Receiver<Told>, until: Instant) -> Option<Told> {
    // One that is there already is not late, however busy the window was.
    if let Ok(told) = answers.try_recv() {
        return Some(told);
    }
    let left = until.saturating_duration_since(Instant::now());
    glib::future_with_timeout(left, answers.recv()).await.ok()?.ok()
}

/// Lists the recent folders: those on servers that are not connected
/// without asking, the others as they answer. The folders of a mount that
/// says nothing for [`ANSWER_TIME`] are listed by their address, and
/// `on_done` ends the listing without them. `on_late` then gets their rows
/// as they answer, or `None` for a folder that is gone.
pub(crate) async fn list_recent_locations(
    network: NetworkPlaces,
    on_batch: impl Fn(Vec<Entry>),
    on_done: impl FnOnce(),
    on_late: impl Fn(Vec<(String, Option<Entry>)>),
) {
    let points = mount_points();
    let mut rows = Vec::new();
    let mut folders: HashMap<String, Vec<(String, i64)>> = HashMap::new();
    for (uri, visited) in recent_folders_with_time() {
        if network.is_unconnected(&uri) {
            rows.extend(network.row(&uri, visited, None));
        } else {
            folders
                .entry(mount_of(&uri, &points))
                .or_default()
                .push((uri, visited));
        }
    }
    let (sender, answers) = async_channel::unbounded();
    let mut mounts: HashMap<String, Mount> = folders
        .into_iter()
        .map(|(key, folders)| (key.clone(), Mount::ask(&key, folders, &sender)))
        .collect();
    drop(sender);
    let mut late: HashMap<String, i64> = HashMap::new();
    // What late folders say before the listing ends.
    let mut told: Vec<Told> = Vec::new();
    let mut shown = Instant::now();
    while let Some(oldest) = mounts
        .values()
        .filter(|mount| !mount.waiting.is_empty())
        .map(|mount| mount.heard + ANSWER_TIME)
        .min()
    {
        let until = if rows.is_empty() {
            oldest
        } else {
            oldest.min(shown + SHOWN_EVERY)
        };
        if let Some((key, uri, answer)) = next_answer(&answers, until).await {
            if let Some(mount) = mounts.get_mut(&key) {
                mount.heard = Instant::now();
                if let Some(visited) = mount.waiting.remove(&uri) {
                    rows.extend(network.row(&uri, visited, Some(answer)));
                } else {
                    told.push((key, uri, answer));
                }
            }
        } else {
            for mount in mounts
                .values_mut()
                .filter(|mount| mount.heard.elapsed() >= ANSWER_TIME)
            {
                for (uri, visited) in mount.waiting.drain() {
                    rows.extend(network.row(&uri, visited, None));
                    late.insert(uri, visited);
                }
            }
        }
        if shown.elapsed() >= SHOWN_EVERY {
            if !show_rows(&mut rows, &on_batch) {
                return on_done();
            }
            shown = Instant::now();
        }
    }
    show_rows(&mut rows, &on_batch);
    on_done();
    while !late.is_empty() {
        if told.is_empty() {
            let Ok(first) = answers.recv().await else { return };
            told.push(first);
            // Those that answer with it change the list once.
            glib::timeout_future(SHOWN_EVERY).await;
        }
        told.extend(std::iter::from_fn(|| answers.try_recv().ok()));
        let changed = told.drain(..).filter_map(|(_, uri, answer)| {
            let visited = late.remove(&uri)?;
            let row = network.row(&uri, visited, Some(answer));
            Some((uri, row))
        });
        on_late(changed.collect());
    }
}

/// Hands `rows` to `on_batch`, unless the desktop stopped remembering what
/// was used while they were read; whether it still does.
fn show_rows(rows: &mut Vec<Entry>, on_batch: &impl Fn(Vec<Entry>)) -> bool {
    let remembers = crate::app_context::desktop_recent_policy().remember;
    if remembers && !rows.is_empty() {
        on_batch(std::mem::take(rows));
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
    use crate::icons::{Art, Connection};
    use crate::test_support::{folder_entry, mounted_volume};
    use crate::volumes::VolumeKind;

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
        // Nothing is mounted: the red cross of the sidebar's share.
        let unconnected = |kind| Art::for_network_location(kind, "", Connection::from_mounted(false));
        assert_eq!(
            art("smb://harbornas.local/media/Films"),
            unconnected(NetworkKind::Share)
        );
        // A server's own list of shares is no share to connect.
        assert_eq!(
            art("smb://harbornas.local/"),
            Art::for_network_location(NetworkKind::Server, "", Connection::from_mounted(true))
        );
        let volume = mounted_volume("media", "smb://harbornas.local/media", VolumeKind::Drive);
        let connected = NetworkPlaces {
            volumes: vec![volume],
            ..NetworkPlaces::default()
        };
        let films = connected.row("smb://harbornas.local/media/Films", 1, None);
        assert_eq!(Art::usual_for_entry(&films.expect("a row")), Art::SHARE);
        assert_eq!(art("file:///home/ana/Plans"), Art::Folder);
        assert_eq!(Art::usual_for_entry(&folder_entry("Plans")), Art::Folder);
    }

    /// A folder is on the deepest mount point above it, one on a server on
    /// that server, so a mount that hangs holds up its own folders alone.
    ///
    /// parity: SIDE-026
    #[test]
    fn each_mount_and_server_is_asked_apart() {
        let points = ["/", "/home", "/mnt/nas"].map(PathBuf::from).into();
        let mount = |uri: &str| mount_of(uri, &points);
        assert_eq!(mount("file:///home/ana/Plans"), "/home");
        assert_eq!(mount("file:///mnt/nas/Holiday%20films"), "/mnt/nas");
        assert_eq!(mount("file:///mnt/nas2"), "/");
        assert_eq!(
            mount("smb://harbornas.local/media/Films"),
            "smb://harbornas.local"
        );
        assert_eq!(mount("sftp://harbornas.local/srv"), "sftp://harbornas.local");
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
