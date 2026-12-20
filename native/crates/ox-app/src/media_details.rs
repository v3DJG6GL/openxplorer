// SPDX-License-Identifier: AGPL-3.0-only
//! What the Details tab of Properties reads from a picture, a video or an
//! audio file (PROP-034), and from a PDF (PROP-043).
//!
//! A file is untrusted input, and reading it may be slow (a share) or
//! large, so it is read in a child process: the app itself, started again
//! with [`READER_FLAG`]. The child limits its own processor time and memory, reads at
//! most the start of a picture ([`picture`]) or lets `GStreamer` read a
//! video or audio file ([`streams`]), and writes what it
//! found as JSON. The app waits at most [`READ_TIMEOUT`] for it and stops
//! it then, or when the Properties window closes; a child that crashed,
//! hung or wrote nonsense only leaves the tab without its media rows.
//! The values are read only: nothing here writes to the file.
//!
//! A PDF is read by poppler's `pdfinfo` in the thumbnailers' sandbox
//! instead ([`pdf`]), which is a separate, limited process of its own, so
//! it needs no reader process around it: it runs on a thread of the app's
//! and is stopped as the reader is.

mod pdf;
mod picture;
mod streams;

#[cfg(test)]
pub(crate) use pdf::forget_read as forget_read_pdfs;

/// Reads `bytes` as a video or audio file, as the reader process does with
/// `GStreamer`, and the Preview pane's rows of what it found, for the fuzz
/// targets. The bytes are written to a file in `folder` first.
#[cfg(feature = "fuzzing")]
pub(crate) fn fuzz_streams(bytes: &[u8], folder: &std::path::Path) {
    let path = folder.join("fuzz.media");
    if std::fs::write(&path, bytes).is_err() {
        return;
    }
    let uri = gio::File::for_path(&path).uri();
    let size = u64::try_from(bytes.len()).ok();
    // Both kinds read the streams alike; the rows differ.
    let details = read_details(&uri, MediaKind::Video, size, &gio::Cancellable::new());
    for kind in [MediaKind::Video, MediaKind::Audio] {
        let _ = crate::properties::pane_media_rows(kind, &details);
    }
}

/// Reads `head` as the start of a picture, as the reader process does, and
/// `head` as the reader's JSON, as the app does, with the Preview pane's
/// rows of each, for the fuzz targets.
#[cfg(feature = "fuzzing")]
pub(crate) fn fuzz_details(head: &[u8]) {
    let mut details = MediaDetails::default();
    picture::read_picture(head, &mut details);
    let _ = crate::properties::pane_media_rows(MediaKind::Picture, &details);
    if let Ok(text) = std::str::from_utf8(head) {
        if let Some(time) = NaiveDateTime::parse_exif(text) {
            let _ = time.local_unix_seconds();
        }
    }
    if let Ok(details) = serde_json::from_slice::<MediaDetails>(head) {
        for kind in [
            MediaKind::Picture,
            MediaKind::Video,
            MediaKind::Audio,
            MediaKind::Pdf,
        ] {
            let _ = crate::properties::pane_media_rows(kind, &details);
        }
    }
    // `pdfinfo`'s answer is read by the app, so it is fuzzed as text too.
    let mut details = MediaDetails::default();
    pdf::read_pdfinfo(&String::from_utf8_lossy(head), &mut details);
    let _ = crate::properties::pane_media_rows(MediaKind::Pdf, &details);
}

use std::ffi::OsStr;
use std::time::Duration;

use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};

/// The first argument that starts the app as the Details reader.
pub(crate) const READER_FLAG: &str = "--ox-read-media-details";
/// How long the app waits for the reader.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// The processor time the reader may use, in seconds.
const READER_CPU_SECONDS: u64 = 20;
/// The memory the reader may allocate, in bytes: room for a decoded 8K
/// frame and a cover picture, and a stop for a file that asks for more.
const READER_MEMORY_BYTES: u64 = 1 << 30;
/// The most the app reads from the reader.
const OUTPUT_LIMIT: usize = 256 * 1024;

/// Which of Windows' layouts a file's Details take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum MediaKind {
    /// A picture: Description, Origin, Image, Camera, Advanced photo.
    Picture,
    /// A video: Description, Video, Audio, Media, Origin, Content.
    Video,
    /// An audio file: Description, Media, Audio, Origin, Content.
    Audio,
    /// A PDF: Description, Origin, Content, as Windows lays out a
    /// document's.
    Pdf,
}

