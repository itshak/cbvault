// Copyright (c) 2026 the cbvault contributors. MIT License.

//! Full `.cbj` extended game record reader: team IDs, 64-bit `.cba`/`.cbg`
//! offsets, and stable 64-bit `GameId`.
//!
//! After the 32-byte little-endian header (`version`, `record_size`,
//! `count`), each 1-based record is `record_size` bytes with big-endian fields:
//!
//! - `0x00..0x04`: `white_team` (`i32` BE, `-1` when absent)
//! - `0x04..0x08`: `black_team` (`i32` BE, `-1` when absent)
//! - `0x0c..0x14`: `annotations_offset` (`i64` BE, clamped to `>= 0`)
//! - `0x1e..0x26`: `moves_offset` (`i64` BE, clamped to `>= 0`)
//! - `0x50..0x58`: `game_id` (`u64` BE, when `record_size >= 0x58`)
//!
//! While [`super::Wide`] only opens `.cbj` when `.cbg` or `.cba` exceeds 4 GiB,
//! [`Cbj`] exposes all `.cbj` metadata cleanly in both mapped and positioned modes.

use std::path::Path;

use crate::error::{Error, Result, Role};
use crate::file::{DbFile, ReadMode};

/// The 32-byte little-endian header before record 1.
const HEADER: u64 = 32;
/// Minimum valid record holding at least both team IDs (`0x00..0x08`).
const MIN_RECORD: u64 = 8;
/// Maximum bytes read from one `.cbj` record into the stack buffer.
const STACK_RECORD: usize = 120;
pub(super) const WIDE_PREFIX: usize = 0x26;

/// Decoded extended metadata from one 1-based `.cbj` record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CbjEntry {
    /// White team entity id in `.cbe`, if set (`>= 0`).
    pub white_team: Option<u32>,
    /// Black team entity id in `.cbe`, if set (`>= 0`).
    pub black_team: Option<u32>,
    /// 64-bit byte offset of annotations in `.cba` (0 when absent or omitted by short record).
    pub annotations_offset: u64,
    /// 64-bit byte offset of moves in `.cbg` (0 when omitted by short record).
    pub moves_offset: u64,
    /// Stable 64-bit `GameId` (0 when absent or record size < `0x58`).
    pub game_id: u64,
}

/// Reader for the optional `.cbj` companion file in classic databases.
#[derive(Debug)]
pub struct Cbj {
    file: DbFile,
    version: u32,
    record: u64,
    count: u32,
}

impl Cbj {
    /// Opens the `.cbj` beside `stem` using the environment read mode.
    pub fn open(stem: &Path) -> Result<Self> {
        Self::open_with_mode(stem, ReadMode::from_environment())
    }

    /// Opens the `.cbj` beside `stem` (resolved case-insensitively) with explicit I/O policy.
    pub fn open_with_mode(stem: &Path, mode: ReadMode) -> Result<Self> {
        Self::open_path_with_mode(super::sibling(stem, ".cbj"), mode)
    }

