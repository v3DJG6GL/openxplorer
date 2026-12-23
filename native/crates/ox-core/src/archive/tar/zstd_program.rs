// SPDX-License-Identifier: AGPL-3.0-only
//! Unpacking a large Zstandard stream with the system's `zstd`, which is
//! about three times as fast as the decoder the app links, a pure Rust one.
//!
//! The program runs in the sandbox of `archive::program` and sees nothing
//! but the stream on its standard input. The app's own decoder stays the
//! judge of what is an archive:
//!
//! - The program gets only whole blocks of Zstandard frames whose history
//!   window the app's limit allows ([`Frames`]). It would also unpack gzip,
//!   XZ or LZ4 data in between, which the app's decoder refuses.
//! - Its output counts as the whole stream only when it got every byte up
//!   to the end of the archive's last frame and says that it succeeded.
//! - What it unpacked is given on as late as the app's decoder does, which
//!   keeps the last window of a frame until the frame has ended: an archive
//!   damaged after its last member is refused by both.
//! - However else it ends, as when it cannot start or finds the data
//!   damaged, the app's decoder unpacks the stream from its start and goes
//!   on where the program stopped, with its own verdict ([`Unpacked`]).
//!
//! Without the program or its sandbox, and for a small archive, which is
//! unpacked before a program has started, that decoder does it all.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::process::{ChildStdin, Command, Stdio};
use std::time::Duration;

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};

use super::{zstd, SharedStream, ZstdFrames};
use crate::archive::program::{sandboxed_command, system_program, Limits, Running};
use crate::archive::MAX_DECODER_MEMORY_KIB;
use crate::transfer::Cancellation;

/// The smallest archive unpacked by the program.
const WORTH_A_PROGRAM: u64 = 8 * 1024 * 1024;
/// What the program may use: the history window, which it is told not to
/// exceed either, with room for its buffers and its threads' stacks.
const LIMITS: Limits = Limits {
    memory: 4 * MAX_DECODER_MEMORY_KIB as u64 * 1024,
    // It works for the app, which waits for it.
    is_nice: false,
};
/// How much of the archive is made ready for the program at a time, and
/// how much of what it unpacked is read at a time.
const PIECE: usize = 128 * 1024;
/// The largest block of a Zstandard stream, packed or not.
const MAX_BLOCK: u32 = 128 * 1024;
/// The kind of a block that is one byte, repeated.
const REPEATED: u32 = 1;
/// How often a cancellation is looked for while the program works.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// The decoder of the Zstandard stream `source`, at its start; `length` is
/// that of the archive's file, when it is read from one.
pub(super) fn decoder(source: SharedStream, length: Option<u64>, cancel: &Cancellation) -> Box<dyn Read> {
    let is_worth_it = length.is_some_and(|length| length >= WORTH_A_PROGRAM);
    match is_worth_it.then(zstd_command).flatten() {
        Some(command) => Box::new(Unpacked::by(command, source, cancel)),
        None => Box::new(ZstdFrames { source, frame: None }),
    }
}

/// The command that unpacks its standard input to its standard output.
fn zstd_command() -> Option<Command> {
    let window = format!("--memory={MAX_DECODER_MEMORY_KIB}KB");
    let arguments = ["-d", "-c", "-q", "-q", &window].map(OsStr::new);
    sandboxed_command(&system_program("zstd")?, &arguments, LIMITS)
}

/// What a Zstandard stream unpacks to, by a program while that goes well.
struct Unpacked {
    source: SharedStream,
    decoder: Decoder,
    /// The bytes unpacked so far, and their checksum.
    count: u64,
    checksum: crc32fast::Hasher,
    cancel: Cancellation,
}

enum Decoder {
    Program(Program),
    Own(Box<ZstdFrames>),
}

impl Unpacked {
    /// The stream `source`, at its start, unpacked by `command`.
    fn by(command: Command, source: SharedStream, cancel: &Cancellation) -> Self {
        let decoder = match Program::start(command, source.clone(), cancel) {
            Ok(program) => Decoder::Program(program),
            Err(_) => Decoder::Own(Box::new(ZstdFrames {
                source: source.clone(),
                frame: None,
            })),
        };
        Self {
            source,
            decoder,
            count: 0,
            checksum: crc32fast::Hasher::new(),
            cancel: cancel.clone(),
        }
    }