impl MediaKind {
    /// The kind of the file named `name` of `content_type`, if it has
    /// details of its own: a picture, a video or an audio file by its
    /// type, a PDF by its type or its name, as the Preview pane takes one
    /// ([`crate::thumbnails::documents::is_pdf`]).
    pub(crate) fn for_file(content_type: &str, name: &str) -> Option<Self> {
        if crate::thumbnails::documents::is_pdf(content_type, name) {
            return Some(Self::Pdf);
        }
        Self::for_content_type(content_type)
    }

    /// The kind of a file of `content_type`, if it has media details.
    fn for_content_type(content_type: &str) -> Option<Self> {
        let mime = gio::content_type_get_mime_type(content_type)
            .map_or_else(|| content_type.to_owned(), String::from);
        if mime.starts_with("image/") {
            Some(Self::Picture)
        } else if mime.starts_with("video/") {
            Some(Self::Video)
        } else if mime.starts_with("audio/") {
            Some(Self::Audio)
        } else {
            None
        }
    }

    const fn argument(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Pdf => "pdf",
        }
    }

    /// The kind the reader process is asked for: never a PDF, which
    /// `pdfinfo` reads in its own sandbox ([`read_in_reader`]).
    fn from_argument(argument: &str) -> Option<Self> {
        [Self::Picture, Self::Video, Self::Audio]
            .into_iter()
            .find(|kind| kind.argument() == argument)
    }
}

/// A date and time without a time zone, as EXIF writes it: the camera's
/// local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NaiveDateTime {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

impl NaiveDateTime {
    /// `2026:05:01 10:30:00`, as EXIF writes a date.
    pub(crate) fn parse_exif(text: &str) -> Option<Self> {
        // Read as bytes: a broken byte the reader turned into a
        // replacement character must never be sliced through.
        let text = text.trim().as_bytes();
        let number = |range: std::ops::Range<usize>| {
            let digits = text.get(range)?;
            digits
                .iter()
                .all(u8::is_ascii_digit)
                .then(|| std::str::from_utf8(digits).ok()?.parse::<i32>().ok())
                .flatten()
        };
        let separators = [(4, b':'), (7, b':'), (10, b' '), (13, b':'), (16, b':')];
        let well_formed = text.len() == 19
            && separators
                .iter()
                .all(|(at, separator)| text.get(*at) == Some(separator));
        if !well_formed {
            return None;
        }
        let date = Self {
            year: number(0..4)?,
            month: number(5..7)?,
            day: number(8..10)?,
            hour: number(11..13)?,
            minute: number(14..16)?,
            second: number(17..19)?,
        };
        let in_range = (1..=12).contains(&date.month)
            && (1..=31).contains(&date.day)
            && (0..24).contains(&date.hour)
            && (0..60).contains(&date.minute)
            && (0..61).contains(&date.second)
            && date.year > 0;
        in_range.then_some(date)
    }

    /// The moment in this computer's time zone, in seconds since the Unix
    /// epoch.
    pub(crate) fn local_unix_seconds(self) -> Option<u64> {
        let time = glib::DateTime::from_local(
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            f64::from(self.second),
        )
        .ok()?;
        u64::try_from(time.to_unix()).ok()
    }
}

/// What the reader found in one file. Every field is optional: Windows'
/// rows without a value here are left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct MediaDetails {
    // Description
    pub title: Option<String>,
    pub subject: Option<String>,
    /// Stars, 0 to 5.
    pub rating: Option<u8>,
    /// The format keeps a rating, so an unrated file shows empty stars.
    pub rating_readable: bool,
    pub tags: Option<String>,
    pub comments: Option<String>,
    // Origin
    pub authors: Option<String>,
    pub date_taken: Option<NaiveDateTime>,
    pub program_name: Option<String>,
    pub copyright: Option<String>,
    pub publisher: Option<String>,
    pub encoded_by: Option<String>,
    // Image
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Horizontal and vertical dots per inch.
    pub resolution: Option<(f64, f64)>,
    pub bit_depth: Option<u32>,
    /// EXIF's `ColorSpace`: 1 is sRGB, 65535 uncalibrated.
    pub color_space: Option<u16>,
    // Camera
    pub camera_maker: Option<String>,
    pub camera_model: Option<String>,
    pub f_number: Option<f64>,
    /// Seconds, as a fraction.
    pub exposure_time: Option<(u32, u32)>,
    pub iso: Option<u32>,
    pub exposure_bias: Option<f64>,
    /// Millimetres.
    pub focal_length: Option<f64>,
    pub metering_mode: Option<u16>,
    pub flash: Option<u16>,
    pub focal_length_35mm: Option<u32>,
    // Advanced photo
    pub lens_maker: Option<String>,
    pub lens_model: Option<String>,
    pub exposure_program: Option<u16>,
    pub white_balance: Option<u16>,
    pub exif_version: Option<String>,
    // Video
    /// Nanoseconds.
    pub length: Option<u64>,
    pub frame_width: Option<u32>,
    pub frame_height: Option<u32>,
    /// Bits per second.
    pub data_rate: Option<u32>,
    pub total_bitrate: Option<u32>,
    /// Frames per second, as a fraction.
    pub frame_rate: Option<(u32, u32)>,
    // Audio
    pub audio_bitrate: Option<u32>,
    pub channels: Option<u32>,
    /// Hertz.
    pub sample_rate: Option<u32>,
    // Media
    pub artists: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub track: Option<u32>,
    pub genre: Option<String>,
    // Content
    pub composers: Option<String>,
    pub conductors: Option<String>,
    // A PDF's own (PROP-043)
    /// The PDF's `CreationDate`, in seconds since the Unix epoch.
    pub content_created: Option<i64>,
    /// The PDF's `ModDate`, in seconds since the Unix epoch.
    pub date_saved: Option<i64>,
    pub pages: Option<u32>,
    pub pdf_version: Option<String>,
    /// The program that wrote the PDF (`Producer`); the one the document
    /// was made in (`Creator`) is [`Self::program_name`].
    pub pdf_producer: Option<String>,
    pub encrypted: Option<bool>,
}

