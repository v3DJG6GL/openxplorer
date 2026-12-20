// SPDX-License-Identifier: AGPL-3.0-only
//! Folder icons downloaded from a scripted server on 127.0.0.1, drawn in
//! the picture decoder and kept as clean PNGs.

use gtk::gdk_pixbuf::Pixbuf;
use ox_core::web_icon::test_server::{Answer, Server};

use super::*;
use crate::test_support::pictures::png_sized;

/// An icon file holding one 32-bit bitmap of each size, each of one
/// colour (blue, green, red, alpha), as Windows programs write them.
fn icon(frames: &[(u8, [u8; 4])]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = frames
        .iter()
        .map(|&(size, colour)| {
            let side = u32::from(size);
            let mut image = Vec::new();
            image.extend_from_slice(&40_u32.to_le_bytes());
            image.extend_from_slice(&side.to_le_bytes());
            image.extend_from_slice(&(side * 2).to_le_bytes());
            image.extend_from_slice(&[1, 0, 32, 0]);
            image.extend_from_slice(&[0; 24]);
            image.extend_from_slice(&colour.repeat(usize::from(size) * usize::from(size)));
            let mask_row = usize::try_from(side.div_ceil(32) * 4).expect("a short row");
            image.extend_from_slice(&vec![0; mask_row * usize::from(size)]);
            image
        })
        .collect();
    let count = u16::try_from(frames.len()).expect("a few frames");
    let mut file = vec![0, 0, 1, 0];
    file.extend_from_slice(&count.to_le_bytes());
    let mut offset = 6 + 16 * u32::from(count);
    for (&(size, _), image) in frames.iter().zip(&images) {
        file.extend_from_slice(&[size, size, 0, 0, 1, 0, 32, 0]);
        let length = u32::try_from(image.len()).expect("a short image");
        file.extend_from_slice(&length.to_le_bytes());
        file.extend_from_slice(&offset.to_le_bytes());
        offset += length;
    }
    for image in images {
        file.extend_from_slice(&image);
    }
    file
}

/// Downloads `url` as Change Icon's Download does.
fn download(url: &str) -> Result<PathBuf, Failure> {
    download_folder_icon(&client(), url, &gio::Cancellable::new()).map(|stored| stored.path)
}

/// The kept icon at `path`: a PNG of the app's, in the store, named by
/// its hash; read back as pixels.
fn kept(path: &std::path::Path) -> Pixbuf {
    assert_eq!(path.parent(), Some(web_icon::store_folder().as_path()));
    let bytes = std::fs::read(path).expect("the icon is kept");
    assert!(bytes.starts_with(web_icon::PNG_SIGNATURE), "a PNG is kept");
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some(format!("{}.png", blake3_hex(&bytes)).as_str())
    );
    Pixbuf::from_file(path).expect("a PNG")
}

fn blake3_hex(bytes: &[u8]) -> String {
    // The store's own name for these bytes, computed the same way.
    let folder = tempfile::tempdir().expect("a folder");
    let path = web_icon::store_png(bytes, folder.path()).expect("kept").path;
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .expect("a name")
        .to_owned()
}

/// The colour of the pixel at the middle of `pixbuf`, as RGBA.
fn middle(pixbuf: &Pixbuf) -> [u8; 4] {
    let bytes = pixbuf.read_pixel_bytes();
    let channels = usize::try_from(pixbuf.n_channels()).expect("channels");
    let stride = usize::try_from(pixbuf.rowstride()).expect("stride");
    let (x, y) = (
        usize::try_from(pixbuf.width() / 2).expect("x"),
        usize::try_from(pixbuf.height() / 2).expect("y"),
    );
    let at = y * stride + x * channels;
    let alpha = if channels == 4 { bytes[at + 3] } else { 255 };
    [bytes[at], bytes[at + 1], bytes[at + 2], alpha]
}

/// A PNG's address gives the PNG, drawn again and kept as the app's own
/// PNG in the store, at its own size.
#[test]
fn a_png_address_keeps_a_clean_png() {
    let server = Server::start(|_| Answer::Status(404));
    let original = png_sized(24, 24, 0x002E_7D32);
    server.answer_at("/icons/fern.png", Answer::Body("image/png", original.clone()));
    let path = download(&server.url("/icons/fern.png")).expect("an icon");
    let pixbuf = kept(&path);
    assert_eq!((pixbuf.width(), pixbuf.height()), (24, 24));
    assert_eq!(middle(&pixbuf), [0x2E, 0x7D, 0x32, 0xFF]);
    // The same icon twice is one file.
    assert_eq!(download(&server.url("/icons/fern.png")).expect("again"), path);
}