    /// The app's decoder, after the bytes the program unpacked.
    fn own_decoder(&self) -> io::Result<Box<ZstdFrames>> {
        self.source.rewind()?;
        let mut frames = Box::new(ZstdFrames {
            source: self.source.clone(),
            frame: None,
        });
        let mut left = self.count;
        let mut checksum = crc32fast::Hasher::new();
        let mut piece = vec![0; PIECE];
        while left > 0 {
            not_cancelled(&self.cancel)?;
            let wanted = usize::try_from(left).map_or(PIECE, |left| left.min(PIECE));
            let count = frames.read(&mut piece[..wanted])?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            checksum.update(&piece[..count]);
            left -= count as u64;
        }
        // The archive changed meanwhile.
        if checksum.finalize() != self.checksum.clone().finalize() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(frames)
    }
}

impl Read for Unpacked {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let by_program = match &mut self.decoder {
            Decoder::Program(program) => program.read(buffer),
            Decoder::Own(frames) => return frames.read(buffer),
        };
        let error = match by_program {
            Ok(count) => {
                self.count += count as u64;
                self.checksum.update(&buffer[..count]);
                return Ok(count);
            }
            Err(error) => error,
        };
        not_cancelled(&self.cancel)?;
        glib::g_debug!(
            crate::LOG_DOMAIN,
            "zstd stopped after {} bytes, the app goes on: {error}",
            self.count
        );
        let mut frames = self.own_decoder()?;
        let count = frames.read(buffer);
        self.decoder = Decoder::Own(frames);
        count
    }
}

/// The running program and what it still has to get.
struct Program {
    running: Running,
    /// Its standard input, until it got everything.
    stdin: Option<ChildStdin>,
    frames: Frames,
    /// Bytes for it, from `written` on.
    piece: Vec<u8>,
    written: usize,
    /// What it unpacked and is not given on yet, and whether that is the
    /// rest of the stream.
    held: VecDeque<u8>,
    has_ended: bool,
    cancel: Cancellation,
}

impl Program {
    fn start(mut command: Command, source: SharedStream, cancel: &Cancellation) -> io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let missing = || io::Error::other("no pipe to the program");
        let running = Running {
            child,
            stdout: stdout.ok_or_else(missing)?,
        };
        let stdin = stdin.ok_or_else(missing)?;
        // Writing never waits, so its output is read meanwhile.
        fcntl_setfl(&stdin, fcntl_getfl(&stdin)? | OFlags::NONBLOCK)?;
        Ok(Self {
            running,
            stdin: Some(stdin),
            frames: Frames {
                source,
                next: Next::Frame,
                window: 0,
                cancel: cancel.clone(),
            },
            piece: Vec::new(),
            written: 0,
            held: VecDeque::new(),
            has_ended: false,
            cancel: cancel.clone(),
        })
    }

    /// Waits a moment for the program to take or to give something, and
    /// says which it does.
    fn wait(&self) -> io::Result<(bool, bool)> {
        let mut pipes = vec![PollFd::new(&self.running.stdout, PollFlags::IN)];
        pipes.extend(self.stdin.iter().map(|stdin| PollFd::new(stdin, PollFlags::OUT)));
        let timeout = Timespec::try_from(LOOK_AGAIN).map_err(io::Error::other)?;
        match poll(&mut pipes, Some(&timeout)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        let is_ready = |pipe: &PollFd<'_>| !pipe.revents().is_empty();
        Ok((pipes.get(1).is_some_and(is_ready), is_ready(&pipes[0])))
    }

    /// Hands the program as much as it takes.
    fn write(&mut self) {
        let Some(stdin) = &mut self.stdin else { return };
        match stdin.write(&self.piece[self.written..]) {
            Ok(count) => self.written += count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            // It stopped reading: how it ends says why.
            Err(_) => self.stdin = None,
        }
    }

    /// Whether the program, whose output ended, got the whole stream and
    /// says that it unpacked it.
    fn has_succeeded(&mut self) -> io::Result<bool> {
        let got_everything = self.stdin.is_none() && self.written == self.piece.len();
        if !got_everything || self.frames.next != Next::End {
            return Ok(false);
        }
        loop {
            if let Some(status) = self.running.child.try_wait()? {
                return Ok(status.success());
            }
            not_cancelled(&self.cancel)?;
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Reads what the program unpacks, handing it the stream meanwhile; 0
    /// at the end of the whole stream. It fails when the program ends in
    /// any other way, and once it is cancelled.
    fn unpack(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            not_cancelled(&self.cancel)?;
            if self.written == self.piece.len() && self.stdin.is_some() {
                self.piece.clear();
                self.written = 0;
                if self.frames.fill(&mut self.piece).is_err() {
                    self.frames.next = Next::Refused;
                }
                if self.piece.is_empty() {
                    self.stdin = None;
                }
            }
            let (can_write, can_read) = self.wait()?;
            if can_write {
                self.write();
            }
            if can_read {
                let count = self.running.stdout.read(buffer)?;
                if count == 0 && !self.has_succeeded()? {
                    return Err(io::Error::other("the program did not unpack the whole stream"));
                }
                return Ok(count);
            }
        }
    }
}

impl Read for Program {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut piece = Vec::new();
        while !self.has_ended && self.held.len() <= self.frames.window {
            piece.resize(PIECE, 0);
            let count = self.unpack(&mut piece)?;
            self.held.extend(&piece[..count]);
            self.has_ended = count == 0;
        }
        let kept = if self.has_ended { 0 } else { self.frames.window };
        let count = buffer.len().min(self.held.len() - kept);
        self.held.read(&mut buffer[..count])
    }
}

