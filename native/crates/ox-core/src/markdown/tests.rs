// SPDX-License-Identifier: AGPL-3.0-only
//! What the reader makes of Markdown, of each kind of link and of files
//! made to be too much.

use std::time::{Duration, Instant};

use super::*;

fn read(text: &str) -> Document {
    parse(text).expect("small enough")
}

/// The characters of `range` in `inline`.
fn part(inline: &Inline, range: &Range<usize>) -> String {
    inline.text.chars().skip(range.start).take(range.len()).collect()
}

/// Each block's kind and words.
fn blocks(document: &Document) -> Vec<(BlockKind, String)> {
    let words = |block: &Block| (block.kind.clone(), part(&document.body, &block.range));
    document.blocks.iter().map(words).collect()
}

/// The words of `document` and where each link in it leads.
fn links(document: &Document) -> Vec<(String, Target)> {
    let body = &document.body;
    let link = |link: &Link| (part(body, &link.range), link.target.clone());
    body.links.iter().map(link).collect()
}

/// Where the link to `address` leads; `None` when it is plain text.
fn target(address: &str) -> Option<Target> {
    let document = read(&format!("# Tide board\n\n[here](<{address}>)"));
    assert_eq!(
        document.body.text, "Tide board\nhere",
        "the words stay: {address}"
    );
    document.body.links.first().map(|link| link.target.clone())
}

fn picture(address: &str) -> PictureSource {
    read(&format!("![](<{address}>)")).pictures.remove(0).source
}

/// Headings, paragraphs, marks and a line are blocks and spans without
/// their signs.
#[test]
fn words_lose_their_signs_and_keep_their_looks() {
    let document = read("# Harbour *notes*\n\nRead `a.csv` **now**\nand ~~never~~  \nlater.\n\n---\n\nEnd");
    let text = "Harbour notes\nRead a.csv now and never\u{2028}later.\n\nEnd";
    assert_eq!(document.body.text, text);
    assert_eq!(document.body.len(), text.chars().count());
    assert_eq!(
        blocks(&document),
        [
            (BlockKind::Heading(1), "Harbour notes".to_owned()),
            (
                BlockKind::Text,
                "Read a.csv now and never\u{2028}later.".to_owned()
            ),
            (BlockKind::Rule, String::new()),
            (BlockKind::Text, "End".to_owned()),
        ]
    );
    let spans = document.body.spans.iter();
    let looks: Vec<_> = spans
        .map(|span| (part(&document.body, &span.range), span.style))
        .collect();
    assert_eq!(
        looks,
        [
            ("notes".to_owned(), Style::Emphasis),
            ("a.csv".to_owned(), Style::Code),
            ("now".to_owned(), Style::Strong),
            ("never".to_owned(), Style::Strikethrough),
        ]
    );
}

/// List items carry their bullet, number or check box; the items stand
/// right under each other, the list apart from what is before it.
#[test]
fn list_items_have_their_markers() {
    let document = read("Do:\n\n3. one\n4. two\n   - deep\n     - deeper\n\n- [x] done\n- [ ] open\n-\n");
    let items: Vec<_> = document
        .blocks
        .iter()
        .map(|block| {
            let words = part(&document.body, &block.range);
            assert_eq!(block.marker.is_some(), block.marker_length > 0);
            (words, block.marker, block.inside.len(), block.joined)
        })
        .collect();
    let item = |words: &str, marker, depth, joined| (words.to_owned(), marker, depth, joined);
    assert_eq!(
        items,
        [
            item("Do:", None, 0, false),
            item("\t3.\tone", Some(Marker::Number(3)), 1, false),
            item("\t4.\ttwo", Some(Marker::Number(4)), 1, true),
            item("\t◦\tdeep", Some(Marker::Bullet), 2, true),
            item("\t▪\tdeeper", Some(Marker::Bullet), 3, true),
            item("\t☑\tdone", Some(Marker::Task(true)), 1, false),
            item("\t☐\topen", Some(Marker::Task(false)), 1, true),
            item("\t•\t", Some(Marker::Bullet), 1, true),
        ]
    );
}

