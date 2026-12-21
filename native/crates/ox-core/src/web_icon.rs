// SPDX-License-Identifier: AGPL-3.0-only
//! Folder icons from the web (PROP-016): what Change Icon's "Download"
//! fetches for a web address the user typed, as `KeePassXC`'s "Download
//! favicon" does. The address is either a picture's (a PNG, SVG, ICO or
//! WebP, from an icon collection) or a site's, whose page names its icons
//! in `<link rel="icon">` tags; a page that names none falls back to the
//! site's `/favicon.ico`.
//!
//! Everything fetched is untrusted. This module only fetches it, within
//! these limits, and hands the bytes to the caller's decoder, which draws
//! them in the app's picture decoder process (sandboxed where bubblewrap
//! works) and keeps only a PNG it encoded itself ([`store_png`]):
//!
//! - only `https` addresses without a user name or password are contacted
//!   ([`WebAddress`]): the address typed, every redirect and every icon a
//!   page names. An address typed without a scheme is taken as `https`;
//!   one typed with `http:` is refused, and so is a redirect to `http:`,
//!   `file:`, `data:` or any other scheme, and an icon a page names there;
//! - at most [`MAX_REDIRECTS`] redirects, each checked before it is
//!   followed ([`WebIconClient`] follows them itself, never libsoup);
//! - the whole download, page, redirects, icons and reading the page,
//!   ends after [`TIME_LIMIT`] ([`Deadline`]), or as soon as the caller
//!   cancels;
//! - no answer is read past [`MAX_BYTES`]: a body that declares more is
//!   refused before it is read, and one that does not is cut off there;
//! - libsoup sends no cookies (the session has no cookie jar), no
//!   credentials (its authentication manager is removed, so no stored or
//!   single-sign-on password is ever offered), no `Referer`, no
//!   `Accept-Language`, and a `User-Agent` of the app's name alone,
//!   without its version;
//! - nothing but the address the user typed and the icons its page names
//!   is contacted: no third-party icon service;
//! - a site on the internet cannot send the app to the user's own network
//!   ([`Reach`]). The address typed is on the user's own network when it
//!   is an IP address on it ([`reach_of`]), a name that only exists there
//!   ([`is_local_name`]), such as `nas.lan`, or, connecting directly, a
//!   name whose addresses, resolved for its first request, are all there,
//!   such as a server of the user's own that their name server gives a
//!   home address (split DNS). That is decided once, before any redirect;
//!   a name with public and local addresses counts as on the internet,
//!   and so is refused. When it is not on the user's own network, every
//!   address the download goes on to (the page itself, a redirect, an
//!   icon the page names, `/favicon.ico`) must lead to public addresses
//!   only, and so must the rest of any chain of requests, redirects and
//!   the icons of the page it ends at, that has passed an address on the
//!   internet. Each one's name is resolved once, every address it
//!   gives is checked, and the connection is made to those addresses and
//!   no others (the session is given the resolved address as its only
//!   destination), so a name that resolves to a public address first and
//!   a local one next (DNS rebinding) cannot lead anywhere else. The
//!   address each connection is about to be made to is checked again as
//!   a second guard, and for a name typed that its addresses put on the
//!   user's own network, it must be there. An address the user typed on
//!   their own network (a NAS's page, say) may be fetched with its own
//!   icons;
//! - behind a proxy, which the desktop's proxy settings choose, no name is
//!   resolved here: the proxy connects, and it is the boundary the user
//!   trusts. An IP address, or a name that only exists on the user's own
//!   network, is then refused rather than handed to the proxy.
//!
//! libsoup is the updater's HTTP client already ([`crate::update`]): it
//! uses the desktop's proxy settings and checks certificates against the
//! system's store through glib-networking.
//!
//! A page is read with a small HTML tokenizer ([`icon_links`]) that walks
//! the markup as a browser's tokenizer does (comments, `<script>` and
//! other raw text skipped, quoted and unquoted attributes, character
//! references), never with a pattern over the whole page, in time that
//! grows with the page's length alone, and stops when the download ends.

use std::cell::Cell;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

use gio::prelude::*;
use soup::prelude::*;

use crate::private_storage::{private_directory, private_file, read_limited_text, PrivateFileOptions};
use crate::update::{get_request, response_header, HTTP_URI_FLAGS, REDIRECT_STATUSES};

/// The most bytes of one answer read: a page or a picture.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;

/// How many redirects one fetch follows.
pub const MAX_REDIRECTS: usize = 5;

/// How long a whole download may take, page, redirects and icons.
pub const TIME_LIMIT: Duration = Duration::from_secs(15);

/// How many of a page's icons are tried, best first, before giving up.
const MAX_CANDIDATES: usize = 6;

/// How many `<link>` tags of a page are looked at.
const MAX_LINKS: usize = 64;

/// How many attributes of one tag are kept.
const MAX_ATTRIBUTES: usize = 32;

/// The longest character reference looked for, `;` included: the
/// longest one decoded, `&#x0010FFFF;`, fits.
const MAX_REFERENCE: usize = 32;

/// How much of an answer is read at a time.
const READ_CHUNK: usize = 64 * 1024;

/// How many first bytes are looked at to tell a page from a picture.
const SNIFF_BYTES: usize = 1024;

/// What the first request accepts: a picture or a page.
const ACCEPT_ANY: &str = "image/*, text/html;q=0.9, */*;q=0.5";

/// What a request for an icon a page named accepts.
const ACCEPT_IMAGE: &str = "image/*, */*;q=0.5";

/// The elements whose content is raw text, which can hold no tag.
const RAW_TEXT: [&[u8]; 9] = [
    b"script",
    b"style",
    b"textarea",
    b"title",
    b"xmp",
    b"iframe",
    b"noembed",
    b"noframes",
    b"template",
];

/// What every PNG starts with.
pub const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The folder, under the app's data folder, that keeps the icons
/// downloaded for folders.
const STORE_FOLDER: &str = "folder-icons";

/// The list, in the store, of the icons the app also wrote into a
/// folder's `.directory`, which can travel with the folder anywhere and
/// so are never removed.
const KEPT_IN_FOLDERS: &str = ".kept-in-folders";

/// The largest file of `GVfs`' metadata store read to look for an icon's
/// name; a larger one counts as naming it.
const MAX_METADATA_FILE: u64 = 64 * 1024 * 1024;

/// The largest list of icons kept in folders that is read; one past it
/// keeps every icon.
const MAX_KEPT_LIST: u64 = 4 * 1024 * 1024;

