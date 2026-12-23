// SPDX-License-Identifier: AGPL-3.0-only
//! TAR archives, plain or compressed with gzip, bzip2, XZ or Zstandard
//! (ARC-022, ARC-024), read into the same member records as a ZIP so that
//! browsing, previewing and extracting apply exactly the ZIP rules: unsafe
//! names, links, special files and the size limits are refused the same
//! way.
//!
//! A TAR has no directory, so opening one reads every header once, which
//! decompresses the whole archive. Reading a member then decompresses up
//! to it; going back starts again from the beginning. Extraction reads
//! every member, so an archive that fits in memory unpacked is kept there
//! as its headers are read; a larger one is decompressed once more. A
//! plain TAR's data is passed over by seeking.
//!
//! What the headers say ([`TarContents`]) can outlive the reading, for an
//! extraction to go on from a check of the same file. Whenever a file is
//! read once more, each member's header blocks must be the bytes they were
//! ([`TarArchive::open_member`]), so data never belongs to another member
//! than the one that was checked.

mod by_program;
mod header;
mod xz_program;
mod zstd;
mod zstd_program;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use super::source::ArchiveStream;
use super::zip::{CompressionMethod, DosDateTime, ZipMember};
use super::ArchiveError;
use crate::transfer::Cancellation;
pub(crate) use header::TarOwner;
use header::{is_end, parse, pax_records, HeaderKind, PaxRecords, BLOCK};

/// The most bytes of a GNU long name or pax record set.
const MAX_METADATA_BYTES: u64 = 1024 * 1024;
/// ARC-005: the most bytes of member names kept, as many as the largest
/// ZIP directory the viewer reads holds. A compressed TAR of long names
/// is tiny, but every name is kept while it is browsed.
const MAX_NAME_BYTES: usize = 32 * 1024 * 1024;
/// The Unix file type bits of a regular file and a folder, as a ZIP
/// records them.
const REGULAR_FILE: u32 = 0o100_000;
const DIRECTORY: u32 = 0o040_000;
const SYMBOLIC_LINK: u32 = 0o120_000;
/// The type bits a device or FIFO is recorded with: a FIFO's.
const SPECIAL_FILE: u32 = 0o010_000;
/// The type bits of a member of a type the reader does not take: all of
/// them, which no file type has, so extracting refuses it.
const UNKNOWN_TYPE: u32 = 0o170_000;

/// How much of the archive's file is read at once where it is read from
/// one end to the other: a decoder asks for a few bytes at a time.
const SOURCE_BUFFER: usize = 64 * 1024;

/// How the TAR stream is compressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TarCompression {
    None,
    Gzip,
    Bzip2,
    Xz,
    Zstd,
}

impl TarCompression {
    /// The compression the first bytes of a file announce, or `None` when
    /// they are not a TAR this reader knows.
    pub(crate) fn detect(start: &[u8]) -> Option<Self> {
        if start.starts_with(&[0x1f, 0x8b]) {
            Some(Self::Gzip)
        } else if start.starts_with(b"BZh") {
            Some(Self::Bzip2)
        } else if start.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
            Some(Self::Xz)
        } else if start.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
            Some(Self::Zstd)
        } else if start.get(257..262) == Some(b"ustar".as_slice()) {
            Some(Self::None)
        } else {
            None
        }
    }
}

/// The archive's bytes.
struct Source {
    stream: BufReader<Box<dyn ArchiveStream>>,
    /// Whether the buffer is filled. It is not while only the headers of a
    /// plain TAR or of Zstandard blocks are read, which would read far more
    /// than them from a share.
    reads_ahead: bool,
    /// How far it has been read.
    position: u64,
}

/// The archive's bytes, shared by the decoders read from it in turn.
#[derive(Clone)]
struct SharedStream(Rc<RefCell<Source>>);

impl Read for Source {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = if self.reads_ahead {
            self.stream.read(buffer)?
        } else {
            // Nothing is in the buffer yet that this could miss.
            self.stream.get_mut().read(buffer)?
        };
        self.position += count as u64;
        Ok(count)
    }
}

impl Read for SharedStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.borrow_mut().read(buffer)
    }
}

impl SharedStream {
    fn new(stream: Box<dyn ArchiveStream>, reads_ahead: bool) -> Self {
        Self(Rc::new(RefCell::new(Source {
            stream: BufReader::with_capacity(SOURCE_BUFFER, stream),
            reads_ahead,
            position: 0,
        })))
    }

    /// Reads through the buffer from here on, or without it, when there is
    /// nothing in it.
    fn set_reads_ahead(&self, reads_ahead: bool) {
        self.0.borrow_mut().reads_ahead = reads_ahead;
    }

    /// How far the archive has been read.
    fn position(&self) -> u64 {
        self.0.borrow().position
    }

    /// Whether every byte has been read.
    fn is_at_end(&self) -> io::Result<bool> {
        let mut source = self.0.borrow_mut();
        if source.reads_ahead {
            return Ok(source.stream.fill_buf()?.is_empty());
        }
        let count = source.stream.get_mut().read(&mut [0])?;
        source.stream.seek_relative(-i64::from(count == 1))?;
        Ok(count == 0)
    }

    /// Goes back to the first byte.
    fn rewind(&self) -> io::Result<()> {
        let mut source = self.0.borrow_mut();
        source.position = 0;
        source.stream.seek(SeekFrom::Start(0)).map(|_| ())
    }

    /// Passes over `count` bytes without reading them.
    fn pass_over(&self, count: u64) -> io::Result<()> {
        let mut source = self.0.borrow_mut();
        let distance = i64::try_from(count).map_err(|_| io::ErrorKind::InvalidData)?;
        source.stream.seek_relative(distance)?;
        source.position = source.position.saturating_add(count);
        Ok(())
    }
}

