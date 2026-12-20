// SPDX-License-Identifier: AGPL-3.0-only
//! Sync status in folders a cloud client keeps (DEV-017), as Windows 11
//! File Explorer shows `OneDrive`'s: the Details view's Status column, an
//! emblem over each icon, and the menus' "Always keep on this device" and
//! "Free up space".
//!
//! Once a folder on this computer is listed, its real path, whether it is
//! on an `OpenVFS` mount, which client registered that mount and what the
//! user chose for it are read off the GTK thread
//! ([`ox_core::cloud_files::sync::cloud_root_of`]). In such a folder a
//! chosen Status column shows, and every item shows the state its
//! attribute gave the listing. The app then connects to the client's
//! socket ([`crate::cloud_sync`]), and tries again about every
//! [`cloud_sync::RETRY`] while the folder shows and the client is not
//! there, so a client started or restarted later is found without moving
//! to another folder. Once the client says it syncs the folder, the
//! folder's items are asked for their status, which has the client push
//! every later change of them; a burst of changes is shown at once, in
//! one pass over the folder's items. An item whose known status changed
//! has its attribute read again, so a file downloaded or freed up shows
//! its new state. A folder whose attributes change is listed again as for
//! any change of its items, which reads them anew.
//!
//! A folder on no mount is a cloud folder too while a connected client
//! has registered it or a folder holding it ([`CloudKind::Classic`]): a
//! folder the client syncs in full, without virtual files, such as
//! `~/Documents`. It shows the Status column and what the client says,
//! and has no attributes and no "Always keep on this device" or "Free up
//! space", which are for virtual files only. The ownCloud family's
//! clients are looked for as a window opens and while it shows
//! ([`cloud_sync::look_for_clients`]); a folder listed before its client
//! registered it becomes a cloud folder once it does, and a plain folder
//! again once the client gives it up or quits.
//!
//! Every item is known by its real path: a folder reached through a link
//! (`~/Cloud` to `/data/Cloud`) is matched by its real path, and shown
//! under its own; the client is asked about and sent commands under its
//! own name for its folder ([`crate::cloud_sync`]).
//!
//! Without a client, or before it answers, the items show what their
//! attributes say, and the menus offer neither command. Listing any
//! other folder costs one look at the mount table and one at its real
//! path, off the GTK thread.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use ox_core::cloud_files::{CloudState, Pin};
use ox_core::location::{is_archive_location, location_kind, LocationKind};

use super::actions::plain_action;
use super::session::TabId;
use super::window_action::WindowAction;
use super::BrowserWindow;
use crate::cloud_sync::{self, Changes};
use crate::folder_view::item::FileItem;
use crate::folder_view::sorting::SortColumn;

/// The most items of a folder whose status is asked for at once; the
/// rest are asked for in turn, [`ASK_PAUSE`] apart, so a large folder
/// neither floods the client nor holds up the window.
const ASKED_AT_ONCE: usize = 5_000;

/// The pause between the parts of a large folder asked for in turn.
const ASK_PAUSE: std::time::Duration = std::time::Duration::from_millis(250);

/// How many names a message about items not changed lists before it
/// counts the rest.
const NAMES_LISTED: usize = 3;

/// The names `names` in quotes, the first [`NAMES_LISTED`] of them, and
/// how many more there are.
fn listed_names(names: &[String]) -> String {
    let listed = names
        .iter()
        .take(NAMES_LISTED)
        .map(|name| format!("\u{201c}{name}\u{201d}"))
        .collect::<Vec<_>>()
        .join(", ");
    let more = names.len().saturating_sub(NAMES_LISTED);
    if more == 0 {
        return listed;
    }
    let pattern = ox_core::i18n::ngettext(
        "{names} and {count} more",
        "{names} and {count} more",
        more as u64,
    );
    ox_core::i18n::format_message(&pattern, &[("names", &listed), ("count", &more.to_string())])
}

/// The message for the items `names` that were not changed: their client
/// could not be reached, or cannot be given their names.
fn not_changed_message(names: &[String], unreachable: bool) -> String {
    let count = names.len() as u64;
    let pattern = if unreachable {
        ox_core::i18n::ngettext(
            "Could not change {names}: the sync app could not be reached.",
            "Could not change {names}: the sync app could not be reached.",
            count,
        )
    } else {
        ox_core::i18n::ngettext(
            "Could not change {names}: the sync app cannot be given this name.",
            "Could not change {names}: the sync app cannot be given these names.",
            count,
        )
    };
    ox_core::i18n::format_message(&pattern, &[("names", &listed_names(names))])
}

