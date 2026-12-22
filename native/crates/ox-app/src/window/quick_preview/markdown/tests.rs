// SPDX-License-Identifier: AGPL-3.0-only
//! What is read of a Markdown file and its folder: which links and
//! pictures lead to a file, whatever the document's folder holds.

use std::fmt::Write;
use std::os::unix::fs::symlink;

use super::*;

/// A document in a folder of its own, beside one with files it may not
/// reach.
struct Place {
    root: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("a folder");
        for folder in ["notes/charts", "private"] {
            std::fs::create_dir_all(root.path().join(folder)).expect("a folder");
        }
        let place = Self { root };
        place.write("notes/charts/tides.txt", b"High water");
        place.write("private/secret.txt", b"secret");
        place
    }

    fn path(&self, path: &str) -> PathBuf {
        self.root.path().join(path)
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        std::fs::write(self.path(path), bytes).expect("written");
    }

    fn folder(&self) -> Folder {
        Folder {
            path: self.path("notes"),
            local_only: false,
        }
    }

    fn read(&self, text: &str) -> Option<ReadMarkdown> {
        self.write("notes/Notes.md", text.as_bytes());
        read_markdown(
            &self.path("notes/Notes.md"),
            false,
            true,
            &gio::Cancellable::new(),
        )
    }

    fn formatted(&self, text: &str) -> Formatted {
        match self.read(text) {
            Some(ReadMarkdown::Formatted(read)) => *read,
            other => panic!("not formatted: {other:?}"),
        }
    }

    /// The words of the links left in `text`.
    fn links(&self, text: &str) -> Vec<String> {
        let read = self.formatted(text);
        let body = &read.document.body;
        let words = |link: &ox_core::markdown::Link| {
            let letters = body.text.chars().skip(link.range.start);
            letters.take(link.range.len()).collect()
        };
        body.links.iter().map(words).collect()
    }
}

/// The document is read with its caption, and its code in colour by the
/// language's name.
///
/// parity: PROP-046
#[test]
fn a_document_is_read_with_its_code_in_colour() {
    let place = Place::new();
    let read = place.formatted("# Tides\n\n```python\ndef high():\n    return 4  # metres\n```\n");
    assert_eq!(read.caption, "UTF-8 · LF · 6 lines");
    let letters: Vec<char> = read.document.body.text.chars().collect();
    let run_words = |run: &code::Run| -> String {
        let place = |offset: i32| usize::try_from(offset).expect("a place");
        letters[place(run.start)..place(run.end)].iter().collect()
    };
    let words: Vec<String> = read.colours.iter().map(run_words).collect();
    assert!(words.iter().any(|word| word.trim() == "def"), "{words:?}");
    assert!(words.iter().any(|word| word.contains("metres")), "{words:?}");
}

/// Code past the lines coloured in all, and of no known language, has no
/// colours.
///
/// parity: PROP-046
#[test]
fn only_the_first_lines_of_code_are_coloured() {
    let place = Place::new();
    let half = "x = 1\n".repeat(code::COLOURED_LINES / 2);
    let block = format!("```python\n{half}```\n\n");
    let read = place.formatted(&block.repeat(3));
    let third = i32::try_from(read.document.blocks[2].range.start).expect("a place");
    assert!(!read.colours.is_empty());
    assert!(read.colours.iter().all(|run| run.end <= third));
    assert!(place.formatted("```\ndef\n```\n").colours.is_empty());
}

/// Code that takes long to colour is shown soon, its first lines in
/// colour; and there are only so many colours, in however short lines.
///
/// parity: PROP-046
#[test]
fn colouring_ends_in_time() {
    let place = Place::new();
    // Each such line takes about a tenth of a second and more.
    let slow = format!("{}\n", "_".repeat(800)).repeat(1_000);
    let started = Instant::now();
    let read = place.formatted(&format!("```cs\nint a = 1;\n{slow}int b = 2;\n```\n"));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let last = i32::try_from(read.document.body.len() - 11).expect("a place");
    assert!(read.colours.iter().any(|run| run.start < 11), "the first line");
    assert!(!read.colours.iter().any(|run| run.start >= last), "the last one");
    let many = format!("[{}1]\n", "1,".repeat(40)).repeat(1_000);
    let read = place.formatted(&format!("```json\n{many}```\n"));
    assert_eq!(read.colours.len(), RUN_LIMIT);
}

/// A read that was cancelled looks for no more files.
///
/// parity: PROP-046
#[test]
fn a_cancelled_read_looks_for_no_files() {
    let place = Place::new();
    place.write("notes/last.txt", b"last");
    let links = |cancellation: &gio::Cancellable| {
        let mut document = parse("[last](last.txt)").expect("formatted");
        keep_links_to_files(&mut document, &place.folder(), cancellation);
        document.body.links.len()
    };
    let cancellation = gio::Cancellable::new();
    assert_eq!(links(&cancellation), 1);
    cancellation.cancel();
    assert_eq!(links(&cancellation), 0);
}