/// An SVG's address gives the picture drawn as a PNG.
#[test]
fn an_svg_address_is_drawn_as_a_png() {
    let server = Server::start(|_| Answer::Status(404));
    server.answer_at(
        "/icons/lake.svg",
        Answer::Body(
            "image/svg+xml",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"48\" height=\"48\" viewBox=\"0 0 48 48\">\
         <rect width=\"48\" height=\"48\" fill=\"#1565c0\"/></svg>"
                .into(),
        ),
    );
    let path = download(&server.url("/icons/lake.svg")).expect("an icon");
    let pixbuf = kept(&path);
    assert!(pixbuf.width() >= 48, "{}", pixbuf.width());
    assert_eq!(middle(&pixbuf), [0x15, 0x65, 0xC0, 0xFF]);
}

/// An icon file with several sizes gives its largest picture.
#[test]
fn an_ico_with_several_sizes_gives_its_largest() {
    let server = Server::start(|_| Answer::Status(404));
    let red = [0x00, 0x00, 0xFF, 0xFF];
    let blue = [0xFF, 0x00, 0x00, 0xFF];
    let green = [0x00, 0xFF, 0x00, 0xFF];
    server.answer_at(
        "/favicon.ico",
        Answer::Body(
            "image/vnd.microsoft.icon",
            icon(&[(16, red), (48, green), (32, blue)]),
        ),
    );
    let path = download(&server.url("/favicon.ico")).expect("an icon");
    let pixbuf = kept(&path);
    assert_eq!((pixbuf.width(), pixbuf.height()), (48, 48));
    assert_eq!(middle(&pixbuf), [0x00, 0xFF, 0x00, 0xFF]);
}

/// A site's page is read for its icons; relative and absolute addresses
/// are both followed, the best icon is kept, and a page without one falls
/// back to `/favicon.ico`.
#[test]
fn a_sites_page_gives_its_icon() {
    let server = Server::start(|_| Answer::Status(404));
    let touch = server.url("/static/touch.png");
    server.answer_at(
        "/garden/",
        Answer::Body(
            "text/html; charset=utf-8",
            format!(
                "<!doctype html><html><head><title>Fictional Garden Club</title>\
             <link rel=\"icon\" href=\"leaf-16.png\" sizes=\"16x16\">\
             <link rel=\"apple-touch-icon\" href=\"{touch}\"></head><body></body></html>"
            )
            .into(),
        ),
    );
    server.answer_at(
        "/garden/leaf-16.png",
        Answer::Body("image/png", png_sized(16, 16, 0xFF_00_00)),
    );
    server.answer_at(
        "/static/touch.png",
        Answer::Body("image/png", png_sized(180, 180, 0x00_80_00)),
    );
    let path = download(&server.url("/garden/")).expect("an icon");
    assert_eq!(kept(&path).width(), 180);
    assert_eq!(server.paths(), ["/garden/", "/static/touch.png"]);

    let plain = Server::start(|_| Answer::Status(404));
    plain.answer_at(
        "/",
        Answer::Body(
            "text/html",
            "<!DOCTYPE html><html><head><title>Fictional</title></head></html>".into(),
        ),
    );
    plain.answer_at(
        "/favicon.ico",
        Answer::Body(
            "image/x-icon",
            icon(&[(16, [0, 0, 0xFF, 0xFF]), (32, [0xFF, 0, 0, 0xFF])]),
        ),
    );
    let path = download(&plain.url("/")).expect("the favicon");
    assert_eq!(kept(&path).width(), 32);
    assert_eq!(plain.paths(), ["/", "/favicon.ico"]);
}

/// Something that is not a picture is refused before anything could be
/// kept ([`download_folder_icon`] keeps only a picture that decoded); a
/// page with no icon at all says so. The store's files are not counted:
/// the other tests keep icons there meanwhile.
#[test]
fn what_is_not_a_picture_is_refused() {
    let server = Server::start(|_| Answer::Status(404));
    server.answer_at(
        "/notes.txt",
        Answer::Body("text/plain", "Fictional notes, not a picture.".into()),
    );
    server.answer_at(
        "/fake.png",
        Answer::Body("image/png", b"\x89PNG\r\n\x1a\nnot really".to_vec()),
    );
    server.answer_at(
        "/",
        Answer::Body("text/html", "<!DOCTYPE html><html><head></head></html>".into()),
    );
    assert!(matches!(
        download(&server.url("/notes.txt")),
        Err(Failure::Web(WebIconError::NotAnImage))
    ));
    assert!(matches!(
        download(&server.url("/fake.png")),
        Err(Failure::Web(WebIconError::NotAnImage))
    ));
    assert!(matches!(
        download(&server.url("/")),
        Err(Failure::Web(WebIconError::NoIconFound))
    ));
}

