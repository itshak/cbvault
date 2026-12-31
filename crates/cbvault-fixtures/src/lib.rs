// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! Test-only builders of small ChessBase databases.
//!
//! Nothing here is shipped (`publish = false`): the fixtures are byte writers that
//! generate tiny classic `.cbh` databases for the test suites of this workspace,
//! so public CI never needs a real database.
//!
//! The classic encoder in [`classic`] writes move streams from the format
//! description with its own piece bookkeeping and checks every move against a
//! `gigachess` board — a second reading of the description, so the readers under
//! test are not checked against themselves. Ported from `cbformat`'s
//! `fixture_cbh` (MIT, `oschess-cb-bridge` @ `ca9e8f8e`), with the chess layer
//! re-based on `gigachess`; see `docs/provenance.md`.

pub mod classic;
pub mod ctg;
pub mod twocbh;

use std::path::{Path, PathBuf};

/// A temporary directory holding one generated database set, removed when dropped
/// unless [`TempDb::keep`] was called.
#[derive(Debug)]
pub struct TempDb {
    dir: PathBuf,
    name: String,
    keep: bool,
}

impl TempDb {
    /// Creates a fresh directory for a database named `name` under the system's
    /// temporary directory.
    pub fn create(name: &str) -> TempDb {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        loop {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("cbvault-fixtures-{}-{n}-{name}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => return TempDb { dir, name: name.to_owned(), keep: false },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("temporary directory {}: {e}", dir.display()),
            }
        }
    }

    /// The directory holding the set.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The base path of the set, without extension — what a reader is opened with.
    pub fn base(&self) -> PathBuf {
        self.dir.join(&self.name)
    }

    /// The path of one member file (`extra` like `".cbh"`).
    pub fn path(&self, extra: &str) -> PathBuf {
        self.dir.join(format!("{}{extra}", self.name))
    }

    /// Writes one member file.
    pub fn write(&self, extra: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(extra);
        std::fs::write(&path, bytes).expect("fixture file");
        path
    }

    /// Truncates one member file to `len` bytes (the damaged-input fixtures).
    pub fn truncate(&self, extra: &str, len: usize) {
        let path = self.path(extra);
        let file = std::fs::OpenOptions::new().write(true).open(&path).expect("fixture file to truncate");
        file.set_len(len as u64).expect("truncate");
    }

    /// Keeps the directory after this value is dropped (for inspection).
    pub fn keep(mut self) -> PathBuf {
        self.keep = true;
        self.dir.clone()
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}
