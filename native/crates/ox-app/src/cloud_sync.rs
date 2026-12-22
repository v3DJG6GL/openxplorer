// SPDX-License-Identifier: AGPL-3.0-only
//! The cloud clients the app talks to (DEV-017): one connection per
//! client socket, shared by every window, kept on the GTK thread.
//!
//! A window that lists a folder on an `OpenVFS` mount asks for its client
//! ([`connect`]), and every window looks for the ownCloud family's
//! clients as it opens and about every [`RETRY`] after ([`look_for_clients`]),
//! as those may sync plain folders on no mount, without virtual files. The
//! connection is made off the GTK thread
//! ([`ox_core::cloud_files::socket::Connection`]), and what the client
//! sends comes back here as it arrives, a burst at a time: the folders it
//! syncs (`REGISTER_PATH`), each item's status (`STATUS`) and the end of a
//! folder's sync (`UPDATE_VIEW`). The windows hear of each burst
//! ([`subscribe`]) and show it. A socket that is missing, refuses the
//! connection or closes it is tried again only after [`RETRY`], when a
//! window asks; until then its folders' menus offer nothing of it, and
//! their items still show the state their attributes give.
//!
//! A client names its folders as it was set up, links not followed; the
//! app keeps each folder's real path too, read on the connection's
//! reading thread, and knows every item by its real path. What the client
//! says of an item is kept under its real path, and a path is sent to it
//! under the folder's name it gave.
//!
//! Commands ([`send`]) go to the client that registered the item's
//! folder ([`owner_of`]), so the app never sends one to a client that
//! does not keep the item.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gtk::{gio, glib};
use ox_core::cloud_files::socket::Connection;
use ox_core::cloud_files::sync::{self, Message, Reported};

use crate::app_context::AppContext;

/// About how long a socket that could not be reached is left alone, and
/// so how often a window showing a cloud folder whose client is not there
/// tries it again (it looks every half of it); tests wait less.
pub(crate) const RETRY: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(10)
};

/// The most item statuses kept for one client; past it, what it said is
/// forgotten and asked for again when its folder is shown.
pub(crate) const MAX_REPORTED: usize = 20_000;

/// The most folders one client may register; more are ignored.
pub(crate) const MAX_ROOTS: usize = 64;

/// The most messages waiting between a client's reader thread and the
/// GTK thread: past it, the reader waits, and so does the client. A
/// message keeps a path of at most 4 KiB (`sync::MAX_PATH_BYTES`), so a
/// client that floods has at most about 32 MiB held here.
const MAX_WAITING: usize = 8_192;

/// How long the messages of a burst are let gather before they are
/// shown, so a client that pushes thousands of statuses is shown once.
const GATHER: Duration = Duration::from_millis(50);

/// How a client's socket is reached.
enum Link {
    /// The connection is being made.
    Connecting,
    /// Connected.
    Connected(Connection),
    /// Not reachable since then.
    Gone(Instant),
}

/// A folder a client registered.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Root {
    /// As the client named it, which it knows its items under.
    registered: PathBuf,
    /// Its real path, links followed; as named where it cannot be read.
    real: PathBuf,
}

/// The path `path` takes in place of the folder `from` holding it, under
/// the folder `to`; `None` when `from` does not hold it.
pub(crate) fn moved(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let relative = path.strip_prefix(from).ok()?;
    Some(if relative.as_os_str().is_empty() {
        to.to_path_buf()
    } else {
        to.join(relative)
    })
}

/// What the app knows of one client.
struct Client {
    link: Link,
    /// The folders it registered, at most [`MAX_ROOTS`]: on an `OpenVFS`
    /// mount or plain folders it syncs without virtual files.
    roots: Vec<Root>,
    /// What it said of each item, by real path, at most [`MAX_REPORTED`].
    reported: HashMap<PathBuf, Reported>,
}

impl Client {
    /// A client being connected to.
    fn connecting() -> Self {
        Self {
            link: Link::Connecting,
            roots: Vec::new(),
            reported: HashMap::new(),
        }
    }

    /// The deepest folder it registered that holds the real path `path`.
    fn root_of(&self, path: &Path) -> Option<&Root> {
        self.roots
            .iter()
            .filter(|root| path.starts_with(&root.real))
            .max_by_key(|root| root.real.as_os_str().len())
    }

