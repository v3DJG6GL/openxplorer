// SPDX-License-Identifier: AGPL-3.0-only
//! PDFs written by the tests themselves, so no third-party file is ever
//! read: the smallest well-formed PDF of a few pages, each filled with one
//! color, one with an information dictionary of its own (a title, an
//! author), one locked by a password nobody knows, a damaged one, and a
//! small one that takes far too long to draw.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

/// A page's size, in points: a portrait page two wide by three tall.
const PAGE: (u32, u32) = (200, 300);

/// Writes a PDF at `path` whose pages are filled with `colors`, as red,
/// green and blue from 0 to 255, one page each.
pub(crate) fn write(path: &Path, colors: &[(u8, u8, u8)]) {
    fs::write(path, pdf(colors, PAGE, None)).expect("the PDF");
}

/// Writes a PDF at `path` of one gray page `size` points wide and tall.
pub(crate) fn write_page_of(path: &Path, size: (u32, u32)) {
    fs::write(path, pdf(&[(0x80, 0x80, 0x80)], size, None)).expect("the PDF");
}

/// Writes a PDF at `path` of `pages` gray pages whose information
/// dictionary holds `info`, as keys (`Title`, `Author`, `CreationDate`)
/// and their values. A date's value is written as it is (`D:2024…`);
/// every other value as UTF-16 text, so any character can be written,
/// control and direction characters included.
pub(crate) fn write_with_info(path: &Path, pages: usize, info: &[(&str, &str)]) {
    let mut objects = page_objects(&vec![(0x80, 0x80, 0x80); pages], PAGE);
    let mut dictionary = String::from("<<");
    for (key, value) in info {
        if key.ends_with("Date") {
            let _ = write!(dictionary, " /{key} ({value})");
        } else {
            let _ = write!(dictionary, " /{key} <FEFF");
            for unit in value.encode_utf16() {
                let _ = write!(dictionary, "{unit:04X}");
            }
            dictionary.push('>');
        }
    }
    dictionary.push_str(" >>");
    objects.push(dictionary);
    let trailer = format!(" /Info {} 0 R", objects.len());
    fs::write(path, serialized(&objects, &trailer)).expect("the PDF");
}

/// Writes a PDF at `path` locked by a password: `pdftoppm` cannot open it
/// without one.
pub(crate) fn write_locked(path: &Path) {
    // RC4 of 40 bits (revision 2), with owner and user keys that match no
    // password, the empty one included.
    let encrypt = "<< /Filter /Standard /V 1 /R 2 /P -44 \
        /O <0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef> \
        /U <fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210> >>";
    fs::write(path, pdf(&[(0x33, 0x66, 0xcc)], PAGE, Some(encrypt))).expect("the PDF");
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

/// A PDF whose pages, `size` points wide and tall, are filled with
/// `colors`, encrypted by the dictionary `encrypt` when there is one.
fn pdf(colors: &[(u8, u8, u8)], size: (u32, u32), encrypt: Option<&str>) -> Vec<u8> {
    let mut objects = page_objects(colors, size);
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

/// The catalog, page tree, pages and drawings of a PDF whose pages,
/// `size` points wide and tall, are filled with `colors`.
fn page_objects(colors: &[(u8, u8, u8)], size: (u32, u32)) -> Vec<String> {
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
    for (index, (red, green, blue)) in colors.iter().enumerate() {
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
    objects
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
