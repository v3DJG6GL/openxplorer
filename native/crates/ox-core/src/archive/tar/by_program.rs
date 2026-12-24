// SPDX-License-Identifier: AGPL-3.0-only
//! Unpacking a large compressed TAR with one of the system's programs,
//! which is faster than the pure Rust decoder the app links for the
//! format. Data stored as it is may pass that decoder faster than two
//! pipes, so the kinds of the parts decide then ([`Kinds`]).
//!
//! The program runs in the sandbox of `archive::program` and sees nothing
//! but the stream on its standard input. The app's own decoder stays the
//! judge of what is an archive:
//!
//! - The program gets only whole parts of a stream the app's decoder takes
//!   ([`Parts`]). It would also unpack other formats and other parts.
//! - Its output counts as the whole stream only when it got every byte up
//!   to the end of the archive and says that it succeeded.
//! - What it unpacked is given on no earlier than the app's decoder does,
//!   so both ways end alike. Damage after the last member goes unnoticed
//!   by both: the TAR reader does not read to the end of the stream.
//! - However else it ends, as when it cannot start or finds the data
//!   damaged, the app's decoder unpacks the stream from its start and goes
//!   on where the program stopped, with its own verdict ([`Unpacked`]).
//!
//! Without the program or its sandbox, and for a small archive, which is
//! unpacked before a program has started, that decoder does it all.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::mem;
use std::process::{ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};

use super::SharedStream;
use crate::archive::program::Running;
use crate::transfer::Cancellation;

/// How much of the archive is made ready for the program at a time, and
/// how much of what it unpacked is read at a time.
const PIECE: usize = 128 * 1024;
/// How often a cancellation is looked for while the program works.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// How long the program may take and give nothing while the app waits for
/// it. It needs far less than a second for a block, even on a busy
/// computer.
const PATIENCE: Duration = Duration::from_secs(30);

/// A compressed format that a program unpacks.
pub(super) struct Format {
    /// The smallest archive the program is started for.
    pub(super) smallest: u64,
    /// The command that unpacks its standard input to its standard output,
    /// or `None` where it cannot run in its sandbox.
    pub(super) command: fn() -> Option<Command>,
    /// The app's decoder.
    pub(super) own_decoder: fn(SharedStream) -> Box<dyn Read>,
    /// The parts of a stream, from its start.
    pub(super) parts: fn() -> Box<dyn Parts>,
    /// How much copied data takes the program as much longer as it takes
    /// less time for as much compressed data; `None` when it is faster with
    /// any data.
    pub(super) gain: Option<u64>,
}

/// The parts of a compressed stream, found without unpacking them.
pub(super) trait Parts {
    /// Reads the start of the next part from `source`, which then is at
    /// the rest of it; `None` at the end of the archive.
    ///
    /// # Errors
    ///
    /// The source's error, or a part that is nothing for the program,
    /// since the app's decoder refuses it.
    fn next_part(&mut self, source: &mut SharedStream) -> io::Result<Option<Part>>;

    /// How much of what is unpacked the app's decoder holds back, as it
    /// may still fail.
    fn held_back(&self) -> usize {
        0
    }
}

/// A part of a compressed stream, whose start is read.
#[derive(Debug, Default)]
pub(super) struct Part {
    /// What the program gets of its start.
    pub(super) start: Vec<u8>,
    /// How many bytes follow, up to 128 KiB and a few.
    pub(super) length: u32,
    pub(super) kinds: Kinds,
}

/// A decoder of the stream `source` in `format`, at its start; `length` is
/// that of the archive's file, when it is read from one.
pub(super) fn decoder(
    format: &'static Format,
    source: SharedStream,
    length: Option<u64>,
    cancel: &Cancellation,
) -> Box<dyn Read> {
    let length = length.filter(|length| *length >= format.smallest);
    match length.zip(length.and_then(|_| (format.command)())) {
        Some((length, command)) => Box::new(Unpacked {
            format,
            source,
            decoder: Decoder::Undecided(command, length),
            count: 0,
            checksum: crc32fast::Hasher::new(),
            cancel: cancel.clone(),
        }),
        None => (format.own_decoder)(source),
    }
}