/// Why no icon was downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WebIconError {
    /// What was typed is not an `http` or `https` address, or names a user.
    #[error("not a web address")]
    NotWebAddress,
    /// What was typed is an `http` address: only `https` ones are used.
    #[error("only https addresses are used")]
    NotHttps,
    /// The site could not be reached: no such host, no connection, a
    /// certificate that is not trusted.
    #[error("the site could not be reached")]
    Unreachable,
    /// The site answered with this HTTP status.
    #[error("the site answered with status {0}")]
    Status(u32),
    /// The site redirected more than [`MAX_REDIRECTS`] times.
    #[error("the site redirected too many times")]
    TooManyRedirects,
    /// The site redirected to an address that is not an `https` address.
    #[error("the site redirected to an address that is not an https address")]
    RedirectRefused,
    /// The answer is larger than [`MAX_BYTES`], or the picture has more
    /// pixels than an icon may.
    #[error("the file is too large")]
    TooLarge,
    /// The answer is not a picture the app can draw.
    #[error("not a picture")]
    NotAnImage,
    /// The page names no icon the app can draw, and the site has no
    /// `/favicon.ico` it can.
    #[error("no icon was found")]
    NoIconFound,
    /// A public site led to an address on the user's own network.
    #[error("a public site led to a local address")]
    LocalAddress,
    /// A proxy connects, and the address is an IP address or a name that
    /// only exists on the user's own network, which is not handed to it.
    #[error("an IP address or a local name cannot be reached through the proxy")]
    ThroughProxy,
    /// The download took longer than its time limit.
    #[error("the site took too long to answer")]
    TimedOut,
    /// The caller cancelled the download.
    #[error("cancelled")]
    Cancelled,
}

/// An `http` or `https` address without credentials: the only kind this
/// module contacts.
#[derive(Clone)]
pub struct WebAddress {
    uri: glib::Uri,
}

impl std::fmt::Debug for WebAddress {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.as_str())
    }
}

impl PartialEq for WebAddress {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl WebAddress {
    /// The address the user typed: a full `http` or `https` address, or a
    /// host and path without a scheme, such as `www.example.com`, taken as
    /// `https`.
    ///
    /// # Errors
    ///
    /// [`WebIconError::NotWebAddress`] for any other scheme (`file:`,
    /// `data:`, `javascript:`), a user name or password, no host, or a
    /// control character.
    pub fn from_typed(typed: &str) -> Result<Self, WebIconError> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Err(WebIconError::NotWebAddress);
        }
        if has_scheme(typed) {
            Self::parse(typed)
        } else {
            Self::parse(&format!("https://{typed}"))
        }
    }

    /// Parses the absolute address `text`.
    ///
    /// # Errors
    ///
    /// [`WebIconError::NotWebAddress`] as [`WebAddress::from_typed`].
    pub fn parse(text: &str) -> Result<Self, WebIconError> {
        refuse_control_characters(text)?;
        let uri = glib::Uri::parse(text, HTTP_URI_FLAGS).map_err(|_| WebIconError::NotWebAddress)?;
        Self::checked(uri)
    }

    /// `reference`, an address as a page or a redirect gives it, resolved
    /// against this one as a browser resolves it.
    ///
    /// # Errors
    ///
    /// [`WebIconError::NotWebAddress`] when the result is not a web
    /// address.
    pub fn join(&self, reference: &str) -> Result<Self, WebIconError> {
        // A browser drops tabs and line breaks from an address, and sends
        // a space as %20.
        let cleaned: String = reference
            .trim_matches(|character: char| character.is_ascii_whitespace())
            .chars()
            .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
            .map(|character| {
                if character == ' ' {
                    "%20".to_owned()
                } else {
                    character.to_string()
                }
            })
            .collect();
        refuse_control_characters(&cleaned)?;
        let uri = self
            .uri
            .parse_relative(&cleaned, HTTP_URI_FLAGS)
            .map_err(|_| WebIconError::NotWebAddress)?;
        Self::checked(uri)
    }

    /// The address as text.
    pub fn as_str(&self) -> String {
        self.uri.to_str().to_string()
    }

    /// The address's host, such as `www.example.com`.
    pub fn host(&self) -> String {
        self.uri.host().map(|host| host.to_string()).unwrap_or_default()
    }

    /// Whether the address is an `https` one.
    pub fn is_https(&self) -> bool {
        self.uri.scheme().eq_ignore_ascii_case("https")
    }

    /// The port connected to: the address's own, else its scheme's.
    fn port(&self) -> u16 {
        u16::try_from(self.uri.port()).unwrap_or_else(|_| {
            if self.uri.scheme().eq_ignore_ascii_case("http") {
                80
            } else {
                443
            }
        })
    }

    /// The host as an IP address, when it is one: written in full, or as
    /// a number `inet_aton` reads ([`numeric_ipv4`]), such as `134744072`.
    fn ip(&self) -> Option<IpAddr> {
        let host = self.host();
        let host = host.trim_start_matches('[').trim_end_matches(']');
        host.parse().ok().or_else(|| numeric_ipv4(host).map(IpAddr::V4))
    }

    fn checked(uri: glib::Uri) -> Result<Self, WebIconError> {
        let scheme = uri.scheme().to_ascii_lowercase();
        let has_host = uri.host().is_some_and(|host| !host.is_empty());
        if !matches!(scheme.as_str(), "http" | "https") || !has_host || uri.userinfo().is_some() {
            return Err(WebIconError::NotWebAddress);
        }
        Ok(Self { uri })
    }
}

/// Whether `typed` starts with a scheme (`name:`), rather than a host and
/// port such as `localhost:8080`.
fn has_scheme(typed: &str) -> bool {
    crate::location::split_scheme(typed)
        .is_some_and(|(_, rest)| !rest.starts_with(|character: char| character.is_ascii_digit()))
}

/// Refuses an address with a control character, which no request may
/// carry.
fn refuse_control_characters(text: &str) -> Result<(), WebIconError> {
    if text.chars().any(char::is_control) {
        Err(WebIconError::NotWebAddress)
    } else {
        Ok(())
    }
}

/// Whether an address is on the internet or on the user's own network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// On the internet.
    Public,
    /// Loopback, private (RFC 1918, unique local), link-local, shared
    /// (CGNAT), multicast, broadcast, reserved or unspecified: this
    /// computer or its network.
    Local,
}

/// Where `ip` leads. An IPv6 address that carries an IPv4 one (mapped,
/// translated, compatible, NAT64 or 6to4) leads where that one does.
pub fn reach_of(ip: IpAddr) -> Reach {
    match ip {
        IpAddr::V4(ip) => reach_of_v4(ip),
        IpAddr::V6(ip) => reach_of_v6(ip),
    }
}

fn reach_of_v4(ip: Ipv4Addr) -> Reach {
    let [a, b, ..] = ip.octets();
    let [_, _, c, _] = ip.octets();
    let local = a == 0
        || a == 10
        || a == 127
        || (a == 100 && (64..128).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 168)
        // IETF protocol assignments, 192.0.0.0/24.
        || (a == 192 && b == 0 && c == 0)
        // Benchmarking, 198.18.0.0/15.
        || (a == 198 && (b & 0xfe) == 18)
        // Multicast, reserved and broadcast.
        || a >= 224;
    if local {
        Reach::Local
    } else {
        Reach::Public
    }
}