/// A quote reaches over all its blocks and knows what it is in.
#[test]
fn quotes_span_their_blocks() {
    let document = read("- a\n\n  > b\n  >\n  > > c\n\nd");
    let quotes: Vec<_> = document
        .quotes
        .iter()
        .map(|quote| (part(&document.body, &quote.range), quote.inside.clone()))
        .collect();
    assert_eq!(
        quotes,
        [
            ("b\nc".to_owned(), vec![Container::List(0)]),
            ("c".to_owned(), vec![Container::List(0), Container::Quote]),
        ]
    );
}

/// Code keeps its lines, tabs and signs, and names its language; the
/// settings at the top of a file are code too.
#[test]
fn code_stays_as_written() {
    let document =
        read("---\ntitle: Tides\n---\n\n```python title=x\nif a:\n\tb = \"*c*\"\n```\n\n    <b>&amp;\n");
    assert_eq!(
        blocks(&document),
        [
            (BlockKind::Code("yaml".to_owned()), "title: Tides".to_owned()),
            (
                BlockKind::Code("python".to_owned()),
                "if a:\n\tb = \"*c*\"".to_owned()
            ),
            (BlockKind::Code(String::new()), "<b>&amp;".to_owned()),
        ]
    );
    assert!(document.body.spans.is_empty());
    // Windows' line ends are none of the text.
    let document = read("a\r\nb\r\n\r\n```\r\nc\r\nd\r\n```\r\n");
    assert_eq!(document.body.text, "a b\nc\nd");
}

/// A table is one character in the text; its rows are filled up to its
/// columns, and copying puts its cells there.
#[test]
fn a_table_is_an_object_and_copies_as_cells() {
    let document = read("A\n\n| Day | High | Low |\n|---|--:|:-:|\n| **Mo** | 06:42<br>x |\n\nB [c](#a)");
    let table = &document.tables[0];
    assert_eq!(table.columns, [Side::Start, Side::End, Side::Middle]);
    let rows: Vec<Vec<_>> = table
        .rows
        .iter()
        .map(|row| row.iter().map(Inline::words).collect())
        .collect();
    assert_eq!(rows, [["Day", "High", "Low"], ["Mo", "06:42\nx", ""]]);
    assert_eq!(table.rows[1][0].spans[0].style, Style::Strong);
    assert!(!table.cut);
    assert_eq!(document.body.text, "A\n\u{fffc}\nB c");
    let all = document.copied(0..document.body.len(), |_| true);
    assert_eq!(all, "A\nDay\tHigh\tLow\nMo\t06:42\nx\t\nB c");
}

/// Copied text has bullets and numbers with one space, descriptions for
/// the pictures that are to have them, and only what is selected.
#[test]
fn copied_text_has_no_layout_signs() {
    let document = read("1. one  \n   two\n\n![The harbour](a.png) here\n\n- three");
    let length = document.body.len();
    assert_eq!(
        document.copied(0..length, |_| true),
        "1. one\ntwo\nThe harbour here\n• three"
    );
    assert_eq!(document.copied(4..6, |_| true), "on");
    let shown = document.copied(0..length, |_| false);
    assert_eq!(shown, "1. one\ntwo\n here\n• three", "a picture that shows");
    assert_eq!(document.copied(length - 5..length + 10, |_| true), "three");
}

/// Pictures by where they are, alone in their paragraph or among words.
#[test]
fn pictures_are_named_by_their_place() {
    let document = read("![A *tide* chart](charts/tide%20chart.png)\n\nSee ![](a.png)");
    assert_eq!(
        document.pictures,
        [
            Picture {
                offset: 0,
                source: PictureSource::File("charts/tide chart.png".to_owned()),
                description: "A tide chart".to_owned(),
                alone: true,
            },
            Picture {
                offset: 6,
                source: PictureSource::File("a.png".to_owned()),
                description: "a.png".to_owned(),
                alone: false,
            },
        ]
    );
    let internet = |server: &str| PictureSource::Internet(server.to_owned());
    let elsewhere = |name: &str| PictureSource::Elsewhere(name.to_owned());
    assert_eq!(picture("https://example.com/a.png?b"), internet("example.com"));
    assert_eq!(picture("HTTP://example.com:80/a.png"), internet("example.com"));
    assert_eq!(picture("//example.com/a.png"), internet("example.com"));
    for (address, name) in [
        ("file:///home/demo/a.png", "a.png"),
        ("/home/demo/a.png", "a.png"),
        ("../a.png", "a.png"),
        ("b/../../a%20b.png", "a b.png"),
        ("b/%2e%2e/%2E%2E/a.png", "a.png"),
        ("%2Fetc/a.png", "a.png"),
        ("smb://server/share/a.png", "a.png"),
        ("\\\\server\\share\\a.png", "a.png"),
        ("C:\\a.png", "a.png"),
        ("data:text/plain,AAAA", ""),
        ("http:a.png", "http:a.png"),
        ("https://user@example.com/a.png", "a.png"),
    ] {
        assert_eq!(picture(address), elsewhere(name), "{address}");
    }
}

