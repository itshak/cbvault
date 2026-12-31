// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! Database files read at positions, memory-mapped when the `mmap` feature is
//! on for zero-copy reads, with positional reads as the fallback.
//!
//! Ported from `cbformat` in `oschess-cb-bridge` @ `ca9e8f8e` (MIT); modified by
//! cbvault: short reads report the typed [`Error::Truncated`] with file and
//! offset instead of a bare I/O error, and the `mmap` feature (original
//! cbvault code, `memmap2`) serves `read_into`/`read` from the page cache.
//! See `docs/provenance.md`.

use std::fs::File;
use std::path::{Path, PathBuf};
#[cfg(feature = "portable-source")]
use std::sync::Arc;

#[cfg(windows)]
use std::sync::Mutex;

use crate::error::{Error, Result};

/// Most spare handles a file keeps for its readers; a reader beyond them opens
/// one for its read and closes it after.
#[cfg(windows)]
const SPARE_HANDLES: usize = 64;

/// One file of a database, read at positions.
///
/// Mapped input must remain immutable for the lifetime of the reader and
/// its borrowed views. Read-only mappings do not prevent external writes
/// or truncation; use positioned I/O for non-immutable inputs, and a stable
/// snapshot for consistent reads across companion files.
#[derive(Debug)]
pub struct DbFile {
    #[cfg(not(feature = "portable-source"))]
    file: File,
    #[cfg(feature = "portable-source")]
    file: Option<File>,
    #[cfg(feature = "portable-source")]
    source: Option<Arc<dyn ReadAt>>,
    #[cfg(feature = "portable-source")]
    source_size: u64,
    /// Boxed, so that a database of many files stays small with the handles
    /// below.
    path: Box<Path>,
    /// Windows reads through one handle one read at a time, so readers at the
    /// same time each take a handle of their own, opened again from `file`,
    /// and leave it here for the next read.
    #[cfg(windows)]
    spare: Box<Mutex<Vec<File>>>,
    #[cfg(feature = "mmap")]
    mmap: Option<memmap2::Mmap>,
}

/// An immutable bounded random-access source. The caller supplies a stable
/// snapshot for its entire lifetime; implementations return errors on short
/// reads, never synthesize missing bytes. The destination remains unchanged
/// on failure.
#[cfg(feature = "portable-source")]
pub trait ReadAt: std::fmt::Debug + Send + Sync {
    /// Snapshot size, including files larger than 4 GiB.
    fn size(&self) -> u64;
    /// Maximum allocation/read span this host admits. The native immutable
    /// memory default has no additional span restriction.
    fn max_read_span(&self) -> usize {
        usize::MAX
    }
    /// Reads exactly the requested bytes, or fails atomically.
    fn read_exact_at(&self, offset: u64, destination: &mut [u8]) -> std::io::Result<()>;
    /// Optional stable borrowed bytes. Large or host-backed sources omit this.
    fn borrowed_bytes(&self) -> Option<&[u8]> {
        None
    }
}

/// Whether memory mapping is disabled at runtime for testing.
///
/// Checked on every [`DbFile::open`]: `CBVAULT_NO_MMAP=1` (or `CBVAULT_MMAP=off`)
/// makes `open` behave like [`DbFile::open_unmapped`] (plain `pread`, no `mmap`).
/// Unset (or any other value) keeps the default mapped path. This is a test
/// switch, not configuration: it exists so the mmap-vs-pread trade-off can be
/// measured (`scripts/mem_modes.sh`) without rebuilding with `--no-default-features`.
pub fn mmap_disabled() -> bool {
    match std::env::var("CBVAULT_NO_MMAP").as_deref() {
        Ok("1") | Ok("true") | Ok("yes") | Ok("on") => true,
        _ => matches!(std::env::var("CBVAULT_MMAP").as_deref(), Ok("off") | Ok("0")),
    }
}

/// Per-reader I/O policy. Mapping is a preference, with positioned fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadMode {
    /// Prefer a read-only mapping when supported.
    MappedPreferred,
    /// Never create a file-backed mapping.
    Positioned,
}