    /// The real path of `path`, a path as the client names it.
    fn real_path(&self, path: PathBuf) -> PathBuf {
        self.roots
            .iter()
            .filter(|root| path.starts_with(&root.registered))
            .max_by_key(|root| root.registered.as_os_str().len())
            .and_then(|root| moved(&path, &root.registered, &root.real))
            .unwrap_or(path)
    }

    /// The real path `path` as the client names it, under the folder of
    /// its own that holds it.
    fn named_path(&self, path: &Path) -> Option<PathBuf> {
        let root = self.root_of(path)?;
        moved(path, &root.real, &root.registered)
    }
}

/// What changed in one burst of messages.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Changes {
    /// A client registered or unregistered folders, connected or went.
    pub(crate) roots: bool,
    /// The items whose status changed, each once.
    pub(crate) statuses: Vec<PathBuf>,
    /// Those of them whose status was known before and changed: their
    /// contents may have come or gone, so their attributes are read
    /// again. A first answer says nothing the listing did not read.
    pub(crate) changed: Vec<PathBuf>,
    /// The folders whose sync ended.
    pub(crate) updated: Vec<PathBuf>,
}

/// A window's callback for [`Changes`], given none to ask only whether
/// the window is still there; false once it is gone.
type Listener = Box<dyn Fn(Option<&Changes>) -> bool>;

thread_local! {
    /// The clients, by socket path.
    static CLIENTS: RefCell<HashMap<PathBuf, Client>> = RefCell::new(HashMap::new());
    /// The windows that show what the clients say.
    static LISTENERS: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) };
    /// The runtime folder tests use in place of the user's.
    static RUNTIME_FOR_TESTS: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The folder the clients' sockets are in: `$XDG_RUNTIME_DIR`.
pub(crate) fn runtime_dir() -> PathBuf {
    RUNTIME_FOR_TESTS.with_borrow(Clone::clone).unwrap_or_else(|| {
        // Tests never look for the user's own clients.
        if cfg!(test) {
            std::env::temp_dir().join("ox-tests-no-cloud-clients")
        } else {
            glib::user_runtime_dir()
        }
    })
}

/// Makes the clients' sockets be looked for in `folder`, never the
/// user's own, and forgets every client, for tests.
#[cfg(test)]
pub(crate) fn use_runtime_dir_for_tests(folder: Option<&Path>) {
    RUNTIME_FOR_TESTS.set(folder.map(Path::to_path_buf));
    CLIENTS.with_borrow_mut(HashMap::clear);
}