fn reach_of_v6(ip: Ipv6Addr) -> Reach {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return reach_of_v4(v4);
    }
    let segments = ip.segments();
    let octets = ip.octets();
    let embedded = |at: usize| Ipv4Addr::new(octets[at], octets[at + 1], octets[at + 2], octets[at + 3]);
    // IPv4-compatible (::a.b.c.d), IPv4-translated (SIIT, ::ffff:0:a.b.c.d)
    // and NAT64's well-known 64:ff9b::/96.
    if segments[..6] == [0; 6]
        || segments[..6] == [0, 0, 0, 0, 0xffff, 0]
        || segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
    {
        return reach_of_v4(embedded(12));
    }
    // NAT64's local-use 64:ff9b:1::/48 (RFC 8215): where its IPv4 address
    // sits depends on the network's prefix length, so only a /96 one,
    // whose middle is zero, is read; any other is local.
    if segments[..3] == [0x64, 0xff9b, 1] {
        return if segments[3..6] == [0; 3] {
            reach_of_v4(embedded(12))
        } else {
            Reach::Local
        };
    }
    // 6to4, 2002:a.b.c.d::/48.
    if segments[0] == 0x2002 {
        return reach_of_v4(embedded(2));
    }
    let local = ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        // Unique local, fc00::/7.
        || (segments[0] & 0xfe00) == 0xfc00
        // Link-local fe80::/10 and the old site-local fec0::/10.
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] & 0xffc0) == 0xfec0
        // Teredo, 2001::/32, which tunnels to an IPv4 address.
        || segments[..2] == [0x2001, 0]
        // Discard-only, 100::/64.
        || segments[..4] == [0x100, 0, 0, 0];
    if local {
        Reach::Local
    } else {
        Reach::Public
    }
}

/// The IPv4 address `host` stands for when it is written as `inet_aton`
/// reads one: one to four parts separated by dots, each decimal, octal
/// with a leading `0` or hexadecimal with `0x`, the last part filling
/// the bytes left (`134744072` is 8.8.8.8, `0x7f.1` is 127.0.0.1). Such a
/// host is an address, never a name, whatever its form.
pub fn numeric_ipv4(host: &str) -> Option<Ipv4Addr> {
    let host = host.strip_suffix('.').unwrap_or(host);
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() > 4 {
        return None;
    }
    let mut values = Vec::with_capacity(parts.len());
    for part in &parts {
        let (digits, radix) = if let Some(hex) = part.strip_prefix("0x").or_else(|| part.strip_prefix("0X")) {
            (hex, 16)
        } else if part.len() > 1 && part.starts_with('0') {
            (&part[1..], 8)
        } else {
            (*part, 10)
        };
        if digits.is_empty() || !digits.chars().all(|digit| digit.is_digit(radix)) {
            return None;
        }
        values.push(u64::from_str_radix(digits, radix).ok()?);
    }
    let (last, leading) = values.split_last()?;
    if leading.iter().any(|value| *value > 0xff) {
        return None;
    }
    let left_bits = 32 - 8 * u32::try_from(leading.len()).ok()?;
    if *last >= 1_u64 << left_bits {
        return None;
    }
    let high = leading
        .iter()
        .enumerate()
        .fold(0_u64, |address, (at, value)| address | (value << (24 - 8 * at)));
    u32::try_from(high | last).ok().map(Ipv4Addr::from)
}

/// Whether `host`, a name rather than an IP address, only exists on the
/// user's own network: a single label (`nas`), `localhost` and names
/// under it, and names under `.local` (mDNS), `.home.arpa`, `.lan` and
/// `.internal`. Such a name typed counts as the user's own network.
pub fn is_local_name(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || !host.contains('.') || host == "localhost" {
        return true;
    }
    [".localhost", ".local", ".home.arpa", ".lan", ".internal"]
        .iter()
        .any(|suffix| host.ends_with(suffix))
}

/// Whether a download whose typed address leads to `typed` may connect
/// to an address that leads to `target`: a local address typed may reach
/// anything, a public one only public addresses.
pub fn may_connect(typed: Reach, target: Reach) -> bool {
    typed == Reach::Local || target == Reach::Public
}

/// Tells where a socket address leads: [`reach_of`], or a test's own.
type Classify = Arc<dyn Fn(SocketAddr) -> Reach + Send + Sync>;

/// Gives the address a direct request resolves and connects to:
/// [`resolve_name`], or a test's own.
type Resolve = Arc<dyn Fn(&WebAddress) -> Option<gio::NetworkAddress> + Send + Sync>;

/// The address a direct request to `target` resolves and connects to: its
/// own name, or IP address, and port.
fn resolve_name(target: &WebAddress) -> Option<gio::NetworkAddress> {
    gio::NetworkAddress::parse_uri(&target.as_str(), target.port()).ok()
}

/// One answer, read whole.
#[derive(Debug)]
struct Response {
    /// The address that answered, after any redirects.
    address: WebAddress,
    /// The media type the answer declared, in lower case, without its
    /// parameters.
    media_type: Option<String>,
    body: Vec<u8>,
}

impl Response {
    /// Whether the answer is a web page rather than a picture: declared as
    /// one, or, declared as neither a page nor a picture, reading as one.
    fn is_page(&self) -> bool {
        match self.media_type.as_deref() {
            Some(media) if media.starts_with("image/") => false,
            Some("text/html" | "application/xhtml+xml") => true,
            _ => looks_like_page(&self.body),
        }
    }
}

/// Whether `body` starts as an HTML page does.
fn looks_like_page(body: &[u8]) -> bool {
    let head = body[..body.len().min(SNIFF_BYTES)].to_ascii_lowercase();
    find(&head, b"<!doctype html", 0).is_some() || find(&head, b"<html", 0).is_some()
}

/// The time limit of one download, and the caller's cancellation, as one
/// [`gio::Cancellable`] that every request and read is given.
struct Deadline {
    /// Cancelled at the time limit or when the caller cancels.
    cancellable: gio::Cancellable,
    /// Set when the time limit cancelled it.
    timed_out: Arc<AtomicBool>,
    /// The caller's cancellable, and the handler that passes it on.
    outer: gio::Cancellable,
    handler: Option<gio::CancelledHandlerId>,
    /// Dropping it ends the watchdog.
    stop: Option<mpsc::Sender<()>>,
    watchdog: Option<thread::JoinHandle<()>>,
}

