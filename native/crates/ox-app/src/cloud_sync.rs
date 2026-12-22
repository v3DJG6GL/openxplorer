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
//!
//! The client's own menu (DEV-018) is asked for the same way
//! ([`ask_menu`]), for items on an `OpenVFS` mount or in a plain folder
//! the client syncs, each under the client's name for it, of a client
//! whose protocol has menu questions (1.1 or later of 1.x, which it says
//! as the connection opens, with its name for its menu). The protocol has
//! no question numbers: a client answers its questions in the order
//! asked, each with a `BEGIN`…`END`, or an `ERROR` naming the question
//! when it does not know it, so each answer goes to the oldest question
//! waiting. One not answered within [`MENU_ANSWER_WAIT`] tells its asker
//! so, and stays in the order; a client with [`MAX_UNANSWERED`] questions
//! waiting is asked nothing more until it answers them. One that sends an
//! answer out of step is left, as a client that went, every question
//! waiting told it got none, and tried again after [`RETRY`], as any
//! other. A chosen item goes back to the client that offered it, for the
//! paths it was offered for, and only while it still keeps every one
//! ([`send_offered`]).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gtk::{gio, glib};
use ox_core::cloud_files::client_menu::{self, OfferedItem};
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

/// The most menu questions a client may leave unanswered: while it has
/// that many, it is asked nothing more.
const MAX_UNANSWERED: usize = 4;

/// The most paths one menu question carries.
const MAX_MENU_PATHS: usize = 1_000;

/// How long a client's answer for the same paths is shown at once, while
/// it is asked again.
const MENU_KEPT: Duration = Duration::from_secs(60);

/// How long a menu question waits for its answer before its asker is told
/// there is none; tests wait less, but long enough for an answer on a
/// busy test machine, where one took over a second, and short enough for
/// a test to wait for "no answer" within its limit (8 seconds).
pub(crate) const MENU_ANSWER_WAIT: Duration = if cfg!(test) {
    Duration::from_secs(4)
} else {
    Duration::from_secs(5)
};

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
    /// The number of the connection to it that counts: the reader of an
    /// earlier one, which the app left, changes nothing.
    connection: u64,
    /// Its name for its submenu (`CONTEXT_MENU_TITLE`), once it said it.
    title: Option<String>,
    /// Whether its protocol has menu questions: 1.1 or later of 1.x, as
    /// it said as the connection opened.
    menus_known: bool,
    /// Its menu questions and answers.
    menus: Menus,
}

impl Client {
    /// A client being connected to.
    fn connecting() -> Self {
        Self {
            link: Link::Connecting,
            roots: Vec::new(),
            reported: HashMap::new(),
            connection: 0,
            title: None,
            menus_known: false,
            menus: Menus::default(),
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

    /// Keeps the folder `registered`, as the client named it, under its
    /// real path `real` (as named without one), unless it is known or the
    /// client has [`MAX_ROOTS`]. Returns whether it was kept.
    fn register(&mut self, registered: PathBuf, real: Option<PathBuf>) -> bool {
        let known = self.roots.iter().any(|root| root.registered == registered);
        if known || self.roots.len() >= MAX_ROOTS {
            return false;
        }
        let real = real.unwrap_or_else(|| registered.clone());
        self.roots.push(Root { registered, real });
        true
    }

    /// Forgets the folder `registered`, as the client named it, and what
    /// it said of the items in it.
    fn unregister(&mut self, registered: &Path) {
        let (gone, kept): (Vec<Root>, Vec<Root>) = std::mem::take(&mut self.roots)
            .into_iter()
            .partition(|root| root.registered == registered);
        self.roots = kept;
        for root in gone {
            self.reported.retain(|path, _| !path.starts_with(&root.real));
        }
    }

    /// The real path `path` as the client names it, under the folder of
    /// its own that holds it.
    fn named_path(&self, path: &Path) -> Option<PathBuf> {
        let root = self.root_of(path)?;
        moved(path, &root.real, &root.registered)
    }
}

/// Someone's callback for the answer to a menu question: the menu, or
/// `None` when the client has none for it (it does not know the question,
/// did not answer within [`MENU_ANSWER_WAIT`], or went).
type MenuAnswer = Box<dyn FnOnce(Option<ClientMenu>)>;

/// A menu question waiting for its answer.
struct Question {
    /// Its number, by which its wait ends.
    number: u64,
    /// The paths it asks about.
    paths: Vec<PathBuf>,
    /// Who asked; `None` once told the answer took too long. The answer,
    /// should it still come, is then read and left, so the answers after
    /// it go to their own questions.
    answer: Option<MenuAnswer>,
}

/// A client's menu questions waiting for an answer, the answer being read,
/// and the last answer.
#[derive(Default)]
struct Menus {
    /// The questions asked and not answered yet, oldest first.
    waiting: VecDeque<Question>,
    /// The items of the answer being read, between its `BEGIN` and `END`.
    reading: Option<Vec<OfferedItem>>,
    /// The last answer, and when it came.
    last: Option<(ClientMenu, Instant)>,
}

/// A client's menu for some paths (DEV-018): what it offered, for which
/// paths, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClientMenu {
    /// The socket of the client that offered it.
    socket: PathBuf,
    /// The paths it is for, real ones; the client was asked, and is sent
    /// its commands, under its own names for them.
    paths: Vec<PathBuf>,
    /// The client's name for its submenu.
    pub(crate) title: String,
    /// Its items, in the client's order, at most
    /// [`client_menu::MAX_MENU_ITEMS`].
    pub(crate) items: Vec<OfferedItem>,
}

impl ClientMenu {
    /// The real paths it is for.
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
}

/// What [`ask_menu`] knows at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuAsked {
    /// The client's name for its submenu.
    pub(crate) title: String,
    /// Its last answer for the same paths, while it is recent.
    pub(crate) recent: Option<ClientMenu>,
}