/// A Zstandard stream of one frame or more, as `pzstd` writes it or as
/// `.zst` files joined together make it; skippable frames are passed over.
/// A large one may be unpacked by the system's `zstd` instead, which this
/// one takes over from where it does not succeed (`by_program`).
struct ZstdFrames {
    source: SharedStream,
    frame: Option<ruzstd::decoding::StreamingDecoder<ZstdSource, ruzstd::decoding::FrameDecoder>>,
}

/// Replays the checked header so a mutable source cannot substitute an
/// unchecked window descriptor when the decoder initializes.
type ZstdSource = io::Chain<io::Cursor<Vec<u8>>, SharedStream>;

impl Read for ZstdFrames {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};

        loop {
            if let Some(frame) = &mut self.frame {
                let count = frame.read(buffer)?;
                if count > 0 || buffer.is_empty() {
                    return Ok(count);
                }
                self.frame = None;
            }
            if self.source.is_at_end()? {
                return Ok(0);
            }
            // Check before constructing a fresh decoder for every frame:
            // the dependency's first-frame path does not bound its window.
            let header = zstd::checked_header(&mut self.source)?;
            let source = io::Cursor::new(header).chain(self.source.clone());
            match ruzstd::decoding::StreamingDecoder::new(source) {
                Ok(frame) => self.frame = Some(frame),
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                    length,
                    ..
                })) => {
                    self.source.pass_over(u64::from(length))?;
                }
                Err(error) => return Err(io::Error::new(io::ErrorKind::InvalidData, error.to_string())),
            }
        }
    }
}

/// How far a compressed TAR has been read for its headers, or a RAR that
/// a program converts into a TAR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TarRead {
    /// Bytes of the archive's file read, of `length`.
    pub(crate) packed: u64,
    pub(crate) length: u64,
    /// The bytes they unpacked to.
    pub(crate) unpacked: u64,
    /// A program converts the archive, a RAR, which an extraction cannot
    /// take over from a check.
    pub(crate) is_converted: bool,
}

/// The header blocks of a member: its own header and the long names and
/// pax records before it, from the end of the last member's data to the
/// start of its own.
#[derive(Debug, Clone, Copy)]
struct HeaderBlocks {
    /// Where they start in the decompressed stream.
    start: u64,
    digest: blake3::Hash,
}

/// What the headers of a TAR say.
#[derive(Debug)]
pub(crate) struct TarContents {
    compression: TarCompression,
    members: Vec<ZipMember>,
    /// The targets of the members that are symbolic links, by index;
    /// hard links, devices and FIFOs have none and are never extracted.
    link_targets: HashMap<usize, String>,
    /// Where each member's data starts in the decompressed stream.
    data_offsets: Vec<u64>,
    /// The header blocks before it.
    headers: Vec<HeaderBlocks>,
    /// Each member's modification time as its header records it, in
    /// seconds since the Unix epoch, which an edited archive keeps.
    modified_seconds: Vec<u64>,
    /// Some member is a pax sparse file, whose stored data is not the
    /// file itself, so an edited archive could not keep it.
    has_sparse_members: bool,
    /// Who owns each member, which an edited archive keeps.
    owners: Vec<TarOwner>,
    /// The length of the archive's file, when it is read from one
    /// ([`TarArchive::open_file`]).
    file_length: Option<u64>,
}

/// An open TAR archive.
pub(crate) struct TarArchive {
    source: SharedStream,
    contents: TarContents,
    /// The whole decompressed stream up to its end blocks, when it was
    /// kept ([`Self::open_file`]).
    kept: Option<Arc<Vec<u8>>>,
    /// The decompressed stream and how far it has been read.
    reader: Box<dyn Read>,
    position: u64,
    cancel: Cancellation,
}

/// A decoder that keeps what it decodes, up to a limit, so that reading
/// the members after the headers need not decode everything again.
struct Keeping {
    decoder: Box<dyn Read>,
    kept: Rc<RefCell<Option<Vec<u8>>>>,
    limit: usize,
}

impl Read for Keeping {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.decoder.read(buffer)?;
        let mut kept = self.kept.borrow_mut();
        if let Some(bytes) = kept.as_mut() {
            if bytes.len() + count > self.limit {
                *kept = None;
            } else {
                bytes.extend_from_slice(&buffer[..count]);
            }
        }
        Ok(count)
    }
}

/// The stream [`Keeping`] kept, read from its start.
struct KeptStream {
    bytes: Arc<Vec<u8>>,
    position: usize,
}

impl Read for KeptStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = (&self.bytes[self.position..]).read(buffer)?;
        self.position += count;
        Ok(count)
    }
}

impl std::fmt::Debug for TarArchive {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TarArchive")
            .field("compression", &self.contents.compression)
            .field("members", &self.contents.members.len())
            .finish_non_exhaustive()
    }
}

impl TarArchive {
    /// Reads every header of the plain TAR a program writes to `source`,
    /// telling `report` how many bytes of it are read.
    ///
    /// # Errors
    ///
    /// [`ArchiveError::DamagedArchive`] for a stream that is not a TAR,
    /// [`ArchiveError::TooManyMembers`], [`ArchiveError::TarNamesTooLarge`],
    /// [`ArchiveError::DecoderMemoryLimit`],
    /// the source's read error or [`ArchiveError::Cancelled`].
    pub(crate) fn open(
        source: Box<dyn ArchiveStream>,
        max_members: usize,
        report: &mut dyn FnMut(u64),
        cancel: &Cancellation,
    ) -> Result<Self, ArchiveError> {
        let compression = TarCompression::None;
        let mut report = |read: TarRead| report(read.unpacked);
        Self::open_with(source, None, compression, max_members, (0, &mut report), cancel)
    }