impl Deadline {
    /// Starts the clock of a download that `outer` can cancel.
    fn start(outer: &gio::Cancellable, limit: Duration) -> Self {
        let cancellable = gio::Cancellable::new();
        let timed_out = Arc::new(AtomicBool::new(false));
        let passed_on = cancellable.clone();
        let handler = outer.connect_cancelled(move |_| passed_on.cancel());
        let (stop, stopped) = mpsc::channel::<()>();
        let watched = cancellable.clone();
        let flag = Arc::clone(&timed_out);
        let watchdog = thread::Builder::new()
            .name("web icon deadline".to_owned())
            .spawn(move || {
                if let Err(mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(limit) {
                    flag.store(true, Ordering::SeqCst);
                    watched.cancel();
                }
            })
            .ok();
        Self {
            cancellable,
            timed_out,
            outer: outer.clone(),
            handler,
            stop: Some(stop),
            watchdog,
        }
    }

    /// Whether the download must end now.
    fn is_over(&self) -> bool {
        self.cancellable.is_cancelled()
    }

    /// Why it ended.
    fn reason(&self) -> WebIconError {
        if self.timed_out.load(Ordering::SeqCst) {
            WebIconError::TimedOut
        } else {
            WebIconError::Cancelled
        }
    }

    /// Why it ended, if it did, else `error`: a request that failed
    /// because it was cancelled failed for that reason.
    fn or(&self, error: WebIconError) -> WebIconError {
        if self.is_over() {
            self.reason()
        } else {
            error
        }
    }
}

impl Drop for Deadline {
    fn drop(&mut self) {
        if let Some(handler) = self.handler.take() {
            self.outer.disconnect_cancelled(handler);
        }
        self.stop.take();
        if let Some(watchdog) = self.watchdog.take() {
            let _ = watchdog.join();
        }
    }
}

/// Gives the proxy resolver a download uses: the desktop's, or a test's.
type Proxies = Arc<dyn Fn() -> gio::ProxyResolver + Send + Sync>;

/// Tells which `http` addresses a test's client may contact as if they
/// were `https`.
#[cfg(any(test, feature = "plain-http-for-tests"))]
type PlainHttp = Arc<dyn Fn(&WebAddress) -> bool + Send + Sync>;

/// Downloads icons, within [`TIME_LIMIT`] and [`MAX_BYTES`].
#[derive(Clone)]
pub struct WebIconClient {
    /// `OpenXplorer`, all that is said about the app.
    user_agent: String,
    time_limit: Duration,
    max_bytes: usize,
    classify: Classify,
    resolve: Resolve,
    proxies: Proxies,
    /// The `http` addresses a test's client contacts; none otherwise.
    #[cfg(any(test, feature = "plain-http-for-tests"))]
    plain_http: PlainHttp,
}

impl std::fmt::Debug for WebIconClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WebIconClient")
            .field("user_agent", &self.user_agent)
            .field("time_limit", &self.time_limit)
            .field("max_bytes", &self.max_bytes)
            .finish_non_exhaustive()
    }
}

impl Default for WebIconClient {
    fn default() -> Self {
        Self::new()
    }
}

impl WebIconClient {
    /// A client with the standard limits.
    pub fn new() -> Self {
        Self::with_limits(TIME_LIMIT, MAX_BYTES)
    }

    /// A client whose downloads end after `time_limit` and read at most
    /// `max_bytes` of an answer.
    pub fn with_limits(time_limit: Duration, max_bytes: usize) -> Self {
        Self {
            user_agent: "OpenXplorer".to_owned(),
            time_limit,
            max_bytes,
            classify: Arc::new(|address: SocketAddr| reach_of(address.ip())),
            resolve: Arc::new(resolve_name),
            proxies: Arc::new(gio::ProxyResolver::default),
            #[cfg(any(test, feature = "plain-http-for-tests"))]
            plain_http: Arc::new(|_: &WebAddress| false),
        }
    }

    /// This client, contacting `http` addresses as `https` ones: for
    /// tests, whose servers on 127.0.0.1 speak plain HTTP. Only a build
    /// of the tests has it.
    #[cfg(any(test, feature = "plain-http-for-tests"))]
    #[must_use]
    pub fn allowing_plain_http(mut self) -> Self {
        self.plain_http = Arc::new(|_: &WebAddress| true);
        self
    }

    /// This client, connecting directly, without asking the desktop's
    /// proxy settings: for tests, whose servers on 127.0.0.1 are reached
    /// directly. Only a build of the tests has it. (Asking the desktop
    /// first loads GIO's proxy modules, which can deadlock with another
    /// test starting the session bus at that moment; the app has its bus
    /// long before a download.)
    #[cfg(any(test, feature = "plain-http-for-tests"))]
    #[must_use]
    pub fn connecting_directly(mut self) -> Self {
        self.proxies = Arc::new(|| gio::SimpleProxyResolver::new(None, &[] as &[&str]));
        self
    }

    /// This client, contacting only the `http` addresses `allowed` names.
    #[cfg(test)]
    fn allowing_plain_http_to(
        mut self,
        allowed: impl Fn(&WebAddress) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.plain_http = Arc::new(allowed);
        self
    }

    /// This client, telling where addresses lead with `classify`: tests
    /// make a server on 127.0.0.1 count as public.
    #[cfg(test)]
    fn classifying_with(mut self, classify: impl Fn(SocketAddr) -> Reach + Send + Sync + 'static) -> Self {
        self.classify = Arc::new(classify);
        self
    }

    /// This client, resolving each address it connects to directly with
    /// `resolve`: tests give a name the address of a server on 127.0.0.1.
    #[cfg(test)]
    fn resolving_with(
        mut self,
        resolve: impl Fn(&WebAddress) -> Option<gio::NetworkAddress> + Send + Sync + 'static,
    ) -> Self {
        self.resolve = Arc::new(resolve);
        self
    }

    /// This client, asking `proxies` for the proxy of each address.
    #[cfg(test)]
    fn proxying_with(mut self, proxies: impl Fn() -> gio::ProxyResolver + Send + Sync + 'static) -> Self {
        self.proxies = Arc::new(proxies);
        self
    }

    /// The `User-Agent` sent.
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// Whether `address` may be contacted: an `https` one, or for a
    /// test's client an `http` one it allows.
    fn is_secure(&self, address: &WebAddress) -> bool {
        #[cfg(any(test, feature = "plain-http-for-tests"))]
        if (self.plain_http)(address) {
            return true;
        }
        address.is_https()
    }