/// Only web and mail addresses lead out of the app.
#[test]
fn web_and_mail_links_lead_to_their_whole_address() {
    for address in [
        "https://example.com/office?a=b#c",
        "http://example.com",
        "HTTPS://EXAMPLE.COM/",
        "https://example.com/ä",
        "mailto:office@example.com?body=a%0D%0Ab%26c&subject=a%26b",
        "https://[::1]:8080/",
        "mailto:office@example.com",
        "mailto:office@example.com?subject=Tide%20board&body=a&CC=b@example.com",
    ] {
        assert_eq!(
            target(address),
            Some(Target::Web(address.to_owned())),
            "{address}"
        );
    }
    let document = read("<https://example.com/a> and <office@example.com>");
    let web = |address: &str| Target::Web(address.to_owned());
    assert_eq!(
        links(&document),
        [
            ("https://example.com/a".to_owned(), web("https://example.com/a")),
            ("office@example.com".to_owned(), web("mailto:office@example.com")),
        ]
    );
}

/// Other addresses, and ones that hide what they are, are plain text.
#[test]
fn no_other_address_is_a_link() {
    for address in [
        "file:///home/demo/a.md",
        "file:a.md",
        "smb://server/share/a.md",
        "sftp://server/a.md",
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        " javascript:alert(1)",
        "data:text/html,b",
        "vbscript:a",
        "ms-settings:network",
        "steam://run/1",
        "trash:///",
        "admin:///etc/passwd",
        "about:blank",
        "ftp://example.com/a",
        "//example.com/a.md",
        "\\\\server\\share\\a.md",
        "C:\\Windows\\a.exe",
        "C:/Windows/a.exe",
        "http:a.md",
        "http:/example.com",
        "https://",
        "https:///a",
        "https://example.com@evil.example/",
        "https://example.com\\@evil.example/",
        "https://example.com/a b",
        "https://example.com/\u{202e}gpj.exe",
        "https://exam\u{200b}ple.com/",
        "https://exam\u{ad}ple.com/",
        "https://example.com\u{2044}login.evil.example/",
        "https://ex\u{430}mple.com/",
        "https://münchen.example/",
        "https://example.com%40evil.example/",
        "https://example.com/\u{3164}a",
        "https://example.com/\u{180e}a",
        "https://example.com/\u{e0061}a",
        "mailto:",
        "mailto:?to=a@example.com",
        "mailto:a@example.com?attach=/etc/passwd",
        "mailto:a@example.com?subject=a&attachment=b",
        "mailto:a@example.com?subject=a%0D%0ABcc:b@example.com",
        "mailto:a@example.com%0aBcc:b@example.com",
        "mailto:a@example.com%3Fattach=/etc/passwd",
        "mailto:a@example.com?cc=b@example.com%26attach=/etc/passwd",
        "mailto:a@example.com?subject%26attach=/etc/passwd",
        "#no-such-heading",
        "",
        "#",
        "?a",
    ] {
        assert_eq!(target(address), None, "{address:?}");
    }
}

/// A file link is a path below the document's folder, however it is
/// written; one that leaves the folder is plain text.
#[test]
fn file_links_never_leave_the_folder() {
    for (address, path) in [
        ("Contacts.md", "Contacts.md"),
        ("Harbour%20notes.md", "Harbour notes.md"),
        ("Harbour notes.md", "Harbour notes.md"),
        ("./more//b/../a.pdf?x#y", "more/a.pdf"),
        ("a%23b.md", "a#b.md"),
        ("...", "..."),
        ("run.desktop", "run.desktop"),
    ] {
        let file = Target::File(path.to_owned());
        assert_eq!(target(address), Some(file), "{address}");
    }
    for address in [
        "..",
        "../a.md",
        "a/../../b.md",
        "a/../../a/b.md",
        "%2e%2e/a.md",
        "a/%2E./..%2F..%2fa.md",
        "/etc/passwd",
        "%2Fetc/passwd",
        "..\\a.md",
        "a%5C..%5Cb.md",
        "a%00.md",
        "a%0Ab.md",
        "a%E2%80%AEdm.exe",
        "%FF.md",
        ".",
        "./",
        "a/..",
    ] {
        assert_eq!(target(address), None, "{address}");
    }
}

