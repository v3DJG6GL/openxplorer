// SPDX-License-Identifier: AGPL-3.0-only
//! The cloud clients the app talks to (DEV-017): one connection per
//! client socket, shared by every window, kept on the GTK thread.
//!
//! A window that lists a folder on an `OpenVFS` mount asks for its client
//! ([`connect`]); the connection is made off the GTK thread
//! ([`ox_core::cloud_files::socket::Connection`]), and what the client
//! sends comes back here as it arrives, a burst at a time: the folders it
//! syncs (`REGISTER_PATH`), each item's status (`STATUS`) and the end of a
//! folder's sync (`UPDATE_VIEW`). The windows hear of each burst
//! ([`subscribe`]) and show it. A socket that is missing, refuses the
//! connection or closes it is tried again only after [`RETRY`], when a
//! window asks; until then its folders' menus offer nothing of it, and
//! their items still show the state their attributes give.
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

/// What the app knows of one client.
struct Client {
    link: Link,
    /// The `OpenVFS` mounts the app found this client for: only a folder
    /// it registers inside one of them counts.
    mounts: Vec<PathBuf>,
    /// The folders it registered, at most [`MAX_ROOTS`].
    roots: Vec<PathBuf>,
    /// What it said of each item, at most [`MAX_REPORTED`].
    reported: HashMap<PathBuf, Reported>,
}

impl Client {
    /// A client being connected to, found for `mounts`.
    fn connecting(mounts: Vec<PathBuf>) -> Self {
        Self {
            link: Link::Connecting,
            mounts,
            roots: Vec::new(),
            reported: HashMap::new(),
        }
    }

    /// The deepest folder it registered inside a mount it was found for
    /// that holds `path`.
    fn root_of(&self, path: &Path) -> Option<&PathBuf> {
        self.roots
            .iter()
            .filter(|root| path.starts_with(root))
            .filter(|root| self.mounts.iter().any(|mount| root.starts_with(mount)))
            .max_by_key(|root| root.as_os_str().len())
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

/// A window's callback for [`Changes`]; false once the window is gone.
type Listener = Box<dyn Fn(&Changes) -> bool>;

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

/// Has every window hear of the clients' changes through `listener`,
/// until it returns false.
pub(crate) fn subscribe(listener: impl Fn(&Changes) -> bool + 'static) {
    LISTENERS.with_borrow_mut(|listeners| listeners.push(Box::new(listener)));
}

/// Connects to each of `sockets` not yet connected, unless it could not
/// be reached within [`RETRY`], without a mount: such a client's folders
/// count only once [`connect_for`] names the mount they are in.
#[allow(
    dead_code,
    reason = "the first API of DEV-017, which callers built on it keep using"
)]
pub(crate) fn connect(sockets: &[PathBuf]) {
    connect_to(None, sockets);
}

/// Connects to each of `sockets`, the client found for the `OpenVFS`
/// mount at `mount`, as [`connect`] does, and lets the folders that
/// client registers inside `mount` count. Returns at once: the connection
/// is made off the GTK thread.
pub(crate) fn connect_for(mount: &Path, sockets: &[PathBuf]) {
    connect_to(Some(mount), sockets);
}