/// What a tab knows of its folder's cloud client.
#[derive(Debug, Default)]
pub(super) struct TabCloud {
    /// The folder's mount, with the location it was read for.
    known: Option<(String, Rc<CloudFolder>)>,
    /// A local folder on no `OpenVFS` mount, with the location it was read
    /// for: what a client may register later, which makes it a
    /// [`CloudKind::Classic`] folder.
    plain: Option<(String, PlainFolder)>,
    /// Numbers the reads, so the answer of an earlier one is dropped.
    run: u64,
    /// Numbers the times the statuses were asked for, so an earlier
    /// asking stops asking for its folder's later parts.
    asked: u64,
}

impl TabCloud {
    /// The cloud folder known for the location `uri`.
    fn folder_for(&self, uri: &str) -> Option<&Rc<CloudFolder>> {
        self.known
            .as_ref()
            .filter(|(known, _)| known == uri)
            .map(|(_, folder)| folder)
    }
}

/// How a client keeps a cloud folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloudKind {
    /// As virtual files, on an `OpenVFS` mount: items carry attributes,
    /// and may be kept here always or online only.
    Vfs,
    /// In full, a plain folder on no mount that a client registered:
    /// every item is here, and the client says only its sync status.
    Classic,
}

/// A folder a cloud client keeps.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CloudFolder {
    /// How its client keeps it.
    pub(crate) kind: CloudKind,
    /// The folder, as the tab shows it.
    pub(crate) path: PathBuf,
    /// Its real path, links followed, by which the app knows its items.
    pub(crate) real: PathBuf,
    /// The folder the mount is on, or, for a classic folder, the folder
    /// its client registered that holds it (a real path).
    pub(crate) root: PathBuf,
    /// The sockets of the client that may keep it.
    pub(crate) sockets: Vec<PathBuf>,
    /// What the user chose for the folder, which its items that inherit
    /// take; `None` in a classic folder, which has no choices.
    pub(crate) pin: Option<Pin>,
}

/// A local folder on no `OpenVFS` mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlainFolder {
    /// The folder, as the tab shows it.
    path: PathBuf,
    /// Its real path, links followed.
    real: PathBuf,
}

impl PlainFolder {
    /// The classic cloud folder it is while a connected client registered
    /// it or a folder holding it.
    fn as_cloud_folder(&self) -> Option<CloudFolder> {
        let (root, socket) = cloud_sync::root_and_owner_of(&self.real)?;
        Some(CloudFolder {
            kind: CloudKind::Classic,
            path: self.path.clone(),
            real: self.real.clone(),
            root,
            sockets: vec![socket],
            pin: None,
        })
    }
}

/// What is read of a local folder off the GTK thread.
#[derive(Debug)]
enum FolderRead {
    /// On an `OpenVFS` mount: the folder as shown, its real path, the
    /// mount's folder, its owner and what the user chose for the folder.
    Vfs(PathBuf, PathBuf, PathBuf, Option<String>, Pin),
    /// On none.
    Plain(PlainFolder),
}

impl CloudFolder {
    /// The real path of the item at `shown`, a path in the folder as the
    /// tab shows it; `None` for a path outside it.
    pub(crate) fn real_path(&self, shown: &Path) -> Option<PathBuf> {
        let relative = shown.strip_prefix(&self.path).ok()?;
        Some(if relative.as_os_str().is_empty() {
            self.real.clone()
        } else {
            self.real.join(relative)
        })
    }

    /// The socket of the connected client that syncs the folder, of those
    /// it was found for. On an `OpenVFS` mount, only a folder the client
    /// registered on the mount counts: a client that syncs a folder
    /// holding the mount in full (a home folder) does not keep the mount,
    /// even where the mount names no owner and every client of the family
    /// may.
    pub(crate) fn socket(&self) -> Option<PathBuf> {
        let (root, socket) = cloud_sync::root_and_owner_of(&self.real)?;
        let on_mount = self.kind == CloudKind::Classic || root.starts_with(&self.root);
        (on_mount && self.sockets.contains(&socket)).then_some(socket)
    }

    /// The real path of `item`.
    fn item_real_path(&self, item: &FileItem) -> Option<PathBuf> {
        self.real_path(&item_path(item)?)
    }
}

/// The local folder of the location `uri` whose mount may be asked about:
/// a folder on this computer, never a share, an archive, the Recycle Bin
/// or a page.
fn local_folder(uri: &str) -> Option<PathBuf> {
    if location_kind(uri) != LocationKind::Local || is_archive_location(uri) {
        return None;
    }
    let (path, _) = glib::filename_from_uri(uri).ok()?;
    path.is_absolute().then_some(path)
}

/// The local path of `item`.
fn item_path(item: &FileItem) -> Option<PathBuf> {
    glib::filename_from_uri(&item.entry().uri)
        .ok()
        .map(|(path, _)| path)
}