/// A link to a file stays only when a plain file is there: not to a
/// missing one, a folder or a pipe.
///
/// parity: PROP-046
#[test]
fn links_lead_only_to_plain_files_in_the_folder() {
    let place = Place::new();
    let pipe = place.path("notes/pipe.txt");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        &pipe,
        rustix::fs::FileType::Fifo,
        Mode::from_raw_mode(0o600),
        0,
    )
    .expect("a pipe");
    let text = "[tides](charts/tides.txt) [round](charts/../charts/tides.txt) [gone](gone.txt) \
                [folder](charts) [pipe](pipe.txt) [out](../private/secret.txt) \
                [root](/etc/hostname) [file](file:///etc/hostname) [web](https://example.com/)";
    assert_eq!(place.links(text), ["tides", "round", "web"]);
}

/// A symbolic link in the folder leads nowhere when it leaves the folder,
/// itself or as a folder on the way; one that stays inside does.
///
/// parity: PROP-046
#[test]
fn symbolic_links_out_of_the_folder_lead_nowhere() {
    let place = Place::new();
    symlink("../private/secret.txt", place.path("notes/note.txt")).expect("a link");
    symlink(place.path("private"), place.path("notes/more")).expect("a link");
    symlink("/proc/self/environ", place.path("notes/environ")).expect("a link");
    symlink("charts/tides.txt", place.path("notes/today.txt")).expect("a link");
    let text = "[file](note.txt) [folder](more/secret.txt) [process](environ) [inside](today.txt)";
    assert_eq!(place.links(text), ["inside"]);
    let folder = place.folder();
    for path in ["note.txt", "more/secret.txt", "environ"] {
        assert!(open_below(&folder, path).is_none(), "{path}");
    }
    assert!(open_below(&folder, "today.txt").is_some());
}

/// A link is looked at again when it is followed: a file replaced by a
/// link out of the folder meanwhile is not shown.
///
/// parity: PROP-046
#[test]
fn a_file_replaced_since_is_not_followed() {
    let place = Place::new();
    let document = place.path("notes/Notes.md");
    assert!(link_leads_to_file(&document, "charts/tides.txt", false));
    std::fs::remove_file(place.path("notes/charts/tides.txt")).expect("removed");
    symlink(
        place.path("private/secret.txt"),
        place.path("notes/charts/tides.txt"),
    )
    .expect("a link");
    assert!(!link_leads_to_file(&document, "charts/tides.txt", false));
}

/// Nothing on another file system mounted below the folder is reached, as
/// `/proc` is below `/`, however it is named.
///
/// parity: PROP-046
#[test]
fn another_file_system_below_the_folder_is_not_reached() {
    let folder = |path: &str| Folder {
        path: path.into(),
        local_only: false,
    };
    assert!(find_below(&folder("/proc"), "version").is_some(), "a plain file");
    assert!(find_below(&folder("/"), "proc/version").is_none());
}

/// Only so many different files are looked for; one named again is known.
///
/// parity: PROP-046
#[test]
fn only_so_many_files_are_looked_for() {
    let place = Place::new();
    let mut text = String::from("[first](charts/tides.txt)\n\n");
    for index in 0..FILE_LIMIT {
        writeln!(text, "[gone](gone-{index}.txt)\n").expect("written");
    }
    place.write("notes/last.txt", b"last");
    text.push_str("[last](last.txt) [again](charts/tides.txt)\n");
    assert_eq!(place.links(&text), ["first", "again"]);
}

/// A picture is looked for only as a file in the folder: one on the
/// internet or outside the folder is not read, and one that a symbolic
/// link takes out of it counts as missing.
///
/// parity: PROP-046
#[test]
fn pictures_are_read_only_from_the_folder() {
    let place = Place::new();
    let png = crate::test_support::pictures::png_sized(60, 40, 0x33_6699);
    place.write("notes/pier.png", &png);
    place.write("private/plan.png", &png);
    symlink("../private/plan.png", place.path("notes/plan.png")).expect("a link");
    let text = "![](pier.png)\n\n![](https://example.com/a.png)\n\n![](//example.com/a.png)\n\n\
                ![](../private/plan.png)\n\n![](file:///private/plan.png)\n\n![](gone.png)\n\n![](plan.png)\n";
    let not_loaded = FoundPicture::NotLoaded;
    assert_eq!(
        place.formatted(text).pictures,
        [
            FoundPicture::File(Some((60, 40))),
            not_loaded,
            not_loaded,
            not_loaded,
            not_loaded,
            FoundPicture::Missing,
            FoundPicture::Missing,
        ]
    );
}

/// A file too long or too deeply nested is given as its text, and one that
/// is no text, or whose read was cancelled, not at all.
///
/// parity: PROP-046
#[test]
fn a_file_too_large_to_format_is_given_as_written() {
    let place = Place::new();
    // Too many bytes, in few enough lines and paragraphs.
    let line = format!("{}\n\n", "Ferry times change on Sunday. ".repeat(10));
    let long = line.repeat(BYTE_LIMIT / line.len() + 1);
    for text in [long, format!("{} deep\n", "> ".repeat(200))] {
        let start: String = text.chars().take(20).collect();
        match place.read(&text) {
            Some(ReadMarkdown::TooLarge(shown)) => assert!(shown.starts_with(&start)),
            other => panic!("formatted: {:?}", other.is_some()),
        }
    }
    assert!(place.read("\0\0\0").is_none(), "no text");
    let cancelled = gio::Cancellable::new();
    cancelled.cancel();
    place.write("notes/Notes.md", b"# Tides\n");
    assert!(read_markdown(&place.path("notes/Notes.md"), false, true, &cancelled).is_none());
}