    /// Opens `.cbj` by exact file path with explicit I/O policy.
    pub fn open_path_with_mode(path: impl AsRef<Path>, mode: ReadMode) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = match DbFile::open_with_mode(path.clone(), mode) {
            Ok(f) => f,
            Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::MissingFile { path, role: Role::Optional });
            }
            Err(e) => return Err(e),
        };
        Self::from_file(file)
    }

    /// Parse this immutable companion using the same validated wire reader.
    pub fn from_file(file: DbFile) -> Result<Self> {
        let path = file.path().to_owned();
        let len = file.len()?;
        if len < HEADER {
            return Err(Error::corrupt(&path, 0, format!(".cbj size {len} is shorter than its header")));
        }
        let h = file.read(0, HEADER as usize)?;
        let u32_le = |o: usize| u32::from_le_bytes(h[o..o + 4].try_into().unwrap_or_default());
        let i32_le = |o: usize| i32::from_le_bytes(h[o..o + 4].try_into().unwrap_or_default());
        let version = u32_le(0);
        let record = i32_le(4);
        let count = i32_le(8);
        if (record as i64) < MIN_RECORD as i64 || record > 4096 {
            return Err(Error::corrupt(&path, 4, format!(".cbj record size {record} is invalid")));
        }
        let count = u32::try_from(count).map_err(|_| Error::corrupt(&path, 8, "negative .cbj record count"))?;
        Ok(Self { file, version, record: record as u64, count })
    }

    /// File format version reported in the `.cbj` header.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Byte stride of each `.cbj` record.
    pub fn record_size(&self) -> u64 {
        self.record
    }

    /// Number of records declared in the `.cbj` header.
    pub fn records(&self) -> u32 {
        self.count
    }

    /// Path to the opened `.cbj` file.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    // Shared prefix reader. Wide replay reads only the offset prefix;
    // metadata reads the longer prefix without a second physical parser.
    fn prefix<'a>(&'a self, id: u32, scratch: &'a mut [u8]) -> Result<&'a [u8]> {
        let at = HEADER + self.record * u64::from(id - 1);
        if let Some(mapped) = self.file.slice_at(at, scratch.len()) {
            return Ok(mapped);
        }
        self.file.read_exact(at, scratch)?;
        Ok(scratch)
    }

    fn offset_fields(&self, id: u32, r: &[u8]) -> Result<(u64, u64)> {
        let long = |o: usize| i64::from_be_bytes(r[o..o + 8].try_into().unwrap_or_default());
        let moves = if r.len() >= WIDE_PREFIX {
            u64::try_from(long(0x1e)).map_err(|_| {
                Error::corrupt(self.path(), HEADER + self.record * u64::from(id - 1) + 0x1e, "negative move offset")
            })?
        } else {
            0
        };
        let anns = if r.len() >= 0x14 { long(0x0c).max(0) as u64 } else { 0 };
        Ok((moves, anns))
    }

    fn validate_offsets(&self, id: u32, offsets: (u64, u64), short: (u32, u32)) -> Result<()> {
        if (self.record >= WIDE_PREFIX as u64 && offsets.0 as u32 != short.0)
            || (self.record >= 0x14 && offsets.1 as u32 != short.1)
        {
            return Err(Error::corrupt(
                self.path(),
                HEADER + self.record * u64::from(id - 1),
                format!("game {id}: the offsets of .cbj and .cbh disagree"),
            ));
        }
        Ok(())
    }

    pub(super) fn wide_offsets(&self, id: u32, short: (u32, u32)) -> Result<(u64, u64)> {
        if id == 0 || id > self.count {
            return Ok((u64::from(short.0), u64::from(short.1)));
        }
        let mut scratch = [0u8; WIDE_PREFIX];
        let offsets = self.offset_fields(id, self.prefix(id, &mut scratch)?)?;
        self.validate_offsets(id, offsets, short)?;
        Ok(offsets)
    }

    /// Read an entry and verify offsets against the corresponding classic
    /// header. Older short records need not contain either wide field.
    pub fn checked_entry(&self, id: u32, short: (u32, u32)) -> Result<Option<CbjEntry>> {
        let Some(entry) = self.entry(id)? else { return Ok(None) };
        self.validate_offsets(id, (entry.moves_offset, entry.annotations_offset), short)?;
        Ok(Some(entry))
    }

    /// Reads extended metadata for 1-based record `id`, returning `None` for
    /// `id == 0` or `id > self.records()`.
    pub fn entry(&self, id: u32) -> Result<Option<CbjEntry>> {
        if id == 0 || id > self.count {
            return Ok(None);
        }
        let want = (self.record as usize).min(STACK_RECORD);
        let mut scratch = [0u8; STACK_RECORD];
        let r = self.prefix(id, &mut scratch[..want])?;
        let i32_be = |o: usize| i32::from_be_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]);
        let u64_be = |o: usize| u64::from_be_bytes(r[o..o + 8].try_into().unwrap_or_default());

        let wt = i32_be(0x00);
        let bt = i32_be(0x04);
        let (moves_offset, annotations_offset) = self.offset_fields(id, r)?;
        let game_id = if want >= 0x58 { u64_be(0x50) } else { 0 };

        Ok(Some(CbjEntry {
            white_team: u32::try_from(wt).ok(),
            black_team: u32::try_from(bt).ok(),
            annotations_offset,
            moves_offset,
            game_id,
        }))
    }
}
