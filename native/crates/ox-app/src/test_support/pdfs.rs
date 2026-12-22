// SPDX-License-Identifier: AGPL-3.0-only
//! PDFs written by the tests themselves, so no third-party file is ever
//! read: the smallest well-formed PDF of a few pages, each filled with one
//! color, one locked by a password nobody knows, a damaged one, and a
//! small one that takes far too long to draw.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// A page's size, in points: a portrait page two wide by three tall.
const PAGE: (u32, u32) = (200, 300);

/// Writes a PDF at `path` whose pages are filled with `colors`, as red,
/// green and blue from 0 to 255, one page each.
pub(crate) fn write(path: &Path, colors: &[(u8, u8, u8)]) {
    fs::write(path, pdf(colors, &[PAGE], None)).expect("the PDF");
}

/// Writes a PDF at `path` of one gray page `size` points wide and tall.
pub(crate) fn write_page_of(path: &Path, size: (u32, u32)) {
    write_pages_of(path, &[size]);
}

/// Writes a PDF at `path` of gray pages, each of one of `sizes` points wide
/// and tall.
pub(crate) fn write_pages_of(path: &Path, sizes: &[(u32, u32)]) {
    let colors = vec![(0x80, 0x80, 0x80); sizes.len()];
    fs::write(path, pdf(&colors, sizes, None)).expect("the PDF");
}

/// A line of text on a page of [`write_text`]: how far its start is from
/// the page's left and bottom edges, in points, and its words.
pub(crate) type TextLine = (u32, u32, &'static str);

/// Writes a PDF at `path` whose pages are `turned` by so many degrees and
/// have the lines of `pages` in 12 point Helvetica, a page of [`PAGE`]
/// each; a page without lines is blank, as a scan is to a reader.
pub(crate) fn write_text(path: &Path, turned: u32, pages: &[Vec<TextLine>]) {
    let contents: Vec<String> = pages
        .iter()
        .map(|lines| {
            lines.iter().fold(String::new(), |mut drawing, (x, y, text)| {
                let _ = writeln!(drawing, "BT /F1 12 Tf {x} {y} Td ({text}) Tj ET");
                drawing
            })
        })
        .collect();
    write_contents(path, turned, &contents);
}

/// Writes a PDF at `path` of `pages` pages, each with as many words as
/// poppler reads on one: 25,000 signs squeezed far apart for their width.
pub(crate) fn write_crowded(path: &Path, pages: usize) {
    let signs = "&".repeat(400);
    let drawing = (0..168).fold(String::new(), |mut drawing, index| {
        let (x, y) = (10 + index % 3 * 60, 290 - index / 3 * 5);
        let _ = writeln!(drawing, "BT /F1 4 Tf 1 Tz {x} {y} Td ({signs}) Tj ET");
        drawing
    });
    write_contents(path, 0, &vec![drawing; pages]);
}

/// Writes a PDF at `path` with a page turned `turned` degrees for each of
/// `contents`, what it draws.
fn write_contents(path: &Path, turned: u32, contents: &[String]) {
    let kids: Vec<String> = (0..contents.len())
        .map(|index| format!("{} 0 R", 4 + 2 * index))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            contents.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for (index, drawing) in contents.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Rotate {turned} /Contents {} 0 R \
             /Resources << /Font << /F1 3 0 R >> >> >>",
            PAGE.0,
            PAGE.1,
            5 + 2 * index
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{drawing}endstream",
            drawing.len()
        ));
    }
    fs::write(path, serialized(&objects, "")).expect("the PDF");
}

/// Writes a PDF at `path` of one page `media` points large, cropped to
/// `crop` from its lower left corner, filled blue all over its media.
pub(crate) fn write_cropped(path: &Path, media: (u32, u32), crop: (u32, u32)) {
    let drawing = format!("0 0 1 rg 0 0 {} {} re f\n", media.0, media.1);
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /CropBox [0 0 {} {}] /Contents 4 0 R >>",
            media.0, media.1, crop.0, crop.1
        ),
        format!("<< /Length {} >>\nstream\n{drawing}endstream", drawing.len()),
    ];
    fs::write(path, serialized(&objects, "")).expect("the PDF");
}