    /// [`Self::open`] for an archive in a file, whose data is passed over
    /// by seeking where it is not compressed. The decompressed stream is
    /// kept in memory when it takes at most `limit` bytes, for a caller
    /// that goes on to read every member: reading the headers decompresses
    /// the whole archive, and the members would decompress it once more.
    /// `report` is told how far a compressed archive is read meanwhile.
    ///
    /// # Errors
    ///
    /// As [`Self::open`].
    pub(crate) fn open_file(
        mut source: Box<dyn ArchiveStream>,
        compression: TarCompression,
        max_members: usize,
        keeping: (usize, &mut dyn FnMut(TarRead)),
        cancel: &Cancellation,
    ) -> Result<Self, ArchiveError> {
        let length = source.seek(SeekFrom::End(0))?;
        source.seek(SeekFrom::Start(0))?;
        Self::open_with(source, Some(length), compression, max_members, keeping, cancel)
    }

    /// The archive in the file `source`, whose headers were read before as
    /// `contents`.
    pub(crate) fn reopen(
        contents: TarContents,
        source: Box<dyn ArchiveStream>,
        cancel: &Cancellation,
    ) -> Self {
        let source = SharedStream::new(source, true);
        Self {
            reader: decoder(&source, contents.compression, contents.file_length, cancel),
            source,
            contents,
            kept: None,
            position: 0,
            cancel: cancel.clone(),
        }
    }

    /// What the headers say, for [`Self::reopen`].
    pub(crate) fn into_contents(self) -> TarContents {
        self.contents
    }

    /// [`Self::open`] for a source of `file_length` bytes when it is a
    /// file, keeping up to `limit` decompressed bytes and telling `report`
    /// how far it is read.
    fn open_with(
        source: Box<dyn ArchiveStream>,
        file_length: Option<u64>,
        compression: TarCompression,
        max_members: usize,
        (limit, report): (usize, &mut dyn FnMut(TarRead)),
        cancel: &Cancellation,
    ) -> Result<Self, ArchiveError> {
        // The headers of a plain TAR in a file are read one by one, and the
        // data between them is passed over.
        let passes_over = file_length.is_some() && compression == TarCompression::None;
        let source = SharedStream::new(source, !passes_over);
        let mut reader = decoder(&source, compression, file_length, cancel);
        // A plain TAR is read again from its file.
        let keeps = limit > 0 && compression != TarCompression::None;
        let kept = Rc::new(RefCell::new(keeps.then(Vec::new)));
        if keeps {
            reader = Box::new(Keeping {
                decoder: reader,
                kept: Rc::clone(&kept),
                limit,
            });
        }
        let mut archive = Self {
            source,
            contents: TarContents {
                compression,
                members: Vec::new(),
                link_targets: HashMap::new(),
                data_offsets: Vec::new(),
                headers: Vec::new(),
                modified_seconds: Vec::new(),
                has_sparse_members: false,
                owners: Vec::new(),
                file_length,
            },
            kept: None,
            reader,
            position: 0,
            cancel: cancel.clone(),
        };
        archive.read_headers(max_members, report)?;
        if limit > 0 {
            // Every member is read next.
            archive.source.set_reads_ahead(true);
        }
        // ARC-017: a plain TAR's members cost what they hold.
        if let Some(length) = file_length.filter(|_| compression != TarCompression::None) {
            archive.share_packed_size(length);
        }
        if let Some(bytes) = kept.borrow_mut().take() {
            archive.kept = Some(Arc::new(bytes));
            archive.restart()?;
        }
        Ok(archive)
    }

    /// Every member, in archive order.
    pub(crate) fn members(&self) -> &[ZipMember] {
        &self.contents.members
    }

    /// The targets of the symbolic links among the members, by index.
    pub(crate) fn link_targets(&self) -> &HashMap<usize, String> {
        &self.contents.link_targets
    }

    /// Who owns the member at `index`.
    pub(crate) fn owner(&self, index: usize) -> Option<&TarOwner> {
        self.contents.owners.get(index)
    }

    /// Whether some member is a pax sparse file.
    pub(crate) fn has_sparse_members(&self) -> bool {
        self.contents.has_sparse_members
    }

    /// How the archive is compressed.
    pub(crate) fn compression(&self) -> TarCompression {
        self.contents.compression
    }

    /// The modification time the header of the member at `index` records,
    /// in seconds since the Unix epoch, without the MS-DOS rounding of
    /// [`ZipMember::modified`].
    pub(crate) fn modified_seconds(&self, index: usize) -> u64 {
        self.contents.modified_seconds.get(index).copied().unwrap_or(0)
    }