    /// A session of its own for one request, on the thread that runs it:
    /// no cookie jar, no authentication, no language, the proxies of
    /// `proxies`, and, when it is given, `destination` as the only place
    /// it connects to, whatever the address names.
    fn session(
        &self,
        proxies: &gio::ProxyResolver,
        destination: Option<&gio::NetworkAddress>,
    ) -> soup::Session {
        let seconds = u32::try_from(self.time_limit.as_secs().max(1)).unwrap_or(u32::MAX);
        let mut builder = soup::Session::builder()
            .user_agent(self.user_agent.as_str())
            .timeout(seconds)
            .accept_language_auto(false)
            .max_conns_per_host(2)
            .proxy_resolver(proxies);
        if let Some(destination) = destination {
            builder = builder.remote_connectable(destination);
        }
        let session = builder.build();
        session.remove_feature_by_type(soup::AuthManager::static_type());
        session.remove_feature_by_type(soup::CookieJar::static_type());
        session
    }

    /// Downloads the icon at the address `typed`: the picture there, or
    /// the best icon the page there names, else the site's
    /// `/favicon.ico`. Each picture's bytes go to `decode`, given the
    /// download's own cancellable, until one decodes; its result is the
    /// answer. Blocks: run it off the main thread.
    ///
    /// # Errors
    ///
    /// A [`WebIconError`]: the address, the site or the picture refused,
    /// the time limit passed, or `cancellable` cancelled.
    pub fn download_icon<T>(
        &self,
        typed: &str,
        cancellable: &gio::Cancellable,
        mut decode: impl FnMut(Vec<u8>, &gio::Cancellable) -> Result<T, WebIconError>,
    ) -> Result<T, WebIconError> {
        let address = WebAddress::from_typed(typed)?;
        if !self.is_secure(&address) {
            return Err(WebIconError::NotHttps);
        }
        let deadline = Deadline::start(cancellable, self.time_limit);
        let fetching = Fetching {
            reach: Cell::new(self.typed_reach(&address)),
            deadline: &deadline,
        };
        let first = self.fetch(&fetching, &address, ACCEPT_ANY)?;
        if !first.is_page() {
            return decode(first.body, &deadline.cancellable).map_err(|error| deadline.or(error));
        }
        // Each icon's chain starts where the page's ended.
        let page_reach = fetching.reach.get();
        let candidates = icon_links(&first.body, &first.address, Some(&deadline.cancellable));
        let secure = candidates.iter().filter(|candidate| self.is_secure(candidate));
        for candidate in secure.take(MAX_CANDIDATES) {
            if deadline.is_over() {
                break;
            }
            fetching.reach.set(page_reach);
            let Ok(answer) = self.fetch(&fetching, candidate, ACCEPT_IMAGE) else {
                continue;
            };
            if answer.is_page() {
                continue;
            }
            if let Ok(decoded) = decode(answer.body, &deadline.cancellable) {
                return Ok(decoded);
            }
        }
        Err(deadline.or(WebIconError::NoIconFound))
    }

    /// Where the address the user typed leads, as far as the address
    /// tells: an IP address, written in full or as a number
    /// ([`numeric_ipv4`]), leads where it does, and a name that only
    /// exists on the user's own network ([`is_local_name`]) there. Any
    /// other name is `None`: its first request decides
    /// ([`WebIconClient::route`]).
    fn typed_reach(&self, typed: &WebAddress) -> Option<Reach> {
        match typed.ip() {
            Some(ip) => Some((self.classify)(SocketAddr::new(ip, typed.port()))),
            None if is_local_name(&typed.host()) => Some(Reach::Local),
            None => None,
        }
    }

    /// How `target` is reached: through the proxy the desktop names for
    /// it, without resolving its name here, or directly, at the addresses
    /// its name resolves to now, each checked, which the connection is
    /// then made to and to no others. A request leads to the user's own
    /// network when all the addresses it resolves to directly are there,
    /// else, or through a proxy, to the internet ([`Fetching::pass`]).
    fn route(&self, fetching: &Fetching<'_>, target: &WebAddress) -> Result<Route, WebIconError> {
        let deadline = fetching.deadline;
        let proxies = (self.proxies)();
        if !is_direct(target, &proxies, deadline) {
            if target.ip().is_some() || is_local_name(&target.host()) {
                return Err(WebIconError::ThroughProxy);
            }
            fetching.pass(Reach::Public);
            return Ok(Route {
                proxies,
                destination: None,
                connect_to: None,
            });
        }
        // Resolved through the address the session connects to, which
        // keeps what it resolved: the connection goes to the addresses
        // checked here.
        let destination = (self.resolve)(target).ok_or(WebIconError::NotWebAddress)?;
        let addresses = destination.enumerate();
        let mut reaches = Vec::new();
        while let Some(address) = addresses
            .next(Some(&deadline.cancellable))
            .map_err(|_| deadline.or(WebIconError::Unreachable))?
        {
            let Ok(address) = address.downcast::<gio::InetSocketAddress>() else {
                return Err(WebIconError::Unreachable);
            };
            reaches.push((self.classify)(SocketAddr::new(
                IpAddr::from(address.address()),
                address.port(),
            )));
        }
        if reaches.is_empty() {
            return Err(deadline.or(WebIconError::Unreachable));
        }
        let all_local = reaches.iter().all(|reach| *reach == Reach::Local);
        let settled_here = fetching.reach.get().is_none();
        let reach = fetching.pass(if all_local { Reach::Local } else { Reach::Public });
        if !reaches.iter().all(|target| may_connect(reach, *target)) {
            return Err(WebIconError::LocalAddress);
        }
        Ok(Route {
            proxies,
            destination: Some(destination),
            connect_to: (reach == Reach::Public || settled_here).then_some(reach),
        })
    }

    /// Fetches `first`, following at most [`MAX_REDIRECTS`] redirects, each
    /// checked before it is contacted, and reads the answer within the
    /// size limit.
    fn fetch(
        &self,
        fetching: &Fetching<'_>,
        first: &WebAddress,
        accept: &str,
    ) -> Result<Response, WebIconError> {
        let deadline = fetching.deadline;
        let mut target = first.clone();
        for redirects in 0..=MAX_REDIRECTS {
            if deadline.is_over() {
                return Err(deadline.reason());
            }
            if !self.is_secure(&target) {
                return Err(if redirects == 0 {
                    WebIconError::NotHttps
                } else {
                    WebIconError::RedirectRefused
                });
            }
            let route = self.route(fetching, &target)?;
            let session = self.session(&route.proxies, route.destination.as_ref());
            let message = get_request(&target.uri, accept);
            let stream = self.send(&session, fetching, &message, route.connect_to)?;
            let status = message.status_code();
            if REDIRECT_STATUSES.contains(&status) {
                let _ = stream.close(Some(&deadline.cancellable));
                if redirects == MAX_REDIRECTS {
                    return Err(WebIconError::TooManyRedirects);
                }
                let location = response_header(&message, "Location").ok_or(WebIconError::Status(status))?;
                target = target
                    .join(&location)
                    .map_err(|_| WebIconError::RedirectRefused)?;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(WebIconError::Status(status));
            }
            let declared = response_header(&message, "Content-Length")
                .and_then(|length| length.trim().parse::<u64>().ok());
            if declared.is_some_and(|length| length > self.max_bytes as u64) {
                return Err(WebIconError::TooLarge);
            }
            let media_type = message
                .response_headers()
                .and_then(|headers| headers.content_type())
                .map(|(media, _)| media.to_ascii_lowercase());
            let body = self.read_capped(&stream, deadline)?;
            return Ok(Response {
                address: target,
                media_type,
                body,
            });
        }
        Err(WebIconError::TooManyRedirects)
    }