/// Reads the details of the file at `uri`, of `size` bytes, on the calling
/// thread, until `cancellation` stops a PDF's. This is what the reader
/// process runs, and what reads a PDF ([`read_in_reader`]).
pub(crate) fn read_details(
    uri: &str,
    kind: MediaKind,
    size: Option<u64>,
    cancellation: &gio::Cancellable,
) -> MediaDetails {
    let mut details = MediaDetails::default();
    // A file a cloud client keeps online only would be downloaded by
    // reading it (DEV-016): it has no details until it is here.
    if gio::File::for_uri(uri)
        .path()
        .is_some_and(|path| crate::online_only::is_online_only_path(&path))
    {
        return details;
    }
    match kind {
        MediaKind::Picture => {
            if let Some(head) = read_head(uri, picture::HEAD_LIMIT) {
                picture::read_picture(&head, &mut details);
            }
        }
        MediaKind::Video | MediaKind::Audio => streams::read_streams(uri, size, &mut details),
        MediaKind::Pdf => pdf::read_pdf(uri, &mut details, cancellation),
    }
    details
}

/// At most `limit` bytes from the start of the file at `uri`.
fn read_head(uri: &str, limit: usize) -> Option<Vec<u8>> {
    let stream = gio::File::for_uri(uri).read(gio::Cancellable::NONE).ok()?;
    let mut head = vec![0; limit];
    let (read, _) = stream.read_all(&mut head, gio::Cancellable::NONE).ok()?;
    head.truncate(read);
    Some(head)
}

/// Runs the app as the Details reader when `arguments` ask for it:
/// `<app> --ox-read-media-details <kind> <uri> [size]`. Returns the exit
/// status then, `None` for every other command line.
pub(crate) fn run_as_reader(arguments: &[String]) -> Option<glib::ExitCode> {
    if arguments.get(1).map(String::as_str) != Some(READER_FLAG) {
        return None;
    }
    let (Some(kind), Some(uri)) = (
        arguments.get(2).and_then(|kind| MediaKind::from_argument(kind)),
        arguments.get(3),
    ) else {
        return Some(glib::ExitCode::FAILURE);
    };
    let size = arguments.get(4).and_then(|size| size.parse().ok());
    // A file that keeps the reader busy, or makes it allocate without end,
    // is stopped by the kernel too. The memory limit is on written data
    // (RLIMIT_DATA), not address space: GStreamer's threads reserve far more
    // than they use. A refused allocation aborts the reader.
    for (resource, limit) in [
        (rustix::process::Resource::Cpu, READER_CPU_SECONDS),
        (rustix::process::Resource::Data, READER_MEMORY_BYTES),
    ] {
        let limit = rustix::process::Rlimit {
            current: Some(limit),
            maximum: Some(limit),
        };
        let _ = rustix::process::setrlimit(resource, limit);
    }
    let details = read_details(uri, kind, size, &gio::Cancellable::new());
    match serde_json::to_string(&details) {
        Ok(json) => {
            println!("{json}");
            Some(glib::ExitCode::SUCCESS)
        }
        Err(_) => Some(glib::ExitCode::FAILURE),
    }
}

/// The reader process of one Properties window, which stops it when the
/// window closes, or the reading of a PDF it stops the same way.
#[derive(Debug, Clone, Default)]
pub(crate) struct ReaderProcess(std::rc::Rc<ReaderState>);