    /// Starts reading the data of the member at `index`. A file is read
    /// again for it, so its header blocks must still be the ones that were
    /// checked: its data then belongs to the member with that name and
    /// size.
    ///
    /// # Errors
    ///
    /// A damaged stream, [`ArchiveError::Changed`], the source's read
    /// error or [`ArchiveError::Cancelled`].
    pub(crate) fn open_member(&mut self, index: usize) -> Result<TarMemberReader<'_>, ArchiveError> {
        let start = self.contents.data_offsets[index];
        let is_read_again = self.contents.file_length.is_some() && self.kept.is_none();
        let header = is_read_again.then(|| self.contents.headers[index]);
        let from = header.map_or(start, |header| header.start);
        if from < self.position {
            self.restart()?;
        }
        self.skip(from - self.position, &mut |_| {})?;
        if let Some(header) = header {
            let mut hasher = blake3::Hasher::new();
            self.read_over(start - from, |blocks| {
                hasher.update(blocks);
            })?;
            if hasher.finalize() != header.digest {
                return Err(ArchiveError::Changed);
            }
        }
        let remaining = self.contents.members[index].size;
        Ok(TarMemberReader {
            archive: self,
            remaining,
        })
    }

    /// The kept stream and where in it the data of the member at `index`
    /// is, when the stream was kept ([`Self::open_file`]).
    pub(crate) fn kept_data(&self, index: usize) -> Option<(Arc<Vec<u8>>, Range<usize>)> {
        let bytes = self.kept.as_ref()?;
        let start = usize::try_from(*self.contents.data_offsets.get(index)?).ok()?;
        let end = start.checked_add(usize::try_from(self.contents.members.get(index)?.size).ok()?)?;
        (end <= bytes.len()).then(|| (Arc::clone(bytes), start..end))
    }

    /// Reads the stream again from its first byte.
    fn restart(&mut self) -> Result<(), ArchiveError> {
        if let Some(bytes) = &self.kept {
            self.reader = Box::new(KeptStream {
                bytes: Arc::clone(bytes),
                position: 0,
            });
            self.position = 0;
            return Ok(());
        }
        self.source.rewind()?;
        let TarContents {
            compression,
            file_length,
            ..
        } = self.contents;
        self.reader = decoder(&self.source, compression, file_length, &self.cancel);
        self.position = 0;
        Ok(())
    }

    /// ARC-017: gives each file its share of `packed` bytes, the size of
    /// the archive the TAR stream was unpacked from, as its compressed
    /// size: a compressed TAR's, or a RAR's that a program converted into
    /// this TAR. A TAR is compressed as one stream, so this is what a
    /// member costs to store, and the ratio limits then refuse a TAR that
    /// unpacks to far more than it takes, as they refuse such a ZIP member.
    pub(crate) fn share_packed_size(&mut self, packed: u64) {
        let unpacked = self.position.max(1);
        for member in &mut self.contents.members {
            let share = (u128::from(member.size) * u128::from(packed)).div_ceil(u128::from(unpacked));
            member.compressed_size = u64::try_from(share).unwrap_or(u64::MAX);
        }
    }

    /// Reads the stream after the end blocks to its end, so that a source
    /// that says only at its end whether it was whole (a program
    /// converting another archive into this TAR) has said so.
    ///
    /// # Errors
    ///
    /// The source's error at its end, or [`ArchiveError::Cancelled`].
    pub(crate) fn read_to_end(&mut self) -> Result<(), ArchiveError> {
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            self.cancel.check()?;
            let read = self
                .reader
                .read(&mut buffer)
                .map_err(|error| damaged(error, &self.cancel))?;
            if read == 0 {
                return Ok(());
            }
            self.position += read as u64;
        }
    }

    /// The cancellation the archive was opened with.
    pub(crate) fn cancellation(&self) -> &Cancellation {
        &self.cancel
    }

    /// Reads every header, recording the members and where their data is.
    fn read_headers(
        &mut self,
        max_members: usize,
        report: &mut dyn FnMut(TarRead),
    ) -> Result<(), ArchiveError> {
        let mut long_name: Option<String> = None;
        let mut long_link: Option<String> = None;
        let mut pax_size: Option<u64> = None;
        let mut pax_owner: Option<PaxRecords> = None;
        let mut name_bytes = 0usize;
        // The header blocks of the member to come.
        let mut blocks = blake3::Hasher::new();
        let mut start = self.position;
        loop {
            self.cancel.check()?;
            let mut block = [0u8; BLOCK];
            // A stream that ends before the end block was cut short, and
            // members after the cut would be silently missing.
            if !self.read_block(&mut block)? {
                return Err(ArchiveError::DamagedArchive);
            }
            if is_end(&block) {
                break;
            }
            blocks.update(&block);
            let header = parse(&block).map_err(|_| ArchiveError::DamagedArchive)?;
            let metadata_blocks = padded(header.size)?;
            match header.kind {
                HeaderKind::LongName | HeaderKind::Pax => {
                    let data = self.read_data(metadata_blocks, header.size, &mut blocks)?;
                    if header.kind == HeaderKind::LongName {
                        long_name = Some(header::text(&data));
                    } else {
                        let records = pax_records(&data);
                        long_name = records.path.clone().or(long_name);
                        long_link = records.link.clone().or(long_link);
                        pax_size = records.size;
                        self.contents.has_sparse_members |= records.is_sparse;
                        pax_owner = Some(records);
                    }
                    continue;
                }
                HeaderKind::LongLink => {
                    let data = self.read_data(metadata_blocks, header.size, &mut blocks)?;
                    long_link = Some(header::text(&data));
                    continue;
                }
                // Between the records of a member it is one of its header
                // blocks.
                HeaderKind::GlobalPax if self.position - BLOCK as u64 > start => {
                    self.read_data(metadata_blocks, header.size, &mut blocks)?;
                    continue;
                }
                // Neither belongs to a member: a volume label names the
                // archive, and the long name or pax records before it are
                // its own. Their data is passed over, however much it says
                // it is, and the next member's header blocks start after it.
                HeaderKind::GlobalPax | HeaderKind::VolumeLabel => {
                    long_name = None;
                    long_link = None;
                    pax_size = None;
                    pax_owner = None;
                    self.skip(metadata_blocks, report)?;
                    blocks.reset();
                    start = self.position;
                    continue;
                }
                HeaderKind::File
                | HeaderKind::Folder
                | HeaderKind::SymbolicLink
                | HeaderKind::HardLink
                | HeaderKind::Special
                | HeaderKind::Unsupported => {}
            }
            let size = pax_size.take().unwrap_or(header.size);
            let owner = match pax_owner.take() {
                Some(records) => records.owning(header.owner.clone()),
                None => header.owner.clone(),
            };
            let name = long_name.take().unwrap_or(header.name);
            let link = long_link.take().unwrap_or(header.link);
            if let Some(member) = member(&name, header.kind, header.mode, size, header.modified) {
                if self.contents.members.len() >= max_members {
                    return Err(ArchiveError::TooManyMembers);
                }
                // ARC-005: link targets are kept too, so they count with
                // the names.
                let kept_link = (header.kind == HeaderKind::SymbolicLink).then_some(link);
                let link_bytes = kept_link.as_ref().map_or(0, String::len);
                name_bytes = name_bytes
                    .saturating_add(member.name.len())
                    .saturating_add(link_bytes)
                    .saturating_add(owner.uname.len() + owner.gname.len());
                if name_bytes > MAX_NAME_BYTES {
                    return Err(ArchiveError::TarNamesTooLarge);
                }
                if let Some(target) = kept_link {
                    let index = self.contents.members.len();
                    self.contents.link_targets.insert(index, target);
                }
                self.contents.members.push(member);
                self.contents.data_offsets.push(self.position);
                let digest = blocks.finalize();
                self.contents.headers.push(HeaderBlocks { start, digest });
                self.contents.modified_seconds.push(header.modified);
                self.contents.owners.push(owner);
            }
            self.skip(padded(size)?, report)?;
            blocks.reset();
            start = self.position;
        }
        Ok(())
    }

    /// Reads one block; false at the end of the stream.
    fn read_block(&mut self, block: &mut [u8; BLOCK]) -> Result<bool, ArchiveError> {
        let mut filled = 0;
        while filled < BLOCK {
            let count = self
                .reader
                .read(&mut block[filled..])
                .map_err(|error| damaged(error, &self.cancel))?;
            if count == 0 {
                return if filled == 0 {
                    Ok(false)
                } else {
                    Err(ArchiveError::DamagedArchive)
                };
            }
            filled += count;
        }
        self.position += BLOCK as u64;
        Ok(true)
    }

    /// Reads `padded` bytes of metadata, which are among the header
    /// `blocks`, and keeps the first `size`; more than
    /// [`MAX_METADATA_BYTES`] are damaged.
    fn read_data(
        &mut self,
        padded: u64,
        size: u64,
        blocks: &mut blake3::Hasher,
    ) -> Result<Vec<u8>, ArchiveError> {
        if size > MAX_METADATA_BYTES {
            return Err(ArchiveError::DamagedArchive);
        }
        let mut data = vec![0u8; usize::try_from(padded).map_err(|_| ArchiveError::DamagedArchive)?];
        self.reader
            .read_exact(&mut data)
            .map_err(|error| damaged(error, &self.cancel))?;
        self.position += padded;
        blocks.update(&data);
        data.truncate(usize::try_from(size).unwrap_or(data.len()));
        Ok(data)
    }

    /// Skips `count` bytes of the decompressed stream, telling `report`
    /// how far it is read where they are not passed over.
    fn skip(&mut self, count: u64, report: &mut dyn FnMut(TarRead)) -> Result<(), ArchiveError> {
        if count == 0 {
            return Ok(());
        }
        let file_length = self.contents.file_length;
        let plain_file = file_length.filter(|_| self.contents.compression == TarCompression::None);
        if let Some(length) = plain_file {
            self.cancel.check()?;
            let end = self.position.checked_add(count);
            // An archive that ends inside the data was cut short.
            let end = end
                .filter(|end| *end <= length)
                .ok_or(ArchiveError::DamagedArchive)?;
            self.source.pass_over(count)?;
            self.position = end;
            return Ok(());
        }
        let (source, start) = (self.source.clone(), self.position);
        let mut passed = 0;
        self.read_over(count, |bytes| {
            passed += bytes.len() as u64;
            report(TarRead {
                packed: source.position(),
                // Of a stream without a known length, all that was read.
                length: file_length.unwrap_or_else(|| source.position()),
                unpacked: start + passed,
                is_converted: false,
            });
        })
    }

    /// Reads `count` bytes of the decompressed stream, showing them to
    /// `see` one piece after the other.
    fn read_over(&mut self, count: u64, mut see: impl FnMut(&[u8])) -> Result<(), ArchiveError> {
        let mut left = count;
        // Little is passed over between two members.
        let wanted = usize::try_from(count).map_or(64 * 1024, |count| count.min(64 * 1024));
        let mut buffer = vec![0u8; wanted];
        while left > 0 {
            self.cancel.check()?;
            let wanted = usize::try_from(left.min(buffer.len() as u64)).unwrap_or(buffer.len());
            let read = self
                .reader
                .read(&mut buffer[..wanted])
                .map_err(|error| damaged(error, &self.cancel))?;
            if read == 0 {
                return Err(ArchiveError::DamagedArchive);
            }
            left -= read as u64;
            self.position += read as u64;
            see(&buffer[..read]);
        }
        Ok(())
    }
}