/// What one burst of messages brought: what changed, the menus answered
/// with who asked for each, and whether the client sent an answer out of
/// step, which leaves it to be connected to again.
#[derive(Default)]
struct Received {
    changes: Changes,
    answers: Vec<(MenuAnswer, Option<ClientMenu>)>,
    lost_step: bool,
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
    /// A client began or stopped answering menu questions (DEV-018), so
    /// what the share window offers for a folder it syncs changed.
    pub(crate) menus: bool,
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
    /// The number of the last connection made, or menu question asked.
    static LAST_NUMBER: Cell<u64> = const { Cell::new(0) };
}

/// A number no connection or menu question had before.
fn next_number() -> u64 {
    LAST_NUMBER.with(|last| {
        last.set(last.get() + 1);
        last.get()
    })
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
    let number = next_number();
    CLIENTS.with_borrow_mut(|clients| {
        if let Some(client) = clients.get_mut(&socket) {
            client.connection = number;
        }
    });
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
            set_gone(&socket, Some(number));
            return;
        };
        let kept = CLIENTS.with_borrow_mut(|clients| match clients.get_mut(&socket) {
            Some(client) if client.connection == number => {
                // Its protocol's version, and its texts, which name its
                // menu (DEV-018).
                connection.send("VERSION:\n".to_owned());
                connection.send(client_menu::GET_STRINGS_LINE.to_owned());
                client.link = Link::Connected(connection);
                true
            }
            _ => false,
        });
        if !kept {
            return;
        }
        while let Ok(first) = messages.recv().await {
            // Let the rest of a burst arrive, then show it at once; an
            // answer to a menu question, which a menu waits for, is read
            // as it comes.
            if !waits_for_menus(&socket) {
                glib::timeout_future(GATHER).await;
            }
            let mut burst = vec![first];
            while let Ok(next) = messages.try_recv() {
                burst.push(next);
            }
            if !is_current(&socket, number) {
                return;
            }
            let ended = burst.iter().any(Option::is_none);
            let received = receive(&socket, burst.into_iter().flatten());
            if ended {
                set_gone(&socket, Some(number));
            }
            for (answer, menu) in received.answers {
                answer(menu);
            }
            tell(&received.changes);
            if ended {
                return;
            }
            // Its answers can no longer be told apart: it is left, and
            // tried again after `RETRY`, as a client that went.
            if received.lost_step {
                set_gone(&socket, Some(number));
                return;
            }
        }
    });
}

/// Whether connection `number` is the one to the client at `socket` that
/// counts.
fn is_current(socket: &Path, number: u64) -> bool {
    CLIENTS.with_borrow(|clients| {
        clients
            .get(socket)
            .is_some_and(|client| client.connection == number)
    })
}

/// Whether a menu waits for an answer of the client at `socket`: a
/// question it has not answered whose asker has not been told it took too
/// long. One past that only keeps its place in the order, and does not
/// keep the client's bursts from gathering.
fn waits_for_menus(socket: &Path) -> bool {
    CLIENTS.with_borrow(|clients| {
        clients.get(socket).is_some_and(|client| {
            client
                .menus
                .waiting
                .iter()
                .any(|question| question.answer.is_some())
        })
    })
}

/// Marks `socket` unreachable since now and forgets what its client said,
/// unless `connection` is given and is not the one that counts; its menu
/// questions get no answer.
fn set_gone(socket: &Path, connection: Option<u64>) {
    let (had_roots, unanswered) = CLIENTS.with_borrow_mut(|clients| match clients.get_mut(socket) {
        Some(client) if connection.is_none_or(|number| number == client.connection) => {
            client.link = Link::Gone(Instant::now());
            client.reported.clear();
            client.title = None;
            client.menus_known = false;
            let menus = std::mem::take(&mut client.menus);
            (!std::mem::take(&mut client.roots).is_empty(), menus.waiting)
        }
        _ => (false, VecDeque::new()),
    });
    for question in unanswered {
        if let Some(answer) = question.answer {
            answer(None);
        }
    }
    if had_roots {
        tell(&Changes {
            roots: true,
            ..Changes::default()
        });
    }
}