/// What a [`ReaderProcess`] stops.
#[derive(Debug, Default)]
struct ReaderState {
    /// The reader process, while it runs.
    child: std::cell::RefCell<Option<gio::Subprocess>>,
    /// The reading of a PDF, while it runs.
    cancellation: std::cell::RefCell<Option<gio::Cancellable>>,
}

impl ReaderProcess {
    /// Stops the reader, if it still runs.
    pub(crate) fn stop(&self) {
        if let Some(process) = self.0.child.take() {
            process.force_exit();
        }
        if let Some(cancellation) = self.0.cancellation.take() {
            cancellation.cancel();
        }
    }

    /// A new reading's cancellation, which [`Self::stop`] cancels; the
    /// reading before is stopped.
    fn start_reading(&self) -> gio::Cancellable {
        self.stop();
        let cancellation = gio::Cancellable::new();
        self.0.cancellation.replace(Some(cancellation.clone()));
        cancellation
    }

    /// Forgets `cancellation`, once its reading has ended, unless another
    /// reading took its place.
    fn end_reading(&self, cancellation: &gio::Cancellable) {
        let mut kept = self.0.cancellation.borrow_mut();
        if kept.as_ref() == Some(cancellation) {
            kept.take();
        }
    }
}

/// Reads the details of the file at `uri` in a reader process; `None` when
/// it could not start, failed, or did not finish within [`READ_TIMEOUT`].
///
/// A PDF is read on a thread of the app's, by `pdfinfo` in its sandbox
/// ([`pdf`]), and, with `local_only` (network previews off), only when
/// it is on no network file system, as its preview; `None` when the
/// reading was stopped. `local_only` concerns a PDF alone.
pub(crate) async fn read_in_reader(
    uri: &str,
    kind: MediaKind,
    size: Option<u64>,
    local_only: bool,
    process: &ReaderProcess,
) -> Option<MediaDetails> {
    if kind == MediaKind::Pdf {
        let cancellation = process.start_reading();
        let (uri, cancel) = (uri.to_owned(), cancellation.clone());
        let read = gio::spawn_blocking(move || {
            let on_network = || {
                ox_core::network::local_path(&uri)
                    .is_some_and(|path| crate::thumbnails::is_on_network_filesystem(&path))
            };
            if local_only && on_network() {
                return None;
            }
            Some(read_details(&uri, kind, size, &cancel))
        })
        .await
        .ok()
        .flatten();
        process.end_reading(&cancellation);
        return read.filter(|_| !cancellation.is_cancelled());
    }
    // Tests read in the test process, which is not the app.
    if cfg!(test) {
        let uri = uri.to_owned();
        return gio::spawn_blocking(move || read_details(&uri, kind, size, &gio::Cancellable::new()))
            .await
            .ok();
    }
    let program = reader_program()?;
    let size = size.map(|size| size.to_string()).unwrap_or_default();
    let arguments = [
        program.as_os_str(),
        OsStr::new(READER_FLAG),
        OsStr::new(kind.argument()),
        OsStr::new(uri),
        OsStr::new(&size),
    ];
    let output = run_with_timeout(&arguments, READ_TIMEOUT, process).await?;
    serde_json::from_slice(&output).ok()
}

/// The program the reader runs: the running app itself, through
/// `/proc/self/exe`, which reaches it even after a package update replaced
/// its file while it runs (the path [`std::env::current_exe`] gives then
/// names a deleted file, which cannot be started); that path where
/// `/proc` is not mounted.
pub(crate) fn reader_program() -> Option<std::path::PathBuf> {
    let running = std::path::Path::new("/proc/self/exe");
    if running.exists() {
        return Some(running.to_path_buf());
    }
    std::env::current_exe().ok()
}

/// Runs `arguments` without the display, and returns what it wrote if it
/// finished well within `timeout`; it is stopped otherwise.
pub(crate) async fn run_with_timeout(
    arguments: &[&OsStr],
    timeout: Duration,
    process: &ReaderProcess,
) -> Option<Vec<u8>> {
    let launcher = gio::SubprocessLauncher::new(
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    );
    // The reader shows nothing, so it never connects to the display.
    launcher.unsetenv("DISPLAY");
    launcher.unsetenv("WAYLAND_DISPLAY");
    let child = launcher.spawn(arguments).ok()?;
    process.stop();
    process.0.child.replace(Some(child.clone()));
    let finished = glib::future_with_timeout(timeout, child.communicate_future(None)).await;
    let output = match finished {
        Ok(Ok((Some(output), _))) if child.is_successful() => Some(output.to_vec()),
        _ => None,
    };
    if process.0.child.borrow().as_ref() == Some(&child) {
        process.stop();
    }
    output.filter(|output| output.len() <= OUTPUT_LIMIT)
}

#[cfg(test)]
pub(crate) mod tests;