impl ReadMode {
    /// Capture the legacy environment setting once, for a new reader.
    pub fn from_environment() -> Self {
        if mmap_disabled() { Self::Positioned } else { Self::MappedPreferred }
    }
}

impl DbFile {
    /// Opens `path` for reading.
    ///
    /// Honors [`mmap_disabled`]: with `CBVAULT_NO_MMAP=1` (or `CBVAULT_MMAP=off`)
    /// no mapping is created and reads go through `pread`, so resident memory
    /// stays at buffer size instead of growing with the files touched.
    pub fn open(path: PathBuf) -> Result<DbFile> {
        Self::open_with_mode(path, ReadMode::from_environment())
    }

    /// Open with explicit policy, independent of the process environment.
    pub fn open_with_mode(path: PathBuf, mode: ReadMode) -> Result<Self> {
        if mode == ReadMode::Positioned {
            return Self::open_unmapped(path);
        }
        let file = File::open(&path).map_err(|source| Error::Io { path: path.clone(), source })?;
        #[cfg(feature = "mmap")]
        // SAFETY: relies on the documented immutable-source contract.
        // Read-only mapping does not prevent external changes.
        #[allow(unsafe_code)]
        let mmap = unsafe {
            let m = memmap2::MmapOptions::new().map(&file).ok();
            // `memmap2::Advice` and `Mmap::advise` are `#[cfg(unix)]`. Behind a
            // default-on feature the hint below used to be gated on the feature
            // and not on the target, so the crate did not compile on Windows at
            // all. The hint only tells the kernel we mean to read the mapping
            // front to back, so dropping it where memmap2 has no equivalent
            // costs nothing that any caller could observe.
            #[cfg(unix)]
            if let Some(ref mmap) = m {
                let _ = mmap.advise(memmap2::Advice::Sequential);
            }
            m
        };
        Ok(DbFile {
            #[cfg(not(feature = "portable-source"))]
            file,
            #[cfg(feature = "portable-source")]
            file: Some(file),
            #[cfg(feature = "portable-source")]
            source: None,
            #[cfg(feature = "portable-source")]
            source_size: 0,
            path: path.into_boxed_path(),
            #[cfg(windows)]
            spare: Box::default(),
            #[cfg(feature = "mmap")]
            mmap,
        })
    }

    /// Opens `path` strictly without memory mapping.
    pub fn open_unmapped(path: PathBuf) -> Result<DbFile> {
        let file = File::open(&path).map_err(|source| Error::Io { path: path.clone(), source })?;
        Ok(DbFile {
            #[cfg(not(feature = "portable-source"))]
            file,
            #[cfg(feature = "portable-source")]
            file: Some(file),
            #[cfg(feature = "portable-source")]
            source: None,
            #[cfg(feature = "portable-source")]
            source_size: 0,
            path: path.into_boxed_path(),
            #[cfg(windows)]
            spare: Box::default(),
            #[cfg(feature = "mmap")]
            mmap: None,
        })
    }

    /// Opens a caller-owned immutable random-access snapshot, without native
    /// filesystem access. The path is a diagnostic label, never opened.
    #[cfg(feature = "portable-source")]
    pub fn from_source(path: PathBuf, source: Arc<dyn ReadAt>) -> Self {
        Self {
            file: None,
            source_size: source.size(),
            source: Some(source),
            path: path.into_boxed_path(),
            #[cfg(windows)]
            spare: Box::default(),
            #[cfg(feature = "mmap")]
            mmap: None,
        }
    }

    /// Direct zero-copy slice of the memory-mapped file if available.
    pub fn as_slice(&self) -> Option<&[u8]> {
        #[cfg(all(feature = "mmap", not(feature = "portable-source")))]
        {
            self.mmap.as_deref()
        }
        #[cfg(all(not(feature = "mmap"), not(feature = "portable-source")))]
        {
            None
        }
        #[cfg(feature = "portable-source")]
        {
            #[cfg(feature = "mmap")]
            if let Some(mapped) = self.mmap.as_deref() {
                return Some(mapped);
            }
            self.source.as_ref().and_then(|source| {
                (source.size() == self.source_size)
                    .then(|| source.borrowed_bytes())
                    .flatten()
                    .filter(|bytes| bytes.len() as u64 == self.source_size)
            })
        }
    }