    /// Sends `message` in `session`. When `connect_to` names where the
    /// address connected to must lead ([`Route::connect_to`]), the address
    /// each connection is about to be made to is checked again, as a
    /// second guard behind [`WebIconClient::route`], and the request is
    /// stopped before it connects to one that leads elsewhere.
    fn send(
        &self,
        session: &soup::Session,
        fetching: &Fetching<'_>,
        message: &soup::Message,
        connect_to: Option<Reach>,
    ) -> Result<gio::InputStream, WebIconError> {
        let deadline = fetching.deadline;
        let request = gio::Cancellable::new();
        let passed_on = request.clone();
        let handler = deadline
            .cancellable
            .connect_cancelled(move |_| passed_on.cancel());
        let refused = Rc::new(Cell::new(false));
        if let Some(required) = connect_to {
            let (refusing, stopping, classify) =
                (Rc::clone(&refused), request.clone(), Arc::clone(&self.classify));
            // Connected by name: soup3's typed `connect_network_event`
            // assumes a connection with every event, but libsoup sends
            // none with some (resolving), which would abort the app.
            message.connect_local("network-event", false, move |values| {
                let event = values
                    .get(1)
                    .and_then(|value| value.get::<gio::SocketClientEvent>().ok());
                if event != Some(gio::SocketClientEvent::Connecting) {
                    return None;
                }
                let address = values
                    .get(2)
                    .and_then(|value| value.get::<Option<gio::IOStream>>().ok().flatten())
                    .and_then(|connection| connection.downcast::<gio::SocketConnection>().ok())
                    .and_then(|connection| connection.remote_address().ok())
                    .and_then(|address| address.downcast::<gio::InetSocketAddress>().ok())
                    .map(|address| SocketAddr::new(IpAddr::from(address.address()), address.port()));
                let allowed = address.is_some_and(|address| classify(address) == required);
                if !allowed {
                    refusing.set(true);
                    stopping.cancel();
                }
                None
            });
        }
        let sent = session.send(message, Some(&request));
        if let Some(handler) = handler {
            deadline.cancellable.disconnect_cancelled(handler);
        }
        if refused.get() {
            return Err(WebIconError::LocalAddress);
        }
        sent.map_err(|_| deadline.or(WebIconError::Unreachable))
    }

    /// The whole of `stream`, refused once it passes the size limit, which
    /// stops reading there.
    fn read_capped(&self, stream: &gio::InputStream, deadline: &Deadline) -> Result<Vec<u8>, WebIconError> {
        let mut body = Vec::new();
        let mut buffer = vec![0_u8; READ_CHUNK];
        loop {
            if deadline.is_over() {
                return Err(deadline.reason());
            }
            let read = stream
                .read(&mut buffer[..], Some(&deadline.cancellable))
                .map_err(|_| deadline.or(WebIconError::Unreachable))?;
            if read == 0 {
                return Ok(body);
            }
            if body.len() + read > self.max_bytes {
                return Err(WebIconError::TooLarge);
            }
            body.extend_from_slice(&buffer[..read]);
        }
    }
}

/// What one download's fetches share.
struct Fetching<'a> {
    /// Where the chain of requests under way may lead: that of the address
    /// typed, `None` for a name until its first request decides, and
    /// public once the chain has passed a public request.
    reach: Cell<Option<Reach>>,
    deadline: &'a Deadline,
}

impl Fetching<'_> {
    /// Takes a request that leads to `request` into the chain, and gives
    /// where the chain may lead as it is checked: as decided so far, or,
    /// for the first request of a name typed, `request` itself. From then
    /// on, a chain that a public request has passed counts as public.
    fn pass(&self, request: Reach) -> Reach {
        let reach = self.reach.get().unwrap_or(request);
        self.reach
            .set(Some(if request == Reach::Public { request } else { reach }));
        reach
    }
}

/// How one request reaches its address.
struct Route {
    /// The proxy resolver the session asks.
    proxies: gio::ProxyResolver,
    /// For a direct connection, the address whose resolved addresses were
    /// checked, which the session connects to; `None` through a proxy.
    destination: Option<gio::NetworkAddress>,
    /// Where the address a direct connection is made to must lead, checked
    /// again as it connects: public for a public chain, local for a name
    /// typed that this request put on the user's own network; `None`
    /// unchecked, for a chain on the user's own network or a proxy.
    connect_to: Option<Reach>,
}

/// Whether `target` is connected to directly, without a proxy, whose
/// address would be the one a connection is made to.
fn is_direct(target: &WebAddress, proxies: &gio::ProxyResolver, deadline: &Deadline) -> bool {
    proxies
        .lookup(&target.as_str(), Some(&deadline.cancellable))
        .map_or(true, |proxies| proxies.iter().all(|proxy| proxy == "direct://"))
}

/// A `<link>` tag's attributes that matter here.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Link {
    rel: String,
    href: String,
    sizes: String,
    media_type: String,
}

/// How good an icon a link names is: lower is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum IconClass {
    /// A coloured vector icon, drawn sharp at any size.
    Vector,
    /// A raster icon, a PNG, ICO or other picture.
    Raster,
    /// The site's `/favicon.ico`, which the page did not name.
    Favicon,
    /// Safari's pinned-tab icon: a single-colour silhouette.
    Mask,
}

/// The icons the page `html` at `page` names, best first: coloured SVGs,
/// then raster icons from the largest, then `/favicon.ico`, then a
/// pinned-tab silhouette. Relative addresses are resolved against the
/// page's `<base>` or the page; addresses that are not web addresses
/// (`data:`, `file:`) are left out. Reading stops, with the icons found so
/// far, once `cancellable` is cancelled.
pub fn icon_links(html: &[u8], page: &WebAddress, cancellable: Option<&gio::Cancellable>) -> Vec<WebAddress> {
    let stopped = || cancellable.is_some_and(gio::Cancellable::is_cancelled);
    let (base, links) = link_tags(html, &stopped);
    let base = base
        .and_then(|base| page.join(&base).ok())
        .unwrap_or_else(|| page.clone());
    let mut ranked: Vec<(IconClass, std::cmp::Reverse<u32>, WebAddress)> = links
        .iter()
        .filter_map(|link| {
            let (class, size) = rank(link)?;
            let address = base.join(&link.href).ok()?;
            Some((class, std::cmp::Reverse(size), address))
        })
        .collect();
    if let Ok(favicon) = page.join("/favicon.ico") {
        ranked.push((IconClass::Favicon, std::cmp::Reverse(0), favicon));
    }
    // Stable: links of one class and size stay in the page's order.
    ranked.sort_by_key(|ranked| (ranked.0, ranked.1));
    let mut seen = std::collections::HashSet::new();
    ranked
        .into_iter()
        .map(|(_, _, address)| address)
        .filter(|address| seen.insert(address.as_str()))
        .collect()
}