/// The frames of a Zstandard stream, read block by block without unpacking
/// them, so that the program gets nothing else, and no part of a block that
/// is cut short: it would unpack that, and the app's decoder does not.
struct Frames {
    source: SharedStream,
    next: Next,
    /// The largest window of the frames so far.
    window: usize,
    cancel: Cancellation,
}

/// What comes next in a Zstandard stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    /// A frame, or the end of the archive.
    Frame,
    /// A block of a frame, which ends with a checksum or not.
    Block { has_checksum: bool },
    /// Nothing: the archive ended with its last frame.
    End,
    /// Nothing for the program: no Zstandard frame, or one with too large
    /// a window, or one cut short.
    Refused,
}

impl Frames {
    /// Adds the next blocks of the stream to `piece`, [`PIECE`] and up to
    /// one more block; none when it ended.
    ///
    /// # Errors
    ///
    /// The source's error, a stream cut short, or a frame with too large a
    /// window. `piece` then holds what comes before it.
    fn fill(&mut self, piece: &mut Vec<u8>) -> io::Result<()> {
        while piece.len() < PIECE {
            not_cancelled(&self.cancel)?;
            match self.next {
                Next::Frame if self.source.is_at_end()? => self.next = Next::End,
                Next::Frame => self.start_frame(piece)?,
                Next::Block { has_checksum } => {
                    let mut header = [0; 4];
                    self.source.read_exact(&mut header[..3])?;
                    let fields = u32::from_le_bytes(header);
                    let (is_last, kind, size) = (fields & 1 == 1, fields >> 1 & 3, fields >> 3);
                    if size > MAX_BLOCK {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    // A repeated byte is there once.
                    let mut length = if kind == REPEATED { 1 } else { size };
                    if is_last {
                        length += if has_checksum { 4 } else { 0 };
                        self.next = Next::Frame;
                    }
                    self.copy(&header[..3], length, piece)?;
                }
                Next::End | Next::Refused => break,
            }
        }
        Ok(())
    }

    /// Adds `start` and the next `length` bytes to `piece`, or nothing when
    /// the stream ends before.
    fn copy(&mut self, start: &[u8], length: u32, piece: &mut Vec<u8>) -> io::Result<()> {
        let before = piece.len();
        piece.extend_from_slice(start);
        let copied = (&mut self.source).take(length.into()).read_to_end(piece);
        if !matches!(copied, Ok(copied) if copied == length as usize) {
            piece.truncate(before);
            return Err(copied
                .err()
                .unwrap_or_else(|| io::ErrorKind::UnexpectedEof.into()));
        }
        Ok(())
    }

    /// Adds the header of the next frame to `piece`, or passes over a
    /// skippable frame.
    fn start_frame(&mut self, piece: &mut Vec<u8>) -> io::Result<()> {
        let header = zstd::checked_header(&mut self.source)?;
        if let [0x28, 0xb5, 0x2f, 0xfd, descriptor, ..] = header[..] {
            let window = zstd::read_window(&mut &header[..])?;
            self.window = usize::try_from(window).map_or(usize::MAX, |window| window.max(self.window));
            // A single segment's header was read whole, as its content
            // size is its window. Otherwise the dictionary and the content
            // size are still to come.
            let mut left = 0;
            if descriptor & 0x20 == 0 {
                left += [0, 1, 2, 4][usize::from(descriptor & 3)];
                left += [0, 2, 4, 8][usize::from(descriptor >> 6)];
            }
            self.copy(&header, left, piece)?;
            self.next = Next::Block {
                has_checksum: descriptor & 4 != 0,
            };
        } else if let [0x50..=0x5f, 0x2a, 0x4d, 0x18] = header[..] {
            let mut length = [0; 4];
            self.source.read_exact(&mut length)?;
            self.source.pass_over(u64::from(u32::from_le_bytes(length)))?;
        } else {
            self.next = Next::Refused;
        }
        Ok(())
    }
}

/// An error once `cancel` is cancelled, which the callers of a reader
/// report as [`ArchiveError::Cancelled`](crate::archive::ArchiveError).
fn not_cancelled(cancel: &Cancellation) -> io::Result<()> {
    cancel.check().map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::Path;
    use std::time::Instant;

    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::*;

    fn source_of(stream: &[u8]) -> SharedStream {
        SharedStream::new(Box::new(Cursor::new(stream.to_vec())), true)
    }

    /// `length` bytes that compress a little, different for each `seed`.
    fn data(length: usize, mut seed: u32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(length + 8);
        while bytes.len() < length {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            bytes.extend_from_slice(&seed.to_le_bytes());
            bytes.extend_from_slice(b"tide");
        }
        bytes.truncate(length);
        bytes
    }

    fn frame(data: &[u8]) -> Vec<u8> {
        compress_to_vec(data, CompressionLevel::Fastest)
    }

    fn skippable_frame(length: u8) -> Vec<u8> {
        let mut frame = vec![0x53, 0x2a, 0x4d, 0x18, length, 0, 0, 0];
        frame.resize(frame.len() + usize::from(length), 7);
        frame
    }

    /// The program in its sandbox, or as it is where there is no sandbox;
    /// `None`, saying so, when it is not installed.
    fn real_program() -> Option<Command> {
        let program = system_program("zstd");
        if program.is_none() {
            eprintln!("zstd is not installed: nothing is unpacked with it");
        }
        zstd_command().or_else(|| program.map(bare_program))
    }

    fn bare_program(program: std::path::PathBuf) -> Command {
        let mut command = Command::new(program);
        command.args(["-d", "-c", "-q", "-q"]);
        command
    }

    /// A program that is not `zstd`: a shell `script`.
    fn script(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    /// Everything `reader` gives, a TAR's block at a time, and how it ends.
    fn read_all(mut reader: impl Read) -> (Vec<u8>, Result<(), io::ErrorKind>) {
        let mut unpacked = Vec::new();
        let mut block = [0; 512];
        loop {
            match reader.read(&mut block) {
                Ok(0) => return (unpacked, Ok(())),
                Ok(count) => unpacked.extend_from_slice(&block[..count]),
                Err(error) => return (unpacked, Err(error.kind())),
            }
        }
    }

    fn by_own_decoder(stream: &[u8]) -> (Vec<u8>, Result<(), io::ErrorKind>) {
        let source = source_of(stream);
        read_all(ZstdFrames { source, frame: None })
    }

    fn by(command: Command, stream: &[u8]) -> (Vec<u8>, Result<(), io::ErrorKind>) {
        read_all(Unpacked::by(command, source_of(stream), &Cancellation::new()))
    }

    /// The whole stream as the program gets it, or how that ends.
    fn frames_of(stream: &[u8]) -> (Vec<u8>, Next, bool) {
        let mut frames = Frames {
            source: source_of(stream),
            next: Next::Frame,
            window: 0,
            cancel: Cancellation::new(),
        };
        let mut all = Vec::new();
        loop {
            let mut piece = Vec::new();
            let filled = frames.fill(&mut piece);
            all.extend_from_slice(&piece);
            if filled.is_err() || piece.is_empty() {
                return (all, frames.next, filled.is_ok());
            }
        }
    }

    /// The program gets the Zstandard frames and nothing else: no
    /// skippable frame, no other format and no frame with a window above
    /// the limit.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_program_gets_only_checked_frames() {
        let (first, second) = (frame(&data(500_000, 1)), frame(&data(300, 2)));
        let both = [first.clone(), second.clone()].concat();
        assert_eq!(frames_of(&both), (both.clone(), Next::End, true));
        let skipping = [&skippable_frame(9)[..], &first, &skippable_frame(0), &second].concat();
        assert_eq!(frames_of(&skipping), (both, Next::End, true));

        let gzip = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
        let (fed, next, _) = frames_of(&[&first[..], &gzip].concat());
        assert_eq!((fed, next), (first.clone(), Next::Refused));
        let large_window = [0x28, 0xb5, 0x2f, 0xfd, 0, 144, 1, 0, 0];
        let (fed, _, is_well) = frames_of(&[&first[..], &large_window].concat());
        assert_eq!((fed, is_well), (first.clone(), false));
        for cut in [3, 5, 9, first.len() / 2, first.len() - 1] {
            let (_, _, is_well) = frames_of(&first[..cut]);
            assert!(!is_well, "cut at {cut}");
        }
    }

    /// Whole, joined, cut and damaged streams unpack to the same bytes and
    /// end the same way with the program as without it.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_program_and_the_own_decoder_agree() {
        if real_program().is_none() {
            return;
        }
        let (first, second) = (frame(&data(700_000, 3)), frame(&data(200_000, 4)));
        let joined = [&first[..], &skippable_frame(20), &second, &skippable_frame(3)].concat();
        let mut wrong_checksum = joined.clone();
        let last = wrong_checksum.len() - 12;
        wrong_checksum[last] ^= 1;
        let mut streams = vec![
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
            let command = real_program().expect("installed");
            let (unpacked, end) = by(command, stream);
            let (expected, expected_end) = by_own_decoder(stream);
            assert_eq!(end, expected_end, "stream {index}");
            assert!(unpacked == expected, "stream {index}");
        }
    }

