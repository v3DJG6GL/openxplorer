// SPDX-License-Identifier: AGPL-3.0-only
//! XZ, which the system's `xz` unpacks in a third to four fifths of the time
//! the decoder the app links takes, whatever the data, and on several
//! threads where the archive has several blocks (`by_program`).
//!
//! The app's decoder takes four types of integrity check, dictionaries up
//! to its memory limit and nothing but XZ streams one after another. `xz`
//! takes more, so the program gets only the chunks of LZMA2 data, and what
//! is around them, of such streams.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::process::Command;

use super::by_program::{Format, Kinds, Part, Parts};
use super::{SharedStream, BLOCK};
use crate::archive::program::{sandboxed_command, system_program, Limits};
use crate::archive::MAX_DECODER_MEMORY_KIB;

/// XZ, unpacked by `xz`. Starting it takes as long as it saves with about
/// 1 MiB.
pub(super) const FORMAT: Format = Format {
    smallest: 2 * 1024 * 1024,
    command,
    own_decoder: |source| {
        Box::new(lzma_rust2::XzReader::new_mem_limit(
            source,
            true,
            MAX_DECODER_MEMORY_KIB,
        ))
    },
    parts: || Box::new(Streams::default()),
    gain: None,
};
/// The most threads, each of which unpacks a block.
const MAX_THREADS: usize = 4;
/// The memory `xz` keeps to by using fewer threads, in MiB. A last thread
/// takes little more than a dictionary, whatever this says.
const THREADS_MEMORY_MIB: u64 = 512;
/// The first bytes of a stream.
const MAGIC: [u8; 6] = [0xfd, b'7', b'z', b'X', b'Z', 0];
/// The filter that compresses, which every block has.
const LZMA2: u8 = 0x21;

/// `xz` before 5.4 knows neither several threads nor their memory limit. It
/// ends at once then, and the app's decoder does it all.
fn command() -> Option<Command> {
    let limits = Limits {
        memory: (THREADS_MEMORY_MIB + 256) * 1024 * 1024,
        // It works for the app, which waits for it.
        is_nice: false,
    };
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(MAX_THREADS));
    let threads = format!("--threads={threads}");
    let memory = format!("--memlimit-mt-decompress={THREADS_MEMORY_MIB}MiB");
    let arguments = ["-d", "-c", "-q", "-q", "--format=xz", &threads, &memory].map(OsStr::new);
    sandboxed_command(&system_program("xz")?, &arguments, limits)
}

/// The streams of an `.xz` file, chunk by chunk.
#[derive(Default)]
struct Streams {
    next: Next,
    /// The size of the integrity check after each block of the stream.
    check: u32,
}

/// What comes next in an `.xz` file.
#[derive(Debug, Default, Clone, Copy)]
enum Next {
    /// The first stream.
    #[default]
    First,
    /// Another stream, padding, or the end of the archive.
    Stream,
    /// A block, or the index.
    Block,
    /// A chunk of a block, after `packed` bytes of them.
    Chunk { packed: u64 },
    /// The number of records in the index.
    Index,
    /// So many `numbers` in the index, which is `size` bytes long so far.
    Records { numbers: u64, size: u64 },
}

impl Parts for Streams {
    fn next_part(&mut self, source: &mut SharedStream) -> io::Result<Option<Part>> {
        match self.next {
            Next::Stream if source.is_at_end()? => return Ok(None),
            Next::First | Next::Stream => self.stream(source),
            Next::Block => self.block(source),
            Next::Chunk { packed } => self.chunk(source, packed),
            Next::Index => {
                let mut start = Vec::new();
                let records = number(source, &mut start)?;
                self.next = Next::Records {
                    numbers: records.checked_mul(2).ok_or(io::ErrorKind::InvalidData)?,
                    // With the byte that is no block's.
                    size: 1 + start.len() as u64,
                };
                Ok(part(start, 0))
            }
            Next::Records { numbers: 0, size } => {
                self.next = Next::Stream;
                // The index's checksum and the stream's footer.
                Ok(part(Vec::new(), padding(size) + 4 + 12))
            }
            Next::Records { numbers, size } => {
                let mut start = Vec::new();
                number(source, &mut start)?;
                self.next = Next::Records {
                    numbers: numbers - 1,
                    size: size + start.len() as u64,
                };
                Ok(part(start, 0))
            }
        }
        .map(Some)
    }

    /// The app's decoder loses what it unpacked in a read that fails, and
    /// a TAR ends with one block.
    fn held_back(&self) -> usize {
        BLOCK
    }
}