/// Reads one member's data.
pub(crate) struct TarMemberReader<'a> {
    archive: &'a mut TarArchive,
    remaining: u64,
}

impl TarMemberReader<'_> {
    /// Reads the next bytes of the member into `buffer`, which they fill
    /// up to the member's end; 0 at its end. The decoders return pieces of
    /// any length, and writing those, which begin and end inside a page,
    /// took twice as long on Btrfs.
    ///
    /// # Errors
    ///
    /// A stream that ends inside the member, or the source's read error.
    pub(crate) fn read_chunk(&mut self, buffer: &mut [u8]) -> Result<usize, ArchiveError> {
        let wanted = usize::try_from(self.remaining).map_or(buffer.len(), |left| left.min(buffer.len()));
        let mut filled = 0;
        while filled < wanted {
            self.archive.cancel.check()?;
            let piece = &mut buffer[filled..wanted];
            let count = self.archive.reader.read(piece);
            let count = count.map_err(|error| damaged(error, &self.archive.cancel))?;
            if count == 0 {
                return Err(ArchiveError::TruncatedMember);
            }
            filled += count;
            self.remaining -= count as u64;
            self.archive.position += count as u64;
        }
        Ok(filled)
    }
}

/// A decoder over the archive from its current position, which is its
/// start; `length` is that of the archive's file, when it is read from one.
fn decoder(
    source: &SharedStream,
    compression: TarCompression,
    length: Option<u64>,
    cancel: &Cancellation,
) -> Box<dyn Read> {
    let source = source.clone();
    match compression {
        TarCompression::None => Box::new(source),
        TarCompression::Gzip => Box::new(flate2::read::MultiGzDecoder::new(source)),
        TarCompression::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(source)),
        TarCompression::Xz => by_program::decoder(&xz_program::FORMAT, source, length, cancel),
        TarCompression::Zstd => by_program::decoder(&zstd_program::FORMAT, source, length, cancel),
    }
}