/// Links to headings use GitHub's names, also for a heading further down
/// and for the second of the same name.
#[test]
fn heading_links_lead_to_their_heading() {
    let document = read(
        "[a](#high-water-2-m) [b](#times) [c](#times-1) [d](#%C3%BCber-uns)\n\n# High water: `2` m!\n## Times\n## Times\n## Über uns\n\n| [t](#times) |\n|---|\n",
    );
    let heading = |index: usize| Target::Heading(document.blocks[index].range.start);
    let to = |words: &str, index| (words.to_owned(), heading(index));
    assert_eq!(links(&document), [to("a", 1), to("b", 2), to("c", 3), to("d", 4)]);
    assert_eq!(document.tables[0].rows[0][0].links[0].target, heading(2));
}

/// HTML never has an effect: its words stay, a `<br>` is a new line, and
/// scripts, styles and comments are left out.
#[test]
fn html_is_reduced_to_its_words() {
    let words = |text: &str| read(text).body.text;
    assert_eq!(
        words("<p align=\"center\">\n  High <b>water</b> &amp; &#x4C;ow &bogus;\n</p>\n<ul><li>one</li><li>two</li></ul>"),
        "High water & Low &bogus; \none\ntwo"
    );
    assert_eq!(words("<div>a<br>b</div>"), "a\u{2028}b");
    assert_eq!(words("a<br/>b <kbd title='>'>K</kbd><!-- no -->"), "a\u{2028}b K");
    assert_eq!(words("<script>\nalert('1')\n</script>\n\nafter"), "after");
    assert_eq!(words("<style>\na{}\n</style>\nx"), "x");
    assert_eq!(words("a <script>alert(1)</script>b <STYLE>*c*</style>d"), "a b d");
    assert_eq!(words("<!-- a\n\n<b>b</b> -->\n\nc"), "c");
    assert_eq!(words("<div><script>x</script>y <1 z</div>"), "y <1 z");
    assert_eq!(words("<iframe src=\"https://example.com\"></iframe>"), "");
    let document = read("<img src=\"https://example.com/a.png\"><a href=\"javascript:alert(1)\">b</a>");
    assert_eq!(document.body.text, "b");
    assert!(document.pictures.is_empty() && document.body.links.is_empty());
}

/// Characters that would break the text's layout are replaced.
#[test]
fn layout_characters_of_the_file_are_replaced() {
    let document = read("a\u{fffc}b\u{2029}c\u{2028}d\u{7}\n\n`e\tf`");
    assert_eq!(document.body.text, "a\u{fffd}b c d\u{fffd}\ne f");
    assert!(document.pictures.is_empty());
}

/// Each block knows the lines it is written on, and each list the digits
/// of its longest number, for what is in it.
#[test]
fn blocks_know_their_lines_and_lists_their_numbers() {
    let text = "# A\n\nb\nc\n\n99. d\n\n    > e\n1. f\n\n```\ng\nh\n```\n\n|i|\n|-|\n|j|\n\n- k\n";
    let document = read(text);
    let lines: Vec<_> = document.blocks.iter().map(|block| block.lines.clone()).collect();
    assert_eq!(lines[..5], [0..1, 2..4, 5..6, 7..8, 8..9]);
    assert_eq!((lines[5].start, lines[6].start, lines[7].start), (10, 15, 19));
    assert!((13..=15).contains(&lines[5].end), "{:?}", lines[5]);
    assert!((18..=19).contains(&lines[6].end), "{:?}", lines[6]);
    let numbered = Container::List(3);
    assert_eq!(document.blocks[2].inside, [numbered]);
    assert_eq!(document.blocks[3].inside, [numbered, Container::Quote]);
    assert_eq!(document.quotes[0].inside, [numbered]);
    assert_eq!(document.blocks[7].inside, [Container::List(0)]);
}

