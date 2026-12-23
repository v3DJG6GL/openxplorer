// SPDX-License-Identifier: AGPL-3.0-only
//! Unpacking a large Zstandard stream with the system's `zstd`, which is
//! two to four times as fast as the decoder the app links, a pure Rust
//! one, where the data is compressed. Data stored as it is and repeated
//! bytes pass that decoder faster than two pipes, so the kinds of the
//! blocks decide ([`Kinds`]).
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
//! Both decoders then agree on whole archives and nearly all damaged ones.
//! A few damaged frames without a checksum unpack, to other data than was
//! packed, in one of them and are refused by the other.
//!
//! Without the program or its sandbox, and for a small archive, which is
//! unpacked before a program has started, that decoder does it all.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::mem;
use std::process::{ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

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
/// The kind of a compressed block.
const COMPRESSED: u32 = 2;
/// How often a cancellation is looked for while the program works.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// How long the program may take and give nothing while the app waits for
/// it. It needs far less than a second for a block, even on a busy
/// computer.
const PATIENCE: Duration = Duration::from_secs(30);

/// The decoder of the Zstandard stream `source`, at its start; `length` is
/// that of the archive's file, when it is read from one.
pub(super) fn decoder(source: SharedStream, length: Option<u64>, cancel: &Cancellation) -> Box<dyn Read> {
    let length = length.filter(|length| *length >= WORTH_A_PROGRAM);
    match length.zip(length.and_then(|_| zstd_command())) {
        Some((length, command)) => Box::new(Unpacked {
            source,
            decoder: Decoder::Undecided(command, length),
            count: 0,
            checksum: crc32fast::Hasher::new(),
            cancel: cancel.clone(),
        }),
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
    /// Nothing is read yet of the archive, which is as long as given, and
    /// the command may be the faster way.
    Undecided(Command, u64),
    Program(Program),
    Own(Box<ZstdFrames>),
    /// Reading failed. What was unpacked may be lost, so nothing follows.
    Failed,
}

impl Unpacked {
    /// The faster decoder of an archive of `length` bytes: `command`, or
    /// the app's.
    fn faster(&self, command: Command, length: u64) -> io::Result<Decoder> {
        self.source.rewind()?;
        self.source.set_reads_ahead(false);
        let kinds = Kinds::of(&self.source, length, Kinds::looking_for(length), &self.cancel);
        self.source.set_reads_ahead(true);
        self.source.rewind()?;
        Ok(if kinds.suit_the_program() {
            self.by(command)
        } else {
            self.own_decoder()
        })
    }

    /// `command` at the start of the stream, or the app's decoder when it
    /// does not start.
    fn by(&self, command: Command) -> Decoder {
        Program::start(command, self.source.clone(), &self.cancel)
            .map_or_else(|_| self.own_decoder(), Decoder::Program)
    }

    /// The app's decoder, which reads on where the archive is.
    fn own_decoder(&self) -> Decoder {
        Decoder::Own(Box::new(ZstdFrames {
            source: self.source.clone(),
            frame: None,
        }))
    }

    /// The app's decoder, after the bytes the program unpacked.
    fn own_decoder_from_here(&self) -> io::Result<Decoder> {
        self.source.rewind()?;
        let mut decoder = self.own_decoder();
        let mut left = self.count;
        let mut checksum = crc32fast::Hasher::new();
        let mut piece = vec![0; PIECE];
        while left > 0 {
            not_cancelled(&self.cancel)?;
            let wanted = usize::try_from(left).map_or(PIECE, |left| left.min(PIECE));
            let count = decoder.read(&mut piece[..wanted])?;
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
        Ok(decoder)
    }
}

impl Read for Decoder {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Decoder::Program(program) => program.read(buffer),
            Decoder::Own(frames) => frames.read(buffer),
            Decoder::Undecided(..) | Decoder::Failed => Err(io::ErrorKind::InvalidData.into()),
        }
    }
}

impl Read for Unpacked {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if let Decoder::Undecided(..) = self.decoder {
            if let Decoder::Undecided(command, length) = mem::replace(&mut self.decoder, Decoder::Failed) {
                self.decoder = self.faster(command, length)?;
            }
        }
        let read = self.decoder.read(buffer);
        if !matches!(self.decoder, Decoder::Program(_)) {
            return read;
        }
        let error = match read {
            Ok(count) => {
                self.count += count as u64;
                self.checksum.update(&buffer[..count]);
                return Ok(count);
            }
            Err(error) => error,
        };
        // The program and what it unpacked make room for the other decoder.
        self.decoder = Decoder::Failed;
        not_cancelled(&self.cancel)?;
        glib::g_debug!(
            crate::LOG_DOMAIN,
            "zstd stopped after {} bytes, the app goes on: {error}",
            self.count
        );
        self.decoder = self.own_decoder_from_here()?;
        self.decoder.read(buffer)
    }
}