impl Streams {
    /// Reads the header of a stream, or a piece of the padding before one.
    fn stream(&mut self, source: &mut SharedStream) -> io::Result<Part> {
        let mut start = vec![0; 4];
        source.read_exact(&mut start)?;
        if start == [0; 4] && matches!(self.next, Next::Stream) {
            return Ok(part(start, 0));
        }
        start.resize(12, 0);
        source.read_exact(&mut start[4..])?;
        self.check = match start[6..8] {
            [0, 0] => 0,
            [0, 1] => 4,
            [0, 4] => 8,
            [0, 10] => 32,
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        if start[..6] != MAGIC {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.next = Next::Block;
        Ok(part(start, 0))
    }

    /// Reads the header of a block, or the first byte of the index.
    fn block(&mut self, source: &mut SharedStream) -> io::Result<Part> {
        let mut start = vec![0];
        source.read_exact(&mut start)?;
        if start[0] == 0 {
            self.next = Next::Index;
            return Ok(part(start, 0));
        }
        start.resize((usize::from(start[0]) + 1) * 4, 0);
        source.read_exact(&mut start[1..])?;
        let dictionary = dictionary(&start[1..])?;
        if lzma_rust2::lzma2_get_memory_usage(dictionary) > MAX_DECODER_MEMORY_KIB {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        self.next = Next::Chunk { packed: 0 };
        Ok(part(start, 0))
    }

    /// Reads the header of a chunk, or the end of a block.
    fn chunk(&mut self, source: &mut SharedStream, packed: u64) -> io::Result<Part> {
        let mut start = vec![0];
        source.read_exact(&mut start)?;
        let control = start[0];
        if control == 0 {
            self.next = Next::Block;
            return Ok(part(start, padding(packed + 1) + self.check));
        }
        let length = match control {
            1 | 2 => {
                start.resize(3, 0);
                source.read_exact(&mut start[1..])?;
                u16::from_be_bytes([start[1], start[2]])
            }
            0x80.. => {
                // New properties take one more byte.
                start.resize(if control >= 0xc0 { 6 } else { 5 }, 0);
                source.read_exact(&mut start[1..])?;
                u16::from_be_bytes([start[3], start[4]])
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        let length = u32::from(length) + 1;
        self.next = Next::Chunk {
            packed: packed + start.len() as u64 + u64::from(length),
        };
        Ok(part(start, length))
    }
}

fn part(start: Vec<u8>, length: u32) -> Part {
    Part {
        start,
        length,
        kinds: Kinds::default(),
    }
}

/// How many bytes fill `size` up to a multiple of four.
fn padding(size: u64) -> u32 {
    [0, 3, 2, 1][(size % 4) as usize]
}

/// Reads a number of seven bits a byte, adding its bytes to `read`.
fn number(source: &mut impl Read, read: &mut Vec<u8>) -> io::Result<u64> {
    let mut number = 0;
    for shift in (0..63).step_by(7) {
        let mut byte = [0];
        source.read_exact(&mut byte)?;
        read.push(byte[0]);
        number |= u64::from(byte[0] & 0x7f) << shift;
        if byte[0] & 0x80 == 0 {
            return Ok(number);
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

/// The size of the dictionary a block needs, from its header after the
/// first byte. A block with another filter before LZMA2, as for programs,
/// is refused: how much the app's decoder gives of a damaged one depends on
/// how it is read.
fn dictionary(mut header: &[u8]) -> io::Result<u32> {
    let mut flags = [0];
    header.read_exact(&mut flags)?;
    // The sizes of the block, each when it is there.
    for size in [0x40, 0x80] {
        if flags[0] & size != 0 {
            number(&mut header, &mut Vec::new())?;
        }
    }
    match *header {
        [LZMA2, 1, size @ 0..=39, ..] => Ok((2 | u32::from(size & 1)) << (size / 2 + 11)),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::io::Write as _;
    use std::num::NonZeroU64;

    use lzma_rust2::{CheckType, FilterType, XzOptions, XzWriter};

    use super::super::by_program::tests as program;
    use super::super::by_program::tests::data;
    use super::super::tests::tar_of;
    use super::super::TarCompression;
    use super::*;

    const CHECKS: [CheckType; 4] = [
        CheckType::None,
        CheckType::Crc32,
        CheckType::Crc64,
        CheckType::Sha256,
    ];

    pub(in crate::archive::tar) fn real_xz() -> Option<Command> {
        program::real_program(&FORMAT, "xz", &["-d", "-c", "-q", "-q", "--format=xz"])
    }

    /// `data` as a stream with `block` bytes in each of its blocks.
    pub(in crate::archive::tar) fn packed(data: &[u8], block: Option<u64>) -> Vec<u8> {
        packed_with(data, block, CheckType::Crc64, None)
    }

    fn packed_with(data: &[u8], block: Option<u64>, check: CheckType, filter: Option<FilterType>) -> Vec<u8> {
        let mut options = XzOptions::with_preset(0);
        options.set_block_size(block.and_then(NonZeroU64::new));
        options.set_check_sum_type(check);
        if let Some(filter) = filter {
            options.prepend_pre_filter(filter, if filter == FilterType::Delta { 4 } else { 0 });
        }
        let mut writer = XzWriter::new(Vec::new(), options).expect("a writer");
        writer.write_all(data).expect("packs");
        writer.finish().expect("packs")
    }

    fn crc32(bytes: &[u8]) -> [u8; 4] {
        crc32fast::hash(bytes).to_le_bytes()
    }

    fn sized(mut number: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        while number >= 0x80 {
            bytes.push(number.to_le_bytes()[0] | 0x80);
            number >>= 7;
        }
        bytes.push(number.to_le_bytes()[0]);
        bytes
    }

    /// A stream, made by hand, of `blocks` with the same `content`, stored.
    struct Stream<'a> {
        check: u8,
        /// The code of the dictionary's size.
        dictionary: u8,
        content: &'a [u8],
        blocks: u64,
        /// What the block headers state, packed and unpacked.
        sizes: Option<(u64, u64)>,
        /// The number of records in the index, and how much too large the
        /// unpacked size in each is.
        records: u64,
        too_large: u64,
    }

    impl Default for Stream<'_> {
        fn default() -> Self {
            Self {
                check: 0,
                dictionary: 0,
                content: b"The tide comes in.",
                blocks: 1,
                sizes: None,
                records: 1,
                too_large: 0,
            }
        }
    }

    impl Stream<'_> {
        fn bytes(&self) -> Vec<u8> {
            let flags = [0, self.check];
            let mut stream = [&MAGIC[..], &flags, &crc32(&flags)].concat();
            let mut header = match self.sizes {
                Some((packed, unpacked)) => [vec![0, 0xc0], sized(packed), sized(unpacked)].concat(),
                None => vec![0, 0],
            };
            header.extend_from_slice(&[0x21, 1, self.dictionary]);
            header.resize(header.len().next_multiple_of(4), 0);
            header[0] = u8::try_from(header.len() / 4).expect("short");
            header.extend_from_slice(&crc32(&header));
            let mut chunks = Vec::new();
            for (index, chunk) in self.content.chunks(65536).enumerate() {
                let length = u16::try_from(chunk.len() - 1).expect("short").to_be_bytes();
                chunks.push(if index == 0 { 1 } else { 2 });
                chunks.extend_from_slice(&length);
                chunks.extend_from_slice(chunk);
            }
            chunks.push(0);
            let check = match self.check {
                0 => 0,
                1..=3 => 4,
                4..=6 => 8,
                7..=9 => 16,
                _ => 32,
            };
            let unpadded = (header.len() + chunks.len() + check) as u64;
            chunks.resize(chunks.len().next_multiple_of(4), 0);
            match self.check {
                1 => chunks.extend_from_slice(&crc32(self.content)),
                _ => chunks.resize(chunks.len() + check, 0),
            }
            for _ in 0..self.blocks {
                stream.extend_from_slice(&header);
                stream.extend_from_slice(&chunks);
            }
            let mut index = [vec![0], sized(self.records)].concat();
            for _ in 0..self.records {
                index.extend(sized(unpadded));
                index.extend(sized(self.content.len() as u64 + self.too_large));
            }
            index.resize(index.len().next_multiple_of(4), 0);
            index.extend_from_slice(&crc32(&index));
            let mut footer = (u32::try_from(index.len() / 4 - 1).expect("short"))
                .to_le_bytes()
                .to_vec();
            footer.extend_from_slice(&flags);
            stream.extend_from_slice(&index);
            stream.extend_from_slice(&crc32(&footer));
            stream.extend_from_slice(&footer);
            stream.extend_from_slice(b"YZ");
            stream
        }
    }

    /// The program gets whole XZ streams that the app's decoder takes and
    /// nothing else.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_program_gets_only_checked_streams() {
        let parts_of = |stream: &[u8]| program::parts_of(&FORMAT, stream);
        let first = packed(&data(500_000, 1), Some(1 << 18));
        let second = packed_with(&data(300, 2), None, CheckType::Sha256, None);
        let both = [&first[..], &[0; 8], &second, &[0; 4]].concat();
        assert_eq!(parts_of(&both), (both.clone(), true));
        let empty = packed(&[], None);
        assert_eq!(parts_of(&empty), (empty.clone(), true));
        for check in [1, 4, 10] {
            let stream = Stream {
                check,
                blocks: 3,
                records: 3,
                ..Stream::default()
            }
            .bytes();
            assert_eq!(parts_of(&stream), (stream.clone(), true), "check {check}");
        }
        for check in (0..16).filter(|check| ![0, 1, 4, 10].contains(check)) {
            let stream = Stream {
                check,
                ..Stream::default()
            }
            .bytes();
            assert_eq!(
                parts_of(&[&first[..], &stream].concat()),
                (first.clone(), false),
                "check {check}"
            );
        }
        // 96 MiB is the largest dictionary within the limit.
        for (dictionary, is_taken) in [(29, true), (30, false), (39, false), (40, false), (255, false)] {
            let stream = Stream {
                dictionary,
                ..Stream::default()
            }
            .bytes();
            assert_eq!(parts_of(&stream).1, is_taken, "dictionary {dictionary}");
        }
        for filter in [FilterType::BcjX86, FilterType::Delta] {
            let stream = packed_with(b"tide", None, CheckType::Crc64, Some(filter));
            assert!(!parts_of(&stream).1, "{filter:?}");
        }
        let gzip = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0, 0];
        assert_eq!(parts_of(&[&first[..], &gzip].concat()), (first.clone(), false));
        assert!(
            !parts_of(&[&[0; 4][..], &first].concat()).1,
            "padding before the first stream"
        );
        for cut in [
            0,
            3,
            11,
            12,
            20,
            first.len() / 2,
            first.len() - 13,
            first.len() - 1,
        ] {
            assert!(!parts_of(&first[..cut]).1, "cut at {cut}");
        }
    }

    /// Whether `stream` is whole and whether the program unpacked all of
    /// it, after checking that both ways give the same.
    fn agree(stream: &[u8], name: &str) -> (bool, bool) {
        program::agree(&FORMAT, real_xz().expect("installed"), stream, name)
    }

    /// Two streams of several blocks and of one, joined.
    fn joined() -> Vec<u8> {
        let (first, second) = (data(700_000, 3), data(200_000, 4));
        [
            &packed(&first, Some(1 << 18))[..],
            &[0; 4],
            &packed(&second, None),
        ]
        .concat()
    }

    /// A stream made by hand, changed by `change`, and one after it.
    fn by_hand(change: impl FnOnce(&mut Stream)) -> Vec<u8> {
        let mut stream = Stream::default();
        change(&mut stream);
        [stream.bytes(), Stream::default().bytes()].concat()
    }

    /// The program unpacks every kind of whole archive to the same bytes as
    /// the app's decoder.
    ///
    /// parity: ARC-024
    #[test]
    fn whole_streams_unpack_to_the_same() {
        if real_xz().is_none() {
            return;
        }
        let content = data(700_000, 3);
        for check in CHECKS {
            for block in [None, Some(1 << 18)] {
                for filter in [None, Some(FilterType::Delta), Some(FilterType::BcjArm64)] {
                    let stream = packed_with(&content, block, check, filter);
                    let name = format!("{check:?}, {block:?}, {filter:?}");
                    assert_eq!(agree(&stream, &name), (true, filter.is_none()), "{name}");
                }
            }
        }
        let three = |stream: &mut Stream| (stream.blocks, stream.records) = (3, 3);
        let long = Stream {
            content: &data(300_000, 5),
            check: 1,
            ..Stream::default()
        };
        for (name, stream) in [
            ("joined", joined()),
            ("padded", [&joined()[..], &[0; 512]].concat()),
            ("by hand", by_hand(|_| ())),
            ("three blocks", by_hand(three)),
            (
                "three with their sizes",
                by_hand(|stream| {
                    three(stream);
                    stream.sizes = Some((22, 18));
                }),
            ),
            ("long", long.bytes()),
        ] {
            assert_eq!(agree(&stream, name), (true, true), "{name}");
        }
    }

    /// Where the app's decoder is stricter or less strict than the program,
    /// its verdict counts.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_own_decoder_has_the_last_word() {
        if real_xz().is_none() {
            return;
        }
        for (name, stream) in [
            ("another size", by_hand(|stream| stream.sizes = Some((22, 19)))),
            (
                "another packed size",
                by_hand(|stream| stream.sizes = Some((23, 18))),
            ),
            (
                "another size in the index",
                by_hand(|stream| stream.too_large = 1),
            ),
        ] {
            assert_eq!(agree(&stream, name), (true, false), "{name}");
        }
        // A chunk that says it is one block of a TAR shorter than its data:
        // the app's decoder fails in the read of its last block.
        let mut short = packed_with(&data(1024, 6), None, CheckType::None, None);
        let chunk = 12 + (usize::from(short[12]) + 1) * 4;
        assert_eq!(short[chunk + 1..chunk + 3], 1023_u16.to_be_bytes());
        short[chunk + 1..chunk + 3].copy_from_slice(&511_u16.to_be_bytes());
        let after = |end: &[u8]| [&joined()[..], end].concat();
        for (name, stream) in [
            ("half padded", after(&[0; 6])),
            ("more data", after(b"tide")),
            (
                "lzma after it",
                after(&[0x5d, 0, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 0]),
            ),
            ("a record too many", by_hand(|stream| stream.records = 2)),
            ("a record too few", by_hand(|stream| stream.blocks = 2)),
            ("another check", by_hand(|stream| stream.check = 4)),
            ("an unknown check", after(&by_hand(|stream| stream.check = 2))),
            (
                "a large dictionary",
                after(&by_hand(|stream| stream.dictionary = 30)),
            ),
            ("a short chunk", short),
            ("nothing", Vec::new()),
        ] {
            assert_eq!(agree(&stream, name), (false, false), "{name}");
        }
    }

    /// Cut and damaged streams give the same bytes and end the same way
    /// with the program as without it.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn damaged_streams_end_the_same() {
        if real_xz().is_none() {
            return;
        }
        let joined = joined();
        for part in 1..40 {
            let at = joined.len() * part / 40;
            agree(&joined[..at], &format!("cut at {at}"));
            let mut damaged = joined.clone();
            damaged[at] ^= 0x55;
            agree(&damaged, &format!("damaged at {at}"));
        }
        // The headers, the index and the footer.
        let small = [packed(&data(300, 4), Some(100)), Stream::default().bytes()].concat();
        for at in 0..small.len() {
            let mut damaged = small.clone();
            damaged[at] ^= 0x04;
            agree(&damaged, &format!("small, damaged at {at}"));
        }
    }

    /// The program runs in the sandbox, within a memory limit that leaves
    /// room for its own, and takes nothing but XZ.
    ///
    /// parity: ARC-005
    #[test]
    fn the_program_has_limits_of_its_own() {
        let Some(words) = program::words_of(&FORMAT) else {
            return;
        };
        for word in [
            "--data=805306368",
            "--unshare-all",
            "--die-with-parent",
            "--memlimit-mt-decompress=512MiB",
        ] {
            assert!(words.iter().any(|given| given == word), "{word}: {words:?}");
        }
        assert!(words[0].ends_with("prlimit"), "{words:?}");
        assert!(program::takes(&FORMAT, &packed(b"tide", None)));
        // "tide" as `xz --format=lzma` packs it.
        let lzma = [
            0x5d, 0, 0, 0x80, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0x3a, 0x1a, 0x48, 0xb0,
            0x5d, 0xf3, 0x45, 0x3f, 0xff, 0xfa, 0x70, 0xe0, 0,
        ];
        assert!(!program::takes(&FORMAT, &lzma));
    }

    /// A large archive is unpacked by the program, also when it is read a
    /// second time, and a small one never.
    ///
    /// parity: ARC-024
    #[test]
    fn a_large_archive_is_unpacked_by_the_program() {
        if command().is_none() {
            eprintln!("xz or its sandbox is missing: nothing is checked");
            return;
        }
        let content = data(5_000_000, 10);
        let archive = packed(&tar_of(&[("a", b'0', &content)]), Some(1 << 20));
        let length = archive.len() as u64;
        assert!(length > FORMAT.smallest);
        let starts_program = |stream: &[u8], length| program::starts_program(&FORMAT, stream, length);
        assert!(starts_program(&archive, Some(length)));
        assert!(!starts_program(&archive, Some(FORMAT.smallest - 1)));
        assert!(!starts_program(&archive, None));
        // Stored data too.
        let stored = Stream {
            content: &content,
            ..Stream::default()
        }
        .bytes();
        assert!(starts_program(&stored, Some(length)));
        let start = content[..512].try_into().expect("a block");
        assert!(program::is_reread_by_the_program(
            TarCompression::Xz,
            &archive,
            start
        ));
    }
}
