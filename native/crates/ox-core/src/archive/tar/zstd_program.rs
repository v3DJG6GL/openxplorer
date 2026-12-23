// SPDX-License-Identifier: AGPL-3.0-only
//! Zstandard, which the system's `zstd` unpacks two to four times as fast
//! as the decoder the app links (`by_program`).
//!
//! The program gets only Zstandard frames whose history window the app's
//! limit allows. It would also unpack gzip, XZ or LZ4 data in between,
//! which the app's decoder refuses. Both agree on whole archives and nearly
//! all damaged ones: a few damaged frames without a checksum unpack, to
//! other data than was packed, in one of them and are refused by the other.

use std::ffi::OsStr;
use std::io::{self, Read};
use std::process::Command;

use super::by_program::{Format, Kinds, Part, Parts};
use super::{zstd, SharedStream, ZstdFrames};
use crate::archive::program::{sandboxed_command, system_program, Limits};
use crate::archive::MAX_DECODER_MEMORY_KIB;

/// Zstandard, unpacked by `zstd`. The program saves 6 to 16 ms for each MB
/// that is compressed, and the pipes cost 0.7 ms for each MB that is only
/// copied.
pub(super) const FORMAT: Format = Format {
    smallest: 8 * 1024 * 1024,
    command,
    own_decoder: |source| Box::new(ZstdFrames { source, frame: None }),
    parts: || Box::new(Frames::default()),
    gain: Some(9),
};
/// The largest block of a Zstandard stream, packed or not.
const MAX_BLOCK: u32 = 128 * 1024;
/// The kind of a block that is one byte, repeated.
const REPEATED: u32 = 1;
/// The kind of a compressed block.
const COMPRESSED: u32 = 2;

fn command() -> Option<Command> {
    // The window and what it is given on through take less.
    let limits = Limits {
        memory: 4 * u64::from(MAX_DECODER_MEMORY_KIB) * 1024,
        // It works for the app, which waits for it.
        is_nice: false,
    };
    let window = format!("--memory={MAX_DECODER_MEMORY_KIB}KB");
    let arguments = ["-d", "-c", "-q", "-q", &window].map(OsStr::new);
    sandboxed_command(&system_program("zstd")?, &arguments, limits)
}

/// The frames of a Zstandard stream, block by block.
#[derive(Default)]
struct Frames {
    /// Inside a frame, whether it ends with a checksum.
    frame: Option<bool>,
    /// The largest window of the frames so far.
    window: usize,
}

impl Parts for Frames {
    fn next_part(&mut self, source: &mut SharedStream) -> io::Result<Option<Part>> {
        match self.frame {
            Some(has_checksum) => self.block(source, has_checksum).map(Some),
            None if source.is_at_end()? => Ok(None),
            None => self.frame_header(source).map(Some),
        }
    }

    fn held_back(&self) -> usize {
        self.window
    }
}