/// The class and size of the icon `link` names, or `None` when it names
/// none.
fn rank(link: &Link) -> Option<(IconClass, u32)> {
    if link.href.trim().is_empty() {
        return None;
    }
    let rel = link.rel.to_ascii_lowercase();
    let tokens: Vec<&str> = rel.split_ascii_whitespace().collect();
    let is_mask = tokens.contains(&"mask-icon");
    let is_touch = tokens.iter().any(|token| token.starts_with("apple-touch-icon"));
    let is_icon = tokens.contains(&"icon");
    if !(is_icon || is_touch || is_mask) {
        return None;
    }
    if is_mask {
        return Some((IconClass::Mask, 0));
    }
    let sizes = link.sizes.to_ascii_lowercase();
    // Lower case already, so the comparison below ignores case.
    let href = link.href.to_ascii_lowercase();
    let path = href.split(['?', '#']).next().unwrap_or_default();
    let is_vector = link.media_type.eq_ignore_ascii_case("image/svg+xml")
        || sizes.split_ascii_whitespace().any(|size| size == "any")
        || path.rsplit('.').next() == Some("svg");
    if is_vector {
        return Some((IconClass::Vector, 0));
    }
    let declared = sizes
        .split_ascii_whitespace()
        .filter_map(|size| {
            let (width, height) = size.split_once('x')?;
            Some(width.parse::<u32>().ok()?.min(height.parse::<u32>().ok()?))
        })
        .max();
    // An Apple touch icon without sizes is Apple's 180 × 180.
    let size = declared.unwrap_or(if is_touch { 180 } else { 0 });
    Some((IconClass::Raster, size))
}

/// The page's first `<base href>` and its `<link>` tags, up to
/// [`MAX_LINKS`], read as a browser's tokenizer reads them until `<body>`
/// or `</head>`, or until `stopped` says to stop. Each byte is looked at
/// a bounded number of times, so the time grows with the page's length.
fn link_tags(html: &[u8], stopped: &dyn Fn() -> bool) -> (Option<String>, Vec<Link>) {
    let lower = html.to_ascii_lowercase();
    let mut base = None;
    let mut links = Vec::new();
    let mut at = 0;
    while let Some(open) = find(&lower, b"<", at) {
        if stopped() {
            break;
        }
        at = open + 1;
        let rest = &lower[at..];
        if rest.starts_with(b"!--") {
            at = find(&lower, b"-->", at + 3).map_or(lower.len(), |end| end + 3);
            continue;
        }
        if rest.starts_with(b"!") || rest.starts_with(b"?") {
            at = find(&lower, b">", at).map_or(lower.len(), |end| end + 1);
            continue;
        }
        if let Some(after) = rest.strip_prefix(b"/") {
            let name = tag_name(after);
            if name == b"head" {
                break;
            }
            at = find(&lower, b">", at).map_or(lower.len(), |end| end + 1);
            continue;
        }
        let name = tag_name(rest).to_vec();
        if name.is_empty() {
            // A `<` in text.
            continue;
        }
        let (attributes, end) = attributes(html, at + name.len(), stopped);
        at = end;
        match name.as_slice() {
            b"body" => break,
            b"link" => {
                let value = |wanted: &str| {
                    attributes
                        .iter()
                        .find(|(name, _)| name == wanted)
                        .map(|(_, value)| value.clone())
                        .unwrap_or_default()
                };
                links.push(Link {
                    rel: value("rel"),
                    href: value("href"),
                    sizes: value("sizes"),
                    media_type: value("type"),
                });
                if links.len() >= MAX_LINKS {
                    break;
                }
            }
            b"base" if base.is_none() => {
                base = attributes
                    .into_iter()
                    .find(|(name, _)| name == "href")
                    .map(|(_, value)| value);
            }
            raw if RAW_TEXT.contains(&raw) => {
                let mut closing = b"</".to_vec();
                closing.extend_from_slice(raw);
                at = find(&lower, &closing, at).unwrap_or(lower.len());
            }
            _ => {}
        }
    }
    (base, links)
}

/// Where `needle` first occurs in `haystack` from `from`.
fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let rest = haystack.get(from..)?;
    rest.windows(needle.len())
        .position(|window| window == needle)
        .map(|at| from + at)
}

/// The tag name at the start of `bytes`, in lower case if `bytes` is.
fn tag_name(bytes: &[u8]) -> &[u8] {
    if !bytes.first().is_some_and(u8::is_ascii_alphabetic) {
        return &[];
    }
    let end = bytes
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
        .unwrap_or(bytes.len());
    &bytes[..end]
}

/// The attributes of the tag whose name ends at `start`, as `(name in
/// lower case, value with character references decoded)`, and where the
/// tag ends; the end of the page once `stopped` says to stop.
fn attributes(html: &[u8], start: usize, stopped: &dyn Fn() -> bool) -> (Vec<(String, String)>, usize) {
    let mut attributes = Vec::new();
    let mut at = start;
    let skip_space = |at: &mut usize| {
        while html
            .get(*at)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        {
            *at += 1;
        }
    };
    loop {
        if stopped() {
            return (attributes, html.len());
        }
        skip_space(&mut at);
        match html.get(at) {
            None => return (attributes, html.len()),
            Some(b'>') => return (attributes, at + 1),
            Some(_) => {}
        }
        let name_start = at;
        // The first character of a name may be `=`, as in the HTML
        // tokenizer.
        at += 1;
        while html
            .get(at)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'/' | b'>' | b'='))
        {
            at += 1;
        }
        let name = String::from_utf8_lossy(&html[name_start..at]).to_ascii_lowercase();
        while html.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let mut value = String::new();
        if html.get(at) == Some(&b'=') {
            at += 1;
            while html.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            let (raw, end) = if let Some(&quote @ (b'"' | b'\'')) = html.get(at) {
                let close = html[at + 1..]
                    .iter()
                    .position(|byte| *byte == quote)
                    .map_or(html.len(), |end| at + 1 + end);
                (&html[at + 1..close], (close + 1).min(html.len()))
            } else {
                let close = html[at..]
                    .iter()
                    .position(|byte| byte.is_ascii_whitespace() || *byte == b'>')
                    .map_or(html.len(), |end| at + end);
                (&html[at..close], close)
            };
            value = decode_references(&String::from_utf8_lossy(raw));
            at = end;
        }
        if attributes.len() < MAX_ATTRIBUTES && !attributes.iter().any(|(known, _)| *known == name) {
            attributes.push((name, value));
        }
    }
}