    /// Borrows a slice of `len` bytes starting at `offset` if memory mapped.
    pub fn slice_at(&self, offset: u64, len: usize) -> Option<&[u8]> {
        let slice = self.as_slice()?;
        let start = usize::try_from(offset).ok()?;
        let end = start.checked_add(len)?;
        slice.get(start..end)
    }

    /// The file's size in bytes.
    pub fn size(&self) -> Result<u64> {
        self.len()
    }

    /// The file's size in bytes (the crate's internal name for [`Self::size`]).
    pub(crate) fn len(&self) -> Result<u64> {
        #[cfg(feature = "portable-source")]
        {
            if let Some(source) = &self.source {
                if source.size() != self.source_size {
                    return Err(Error::Io {
                        path: self.path.to_path_buf(),
                        source: std::io::Error::other("portable snapshot length changed"),
                    });
                }
                return Ok(self.source_size);
            }
            self.file
                .as_ref()
                .ok_or_else(unsupported_io)
                .and_then(|file| file.metadata())
                .map(|m| m.len())
                .map_err(|source| Error::Io { path: self.path.to_path_buf(), source })
        }
        #[cfg(not(feature = "portable-source"))]
        {
            self.file.metadata().map(|m| m.len()).map_err(|source| Error::Io { path: self.path.to_path_buf(), source })
        }
    }

    /// The bytes at `offset` as a length-prefixed value, into `buf`.
    ///
    /// This is [`DbFile::read_into`] for a caller that already has a buffer,
    /// which is what the hot paths use: a whole-database walk makes tens of
    /// millions of small reads, and [`DbFile::read`] allocates a `Vec` per
    /// call for each one. `Wide::offsets` reads 24 bytes per record — 11 million
    /// times on the reference database — and that allocation was real even
    /// though it was never large at once.
    ///
    /// A short read leaves `buf` untouched and reports [`Error::Truncated`].
    pub fn read_exact(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        self.read_into(offset, buf)
    }

    /// The file's path, for diagnostics.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Check a portable host span before allocating caller-owned scratch.
    /// Native handles retain their existing read policy and fast path.
    #[inline]
    pub fn preflight_read(&self, offset: u64, len: usize) -> Result<()> {
        #[cfg(feature = "portable-source")]
        {
            self.validate_source_read(offset, len)
        }
        #[cfg(not(feature = "portable-source"))]
        {
            let _ = (offset, len);
            Ok(())
        }
    }