/// What a stream unpacks to, by a program while that goes well.
struct Unpacked {
    format: &'static Format,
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
    Own(Box<dyn Read>),
    /// Reading failed. What was unpacked may be lost, so nothing follows.
    Failed,
}

impl Unpacked {
    /// The faster decoder of an archive of `length` bytes: `command`, or
    /// the app's.
    fn faster(&self, command: Command, length: u64) -> io::Result<Decoder> {
        self.source.rewind()?;
        if let Some(gain) = self.format.gain {
            self.source.set_reads_ahead(false);
            let kinds = Kinds::of(self.stream(), length, Kinds::looking_for(length));
            self.source.set_reads_ahead(true);
            self.source.rewind()?;
            if !kinds.suit_the_program(gain) {
                return Ok(self.own_decoder());
            }
        }
        Ok(self.by(command))
    }

    /// `command` at the start of the stream, or the app's decoder when it
    /// does not start.
    fn by(&self, command: Command) -> Decoder {
        Program::start(command, self.stream()).map_or_else(|_| self.own_decoder(), Decoder::Program)
    }

    /// The app's decoder, which reads on where the archive is.
    fn own_decoder(&self) -> Decoder {
        Decoder::Own((self.format.own_decoder)(self.source.clone()))
    }

    /// The parts of the stream, which is at its start.
    fn stream(&self) -> Stream {
        Stream {
            source: self.source.clone(),
            parts: (self.format.parts)(),
            reach: Reach::Reading,
            cancel: self.cancel.clone(),
        }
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
            "the program stopped after {} bytes, the app goes on: {error}",
            self.count
        );
        self.decoder = self.own_decoder_from_here()?;
        self.decoder.read(buffer)
    }
}

/// How much of an archive is in parts of each kind, in bytes, as their
/// starts state it.
#[derive(Debug, Default)]
pub(super) struct Kinds {
    /// What compressed parts are packed to, which takes time to unpack.
    pub(super) compressed: u64,
    /// What stored parts and repeated bytes unpack to, which is copied.
    pub(super) copied: u64,
}

impl Kinds {
    /// How long looking through an archive of `length` bytes may take:
    /// about a quarter of the time the app's decoder needs to copy it. In
    /// that time all parts are seen, unless the disk or share is slow.
    fn looking_for(length: u64) -> Duration {
        Duration::from_millis(20) + Duration::from_micros(length / 10_000)
    }

    /// Looks through the parts of `stream`, `length` bytes long, for a
    /// time, or until one cannot be read, which its decoder will say.
    fn of(mut stream: Stream, length: u64, time: Duration) -> Self {
        let begun = Instant::now();
        let mut kinds = Self::default();
        while stream.source.position() < length && begun.elapsed() < time {
            let Ok(Some(part)) = stream.next_part() else { break };
            kinds.compressed += part.kinds.compressed;
            kinds.copied += part.kinds.copied;
            if stream.source.pass_over(part.length.into()).is_err() {
                break;
            }
        }
        kinds
    }

    /// Whether the program is the faster way.
    fn suit_the_program(&self, gain: u64) -> bool {
        self.compressed * gain > self.copied
    }
}