/// How much of an archive is in blocks of each kind, in bytes, as their
/// headers state it.
#[derive(Debug, Default)]
struct Kinds {
    /// What compressed blocks are packed to, which takes time to unpack.
    compressed: u64,
    /// What stored blocks and repeated bytes unpack to, which is copied.
    copied: u64,
}

impl Kinds {
    /// How long looking through an archive of `length` bytes may take:
    /// about a quarter of the time the app's decoder needs to copy it. In
    /// that time all headers are read, unless the disk or share is slow.
    fn looking_for(length: u64) -> Duration {
        Duration::from_millis(20) + Duration::from_micros(length / 10_000)
    }

    /// Looks through the headers of the archive's blocks for a time, or
    /// until one cannot be read, which its decoder will say.
    fn of(source: &SharedStream, length: u64, time: Duration, cancel: &Cancellation) -> Self {
        let begun = Instant::now();
        let mut kinds = Self::default();
        let mut frames = Frames::new(source.clone(), cancel);
        while source.position() < length && begun.elapsed() < time && !cancel.is_cancelled() {
            if kinds.add_next(&mut frames).is_err() {
                break;
            }
        }
        kinds
    }

    /// Adds the next block, or passes the start of a frame.
    fn add_next(&mut self, frames: &mut Frames) -> io::Result<()> {
        match frames.next {
            Next::Frame => frames.start_frame(&mut Vec::new()),
            Next::Block { has_checksum } => {
                let block = frames.start_block(has_checksum)?;
                match block.kind {
                    COMPRESSED => self.compressed += u64::from(block.size),
                    _ => self.copied += u64::from(block.size),
                }
                frames.source.pass_over(block.length.into())
            }
            Next::End | Next::Refused => Err(io::ErrorKind::InvalidData.into()),
        }
    }

    /// Whether the program is the faster way. It saves 6 to 16 ms for each
    /// MB that is compressed, and the pipes cost 0.7 ms for each MB that is
    /// only copied.
    fn suit_the_program(&self) -> bool {
        self.compressed * 9 > self.copied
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
    /// How long it may do nothing, and has done so while the app waited.
    patience: Duration,
    idle: Duration,
    cancel: Cancellation,
}

impl Program {
    fn start(mut command: Command, source: SharedStream, cancel: &Cancellation) -> io::Result<Self> {
        #[cfg(test)]
        tests::STARTED.set(tests::STARTED.get() + 1);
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
            frames: Frames::new(source, cancel),
            piece: Vec::new(),
            written: 0,
            held: VecDeque::new(),
            has_ended: false,
            patience: PATIENCE,
            idle: Duration::ZERO,
            cancel: cancel.clone(),
        })
    }

    /// Waits a moment for the program to take or to give something, and
    /// says which it does.
    ///
    /// # Errors
    ///
    /// It did neither for too long.
    fn wait(&mut self) -> io::Result<(bool, bool)> {
        let mut pipes = vec![PollFd::new(&self.running.stdout, PollFlags::IN)];
        pipes.extend(self.stdin.iter().map(|stdin| PollFd::new(stdin, PollFlags::OUT)));
        let timeout = Timespec::try_from(LOOK_AGAIN).map_err(io::Error::other)?;
        match poll(&mut pipes, Some(&timeout)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
        let is_ready = |pipe: &PollFd<'_>| !pipe.revents().is_empty();
        let ready = (pipes.get(1).is_some_and(is_ready), is_ready(&pipes[0]));
        if ready == (false, false) {
            self.has_idled(LOOK_AGAIN)?;
        } else {
            self.idle = Duration::ZERO;
        }
        Ok(ready)
    }

    /// Counts `time` the app waited for nothing.
    fn has_idled(&mut self, time: Duration) -> io::Result<()> {
        self.idle += time;
        if self.idle > self.patience {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the program does nothing",
            ));
        }
        Ok(())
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
            let moment = Duration::from_millis(1);
            std::thread::sleep(moment);
            self.has_idled(moment)?;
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
            // Growing step by step would take up to twice the window.
            let most = self.frames.window + PIECE;
            self.held.reserve_exact(most.saturating_sub(self.held.len()));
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

/// A block of a frame, whose header is read.
struct Block {
    header: [u8; 3],
    kind: u32,
    /// The size its header states: of what follows, or for a repeated byte
    /// of what it unpacks to.
    size: u32,
    /// How many bytes follow, with the frame's checksum after the last
    /// block.
    length: u32,
}