    #[cfg(feature = "portable-source")]
    fn validate_source_read(&self, offset: u64, len: usize) -> Result<()> {
        if let Some(source) = &self.source {
            if source.size() != self.source_size {
                return Err(Error::Io {
                    path: self.path.to_path_buf(),
                    source: std::io::Error::other("portable snapshot length changed"),
                });
            }
            if len > source.max_read_span() {
                return Err(Error::Io {
                    path: self.path.to_path_buf(),
                    source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "portable read span exceeded"),
                });
            }
            let available = self.source_size.saturating_sub(offset);
            if offset > self.source_size || len as u64 > available {
                return Err(Error::truncated(
                    &self.path,
                    offset,
                    len,
                    usize::try_from(available).unwrap_or(usize::MAX),
                ));
            }
        }
        Ok(())
    }

    /// Fills `buf` from `offset`; a file too short for the request is
    /// [`Error::Truncated`] with the offset and the sizes.
    pub fn read_into(&self, offset: u64, buf: &mut [u8]) -> Result<()> {
        #[cfg(feature = "portable-source")]
        self.validate_source_read(offset, buf.len())?;
        if let Some(slice) = self.slice_at(offset, buf.len()) {
            buf.copy_from_slice(slice);
            return Ok(());
        }
        #[cfg(feature = "portable-source")]
        if let Some(source) = &self.source {
            return source.read_exact_at(offset, buf).map_err(|source| {
                if source.kind() == std::io::ErrorKind::UnexpectedEof {
                    Error::truncated(&self.path, offset, buf.len(), 0)
                } else {
                    Error::Io { path: self.path.to_path_buf(), source }
                }
            });
        }
        let read = self.with_handle(|file| read_exact_at(file, buf, offset));
        match read {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                let len = self.len().unwrap_or(offset);
                let available = usize::try_from(len.saturating_sub(offset)).unwrap_or(usize::MAX);
                Err(Error::Truncated { path: self.path.to_path_buf(), offset, needed: buf.len(), available })
            }
            Err(source) => Err(Error::Io { path: self.path.to_path_buf(), source }),
        }
    }

    /// `len` bytes from `offset`. Callers bound `len` first.
    pub fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        #[cfg(feature = "portable-source")]
        self.validate_source_read(offset, len)?;
        if let Some(slice) = self.slice_at(offset, len) {
            return Ok(slice.to_vec());
        }
        let mut buf = vec![0; len];
        self.read_into(offset, &mut buf)?;
        Ok(buf)
    }

    /// Calls `read` with a handle of the file that no other reader uses now:
    /// a spare one, or one opened again from the file's own; the file's own
    /// when it cannot be opened again.
    #[cfg(windows)]
    fn with_handle<T>(&self, read: impl FnOnce(&File) -> std::io::Result<T>) -> std::io::Result<T> {
        #[cfg(feature = "portable-source")]
        let file = self.file.as_ref().ok_or_else(unsupported_io)?;
        #[cfg(not(feature = "portable-source"))]
        let file = &self.file;
        let spare = self.spare.lock().unwrap_or_else(|e| e.into_inner()).pop();
        let Some(handle) = spare.or_else(|| reopen(file).ok()) else { return read(file) };
        let result = read(&handle);
        let mut spare = self.spare.lock().unwrap_or_else(|e| e.into_inner());
        if spare.len() < SPARE_HANDLES {
            spare.push(handle);
        }
        result
    }

    /// Calls `read` with the file's handle, which readers share: reads at
    /// positions on it run at the same time.
    #[cfg(not(windows))]
    fn with_handle<T>(&self, read: impl FnOnce(&File) -> std::io::Result<T>) -> std::io::Result<T> {
        #[cfg(feature = "portable-source")]
        {
            read(self.file.as_ref().ok_or_else(unsupported_io)?)
        }
        #[cfg(not(feature = "portable-source"))]
        {
            read(&self.file)
        }
    }
}

#[cfg(any(feature = "portable-source", not(any(unix, windows))))]
fn unsupported_io() -> std::io::Error {
    std::io::ErrorKind::Unsupported.into()
}

/// The paths `stem` takes with each of `extensions` appended.
pub fn with_extensions(stem: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    extensions
        .iter()
        .map(|ext| {
            let mut s = stem.as_os_str().to_owned();
            s.push(ext);
            PathBuf::from(s)
        })
        .collect()
}

/// Reopens `file` from an already-open handle, keeping its file object.
///
/// Windows-only, and — before the `windows-latest` runner reached this tree —
/// never compiled anywhere: a `#[cfg(windows)]` function that no CI job built.
/// That is how a lint-clean Unix tree shipped a Windows build that did not
/// compile. Every line of it is now covered by the `windows-latest` job.
#[cfg(windows)]
#[allow(unsafe_code)] // ReOpenFile is the only way to get a second read handle.
fn reopen(file: &File) -> std::io::Result<File> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
    // A plain comment, not a doc comment: rustdoc does not document extern
    // blocks, and `///` there is an `unused_doc_comments` warning.
    unsafe extern "system" {
        fn ReOpenFile(original: RawHandle, access: u32, share: u32, flags: u32) -> RawHandle;
    }
    const GENERIC_READ: u32 = 0x8000_0000;
    // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, as `File::open`
    // shares a file.
    const SHARE_ALL: u32 = 0x7;
    // SAFETY: `file` holds its handle open for the whole call, and no flags
    // are asked for, so the new handle reads synchronously as `file`'s does.
    let handle = unsafe { ReOpenFile(file.as_raw_handle(), GENERIC_READ, SHARE_ALL, 0) };
    if handle as isize == -1 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the handle was just opened, and the file made from it is its
    // only owner.
    Ok(unsafe { File::from_raw_handle(handle) })
}