/// The member record of a TAR entry, or `None` for the archive's root
/// (`./`). A leading `./` is dropped, as `tar` writes it for `tar -C dir .`.
fn member(name: &str, kind: HeaderKind, mode: u32, size: u64, modified: u64) -> Option<ZipMember> {
    let mut name = name;
    while let Some(rest) = name.strip_prefix("./") {
        name = rest;
    }
    if name.is_empty() || name == "." {
        return None;
    }
    let (name, type_bits, size) = match kind {
        HeaderKind::Folder => {
            let folder = if name.ends_with('/') {
                name.to_owned()
            } else {
                format!("{name}/")
            };
            (folder, DIRECTORY, 0)
        }
        HeaderKind::File => (name.to_owned(), REGULAR_FILE, size),
        // A hard link is a link without a target to keep: left out.
        HeaderKind::SymbolicLink | HeaderKind::HardLink => (name.to_owned(), SYMBOLIC_LINK, 0),
        HeaderKind::Special => (name.to_owned(), SPECIAL_FILE, 0),
        _ => (name.to_owned(), UNKNOWN_TYPE, 0),
    };
    Some(ZipMember {
        original_name: name.clone(),
        name,
        flags: 0,
        method: CompressionMethod::Stored,
        crc32: 0,
        compressed_size: size,
        size,
        header_offset: 0,
        data_limit: 0,
        external_attributes: (type_bits | mode) << 16,
        version_made_by: 0,
        // A time of 0 is a time stripped from the archive, not a date it
        // recorded: no Date modified, rather than the 1980 the MS-DOS
        // form would clamp it to.
        modified: if modified == 0 {
            DosDateTime::UNKNOWN
        } else {
            DosDateTime::from_unix_seconds(modified)
        },
    })
}

/// `size` rounded up to whole blocks; a size no stream can hold is
/// damaged.
fn padded(size: u64) -> Result<u64, ArchiveError> {
    size.div_ceil(BLOCK as u64)
        .checked_mul(BLOCK as u64)
        .ok_or(ArchiveError::DamagedArchive)
}

