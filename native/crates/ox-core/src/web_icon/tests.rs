// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the web icon fetch against scripted HTTP servers on
//! 127.0.0.1, inside the test. Nothing reaches the internet, and no name
//! is looked up.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use super::*;

/// What the scripted server answers to a path.
#[derive(Clone)]
enum Answer {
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
struct Received {
    path: String,
    /// The header lines, in lower case.
    headers: Vec<String>,
}

/// A scripted HTTP/1.1 server on 127.0.0.1 that records every request.
struct Server {
    origin: String,
    received: Arc<Mutex<Vec<Received>>>,
}

impl Server {
    /// Starts a server on 127.0.0.1 whose answer to a path is
    /// `answer(path)`.
    fn start(answer: impl Fn(&str) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
        Self::serving(listener, answer)
    }

    /// Starts a server on `listener`.
    fn serving(listener: TcpListener, answer: impl Fn(&str) -> Answer + Send + Sync + 'static) -> Self {
        let origin = format!("http://{}", listener.local_addr().expect("its address"));
        let received = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(answer);
        let log = Arc::clone(&received);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let answer = Arc::clone(&answer);
                let log = Arc::clone(&log);
                thread::spawn(move || serve(stream, &*answer, &log));
            }
        });
        Self { origin, received }
    }

    /// The address of `path` on this server.
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin)
    }

    /// The port it listens on.
    fn port(&self) -> u16 {
        self.origin.rsplit(':').next().unwrap().parse().unwrap()
    }

    /// The paths requested, in order.
    fn paths(&self) -> Vec<String> {
        self.received
            .lock()
            .unwrap()
            .iter()
            .map(|request| request.path.clone())
            .collect()
    }

    fn requests(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }
}