/// Has `owner`, a window or a part of one held weakly, hear of the
/// clients' changes through `hear` while it is there. Forgets the
/// listeners whose owner is gone, which only a change would otherwise
/// do: without a client, windows closed would leave theirs behind.
pub(crate) fn subscribe<W>(owner: W, hear: impl Fn(W::Strong, &Changes) + 'static)
where
    W: glib::clone::Upgrade + 'static,
{
    let listener: Listener = Box::new(move |changes| {
        let Some(owner) = owner.upgrade() else {
            return false;
        };
        if let Some(changes) = changes {
            hear(owner, changes);
        }
        true
    });
    LISTENERS.with_borrow_mut(|listeners| {
        listeners.retain(|listener| listener(None));
        listeners.push(listener);
    });
}

/// How many listeners [`subscribe`] keeps, for tests.
#[cfg(test)]
pub(crate) fn listeners_for_tests() -> usize {
    LISTENERS.with_borrow(Vec::len)
}

/// Connects to each of `sockets` not yet connected, unless it could not
/// be reached within [`RETRY`]. Returns at once: the connection is made
/// off the GTK thread. Every folder the client registers counts, on an
/// `OpenVFS` mount or not.
pub(crate) fn connect(sockets: &[PathBuf]) {
    for socket in sockets {
        let starts = CLIENTS.with_borrow_mut(|clients| match clients.get_mut(socket) {
            None => {
                clients.insert(socket.clone(), Client::connecting());
                true
            }
            Some(client) => {
                // A window looks every half `RETRY`; one that looks a little
                // early still tries, so a client is found again within
                // about `RETRY`, not twice that.
                let wanted = matches!(client.link, Link::Gone(since) if since.elapsed() + RETRY / 4 >= RETRY);
                if wanted {
                    client.link = Link::Connecting;
                }
                wanted
            }
        });
        if starts {
            start_connection(socket.clone());
        }
    }
}

/// Connects to the ownCloud family's clients, and to every client found
/// before, as [`connect`] does: those that sync folders without virtual
/// files are found through no mount. Only these sockets are tried, never
/// any other in the runtime folder.
pub(crate) fn look_for_clients() {
    let mut sockets = sync::family_sockets(&runtime_dir());
    CLIENTS.with_borrow(|clients| {
        for socket in clients.keys() {
            if !sockets.contains(socket) {
                sockets.push(socket.clone());
            }
        }
    });
    connect(&sockets);
}

/// A message as it reaches the GTK thread: a folder a client registers
/// comes with its real path ([`with_real_root`]).
type Arrived = (Message, Option<PathBuf>);

/// `message` with, for a folder registered, its real path, read on the
/// connection's reading thread ([`real_root`]); a folder that cannot be
/// one is no registration. Blocks.
fn with_real_root(message: Message) -> Arrived {
    let Message::RegisterPath(root) = &message else {
        return (message, None);
    };
    match real_root(root) {
        Some(real) => (message, Some(real)),
        None => (Message::Other, None),
    }
}

/// The real path of `registered`, a folder a client registers: links
/// followed, or as named where it cannot be read (it does not exist, so
/// nothing is listed there). `None` for one that names a parent (`..`),
/// is not a folder, or is the file system's root, which no client syncs
/// and which would make every folder a cloud folder.
///
/// It is read once, on the connection's reading thread, as the client
/// registers the folder: a folder on a mount that stalls holds up only
/// that client's messages, and a link changed to lead elsewhere since is
/// followed again only once the client registers the folder again (as it
/// does when the app connects anew).
fn real_root(registered: &Path) -> Option<PathBuf> {
    if registered
        .components()
        .any(|component| component == std::path::Component::ParentDir)
    {
        return None;
    }
    let real = match std::fs::canonicalize(registered) {
        Ok(real) if real.is_dir() => real,
        Ok(_) => return None,
        Err(_) => registered.to_path_buf(),
    };
    real.components()
        .any(|component| matches!(component, std::path::Component::Normal(_)))
        .then_some(real)
}

/// Makes the connection to `socket` off the GTK thread and follows it.
fn start_connection(socket: PathBuf) {
    glib::spawn_future_local(async move {
        let (sender, messages) = async_channel::bounded::<Option<Arrived>>(MAX_WAITING);
        let path = socket.clone();
        let opened = gio::spawn_blocking(move || {
            Connection::open(&path, move |message| {
                let _ = sender.send_blocking(message.map(with_real_root));
            })
        })
        .await;
        let Ok(Ok(connection)) = opened else {
            set_gone(&socket);
            return;
        };
        let kept = CLIENTS.with_borrow_mut(|clients| match clients.get_mut(&socket) {
            Some(client) => {
                client.link = Link::Connected(connection);
                true
            }
            None => false,
        });
        if !kept {
            return;
        }
        while let Ok(first) = messages.recv().await {
            // Let the rest of a burst arrive, then show it at once.
            glib::timeout_future(GATHER).await;
            let mut burst = vec![first];
            while let Ok(next) = messages.try_recv() {
                burst.push(next);
            }
            let ended = burst.iter().any(Option::is_none);
            let changes = receive(&socket, burst.into_iter().flatten());
            if ended {
                set_gone(&socket);
            }
            tell(&changes);
            if ended {
                return;
            }
        }
    });
}

/// Marks `socket` unreachable since now and forgets what its client said.
fn set_gone(socket: &Path) {
    let had_roots = CLIENTS.with_borrow_mut(|clients| match clients.get_mut(socket) {
        Some(client) => {
            client.link = Link::Gone(Instant::now());
            client.reported.clear();
            !std::mem::take(&mut client.roots).is_empty()
        }
        None => false,
    });
    if had_roots {
        tell(&Changes {
            roots: true,
            ..Changes::default()
        });
    }
}

/// Keeps what the client at `socket` said in `messages`, every path under
/// its real path.
fn receive(socket: &Path, messages: impl Iterator<Item = Arrived>) -> Changes {
    let mut changes = Changes::default();
    let mut statuses = HashSet::new();
    let mut changed = HashSet::new();
    CLIENTS.with_borrow_mut(|clients| {
        let Some(client) = clients.get_mut(socket) else {
            return;
        };
        for (message, real_root) in messages {
            match message {
                Message::RegisterPath(registered) => {
                    let known = client.roots.iter().any(|root| root.registered == registered);
                    if !known && client.roots.len() < MAX_ROOTS {
                        let real = real_root.unwrap_or_else(|| registered.clone());
                        client.roots.push(Root { registered, real });
                        changes.roots = true;
                    }
                }
                Message::UnregisterPath(registered) => {
                    let (gone, kept): (Vec<Root>, Vec<Root>) = std::mem::take(&mut client.roots)
                        .into_iter()
                        .partition(|root| root.registered == registered);
                    client.roots = kept;
                    for root in gone {
                        client.reported.retain(|path, _| !path.starts_with(&root.real));
                    }
                    changes.roots = true;
                }
                Message::Status(reported, path) => {
                    let path = client.real_path(path);
                    if client.reported.len() >= MAX_REPORTED && !client.reported.contains_key(&path) {
                        client.reported.clear();
                    }
                    match client.reported.insert(path.clone(), reported) {
                        Some(before) if before == reported => {}
                        Some(_) => {
                            changed.insert(path.clone());
                            statuses.insert(path);
                        }
                        None => {
                            statuses.insert(path);
                        }
                    }
                }
                Message::UpdateView(folder) => {
                    let folder = client.real_path(folder);
                    if !changes.updated.contains(&folder) {
                        changes.updated.push(folder);
                    }
                }
                Message::Other => {}
            }
        }
    });
    changes.statuses = statuses.into_iter().collect();
    changes.changed = changed.into_iter().collect();
    changes
}

/// Has every window hear of `changes`, when there are any.
fn tell(changes: &Changes) {
    if *changes == Changes::default() {
        return;
    }
    // A listener may connect or send: the list is taken while it runs.
    let listeners = LISTENERS.take();
    let kept: Vec<Listener> = listeners
        .into_iter()
        .filter(|listener| listener(Some(changes)))
        .collect();
    LISTENERS.with_borrow_mut(|listeners| {
        let added = std::mem::take(listeners);
        *listeners = kept;
        listeners.extend(added);
    });
}

/// The folder a connected client registered that holds the item at the
/// real path `path`, the deepest of any client's, by its real path, and
/// that client's socket.
pub(crate) fn root_and_owner_of(path: &Path) -> Option<(PathBuf, PathBuf)> {
    CLIENTS.with_borrow(|clients| {
        clients
            .iter()
            .filter(|(_, client)| matches!(client.link, Link::Connected(_)))
            .filter_map(|(socket, client)| Some((client.root_of(path)?, socket)))
            .max_by_key(|(root, _)| root.real.as_os_str().len())
            .map(|(root, socket)| (root.real.clone(), socket.clone()))
    })
}

/// The socket of the connected client that syncs the item at the real
/// path `path`: the one that registered the deepest folder holding it.
pub(crate) fn owner_of(path: &Path) -> Option<PathBuf> {
    root_and_owner_of(path).map(|(_, socket)| socket)
}

/// What the client that syncs the item at `path` last said of it.
pub(crate) fn reported(path: &Path) -> Option<Reported> {
    let socket = owner_of(path)?;
    reported_by(&socket, path)
}

/// What the client at `socket` last said of the item at `path`, without
/// asking which client syncs it.
pub(crate) fn reported_by(socket: &Path, path: &Path) -> Option<Reported> {
    CLIENTS.with_borrow(|clients| clients.get(socket)?.reported.get(path).copied())
}

/// Whether a folder a client syncs without virtual files shows its
/// items' sync state, in its Status column, the Details pane and
/// Properties (Settings' `classicSyncStatusColumn`, off in Pure Windows
/// mode).
pub(crate) fn classic_sync_status(app: &AppContext) -> bool {
    app.settings_data().preferences.classic_sync_status_column
}

/// What became of a command sent with [`send_to`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Sent {
    /// How many paths the client was given.
    #[expect(
        clippy::struct_field_names,
        reason = "what was sent of a command: how many paths were sent, beside those refused"
    )]
    pub(crate) sent: usize,
    /// The paths it was not given: not its own, or not sendable
    /// ([`sync::sendable`]), or all of them when it is not connected.
    pub(crate) refused: Vec<PathBuf>,
    /// The client could not be reached: those it would have been given
    /// are among `refused`, through no fault of theirs.
    pub(crate) unreachable: bool,
}