/// Reads whether `folder` is on an `OpenVFS` mount, and what of it the app
/// needs then, or else its real path. Blocks.
fn read_cloud_folder(folder: PathBuf) -> Option<FolderRead> {
    let Some(root) = ox_core::cloud_files::sync::cloud_root_of(&folder) else {
        let real = std::fs::canonicalize(&folder).ok()?;
        return Some(FolderRead::Plain(PlainFolder { path: folder, real }));
    };
    let real = std::fs::canonicalize(&folder).ok()?;
    let pin = ox_core::cloud_files::sync::folder_pin(&real, &root.root);
    Some(FolderRead::Vfs(folder, real, root.root, root.owner, pin))
}

/// The ranges of `positions`, sorted, where they follow each other: one
/// `items_changed` each, not one per item.
pub(crate) fn runs(mut positions: Vec<u32>) -> Vec<(u32, u32)> {
    positions.sort_unstable();
    positions.dedup();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for position in positions {
        match runs.last_mut() {
            Some((start, length)) if *start + *length == position => *length += 1,
            _ => runs.push((position, 1)),
        }
    }
    runs
}

/// What changes the items of a folder are given in one pass.
#[derive(Debug, Default)]
pub(crate) struct ItemUpdate<'a> {
    /// Only the items at these real paths; all without.
    pub(crate) only: Option<&'a HashSet<PathBuf>>,
    /// Attributes read again, by real path.
    pub(crate) states: Option<&'a HashMap<PathBuf, CloudState>>,
}

/// Gives the items of `store`, in `folder`, what their client said
/// (`socket`), what the user chose for the folder and the attributes in
/// `update`, in one pass. Returns the items whose look changed and the
/// ranges of their positions.
pub(crate) fn update_items(
    store: &gio::ListStore,
    folder: &CloudFolder,
    socket: Option<&Path>,
    update: &ItemUpdate<'_>,
) -> (Vec<FileItem>, Vec<(u32, u32)>) {
    let mut changed = Vec::new();
    let mut positions = Vec::new();
    for position in 0..store.n_items() {
        let Some(item) = store.item(position).and_downcast::<FileItem>() else {
            continue;
        };
        let Some(path) = folder.item_real_path(&item) else {
            continue;
        };
        if update.only.is_some_and(|only| !only.contains(&path)) {
            continue;
        }
        let mut is_changed = item.set_cloud_folder_pin(folder.pin);
        let reported = socket.and_then(|socket| cloud_sync::reported_by(socket, &path));
        is_changed |= item.set_cloud_reported(reported);
        if let Some(state) = update.states.and_then(|states| states.get(&path)) {
            is_changed |= item.set_cloud_state(Some(*state));
        }
        if is_changed {
            positions.push(position);
            changed.push(item);
        }
    }
    (changed, runs(positions))
}

/// What the item menu offers of an item's cloud client: "Always keep on
/// this device", checked while every item is kept so, and "Free up space".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CloudMenu {
    /// Every item is kept on this device always, itself or by its folder.
    pub(crate) pinned: bool,
}

impl BrowserWindow {
    /// Adds the menus' "Always keep on this device" and "Free up space",
    /// has the window follow what the clients say, and look for a shown
    /// folder's client again while it is not there.
    pub(super) fn install_cloud_actions(&self) {
        self.add_action_entries([
            plain_action(WindowAction::KeepOnDevice, |window| {
                window.send_cloud_command(cloud_sync::MAKE_AVAILABLE_LOCALLY);
            }),
            plain_action(WindowAction::FreeUpSpace, |window| {
                window.send_cloud_command(cloud_sync::MAKE_ONLINE_ONLY);
            }),
        ]);
        cloud_sync::subscribe(self.downgrade(), |window, changes| {
            window.follow_cloud_changes(changes);
        });
        cloud_sync::look_for_clients();
        let window = self.downgrade();
        // Every half of it, so a client is tried again about every
        // `RETRY` (`cloud_sync::connect`), not every second one.
        glib::timeout_add_local(cloud_sync::RETRY / 2, move || {
            let Some(window) = window.upgrade() else {
                return glib::ControlFlow::Break;
            };
            window.look_for_cloud_clients();
            glib::ControlFlow::Continue
        });
    }

    /// Looks for the ownCloud family's clients, and connects again to the
    /// client of each cloud folder shown whose client is not there; once
    /// it registers the folder, its statuses are asked for
    /// ([`Self::follow_cloud_changes`]).
    pub(super) fn look_for_cloud_clients(&self) {
        cloud_sync::look_for_clients();
        let folders: Vec<Rc<CloudFolder>> = self
            .imp()
            .session
            .borrow()
            .panes()
            .filter_map(|tab| tab.cloud.folder_for(tab.uri()).cloned())
            .collect();
        for folder in folders {
            if folder.socket().is_none() {
                cloud_sync::connect(&folder.sockets);
            }
        }
    }