    /// However a program ends but well, the own decoder goes on, and
    /// nothing is lost or read twice.
    ///
    /// parity: ARC-024
    #[test]
    fn a_program_that_fails_is_replaced_by_the_own_decoder() {
        let content = data(3_000_000, 5);
        let stream = [frame(&content[..2_000_000]), frame(&content[2_000_000..])].concat();
        let file = tempfile::NamedTempFile::new().expect("a file");
        std::fs::write(file.path(), &content).expect("the content");
        let path = file.path().display();
        for command in [
            Command::new("/nonexistent/zstd"),
            script("exit 1"),
            script("exit 0"),
            script("cat > /dev/null; exit 1"),
            script(&format!("head -c 1500000 {path}; exit 1")),
            script(&format!("head -c 1500000 {path}; cat > /dev/null; kill -9 $$")),
            // Everything, but it says that something was wrong.
            script(&format!("cat {path}; cat > /dev/null; exit 1")),
            // It never read the archive.
            script(&format!("head -c 1500000 {path}; exit 0")),
        ] {
            let shown = format!("{command:?}");
            let (unpacked, end) = by(command, &stream);
            assert_eq!(end, Ok(()), "{shown}");
            assert!(unpacked == content, "{shown}");
        }
        // Other data than the archive's is never mixed with it.
        let (_, end) = by(script("head -c 2500000 /dev/zero; exit 1"), &stream);
        assert_eq!(end, Err(io::ErrorKind::InvalidData));
    }

