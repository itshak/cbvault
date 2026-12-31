// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! The 64-bit offsets of `.cbj`, for a `.cbg` or `.cba` over 4 GiB.
//!
//! A `.cbh` record holds 32-bit offsets. The extended record of each game in
//! `.cbj` holds the same two offsets as 64-bit integers: the annotations at
//! 0x0c (from version 3) and the moves at 0x1e (from version 6). Records are
//! big-endian after a little-endian 32-byte header of version, record size
//! and record count.
//!
//! Ported from `cbformat`'s `cbh/wide.rs` (MIT, `oschess-cb-bridge` @
//! `ca9e8f8e`); the error model is ours (`Error::MissingFile`, `Error::Corrupt`).
//! See `docs/provenance.md`.

use std::path::Path;

use super::cbj::{Cbj, WIDE_PREFIX};
use crate::error::{Error, Result};

/// Wide-offset policy view of the shared physical CBJ reader.
#[derive(Debug)]
pub struct Wide {
    cbj: Cbj,
}

/// Whether the `.cbj` wide index is force-disabled at runtime for testing.
///
/// `CBVAULT_NO_WIDE=1` (or `CBVAULT_WIDE=off`) makes [`Wide::open_auto`] skip
/// the file without opening it. `CBVAULT_WIDE=on` forces the old behaviour
/// (open whenever present). Unset means automatic: skip when neither `.cbg`
/// nor `.cba` reaches 4 GiB, where the 64-bit offsets cannot add information.
pub fn wide_disabled() -> bool {
    match std::env::var("CBVAULT_NO_WIDE").as_deref() {
        Ok("1") | Ok("true") | Ok("yes") | Ok("on") => true,
        _ => matches!(std::env::var("CBVAULT_WIDE").as_deref(), Ok("off") | Ok("0")),
    }
}

/// Whether the `.cbj` wide index is force-enabled, overriding the automatic skip.
fn wide_forced() -> bool {
    matches!(std::env::var("CBVAULT_WIDE").as_deref(), Ok("on") | Ok("1") | Ok("force"))
}

/// The size of `path` without opening it for reading, or `None` when unknown.
fn file_size(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

impl Wide {
    /// Opens the `.cbj` beside `stem` when it can add information, else `None`.
    ///
    /// This is the call conversion paths should use instead of
    /// `Wide::open_with_mode(stem, mode).ok()`: a `.cbg`/`.cba` pair below 4 GiB keeps its full
    /// offsets in 32 bits, so mapping the 1.3 GB `.cbj` of the reference
    /// database only re-validates what `.cbh` already says, 11 million times.
    /// The check costs two `stat`s, no mapping and no reads.
    pub fn open_auto(stem: &Path) -> Result<Option<Self>> {
        Self::open_auto_with_mode(stem, crate::file::ReadMode::from_environment())
    }

    /// Automatically open the wide-offset file with explicit I/O policy.
    pub fn open_auto_with_mode(stem: &Path, mode: crate::file::ReadMode) -> Result<Option<Self>> {
        if wide_disabled() {
            return Ok(None);
        }
        let cbg = file_size(&super::sibling(stem, ".cbg"));
        let cba = file_size(&super::sibling(stem, ".cba"));
        let required = cbg.into_iter().chain(cba).any(|n| n >= 1u64 << 32);
        if !required && !wide_forced() && cbg.is_some() && cba.is_some() {
            return Ok(None);
        }
        match Self::open_with_mode(stem, mode) {
            Ok(w) => Ok(Some(w)),
            Err(Error::MissingFile { .. }) if !required && !wide_forced() => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Opens the `.cbj` beside `stem` (resolved case-insensitively).
    pub fn open(stem: &Path) -> Result<Self> {
        Self::open_with_mode(stem, crate::file::ReadMode::from_environment())
    }

    /// Open the wide-offset file with explicit I/O policy.
    pub fn open_with_mode(stem: &Path, mode: crate::file::ReadMode) -> Result<Self> {
        Self::from_cbj(Cbj::open_with_mode(stem, mode)?)
    }

    /// Validate an already parsed wide-offset companion.
    pub fn from_cbj(cbj: Cbj) -> Result<Self> {
        if cbj.record_size() < WIDE_PREFIX as u64 {
            return Err(Error::corrupt(cbj.path(), 4, "record holds no 64-bit offsets"));
        }
        Ok(Self { cbj })
    }

    /// Borrow the physical reader for extended metadata without reopening.
    pub fn cbj(&self) -> &Cbj {
        &self.cbj
    }

    /// Records the file names.
    pub fn records(&self) -> u32 {
        self.cbj.records()
    }

    /// The `.cbg` and `.cba` offsets of game `id`, checked against the low 32
    /// bits `.cbh` holds, `short` of them. A game past the records the file
    /// holds keeps the `.cbh` offsets, as ChessBase gives it default values.
    pub fn offsets(&self, id: u32, short: (u32, u32)) -> Result<(u64, u64)> {
        self.cbj.wide_offsets(id, short)
    }
}