/// The real path `path` as the client at `socket` names it.
fn named_by(socket: &Path, path: &Path) -> Option<PathBuf> {
    CLIENTS.with_borrow(|clients| clients.get(socket)?.named_path(path))
}

/// Sends `verb` for `paths`, real paths, to the client at `socket` only,
/// each path it syncs and can be given, as it names it; the others are
/// refused, and the rest still go.
pub(crate) fn send_to(socket: &Path, verb: &str, paths: &[PathBuf]) -> Sent {
    let mut sent = Sent::default();
    let mut given: Vec<&Path> = Vec::new();
    let mut named: Vec<PathBuf> = Vec::new();
    for path in paths {
        let name = (owner_of(path).as_deref() == Some(socket))
            .then(|| named_by(socket, path))
            .flatten()
            .filter(|name| sync::sendable(name));
        if let Some(name) = name {
            given.push(path);
            named.push(name);
        } else {
            sent.refused.push(path.clone());
        }
    }
    if given.is_empty() {
        return sent;
    }
    let named: Vec<&Path> = named.iter().map(PathBuf::as_path).collect();
    // One path a line for a status, which is asked one at a time; the
    // commands take several, parted as the client expects.
    let lines: Vec<String> = if verb == RETRIEVE_FILE_STATUS {
        named
            .iter()
            .filter_map(|path| sync::command(verb, &[path]))
            .collect()
    } else {
        sync::command(verb, &named).into_iter().collect()
    };
    let delivered = CLIENTS.with_borrow(|clients| match clients.get(socket).map(|client| &client.link) {
        Some(Link::Connected(connection)) => lines.into_iter().all(|line| connection.send(line)),
        _ => false,
    });
    if delivered {
        sent.sent = given.len();
    } else {
        sent.unreachable = true;
        sent.refused.extend(given.into_iter().map(Path::to_path_buf));
    }
    sent
}