/// An SVG is drawn without anything it links to: a picture on the web is
/// never fetched (the server sees no request for it) and a local file is
/// never read into it.
#[test]
fn an_svg_fetches_and_reads_nothing_it_links_to() {
    let server = Server::start(|_| Answer::Status(404));
    server.answer_at(
        "/leak.png",
        Answer::Body("image/png", png_sized(48, 48, 0xFF_00_00)),
    );
    server.answer_at(
        "/sprite.svg",
        Answer::Body(
            "image/svg+xml",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"/>".into(),
        ),
    );
    let folder = tempfile::tempdir().expect("a folder");
    let local = folder.path().join("Red square.png");
    std::fs::write(&local, png_sized(48, 48, 0xFF_00_00)).expect("a local picture");
    let local_uri = gio::File::for_path(&local).uri();
    let leak = server.url("/leak.png");
    let sprite = server.url("/sprite.svg#mark");
    server.answer_at(
        "/icons/linked.svg",
        Answer::Body(
            "image/svg+xml",
            format!(
                "<?xml version=\"1.0\"?>\
             <svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
             xmlns:xi=\"http://www.w3.org/2001/XInclude\" width=\"48\" height=\"48\">\
             <style>@import url(\"{leak}\");</style>\
             <rect width=\"48\" height=\"48\" fill=\"#1565c0\"/>\
             <image href=\"{leak}\" width=\"48\" height=\"48\"/>\
             <image xlink:href=\"{local_uri}\" width=\"48\" height=\"48\"/>\
             <use href=\"{sprite}\"/>\
             <text><xi:include href=\"{local_uri}\" parse=\"text\"/></text></svg>"
            )
            .into(),
        ),
    );
    let path = download(&server.url("/icons/linked.svg")).expect("the SVG is drawn");
    assert_eq!(
        server.paths(),
        ["/icons/linked.svg"],
        "nothing it links to is fetched"
    );
    // Blue, not the red of either linked picture.
    assert_eq!(middle(&kept(&path)), [0x15, 0x65, 0xC0, 0xFF]);

    // An external entity is not fetched either; the SVG is refused.
    let entity = server.url("/entity.xml");
    server.answer_at("/entity.xml", Answer::Body("text/plain", "Fictional".into()));
    server.answer_at(
        "/icons/entity.svg",
        Answer::Body(
            "image/svg+xml",
            format!(
                "<?xml version=\"1.0\"?><!DOCTYPE svg [<!ENTITY outside SYSTEM \"{entity}\">]>\
             <svg xmlns=\"http://www.w3.org/2000/svg\" width=\"48\" height=\"48\">\
             <rect width=\"48\" height=\"48\" fill=\"#1565c0\"/><text>&outside;</text></svg>"
            )
            .into(),
        ),
    );
    let _ = download(&server.url("/icons/entity.svg"));
    assert!(
        !server.paths().contains(&"/entity.xml".to_owned()),
        "{:?}",
        server.paths()
    );
}

/// Each refusal has words of its own, and a download the user stopped
/// says nothing.
#[test]
fn every_refusal_says_what_happened() {
    let failures = [
        WebIconError::NotWebAddress,
        WebIconError::NotHttps,
        WebIconError::Unreachable,
        WebIconError::Status(404),
        WebIconError::TooManyRedirects,
        WebIconError::RedirectRefused,
        WebIconError::TooLarge,
        WebIconError::NotAnImage,
        WebIconError::NoIconFound,
        WebIconError::TimedOut,
        WebIconError::LocalAddress,
        WebIconError::ThroughProxy,
    ];
    let messages: Vec<String> = failures
        .into_iter()
        .map(|failure| Failure::Web(failure).message().expect("a message"))
        .collect();
    let distinct: std::collections::HashSet<&String> = messages.iter().collect();
    assert_eq!(distinct.len(), messages.len(), "{messages:?}");
    assert!(messages[3].contains("404"));
    assert_eq!(Failure::Web(WebIconError::Cancelled).message(), None);
}