impl Frames {
    /// Reads the header of the next block of a frame.
    fn block(&mut self, source: &mut SharedStream, has_checksum: bool) -> io::Result<Part> {
        let mut header = [0; 3];
        source.read_exact(&mut header)?;
        let fields = u32::from_le_bytes([header[0], header[1], header[2], 0]);
        let (is_last, kind, size) = (fields & 1 == 1, fields >> 1 & 3, fields >> 3);
        if size > MAX_BLOCK {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // A repeated byte is there once.
        let mut length = if kind == REPEATED { 1 } else { size };
        if is_last {
            length += if has_checksum { 4 } else { 0 };
            self.frame = None;
        }
        let mut kinds = Kinds::default();
        if kind == COMPRESSED {
            kinds.compressed = size.into();
        } else {
            kinds.copied = size.into();
        }
        Ok(Part {
            start: header.to_vec(),
            length,
            kinds,
        })
    }

    /// Reads the header of the next frame, or passes over a skippable
    /// frame.
    fn frame_header(&mut self, source: &mut SharedStream) -> io::Result<Part> {
        let header = zstd::checked_header(source)?;
        if let [0x28, 0xb5, 0x2f, 0xfd, descriptor, ..] = header[..] {
            let window = zstd::read_window(&mut &header[..])?;
            self.window = usize::try_from(window).map_or(usize::MAX, |window| window.max(self.window));
            // A single segment's header was read whole, as its content
            // size is its window. Otherwise the dictionary and the content
            // size are still to come.
            let mut length = 0;
            if descriptor & 0x20 == 0 {
                length += [0, 1, 2, 4][usize::from(descriptor & 3)];
                length += [0, 2, 4, 8][usize::from(descriptor >> 6)];
            }
            self.frame = Some(descriptor & 4 != 0);
            Ok(Part {
                start: header,
                length,
                kinds: Kinds::default(),
            })
        } else if let [0x50..=0x5f, 0x2a, 0x4d, 0x18] = header[..] {
            let mut length = [0; 4];
            source.read_exact(&mut length)?;
            source.pass_over(u64::from(u32::from_le_bytes(length)))?;
            Ok(Part::default())
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::time::Duration;

    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::super::by_program::tests as program;
    use super::super::by_program::tests::data;
    use super::super::tests::tar_of;
    use super::super::TarCompression;
    use super::*;

    /// A block of 128 KiB that are all the same.
    pub(in crate::archive::tar) const REPEATED_BLOCK: (u32, u32, &[u8]) = (REPEATED, MAX_BLOCK, &[1]);

    pub(in crate::archive::tar) fn frame(data: &[u8]) -> Vec<u8> {
        compress_to_vec(data, CompressionLevel::Fastest)
    }

    /// A frame of `blocks` (kind, size, what follows the header), with a
    /// window of 1 KiB times two to the power of `window`.
    pub(in crate::archive::tar) fn frame_of(window: u8, blocks: &[(u32, u32, &[u8])]) -> Vec<u8> {
        let mut frame = vec![0x28, 0xb5, 0x2f, 0xfd, 0, window << 3];
        for (index, (kind, size, data)) in blocks.iter().enumerate() {
            let is_last = u32::from(index + 1 == blocks.len());
            frame.extend_from_slice(&(size << 3 | kind << 1 | is_last).to_le_bytes()[..3]);
            frame.extend_from_slice(data);
        }
        frame
    }

    /// A frame of 32 blocks of 128 KiB that are stored as they are.
    fn stored_frame() -> Vec<u8> {
        let block = vec![3; MAX_BLOCK as usize];
        frame_of(10, &[(0, MAX_BLOCK, &block[..]); 32])
    }

    fn skippable_frame(length: u8) -> Vec<u8> {
        let mut frame = vec![0x53, 0x2a, 0x4d, 0x18, length, 0, 0, 0];
        frame.resize(frame.len() + usize::from(length), 7);
        frame
    }

    /// The program gets the Zstandard frames and nothing else: no
    /// skippable frame, no other format and no frame with a window above
    /// the limit.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_program_gets_only_checked_frames() {
        let parts_of = |stream: &[u8]| program::parts_of(&FORMAT, stream);
        let (first, second) = (frame(&data(500_000, 1)), frame(&data(300, 2)));
        let both = [first.clone(), second.clone()].concat();
        assert_eq!(parts_of(&both), (both.clone(), true));
        let skipping = [&skippable_frame(9)[..], &first, &skippable_frame(0), &second].concat();
        assert_eq!(parts_of(&skipping), (both, true));

        let gzip = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
        assert_eq!(parts_of(&[&first[..], &gzip].concat()), (first.clone(), false));
        let large_window = [0x28, 0xb5, 0x2f, 0xfd, 0, 144, 1, 0, 0];
        assert_eq!(
            parts_of(&[&first[..], &large_window].concat()),
            (first.clone(), false)
        );
        let large_block = frame_of(10, &[(0, MAX_BLOCK + 1, &vec![0; MAX_BLOCK as usize + 1])]);
        assert!(!parts_of(&large_block).1);
        for cut in [3, 5, 9, first.len() / 2, first.len() - 1] {
            assert!(!parts_of(&first[..cut]).1, "cut at {cut}");
        }
    }

    fn real_zstd() -> Option<Command> {
        program::real_program(&FORMAT, "zstd", &["-d", "-c", "-q", "-q"])
    }

    /// Whole, joined, cut and damaged streams unpack to the same bytes and
    /// end the same way with the program as without it.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_program_and_the_own_decoder_agree() {
        if real_zstd().is_none() {
            return;
        }
        let (first, second) = (frame(&data(700_000, 3)), frame(&data(200_000, 4)));
        let joined = [&first[..], &skippable_frame(20), &second, &skippable_frame(3)].concat();
        let mut wrong_checksum = joined.clone();
        let last = wrong_checksum.len() - 12;
        wrong_checksum[last] ^= 1;
        // 384 KiB that end in damage, held back for a window of 1 MiB also
        // while the next frame, with a small one, is read ahead.
        let repeated = (REPEATED, MAX_BLOCK, &[5][..]);
        let damaged = (COMPRESSED, 10, &[0xff; 10][..]);
        let large_then_small = [
            frame_of(10, &[repeated, repeated, repeated, damaged]),
            frame_of(0, &[(0, 3, b"end")]),
        ];
        let mut streams = vec![
            large_then_small.concat(),
            first.clone(),
            joined.clone(),
            wrong_checksum,
            Vec::new(),
            skippable_frame(4),
            [&first[..], b"tide"].concat(),
            [&first[..], &[0; 700]].concat(),
            [&first[..], &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3]].concat(),
            [&first[..], &[0x28, 0xb5, 0x2f, 0xfd, 0, 144, 1, 0, 0]].concat(),
        ];
        // A dictionary the archive does not hold.
        streams.push([&first[..], &[0x28, 0xb5, 0x2f, 0xfd, 0x21, 9, 0, 1, 0, 0]].concat());
        streams.extend((1..40).map(|part| joined[..joined.len() * part / 40].to_vec()));
        streams.extend((1..40).map(|part| {
            let mut damaged = joined.clone();
            let at = damaged.len() * part / 40;
            damaged[at] ^= 0x55;
            damaged
        }));
        for (index, stream) in streams.iter().enumerate() {
            let command = real_zstd().expect("installed");
            program::agree(&FORMAT, command, stream, &format!("stream {index}"));
        }
    }