/// Sends `verb` for `paths`, each to the client that syncs it (see
/// [`send_to`]). Returns how many paths were sent.
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "the first API of DEV-017, which callers built on it keep using"
    )
)]
pub(crate) fn send(verb: &str, paths: &[PathBuf]) -> usize {
    let mut by_socket: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for path in paths {
        if let Some(socket) = owner_of(path) {
            by_socket.entry(socket).or_default().push(path.clone());
        }
    }
    by_socket
        .iter()
        .map(|(socket, paths)| send_to(socket, verb, paths).sent)
        .sum()
}

/// The command that asks for an item's status, and has the client push
/// the statuses of its folder's items as they change.
pub(crate) const RETRIEVE_FILE_STATUS: &str = "RETRIEVE_FILE_STATUS";

/// "Always keep on this device".
pub(crate) const MAKE_AVAILABLE_LOCALLY: &str = "MAKE_AVAILABLE_LOCALLY";

/// "Free up space".
pub(crate) const MAKE_ONLINE_ONLY: &str = "MAKE_ONLINE_ONLY";

#[cfg(test)]
pub(crate) mod fake_client {
    //! A cloud client of the tests, which no test may reach on the real
    //! desktop: a socket in a temporary folder that registers folders,
    //! answers status questions as told and records every command.

    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;

    /// A fake client listening at `<runtime>/<name>/socket`.
    pub(crate) struct FakeClient {
        /// Every line the app sent.
        pub(crate) received: Arc<Mutex<Vec<String>>>,
        /// The connection, once the app made it, to push lines on.
        stream: Arc<Mutex<Option<UnixStream>>>,
        /// The socket's path.
        pub(crate) socket: PathBuf,
    }

    impl FakeClient {
        /// Starts a client called `name` under `runtime` that registers
        /// `roots` as the app connects and answers a status question for
        /// a path with `answer(path)`, a status token, or not at all.
        pub(crate) fn start(
            runtime: &Path,
            name: &str,
            roots: Vec<PathBuf>,
            answer: impl Fn(&str) -> Option<String> + Send + 'static,
        ) -> Self {
            let folder = runtime.join(name);
            std::fs::create_dir_all(&folder).expect("the client's folder");
            let socket = folder.join("socket");
            // A client started again binds its socket anew.
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).expect("a fake client");
            let received = Arc::new(Mutex::new(Vec::new()));
            let stream = Arc::new(Mutex::new(None));
            let (kept_received, kept_stream) = (Arc::clone(&received), Arc::clone(&stream));
            thread::spawn(move || {
                let Ok((mut connection, _)) = listener.accept() else {
                    return;
                };
                for root in &roots {
                    let _ = writeln!(connection, "REGISTER_PATH:{}", root.display());
                }
                let writer = connection.try_clone().expect("a clone");
                *kept_stream.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(connection.try_clone().expect("a clone"));
                let mut writer = writer;
                for line in BufReader::new(connection).lines() {
                    let Ok(line) = line else { return };
                    if let Some(path) = line.strip_prefix("RETRIEVE_FILE_STATUS:") {
                        if let Some(status) = answer(path) {
                            let _ = writeln!(writer, "STATUS:{status}:{path}");
                        }
                    }
                    kept_received
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(line);
                }
            });
            Self {
                received,
                stream,
                socket,
            }
        }

