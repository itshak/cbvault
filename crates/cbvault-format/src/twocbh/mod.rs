// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! Reader for the second-generation ChessBase database format (the 2CBH
//! `.2cbh` family), the sibling of [`crate::cbh`].
//!
//! 2CBH is what ChessBase 17 and later write, and it is what a user's own
//! working database is: `AutoSave`, the personality books, a converted history
//! set. It is read through the **same shapes** as the classic format — a
//! [`Headers`] of fixed records, a [`GameHeader`] per game implementing
//! [`crate::game::Head`], a [`GameMoves`] and an [`Annotations`] — so a
//! consumer above this crate does not learn which generation it was fed.
//!
//! **What is established, and what is not.** `.2cbh` has fixed-stride
//! headers (192 bytes in revision 5, 208 in revision 6), and `.2cbg`/`.2cba`
//! records use validated length-framed data.
//! [`GameMoves`] exposes the native move words and variation tokens through
//! [`GameMoves::tokens`], with `is_decoded()` returning `true`.
//! The higher-level `cbvault` bridge performs legal replay, game-tree
//! reconstruction and PGN export. Rare annotations, multimedia metadata
//! and unusual Chess960 data still need additional real-corpus verification.
//!
//! `docs/format-spec-2cbh.md` is the source of truth: it carries the evidence
//! for every field here, the hypotheses that were tested and ruled out, and —
//! in §10 — what would close each remaining unknown.
//!
//! **Provenance**: clean-room from those verified facts, no ported code. All
//! 2CBH integers are little-endian, against the classic format's big-endian.

use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::file::DbFile;

pub mod annotations;
pub mod bytes;
pub mod entities;
pub mod frame;
pub mod header;
pub mod moves;
pub mod record;
pub mod segment;

/// Synthetic fixture builders, used by this crate's tests and available to a
/// consumer that wants to exercise the reader without a real database. They
/// generate bytes from the verified layout; they carry no real database data.
pub mod testdata;

pub use annotations::Annotations;
pub use entities::Entities;
pub use frame::checksum;
pub use header::{GameHeader, GameHeaderRef};
pub use moves::GameMoves;
pub use record::Record;
pub use segment::{Segment, SegmentRecord};

pub use bytes::{FILE_HEADER_SIZE, RECORD_MAGIC, RECORD_SIZE};

/// The extensions of a 2CBH database set: the three the reader opens, the
/// book side-files whose roles are recorded but not read (spec §7), and the
/// settings file beside them.
pub const EXTENSIONS: [&str; 7] = [".2cbh", ".2cbg", ".2cba", ".2lid", ".2lcd", ".2lgd", ".ini"];

/// The files the reader opens, the header file first.
pub const READ: [&str; 3] = [".2cbh", ".2cbg", ".2cba"];

/// Which generation of the ChessBase format a set is.
///
/// The façade reports this, and it is the only place the two generations are
/// named: everything above reads the same shapes either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    /// The classic `.cbh` family.
    Classic,
    /// The 2CBH `.2cbh` family.
    TwoCbh,
    /// Neither: no header file of either generation was found.
    Unknown,
}

impl Generation {
    /// The generation's name as it appears in messages and in `info` output.
    pub fn as_str(self) -> &'static str {
        match self {
            Generation::Classic => "Classic",
            Generation::TwoCbh => "TwoCbh",
            Generation::Unknown => "Unknown",
        }
    }
}

impl std::fmt::Display for Generation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `ext` appended to `stem`, resolved case-insensitively from the same
/// directory when the exact name does not exist, exactly as the classic
/// `cbh` module resolves its siblings: a set saved by a ChessBase that spells
/// its extension differently is still the same set.
///
/// The exact name is returned when nothing matches, so a caller's
/// [`Error::MissingFile`] names the path that was looked for.
pub fn sibling(stem: &Path, ext: &str) -> PathBuf {
    let mut s = stem.as_os_str().to_owned();
    s.push(ext);
    let exact = PathBuf::from(s);
    if exact.symlink_metadata().is_ok() {
        return exact;
    }
    let (Some(dir), Some(want)) = (exact.parent(), exact.file_name()) else { return exact };
    let want = want.to_string_lossy().to_ascii_lowercase();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().to_ascii_lowercase() == want {
                return entry.path();
            }
        }
    }
    exact
}

/// Classifies the set whose files share `stem`'s path, without opening a moves
/// file: a 2CBH set is one whose `.2cbh` exists, and a classic set is one
/// whose `.cbh` does. This is the single call the façade needs to report
/// `TwoCbh` (spec §11).
pub fn probe(stem: &Path) -> Generation {
    probe_all(stem).0
}