    /// Reads again whether tab `id`'s folder is a cloud folder, after it
    /// was listed: off the GTK thread, and nothing more for any other
    /// folder.
    pub(super) fn read_cloud_state(&self, id: TabId) {
        let start = {
            let mut session = self.imp().session.borrow_mut();
            let Some(tab) = session.tab_mut(id) else { return };
            tab.cloud.run = tab.cloud.run.wrapping_add(1);
            let uri = tab.uri().to_owned();
            if let Some(folder) = local_folder(&uri) {
                Some((tab.cloud.run, uri, folder))
            } else {
                tab.cloud.known = None;
                tab.cloud.plain = None;
                None
            }
        };
        let Some((run, uri, folder)) = start else {
            self.show_cloud_state();
            return;
        };
        let window = self.downgrade();
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || read_cloud_folder(folder))
                .await
                .ok()
                .flatten();
            if let Some(window) = window.upgrade() {
                window.receive_cloud_folder(id, run, &uri, found);
            }
        });
    }

    /// Keeps the cloud folder read for tab `id`'s folder at `uri`, when it
    /// answers read `run`, the tab's latest; shows the Status column, the
    /// items' inherited choices and what the client said, connects to the
    /// client and asks for the items' status.
    fn receive_cloud_folder(&self, id: TabId, run: u64, uri: &str, found: Option<FolderRead>) {
        let folder = {
            let mut session = self.imp().session.borrow_mut();
            let Some(tab) = session.tab_mut(id) else { return };
            if tab.cloud.run != run || tab.uri() != uri {
                return;
            }
            let was_cloud = tab.cloud.known.is_some();
            let folder = match found {
                Some(FolderRead::Vfs(path, real, mount, owner, pin)) => {
                    tab.cloud.plain = None;
                    let root = ox_core::cloud_files::sync::CloudRoot {
                        root: mount.clone(),
                        owner,
                    };
                    let sockets = root.sockets(&cloud_sync::runtime_dir());
                    Some(CloudFolder {
                        kind: CloudKind::Vfs,
                        path,
                        real,
                        root: mount,
                        sockets,
                        pin: Some(pin),
                    })
                }
                Some(FolderRead::Plain(plain)) => {
                    let folder = plain.as_cloud_folder();
                    tab.cloud.plain = Some((uri.to_owned(), plain));
                    folder
                }
                None => {
                    tab.cloud.plain = None;
                    None
                }
            };
            tab.cloud.known = folder.map(|folder| (uri.to_owned(), Rc::new(folder)));
            if !was_cloud && tab.cloud.known.is_none() {
                // Not a cloud folder, as before: nothing to show.
                return;
            }
            tab.cloud.known.as_ref().map(|(_, folder)| Rc::clone(folder))
        };
        self.show_cloud_state();
        if let Some(folder) = folder {
            self.update_cloud_items(id, &ItemUpdate::default());
            cloud_sync::connect(&folder.sockets);
            self.ask_cloud_statuses(id);
        }
    }

    /// The cloud folder tab `id` shows, if it shows one.
    fn cloud_folder_of(&self, id: TabId) -> Option<Rc<CloudFolder>> {
        let session = self.imp().session.borrow();
        let tab = session.tab(id)?;
        tab.cloud.folder_for(tab.uri()).cloned()
    }

    /// Asks the client that syncs tab `id`'s folder for the status of the
    /// folder and its items, which has it push their changes from now on.
    fn ask_cloud_statuses(&self, id: TabId) {
        let Some(folder) = self.cloud_folder_of(id) else {
            return;
        };
        let Some(socket) = folder.socket() else {
            return;
        };
        let Some((store, _)) = self.cloud_tab_store(id) else {
            return;
        };
        // No more than the client's statuses kept: past those, what it
        // said is forgotten (`cloud_sync::MAX_REPORTED`).
        let mut paths = vec![folder.real.clone()];
        paths.extend(
            (0..store.n_items())
                .filter_map(|position| store.item(position).and_downcast::<FileItem>())
                .filter_map(|item| folder.item_real_path(&item))
                .take(cloud_sync::MAX_REPORTED - 1),
        );
        let asked = {
            let mut session = self.imp().session.borrow_mut();
            let Some(tab) = session.tab_mut(id) else { return };
            tab.cloud.asked = tab.cloud.asked.wrapping_add(1);
            tab.cloud.asked
        };
        let mut parts = paths.chunks(ASKED_AT_ONCE).map(<[PathBuf]>::to_vec);
        if let Some(first) = parts.next() {
            cloud_sync::send_to(&socket, cloud_sync::RETRIEVE_FILE_STATUS, &first);
        }
        let rest: Vec<Vec<PathBuf>> = parts.collect();
        if rest.is_empty() {
            return;
        }
        let window = self.downgrade();
        glib::spawn_future_local(async move {
            for part in rest {
                glib::timeout_future(ASK_PAUSE).await;
                let Some(window) = window.upgrade() else { return };
                if !window.still_asks_cloud_statuses(id, &folder, asked) {
                    return;
                }
                cloud_sync::send_to(&socket, cloud_sync::RETRIEVE_FILE_STATUS, &part);
            }
        });
    }

    /// Whether the asking numbered `asked` for tab `id`'s `folder` is
    /// still the tab's latest, for the same folder.
    fn still_asks_cloud_statuses(&self, id: TabId, folder: &Rc<CloudFolder>, asked: u64) -> bool {
        let session = self.imp().session.borrow();
        session.tab(id).is_some_and(|tab| {
            tab.cloud.asked == asked
                && tab
                    .cloud
                    .folder_for(tab.uri())
                    .is_some_and(|known| Rc::ptr_eq(known, folder))
        })
    }

    /// Gives `items`, about to join tab `id`'s listing, the folder's pin
    /// and what their client said, which the next read of the folder
    /// would only give them later (memory only).
    pub(super) fn give_cloud_state_to(&self, id: TabId, items: &[FileItem]) {
        let Some(folder) = self.cloud_folder_of(id) else {
            return;
        };
        let socket = folder.socket();
        for item in items {
            let Some(path) = folder.item_real_path(item) else {
                continue;
            };
            item.set_cloud_folder_pin(folder.pin);
            item.set_cloud_reported(
                socket
                    .as_deref()
                    .and_then(|socket| cloud_sync::reported_by(socket, &path)),
            );
        }
    }

    /// Gives the items a reload of tab `id` merged in the folder's pin and
    /// what their client said, which the next read of the folder would
    /// only give them later (memory only).
    pub(super) fn keep_cloud_state_after_reload(&self, id: TabId) {
        self.update_cloud_items(id, &ItemUpdate::default());
    }

    /// Gives tab `id`'s items what `update` holds and what their client
    /// said, in one pass, and has the views show those that changed.
    fn update_cloud_items(&self, id: TabId, update: &ItemUpdate<'_>) {
        let Some(folder) = self.cloud_folder_of(id) else {
            return;
        };
        let Some((store, shown_on)) = self.cloud_tab_store(id) else {
            return;
        };
        let socket = folder.socket();
        let (changed, ranges) = update_items(&store, &folder, socket.as_deref(), update);
        for (start, length) in ranges {
            store.items_changed(start, length, length);
        }
        self.redraw_cloud_items(shown_on, &changed);
        self.show_cloud_changes_in_details_pane(id, &changed);
    }

    /// Draws the Details pane again when it describes one of `items`, of
    /// tab `id`, whose sync state changed: its "Availability status"
    /// follows a sync that ends, Free up space and Always keep on this
    /// device, as the Status column does. Several items have no rows.
    fn show_cloud_changes_in_details_pane(&self, id: TabId, items: &[FileItem]) {
        if items.is_empty() || self.imp().session.borrow().active_id() != Some(id) {
            return;
        }
        let pane = self.details_pane();
        if !pane.is_visible() {
            return;
        }
        let described = pane
            .hovered()
            .or_else(|| match &*self.folder_pane().model().selected_items() {
                [item] => Some(item.clone()),
                _ => None,
            });
        if described.is_some_and(|item| items.contains(&item)) {
            self.update_details_pane();
        }
    }

    /// The store of tab `id`, and the pane showing it, if one does.
    fn cloud_tab_store(&self, id: TabId) -> Option<(gio::ListStore, Option<super::session::PaneSide>)> {
        let session = self.imp().session.borrow();
        let tab = session.tab(id)?;
        let is_shown = session.is_active(id) || session.beside_active() == Some(id);
        Some((tab.store.clone(), is_shown.then_some(tab.side)))
    }

    /// Draws the Status column and the icons of `items` again in the pane
    /// on `side`.
    fn redraw_cloud_items(&self, side: Option<super::session::PaneSide>, items: &[FileItem]) {
        let Some(side) = side.filter(|_| !items.is_empty()) else {
            return;
        };
        let pane = self.pane_on(side);
        pane.details().redraw_column(SortColumn::Status);
        let items: HashSet<&FileItem> = items.iter().collect();
        pane.owners().show_art_again(|item| items.contains(item));
    }

    /// Shows the Status column in each shown pane whose folder a cloud
    /// client keeps, and hides it in the others. A classic folder shows it
    /// only while Settings asks for it (`classicSyncStatusColumn`); off,
    /// as in Windows, its items show their status by their emblems only.
    pub(super) fn show_cloud_state(&self) {
        let classic_column = self.shows_classic_sync_status();
        let shown: Vec<_> = {
            let session = self.imp().session.borrow();
            let Some(active) = session.active() else { return };
            let column = |folder: &CloudFolder| folder.kind == CloudKind::Vfs || classic_column;
            std::iter::once(active)
                .chain(active.beside())
                .map(|tab| {
                    (
                        tab.side,
                        tab.cloud
                            .folder_for(tab.uri())
                            .is_some_and(|folder| column(folder)),
                    )
                })
                .collect()
        };
        for (side, in_cloud) in shown {
            self.pane_on(side).details().show_cloud_status_column(in_cloud);
        }
    }

    /// Whether a folder a client syncs without virtual files shows its
    /// items' sync state: its Status column and the Details pane's
    /// "Availability status" (Settings' `classicSyncStatusColumn`, off in
    /// Pure Windows mode).
    pub(super) fn shows_classic_sync_status(&self) -> bool {
        self.context()
            .settings_data()
            .preferences
            .classic_sync_status_column
    }

    /// Makes each tab's plain folder a classic cloud folder while a
    /// connected client registered it, and a plain one again once none
    /// has: shows or hides its Status column, and has the items of a
    /// folder given up forget what its client said. A folder that becomes
    /// one is asked about by [`Self::follow_cloud_changes`].
    fn recheck_classic_folders(&self) {
        let mut given_up = Vec::new();
        let mut changed = false;
        {
            let mut session = self.imp().session.borrow_mut();
            session.change_panes(|tab| {
                let uri = tab.uri().to_owned();
                let Some(plain) = tab.cloud.plain.as_ref().filter(|(known, _)| *known == uri) else {
                    return;
                };
                let now = plain.1.as_cloud_folder();
                let before = tab.cloud.folder_for(&uri);
                if before.map(|folder| &**folder) == now.as_ref() {
                    return;
                }
                changed = true;
                if before.is_some() && now.is_none() {
                    given_up.push(tab.id);
                }
                tab.cloud.known = now.map(|folder| (uri, Rc::new(folder)));
            });
        }
        if !changed {
            return;
        }
        for id in given_up {
            self.forget_cloud_items(id);
        }
        self.show_cloud_state();
    }

    /// Has the items of tab `id`, whose folder is no longer a cloud folder,
    /// forget what their client said, and shows them so.
    fn forget_cloud_items(&self, id: TabId) {
        let Some((store, shown_on)) = self.cloud_tab_store(id) else {
            return;
        };
        let mut changed = Vec::new();
        let mut positions = Vec::new();
        for position in 0..store.n_items() {
            let Some(item) = store.item(position).and_downcast::<FileItem>() else {
                continue;
            };
            let is_changed = item.set_cloud_reported(None) | item.set_cloud_folder_pin(None);
            if is_changed {
                positions.push(position);
                changed.push(item);
            }
        }
        for (start, length) in runs(positions) {
            store.items_changed(start, length, length);
        }
        self.redraw_cloud_items(shown_on, &changed);
        self.show_cloud_changes_in_details_pane(id, &changed);
    }

    /// Follows what the clients said: makes a plain folder a cloud folder
    /// once its client registered it, and back once it gave it up; asks for
    /// the statuses of every cloud folder shown once its client registered
    /// it, shows the statuses that changed in one pass, reads again the
    /// attributes of items whose known status changed, and asks again for
    /// a folder whose sync ended.
    fn follow_cloud_changes(&self, changes: &Changes) {
        if changes.roots {
            self.recheck_classic_folders();
        }
        let tabs: Vec<(TabId, Rc<CloudFolder>)> = self
            .imp()
            .session
            .borrow()
            .panes()
            .filter_map(|tab| Some((tab.id, Rc::clone(tab.cloud.folder_for(tab.uri())?))))
            .collect();
        for (id, folder) in tabs {
            let in_folder = |path: &&PathBuf| path.parent() == Some(folder.real.as_path());
            let statuses: HashSet<PathBuf> = changes.statuses.iter().filter(in_folder).cloned().collect();
            if !statuses.is_empty() {
                self.update_cloud_items(
                    id,
                    &ItemUpdate {
                        only: Some(&statuses),
                        states: None,
                    },
                );
            }
            // A classic folder's items have no attributes to read.
            let changed: Vec<PathBuf> = changes.changed.iter().filter(in_folder).cloned().collect();
            if !changed.is_empty() && folder.kind == CloudKind::Vfs {
                self.reread_cloud_states(id, changed);
            }
            let updated = changes.updated.iter().any(|root| folder.real.starts_with(root));
            if changes.roots || updated {
                self.update_cloud_items(id, &ItemUpdate::default());
                self.ask_cloud_statuses(id);
            }
        }
    }

    /// Reads the attributes of tab `id`'s items at the real `paths` again,
    /// off the GTK thread, and shows the states they now give.
    fn reread_cloud_states(&self, id: TabId, paths: Vec<PathBuf>) {
        let window = self.downgrade();
        glib::spawn_future_local(async move {
            let states: HashMap<PathBuf, CloudState> = gio::spawn_blocking(move || {
                paths
                    .into_iter()
                    .map(|path| {
                        let state = ox_core::cloud_files::read_state(&path);
                        (path, state)
                    })
                    .collect()
            })
            .await
            .unwrap_or_default();
            let Some(window) = window.upgrade() else { return };
            let only: HashSet<PathBuf> = states.keys().cloned().collect();
            window.update_cloud_items(
                id,
                &ItemUpdate {
                    only: Some(&only),
                    states: Some(&states),
                },
            );
        });
    }

    /// The active tab's cloud folder and the socket of its connected
    /// client, if it has both.
    fn active_cloud_client(&self) -> Option<(Rc<CloudFolder>, PathBuf)> {
        let folder = {
            let session = self.imp().session.borrow();
            let tab = session.active()?;
            Rc::clone(tab.cloud.folder_for(tab.uri())?)
        };
        let socket = folder.socket()?;
        Some((folder, socket))
    }

    /// What the item menu offers for `entry` and the selection it is in:
    /// both commands while the folder's client syncs every item as
    /// virtual files; `None` otherwise, and always in a classic folder.
    pub(super) fn cloud_menu_for(&self, entry: &ox_core::entry::Entry) -> Option<CloudMenu> {
        let (folder, socket) = self.active_cloud_client()?;
        if folder.kind != CloudKind::Vfs {
            return None;
        }
        let selected = self.folder_pane().model().selected_items();
        let in_selection = selected.iter().any(|item| item.entry().uri == entry.uri);
        let items: Vec<FileItem> = if in_selection {
            selected.to_vec()
        } else {
            let model = self.folder_pane().model();
            let item = (0..model.n_items())
                .filter_map(|position| model.item(position))
                .find(|item| item.entry().uri == entry.uri)?;
            vec![item]
        };
        let synced = items.iter().all(|item| {
            item.cloud_state().is_some()
                && folder
                    .item_real_path(item)
                    .is_some_and(|path| cloud_sync::owner_of(&path).as_deref() == Some(socket.as_path()))
        });
        (synced && !items.is_empty()).then(|| CloudMenu {
            pinned: items
                .iter()
                .all(|item| item.cloud_pin() == Some(Pin::AlwaysLocal)),
        })
    }

    /// Sends `verb` for the selected items to the client of the active
    /// tab's folder only, in an `OpenVFS` folder only; says which items
    /// could not be changed.
    fn send_cloud_command(&self, verb: &str) {
        let Some((folder, socket)) = self
            .active_cloud_client()
            .filter(|(folder, _)| folder.kind == CloudKind::Vfs)
        else {
            return;
        };
        let selected = self.folder_pane().model().selected_items();
        let mut names_of: HashMap<PathBuf, String> = HashMap::new();
        let mut paths = Vec::new();
        let mut refused_names = Vec::new();
        for item in &selected {
            match folder.item_real_path(item) {
                Some(path) => {
                    names_of.insert(path.clone(), item.entry().name.clone());
                    paths.push(path);
                }
                None => refused_names.push(item.entry().name.clone()),
            }
        }
        let sent = cloud_sync::send_to(&socket, verb, &paths);
        refused_names.extend(sent.refused.iter().filter_map(|path| names_of.get(path).cloned()));
        if !refused_names.is_empty() {
            self.show_message(&not_changed_message(&refused_names, sent.unreachable));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message about items not changed names one, or a few and counts
    /// the rest, and blames the sync app when it could not be reached.
    #[test]
    fn items_not_changed_are_named_a_few_and_counted() {
        let names = |count: usize| (1..=count).map(|n| format!("File {n}.txt")).collect::<Vec<_>>();
        assert_eq!(
            not_changed_message(&names(1), false),
            "Could not change \u{201c}File 1.txt\u{201d}: the sync app cannot be given this name."
        );
        assert_eq!(
            not_changed_message(&names(3), false),
            "Could not change \u{201c}File 1.txt\u{201d}, \u{201c}File 2.txt\u{201d}, \u{201c}File 3.txt\u{201d}: \
             the sync app cannot be given these names."
        );
        assert_eq!(
            not_changed_message(&names(10_000), true),
            "Could not change \u{201c}File 1.txt\u{201d}, \u{201c}File 2.txt\u{201d}, \u{201c}File 3.txt\u{201d} \
             and 9997 more: the sync app could not be reached."
        );
    }

    /// Positions that follow each other change in one range.
    #[test]
    fn changed_positions_are_shown_in_runs() {
        assert_eq!(runs(vec![]), []);
        assert_eq!(runs(vec![4, 2, 3, 9, 3, 10, 0]), [(0, 1), (2, 3), (9, 2)]);
        assert_eq!(runs((0..20_000).collect()), [(0, 20_000)]);
    }

    /// A burst for every item of a 20,000-item folder is shown in one pass
    /// over its items and one range of changes: each item is looked up,
    /// not searched for, so it takes a fraction of a second, not the tens
    /// of seconds a search per item took.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn a_burst_for_a_large_folder_is_shown_in_one_pass() {
        use ox_core::cloud_files::Availability;
        const COUNT: usize = 20_000;
        let names: Vec<String> = (0..COUNT).map(|index| format!("File {index}.txt")).collect();
        let store =
            crate::folder_view::item::store_of_files(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let folder = CloudFolder {
            kind: CloudKind::Vfs,
            path: PathBuf::from("/tmp/ox-test"),
            real: PathBuf::from("/data/Cloud"),
            root: PathBuf::from("/data/Cloud"),
            sockets: Vec::new(),
            pin: Some(Pin::Unspecified),
        };
        let states: HashMap<PathBuf, CloudState> = names
            .iter()
            .map(|name| {
                let state = CloudState {
                    availability: Availability::Local,
                    pin: Pin::Inherited,
                };
                (folder.real.join(name), state)
            })
            .collect();
        let only: HashSet<PathBuf> = states.keys().cloned().collect();
        let started = std::time::Instant::now();
        let (changed, ranges) = update_items(
            &store,
            &folder,
            None,
            &ItemUpdate {
                only: Some(&only),
                states: Some(&states),
            },
        );
        let took = started.elapsed();
        assert_eq!(changed.len(), COUNT);
        assert_eq!(
            ranges,
            [(0, u32::try_from(COUNT).unwrap())],
            "one change for the whole run"
        );
        assert!(took < std::time::Duration::from_millis(500), "{took:?}");
        let (changed, ranges) = update_items(&store, &folder, None, &ItemUpdate::default());
        assert!(
            changed.is_empty() && ranges.is_empty(),
            "nothing changed the second time"
        );
    }

    /// An item's path in a folder reached through a link maps to its
    /// real path, the folder itself to the real folder, and a path
    /// elsewhere to none.
    #[test]
    fn a_linked_folders_items_map_to_their_real_paths() {
        let folder = CloudFolder {
            kind: CloudKind::Vfs,
            path: PathBuf::from("/home/demo/Cloud"),
            real: PathBuf::from("/data/Cloud"),
            root: PathBuf::from("/data/Cloud"),
            sockets: Vec::new(),
            pin: Some(Pin::Unspecified),
        };
        assert_eq!(
            folder.real_path(Path::new("/home/demo/Cloud/Plans.odt")),
            Some(PathBuf::from("/data/Cloud/Plans.odt"))
        );
        assert_eq!(
            folder.real_path(Path::new("/home/demo/Cloud")),
            Some(PathBuf::from("/data/Cloud"))
        );
        assert_eq!(folder.real_path(Path::new("/home/demo/Other/a")), None);
    }

    /// A folder on an `OpenVFS` mount is kept only by a client that
    /// registered a folder on the mount: one that syncs a folder holding
    /// the mount in full, such as the home folder, does not keep it, even
    /// where the mount names no owner and every client of the family may;
    /// a plain folder in that home folder is its client's.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn a_mount_is_kept_only_by_a_client_that_registered_a_folder_on_it() {
        use crate::cloud_sync::fake_client::FakeClient;
        use crate::test_support::harness::wait_until;
        let runtime = tempfile::tempdir().expect("a runtime folder");
        cloud_sync::use_runtime_dir_for_tests(Some(runtime.path()));
        let home = PathBuf::from("/home/demo");
        let client = FakeClient::start(runtime.path(), "Nextcloud", vec![home.clone()], |_| None);
        cloud_sync::connect(std::slice::from_ref(&client.socket));
        let on_mount = CloudFolder {
            kind: CloudKind::Vfs,
            path: PathBuf::from("/home/demo/Cloud/Plans"),
            real: PathBuf::from("/home/demo/Cloud/Plans"),
            root: PathBuf::from("/home/demo/Cloud"),
            sockets: ox_core::cloud_files::sync::family_sockets(runtime.path()),
            pin: Some(Pin::Unspecified),
        };
        assert!(on_mount.sockets.contains(&client.socket));
        let plain = PlainFolder {
            path: PathBuf::from("/home/demo/Documents"),
            real: PathBuf::from("/home/demo/Documents"),
        };
        wait_until("the home folder", || plain.as_cloud_folder().is_some());
        let classic = plain.as_cloud_folder().expect("a classic folder");
        assert_eq!(classic.kind, CloudKind::Classic);
        assert_eq!(classic.socket(), Some(client.socket.clone()));
        assert_eq!(
            on_mount.socket(),
            None,
            "the home folder's client does not keep the mount"
        );

        assert!(client.push("REGISTER_PATH:/home/demo/Cloud"));
        wait_until("the mount's folder", || on_mount.socket().is_some());
        assert_eq!(on_mount.socket(), Some(client.socket.clone()));
        client.quit();
        cloud_sync::use_runtime_dir_for_tests(None);
    }
}