        /// Sends `line` to the app, as the client pushes a change.
        pub(crate) fn push(&self, line: &str) -> bool {
            let mut stream = self.stream.lock().unwrap_or_else(PoisonError::into_inner);
            stream
                .as_mut()
                .is_some_and(|stream| writeln!(stream, "{line}").is_ok())
        }

        /// Sends `text` as one line or more from a thread of its own, for
        /// more than the app takes while the GTK thread waits: the app's
        /// reader waits once its queue is full, and so does this.
        pub(crate) fn push_in_background(&self, text: String) -> std::thread::JoinHandle<bool> {
            let stream = self
                .stream
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .and_then(|stream| stream.try_clone().ok());
            std::thread::spawn(move || stream.is_some_and(|mut stream| writeln!(stream, "{text}").is_ok()))
        }

        /// The lines the app sent so far.
        pub(crate) fn lines(&self) -> Vec<String> {
            self.received
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }

        /// Closes the connection, as a client that quits.
        pub(crate) fn quit(&self) {
            if let Some(stream) = self.stream.lock().unwrap_or_else(PoisonError::into_inner).take() {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake_client::FakeClient;
    use super::*;
    use crate::test_support::harness::wait_until;

    /// A listener whose window is gone is forgotten once another
    /// subscribes, though no client said anything: closed windows leave
    /// none behind.
    ///
    /// parity: DEV-017
    #[test]
    fn a_gone_listener_is_forgotten_when_another_subscribes() {
        let gone = std::rc::Rc::new(());
        subscribe(std::rc::Rc::downgrade(&gone), |_, _| {});
        let with_gone = listeners_for_tests();
        drop(gone);
        let kept = std::rc::Rc::new(());
        subscribe(std::rc::Rc::downgrade(&kept), |_, _| {});
        assert_eq!(listeners_for_tests(), with_gone, "the gone one is dropped");
        drop(kept);
    }

    /// The app connects to a client's socket off the GTK thread, learns
    /// the folders it syncs and the statuses it reports, sends commands
    /// only for items in those folders, and forgets it all when the client
    /// quits; a missing socket is left alone until [`RETRY`] passed.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn the_app_talks_to_a_client_through_its_socket() {
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let root = PathBuf::from("/home/demo/Cloud");
        let file = root.join("Plans.odt");
        let client = FakeClient::start(runtime.path(), "ExampleCloud", vec![root.clone()], |_| {
            Some("OK+SWM".to_owned())
        });
        let heard = std::rc::Rc::new(RefCell::new(Changes::default()));
        subscribe(std::rc::Rc::downgrade(&heard), |sink, changes| {
            let mut heard = sink.borrow_mut();
            heard.roots |= changes.roots;
            heard.statuses.extend(changes.statuses.iter().cloned());
        });

        let missing = runtime.path().join("Missing").join("socket");
        connect(&[client.socket.clone(), missing.clone()]);
        wait_until("the folders the client syncs", || owner_of(&file).is_some());
        assert_eq!(owner_of(&file), Some(client.socket.clone()));
        assert_eq!(owner_of(Path::new("/home/demo/Elsewhere/a.txt")), None);
        assert!(heard.borrow().roots);

        assert_eq!(send(RETRIEVE_FILE_STATUS, std::slice::from_ref(&file)), 1);
        wait_until("the status", || reported(&file).is_some());
        assert!(reported(&file).is_some_and(|reported| reported.shared));
        assert_eq!(heard.borrow().statuses, std::slice::from_ref(&file));

        let elsewhere = PathBuf::from("/home/demo/Elsewhere/a.txt");
        assert_eq!(send(MAKE_ONLINE_ONLY, &[file.clone(), elsewhere]), 1);
        wait_until("the command", || {
            client
                .lines()
                .contains(&"MAKE_ONLINE_ONLY:/home/demo/Cloud/Plans.odt".to_owned())
        });
        assert!(client.lines().iter().all(|line| !line.contains("Elsewhere")));

        assert!(client.push("UNREGISTER_PATH:/home/demo/Cloud"));
        wait_until("the folder to be given up", || owner_of(&file).is_none());
        assert!(client.push("REGISTER_PATH:/home/demo/Cloud"));
        wait_until("the folder again", || owner_of(&file).is_some());
        client.quit();
        wait_until("the client to be forgotten", || owner_of(&file).is_none());
        assert_eq!(reported(&file), None);
        assert!(CLIENTS.with_borrow(|clients| matches!(
            clients.get(&missing).map(|client| &client.link),
            Some(Link::Gone(_))
        )));
        use_runtime_dir_for_tests(None);
    }

    /// A client is trusted with no more than the folders it registers, on
    /// a mount or not (a plain folder it syncs without virtual files): it
    /// may register [`MAX_ROOTS`] folders and keep [`MAX_REPORTED`]
    /// statuses, and a command goes only to it, for its own items whose
    /// names it can be given; the others are refused and the rest still go.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn a_client_is_kept_to_its_folders_and_its_items() {
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let root = PathBuf::from("/home/demo/Cloud");
        let documents = PathBuf::from("/home/demo/Documents");
        let elsewhere = PathBuf::from("/home/demo/Elsewhere");
        let client = FakeClient::start(
            runtime.path(),
            "ExampleCloud",
            vec![root.clone(), documents.clone()],
            |_| None,
        );
        connect(std::slice::from_ref(&client.socket));
        wait_until("the folders the client syncs", || {
            owner_of(&root.join("a")).is_some() && owner_of(&documents.join("Report.odt")).is_some()
        });
        assert_eq!(
            root_and_owner_of(&documents.join("Report.odt")),
            Some((documents.clone(), client.socket.clone())),
            "a plain folder, on no mount"
        );
        assert_eq!(owner_of(&elsewhere.join("Report.odt")), None, "not its folder");

        for index in 0..MAX_ROOTS + 8 {
            assert!(client.push(&format!("REGISTER_PATH:/home/demo/Cloud/Many {index}")));
        }
        let pushed: Vec<String> = (0..MAX_REPORTED + 10)
            .map(|index| format!("STATUS:OK:/home/demo/Cloud/File {index}.txt"))
            .collect();
        // More than the app's queue holds, so not from the GTK thread.
        let pushing = client.push_in_background(pushed.join("\n"));
        wait_until("the statuses", || {
            reported_by(&client.socket, Path::new("/home/demo/Cloud/File 0.txt")).is_some()
                || reported_by(
                    &client.socket,
                    Path::new(&format!("/home/demo/Cloud/File {}.txt", MAX_REPORTED + 9)),
                )
                .is_some()
        });
        wait_until("all pushed", || pushing.is_finished());
        assert!(pushing.join().expect("pushed"));
        CLIENTS.with_borrow(|clients| {
            let client = clients.get(&client.socket).expect("the client");
            assert!(client.roots.len() <= MAX_ROOTS);
            assert!(client.reported.len() <= MAX_REPORTED);
        });

        let other = runtime.path().join("Other").join("socket");
        let plain = root.join("Plans.odt");
        let trailing = root.join("Notes ");
        let decomposed = root.join("Cafe\u{301}.txt");
        let paths = [
            plain.clone(),
            trailing.clone(),
            decomposed.clone(),
            elsewhere.join("x"),
            documents.join("Report.odt"),
        ];
        let sent = send_to(&client.socket, MAKE_ONLINE_ONLY, &paths);
        assert_eq!(sent.sent, 2);
        assert_eq!(sent.refused, [trailing, decomposed, elsewhere.join("x")]);
        wait_until("the command for the rest", || {
            client.lines().contains(
                &"MAKE_ONLINE_ONLY:/home/demo/Cloud/Plans.odt\u{1e}/home/demo/Documents/Report.odt"
                    .to_owned(),
            )
        });
        assert_eq!(
            send_to(&other, MAKE_ONLINE_ONLY, std::slice::from_ref(&plain)).sent,
            0,
            "not its client"
        );
        client.quit();
        use_runtime_dir_for_tests(None);
    }

