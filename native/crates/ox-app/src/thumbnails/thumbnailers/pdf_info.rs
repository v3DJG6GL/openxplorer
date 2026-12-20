// SPDX-License-Identifier: AGPL-3.0-only
//! What poppler's `pdfinfo` says of a PDF, for the Details pane and the
//! Details tab of Properties (PROP-043): its title, author, page count and
//! the like, read in the sandbox the PDF's pages are drawn in.
//!
//! A PDF the user may have downloaded from anywhere is never parsed in
//! the app: `pdfinfo` (of the same poppler-utils as `pdftoppm`) reads it
//! in the thumbnailers' sandbox ([`super::Sandbox`]: no network, no
//! session bus, the PDF alone of the user's files, read-only, within the
//! thumbnailers' memory, file-size, processor and process limits) for at
//! most [`TIMEOUT`], and is stopped at once when the selection changes.
//! Its output goes to a file the app opened itself, in the sandbox's
//! private folder, and is read back through the app's own descriptor, so
//! nothing the program does in that folder (a link put in its place) can
//! make the app read another file; only the first [`LINE_LIMIT`] bytes
//! of each line are kept, so a title of a megabyte neither fills memory
//! nor hides the lines `pdfinfo` writes after it. Without bubblewrap or `pdfinfo` nothing is read, and the
//! PDF has no rows of its own; `pdftoppm` is not needed. A file a cloud
//! client keeps online only is never read (DEV-016).

use std::fs;
use std::io::{BufRead, Read, Seek};
use std::path::Path;
use std::time::Duration;

use gtk::gio;
use gtk::prelude::*;

use super::{documents, installed_program, run_writing, Thumbnailer, Workspace};

/// poppler's program that describes a PDF.
const PROGRAM: &str = "pdfinfo";

/// The longest `pdfinfo` may take: it reads a PDF's cross-reference table,
/// its information dictionary and its page tree, never its pages'
/// drawings, so a PDF that takes longer is made to.
pub(crate) const TIMEOUT: Duration = Duration::from_secs(5);

/// The most of each line of `pdfinfo`'s output the app keeps: more than
/// the 1024 characters a value shows at its longest, in any script, so a
/// longer value is still seen to be cut.
const LINE_LIMIT: usize = 8 * 1024;

/// The most of `pdfinfo`'s output the app reads: all it can write within
/// the sandbox's limit on a file's size, so its own last lines (Pages,
/// Encrypted, PDF version) are always read, after any title.
const READ_LIMIT: u64 = super::FILE_SIZE_LIMIT;

/// What `pdfinfo` said of a PDF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PdfInfo {
    /// What it wrote, as UTF-8 (a broken byte replaced), each line cut
    /// at [`LINE_LIMIT`] bytes.
    Text(String),
    /// The PDF is locked by a password, so nothing else of it can be read.
    Locked,
}

/// What `pdfinfo` says of the PDF at `path`, or `None` when nothing reads
/// PDFs here (no bubblewrap or no `pdfinfo`), the file is no plain file
/// or has no PDF's header, `pdfinfo` could not read it (damaged), or it
/// was stopped by [`TIMEOUT`] or `cancellation`. Blocks: run it off the
/// main thread.
pub(crate) fn pdf_info(path: &Path, cancellation: &gio::Cancellable) -> Option<PdfInfo> {
    if !installed_program(PROGRAM) {
        return None;
    }
    let sandbox = sandbox()?;
    // A file a cloud client keeps online only would be downloaded by
    // reading it (DEV-016): its state is asked again right before, so a
    // file whose space was freed up since it was listed is not read.
    if crate::online_only::is_online_only_path(path) {
        return None;
    }
    // Noise under a PDF's name, a pipe or a device never reaches pdfinfo.
    if !documents::has_pdf_header(path)? {
        return None;
    }
    let workspace = Workspace::new()?;
    let create = |name: &str| {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(workspace.path().join(name))
            .ok()
    };
    let (stdout, stderr) = (create("info")?, create("errors")?);
    let (mut info, mut errors) = (stdout.try_clone().ok()?, stderr.try_clone().ok()?);
    let words = [PROGRAM, "-isodates", "-enc", "UTF-8", "%i"];
    let program = Thumbnailer {
        command: words.iter().map(|word| (*word).to_owned()).collect(),
        types: Vec::new(),
    };
    let command = sandbox.command(&program, path, workspace.path(), 0);
    #[cfg(test)]
    READ_PDFS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(path.to_path_buf());
    let status = run_writing(
        &command,
        sandbox.needs_runtime_dir(),
        cancellation,
        TIMEOUT,
        Some((stdout, stderr)),
    )?;
    if cancellation.is_cancelled() {
        return None;
    }
    if status.success() {
        return read_back(&mut info).map(PdfInfo::Text);
    }
    // pdfinfo says so when the PDF needs a password it was not given.
    let said = read_back(&mut errors).unwrap_or_default();
    said.contains("Incorrect password").then_some(PdfInfo::Locked)
}

/// The sandbox `pdfinfo` runs in: the one `pdftoppm` runs in
/// ([`super::poppler_sandbox`]), whether or not `pdftoppm` is installed
/// too; `None` without a working bubblewrap.
#[cfg(not(test))]
fn sandbox() -> Option<super::Sandbox> {
    super::poppler_sandbox()
}

/// The sandbox a test chose with [`documents::UsedPdfSandbox`]: none
/// unless it chose one.
#[cfg(test)]
fn sandbox() -> Option<super::Sandbox> {
    documents::pdf_thumbnail_sandbox()
}