/// The running program and what it still has to get.
struct Program {
    running: Running,
    /// Its standard input, until it got everything.
    stdin: Option<ChildStdin>,
    stream: Stream,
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
    fn start(mut command: Command, stream: Stream) -> io::Result<Self> {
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
            cancel: stream.cancel.clone(),
            stream,
            piece: Vec::new(),
            written: 0,
            held: VecDeque::new(),
            has_ended: false,
            patience: PATIENCE,
            idle: Duration::ZERO,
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
        if !got_everything || self.stream.reach != Reach::End {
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
                self.stream.fill(&mut self.piece);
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
        while !self.has_ended && self.held.len() <= self.stream.parts.held_back() {
            piece.resize(PIECE, 0);
            let count = self.unpack(&mut piece)?;
            // Growing step by step would take up to twice the memory.
            let most = self.stream.parts.held_back() + PIECE;
            self.held.reserve_exact(most.saturating_sub(self.held.len()));
            self.held.extend(&piece[..count]);
            self.has_ended = count == 0;
        }
        let kept = if self.has_ended {
            0
        } else {
            self.stream.parts.held_back()
        };
        let count = buffer.len().min(self.held.len() - kept);
        self.held.read(&mut buffer[..count])
    }
}

/// A compressed stream, read part by part, so that the program gets nothing
/// else, and no part that is cut short: it would unpack that, and the app's
/// decoder does not.
struct Stream {
    source: SharedStream,
    parts: Box<dyn Parts>,
    reach: Reach,
    cancel: Cancellation,
}

/// How far a stream is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Reading,
    /// To the end of the archive.
    End,
    /// To a part that is nothing for the program, or cut short.
    Refused,
}

impl Stream {
    fn next_part(&mut self) -> io::Result<Option<Part>> {
        not_cancelled(&self.cancel)?;
        self.parts.next_part(&mut self.source)
    }

    /// Adds the next parts to `piece`, [`PIECE`] and up to one more; none
    /// at the end or after a part that is refused.
    fn fill(&mut self, piece: &mut Vec<u8>) {
        while piece.len() < PIECE && self.reach == Reach::Reading {
            match self.next_part() {
                Ok(Some(part)) => self.copy(&part, piece),
                Ok(None) => self.reach = Reach::End,
                Err(_) => self.reach = Reach::Refused,
            }
        }
    }

    /// Adds `part` to `piece`, or nothing when the stream ends before.
    fn copy(&mut self, part: &Part, piece: &mut Vec<u8>) {
        let before = piece.len();
        piece.extend_from_slice(&part.start);
        let copied = (&mut self.source).take(part.length.into()).read_to_end(piece);
        if !matches!(copied, Ok(copied) if copied == part.length as usize) {
            piece.truncate(before);
            self.reach = Reach::Refused;
        }
    }
}