    /// A client names a folder as it was set up, through a link: the app
    /// knows it, and what the client says of its items, by the real path,
    /// and asks about and sends commands for an item under the client's
    /// own name for its folder; given up under that name, it is forgotten.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn a_folder_registered_through_a_link_is_known_by_its_real_path() {
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let home = tempfile::tempdir().expect("a home folder");
        let real = home.path().join("Data").join("Documents");
        std::fs::create_dir_all(&real).expect("a folder");
        let real = std::fs::canonicalize(&real).expect("a real path");
        let named = home.path().join("Documents");
        std::os::unix::fs::symlink(&real, &named).expect("a link");
        let client = FakeClient::start(runtime.path(), "ExampleCloud", vec![named.clone()], |_| {
            Some("OK".to_owned())
        });
        connect(std::slice::from_ref(&client.socket));
        let report = real.join("Report.odt");
        wait_until("the folder by its real path", || owner_of(&report).is_some());
        assert_eq!(
            root_and_owner_of(&report),
            Some((real.clone(), client.socket.clone()))
        );

        assert_eq!(send(RETRIEVE_FILE_STATUS, std::slice::from_ref(&report)), 1);
        let asked = format!("RETRIEVE_FILE_STATUS:{}", named.join("Report.odt").display());
        wait_until("the question under the client's name", || {
            client.lines().contains(&asked)
        });
        wait_until("the answer under the real path", || reported(&report).is_some());
        assert_eq!(reported_by(&client.socket, &named.join("Report.odt")), None);