/// Writes a PDF at `path` locked by a password: `pdftoppm` cannot open it
/// without one.
pub(crate) fn write_locked(path: &Path) {
    // RC4 of 40 bits (revision 2), with owner and user keys that match no
    // password, the empty one included.
    let encrypt = "<< /Filter /Standard /V 1 /R 2 /P -44 \
        /O <0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef> \
        /U <fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210> >>";
    fs::write(path, pdf(&[(0x33, 0x66, 0xcc)], &[PAGE], Some(encrypt))).expect("the PDF");
}

/// Writes a damaged PDF at `path`: a PDF's header, then nothing a reader
/// can make a page of.
pub(crate) fn write_damaged(path: &Path) {
    fs::write(path, b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 9 0 R\nbroken").expect("the PDF");
}

/// Writes a PDF at `path` whose one page takes `pdftoppm` far longer than
/// any time limit to draw, though the file is small: forms that each draw
/// the one before ten times, nine deep, a billion squares in all.
pub(crate) fn write_slow(path: &Path) {
    const DEPTH: usize = 9;
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R \
             /Resources << /XObject << /F{DEPTH} {} 0 R >> >> >>",
            PAGE.0,
            PAGE.1,
            5 + DEPTH
        ),
    ];
    let page = format!("/F{DEPTH} Do\n");
    objects.push(format!("<< /Length {} >>\nstream\n{page}endstream", page.len()));
    // Form `F0` is object 5, `F1` object 6, and so on.
    for depth in 0..=DEPTH {
        let (drawing, resources) = if depth == 0 {
            ("0 0 1 1 re f\n".to_owned(), String::new())
        } else {
            (
                format!("/F{} Do\n", depth - 1).repeat(10),
                format!(
                    "/Resources << /XObject << /F{} {} 0 R >> >> ",
                    depth - 1,
                    4 + depth
                ),
            )
        };
        objects.push(format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 {} {}] {resources}/Length {} >>\nstream\n{drawing}endstream",
            PAGE.0,
            PAGE.1,
            drawing.len()
        ));
    }
    fs::write(path, serialized(&objects, "")).expect("the PDF");
}

/// A PDF whose pages, `sizes` points wide and tall, in turn, are filled
/// with `colors`, encrypted by the dictionary `encrypt` when there is one.
fn pdf(colors: &[(u8, u8, u8)], sizes: &[(u32, u32)], encrypt: Option<&str>) -> Vec<u8> {
    let page_count = colors.len();
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {page_count} >>",
            (0..page_count)
                .map(|index| format!("{} 0 R", 3 + 2 * index))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    ];
    for (index, ((red, green, blue), size)) in colors.iter().zip(sizes.iter().cycle()).enumerate() {
        let channel = |value: u8| format!("{:.3}", f64::from(value) / 255.0);
        let drawing = format!(
            "{} {} {} rg 0 0 {} {} re f\n",
            channel(*red),
            channel(*green),
            channel(*blue),
            size.0,
            size.1
        );
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R /Resources << >> >>",
            size.0,
            size.1,
            4 + 2 * index
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{drawing}endstream",
            drawing.len()
        ));
    }
    if let Some(encrypt) = encrypt {
        objects.push(encrypt.to_owned());
    }
    let encryption = encrypt.map_or_else(String::new, |_| {
        format!(
            " /Encrypt {} 0 R /ID [<00112233445566778899aabbccddeeff> <00112233445566778899aabbccddeeff>]",
            objects.len()
        )
    });
    serialized(&objects, &encryption)
}

/// The PDF of `objects`, numbered from 1 with the catalog first, with
/// `trailer` added to its trailer's keys.
fn serialized(objects: &[String], trailer: &str) -> Vec<u8> {
    let mut bytes = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        let _ = write!(bytes, "{} 0 obj\n{object}\nendobj\n", index + 1);
    }
    let xref = bytes.len();
    let _ = write!(bytes, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(bytes, "{offset:010} 00000 n ");
    }
    let _ = write!(
        bytes,
        "trailer\n<< /Size {} /Root 1 0 R{trailer} >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    bytes.into_bytes()
}