/// Keeps what the client at `socket` said in `messages`, every path under
/// its real path; returns what changed, and the menus it answered with who
/// asked for each, to be told once the clients are no longer borrowed. An
/// answer out of step (a `BEGIN` within an answer, an answer nobody asked
/// for, an `END` without a `BEGIN`) ends the reading there.
fn receive(socket: &Path, messages: impl Iterator<Item = Arrived>) -> Received {
    let mut changes = Changes::default();
    let mut answers = Vec::new();
    let mut lost_step = false;
    let mut statuses = HashSet::new();
    let mut changed = HashSet::new();
    CLIENTS.with_borrow_mut(|clients| {
        let Some(client) = clients.get_mut(socket) else {
            return;
        };
        for (message, real_root) in messages {
            match message {
                Message::RegisterPath(registered) => {
                    changes.roots |= client.register(registered, real_root);
                }
                Message::UnregisterPath(registered) => {
                    client.unregister(&registered);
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
                Message::Version(major, minor) => {
                    let known = major == 1 && minor >= 1;
                    changes.menus |= std::mem::replace(&mut client.menus_known, known) != known;
                }
                Message::MenuTitle(title) => client.title = Some(title),
                Message::MenuBegin => {
                    if client.menus.reading.is_some() || client.menus.waiting.is_empty() {
                        lost_step = true;
                        break;
                    }
                    client.menus.reading = Some(Vec::new());
                }
                Message::MenuItem(item) => {
                    if let Some(items) = client.menus.reading.as_mut() {
                        if items.len() < client_menu::MAX_MENU_ITEMS {
                            items.push(item);
                        }
                    }
                }
                Message::MenuEnd => {
                    let (Some(items), Some(question)) =
                        (client.menus.reading.take(), client.menus.waiting.pop_front())
                    else {
                        lost_step = true;
                        break;
                    };
                    let menu = ClientMenu {
                        socket: socket.to_path_buf(),
                        paths: question.paths,
                        title: title_of(socket, client),
                        items,
                    };
                    client.menus.last = Some((menu.clone(), Instant::now()));
                    if let Some(answer) = question.answer {
                        answers.push((answer, Some(menu)));
                    }
                }
                // The client does not know the oldest question.
                Message::MenuError => {
                    if client.menus.reading.is_none() {
                        if let Some(answer) = client
                            .menus
                            .waiting
                            .pop_front()
                            .and_then(|question| question.answer)
                        {
                            answers.push((answer, None));
                        }
                    }
                }
                Message::Other => {}
            }
        }
    });
    changes.statuses = statuses.into_iter().collect();
    changes.changed = changed.into_iter().collect();
    Received {
        changes,
        answers,
        lost_step,
    }
}

/// The name of the client at `socket` for its submenu: the one it gave,
/// else its socket's folder's name, which is the client's own.
fn title_of(socket: &Path, client: &Client) -> String {
    client.title.clone().unwrap_or_else(|| {
        socket
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| client_menu::clean_text(&name.to_string_lossy(), client_menu::MAX_TITLE))
            .unwrap_or_default()
    })
}

/// The real path `path` as the client at `socket` names it, under the
/// folder of its own that holds it, to be given to it: only an absolute
/// path of plain names (no `..`, `.` or prefix, which the client would
/// read as another item), that it syncs and can be given so named
/// ([`sync::sendable`]).
fn name_for(socket: &Path, path: &Path) -> Option<PathBuf> {
    let plain = path.is_absolute()
        && path.components().all(|component| {
            matches!(
                component,
                std::path::Component::RootDir | std::path::Component::Normal(_)
            )
        });
    if !plain || owner_of(path).as_deref() != Some(socket) {
        return None;
    }
    named_by(socket, path).filter(|name| sync::sendable(name))
}

/// `paths`, real paths, as the client at `socket` names them
/// ([`name_for`]): `None` unless every one can be given to it, or there
/// are none.
pub(crate) fn named_all(socket: &Path, paths: &[PathBuf]) -> Option<Vec<PathBuf>> {
    if paths.is_empty() {
        return None;
    }
    paths.iter().map(|path| name_for(socket, path)).collect()
}

/// The name the client at `socket` gives its submenu, as [`ask_menu`]
/// tells it ([`MenuAsked::title`]), without asking anything: for a section
/// that stands for a client that cannot be asked now. Empty for a client
/// not known.
pub(crate) fn menu_title(socket: &Path) -> String {
    CLIENTS.with_borrow(|clients| {
        clients
            .get(socket)
            .map(|client| title_of(socket, client))
            .unwrap_or_default()
    })
}

/// Whether the client at `socket` is connected and answers menu
/// questions (DEV-018): protocol 1.1 or later of 1.x.
pub(crate) fn answers_menus(socket: &Path) -> bool {
    CLIENTS.with_borrow(|clients| {
        clients
            .get(socket)
            .is_some_and(|client| client.menus_known && matches!(client.link, Link::Connected(_)))
    })
}

/// Asks the client at `socket` for its menu for `paths` (DEV-018), real
/// paths it syncs, on an `OpenVFS` mount or in a plain folder, each named
/// as the client registered its folder, and hands its answer to `answer`
/// when it comes, or `None` should it have none (see [`MenuAnswer`]).
/// Returns at once with the client's name and its recent answer for the
/// same paths. Asks nothing, and returns `None`, when the client is not
/// connected, its protocol has no menu questions, it does not sync every
/// path, a path cannot be given to it, there are too many, or it has
/// [`MAX_UNANSWERED`] questions unanswered: a slow client is asked again
/// once it caught up.
pub(crate) fn ask_menu(
    socket: &Path,
    paths: &[PathBuf],
    answer: impl FnOnce(Option<ClientMenu>) + 'static,
) -> Option<MenuAsked> {
    if paths.len() > MAX_MENU_PATHS {
        return None;
    }
    let named = named_all(socket, paths)?;
    let borrowed: Vec<&Path> = named.iter().map(PathBuf::as_path).collect();
    let line = sync::command(client_menu::GET_MENU_ITEMS, &borrowed)?;
    let number = next_number();
    let asked = CLIENTS.with_borrow_mut(|clients| {
        let client = clients.get_mut(socket)?;
        let Link::Connected(connection) = &client.link else {
            return None;
        };
        if !client.menus_known || client.menus.waiting.len() >= MAX_UNANSWERED || !connection.send(line) {
            return None;
        }
        let recent = client
            .menus
            .last
            .as_ref()
            .filter(|(menu, at)| menu.paths == paths && at.elapsed() < MENU_KEPT)
            .map(|(menu, _)| menu.clone());
        client.menus.waiting.push_back(Question {
            number,
            paths: paths.to_vec(),
            answer: Some(Box::new(answer)),
        });
        Some(MenuAsked {
            title: title_of(socket, client),
            recent,
        })
    })?;
    let socket = socket.to_path_buf();
    glib::timeout_add_local_once(MENU_ANSWER_WAIT, move || answer_late(&socket, number));
    Some(asked)
}