impl Frames {
    fn new(source: SharedStream, cancel: &Cancellation) -> Self {
        Self {
            source,
            next: Next::Frame,
            window: 0,
            cancel: cancel.clone(),
        }
    }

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
                    let block = self.start_block(has_checksum)?;
                    self.copy(&block.header, block.length, piece)?;
                }
                Next::End | Next::Refused => break,
            }
        }
        Ok(())
    }

    /// Reads the header of the next block of a frame.
    fn start_block(&mut self, has_checksum: bool) -> io::Result<Block> {
        let mut header = [0; 3];
        self.source.read_exact(&mut header)?;
        let fields = u32::from_le_bytes([header[0], header[1], header[2], 0]);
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
        Ok(Block {
            header,
            kind,
            size,
            length,
        })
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
    use std::cell::Cell;
    use std::io::Cursor;
    use std::path::Path;

    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::super::tests::tar_of;
    use super::super::{TarArchive, TarCompression};
    use super::*;

    thread_local! {
        /// How many programs were started.
        pub(super) static STARTED: Cell<u32> = const { Cell::new(0) };
    }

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

    /// A frame of `blocks` (kind, size, what follows the header), with a
    /// window of 1 KiB times two to the power of `window`.
    fn frame_of(window: u8, blocks: &[(u32, u32, &[u8])]) -> Vec<u8> {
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

    /// Whether [`decoder`] starts the program for `stream`, said to be
    /// `length` bytes long. Tried again, as looking through it ends early
    /// on a busy computer.
    fn starts_program(stream: &[u8], length: Option<u64>) -> bool {
        (0..20).any(|_| {
            let before = STARTED.get();
            let mut reader = decoder(source_of(stream), length, &Cancellation::new());
            reader.read_exact(&mut [0]).expect("unpacks");
            STARTED.get() > before
        })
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

    /// The stream `source`, unpacked by `command` whatever it holds.
    fn unpacked_by(command: Command, source: SharedStream, cancel: &Cancellation) -> Unpacked {
        let mut unpacked = Unpacked {
            source,
            decoder: Decoder::Failed,
            count: 0,
            checksum: crc32fast::Hasher::new(),
            cancel: cancel.clone(),
        };
        unpacked.decoder = unpacked.by(command);
        unpacked
    }

    fn by(command: Command, stream: &[u8]) -> (Vec<u8>, Result<(), io::ErrorKind>) {
        read_all(unpacked_by(command, source_of(stream), &Cancellation::new()))
    }

    /// The whole stream as the program gets it, or how that ends.
    fn frames_of(stream: &[u8]) -> (Vec<u8>, Next, bool) {
        let mut frames = Frames::new(source_of(stream), &Cancellation::new());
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
        let large_block = frame_of(10, &[(0, MAX_BLOCK + 1, &vec![0; MAX_BLOCK as usize + 1])]);
        let (_, _, is_well) = frames_of(&large_block);
        assert!(!is_well);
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
        // Closed before it got everything, whatever it says.
        let stored = vec![9; 100_000];
        let stream_of_one_piece = frame_of(10, &[(0, 100_000, &stored)]);
        let (unpacked, end) = by(
            script("exec <&-; head -c 1000 /dev/zero | tr '\\0' '\\11'"),
            &stream_of_one_piece,
        );
        assert_eq!((unpacked.len(), end), (stored.len(), Ok(())));
        // Other data than the archive's is never mixed with it.
        let (_, end) = by(script("head -c 2500000 /dev/zero; exit 1"), &stream);
        assert_eq!(end, Err(io::ErrorKind::InvalidData));
    }

    /// Cancel ends a read at once although the program hangs, and the
    /// program is gone with it.
    ///
    /// parity: ARC-011
    #[test]
    fn cancelling_stops_a_program_that_hangs() {
        let cancel = Cancellation::new();
        let stream = frame(&data(3_000_000, 6));
        let mut unpacked = unpacked_by(script("exec sleep 30"), source_of(&stream), &cancel);
        let Decoder::Program(program) = &unpacked.decoder else {
            panic!("the program starts");
        };
        let process = format!("/proc/{}", program.running.child.id());
        assert!(Path::new(&process).exists());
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
        let mut unpacked = unpacked_by(command, source.clone(), &Cancellation::new());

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

    /// The program unpacks what is compressed. Data stored as it is, or one
    /// byte repeated, passes the app's decoder faster, and a mixed archive
    /// goes by what takes longer.
    ///
    /// parity: ARC-024
    #[test]
    fn the_kinds_of_the_blocks_choose_the_decoder() {
        let compressed = frame(&data(3_000_000, 9));
        let stored = stored_frame();
        let repeated = frame_of(10, &[(REPEATED, MAX_BLOCK, &[0][..]); 100]);
        let suits = |stream: &[u8], time| {
            let length = stream.len() as u64;
            Kinds::of(&source_of(stream), length, time, &Cancellation::new()).suit_the_program()
        };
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
        if zstd_command().is_none() {
            eprintln!("zstd or its sandbox is missing: nothing is checked");
            return;
        }
        let part = data(128 * 1024, 10);
        let packed = frame(&part);
        let count = usize::try_from(WORTH_A_PROGRAM).expect("small") / packed.len() + 1;
        let tar = tar_of(&[("a", b'0', &part.repeat(count))]);
        let (header, rest) = tar.split_at(512);
        let end = frame(&rest[part.len() * count..]);
        let archive = [frame(header), packed.repeat(count), end].concat();
        let length = archive.len() as u64;
        assert!(starts_program(&archive, Some(length)));
        assert!(!starts_program(&archive, Some(WORTH_A_PROGRAM - 1)));
        assert!(!starts_program(&archive, None));
        assert!(!starts_program(&stored_frame().repeat(3), Some(length)));

        let open = || Box::new(Cursor::new(archive.clone()));
        let cancel = Cancellation::new();
        let is_read_by_the_program = (0..20).any(|_| {
            let opened = TarArchive::open_file(open(), TarCompression::Zstd, 10, (0, &mut |_| {}), &cancel);
            let contents = opened.expect("opens").into_contents();
            let before = STARTED.get();
            let mut again = TarArchive::reopen(contents, open(), &cancel);
            let mut start = [0; 512];
            let mut member = again.open_member(0).expect("the member");
            member.read_chunk(&mut start).expect("reads");
            assert_eq!(start, part[..512]);
            STARTED.get() > before
        });
        assert!(is_read_by_the_program);
    }

    /// A program that does nothing while the app waits is given up, before,
    /// in and after its work, and the own decoder goes on. One that waits
    /// for the app is not.
    ///
    /// parity: ARC-024
    #[test]
    fn a_program_that_hangs_is_replaced_by_the_own_decoder() {
        let content = data(3_000_000, 11);
        let stream = [frame(&content[..2_000_000]), frame(&content[2_000_000..])].concat();
        let file = tempfile::NamedTempFile::new().expect("a file");
        std::fs::write(file.path(), &content).expect("the content");
        let path = file.path().display();
        let begin = |command| {
            let mut unpacked = unpacked_by(command, source_of(&stream), &Cancellation::new());
            let Decoder::Program(program) = &mut unpacked.decoder else {
                panic!("the program starts");
            };
            assert_eq!(program.patience, PATIENCE);
            program.patience = Duration::from_secs(1);
            unpacked
        };
        for command in [
            script("exec sleep 60"),
            script(&format!("head -c 1500000 {path}; exec sleep 60")),
            script(&format!("cat {path}; cat > /dev/null; exec sleep 60 > /dev/null")),
        ] {
            let shown = format!("{command:?}");
            let begun = Instant::now();
            let (unpacked, end) = read_all(begin(command));
            assert_eq!(end, Ok(()), "{shown}");
            assert!(unpacked == content, "{shown}");
            assert!(begun.elapsed() < Duration::from_secs(40), "{shown}");
        }

        let mut unpacked = begin(script(&format!("cat {path}; cat > /dev/null")));
        unpacked.read_exact(&mut [0; 512]).expect("unpacks");
        std::thread::sleep(Duration::from_millis(1300));
        unpacked.read_exact(&mut [0; 512]).expect("unpacks");
        assert!(matches!(unpacked.decoder, Decoder::Program(_)));
        // Nor is a slow one that goes on in time, over and over.
        let slow = script(&format!(
            "for part in 0 1 2 3 4 5; do tail -c +$((part * 500000 + 1)) {path} | head -c 500000; sleep 0.3; done; \
             cat > /dev/null"
        ));
        let mut unpacked = begin(slow);
        unpacked.read_exact(&mut vec![0; content.len()]).expect("unpacks");
        assert_eq!(unpacked.read(&mut [0]).expect("ends"), 0);
        assert!(matches!(unpacked.decoder, Decoder::Program(_)));
    }

    /// Holding back a window takes no more memory than the window.
    ///
    /// parity: ARC-005
    #[test]
    fn holding_back_takes_no_more_than_the_window() {
        let Some(command) = real_program() else { return };
        let window = 1 << 23;
        let stream = frame_of(13, &[(REPEATED, MAX_BLOCK, &[1][..]); 200]);
        let mut unpacked = unpacked_by(command, source_of(&stream), &Cancellation::new());
        for _ in 0..40 {
            unpacked.read_exact(&mut vec![0; PIECE]).expect("unpacks");
        }
        let Decoder::Program(program) = &unpacked.decoder else {
            panic!("the program unpacks it");
        };
        assert_eq!(program.frames.window, window);
        assert!(program.held.len() >= window);
        assert!(program.held.capacity() <= window + PIECE);
    }
}