/// An error once `cancel` is cancelled, which the callers of a reader
/// report as [`ArchiveError::Cancelled`](crate::archive::ArchiveError).
fn not_cancelled(cancel: &Cancellation) -> io::Result<()> {
    cancel.check().map_err(io::Error::other)
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::io::Cursor;
    use std::path::Path;

    use super::super::zstd_program::tests::{frame, frame_of, REPEATED_BLOCK};
    use super::super::{xz_program, zstd_program, TarArchive, TarCompression};
    use super::*;
    use crate::archive::program::system_program;

    const ZSTD: &Format = &zstd_program::FORMAT;

    thread_local! {
        /// How many programs were started.
        pub(super) static STARTED: Cell<u32> = const { Cell::new(0) };
    }

    pub(in crate::archive::tar) fn source_of(stream: &[u8]) -> SharedStream {
        SharedStream::new(Box::new(Cursor::new(stream.to_vec())), true)
    }

    /// `length` bytes that compress a little, different for each `seed`.
    pub(in crate::archive::tar) fn data(length: usize, mut seed: u32) -> Vec<u8> {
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

    /// The program `name` of `format` in its sandbox, or with `arguments`
    /// where there is no sandbox; `None`, saying so, when it is not
    /// installed.
    pub(in crate::archive::tar) fn real_program(
        format: &Format,
        name: &str,
        arguments: &[&str],
    ) -> Option<Command> {
        let program = system_program(name);
        if program.is_none() {
            eprintln!("{name} is not installed: nothing is unpacked with it");
        }
        (format.command)().or_else(|| {
            let mut command = Command::new(program?);
            command.args(arguments);
            Some(command)
        })
    }

    fn real_zstd() -> Option<Command> {
        real_program(ZSTD, "zstd", &["-d", "-c", "-q", "-q"])
    }

    /// A program that is no decoder: a shell `script`.
    fn script(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    /// Everything `reader` gives in blocks of a TAR, and how it ends. What
    /// is left of a block before an error is no block.
    fn read_all(mut reader: impl Read) -> (Vec<u8>, Result<(), String>) {
        let mut unpacked = Vec::new();
        loop {
            let mut block = Vec::new();
            match (&mut reader).take(512).read_to_end(&mut block) {
                Ok(0) => return (unpacked, Ok(())),
                Ok(_) => unpacked.append(&mut block),
                Err(error) => return (unpacked, Err(format!("{:?}: {error}", error.kind()))),
            }
        }
    }

    /// The stream `source`, unpacked by `command` whatever it holds.
    fn unpacked_by(
        format: &'static Format,
        command: Command,
        source: SharedStream,
        cancel: &Cancellation,
    ) -> Unpacked {
        let mut unpacked = Unpacked {
            format,
            source,
            decoder: Decoder::Failed,
            count: 0,
            checksum: crc32fast::Hasher::new(),
            cancel: cancel.clone(),
        };
        unpacked.decoder = unpacked.by(command);
        unpacked
    }

    fn by(command: Command, stream: &[u8]) -> (Vec<u8>, Result<(), String>) {
        read_all(unpacked_by(
            ZSTD,
            command,
            source_of(stream),
            &Cancellation::new(),
        ))
    }

    /// Checks that `stream` unpacks to the same bytes and ends the same way
    /// with `command` as with the app's decoder. Returns whether it is whole
    /// and whether the program unpacked all of it.
    pub(in crate::archive::tar) fn agree(
        format: &'static Format,
        command: Command,
        stream: &[u8],
        name: &str,
    ) -> (bool, bool) {
        let mut program = unpacked_by(format, command, source_of(stream), &Cancellation::new());
        let (unpacked, end) = read_all(&mut program);
        let (expected, expected_end) = read_all((format.own_decoder)(source_of(stream)));
        assert_eq!(end, expected_end, "{name}");
        assert!(unpacked == expected, "{name}");
        (end.is_ok(), matches!(program.decoder, Decoder::Program(_)))
    }

    fn stream_of(format: &'static Format, stream: &[u8]) -> Stream {
        let source = source_of(stream);
        let cancel = Cancellation::new();
        unpacked_by(format, Command::new("/nonexistent/program"), source, &cancel).stream()
    }

    /// The whole stream as the program gets it, and whether that is all.
    pub(in crate::archive::tar) fn parts_of(format: &'static Format, stream: &[u8]) -> (Vec<u8>, bool) {
        let mut stream = stream_of(format, stream);
        let mut all = Vec::new();
        while stream.reach == Reach::Reading {
            let mut piece = Vec::new();
            stream.fill(&mut piece);
            all.append(&mut piece);
        }
        (all, stream.reach == Reach::End)
    }

    /// Whether what is seen of `stream` in `time` suits the program.
    pub(in crate::archive::tar) fn suits(format: &'static Format, stream: &[u8], time: Duration) -> bool {
        let length = stream.len() as u64;
        let stream = stream_of(format, stream);
        stream.source.set_reads_ahead(false);
        let gain = format.gain.expect("the kinds decide");
        Kinds::of(stream, length, time).suit_the_program(gain)
    }

    /// Whether [`decoder`] starts the program for `stream`, said to be
    /// `length` bytes long. Tried again, as looking through it ends early
    /// on a busy computer.
    pub(in crate::archive::tar) fn starts_program(
        format: &'static Format,
        stream: &[u8],
        length: Option<u64>,
    ) -> bool {
        (0..20).any(|_| {
            let before = STARTED.get();
            let mut reader = decoder(format, source_of(stream), length, &Cancellation::new());
            reader.read_exact(&mut [0]).expect("unpacks");
            STARTED.get() > before
        })
    }

    /// Whether the program unpacks `archive`, with a member `a` that starts
    /// with `start`, when it is opened again.
    pub(in crate::archive::tar) fn is_reread_by_the_program(
        compression: TarCompression,
        archive: &[u8],
        start: &[u8; 512],
    ) -> bool {
        let open = || Box::new(Cursor::new(archive.to_vec()));
        let cancel = Cancellation::new();
        (0..20).any(|_| {
            let opened = TarArchive::open_file(open(), compression, 10, (0, &mut |_| {}), &cancel);
            let contents = opened.expect("opens").into_contents();
            let before = STARTED.get();
            let mut again = TarArchive::reopen(contents, open(), &cancel);
            let mut read = [0; 512];
            let mut member = again.open_member(0).expect("the member");
            member.read_chunk(&mut read).expect("reads");
            assert_eq!(&read, start);
            STARTED.get() > before
        })
    }

    /// The command line of `format`'s program, or `None`, saying so, where
    /// it cannot run.
    pub(in crate::archive::tar) fn words_of(format: &Format) -> Option<Vec<String>> {
        let Some(command) = (format.command)() else {
            eprintln!("the program or its sandbox is missing: nothing is checked");
            return None;
        };
        let words = std::iter::once(command.get_program()).chain(command.get_args());
        Some(words.map(|word| word.to_string_lossy().into_owned()).collect())
    }

    /// Whether `format`'s program takes `stream` as it is, unchecked.
    pub(in crate::archive::tar) fn takes(format: &Format, stream: &[u8]) -> bool {
        let mut child = (format.command)()
            .expect("the program")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("starts");
        // It may end before it has read everything.
        let _ = child.stdin.take().expect("its input").write_all(stream);
        child.wait().expect("ends").success()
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
        assert!(end.is_err_and(|error| error.starts_with("InvalidData")));
    }

    /// Cancel ends a read at once although the program hangs, and the
    /// program is gone with it.
    ///
    /// parity: ARC-011
    #[test]
    fn cancelling_stops_a_program_that_hangs() {
        let cancel = Cancellation::new();
        let stream = frame(&data(3_000_000, 6));
        let mut unpacked = unpacked_by(ZSTD, script("exec sleep 30"), source_of(&stream), &cancel);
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
    /// it is unpacked, apart from the blocks that several threads unpack.
    ///
    /// parity: ARC-011
    #[test]
    fn the_archive_is_read_no_further_than_it_is_unpacked() {
        let content = data(40_000_000, 8);
        let xz = xz_program::tests::packed(&content, None);
        for (format, command, stream) in [
            (ZSTD, real_zstd(), frame(&content)),
            (&xz_program::FORMAT, xz_program::tests::real_xz(), xz),
        ] {
            let Some(command) = command else { continue };
            let source = source_of(&stream);
            let mut unpacked = unpacked_by(format, command, source.clone(), &Cancellation::new());

            unpacked.read_exact(&mut [0; 1000]).expect("unpacks");
            std::thread::sleep(Duration::from_millis(300));
            unpacked.read_exact(&mut [0; 1000]).expect("unpacks");

            assert!(matches!(unpacked.decoder, Decoder::Program(_)));
            let read = source.position();
            assert!(read * 4 < stream.len() as u64, "{read} of {}", stream.len());
        }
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
            let mut unpacked = unpacked_by(ZSTD, command, source_of(&stream), &Cancellation::new());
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
        let Some(command) = real_zstd() else { return };
        let window = 1 << 23;
        let stream = frame_of(13, &[REPEATED_BLOCK; 200]);
        let mut unpacked = unpacked_by(ZSTD, command, source_of(&stream), &Cancellation::new());
        for _ in 0..40 {
            unpacked.read_exact(&mut vec![0; PIECE]).expect("unpacks");
        }
        let Decoder::Program(program) = &unpacked.decoder else {
            panic!("the program unpacks it");
        };
        assert_eq!(program.stream.parts.held_back(), window);
        assert!(program.held.len() >= window);
        assert!(program.held.capacity() <= window + PIECE);
    }
}