/// The largest that is formatted, and one more of each.
#[test]
fn every_limit_ends_the_reading() {
    let bytes = |count: usize| "a\n\n".repeat(count / 3) + &"b".repeat(count % 3);
    assert_eq!(parse(&"\n".repeat(LINE_LIMIT + 1)), Err(TooLarge));
    assert!(parse(&"\n".repeat(LINE_LIMIT)).is_ok());
    let long = format!("{}\n", " ".repeat(99)).repeat(BYTE_LIMIT / 100);
    assert!(parse(&long).is_ok());
    assert_eq!(parse(&(long + &"\n".repeat(100))), Err(TooLarge));
    assert_eq!(parse(&bytes(3 * LINE_LIMIT)), Err(TooLarge), "lines");

    let nested = |quotes: usize| ">".repeat(quotes) + "a";
    assert!(parse(&nested(NESTING_LIMIT - 1)).is_ok());
    assert_eq!(parse(&nested(NESTING_LIMIT)), Err(TooLarge));
    let lists = |deep: usize| "- ".repeat(deep) + "a";
    assert!(parse(&lists(NESTING_LIMIT / 2)).is_ok());
    assert_eq!(parse(&lists(NESTING_LIMIT / 2 + 1)), Err(TooLarge));

    assert!(parse(&"a ".repeat(PARAGRAPH_LIMIT / 2)).is_ok());
    assert_eq!(parse(&("a ".repeat(PARAGRAPH_LIMIT / 2) + "ab")), Err(TooLarge));
    let code = |length: usize| format!("```\n{}\n```", " ".repeat(length - 1) + "a");
    assert!(parse(&code(PARAGRAPH_LIMIT)).is_ok());
    assert_eq!(parse(&code(PARAGRAPH_LIMIT + 1)), Err(TooLarge));

    let words = |letters: usize| parse(&("a".repeat(letters) + " \n\n").repeat(100));
    assert!(words(WORD_LIMIT).is_ok());
    assert_eq!(words(WORD_LIMIT + 1), Err(TooLarge));

    // Twenty items on one line.
    let items = |lines: usize| format!("{}a\n", "- ".repeat(9)).repeat(lines);
    assert!(parse(&items(BLOCK_LIMIT / 10)).is_ok());
    assert_eq!(parse(&items(BLOCK_LIMIT / 9 + 1)), Err(TooLarge));

    // Links, spans and both together, in a paragraph and in a cell.
    for (marks, each) in [
        ("[a](http://b.c) ", 1),
        ("**a** ", 1),
        ("~~[a](http://b.c)~~ ", 2),
    ] {
        let paragraph = |count: usize| parse(&marks.repeat(count / each));
        assert!(paragraph(MARK_LIMIT).is_ok(), "{marks}");
        assert_eq!(paragraph(MARK_LIMIT + each), Err(TooLarge), "{marks}");
        let cell = |count: usize| parse(&format!("|a|\n|-|\n|{}|\n", marks.repeat(count / each)));
        assert!(cell(MARK_LIMIT).is_ok(), "{marks}");
        assert_eq!(cell(MARK_LIMIT + each), Err(TooLarge), "{marks}");
    }
    // Many of them take fewer letters, before the letters or after.
    let most = MARKED_LIMIT / MARK_LIMIT;
    let marks = "*a* ".repeat(MARK_LIMIT);
    let letters = |count: usize| "a ".repeat(count / 2 - 1) + &"b".repeat(2 + count % 2);
    let first = |count: usize| parse(&(marks.clone() + &letters(count - 2 * MARK_LIMIT)));
    let last = |count: usize| parse(&format!("{} {marks}", letters(count - 2 * MARK_LIMIT)));
    for length in [first(most), last(most)].map(|read| read.map(|read| read.body.len())) {
        assert_eq!(length, Ok(most));
    }
    assert_eq!(first(most + 1), Err(TooLarge));
    assert_eq!(last(most + 1), Err(TooLarge));
    // Many are fine spread over the file.
    let marks = |each: usize, paragraphs: usize| {
        let paragraph = "[a](http://b.c) ".repeat(each) + "\n\n";
        parse(&paragraph.repeat(paragraphs))
    };
    assert!(marks(20, 1_000).is_ok());
    assert!(marks(MARK_LIMIT, 80).is_ok());
    assert_eq!(marks(MARK_LIMIT, 120), Err(TooLarge));
}

