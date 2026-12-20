// SPDX-License-Identifier: AGPL-3.0-only
//! A scripted HTTP/1.1 server on 127.0.0.1, inside the test, for the
//! folder icons downloaded from the web: it serves fixtures by path and
//! records every path asked for, so a test can tell that something was
//! never fetched. Nothing reaches the internet.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// What the server answers at a path.
#[derive(Clone)]
pub(crate) enum Served {
    /// A file: its media type and bytes.
    File { media_type: &'static str, body: Vec<u8> },
    /// Nothing at all, until the client hangs up.
    Silence,
}

/// The server; it runs until the test program ends.
pub(crate) struct WebServer {
    origin: String,
    files: Arc<Mutex<HashMap<String, Served>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl WebServer {
    /// A server with no files: every path answers 404.
    pub(crate) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
        let origin = format!("http://{}", listener.local_addr().expect("its address"));
        let files: Arc<Mutex<HashMap<String, Served>>> = Arc::default();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let (serving, log) = (Arc::clone(&files), Arc::clone(&asked));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (files, log) = (Arc::clone(&serving), Arc::clone(&log));
                thread::spawn(move || serve(stream, &files, &log));
            }
        });
        Self { origin, files, asked }
    }

    /// Serves `body` as `media_type` at `path`.
    pub(crate) fn serve(&self, path: &str, media_type: &'static str, body: impl Into<Vec<u8>>) {
        self.files.lock().expect("the files").insert(
            path.to_owned(),
            Served::File {
                media_type,
                body: body.into(),
            },
        );
    }

    /// Answers nothing at `path`, until the client hangs up.
    pub(crate) fn stay_silent(&self, path: &str) {
        self.files
            .lock()
            .expect("the files")
            .insert(path.to_owned(), Served::Silence);
    }

    /// The address of `path` here.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// Every path asked for, in order.
    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("the log").clone()
    }
}

fn serve(stream: TcpStream, files: &Mutex<HashMap<String, Served>>, log: &Mutex<Vec<String>>) {
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reading);
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
            break;
        }
    }
    let path = request.split_whitespace().nth(1).unwrap_or_default().to_owned();
    log.lock().expect("the log").push(path.clone());
    let served = files.lock().expect("the files").get(&path).cloned();
    let mut stream = stream;
    let _ = match served {
        Some(Served::File { media_type, body }) => write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: {media_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .and_then(|()| stream.write_all(&body)),
        Some(Served::Silence) => {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
            let _ = stream.read(&mut [0_u8; 1]);
            Ok(())
        }
        None => write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    };
}
