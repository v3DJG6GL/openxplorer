// SPDX-License-Identifier: AGPL-3.0-only
//! A scripted HTTP/1.1 server on 127.0.0.1 for the tests of web icons,
//! here and in the app: it answers each path as the test says and records
//! every request, so a test can tell that something was never fetched.
//! Nothing reaches the internet. Built only for tests, with the
//! `plain-http-for-tests` feature that the app's tests turn on.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// What the scripted server answers to a path.
#[derive(Clone)]
pub enum Answer {
    /// 200 with this media type and body.
    Body(&'static str, Vec<u8>),
    /// A redirect to this location.
    Redirect(u32, String),
    /// This status, with an empty body.
    Status(u32),
    /// A body that never ends, without a length.
    Endless,
    /// A body that declares this length, of which only a little is sent.
    Declared(u64),
    /// Nothing, until the client gives up.
    Silence,
}

/// One request as the server received it.
#[derive(Debug, Clone)]
pub struct Received {
    /// The path asked for.
    pub path: String,
    /// The header lines, in lower case.
    pub headers: Vec<String>,
}

/// The answers given at a path with [`Server::answer_at`].
type Answers = Mutex<HashMap<String, Answer>>;

/// A scripted HTTP/1.1 server on 127.0.0.1 that records every request.
/// It runs until the test program ends.
pub struct Server {
    origin: String,
    received: Arc<Mutex<Vec<Received>>>,
    answers: Arc<Answers>,
}

impl Server {
    /// Starts a server on 127.0.0.1 whose answer to a path is
    /// `answer(path)`, unless [`Server::answer_at`] gave it another.
    ///
    /// # Panics
    ///
    /// When no local port can be had.
    pub fn start(answer: impl Fn(&str) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
        let origin = format!("http://{}", listener.local_addr().expect("its address"));
        let received = Arc::new(Mutex::new(Vec::new()));
        let answers: Arc<Answers> = Arc::default();
        let answer = Arc::new(answer);
        let (log, given) = (Arc::clone(&received), Arc::clone(&answers));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (answer, log, given) = (Arc::clone(&answer), Arc::clone(&log), Arc::clone(&given));
                thread::spawn(move || serve(stream, &*answer, &given, &log));
            }
        });
        Self {
            origin,
            received,
            answers,
        }
    }

    /// Answers `answer` at `path` from now on, for a test that needs the
    /// server's address to write what it serves.
    ///
    /// # Panics
    ///
    /// When a thread serving a request panicked.
    pub fn answer_at(&self, path: &str, answer: Answer) {
        self.answers.lock().unwrap().insert(path.to_owned(), answer);
    }

    /// The address of `path` on this server.
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// The port it listens on.
    ///
    /// # Panics
    ///
    /// Never: the origin ends in its port.
    pub fn port(&self) -> u16 {
        self.origin.rsplit(':').next().unwrap().parse().unwrap()
    }

    /// The paths requested, in order.
    ///
    /// # Panics
    ///
    /// When a thread serving a request panicked.
    pub fn paths(&self) -> Vec<String> {
        self.requests().into_iter().map(|request| request.path).collect()
    }

    /// The requests received, in order.
    ///
    /// # Panics
    ///
    /// When a thread serving a request panicked.
    pub fn requests(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }
}

/// Answers the one request on `stream`.
fn serve(stream: TcpStream, answer: &dyn Fn(&str) -> Answer, given: &Answers, log: &Mutex<Vec<Received>>) {
    let mut reader = BufReader::new(stream.try_clone().expect("a second handle"));
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
        headers.push(line.trim().to_ascii_lowercase());
    }
    log.lock().unwrap().push(Received {
        path: path.clone(),
        headers,
    });
    let given = given.lock().unwrap().get(&path).cloned();
    let mut stream = stream;
    let _ = match given.unwrap_or_else(|| answer(&path)) {
        Answer::Body(media, body) => write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .and_then(|()| stream.write_all(&body)),
        Answer::Redirect(status, location) => write!(
            stream,
            "HTTP/1.1 {status} Moved\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        Answer::Status(status) => write!(
            stream,
            "HTTP/1.1 {status} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
        Answer::Endless => {
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nConnection: close\r\n\r\n"
            );
            let chunk = vec![0x42_u8; 64 * 1024];
            // Until the client hangs up, or far past any limit.
            for _ in 0..1024 {
                if stream.write_all(&chunk).is_err() {
                    break;
                }
            }
            Ok(())
        }
        Answer::Declared(length) => write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {length}\r\nConnection: close\r\n\r\nshort"
        ),
        Answer::Silence => {
            let mut buffer = [0_u8; 1];
            let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
            let _ = stream.read(&mut buffer);
            Ok(())
        }
    };
}