#[cfg(windows)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, offset) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}

#[cfg(not(any(unix, windows)))]
fn read_exact_at(_file: &File, _buf: &mut [u8], _offset: u64) -> std::io::Result<()> {
    Err(unsupported_io())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("cbvault-format-file-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[derive(Debug)]
    #[cfg(feature = "portable-source")]
    struct Memory(Vec<u8>);

    #[cfg(feature = "portable-source")]
    impl ReadAt for Memory {
        fn size(&self) -> u64 {
            self.0.len() as u64
        }

        fn read_exact_at(&self, offset: u64, destination: &mut [u8]) -> std::io::Result<()> {
            let start = usize::try_from(offset).map_err(|_| std::io::ErrorKind::UnexpectedEof)?;
            let end = start.checked_add(destination.len()).ok_or(std::io::ErrorKind::UnexpectedEof)?;
            let bytes = self.0.get(start..end).ok_or(std::io::ErrorKind::UnexpectedEof)?;
            destination.copy_from_slice(bytes);
            Ok(())
        }
    }

    #[derive(Debug)]
    #[cfg(feature = "portable-source")]
    struct Sparse {
        size: u64,
        broken: bool,
    }

    #[cfg(feature = "portable-source")]
    impl ReadAt for Sparse {
        fn size(&self) -> u64 {
            self.size
        }
        fn read_exact_at(&self, offset: u64, destination: &mut [u8]) -> std::io::Result<()> {
            if self.broken {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let end = offset.checked_add(destination.len() as u64).ok_or(std::io::ErrorKind::UnexpectedEof)?;
            if end > self.size {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            for (index, byte) in destination.iter_mut().enumerate() {
                *byte = (offset + index as u64) as u8;
            }
            Ok(())
        }
    }

    #[test]
    #[cfg(feature = "portable-source")]
    fn portable_reads_keep_64_bit_offsets_and_fail_closed() {
        let size = (1u64 << 32) + 1024;
        let file = DbFile::from_source("synthetic.sparse".into(), Arc::new(Sparse { size, broken: false }));
        assert_eq!(file.size().unwrap(), size);
        let mut buf = [7; 4];
        file.read_into((1u64 << 32) + 253, &mut buf).unwrap();
        assert_eq!(buf, [253, 254, 255, 0]);
        assert!(matches!(file.read_into(u64::MAX, &mut buf), Err(Error::Truncated { .. })));
        assert_eq!(buf, [253, 254, 255, 0]);
        assert!(matches!(file.read_into(size - 2, &mut buf), Err(Error::Truncated { available: 2, .. })));
        assert_eq!(buf, [253, 254, 255, 0]);
        let broken = DbFile::from_source("synthetic.broken".into(), Arc::new(Sparse { size, broken: true }));
        assert!(matches!(broken.read_into(0, &mut buf), Err(Error::Truncated { .. })));
        assert_eq!(buf, [253, 254, 255, 0]);
    }

    #[test]
    #[cfg(feature = "portable-source")]
    fn portable_rejects_huge_span_and_changed_source_before_provider_read() {
        #[derive(Debug)]
        struct Bounded(std::sync::atomic::AtomicU64);
        impl ReadAt for Bounded {
            fn size(&self) -> u64 {
                self.0.load(std::sync::atomic::Ordering::Relaxed)
            }
            fn max_read_span(&self) -> usize {
                16
            }
            fn read_exact_at(&self, _: u64, _: &mut [u8]) -> std::io::Result<()> {
                panic!("must not call source")
            }
            fn borrowed_bytes(&self) -> Option<&[u8]> {
                Some(&[1, 2, 3])
            }
        }
        let source = Arc::new(Bounded(std::sync::atomic::AtomicU64::new(u64::MAX)));
        let file = DbFile::from_source("bounded".into(), source.clone());
        assert!(file.as_slice().is_none(), "inconsistent borrowed view");
        assert!(matches!(file.read(0, usize::MAX), Err(Error::Io { .. })));
        source.0.store(10, std::sync::atomic::Ordering::Relaxed);
        assert!(matches!(file.size(), Err(Error::Io { .. })));
        let mut bytes = [4; 4];
        assert!(matches!(file.read_into(0, &mut bytes), Err(Error::Io { .. })));
        assert_eq!(bytes, [4; 4]);
    }

    #[test]
    #[cfg(feature = "portable-source")]
    fn portable_headers_reuse_classic_and_modern_validators() {
        let mut classic = vec![0; 92];
        classic[3..5].copy_from_slice(&46u16.to_be_bytes());
        let path = temp("classic-identity", &classic);
        let native = crate::cbh::Headers::open_path(path.clone()).unwrap();
        let portable =
            crate::cbh::Headers::from_file(DbFile::from_source("synthetic.cbh".into(), Arc::new(Memory(classic))))
                .unwrap();
        assert_eq!(native.records(), portable.records());
        let mut native_buf = [0; 46];
        let mut portable_buf = [0; 46];
        assert_eq!(
            native.read_records(1, 1, &mut native_buf).unwrap(),
            portable.read_records(1, 1, &mut portable_buf).unwrap()
        );
        assert_eq!(native_buf, portable_buf);
        drop(native);
        std::fs::remove_file(path).unwrap();

        let games = [crate::twocbh::testdata::header_record(0, 12, 0, (b"A", b"B"))];
        let modern = crate::twocbh::testdata::headers(&games, 0x22);
        let path = temp("modern-identity", &modern);
        let native = crate::twocbh::Headers::open_path(path.clone()).unwrap();
        let portable =
            crate::twocbh::Headers::from_file(DbFile::from_source("synthetic.2cbh".into(), Arc::new(Memory(modern))))
                .unwrap();
        assert_eq!(native.records(), portable.records());
        let mut native_buf = [0; 192];
        let mut portable_buf = [0; 192];
        assert_eq!(
            native.read_records(1, 1, &mut native_buf).unwrap(),
            portable.read_records(1, 1, &mut portable_buf).unwrap()
        );
        assert_eq!(native_buf, portable_buf);
        drop(native);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_at_positions() {
        let bytes: Vec<u8> = (0..=255u8).collect();
        let path = temp("positions", &bytes);
        let f = DbFile::open(path.clone()).unwrap();
        let mut buf = [0u8; 4];
        f.read_into(10, &mut buf).unwrap();
        assert_eq!(buf, [10, 11, 12, 13]);
        assert_eq!(f.len().unwrap(), 256);
        assert_eq!(f.size().unwrap(), 256);
        assert_eq!(f.read(254, 2).unwrap(), vec![254, 255]);
        drop(f);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_short_read_is_truncation_with_offset() {
        let path = temp("short", b"only ten b");
        let f = DbFile::open(path.clone()).unwrap();
        let e = f.read_into(6, &mut [0; 8]).unwrap_err();
        match e {
            Error::Truncated { offset, needed, available, .. } => {
                assert_eq!((offset, needed, available), (6, 8, 4));
            }
            other => panic!("expected Truncated, got {other}"),
        }
        drop(f);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_missing_file_is_an_io_error_with_path() {
        let path = std::env::temp_dir().join("cbvault-format-file-does-not-exist");
        let e = match DbFile::open(path) {
            Err(e) => e,
            Ok(_) => panic!("a file that does not exist must not open"),
        };
        assert!(matches!(e, Error::Io { .. }));
        assert_eq!(e.path(), Some(std::env::temp_dir().join("cbvault-format-file-does-not-exist").as_path()));
    }

    #[test]
    fn extension_paths_append_verbatim() {
        let stem = Path::new("/tmp/DB.mega");
        let paths = with_extensions(stem, &[".cbh", ".cbg"]);
        assert_eq!(paths, vec![PathBuf::from("/tmp/DB.mega.cbh"), PathBuf::from("/tmp/DB.mega.cbg")]);
    }
}