/// A long or wide table is cut and says so; too many tables, cells or
/// letters in them are too much; pictures past the last one are their description.
#[test]
fn tables_and_pictures_are_bounded() {
    let table = |rows: usize, columns: usize| {
        let row = |cell: &str| format!("|{}\n", format!("{cell}|").repeat(columns));
        row("h") + &row("-") + &row("[c](a.md)").repeat(rows - 1)
    };
    let read_table = |rows, columns| read(&table(rows, columns)).tables.remove(0);
    let fits = read_table(ROW_LIMIT, 2);
    assert_eq!((fits.rows.len(), fits.cut), (ROW_LIMIT, false));
    let long = read_table(ROW_LIMIT + 1, 2);
    assert_eq!((long.rows.len(), long.cut), (ROW_LIMIT, true));
    let last = long.rows.last().expect("a last row");
    assert_eq!((last.len(), last[1].words()), (2, "c".to_owned()));
    let wide = read_table(2, COLUMN_LIMIT + 1);
    assert_eq!((wide.columns.len(), wide.cut), (COLUMN_LIMIT, true));
    assert_eq!(wide.rows[1].len(), COLUMN_LIMIT);
    assert_eq!(
        wide.rows[1][COLUMN_LIMIT - 1].links.len(),
        1,
        "no cell written twice"
    );
    assert!(!read_table(2, COLUMN_LIMIT).cut);

    let tables = |count: usize| parse(&"|a|\n|-|\n\n".repeat(count));
    assert!(tables(TABLE_LIMIT).is_ok());
    assert_eq!(tables(TABLE_LIMIT + 1), Err(TooLarge));
    let cells =
        |rows: usize| parse(&("|a|b|\n|-|-|\n".to_owned() + &"|c|d|\n".repeat(rows) + "\n").repeat(10));
    assert!(cells(ROW_LIMIT / 2).is_ok());
    assert_eq!(cells(ROW_LIMIT * 2 / 3), Err(TooLarge));
    let letters = |rows: usize, letters: usize| {
        parse(&format!(
            "|a|\n|-|\n{}",
            format!("|{}|\n", "b".repeat(letters)).repeat(rows)
        ))
    };
    assert!(letters(1, CELL_LIMIT).is_ok());
    assert_eq!(letters(1, CELL_LIMIT + 1), Err(TooLarge));
    assert!(letters(30, CELL_LIMIT).is_ok());
    assert_eq!(letters(40, CELL_LIMIT), Err(TooLarge), "in long words");

    let document = read(&"![b](a.png)\n\n".repeat(PICTURE_LIMIT + 1));
    assert_eq!(document.pictures.len(), PICTURE_LIMIT);
    assert!(document.body.text.ends_with("\u{fffc}\nb"));
    assert_eq!(document.body.spans[0].style, Style::Description);
    let document = read(&format!("![{}](a.png)", "b".repeat(DESCRIPTION_LIMIT * 2)));
    assert_eq!(document.pictures[0].description.len(), DESCRIPTION_LIMIT);
}

/// Files made to be slow are read or refused in time, whole or cut
/// anywhere, and never panic.
#[test]
fn files_made_to_be_slow_are_answered_soon() {
    let pieces = [
        "> ",
        "- ",
        "1. ",
        "* a\n  ",
        "[",
        "![",
        "]",
        "[a](",
        "*a ",
        "***a **b ",
        "_a ",
        "~~a ",
        "`a``b",
        "<",
        "<a ",
        "<a b=\"",
        "<!--",
        "<?",
        "&",
        "&amp;",
        "[a]\n[a]: b\n",
        "| a | b |\n",
        "a|\n-|\n",
        "\\",
        "# a\n",
        "# [a](#a)\n",
        "```\n",
        "*_",
        "[![a](b)](c)",
        "\n> - ",
        "<div>\n",
        "<b>",
        "a  \n",
        "[a](<b",
        "-\n-\n  -\n",
    ];
    for piece in pieces {
        let started = Instant::now();
        let _ = parse(&piece.repeat(BYTE_LIMIT / piece.len()));
        let one_line_too_few = piece.matches('\n').count().max(1);
        let _ = parse(&piece.repeat(LINE_LIMIT / one_line_too_few));
        let took = started.elapsed();
        // Generous: a debug build on a busy machine.
        assert!(took < Duration::from_secs(20), "{piece:?} took {took:?}");
    }
    let all = pieces.concat();
    for (end, _) in all.char_indices() {
        if let Ok(document) = parse(&all[..end]) {
            let _ = document.copied(0..document.body.len(), |_| true);
        }
    }
}