/// Tells who asked menu question `number` of the client at `socket` that
/// it got no answer, if it is still waiting; the question stays in the
/// order.
fn answer_late(socket: &Path, number: u64) {
    let answer = CLIENTS.with_borrow_mut(|clients| {
        clients
            .get_mut(socket)?
            .menus
            .waiting
            .iter_mut()
            .find(|question| question.number == number)?
            .answer
            .take()
    });
    if let Some(answer) = answer {
        answer(None);
    }
}

/// Sends the item at `index` of `menu` back to the client that offered
/// it, for every path it offered it for, named as it names them
/// ([`send_to`]): only an item that can be chosen, with a command that
/// may be sent, while that client is connected and still syncs every
/// path. Returns whether it was sent.
pub(crate) fn send_offered(menu: &ClientMenu, index: usize) -> bool {
    let Some(item) = menu.items.get(index) else {
        return false;
    };
    if !item.enabled
        || !client_menu::is_sendable_command(&item.command)
        || named_all(&menu.socket, &menu.paths).is_none()
    {
        return false;
    }
    let sent = send_to(&menu.socket, &item.command, &menu.paths);
    sent.refused.is_empty() && sent.sent == menu.paths.len()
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
/// each path it syncs and can be given, as it names it ([`name_for`]);
/// the others are refused, and the rest still go.
pub(crate) fn send_to(socket: &Path, verb: &str, paths: &[PathBuf]) -> Sent {
    let mut sent = Sent::default();
    let mut given: Vec<&Path> = Vec::new();
    let mut named: Vec<PathBuf> = Vec::new();
    for path in paths {
        if let Some(name) = name_for(socket, path) {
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
    //! answers status, version, text and menu questions as told and
    //! records every command. It takes the app's connection again after
    //! the app left it, until it quits.

    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;
    use std::time::Duration;

    /// The paths of a question, parted by the record separator, to the
    /// lines a fake client answers with.
    pub(crate) type MenuLines = Box<dyn Fn(&[&str]) -> Vec<String> + Send>;

    /// How a fake client answers a menu question.
    #[derive(Default)]
    pub(crate) enum MenuReply {
        /// Not at all.
        #[default]
        Silent,
        /// With `ERROR:`, as a client that does not know the question.
        Error,
        /// With the `MENU_ITEM:` lines these give, between its `BEGIN` and
        /// `END`.
        Items(MenuLines),
    }

    /// How a fake client answers version, text and menu questions
    /// (DEV-018).
    #[derive(Default)]
    pub(crate) struct MenuScript {
        /// The protocol version it says it speaks, such as "1.1"; `None`
        /// says none.
        pub(crate) protocol: Option<&'static str>,
        /// The `STRING:` lines of its answer to `GET_STRINGS:`.
        pub(crate) strings: Vec<String>,
        /// Its answer to `GET_MENU_ITEMS:`.
        pub(crate) menu: MenuReply,
        /// How long it takes to answer a menu question.
        pub(crate) delay: Duration,
    }

    /// The answer to `question`: `lines` between its `BEGIN` and `END`.
    fn answer_block(question: &str, lines: &[String]) -> String {
        let mut text = format!("{question}:BEGIN\n");
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        text.push_str(question);
        text.push_str(":END\n");
        text
    }

    /// A fake client listening at `<runtime>/<name>/socket`.
    pub(crate) struct FakeClient {
        /// Every line the app sent.
        pub(crate) received: Arc<Mutex<Vec<String>>>,
        /// The connection, once the app made it, to push lines on.
        stream: Arc<Mutex<Option<UnixStream>>>,
        /// Whether it quit: it takes no connection again.
        quit: Arc<AtomicBool>,
        /// How many connections the app made to it.
        connections: Arc<Mutex<usize>>,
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
            Self::start_with_menu(runtime, name, roots, answer, MenuScript::default())
        }

        /// [`Self::start`], with a client that also answers version, text
        /// and menu questions as `script` says.
        pub(crate) fn start_with_menu(
            runtime: &Path,
            name: &str,
            roots: Vec<PathBuf>,
            answer: impl Fn(&str) -> Option<String> + Send + 'static,
            script: MenuScript,
        ) -> Self {
            let folder = runtime.join(name);
            std::fs::create_dir_all(&folder).expect("the client's folder");
            let socket = folder.join("socket");
            // A client started again binds its socket anew.
            let _ = std::fs::remove_file(&socket);
            let listener = UnixListener::bind(&socket).expect("a fake client");
            let received = Arc::new(Mutex::new(Vec::new()));
            let stream = Arc::new(Mutex::new(None));
            let quit = Arc::new(AtomicBool::new(false));
            let connections = Arc::new(Mutex::new(0));
            let (kept_received, kept_stream, kept_quit, kept_connections) = (
                Arc::clone(&received),
                Arc::clone(&stream),
                Arc::clone(&quit),
                Arc::clone(&connections),
            );
            let record = move |line: String| {
                kept_received
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(line);
            };
            thread::spawn(move || loop {
                let Ok((connection, _)) = listener.accept() else {
                    return;
                };
                if kept_quit.load(Ordering::SeqCst) {
                    return;
                }
                *kept_connections.lock().unwrap_or_else(PoisonError::into_inner) += 1;
                let mut writer = connection.try_clone().expect("a clone");
                for root in &roots {
                    let _ = writeln!(writer, "REGISTER_PATH:{}", root.display());
                }
                *kept_stream.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(connection.try_clone().expect("a clone"));
                for line in BufReader::new(connection).lines() {
                    let Ok(line) = line else { break };
                    if let Some(path) = line.strip_prefix("RETRIEVE_FILE_STATUS:") {
                        if let Some(status) = answer(path) {
                            let _ = writeln!(writer, "STATUS:{status}:{path}");
                        }
                    }
                    if line == "VERSION:" {
                        if let Some(protocol) = script.protocol {
                            let _ = writeln!(writer, "VERSION:9.9.9:{protocol}");
                        }
                    }
                    if line == "GET_STRINGS:" {
                        let text = answer_block("GET_STRINGS", &script.strings);
                        let _ = writer.write_all(text.as_bytes());
                    }
                    let Some(paths) = line.strip_prefix("GET_MENU_ITEMS:") else {
                        record(line);
                        continue;
                    };
                    let paths: Vec<String> = paths.split('\u{1e}').map(str::to_owned).collect();
                    // Recorded before the answer, which may wait.
                    record(line);
                    thread::sleep(script.delay);
                    let text = match &script.menu {
                        MenuReply::Silent => continue,
                        MenuReply::Error => {
                            "ERROR:Function command_GET_MENU_ITEMS(QString,SocketListener*) not found\n"
                                .to_owned()
                        }
                        MenuReply::Items(menu) => {
                            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
                            answer_block("GET_MENU_ITEMS", &menu(&paths))
                        }
                    };
                    let _ = writer.write_all(text.as_bytes());
                }
                if kept_quit.load(Ordering::SeqCst) {
                    return;
                }
            });
            Self {
                received,
                stream,
                quit,
                connections,
                socket,
            }
        }

        /// Sends each of `lines` from a thread of its own, `gap` apart, as
        /// a client that reports one status at a time.
        pub(crate) fn push_trickle(&self, lines: Vec<String>, gap: Duration) -> thread::JoinHandle<bool> {
            let stream = self
                .stream
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .and_then(|stream| stream.try_clone().ok());
            thread::spawn(move || {
                let Some(mut stream) = stream else {
                    return false;
                };
                lines.iter().all(|line| {
                    thread::sleep(gap);
                    writeln!(stream, "{line}").is_ok()
                })
            })
        }

        /// How many connections the app made to it.
        pub(crate) fn connections(&self) -> usize {
            *self.connections.lock().unwrap_or_else(PoisonError::into_inner)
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

        /// The menu questions the app sent so far (DEV-018).
        pub(crate) fn menu_questions(&self) -> Vec<String> {
            self.lines()
                .into_iter()
                .filter(|line| line.starts_with("GET_MENU_ITEMS:"))
                .collect()
        }

        /// The commands the app sent so far, without its questions and
        /// status requests.
        pub(crate) fn commands(&self) -> Vec<String> {
            self.lines()
                .into_iter()
                .filter(|line| {
                    !line.starts_with("GET_")
                        && !line.starts_with("RETRIEVE_FILE_STATUS:")
                        && !line.starts_with("VERSION:")
                })
                .collect()
        }

        /// Closes the connection, as a client that quits, and takes no
        /// other.
        pub(crate) fn quit(&self) {
            self.quit.store(true, Ordering::SeqCst);
            // Wakes its listener, which then stops.
            let _ = UnixStream::connect(&self.socket);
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
        assert!(is_gone(&missing));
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

    /// A fake client that speaks protocol 1.1, names itself `ExampleCloud`
    /// and answers menu questions with `menu`, and the folder it syncs,
    /// connected to.
    fn menu_client(runtime: &Path, menu: super::fake_client::MenuReply) -> (FakeClient, PathBuf) {
        use super::fake_client::MenuScript;
        let root = PathBuf::from("/home/demo/Cloud");
        let script = MenuScript {
            protocol: Some("1.1"),
            strings: vec!["STRING:CONTEXT_MENU_TITLE:Example\u{1b}\u{202E}Cloud".to_owned()],
            menu,
            delay: Duration::ZERO,
        };
        let client =
            FakeClient::start_with_menu(runtime, "ExampleCloud", vec![root.clone()], |_| None, script);
        // A client of the same name that quit is tried again after RETRY.
        wait_until("the client's menus", || {
            connect(std::slice::from_ref(&client.socket));
            CLIENTS.with_borrow(|clients| {
                clients.get(&client.socket).is_some_and(|client| {
                    client.menus_known && client.title.is_some() && !client.roots.is_empty()
                })
            })
        });
        (client, root)
    }

    /// Each answer, with the number of the question it answers.
    type Answers = std::rc::Rc<RefCell<Vec<(u8, Option<ClientMenu>)>>>;

    /// A callback that keeps its answer in `answers` as number `number`.
    fn keep(answers: &Answers, number: u8) -> impl FnOnce(Option<ClientMenu>) + 'static {
        let answers = std::rc::Rc::clone(answers);
        move |menu| answers.borrow_mut().push((number, menu))
    }

    /// The client's menu (DEV-018): asked only of a client whose protocol
    /// has it, its name comes with its texts, each question gets its own
    /// answer in the order asked, a hostile answer is cleaned and kept
    /// short, a recent answer for the same paths is known at once, a path
    /// the client would read as another is never sent, and only an offered
    /// item that can be chosen goes back, for every path it was offered
    /// for; a client that goes answers nothing.
    ///
    /// parity: DEV-018
    #[gtk::test]
    fn the_clients_menu_is_asked_for_and_answered_in_order() {
        use super::fake_client::MenuReply;

        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let (client, root) = menu_client(
            runtime.path(),
            MenuReply::Items(Box::new(|paths: &[&str]| {
                if paths.len() > 1 {
                    let mut lines = vec![format!("MENU_ITEM:SHARE::{}", "x".repeat(10_000))];
                    lines.extend((0..500).map(|index| format!("MENU_ITEM:ITEM_{index}::Item {index}")));
                    return lines;
                }
                vec![
                    "MENU_ITEM:LOCKED_FILE_OWNER:d:Locked\u{7} by Demo".to_owned(),
                    "MENU_ITEM:SHARE::Share options".to_owned(),
                    "MENU_ITEM:ASYNC_LIST_WIDGETS::Hook".to_owned(),
                ]
            })),
        );
        let (plans, photos) = (root.join("Plans.odt"), root.join("Photos"));
        assert!(client.lines().contains(&"VERSION:".to_owned()));
        assert!(client.lines().contains(&"GET_STRINGS:".to_owned()));

        let answers: Answers = std::rc::Rc::default();
        let one = ask_menu(&client.socket, std::slice::from_ref(&plans), keep(&answers, 1)).expect("asked");
        assert_eq!(one.title, "ExampleCloud");
        assert_eq!(one.recent, None);
        let two = [plans.clone(), photos.clone()];
        assert!(ask_menu(&client.socket, &two, keep(&answers, 2)).is_some());
        wait_until("both answers", || answers.borrow().len() == 2);
        let answers_now = answers.borrow().clone();
        assert_eq!(answers_now[0].0, 1, "answered in the order asked");
        let single = answers_now[0].1.clone().expect("a menu");
        assert_eq!(
            single
                .items
                .iter()
                .map(|item| (item.text.as_str(), item.enabled))
                .collect::<Vec<_>>(),
            [("Locked by Demo", false), ("Share options", true)]
        );
        let several = answers_now[1].1.clone().expect("a menu");
        assert_eq!(several.items.len(), client_menu::MAX_MENU_ITEMS);
        assert_eq!(several.items[0].text.chars().count(), client_menu::MAX_ITEM_TEXT);
        assert_eq!(
            ask_menu(&client.socket, &two, |_| {}).and_then(|asked| asked.recent),
            Some(several.clone()),
            "a recent answer for the same paths"
        );
        wait_until("the third answer", || !waits_for_menus(&client.socket));
        assert_eq!(
            ask_menu(&client.socket, std::slice::from_ref(&plans), |_| {}).and_then(|asked| asked.recent),
            None,
            "the last answer was for other paths"
        );
        let elsewhere = PathBuf::from("/home/demo/Elsewhere/a");
        let other = runtime.path().join("Other").join("socket");
        for (socket, paths) in [
            (&client.socket, vec![elsewhere.clone()]),
            (&client.socket, vec![plans.clone(), elsewhere]),
            (&other, vec![plans.clone()]),
            // The client would read these as "Plans" and "Café.txt".
            (&client.socket, vec![root.join("Plans ")]),
            (&client.socket, vec![plans.clone(), root.join("Cafe\u{301}.txt")]),
            (&client.socket, Vec::new()),
        ] {
            assert!(ask_menu(socket, &paths, |_| {}).is_none(), "{paths:?}");
        }

        assert!(!send_offered(&single, 0), "a grayed item");
        assert!(!send_offered(&single, 9), "no such item");
        assert!(send_offered(&single, 1));
        assert!(send_offered(&several, 3));
        let sent = format!("ITEM_2:{}\u{1e}{}", plans.display(), photos.display());
        wait_until("the commands", || client.lines().contains(&sent));
        let asked_or_sent: Vec<String> = client
            .lines()
            .into_iter()
            .filter(|line| !line.starts_with("VERSION:") && !line.starts_with("GET_STRINGS:"))
            .collect();
        assert_eq!(
            asked_or_sent,
            [
                format!("GET_MENU_ITEMS:{}", plans.display()),
                format!("GET_MENU_ITEMS:{}\u{1e}{}", plans.display(), photos.display()),
                format!("GET_MENU_ITEMS:{}\u{1e}{}", plans.display(), photos.display()),
                format!("GET_MENU_ITEMS:{}", plans.display()),
                format!("SHARE:{}", plans.display()),
                sent,
            ]
        );

        client.quit();
        wait_until("the client to be forgotten", || owner_of(&plans).is_none());
        assert!(!send_offered(&single, 1), "the client is gone");
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), |_| {}).is_none());
        use_runtime_dir_for_tests(None);
    }

    /// A client whose protocol is older than 1.1, or says none, is never
    /// asked for its menu, as Dolphin asks only 1.1 or later.
    ///
    /// parity: DEV-018
    #[gtk::test]
    fn an_older_client_is_never_asked_for_its_menu() {
        use super::fake_client::{MenuReply, MenuScript};

        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let root = PathBuf::from("/home/demo/Cloud");
        for (name, protocol) in [("Old", Some("1.0")), ("Next", Some("2.0")), ("Silent", None)] {
            let client = FakeClient::start_with_menu(
                runtime.path(),
                name,
                vec![root.clone()],
                |_| None,
                MenuScript {
                    protocol,
                    strings: vec![format!("STRING:CONTEXT_MENU_TITLE:{name}")],
                    menu: MenuReply::Items(Box::new(|_: &[&str]| vec!["MENU_ITEM:SHARE::Share".to_owned()])),
                    ..MenuScript::default()
                },
            );
            connect(std::slice::from_ref(&client.socket));
            // Its texts come after its answer to VERSION:, if it gave one.
            wait_until("its texts", || {
                CLIENTS.with_borrow(|clients| {
                    clients
                        .get(&client.socket)
                        .is_some_and(|client| client.title.is_some())
                })
            });
            wait_until("the folder", || owner_of(&root.join("a")).is_some());
            assert!(
                ask_menu(&client.socket, &[root.join("a")], |_| {}).is_none(),
                "{name}"
            );
            assert!(client
                .lines()
                .iter()
                .all(|line| !line.starts_with("GET_MENU_ITEMS:")));
            client.quit();
            wait_until("the client to be forgotten", || {
                owner_of(&root.join("a")).is_none()
            });
        }
        use_runtime_dir_for_tests(None);
    }

    /// A question the client does not know (`ERROR:` naming it) is
    /// answered with no menu, and an `ERROR:` about another command answers
    /// nothing; one not answered in time tells its asker so and keeps its
    /// place, so its late answer goes to no one else; a client with
    /// [`MAX_UNANSWERED`] questions waiting is asked nothing more, and not
    /// connected to again, until it caught up.
    ///
    /// parity: DEV-018
    #[gtk::test]
    fn an_unknown_or_unanswered_question_expires() {
        use super::fake_client::MenuReply;

        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let (client, root) = menu_client(runtime.path(), MenuReply::Error);
        let plans = root.join("Plans.odt");
        let answers: Answers = std::rc::Rc::default();
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), keep(&answers, 1)).is_some());
        wait_until("the error", || answers.borrow().len() == 1);
        assert_eq!(answers.borrow()[0], (1, None));
        assert!(!waits_for_menus(&client.socket), "no question kept");
        client.quit();
        wait_until("the client to be forgotten", || owner_of(&plans).is_none());

        // A client that never answers.
        let (client, _) = menu_client(runtime.path(), MenuReply::Silent);
        answers.borrow_mut().clear();
        let started = Instant::now();
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), keep(&answers, 1)).is_some());
        wait_until("no answer in time", || answers.borrow().len() == 1);
        assert!(started.elapsed() >= MENU_ANSWER_WAIT);
        assert_eq!(answers.borrow()[0], (1, None));
        assert_eq!(waiting_of(&client.socket), 1, "kept in the order");
        assert!(!waits_for_menus(&client.socket), "no menu waits for it");
        // Its late answer goes to no one; the next one to the next question,
        // and an error about another command to none.
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), keep(&answers, 2)).is_some());
        assert!(client.push("ERROR:Function command_MAKE_ONLINE_ONLY(QString,SocketListener*) not found"));
        assert!(client.push("GET_MENU_ITEMS:BEGIN\nMENU_ITEM:LATE::Late\nGET_MENU_ITEMS:END"));
        assert!(client.push("GET_MENU_ITEMS:BEGIN\nMENU_ITEM:SHARE::Share\nGET_MENU_ITEMS:END"));
        wait_until("the second answer", || answers.borrow().len() == 2);
        let second = answers.borrow()[1].clone();
        assert_eq!(second.0, 2);
        assert_eq!(
            second
                .1
                .expect("a menu")
                .items
                .iter()
                .map(|item| item.command.as_str())
                .collect::<Vec<_>>(),
            ["SHARE"]
        );

        // Four questions unanswered: the client is asked nothing more, and
        // kept, until it answers them.
        answers.borrow_mut().clear();
        for number in 1..=4 {
            assert!(ask_menu(
                &client.socket,
                std::slice::from_ref(&plans),
                keep(&answers, number)
            )
            .is_some());
        }
        assert!(
            ask_menu(&client.socket, std::slice::from_ref(&plans), |_| {}).is_none(),
            "too many"
        );
        wait_until("every question told", || answers.borrow().len() == 4);
        assert!(answers.borrow().iter().all(|(_, menu)| menu.is_none()));
        assert!(
            ask_menu(&client.socket, std::slice::from_ref(&plans), |_| {}).is_none(),
            "still behind"
        );
        crate::test_support::harness::wait_for(RETRY * 2);
        assert_eq!(client.connections(), 1, "a slow client is not left");
        assert!(owner_of(&plans).is_some());
        let caught_up = "GET_MENU_ITEMS:BEGIN\nGET_MENU_ITEMS:END\n".repeat(4);
        assert!(client.push(caught_up.trim_end()));
        wait_until("the client to catch up", || waiting_of(&client.socket) == 0);
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), |_| {}).is_some());
        client.quit();
        use_runtime_dir_for_tests(None);
    }

    /// An answer out of step, a `BEGIN` within an answer or an answer no
    /// one asked for, leaves the answers unmatched: every question waiting
    /// gets no menu, and the client is left as one that went, to be tried
    /// again only after [`RETRY`], so a client that is always out of step
    /// is not connected to over and over.
    ///
    /// parity: DEV-018
    #[gtk::test]
    fn an_answer_out_of_step_answers_nothing_and_reconnects() {
        use super::fake_client::MenuReply;

        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let (client, root) = menu_client(runtime.path(), MenuReply::Silent);
        let plans = root.join("Plans.odt");
        let answers: Answers = std::rc::Rc::default();
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), keep(&answers, 1)).is_some());
        assert!(ask_menu(&client.socket, std::slice::from_ref(&plans), keep(&answers, 2)).is_some());
        assert!(client
            .push("GET_MENU_ITEMS:BEGIN\nMENU_ITEM:SHARE::Share\nGET_MENU_ITEMS:BEGIN\nGET_MENU_ITEMS:END"));
        wait_until("both questions told", || answers.borrow().len() == 2);
        assert!(answers.borrow().iter().all(|(_, menu)| menu.is_none()));
        let left_at = Instant::now();
        assert!(is_gone(&client.socket));
        connect(std::slice::from_ref(&client.socket));
        crate::test_support::harness::wait_for(Duration::from_millis(50));
        assert_eq!(client.connections(), 1, "not at once");
        let again = || {
            wait_until("the client again", || {
                connect(std::slice::from_ref(&client.socket));
                CLIENTS.with_borrow(|clients| {
                    clients
                        .get(&client.socket)
                        .is_some_and(|client| client.menus_known)
                })
            });
        };
        again();
        assert!(left_at.elapsed() >= RETRY / 2, "{:?}", left_at.elapsed());
        assert_eq!(client.connections(), 2);

        // An answer no one asked for.
        assert!(client.push("GET_MENU_ITEMS:BEGIN\nMENU_ITEM:DELETE_ITEM::Delete\nGET_MENU_ITEMS:END"));
        wait_until("the client to be left", || is_gone(&client.socket));
        again();
        assert_eq!(client.connections(), 3);
        assert!(CLIENTS.with_borrow(|clients| clients
            .get(&client.socket)
            .is_some_and(|client| client.menus.last.is_none())));
        client.quit();
        use_runtime_dir_for_tests(None);
    }

    /// Whether the client at `socket` is known and was left.
    fn is_gone(socket: &Path) -> bool {
        CLIENTS.with_borrow(|clients| {
            matches!(
                clients.get(socket).map(|client| &client.link),
                Some(Link::Gone(_))
            )
        })
    }

    /// How many menu questions the client at `socket` has not answered.
    fn waiting_of(socket: &Path) -> usize {
        CLIENTS.with_borrow(|clients| clients.get(socket).map_or(0, |client| client.menus.waiting.len()))
    }

    /// A question answered too late keeps its place in the order, but no
    /// longer keeps the client's messages from gathering: a client that
    /// reports a status a millisecond is still shown a few times a second,
    /// not once per status.
    ///
    /// parity: DEV-018
    #[gtk::test]
    fn an_expired_question_lets_a_clients_messages_gather() {
        use super::fake_client::MenuReply;
        const LINES: usize = 500;

        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let (client, root) = menu_client(runtime.path(), MenuReply::Silent);
        let answers: Answers = std::rc::Rc::default();
        assert!(ask_menu(&client.socket, &[root.join("Plans.odt")], keep(&answers, 1)).is_some());
        assert!(waits_for_menus(&client.socket));
        wait_until("no answer in time", || answers.borrow().len() == 1);
        assert_eq!(waiting_of(&client.socket), 1);

        let bursts = std::rc::Rc::new(Cell::new(0_usize));
        let counted = std::rc::Rc::clone(&bursts);
        subscribe(move |changes| {
            if !changes.statuses.is_empty() {
                counted.set(counted.get() + 1);
            }
            true
        });
        let lines: Vec<String> = (0..LINES)
            .map(|index| format!("STATUS:OK:/home/demo/Cloud/File {index}.txt"))
            .collect();
        let started = Instant::now();
        let pushing = client.push_trickle(lines, Duration::from_millis(1));
        let last = PathBuf::from(format!("/home/demo/Cloud/File {}.txt", LINES - 1));
        wait_until("every status", || reported_by(&client.socket, &last).is_some());
        assert!(pushing.join().expect("pushed"));
        let took = started.elapsed();
        // One burst a GATHER at most, and a few more for the timing.
        let most = usize::try_from(took.as_millis() / GATHER.as_millis()).unwrap_or(usize::MAX) + 5;
        assert!(bursts.get() <= most, "{} bursts in {took:?}", bursts.get());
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
            family.iter().all(|socket| is_gone(socket))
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

    /// A path is given to a client only as plain names under a folder it
    /// registered: one that climbs out with `..` is refused though it
    /// starts with the folder's name, as is one in a folder whose name
    /// only begins with it; `send_to` refuses both and sends the rest.
    ///
    /// parity: DEV-017
    #[gtk::test]
    fn only_plain_paths_under_a_clients_folder_are_named_for_it() {
        let runtime = tempfile::tempdir().expect("a runtime folder");
        use_runtime_dir_for_tests(Some(runtime.path()));
        let docs = PathBuf::from("/a/Docs");
        let client = FakeClient::start(runtime.path(), "ExampleCloud", vec![docs.clone()], |_| None);
        connect(std::slice::from_ref(&client.socket));
        let inside = docs.join("x");
        wait_until("the folder to be known", || owner_of(&inside).is_some());

        assert_eq!(name_for(&client.socket, &inside), Some(inside.clone()));
        let climbing = PathBuf::from("/a/Docs/../etc");
        let collision = PathBuf::from("/a/Docs2/x");
        assert_eq!(name_for(&client.socket, &climbing), None, "a parent");
        assert_eq!(name_for(&client.socket, &collision), None, "another folder");
        assert_eq!(name_for(&client.socket, Path::new("a/Docs/x")), None, "relative");
        assert_eq!(
            named_all(&client.socket, &[inside.clone(), climbing.clone()]),
            None
        );

        let sent = send_to(
            &client.socket,
            "SHARE",
            &[inside.clone(), climbing.clone(), collision.clone()],
        );
        assert_eq!(sent.sent, 1);
        assert_eq!(sent.refused, [climbing, collision]);
        wait_until("the command for the plain path", || {
            client.lines().contains(&"SHARE:/a/Docs/x".to_owned())
        });
        assert!(
            client
                .lines()
                .iter()
                .all(|line| !line.contains("..") && !line.contains("Docs2")),
            "{:?}",
            client.lines()
        );
        client.quit();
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