    /// The program itself refuses a window above the limit too, and runs
    /// within the memory limit and, where there is one, in the sandbox.
    ///
    /// parity: ARC-005
    #[test]
    fn the_program_has_limits_of_its_own() {
        let Some(words) = program::words_of(&FORMAT) else {
            return;
        };
        for word in [
            "--data=536870912",
            "--unshare-all",
            "--die-with-parent",
            "--memory=131072KB",
        ] {
            assert!(words.iter().any(|given| given == word), "{word}: {words:?}");
        }
        assert!(words[0].ends_with("prlimit"), "{words:?}");
        // A 256 MiB window and one block of a repeated byte.
        let frame = [0x28, 0xb5, 0x2f, 0xfd, 0, 144, 0x03, 1, 0, 0];
        assert!(!program::takes(&FORMAT, &frame));
    }

    /// The program unpacks what is compressed. Data stored as it is, or one
    /// byte repeated, passes the app's decoder faster, and a mixed archive
    /// goes by what takes longer.
    ///
    /// parity: ARC-024
    #[test]
    fn the_kinds_of_the_blocks_choose_the_decoder() {
        let compressed = frame(&data(3_000_000, 9));
        let stored = stored_frame();
        let repeated = frame_of(10, &[REPEATED_BLOCK; 100]);
        let suits = |stream: &[u8], time| program::suits(&FORMAT, stream, time);
        assert!(suits(&compressed, Duration::MAX));
        assert!(!suits(&stored, Duration::MAX));
        assert!(!suits(&repeated, Duration::MAX));
        assert!(!suits(&[], Duration::MAX));
        for mixed in [
            [&stored[..], &skippable_frame(9), &compressed],
            [&compressed, &[], &stored],
        ] {
            assert!(suits(&mixed.concat(), Duration::MAX));
        }
        let little = [&stored[..], &stored, &stored, &stored, &stored, &compressed[..]].concat();
        assert!(!suits(&little, Duration::MAX));
        // What is seen in time counts, and nothing seen is no reason.
        assert!(!suits(&compressed, Duration::ZERO));
    }

    /// A large archive is unpacked by the program, also when it is read a
    /// second time, and a small one never.
    ///
    /// parity: ARC-024
    #[test]
    fn a_large_archive_is_unpacked_by_the_program() {
        if command().is_none() {
            eprintln!("zstd or its sandbox is missing: nothing is checked");
            return;
        }
        let starts_program = |stream: &[u8], length| program::starts_program(&FORMAT, stream, length);
        let part = data(128 * 1024, 10);
        let packed = frame(&part);
        let count = usize::try_from(FORMAT.smallest).expect("small") / packed.len() + 1;
        let tar = tar_of(&[("a", b'0', &part.repeat(count))]);
        let (header, rest) = tar.split_at(512);
        let end = frame(&rest[part.len() * count..]);
        let archive = [frame(header), packed.repeat(count), end].concat();
        let length = archive.len() as u64;
        assert!(starts_program(&archive, Some(length)));
        assert!(!starts_program(&archive, Some(FORMAT.smallest - 1)));
        assert!(!starts_program(&archive, None));
        assert!(!starts_program(&stored_frame().repeat(3), Some(length)));

        let start = part[..512].try_into().expect("a block");
        assert!(program::is_reread_by_the_program(
            TarCompression::Zstd,
            &archive,
            start
        ));
    }
}