/// Answers the one request on `stream`.
fn serve(stream: TcpStream, answer: &dyn Fn(&str) -> Answer, log: &Mutex<Vec<Received>>) {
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
    let mut stream = stream;
    let _ = match answer(&path) {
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

/// A small stand-in for a PNG: its signature and a name.
fn png(name: &str) -> Vec<u8> {
    let mut bytes = PNG_SIGNATURE.to_vec();
    bytes.extend_from_slice(name.as_bytes());
    bytes
}

/// A stand-in decoder: a picture is anything that starts as a PNG or an
/// SVG; it answers the bytes after the PNG signature, or the SVG.
fn decode(bytes: Vec<u8>, _: &gio::Cancellable) -> Result<String, WebIconError> {
    let is_png = bytes.starts_with(PNG_SIGNATURE);
    if !is_png && !bytes.starts_with(b"<svg") {
        return Err(WebIconError::NotAnImage);
    }
    let skipped = if is_png { PNG_SIGNATURE.len() } else { 0 };
    String::from_utf8(bytes.into_iter().skip(skipped).collect()).map_err(|_| WebIconError::NotAnImage)
}

/// A client with the standard limits that contacts the plain-HTTP
/// servers of the tests.
fn client() -> WebIconClient {
    WebIconClient::new().allowing_plain_http()
}

fn download(client: &WebIconClient, url: &str) -> Result<String, WebIconError> {
    client.download_icon(url, &gio::Cancellable::new(), decode)
}

fn page(head: &str) -> Answer {
    Answer::Body(
        "text/html; charset=utf-8",
        format!("<!DOCTYPE html><html><head>{head}</head><body><p>Fictional shop</p></body></html>")
            .into_bytes(),
    )
}

/// A picture's address downloads the picture, and the request says
/// nothing about the user: the app's name alone as its agent, no
/// cookie, credentials, referrer or language.
#[test]
fn a_picture_address_downloads_the_picture_and_says_nothing_of_the_user() {
    let server = Server::start(|path| match path {
        "/icons/garden.png" => Answer::Body("image/png", png("garden")),
        _ => Answer::Status(404),
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/icons/garden.png")),
        Ok("garden".to_owned())
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let headers = &requests[0].headers;
    assert!(
        headers.contains(&"user-agent: openxplorer".to_owned()),
        "{headers:?}"
    );
    for private in [
        "cookie:",
        "authorization:",
        "referer:",
        "accept-language:",
        "proxy-authorization:",
    ] {
        assert!(
            !headers.iter().any(|header| header.starts_with(private)),
            "{private} sent: {headers:?}"
        );
    }
}

/// The session has no cookie jar and no authentication manager, so it
/// can neither keep nor send a cookie or a password.
#[test]
fn the_session_keeps_no_cookies_and_offers_no_credentials() {
    let session = WebIconClient::new().session(&gio::ProxyResolver::default(), None);
    assert!(!session.has_feature(soup::CookieJar::static_type()));
    assert!(!session.has_feature(soup::AuthManager::static_type()));
    assert!(!session.accepts_language_auto());
    assert_eq!(session.accept_language(), None);
}

/// A site's page names its icons; the vector icon is taken first, and
/// relative addresses are resolved against the page.
#[test]
fn a_site_address_takes_the_best_icon_its_page_names() {
    let server = Server::start(|path| match path {
        "/shop/" => page(
            "<link rel=\"icon\" href=\"small.png\" sizes=\"16x16\">\
             <link rel=\"apple-touch-icon\" href=\"/touch.png\">\
             <link rel=\"icon\" type=\"image/svg+xml\" href=\"logo.svg\">",
        ),
        "/shop/logo.svg" => Answer::Body("image/svg+xml", b"<svg>logo</svg>".to_vec()),
        "/touch.png" => Answer::Body("image/png", png("touch")),
        "/shop/small.png" => Answer::Body("image/png", png("small")),
        _ => Answer::Status(404),
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/shop/")),
        Ok("<svg>logo</svg>".to_owned())
    );
    assert_eq!(server.paths(), ["/shop/", "/shop/logo.svg"]);
}

/// An icon that cannot be fetched or drawn is passed over for the next
/// best, an absolute address included.
#[test]
fn an_icon_that_fails_is_passed_over_for_the_next() {
    let server = Server::start(|path| match path {
        "/" => Answer::Body("text/html", Vec::new()),
        _ => Answer::Status(404),
    });
    let absolute = server.url("/assets/touch.png");
    let server_two = Server::start(move |path| match path {
        "/" => page(&format!(
            "<link rel=icon href=/broken.svg><link rel='apple-touch-icon' href='{absolute}'>"
        )),
        "/broken.svg" => Answer::Body("image/svg+xml", b"not a picture".to_vec()),
        _ => Answer::Status(404),
    });
    let client = client();
    // The touch icon lives on the first server, which answers 404 for it:
    // then /favicon.ico of the page's own site, which is missing too.
    assert_eq!(
        download(&client, &server_two.url("/")),
        Err(WebIconError::NoIconFound)
    );
    assert_eq!(server_two.paths(), ["/", "/broken.svg", "/favicon.ico"]);
    assert_eq!(server.paths(), ["/assets/touch.png"]);
}

/// A page that names no icon falls back to the site's `/favicon.ico`.
#[test]
fn a_page_without_icons_falls_back_to_the_favicon() {
    let server = Server::start(|path| match path {
        "/about/team.html" => page("<title>Fictional team</title><link rel=\"stylesheet\" href=\"a.css\">"),
        "/favicon.ico" => Answer::Body("image/vnd.microsoft.icon", png("favicon")),
        _ => Answer::Status(404),
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/about/team.html")),
        Ok("favicon".to_owned())
    );
    assert_eq!(server.paths(), ["/about/team.html", "/favicon.ico"]);
}

/// A redirect is followed to the picture.
#[test]
fn a_redirect_is_followed() {
    let server = Server::start(|path| match path {
        "/old/icon.png" => Answer::Redirect(301, "/new/icon.png".to_owned()),
        "/new/icon.png" => Answer::Redirect(307, "../final/icon.png".to_owned()),
        "/final/icon.png" => Answer::Body("image/png", png("moved")),
        _ => Answer::Status(404),
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/old/icon.png")),
        Ok("moved".to_owned())
    );
    assert_eq!(
        server.paths(),
        ["/old/icon.png", "/new/icon.png", "/final/icon.png"]
    );
}

/// A redirect to a `file:` or `data:` address is refused, and nothing is
/// read there.
#[test]
fn a_redirect_to_a_file_is_refused() {
    let server = Server::start(|path| match path {
        "/file" => Answer::Redirect(302, "file:///etc/hostname".to_owned()),
        "/data" => Answer::Redirect(302, "data:image/png;base64,iVBORw0KGgo=".to_owned()),
        _ => Answer::Status(404),
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/file")),
        Err(WebIconError::RedirectRefused)
    );
    assert_eq!(
        download(&client, &server.url("/data")),
        Err(WebIconError::RedirectRefused)
    );
}

/// More than five redirects are refused, after exactly five were
/// followed.
#[test]
fn more_than_five_redirects_are_refused() {
    let server = Server::start(|path| {
        let hop: u32 = path.trim_start_matches("/hop").parse().unwrap_or(0);
        Answer::Redirect(302, format!("/hop{}", hop + 1))
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/hop0")),
        Err(WebIconError::TooManyRedirects)
    );
    assert_eq!(server.paths().len(), MAX_REDIRECTS + 1);
}

/// An answer larger than the limit is refused: one that declares its
/// length before it is read, one that does not once it passes the limit,
/// and its reading stops there.
#[test]
fn an_oversize_answer_is_cut_off_and_refused() {
    let server = Server::start(|path| match path {
        "/declared.png" => Answer::Declared(u64::try_from(MAX_BYTES).unwrap() + 1),
        _ => Answer::Endless,
    });
    let client = client();
    assert_eq!(
        download(&client, &server.url("/declared.png")),
        Err(WebIconError::TooLarge)
    );
    let started = Instant::now();
    assert_eq!(
        download(&client, &server.url("/endless.png")),
        Err(WebIconError::TooLarge)
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    // A smaller limit applies as well.
    let small = WebIconClient::with_limits(TIME_LIMIT, 1024).allowing_plain_http();
    assert_eq!(
        download(&small, &server.url("/endless.png")),
        Err(WebIconError::TooLarge)
    );
}

/// An answer that is neither a picture nor a page is refused as not a
/// picture.
#[test]
fn an_answer_that_is_not_a_picture_is_refused() {
    let server = Server::start(|_| Answer::Body("application/json", b"{\"name\": \"Fictional\"}".to_vec()));
    let client = client();
    assert_eq!(
        download(&client, &server.url("/data.json")),
        Err(WebIconError::NotAnImage)
    );
}

/// An error status is reported with its number; a page whose own address
/// fails is not searched.
#[test]
fn an_error_status_is_reported() {
    let server = Server::start(|_| Answer::Status(503));
    let client = client();
    assert_eq!(
        download(&client, &server.url("/")),
        Err(WebIconError::Status(503))
    );
}

/// A host that does not answer is unreachable.
#[test]
fn a_closed_port_is_unreachable() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let address = listener.local_addr().expect("its address");
    drop(listener);
    let client = client();
    assert_eq!(
        download(&client, &format!("http://{address}/icon.png")),
        Err(WebIconError::Unreachable)
    );
}

/// A site that never answers is given up at the time limit.
#[test]
fn a_silent_site_times_out() {
    let server = Server::start(|_| Answer::Silence);
    let client = WebIconClient::with_limits(Duration::from_secs(1), MAX_BYTES).allowing_plain_http();
    let started = Instant::now();
    assert_eq!(
        download(&client, &server.url("/icon.png")),
        Err(WebIconError::TimedOut)
    );
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

/// Cancelling ends a download at once.
#[test]
fn cancelling_ends_the_download() {
    let server = Server::start(|_| Answer::Silence);
    let client = client();
    let cancellable = gio::Cancellable::new();
    let cancelling = cancellable.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        cancelling.cancel();
    });
    let started = Instant::now();
    let result = client.download_icon(&server.url("/icon.png"), &cancellable, decode);
    assert_eq!(result, Err(WebIconError::Cancelled));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    // Cancelled before it starts, nothing is fetched.
    let result = client.download_icon(&server.url("/never.png"), &cancellable, decode);
    assert_eq!(result, Err(WebIconError::Cancelled));
    assert!(!server.paths().contains(&"/never.png".to_owned()));
}

/// Only `http` and `https` addresses without credentials are taken; a
/// host typed without a scheme is taken as `https`.
#[test]
fn only_web_addresses_are_taken() {
    for refused in [
        "",
        "   ",
        "file:///etc/passwd",
        "FILE:/etc/passwd",
        "data:image/png;base64,iVBORw0KGgo=",
        "javascript:alert(1)",
        "ftp://files.example.com/icon.png",
        "smb://nas.example.com/share/icon.png",
        "https://user:secret@www.example.com/icon.png",
        "https://@www.example.com/",
        "https:///icon.png",
        "https://www.example.com/\nicon.png",
    ] {
        assert_eq!(
            WebAddress::from_typed(refused),
            Err(WebIconError::NotWebAddress),
            "{refused:?}"
        );
    }
    let taken = |typed: &str| WebAddress::from_typed(typed).expect("a web address").as_str();
    assert_eq!(taken("www.example.com"), "https://www.example.com");
    assert_eq!(
        taken(" localhost:8080/icon.png "),
        "https://localhost:8080/icon.png"
    );
    assert_eq!(taken("HTTP://www.example.com/a"), "http://www.example.com/a");
    assert_eq!(
        taken("https://www.example.com/a b.png"),
        "https://www.example.com/a%20b.png"
    );
}

/// The page is read as a browser's tokenizer reads it: links in comments,
/// scripts and other raw text are not links, attributes may be quoted
/// either way or not at all, character references are decoded, `<base>`
/// moves relative addresses, and reading stops at `<body>`.
#[test]
fn the_page_is_tokenized_as_a_browser_does() {
    let page_address = WebAddress::parse("https://www.example.com/docs/page.html").unwrap();
    let html = br##"<!DOCTYPE html><html><head>
        <!-- <link rel="icon" href="/commented.svg"> -->
        <script>var s = '<link rel="icon" href="/scripted.svg">';</script>
        <style>/* <link rel=icon href=/styled.svg> */</style>
        <title>A <link rel=icon href=/titled.svg> title</title>
        <base href="/static/">
        <LINK REL="Shortcut Icon" HREF='favicon-32.png?v=1&amp;w=32' sizes=32x32>
        <link rel=icon href=icon-192.png sizes="16x16 192x192">
        <link rel="mask-icon" href="pinned.svg" color="#000">
        <link rel="apple-touch-icon-precomposed" href="touch.png">
        <link rel="icon" href="data:image/png;base64,AAAA">
        <link rel="stylesheet" href="site.css">
        <link rel="icon" sizes="any" href="https://cdn.example.com/logo.svg">
        </head><body><link rel="icon" href="/in-body.svg"></body></html>"##;
    let found: Vec<String> = icon_links(html, &page_address, None)
        .iter()
        .map(WebAddress::as_str)
        .collect();
    assert_eq!(
        found,
        [
            "https://cdn.example.com/logo.svg",
            "https://www.example.com/static/icon-192.png",
            "https://www.example.com/static/touch.png",
            "https://www.example.com/static/favicon-32.png?v=1&w=32",
            "https://www.example.com/favicon.ico",
            "https://www.example.com/static/pinned.svg",
        ]
    );
}

/// Broken markup ends the reading without a panic, and a page without
/// icons still offers `/favicon.ico`.
#[test]
fn broken_markup_is_read_safely() {
    let page_address = WebAddress::parse("http://www.example.com/").unwrap();
    for html in [
        &b""[..],
        b"<",
        b"<link",
        b"<link rel=\"icon\" href=\"/a.png",
        b"<!--",
        b"<script>",
        b"<link rel=icon href=\"\xff\xfe\">",
        b"<link =rel=icon href=/x.png>",
        b"&#xFFFFFFFF; <link rel=icon href='&#0;&#x110000;&bogus;.png'>",
    ] {
        let found = icon_links(html, &page_address, None);
        assert!(
            found
                .iter()
                .any(|address| address.as_str() == "http://www.example.com/favicon.ico"),
            "{html:?}"
        );
    }
}

/// A page is told from a picture by its declared type, or by its first
/// bytes when the type says neither.
#[test]
fn a_page_is_told_from_a_picture() {
    let address = WebAddress::parse("https://www.example.com/").unwrap();
    let answer = |media: Option<&str>, body: &[u8]| Response {
        address: address.clone(),
        media_type: media.map(str::to_owned),
        body: body.to_vec(),
    };
    assert!(answer(Some("text/html"), b"").is_page());
    assert!(!answer(Some("image/svg+xml"), b"<!DOCTYPE html><html>").is_page());
    assert!(answer(Some("application/octet-stream"), b"\n<!doctype HTML>").is_page());
    assert!(answer(None, b"<html lang=en>").is_page());
    assert!(!answer(Some("text/plain"), b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>").is_page());
}

/// A PNG is kept under its content's hash, once however often it is
/// kept, in a folder private to the user; anything else is refused.
#[test]
fn a_png_is_kept_under_its_hash() {
    use std::os::unix::fs::PermissionsExt;

    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("folder-icons");
    let picture = png("kept");
    let stored = store_png(&picture, &folder).expect("kept");
    assert!(stored.created);
    let path = stored.path;
    assert_eq!(
        path.file_name().unwrap().to_str().unwrap(),
        format!("{}.png", blake3::hash(&picture).to_hex())
    );
    assert_eq!(std::fs::read(&path).unwrap(), picture);
    assert_eq!(
        store_png(&picture, &folder).unwrap(),
        StoredPng {
            path: path.clone(),
            created: false
        }
    );
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let refused = store_png(b"<svg/>", &folder).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
}

/// Where addresses lead: loopback, private, link-local, shared, multicast,
/// broadcast, reserved and unspecified ones are local, for IPv4 and IPv6,
/// an IPv4 address carried in an IPv6 one included; the rest is public.
#[test]
fn addresses_are_told_local_or_public() {
    let local = [
        "127.0.0.1",
        "127.8.9.10",
        "10.1.2.3",
        "172.16.0.1",
        "172.31.255.255",
        "192.168.1.20",
        "169.254.10.1",
        "100.64.0.1",
        "100.127.255.254",
        "224.0.0.251",
        "239.255.255.250",
        "255.255.255.255",
        "240.0.0.1",
        "0.0.0.0",
        "0.1.2.3",
        "::",
        "::1",
        "fc00::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "fec0::1",
        "ff02::1",
        "::ffff:127.0.0.1",
        "::ffff:192.168.1.1",
        "::ffff:10.0.0.1",
        "::10.0.0.1",
        "64:ff9b::a00:1",
        "2002:c0a8:101::1",
        "198.18.0.1",
        "198.19.255.254",
        "192.0.0.1",
        "192.0.0.170",
        "::ffff:0:a00:1",
        "::ffff:0:7f00:1",
        "64:ff9b:1::a00:1",
        "64:ff9b:1:abcd::808:808",
        "2001:0:4136:e378:8000:63bf:3fff:fdd2",
        "100::1",
    ];
    let public = [
        "93.184.215.14",
        "8.8.8.8",
        "172.32.0.1",
        "172.15.255.255",
        "100.63.255.255",
        "100.128.0.1",
        "192.169.0.1",
        "2606:4700:4700::1111",
        "2001:db8::1",
        "::ffff:93.184.215.14",
        "64:ff9b::808:808",
        "198.17.255.255",
        "198.20.0.1",
        "192.0.1.1",
        "::ffff:0:808:808",
        "64:ff9b:1::808:808",
        "2001:4860:4860::8888",
        "100:0:0:1::1",
    ];
    for address in local {
        assert_eq!(reach_of(address.parse().unwrap()), Reach::Local, "{address}");
    }
    for address in public {
        assert_eq!(reach_of(address.parse().unwrap()), Reach::Public, "{address}");
    }
}

/// A local address typed may reach anything; a public one only public
/// addresses.
#[test]
fn a_public_address_typed_reaches_only_public_ones() {
    assert!(may_connect(Reach::Public, Reach::Public));
    assert!(!may_connect(Reach::Public, Reach::Local));
    assert!(may_connect(Reach::Local, Reach::Local));
    assert!(may_connect(Reach::Local, Reach::Public));
}

/// A client for which the server at `public` counts as on the internet;
/// every other address leads where it really does.
fn public_server(public: &Server) -> WebIconClient {
    let port = public.port();
    client().classifying_with(move |address| {
        if address.port() == port {
            Reach::Public
        } else {
            reach_of(address.ip())
        }
    })
}

/// A page on a public site cannot name an icon on the user's own network:
/// the local server is never asked, and the site's own `/favicon.ico` is
/// tried instead.
#[test]
fn a_public_page_cannot_name_a_local_icon() {
    let local = Server::start(|_| Answer::Body("image/png", png("router")));
    let icon = local.url("/admin/logo.png");
    let site = Server::start(move |path| match path {
        "/" => page(&format!("<link rel=\"icon\" href=\"{icon}\">")),
        "/favicon.ico" => Answer::Body("image/x-icon", png("site")),
        _ => Answer::Status(404),
    });
    let client = public_server(&site);
    assert_eq!(download(&client, &site.url("/")), Ok("site".to_owned()));
    assert_eq!(
        local.paths(),
        Vec::<String>::new(),
        "the local server is never asked"
    );
    assert_eq!(site.paths(), ["/", "/favicon.ico"]);
}

/// A public site cannot redirect to the user's own network.
#[test]
fn a_public_site_cannot_redirect_to_a_local_one() {
    let local = Server::start(|_| Answer::Body("image/png", png("router")));
    let target = local.url("/logo.png");
    let site = Server::start(move |_| Answer::Redirect(302, target.clone()));
    let client = public_server(&site);
    assert_eq!(
        download(&client, &site.url("/icon.png")),
        Err(WebIconError::LocalAddress)
    );
    assert_eq!(local.paths(), Vec::<String>::new());
}

/// The address a connection is made to is checked again: a name whose
/// address was public when it was resolved and local when connecting
/// (DNS rebinding) is refused before anything reaches it.
#[test]
fn the_address_connected_to_is_checked_again() {
    let local = Server::start(|_| Answer::Body("image/png", png("router")));
    let local_port = local.port();
    let icon = local.url("/logo.png");
    let site = Server::start(move |path| match path {
        "/" => page(&format!("<link rel=\"icon\" href=\"{icon}\">")),
        _ => Answer::Status(404),
    });
    let site_port = site.port();
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counting = Arc::clone(&asked);
    let client = client().classifying_with(move |address| {
        if address.port() == site_port {
            return Reach::Public;
        }
        if address.port() == local_port {
            // Public when its name is resolved, local when connecting.
            return if counting.fetch_add(1, Ordering::SeqCst) == 0 {
                Reach::Public
            } else {
                Reach::Local
            };
        }
        reach_of(address.ip())
    });
    assert_eq!(download(&client, &site.url("/")), Err(WebIconError::NoIconFound));
    assert!(
        asked.load(Ordering::SeqCst) >= 2,
        "checked when resolved and when connecting"
    );
    assert_eq!(
        local.paths(),
        Vec::<String>::new(),
        "nothing reached the local server"
    );
}

/// A local address typed may be fetched, with its own local icons.
#[test]
fn a_local_address_typed_reaches_its_own_icons() {
    let icons = Server::start(|_| Answer::Body("image/png", png("nas")));
    let icon = icons.url("/nas.png");
    let dashboard = Server::start(move |path| match path {
        "/" => page(&format!("<link rel=icon href=\"{icon}\">")),
        _ => Answer::Status(404),
    });
    assert_eq!(download(&client(), &dashboard.url("/")), Ok("nas".to_owned()));
}

/// Only an icon of the store, never written into a folder and named by
/// no file of the metadata store, may be removed; what cannot be read
/// counts as naming it.
#[test]
fn an_icon_is_removed_only_when_nothing_names_it() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("folder-icons");
    let metadata = home.path().join("gvfs-metadata");
    let unused = store_png(&png("unused"), &folder).unwrap().path;
    let named = store_png(&png("named"), &folder).unwrap().path;
    let travelled = store_png(&png("travelled"), &folder).unwrap().path;
    // No metadata store yet: nothing names anything.
    assert!(may_remove(&unused, &folder, &metadata));
    std::fs::create_dir(&metadata).unwrap();
    let mut tree = b"\0binary\0".to_vec();
    tree.extend_from_slice(format!("file://{}", named.display()).as_bytes());
    std::fs::write(metadata.join("home"), tree).unwrap();
    remember_kept_in_folder(&travelled, &folder).unwrap();
    remember_kept_in_folder(&travelled, &folder).unwrap();
    assert!(may_remove(&unused, &folder, &metadata));
    assert!(
        !may_remove(&named, &folder, &metadata),
        "a folder's metadata names it"
    );
    assert!(
        !may_remove(&travelled, &folder, &metadata),
        "a .directory may name it"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join(KEPT_IN_FOLDERS))
            .unwrap()
            .lines()
            .count(),
        1
    );
    // Not an icon of the store.
    let elsewhere = home.path().join("Pictures").join(unused.file_name().unwrap());
    assert!(!may_remove(&elsewhere, &folder, &metadata));
    assert!(!may_remove(&folder.join("notes.png"), &folder, &metadata));
    // A metadata file that cannot be read counts as naming it.
    let unreadable = metadata.join("home-0001.log");
    std::fs::write(&unreadable, b"journal").unwrap();
    std::fs::set_permissions(&unreadable, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    let can_read_anyway = std::fs::read(&unreadable).is_ok();
    assert_eq!(may_remove(&unused, &folder, &metadata), can_read_anyway);
}

/// Whether the address typed is on the user's own network is told from
/// its form alone: an IP address by where it leads, a name by whether it
/// only exists there, never by what a name server answers.
#[test]
fn the_address_typed_is_told_local_by_its_form_alone() {
    for local in [
        "nas",
        "NAS.",
        "localhost",
        "printer.localhost",
        "nas.local",
        "router.home.arpa",
        "media.lan",
        "build.internal",
    ] {
        assert!(is_local_name(local), "{local}");
    }
    for public in [
        "www.example.com",
        "example.com.",
        "lan.example.com",
        "local.example.org",
        "localhost.example.net",
        "home.arpa.example.com",
    ] {
        assert!(!is_local_name(public), "{public}");
    }
    let client = WebIconClient::new();
    let reach = |typed: &str| client.typed_reach(&WebAddress::from_typed(typed).unwrap());
    assert_eq!(reach("https://192.168.1.10/"), Reach::Local);
    assert_eq!(reach("https://[fd00::1]/"), Reach::Local);
    assert_eq!(reach("nas.lan"), Reach::Local);
    assert_eq!(reach("https://93.184.215.14/"), Reach::Public);
    assert_eq!(reach("https://www.example.com/"), Reach::Public);
    // A host written as a number is an address, however short: what it
    // stands for decides, never its lack of dots.
    assert_eq!(reach("https://134744072/"), Reach::Public);
    assert_eq!(reach("https://0x08080808/"), Reach::Public);
    assert_eq!(reach("https://8.8.2056/"), Reach::Public);
    assert_eq!(reach("https://2130706433/"), Reach::Local);
    assert_eq!(reach("https://0x7f.1/"), Reach::Local);
    assert_eq!(reach("https://012.0.0.1/"), Reach::Local);
    for (written, address) in [
        ("134744072", Ipv4Addr::new(8, 8, 8, 8)),
        ("0x08080808", Ipv4Addr::new(8, 8, 8, 8)),
        ("0X8.0x8.0x8.0x8", Ipv4Addr::new(8, 8, 8, 8)),
        ("8.8.2056", Ipv4Addr::new(8, 8, 8, 8)),
        ("2130706433", Ipv4Addr::LOCALHOST),
        ("0177.0.0.01", Ipv4Addr::LOCALHOST),
        ("127.1", Ipv4Addr::LOCALHOST),
        ("0", Ipv4Addr::UNSPECIFIED),
    ] {
        assert_eq!(numeric_ipv4(written), Some(address), "{written}");
    }
    for name in [
        "nas",
        "cafe",
        "0x",
        "08",
        "1.2.3.4.5",
        "256.1.1.1",
        "1.2.65536",
        "4294967296",
        "1..2",
        "",
    ] {
        assert_eq!(numeric_ipv4(name), None, "{name}");
    }
    // A name is never looked up to tell: whatever its addresses, here all
    // local, as a name server a site's owner runs may answer, it is
    // public, and nothing is asked where it leads.
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counting = Arc::clone(&asked);
    let all_local = WebIconClient::new().classifying_with(move |_| {
        counting.fetch_add(1, Ordering::SeqCst);
        Reach::Local
    });
    let address = WebAddress::from_typed("https://first-local.example.invalid/").unwrap();
    assert_eq!(all_local.typed_reach(&address), Reach::Public);
    assert_eq!(asked.load(Ordering::SeqCst), 0, "nothing looked up or classified");
}

/// A request goes to the address the session was given and nowhere
/// else: the name in the request's address is not looked up again, so
/// the addresses checked when it was resolved are the ones connected to.
#[test]
fn a_request_goes_only_to_the_address_resolved_for_it() {
    let server = Server::start(|_| Answer::Body("image/png", png("pinned")));
    let destination = gio::NetworkAddress::new("127.0.0.1", server.port());
    let session = client().session(&gio::ProxyResolver::default(), Some(&destination));
    // A name no name server knows (RFC 6761): only the address given can
    // answer.
    let message = soup::Message::new(
        "GET",
        &format!("http://never-resolved.invalid:{}/icon.png", server.port()),
    )
    .unwrap();
    let sent = session.send(&message, None::<&gio::Cancellable>);
    assert!(sent.is_ok(), "{sent:?}");
    assert_eq!(message.status_code(), 200);
    assert_eq!(server.paths(), ["/icon.png"]);
}

/// Only `https` addresses are contacted: one typed with `http:` is
/// refused before anything is asked, a redirect to `http:` is refused,
/// and an icon a page names at an `http:` address is passed over.
#[test]
fn only_https_addresses_are_contacted() {
    let plain = Server::start(|_| Answer::Body("image/png", png("plain")));
    let plain_icon = plain.url("/logo.png");
    let plain_picture = plain.url("/icon.png");
    let site = Server::start(move |path| match path {
        "/" => page(&format!("<link rel=icon href=\"{plain_icon}\">")),
        "/moved.png" => Answer::Redirect(302, plain_picture.clone()),
        "/favicon.ico" => Answer::Body("image/x-icon", png("site")),
        _ => Answer::Status(404),
    });
    assert_eq!(
        download(&WebIconClient::new(), &site.url("/favicon.ico")),
        Err(WebIconError::NotHttps)
    );
    assert_eq!(site.paths(), Vec::<String>::new(), "nothing asked");
    // The site stands for an https one; the other server stays plain.
    let secure = site.url("/");
    let client =
        WebIconClient::new().allowing_plain_http_to(move |address| address.as_str().starts_with(&secure));
    assert_eq!(
        download(&client, &site.url("/moved.png")),
        Err(WebIconError::RedirectRefused)
    );
    assert_eq!(download(&client, &site.url("/")), Ok("site".to_owned()));
    assert_eq!(plain.paths(), Vec::<String>::new(), "no http address asked");
    assert_eq!(site.paths(), ["/moved.png", "/", "/favicon.ico"]);
}

/// A page full of `&` is read in time that grows with its length, not
/// its square, and reading stops once the download ends.
#[test]
fn a_page_of_references_is_read_quickly_and_stops_when_the_download_ends() {
    let page_address = WebAddress::parse("https://www.example.com/").unwrap();
    let mut html = b"<html><head><meta content=\"".to_vec();
    html.extend(std::iter::repeat_n(b'&', 1024 * 1024));
    html.extend_from_slice(b"\"><link rel=icon href=/a.png></head>");
    let (sender, received) = mpsc::channel();
    let reading = html.clone();
    let address = page_address.clone();
    thread::spawn(move || {
        let found: Vec<String> = icon_links(&reading, &address, None)
            .iter()
            .map(WebAddress::as_str)
            .collect();
        let _ = sender.send(found);
    });
    let found = received
        .recv_timeout(Duration::from_secs(10))
        .expect("read within 10 seconds");
    assert_eq!(
        found,
        [
            "https://www.example.com/a.png",
            "https://www.example.com/favicon.ico"
        ]
    );
    // Many tags, read after the download ended: none of them is taken.
    let tags = "<link rel=icon href=/b.png>".repeat(100_000);
    let ended = gio::Cancellable::new();
    ended.cancel();
    let found = icon_links(tags.as_bytes(), &page_address, Some(&ended));
    assert_eq!(found.len(), 1, "only the favicon: {found:?}");
}

/// Behind a proxy no name is resolved here: the proxy is asked for the
/// address, even one whose name no name server knows, and an IP address
/// or a name that only exists on the user's own network is refused
/// without asking it.
#[test]
fn behind_a_proxy_no_name_is_resolved_here() {
    // A name no name server knows (RFC 6761): only the proxy can fetch it.
    let wanted = "http://icons.example.invalid/logo.png".to_owned();
    let asked_for = wanted.clone();
    let proxy = Server::start(move |path| {
        if path == asked_for {
            Answer::Body("image/png", png("proxied"))
        } else {
            Answer::Status(404)
        }
    });
    let through = proxy.url("");
    let client =
        client().proxying_with(move || gio::SimpleProxyResolver::new(Some(&through), &[] as &[&str]));
    assert_eq!(download(&client, &wanted), Ok("proxied".to_owned()));
    for refused in [
        "http://192.168.1.1/logo.png",
        "http://93.184.215.14/logo.png",
        "http://[fd00::1]/logo.png",
        "http://nas.lan/logo.png",
        "http://nas/logo.png",
        "http://134744072/logo.png",
    ] {
        assert_eq!(
            download(&client, refused),
            Err(WebIconError::ThroughProxy),
            "{refused}"
        );
    }
    assert_eq!(proxy.paths(), [wanted]);
}

/// A symbolic link planted in the store is never followed: not as an
/// icon's name, not as the list of icons kept in folders, not as the
/// store itself.
#[test]
fn a_link_planted_in_the_store_is_never_followed() {
    use std::os::unix::fs::symlink;

    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("folder-icons");
    std::fs::create_dir(&folder).unwrap();
    let picture = png("planted");
    let secret = home.path().join("secret.txt");
    std::fs::write(&secret, b"secret").unwrap();
    symlink(
        &secret,
        folder.join(format!("{}.png", blake3::hash(&picture).to_hex())),
    )
    .unwrap();
    let refused = store_png(&picture, &folder).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&secret).unwrap(), b"secret");

    let kept = store_png(&png("kept"), &folder).unwrap().path;
    let notes = home.path().join("notes.txt");
    std::fs::write(&notes, "notes\n").unwrap();
    symlink(&notes, folder.join(KEPT_IN_FOLDERS)).unwrap();
    assert!(remember_kept_in_folder(&kept, &folder).is_err());
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "notes\n");
    // The list cannot be read, so the icon may be named there: kept.
    assert!(!may_remove(&kept, &folder, &home.path().join("gvfs-metadata")));

    let real = home.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let linked = home.path().join("linked");
    symlink(&real, &linked).unwrap();
    assert!(store_png(&picture, &linked).is_err());
    assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
}