        assert!(client.push(&format!("STATUS:SYNC:{}", named.join("Plans.odt").display())));
        wait_until("a pushed status under the real path", || {
            reported(&real.join("Plans.odt")).is_some()
        });

        assert!(client.push(&format!("UNREGISTER_PATH:{}", named.display())));
        wait_until("the folder to be given up", || owner_of(&report).is_none());
        assert_eq!(reported_by(&client.socket, &report), None);
        client.quit();
        use_runtime_dir_for_tests(None);
    }

    /// The ownCloud family's clients are looked for with no folder shown,
    /// through no mount: a client on one of their sockets is found, the
    /// plain folders it registers count, and it is found again once it
    /// starts again; no other socket in the runtime folder is tried.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn the_familys_clients_are_found_through_no_mount() {
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let documents = PathBuf::from("/home/demo/Documents");
        let other = FakeClient::start(runtime.path(), "SomeOtherApp", vec![documents.clone()], |_| None);
        look_for_clients();
        let family = sync::family_sockets(runtime.path());
        wait_until("the family's sockets to be tried", || {
            CLIENTS.with_borrow(|clients| {
                family.iter().all(|socket| {
                    matches!(
                        clients.get(socket).map(|client| &client.link),
                        Some(Link::Gone(_))
                    )
                })
            })
        });
        assert!(
            CLIENTS.with_borrow(|clients| !clients.contains_key(&other.socket)),
            "not another program's socket"
        );
        assert_eq!(owner_of(&documents.join("Report.odt")), None);

        let client = FakeClient::start(runtime.path(), "Nextcloud", vec![documents.clone()], |_| None);
        wait_until("the client, tried again", || {
            look_for_clients();
            owner_of(&documents.join("Report.odt")).is_some()
        });
        assert_eq!(
            owner_of(&documents.join("Report.odt")),
            Some(client.socket.clone())
        );
        client.quit();
        wait_until("the client to be gone", || {
            owner_of(&documents.join("Report.odt")).is_none()
        });
        other.quit();
        use_runtime_dir_for_tests(None);
    }

    /// A folder a client registers is kept under its real path; one that
    /// names a parent, is a file or is the file system's root is no
    /// registration, and one that does not exist is kept as named.
    ///
    /// parity: DEV-017
    #[test]
    fn a_registered_folder_must_be_a_folder_below_the_root() {
        let home = tempfile::tempdir().expect("a home folder");
        let real = std::fs::canonicalize(home.path()).expect("a real path");
        let file = real.join("Plans.odt");
        std::fs::write(&file, "Synthetic test data\n").expect("a file");
        assert_eq!(real_root(home.path()), Some(real.clone()));
        assert_eq!(real_root(Path::new("/")), None, "the root");
        assert_eq!(real_root(&real.join("..").join("..")), None, "a parent");
        assert_eq!(real_root(&file), None, "a file");
        assert_eq!(
            real_root(Path::new("/home/demo/Nowhere")),
            Some(PathBuf::from("/home/demo/Nowhere")),
            "as named"
        );
        assert_eq!(
            with_real_root(Message::RegisterPath(PathBuf::from("/"))),
            (Message::Other, None)
        );
    }
}