    /// Cancel ends a read at once although the program hangs, and the
    /// program is gone with its reader.
    ///
    /// parity: ARC-011
    #[test]
    fn cancelling_stops_a_program_that_hangs() {
        let cancel = Cancellation::new();
        let stream = frame(&data(3_000_000, 6));
        let mut unpacked = Unpacked::by(script("exec sleep 30"), source_of(&stream), &cancel);
        let Decoder::Program(program) = &unpacked.decoder else {
            panic!("the program starts");
        };
        let process = format!("/proc/{}", program.running.child.id());
        let begun = Instant::now();
        let canceller = cancel.clone();
        let cancelling = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });

        let error = unpacked.read(&mut [0; 100]);

        cancelling.join().expect("cancelled");
        assert!(error.is_err());
        assert!(begun.elapsed() < Duration::from_secs(10));
        assert!(Path::new(&process).exists());
        drop(unpacked);
        assert!(
            !Path::new(&process).exists(),
            "no process stays, not even a zombie"
        );
    }

    /// The pipes hold little, so how far the archive is read says how far
    /// it is unpacked.
    ///
    /// parity: ARC-011
    #[test]
    fn the_archive_is_read_no_further_than_it_is_unpacked() {
        let Some(command) = real_program() else { return };
        let stream = frame(&data(40_000_000, 8));
        let source = source_of(&stream);
        let mut unpacked = Unpacked::by(command, source.clone(), &Cancellation::new());

        unpacked.read_exact(&mut [0; 1000]).expect("unpacks");
        std::thread::sleep(Duration::from_millis(300));
        unpacked.read_exact(&mut [0; 1000]).expect("unpacks");

        assert!(matches!(unpacked.decoder, Decoder::Program(_)));
        let read = source.position();
        assert!(read * 4 < stream.len() as u64, "{read} of {}", stream.len());
    }

    /// The program itself refuses a window above the limit too, and runs
    /// within the memory limit and, where there is one, in the sandbox.
    ///
    /// parity: ARC-005
    #[test]
    fn the_program_has_limits_of_its_own() {
        let Some(mut command) = zstd_command() else {
            eprintln!("zstd or its sandbox is missing: nothing is checked");
            return;
        };
        let words: Vec<String> = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|word| word.to_string_lossy().into_owned())
            .collect();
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
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("starts");
        let _ = child.stdin.take().expect("its input").write_all(&frame);
        assert!(!child.wait().expect("ends").success());
    }
}