/// What `file` holds, as UTF-8 (a broken byte replaced), each line cut
/// at [`LINE_LIMIT`] bytes and the rest of it skipped, read to its end or
/// to [`READ_LIMIT`] bytes: nothing more than a few kilobytes a line is
/// ever kept.
fn read_back(file: &mut fs::File) -> Option<String> {
    file.rewind().ok()?;
    let mut reader = std::io::BufReader::new(file.take(READ_LIMIT));
    let mut kept = Vec::new();
    let mut line_length = 0;
    loop {
        let buffer = reader.fill_buf().ok()?;
        if buffer.is_empty() {
            break;
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let body = &buffer[..end.unwrap_or(buffer.len())];
        let room = LINE_LIMIT.saturating_sub(line_length);
        kept.extend_from_slice(&body[..body.len().min(room)]);
        line_length += body.len();
        let used = match end {
            Some(end) => {
                kept.push(b'\n');
                line_length = 0;
                end + 1
            }
            None => buffer.len(),
        };
        reader.consume(used);
    }
    Some(String::from_utf8_lossy(&kept).into_owned())
}

/// The paths of the PDFs `pdfinfo` was started for in this run, for
/// tests.
#[cfg(test)]
static READ_PDFS: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Whether `pdfinfo` was started for the PDF at `path`, for tests.
#[cfg(test)]
pub(crate) fn read_pdf(path: &Path) -> bool {
    READ_PDFS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|read| read == path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::pdfs;

    /// `pdfinfo` reads a PDF's own properties in the sandbox; a damaged
    /// PDF, or a file that is no PDF, gives nothing, and a PDF locked by
    /// a password says only that.
    ///
    /// parity: PROP-043
    #[gtk::test]
    fn pdfinfo_reads_a_pdf_in_the_sandbox() {
        let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
            return;
        };
        if !installed_program(PROGRAM) {
            eprintln!("skipped: pdfinfo is not installed");
            return;
        }
        let folder = tempfile::tempdir().expect("a temporary folder");
        let plan = folder.path().join("Quarterly plan.pdf");
        pdfs::write_with_info(
            &plan,
            3,
            &[("Title", "Quarterly plan"), ("Author", "Example Author")],
        );
        let cancellation = gio::Cancellable::new();

        let Some(PdfInfo::Text(text)) = pdf_info(&plan, &cancellation) else {
            panic!("pdfinfo read nothing of a well-formed PDF");
        };
        assert!(text
            .lines()
            .any(|line| line.starts_with("Title:") && line.ends_with("Quarterly plan")));
        assert!(text
            .lines()
            .any(|line| line.starts_with("Pages:") && line.ends_with('3')));

        let locked = folder.path().join("Locked.pdf");
        pdfs::write_locked(&locked);
        assert_eq!(pdf_info(&locked, &cancellation), Some(PdfInfo::Locked));

        let damaged = folder.path().join("Damaged.pdf");
        pdfs::write_damaged(&damaged);
        assert_eq!(pdf_info(&damaged, &cancellation), None);

        let noise = folder.path().join("Noise.pdf");
        fs::write(&noise, b"not a PDF at all").expect("a file");
        assert_eq!(pdf_info(&noise, &cancellation), None);
        assert!(
            !read_pdf(&noise),
            "a file without a PDF's header never reaches pdfinfo"
        );

        cancellation.cancel();
        assert_eq!(
            pdf_info(&plan, &cancellation),
            None,
            "a cancelled read gives nothing"
        );
    }

    /// A PDF a cloud client keeps online only is never opened, nor handed
    /// to `pdfinfo`: its state is asked right before it would be read,
    /// whatever the listing said; a PDF that is here is read as anywhere.
    ///
    /// parity: PROP-043, DEV-016
    #[gtk::test]
    fn an_online_only_pdf_is_never_read() {
        use ox_core::cloud_files::{self, OpenWatch};

        let Some(_pdfs) = documents::UsedPdfSandbox::new() else {
            return;
        };
        if !installed_program(PROGRAM) {
            eprintln!("skipped: pdfinfo is not installed");
            return;
        }
        let folder = tempfile::tempdir().expect("a temporary folder");
        if !cloud_files::keeps_user_attributes_for_tests(folder.path()) {
            return;
        }
        let away = folder.path().join("Away.pdf");
        let here = folder.path().join("Here.pdf");
        pdfs::write_with_info(&away, 1, &[("Title", "Quarterly plan")]);
        pdfs::write_with_info(&here, 1, &[("Title", "Quarterly plan")]);
        cloud_files::mark_for_tests(&away, 1, 0).expect("attribute");
        cloud_files::mark_for_tests(&here, 0, 0).expect("attribute");
        let _mount = cloud_files::pretend_openvfs_mount(folder.path());
        let watch = OpenWatch::new(&[&away]);
        let cancellation = gio::Cancellable::new();

        assert_eq!(pdf_info(&away, &cancellation), None);
        assert!(!watch.opened(), "the online-only PDF was opened");
        assert!(!read_pdf(&away), "pdfinfo never started for it");
        assert!(matches!(pdf_info(&here, &cancellation), Some(PdfInfo::Text(_))));
    }

    /// Each line is cut at [`LINE_LIMIT`] bytes, and the lines after a
    /// very long one are still read.
    #[test]
    fn output_is_read_back_a_line_at_a_time() {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = folder.path().join("out");
        let long = "x".repeat(1024 * 1024);
        fs::write(&path, format!("Title:  {long}\nSubject: short\nPages: 2\n")).expect("a file");
        let mut file = fs::File::open(&path).expect("the file");
        let text = read_back(&mut file).expect("the text");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].len(), LINE_LIMIT);
        assert_eq!(lines[1..], ["Subject: short", "Pages: 2"]);
    }
}