/// Distinguishes damaged data from a decoder's memory limit; once `cancel`
/// is cancelled, that is what went wrong.
fn damaged(error: io::Error, cancel: &Cancellation) -> ArchiveError {
    let error = match error.kind() {
        io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => ArchiveError::DamagedArchive,
        io::ErrorKind::OutOfMemory => ArchiveError::DecoderMemoryLimit,
        _ => error.into(),
    };
    error.unless_cancelled(cancel)
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;
    use std::io::{Cursor, Write};

    use super::header::ustar;
    use super::*;

    /// An archive whose reading is cancelled, and then fails, once it was
    /// read `reads_left` times.
    struct Cancelling {
        archive: Cursor<Vec<u8>>,
        reads_left: usize,
        cancel: Cancellation,
    }

    impl Read for Cancelling {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.reads_left == 0 {
                self.cancel.cancel();
                return Err(io::Error::other("the call was given up"));
            }
            self.reads_left -= 1;
            self.archive.read(buffer)
        }
    }

    impl Seek for Cancelling {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.archive.seek(position)
        }
    }

    /// Whatever is read when the user cancels, a header, a long name, a
    /// file's data or the rest of the stream, the error is that and not the
    /// one of the read it ended.
    ///
    /// parity: ARC-011
    #[test]
    fn cancelling_any_read_is_no_other_error() {
        let long_name = [b'n'; 600];
        let archive = tar_of(&[
            ("long", b'L', &long_name),
            ("short", b'0', &[7; 3000]),
            ("b", b'0', b"b"),
        ]);
        // As a file, and as the output of a program, read to its end.
        for is_file in [true, false] {
            let mut cancelled = 0;
            for reads_left in 0.. {
                let cancel = Cancellation::new();
                let source = Box::new(Cancelling {
                    archive: Cursor::new(archive.clone()),
                    reads_left,
                    cancel: cancel.clone(),
                });
                let opened = if is_file {
                    TarArchive::open_file(source, TarCompression::None, 10, (0, &mut |_| {}), &cancel)
                } else {
                    TarArchive::open(source, 10, &mut |_| {}, &cancel)
                };
                let read = opened.and_then(|mut tar| {
                    if !is_file {
                        return tar.read_to_end();
                    }
                    let mut member = tar.open_member(0)?;
                    while member.read_chunk(&mut [0; BLOCK])? > 0 {}
                    Ok(())
                });
                match read {
                    Ok(()) => break,
                    Err(error) => assert_eq!(error, ArchiveError::Cancelled, "after {reads_left} reads"),
                }
                cancelled += 1;
            }
            assert!(cancelled > 0);
        }
    }

    /// A TAR of `entries` (name, kind, data), with the end blocks.
    pub(crate) fn tar_of(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (name, kind, data) in entries {
            let size = data.len() as u64;
            bytes.extend_from_slice(&ustar(name, *kind, 0o644, size));
            bytes.extend_from_slice(data);
            bytes.resize(
                bytes.len() + usize::try_from(padded(size).unwrap() - size).unwrap(),
                0,
            );
        }
        bytes.extend_from_slice(&[0u8; 2 * BLOCK]);
        bytes
    }

    /// `tar` compressed with gzip.
    pub(crate) fn gzipped(tar: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(tar).unwrap();
        encoder.finish().unwrap()
    }

    fn open(bytes: Vec<u8>) -> TarArchive {
        let compression = TarCompression::detect(&bytes).expect("a TAR");
        TarArchive::open_file(
            Box::new(Cursor::new(bytes)),
            compression,
            100,
            (0, &mut |_| {}),
            &Cancellation::new(),
        )
        .expect("opens")
    }

    fn read_all(archive: &mut TarArchive, index: usize) -> Vec<u8> {
        let mut reader = archive.open_member(index).expect("a member");
        let mut data = Vec::new();
        let mut block = [0u8; 7];
        loop {
            let count = reader.read_chunk(&mut block).expect("reads");
            if count == 0 {
                return data;
            }
            data.extend_from_slice(&block[..count]);
        }
    }

    /// parity: ARC-024
    #[test]
    fn a_gzipped_tar_lists_its_members_and_reads_them_in_any_order() {
        let tar = tar_of(&[
            ("./", b'5', b""),
            ("./docs", b'5', b""),
            ("./docs/plan.txt", b'0', b"the plan"),
            ("./link", b'2', b""),
            ("./notes.txt", b'0', b"notes"),
        ]);
        let mut archive = open(gzipped(&tar));

        let names: Vec<&str> = archive
            .members()
            .iter()
            .map(|member| member.name.as_str())
            .collect();
        assert_eq!(names, ["docs/", "docs/plan.txt", "link", "notes.txt"]);
        assert!(archive.members()[0].is_directory());
        assert_eq!(
            archive.members()[2].file_type(),
            super::super::zip::MemberFileType::Symlink
        );
        assert_eq!(read_all(&mut archive, 3), b"notes");
        assert_eq!(read_all(&mut archive, 1), b"the plan", "going back starts again");
    }

    /// A file of any length that holds nothing but zeros between `parts`,
    /// and what is read of it: how many bytes, in how many reads. Reading
    /// much more than the parts panics.
    struct SparseFile {
        parts: Vec<(u64, Vec<u8>)>,
        length: u64,
        position: u64,
        read: Rc<Cell<(u64, u64)>>,
    }

    impl SparseFile {
        /// A TAR of `entries` (name, kind, how many zeros it holds).
        fn of(entries: &[(&str, u8, u64)]) -> Self {
            let (mut parts, mut length) = (Vec::new(), 0);
            for (name, kind, size) in entries {
                parts.push((length, ustar(name, *kind, 0o644, *size).to_vec()));
                length += BLOCK as u64 + padded(*size).unwrap();
            }
            Self {
                parts,
                length: length + 2 * BLOCK as u64,
                position: 0,
                read: Rc::default(),
            }
        }

        /// The archive, and what is read of its file.
        fn open(self, limit: usize) -> (TarArchive, Rc<Cell<(u64, u64)>>) {
            let read = Rc::clone(&self.read);
            let archive = TarArchive::open_file(
                Box::new(self),
                TarCompression::None,
                10_000,
                (limit, &mut |_| {}),
                &Cancellation::new(),
            );
            (archive.expect("opens"), read)
        }
    }

    impl Read for SparseFile {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = (self.length - self.position).min(buffer.len() as u64);
            let count = usize::try_from(count).unwrap();
            buffer[..count].fill(0);
            for (start, part) in &self.parts {
                for (index, byte) in part.iter().enumerate() {
                    let at = (start + index as u64).checked_sub(self.position);
                    if let Some(at) = at.filter(|at| *at < count as u64) {
                        buffer[usize::try_from(at).unwrap()] = *byte;
                    }
                }
            }
            self.position += count as u64;
            let (bytes, reads) = self.read.get();
            self.read.set((bytes + count as u64, reads + 1));
            assert!(bytes < 16 * 1024 * 1024, "reads the data it should pass over");
            Ok(count)
        }
    }

    impl Seek for SparseFile {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            let to = match position {
                SeekFrom::Start(to) => Some(to),
                SeekFrom::Current(by) => self.position.checked_add_signed(by),
                SeekFrom::End(by) => self.length.checked_add_signed(by),
            };
            self.position = to.ok_or(io::ErrorKind::InvalidInput)?;
            Ok(self.position)
        }
    }

    /// What belongs to the whole archive is passed over like the data of a
    /// member, however long it says it is: a tiny sparse file would keep
    /// the check busy without end.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn the_data_of_archive_headers_is_passed_over() {
        const HUGE: u64 = 7 * 1024 * 1024 * 1024;
        let file = SparseFile::of(&[
            ("label", b'V', HUGE),
            ("global", b'g', HUGE),
            ("tide.txt", b'0', 5),
            ("global", b'g', HUGE),
            ("last.txt", b'0', 5),
        ]);

        let (mut archive, read) = file.open(0);
        assert_eq!(archive.members().len(), 2);
        assert_eq!(read_all(&mut archive, 1), [0; 5]);
        assert_eq!(read_all(&mut archive, 0), [0; 5]);
        assert!(read.get().0 < 16 * 1024, "{:?}", read.get());
    }

    /// A header for the whole archive between the long name of a member and
    /// the member is read with them, and no longer than they may be.
    ///
    /// parity: ARC-005, ARC-024
    #[test]
    fn an_archive_header_within_those_of_a_member_is_read_with_them() {
        let long_name = "n".repeat(150);
        let named = |global: &[u8]| {
            tar_of(&[
                ("a.txt", b'0', b"first"),
                ("././@LongLink", b'L', long_name.as_bytes()),
                ("global", b'g', global),
                ("n", b'0', b"second"),
            ])
        };

        let mut archive = open(named(b"13 comment=a\n"));
        assert_eq!(archive.members()[1].name, long_name);
        assert_eq!(read_all(&mut archive, 1), b"second");
        assert_eq!(read_all(&mut archive, 0), b"first");

        let too_long = vec![0u8; usize::try_from(MAX_METADATA_BYTES).unwrap() + 1];
        let opened = try_open(named(&too_long));
        assert!(matches!(opened, Err(ArchiveError::DamagedArchive)), "{opened:?}");
    }

    /// The check of a plain TAR reads its headers and nothing else, which
    /// counts on a share. Reading every member next goes through a buffer,
    /// so small ones take few reads.
    ///
    /// parity: ARC-007, ARC-024
    #[test]
    fn a_plain_tar_is_read_only_as_far_as_needed() {
        let block = BLOCK as u64;
        let big = SparseFile::of(&[("coast.bin", b'0', 200_000); 20]);
        let (_, read) = big.open(0);
        assert_eq!(read.get().0, 21 * block, "20 headers and the end");

        let small = SparseFile::of(&[("note.txt", b'0', 100); 200]);
        let (mut archive, read) = small.open(1);
        let (_, headers) = read.get();
        for index in 0..200 {
            assert_eq!(read_all(&mut archive, index).len(), 100);
        }
        let reads = read.get().1 - headers;
        assert!(reads < 10, "{reads} reads for 200 files of one block");
    }

    /// A Zstandard TAR of several frames lists every member, and a TAR
    /// cut short between members is damaged rather than shorter.
    ///
    /// parity: ARC-024
    #[test]
    fn every_zstandard_frame_is_read_and_a_cut_tar_is_damaged() {
        let tar = tar_of(&[("a.txt", b'0', b"first"), ("b.txt", b'0', b"second")]);
        let (head, tail) = tar.split_at(2 * BLOCK);
        let compress = |part: &[u8]| {
            ruzstd::encoding::compress_to_vec(part, ruzstd::encoding::CompressionLevel::Fastest)
        };
        // A skippable frame between the two, as some writers add.
        let skippable = [&[0x50, 0x2a, 0x4d, 0x18, 0, 1, 0, 0][..], &[7; 256]].concat();
        let frames = [compress(head), skippable, compress(tail)].concat();
        let length = frames.len() as u64;
        let mut reports = Vec::new();
        let mut archive = TarArchive::open_file(
            Box::new(Cursor::new(frames)),
            TarCompression::Zstd,
            100,
            (0, &mut |read| reports.push(read)),
            &Cancellation::new(),
        )
        .expect("opens");
        // The skippable frame counts as read.
        let last = reports.last().expect("reports");
        assert_eq!(last.length, length);
        assert!(last.packed > length - 256 && last.packed <= length, "{last:?}");
        let names: Vec<&str> = archive
            .members()
            .iter()
            .map(|member| member.name.as_str())
            .collect();
        assert_eq!(names, ["a.txt", "b.txt"]);
        assert_eq!(read_all(&mut archive, 1), b"second");

        let cut = tar[..2 * BLOCK].to_vec();
        let opened = TarArchive::open_file(
            Box::new(Cursor::new(cut)),
            TarCompression::None,
            100,
            (0, &mut |_| {}),
            &Cancellation::new(),
        );
        assert!(matches!(opened, Err(ArchiveError::DamagedArchive)), "{opened:?}");
    }

    fn try_open(bytes: Vec<u8>) -> Result<TarArchive, ArchiveError> {
        let compression = TarCompression::detect(&bytes).expect("a TAR");
        TarArchive::open_file(
            Box::new(Cursor::new(bytes)),
            compression,
            100,
            (0, &mut |_| {}),
            &Cancellation::new(),
        )
    }

    /// A size near the largest number a header holds, in GNU's base-256
    /// form or in a pax record, is damaged rather than a crash.
    #[test]
    fn a_crafted_size_is_damaged_rather_than_a_crash() {
        let mut block = ustar("huge", b'0', 0o644, 0);
        block[124..136].copy_from_slice(&[0x80, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        block[148..156].copy_from_slice(b"        ");
        let sum: u32 = block.iter().map(|&byte| u32::from(byte)).sum();
        block[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        let mut base256 = block.to_vec();
        base256.extend_from_slice(&[0u8; 2 * BLOCK]);
        let pax = tar_of(&[
            ("pax", b'x', b"29 size=18446744073709551615\n"),
            ("huge", b'0', b""),
        ]);

        for bytes in [base256, pax] {
            let opened = try_open(bytes);

            assert!(matches!(opened, Err(ArchiveError::DamagedArchive)), "{opened:?}");
        }
    }

    /// Long names are kept only up to the size of the largest ZIP
    /// directory the viewer reads, so a small archive of long names does
    /// not take gigabytes to list.
    ///
    /// parity: ARC-005
    #[test]
    fn long_names_stop_at_the_directory_limit() {
        let long_name = vec![b'n'; usize::try_from(MAX_METADATA_BYTES).unwrap() - 8];
        let mut entries = Vec::new();
        let names: Vec<String> = (0..=MAX_NAME_BYTES / long_name.len())
            .map(|index| format!("{index:06}"))
            .collect();
        let named: Vec<Vec<u8>> = names
            .iter()
            .map(|index| [index.as_bytes(), &long_name].concat())
            .collect();
        for name in &named {
            entries.push(("././@LongLink", b'L', name.as_slice()));
            entries.push(("short", b'0', b"".as_slice()));
        }
        let fits = tar_of(&entries[..entries.len() - 2]);
        let over = tar_of(&entries);

        assert_eq!(
            try_open(fits).expect("within the limit").members().len(),
            named.len() - 1
        );
        assert!(matches!(try_open(over), Err(ArchiveError::TarNamesTooLarge)));
    }

    /// A compressed TAR has one compressed size; each member counts its
    /// share of it, so the ratio limits apply to a TAR as to a ZIP.
    ///
    /// parity: ARC-017
    #[test]
    fn a_member_counts_its_share_of_the_compressed_archive() {
        let zeros = vec![0u8; 1024 * 1024];
        let tar = tar_of(&[("zeros", b'0', &zeros), ("note", b'0', b"hi")]);

        let plain = open(tar.clone());
        let gzip = gzipped(&tar);
        let packed = gzip.len() as u64;
        let compressed = open(gzip);

        assert_eq!(plain.members()[0].compressed_size, 1024 * 1024);
        let share = compressed.members()[0].compressed_size;
        assert!(share > packed * 9 / 10 && share <= packed, "{share} of {packed}");
        assert_eq!(
            compressed.members()[1].compressed_size,
            1,
            "a tiny member rounds up"
        );
    }
}
