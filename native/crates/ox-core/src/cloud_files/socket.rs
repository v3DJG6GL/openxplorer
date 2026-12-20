// SPDX-License-Identifier: AGPL-3.0-only
//! A connection to a cloud client's local socket ([`super::sync`]), on
//! threads of its own: one reads the client's lines and hands each
//! message to the caller, one writes the caller's commands, so neither
//! ever waits on the caller's thread.
//!
//! Only a socket the user owns is connected to. A line longer than
//! [`MAX_LINE`] is dropped whole; the connection ends when the client
//! closes it, a read fails, or the [`Connection`] is dropped.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::sync::Message;

/// The longest line read; a longer one is dropped.
pub const MAX_LINE: usize = 64 * 1024;

/// How long a write may wait for a client that reads nothing.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// How long connecting may wait for a client that accepts nothing.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// The pause between tries while a client's queue of connections is full.
const CONNECT_PAUSE: Duration = Duration::from_millis(50);

/// A connection to a client's socket. Dropping it closes the connection.
#[derive(Debug)]
pub struct Connection {
    commands: mpsc::Sender<String>,
    stream: UnixStream,
}

impl Connection {
    /// Connects to the socket at `path`, if the user owns it, and hands
    /// every message the client sends to `on_message` on the reading
    /// thread, then `None` once the connection ended. Blocks while it
    /// connects, at most [`CONNECT_TIMEOUT`].
    ///
    /// # Errors
    ///
    /// When `path` is not a socket the user owns, or the connection fails
    /// or times out.
    pub fn open(
        path: &Path,
        mut on_message: impl FnMut(Option<Message>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.file_type().is_socket() || metadata.uid() != rustix::process::getuid().as_raw() {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        let stream = connect(path, CONNECT_TIMEOUT)?;
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let reader = stream.try_clone()?;
        let mut writer = stream.try_clone()?;
        let (commands, queue) = mpsc::channel::<String>();
        thread::Builder::new()
            .name("ox-cloud-read".into())
            .spawn(move || {
                read_lines(reader, |line| on_message(Some(Message::parse(&line))));
                on_message(None);
            })?;
        thread::Builder::new()
            .name("ox-cloud-write".into())
            .spawn(move || {
                for command in queue {
                    if writer.write_all(command.as_bytes()).is_err() {
                        break;
                    }
                }
                let _ = writer.shutdown(std::net::Shutdown::Both);
            })?;
        Ok(Self { commands, stream })
    }

    /// Sends `command`, a line with its line end ([`super::sync::command`]);
    /// false once the connection ended.
    pub fn send(&self, command: String) -> bool {
        self.commands.send(command).is_ok()
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // Ends the reading thread; the writing one ends with its queue.
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// Connects to the socket at `path`, waiting at most `timeout` for a
/// client whose queue of connections is full (a blocking connect would
/// wait for as long as the client accepts nothing).
///
/// # Errors
///
/// When the connection fails, or `TimedOut` after `timeout`.
fn connect(path: &Path, timeout: Duration) -> std::io::Result<UnixStream> {
    use rustix::io::Errno;
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
    let address = SocketAddrUnix::new(path)?;
    let deadline = Instant::now() + timeout;
    loop {
        let socket = rustix::net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
            None,
        )?;
        match rustix::net::connect(&socket, &address) {
            Ok(()) => {
                rustix::io::ioctl_fionbio(&socket, false)?;
                return Ok(UnixStream::from(socket));
            }
            Err(Errno::AGAIN | Errno::INTR) if Instant::now() < deadline => thread::sleep(CONNECT_PAUSE),
            Err(Errno::AGAIN) => return Err(std::io::ErrorKind::TimedOut.into()),
            Err(error) => return Err(error.into()),
        }
    }
}

/// Reads `stream` line by line, handing each UTF-8 line of at most
/// [`MAX_LINE`] bytes to `on_line`, until it ends or fails.
fn read_lines(stream: impl Read, mut on_line: impl FnMut(String)) {
    let mut reader = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        line.clear();
        let limit = u64::try_from(MAX_LINE + 1).unwrap_or(u64::MAX);
        match (&mut reader).take(limit).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.last() != Some(&b'\n') {
            if line.len() <= MAX_LINE {
                // The stream ended inside the line.
                return;
            }
            // Too long: drop the rest of it.
            loop {
                let available = match reader.fill_buf() {
                    Ok([]) | Err(_) => return,
                    Ok(available) => available,
                };
                let (used, ended) = match available.iter().position(|byte| *byte == b'\n') {
                    Some(end) => (end + 1, true),
                    None => (available.len(), false),
                };
                reader.consume(used);
                if ended {
                    break;
                }
            }
            continue;
        }
        if let Ok(text) = String::from_utf8(std::mem::take(&mut line)) {
            on_line(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;

    use super::*;

    /// A client that accepts nothing, its queue of connections full, is
    /// given up after the timeout rather than waited for; one that
    /// accepts is connected to.
    ///
    /// parity: DEV-017
    #[test]
    fn connecting_to_a_client_that_accepts_nothing_times_out() {
        use rustix::net::{AddressFamily, SocketAddrUnix, SocketType};
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("socket");
        let listener = rustix::net::socket(AddressFamily::UNIX, SocketType::STREAM, None).expect("a socket");
        rustix::net::bind(&listener, &SocketAddrUnix::new(&path).expect("an address")).expect("bound");
        rustix::net::listen(&listener, 0).expect("listening");
        // The first connection fills a queue of none waiting.
        let _first = connect(&path, Duration::from_secs(1)).expect("queued");
        let started = Instant::now();
        let error = connect(&path, Duration::from_millis(200)).expect_err("the queue is full");
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );

        let accepting = UnixListener::bind(folder.path().join("other")).expect("bound");
        let stream = connect(&folder.path().join("other"), Duration::from_secs(1)).expect("connected");
        assert!(accepting.accept().is_ok());
        drop(stream);
    }

    /// Lines are read whole, a line too long or not UTF-8 is dropped,
    /// and an unfinished last line is not read.
    ///
    /// parity: DEV-017
    #[test]
    fn lines_are_read_whole_and_long_ones_dropped() {
        let mut text = b"REGISTER_PATH:/home/demo/Cloud\n".to_vec();
        text.extend(std::iter::repeat_n(b'x', MAX_LINE + 10));
        text.extend_from_slice(b"\nSTATUS:OK:/home/demo/Cloud/a\n\xff\xfe\nUPDATE_VIEW:/home/demo/Cl");
        let mut lines = Vec::new();
        read_lines(&text[..], |line| lines.push(line));
        assert_eq!(
            lines,
            [
                "REGISTER_PATH:/home/demo/Cloud\n",
                "STATUS:OK:/home/demo/Cloud/a\n"
            ]
        );
    }

    /// A connection hands over the client's messages and sends commands;
    /// it ends with `None` when the client closes it, and a path that is
    /// not a socket is refused.
    ///
    /// parity: DEV-017
    #[test]
    fn a_connection_reads_messages_and_sends_commands() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("socket");
        let listener = UnixListener::bind(&path).expect("a fake client");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a connection");
            stream
                .write_all(b"REGISTER_PATH:/home/demo/Cloud\nSTATUS:SYNC:/home/demo/Cloud/a.txt\n")
                .expect("written");
            let mut reader = BufReader::new(stream.try_clone().expect("a clone"));
            let mut line = String::new();
            reader.read_line(&mut line).expect("a command");
            line
        });
        let (sender, received) = mpsc::channel();
        let connection = Connection::open(&path, move |message| {
            let _ = sender.send(message);
        })
        .expect("connected");
        let next = || received.recv_timeout(Duration::from_secs(5)).expect("a message");
        assert_eq!(
            next(),
            Some(Message::RegisterPath(PathBuf::from("/home/demo/Cloud")))
        );
        assert!(matches!(next(), Some(Message::Status(_, _))));
        assert!(connection.send("MAKE_ONLINE_ONLY:/home/demo/Cloud/a.txt\n".into()));
        assert_eq!(
            server.join().expect("the fake client"),
            "MAKE_ONLINE_ONLY:/home/demo/Cloud/a.txt\n"
        );
        assert_eq!(next(), None, "the client closed the connection");

        let file = folder.path().join("not-a-socket");
        std::fs::write(&file, b"").expect("a file");
        assert!(Connection::open(&file, |_| {}).is_err());
        assert!(Connection::open(&folder.path().join("missing"), |_| {}).is_err());
    }
}