/// [`probe`], but checking every member name rather than one, so a stem that is
/// already a bare base name and a stem that is one of the member files both
/// resolve.
///
/// `Path::with_extension("")` is **not** usable here: it truncates at the *last*
/// dot, so the perfectly ordinary base name `"ChessBase 17.2"` becomes
/// `"ChessBase 17"` and every sibling lookup then misses — a real set silently
/// classified `Unknown`. Only a known member extension is stripped, so a dot in
/// the name itself is left alone.
pub fn probe_all(stem: &Path) -> (Generation, PathBuf) {
    const MEMBERS_2CBH: [&str; 4] = ["2cbh", "2cbg", "2cba", "2cbp"];
    const MEMBERS_CLASSIC: [&str; 11] = ["cbh", "cbg", "cba", "cbe", "cbc", "cbl", "cbm", "cbo", "cbp", "cbs", "cbt"];
    // A stem that already names a member keeps its own name; otherwise the
    // extension, if it is one we know, is dropped.
    let base = match stem.extension().and_then(|e| e.to_str()) {
        Some(ext) if MEMBERS_2CBH.contains(&ext) || MEMBERS_CLASSIC.contains(&ext) => stem.with_extension(""),
        _ => stem.to_path_buf(),
    };
    for name in MEMBERS_2CBH {
        if sibling(&base, &format!(".{name}")).exists() {
            return (Generation::TwoCbh, base);
        }
    }
    for name in MEMBERS_CLASSIC {
        if sibling(&base, &format!(".{name}")).exists() {
            return (Generation::Classic, base);
        }
    }
    (Generation::Unknown, base)
}

/// The `.2cbh` header file of a 2CBH database: the 192-byte record of every
/// game, read by id.
///
/// Each record names its game's move record in `.2cbg` and its annotations in
/// `.2cba` by byte offset, so this is the only file a game list needs to read.
#[derive(Debug)]
pub struct Headers {
    path: PathBuf,
    file: DbFile,
    records: u32,
    /// Bytes per record in the file: 192, or 208 in revision 6 (Mega 2027),
    /// whose records are the same 192 bytes followed by 16 the reader skips.
    stride: usize,
}

/// The record size a revision-6 `.2cbh` states at `0x0a` (Mega Database 2027).
const REVISION_6_RECORD_SIZE: usize = 208;

/// Record sizes a `.2cbh` may state at `0x0a`: revision 5 and revision 6.
const STRIDES: [usize; 2] = [RECORD_SIZE, REVISION_6_RECORD_SIZE];

/// Revision-6 records read per positioned read in [`Headers::read_records`].
const REVISION_6_SPAN: usize = 64;

impl Headers {
    /// Opens the headers of the database whose files share `stem`'s path
    /// (`stem` may be the bare base name or name the `.2cbh` file). The file's
    /// own header record is validated: it must state a record size of 192
    /// (revision 5) or 208 (revision 6, Mega Database 2027), the file must be
    /// whole records of that size, and the header must state the same record
    /// count.
    pub fn open(stem: &Path) -> Result<Self> {
        let stem = match stem.extension() {
            Some(e) if e.eq_ignore_ascii_case("2cbh") => stem.with_extension(""),
            _ => stem.to_owned(),
        };
        Self::open_path(sibling(&stem, ".2cbh"))
    }

    /// Opens one `.2cbh` file by path.
    pub fn open_path(path: PathBuf) -> Result<Self> {
        Self::open_path_with_mode(path, crate::file::ReadMode::from_environment())
    }

    /// Open this file using an explicit I/O policy.
    pub fn open_path_with_mode(path: PathBuf, mode: crate::file::ReadMode) -> Result<Self> {
        let file = DbFile::open_with_mode(path, mode)?;
        Self::from_file(file)
    }

    /// Validate and open the same decoder over a caller-provided immutable source.
    pub fn from_file(file: DbFile) -> Result<Self> {
        let path = file.path().to_path_buf();
        let len = file.len()?;
        if len < RECORD_SIZE as u64 {
            return Err(Error::corrupt(&path, len, format!(".2cbh size {len} is shorter than its header")));
        }
        let header = file.read(0, RECORD_SIZE)?;
        let head = GameHeader::from_bytes(0, &header.try_into().expect("192 bytes"));
        let stride = head.stated_record_size() as usize;
        if !STRIDES.contains(&stride) {
            return Err(Error::corrupt(
                &path,
                0x0a,
                format!(".2cbh record size {stride}, expected one of {STRIDES:?}"),
            ));
        }
        if !len.is_multiple_of(stride as u64) {
            return Err(Error::corrupt(&path, len, format!(".2cbh size {len} is not whole {stride}-byte records")));
        }
        let records = u32::try_from(len / stride as u64)
            .map_err(|_| Error::corrupt(&path, 0, format!(".2cbh size {len} holds more than 2^32 records")))?;
        let stated = head.stated_records();
        if stated != records {
            return Err(Error::corrupt(
                &path,
                0x10,
                format!(".2cbh header states {stated} records, the file holds {records}"),
            ));
        }
        Ok(Headers { path, file, records, stride })
    }