/// [`connect`] and [`connect_for`].
fn connect_to(mount: Option<&Path>, sockets: &[PathBuf]) {
    for socket in sockets {
        let starts = CLIENTS.with_borrow_mut(|clients| match clients.get_mut(socket) {
            None => {
                let mounts = mount.map(Path::to_path_buf).into_iter().collect();
                clients.insert(socket.clone(), Client::connecting(mounts));
                true
            }
            Some(client) => {
                if let Some(mount) = mount.filter(|mount| !client.mounts.iter().any(|kept| kept == mount)) {
                    client.mounts.push(mount.to_path_buf());
                }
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

/// Makes the connection to `socket` off the GTK thread and follows it.
fn start_connection(socket: PathBuf) {
    glib::spawn_future_local(async move {
        let (sender, messages) = async_channel::bounded::<Option<Message>>(MAX_WAITING);
        let path = socket.clone();
        let opened = gio::spawn_blocking(move || {
            Connection::open(&path, move |message| {
                let _ = sender.send_blocking(message);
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

/// Keeps what the client at `socket` said in `messages`.
fn receive(socket: &Path, messages: impl Iterator<Item = Message>) -> Changes {
    let mut changes = Changes::default();
    let mut statuses = HashSet::new();
    let mut changed = HashSet::new();
    CLIENTS.with_borrow_mut(|clients| {
        let Some(client) = clients.get_mut(socket) else {
            return;
        };
        for message in messages {
            match message {
                Message::RegisterPath(root) => {
                    if !client.roots.contains(&root) && client.roots.len() < MAX_ROOTS {
                        client.roots.push(root);
                        changes.roots = true;
                    }
                }
                Message::UnregisterPath(root) => {
                    client.roots.retain(|kept| *kept != root);
                    client.reported.retain(|path, _| !path.starts_with(&root));
                    changes.roots = true;
                }
                Message::Status(reported, path) => {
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
        .filter(|listener| listener(changes))
        .collect();
    LISTENERS.with_borrow_mut(|listeners| {
        let added = std::mem::take(listeners);
        *listeners = kept;
        listeners.extend(added);
    });
}

/// The socket of the connected client that syncs the item at `path`: the
/// one that registered the deepest folder holding it, inside a mount it
/// was found for.
pub(crate) fn owner_of(path: &Path) -> Option<PathBuf> {
    CLIENTS.with_borrow(|clients| {
        clients
            .iter()
            .filter(|(_, client)| matches!(client.link, Link::Connected(_)))
            .filter_map(|(socket, client)| Some((client.root_of(path)?.as_os_str().len(), socket)))
            .max_by_key(|(length, _)| *length)
            .map(|(_, socket)| socket.clone())
    })
}

/// What the client that syncs the item at `path` last said of it.
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "the first API of DEV-017, which callers built on it keep using"
    )
)]
pub(crate) fn reported(path: &Path) -> Option<Reported> {
    let socket = owner_of(path)?;
    reported_by(&socket, path)
}

/// What the client at `socket` last said of the item at `path`, without
/// asking which client syncs it.
pub(crate) fn reported_by(socket: &Path, path: &Path) -> Option<Reported> {
    CLIENTS.with_borrow(|clients| clients.get(socket)?.reported.get(path).copied())
}

/// What became of a command sent with [`send_to`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Sent {
    /// How many paths the client was given.
    pub(crate) sent: usize,
    /// The paths it was not given: not its own, or not sendable
    /// ([`sync::sendable`]), or all of them when it is not connected.
    pub(crate) refused: Vec<PathBuf>,
    /// The client could not be reached: those it would have been given
    /// are among `refused`, through no fault of theirs.
    pub(crate) unreachable: bool,
}

/// Sends `verb` for `paths` to the client at `socket` only, each path it
/// syncs and can be given; the others are refused, and the rest still go.
pub(crate) fn send_to(socket: &Path, verb: &str, paths: &[PathBuf]) -> Sent {
    let mut sent = Sent::default();
    let mut given: Vec<&Path> = Vec::new();
    for path in paths {
        if sync::sendable(path) && owner_of(path).as_deref() == Some(socket) {
            given.push(path);
        } else {
            sent.refused.push(path.clone());
        }
    }
    if given.is_empty() {
        return sent;
    }
    // One path a line for a status, which is asked one at a time; the
    // commands take several, parted as the client expects.
    let lines: Vec<String> = if verb == RETRIEVE_FILE_STATUS {
        given
            .iter()
            .filter_map(|path| sync::command(verb, &[path]))
            .collect()
    } else {
        sync::command(verb, &given).into_iter().collect()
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
        let sink = std::rc::Rc::clone(&heard);
        subscribe(move |changes| {
            let mut heard = sink.borrow_mut();
            heard.roots |= changes.roots;
            heard.statuses.extend(changes.statuses.iter().cloned());
            true
        });

        let missing = runtime.path().join("Missing").join("socket");
        connect_for(Path::new("/home/demo"), &[client.socket.clone(), missing.clone()]);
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

    /// A client is trusted with no more than the mount it was found for:
    /// a folder it registers elsewhere does not count, it may register
    /// [`MAX_ROOTS`] folders and keep [`MAX_REPORTED`] statuses, and a
    /// command goes only to it, for its own items whose names it can be
    /// given; the others are refused and the rest still go.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn a_client_is_kept_to_its_mount_and_its_items() {
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let root = PathBuf::from("/home/demo/Cloud");
        let elsewhere = PathBuf::from("/home/demo/Documents");
        let client = FakeClient::start(
            runtime.path(),
            "ExampleCloud",
            vec![root.clone(), elsewhere.clone()],
            |_| None,
        );
        connect_for(&root, std::slice::from_ref(&client.socket));
        wait_until("the folder the client syncs", || {
            owner_of(&root.join("a")).is_some()
        });
        assert_eq!(owner_of(&elsewhere.join("Report.odt")), None, "outside its mount");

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
        ];
        let sent = send_to(&client.socket, MAKE_ONLINE_ONLY, &paths);
        assert_eq!(sent.sent, 1);
        assert_eq!(sent.refused, [trailing, decomposed, elsewhere.join("x")]);
        wait_until("the command for the rest", || {
            client
                .lines()
                .contains(&"MAKE_ONLINE_ONLY:/home/demo/Cloud/Plans.odt".to_owned())
        });
        assert_eq!(
            send_to(&other, MAKE_ONLINE_ONLY, std::slice::from_ref(&plain)).sent,
            0,
            "not its client"
        );
        client.quit();
        use_runtime_dir_for_tests(None);
    }
}