/// `text` with the character references an address uses decoded:
/// `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and numeric ones. Others
/// stay as they are. A reference's `;` is looked for only within
/// [`MAX_REFERENCE`] bytes, so the time grows with the text's length.
fn decode_references(text: &str) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest.as_bytes()[1..]
            .iter()
            .take(MAX_REFERENCE)
            .position(|byte| *byte == b';')
            .map(|end| &rest[1..=end]);
        let character = reference.and_then(|reference| match reference {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            numeric => {
                let number = numeric.strip_prefix('#')?;
                let code = match number.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => number.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        if let (Some(reference), Some(character)) = (reference, character) {
            decoded.push(character);
            rest = &rest[reference.len() + 2..];
        } else {
            decoded.push('&');
            rest = &rest[1..];
        }
    }
    decoded.push_str(rest);
    decoded
}

/// The folder that keeps downloaded folder icons:
/// `$XDG_DATA_HOME/winspace/folder-icons`.
pub fn store_folder() -> PathBuf {
    glib::user_data_dir().join("winspace").join(STORE_FOLDER)
}

/// A PNG kept in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPng {
    /// Where it is kept.
    pub path: PathBuf,
    /// Whether this call made the file; `false` when the store had the
    /// same picture already, which a folder may show.
    pub created: bool,
}

/// Keeps the PNG `png`, one the app encoded itself, in `folder`, named by
/// its content's BLAKE3 hash. The same picture kept twice is one file. The
/// folder is made private to the user ([`private_directory`]).
///
/// # Errors
///
/// [`io::ErrorKind::InvalidData`] when `png` is not a PNG; the error of
/// making the folder or writing the file, among them `ELOOP` when the
/// folder is a symbolic link and a refusal when it is another user's;
/// [`io::ErrorKind::AlreadyExists`] when the picture's name in it is a
/// symbolic link or anything but a file. No link is ever followed.
pub fn store_png(png: &[u8], folder: &Path) -> io::Result<StoredPng> {
    if !png.starts_with(PNG_SIGNATURE) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a PNG"));
    }
    private_directory(folder)?;
    let path = folder.join(format!("{}.png", blake3::hash(png).to_hex()));
    // Kept already, by an earlier download of the same picture or one
    // that ran meanwhile; only a regular file counts.
    let existing = |path: PathBuf| match std::fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => Ok(StoredPng { path, created: false }),
        Ok(_) => Err(not_regular("the icon's name in the store is not a file")),
        Err(error) => Err(error),
    };
    match std::fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return existing(path),
    }
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(png)?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(&path) {
        Ok(_) => Ok(StoredPng { path, created: true }),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => existing(path),
        Err(error) => Err(error.error),
    }
}

/// The error for a name in the store that is not what it should be.
fn not_regular(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, what.to_owned())
}

/// The list of icons kept in folders, as text: a private file
/// ([`private_file`]), never read through a link, and refused past
/// [`MAX_KEPT_LIST`].
fn read_kept_list(folder: &Path) -> io::Result<String> {
    let path = folder.join(KEPT_IN_FOLDERS);
    let file = private_file(&path, PrivateFileOptions::default())?;
    Ok(read_limited_text(file, &path, MAX_KEPT_LIST)?)
}

/// The name of an icon in the store at `folder`: its hash and `.png`, or
/// `None` for any other file.
fn stored_name<'a>(path: &'a Path, folder: &Path) -> Option<&'a str> {
    if path.parent() != Some(folder) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let hash = name.strip_suffix(".png")?;
    (hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(name)
}

/// Whether `path` is an icon in the store at `folder`.
pub fn is_stored(path: &Path, folder: &Path) -> bool {
    stored_name(path, folder).is_some()
}

/// `GVfs`' metadata store, where `metadata::custom-icon` is kept:
/// `$XDG_DATA_HOME/gvfs-metadata`.
pub fn metadata_folder() -> PathBuf {
    glib::user_data_dir().join("gvfs-metadata")
}

/// Notes that the icon at `path`, in the store at `folder`, was written
/// into a folder's `.directory` too: such a file is never removed, since
/// the folder may have been copied or moved with it.
///
/// # Errors
///
/// The error of writing the note.
pub fn remember_kept_in_folder(path: &Path, folder: &Path) -> io::Result<()> {
    let Some(name) = stored_name(path, folder) else {
        return Ok(());
    };
    match read_kept_list(folder) {
        Ok(known) if known.lines().any(|line| line == name) => return Ok(()),
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let options = PrivateFileOptions {
        create: true,
        writable: true,
        ..PrivateFileOptions::default()
    };
    let mut file = private_file(&folder.join(KEPT_IN_FOLDERS), options)?;
    // Appended in one write, as another running copy of the app may add
    // a name meanwhile.
    rustix::fs::fcntl_setfl(
        &file,
        rustix::fs::fcntl_getfl(&file)? | rustix::fs::OFlags::APPEND,
    )?;
    file.write_all(format!("{name}\n").as_bytes())
}

/// Whether the icon at `path` may be removed from the store at `folder`:
/// it is one of the store's icons, it was never written into a folder's
/// `.directory`, and no file of the metadata store at `metadata` names it
/// (`GVfs` keeps every folder's `metadata::custom-icon` there, and an old
/// value until it rewrites its files). Anything that cannot be read
/// counts as naming it, so a file that may still be used is kept.
pub fn may_remove(path: &Path, folder: &Path, metadata: &Path) -> bool {
    let Some(name) = stored_name(path, folder) else {
        return false;
    };
    match read_kept_list(folder) {
        Ok(kept) if kept.lines().any(|line| line == name) => return false,
        Err(error) if error.kind() != io::ErrorKind::NotFound => return false,
        _ => {}
    }
    match std::fs::read_dir(metadata) {
        Ok(entries) => !entries
            .map(|entry| entry.map(|entry| entry.path()))
            .any(|entry| entry.map_or(true, |file| mentions(&file, name.as_bytes()))),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

/// Whether the metadata file `file` holds `name`; a file that cannot be
/// read, or is too large to read, counts as holding it.
fn mentions(file: &Path, name: &[u8]) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(file) else {
        return true;
    };
    if !metadata.is_file() {
        return false;
    }
    if metadata.len() > MAX_METADATA_FILE {
        return true;
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(file).and_then(|mut opened| opened.read_to_end(&mut bytes));
    read.is_err() || find(&bytes, name, 0).is_some()
}

#[cfg(any(test, feature = "plain-http-for-tests"))]
#[doc(hidden)]
pub mod test_server;

#[cfg(test)]
mod tests;