    /// The `.2cbh` file being read.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reference to the raw [`DbFile`], which is not necessarily packed into
    /// 192-byte records (revision 6 uses 208 on disk). To read packed game
    /// records, use [`Headers::read_records`] or [`Headers::mapped_records`].
    pub fn db_file(&self) -> &DbFile {
        &self.file
    }

    /// Number of records in the file, **including** the file's own
    /// header record. This is the value the file header states at `0x10`, and
    /// the reader checks the two agree on open.
    pub fn records(&self) -> u32 {
        self.records
    }

    /// The number of games, which is [`Headers::records`] less the file's own
    /// header record. The classic reader counts the same way.
    pub fn games(&self) -> u32 {
        self.records.saturating_sub(1)
    }

    /// Borrows exactly `count` packed game records starting at the 1-based
    /// `first`. Returns `None` for an empty or out-of-range request (including
    /// ID 0), arithmetic overflow, an unmapped file, or a revision-6 file.
    /// [`Headers::read_records`] can copy and pack records instead.
    pub fn mapped_records(&self, first: u32, count: u32) -> Option<&[u8]> {
        if self.stride != RECORD_SIZE || first == 0 || first.checked_add(count.checked_sub(1)?)? > self.games() {
            return None;
        }
        let len = usize::try_from(count).ok()?.checked_mul(RECORD_SIZE)?;
        self.file.slice_at(u64::from(first) * RECORD_SIZE as u64, len)
    }

    /// The file's own header record (id 0), which states the record count, the
    /// record size and the generation byte.
    pub fn file_header(&self) -> Result<GameHeader> {
        let mut b = [0u8; RECORD_SIZE];
        self.file.read_into(0, &mut b)?;
        Ok(GameHeader::from_bytes(0, &b))
    }

    /// The generation byte the file header states: `0x22` or `0x26` in the
    /// sets observed. What it selects is **unknown** (spec §4.5).
    pub fn generation_byte(&self) -> Result<u8> {
        Ok(self.file_header()?.generation_byte())
    }

    /// The record for the 1-based game id `id`. Games occupy ids
    /// `1 .. records()`, because record 0 is the file's own header.
    pub fn record(&self, id: u32) -> Result<GameHeader> {
        if id == 0 || id >= self.records {
            return Err(Error::NoSuchGame { id });
        }
        let mut b = [0u8; RECORD_SIZE];
        self.file.read_into(u64::from(id) * self.stride as u64, &mut b)?;
        Ok(GameHeader::from_bytes(id, &b))
    }

    /// Copies up to `count` packed 192-byte game records starting at the
    /// 1-based `first` into `buf`, and returns the number copied. For backward
    /// compatibility, `first == 0` means game 1. Empty requests or a start
    /// past the last game return `Ok(0)` without reading; overlapping requests
    /// stop at the last game. The buffer only needs to hold the records copied.
    pub fn read_records(&self, first: u32, count: u32, buf: &mut [u8]) -> Result<u32> {
        let games = self.games();
        let first = first.max(1);
        if count == 0 || first > games {
            return Ok(0);
        }
        let count = count.min(games - first + 1);
        let at = u64::from(first) * self.stride as u64;
        let overflow = || Error::corrupt(&self.path, at, "header batch length or offset overflow");
        let records = usize::try_from(count).map_err(|_| overflow())?;
        let bytes = records.checked_mul(RECORD_SIZE).ok_or_else(overflow)?;
        let raw_bytes = records.checked_mul(self.stride).ok_or_else(overflow)?;
        let out = buf
            .get_mut(..bytes)
            .ok_or_else(|| Error::corrupt(&self.path, 0, "the buffer is smaller than the records asked for"))?;
        if self.stride == RECORD_SIZE {
            self.file.read_into(at, out)?;
        } else if let Some(mapped) = self.file.slice_at(at, raw_bytes) {
            // Revision 6: the first 192 bytes of each record, packed into `buf`.
            pack_records(mapped, out, self.stride);
        } else {
            // Unmapped: whole spans of records per read, not one read each.
            let mut span = [0u8; REVISION_6_SPAN * REVISION_6_RECORD_SIZE];
            for (i, chunk) in out.chunks_mut(REVISION_6_SPAN * RECORD_SIZE).enumerate() {
                let raw = &mut span[..chunk.len() / RECORD_SIZE * self.stride];
                let offset =
                    at.checked_add(i as u64 * REVISION_6_SPAN as u64 * self.stride as u64).ok_or_else(overflow)?;
                self.file.read_into(offset, raw)?;
                pack_records(raw, chunk, self.stride);
            }
        }
        Ok(count)
    }
}

/// Copies the first 192 bytes of each `stride`-byte record of `raw` into the
/// packed 192-byte records of `out`, which holds as many records as `raw`.
fn pack_records(raw: &[u8], out: &mut [u8], stride: usize) {
    for (slot, record) in out.as_chunks_mut::<RECORD_SIZE>().0.iter_mut().zip(raw.chunks_exact(stride)) {
        slot.copy_from_slice(&record[..RECORD_SIZE]);
    }
}
