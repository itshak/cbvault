//! Persisted PGN ingestion parity harness comparing CBVault's legacy
//! [`crate::pgn::split_game_ranges`] path against [`pgnvault_core`] / [`pgnvault_driver`]
//! into the exact same writable [`pgnvault_driver::PgnDatabase`] workspace target.
//!
//! CBVault remains a read-only ChessBase (`.cbh`/`.2cbh`) reader; this module never
//! writes ChessBase binary files. Instead, both engines ingest identical PGN bytes under
//! identical [`pgnvault_core::replay::ReplayConfig`], [`pgnvault_core::policy::ParseMode`],
//! and [`chessdb::record::Cancel`] policies into the same file-backed durable
//! [`pgnvault_driver::PgnDatabase`] target so persisted readback, game order, `GameId`s,
//! full annotations, rejects/diagnostics, cancellation, and reopen recovery are compared
//! directly before any timing comparison.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use chessdb::query::Snapshot;
use chessdb::record::{Cancel, Error as RecordError};
use chessdb::write::{DurableBatchWriter, Mutation};
use pgnvault_core::policy::{ByteSpan, CoverageLevel, ParseMode, RecordId, RecordStatus};
use pgnvault_core::scan::{RecordSpan, scan_partition};
use pgnvault_driver::record_map::build_indexed_record;
use pgnvault_driver::{DriverIngestConfig, PgnDatabase};

/// PGN ingestion engine selector for equal-work persisted target comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PgnIngestEngine {
    /// CBVault's existing PGN range splitter (`crate::pgn::split_game_ranges`)
    /// coupled to the shared ForcePly record builder and writable target.
    LegacySplit,
    /// Native PgnVault scanner (`pgnvault_core::scan_partition`) coupled to the
    /// same ForcePly record builder and writable target.
    PgnVaultNative,
}

/// Summary receipt returned by [`ingest_pgn_to_workspace`] and [`ingest_pgn_bulk_to_workspace`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgnIngestReport {
    /// Engine that executed the ingest.
    pub engine: PgnIngestEngine,
    /// Number of valid games durably persisted in the target workspace.
    pub games_committed: usize,
    /// Number of records rejected (in `Tolerant` mode; in `Strict` mode the call fails closed).
    pub rejected_records: usize,
    /// Structured diagnostic messages recorded during ingest.
    pub diagnostics: Vec<String>,
    /// Final committed snapshot identity of the reopened/persisted workspace.
    pub snapshot: Snapshot,
    /// Total disk bytes stored in the target workspace directory.
    pub workspace_bytes: u64,
}

fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(path) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            sum = sum.saturating_add(dir_size_bytes(&p));
        } else if let Ok(m) = entry.metadata() {
            sum = sum.saturating_add(m.len());
        }
    }
    sum
}

/// Collect trimmed record slices from either [`PgnIngestEngine::LegacySplit`] or
/// [`PgnIngestEngine::PgnVaultNative`] under identical cancellation and parse-mode policy.
type CandidateSlice<'a> = (u64, u64, &'a [u8]);

fn collect_candidate_slices<'a>(
    input_pgn: &'a [u8],
    engine: PgnIngestEngine,
    ingest: &DriverIngestConfig,
    cancel: &Cancel,
    diagnostics: &mut Vec<String>,
) -> Result<Vec<CandidateSlice<'a>>, RecordError> {
    cancel.check()?;
    match engine {
        PgnIngestEngine::LegacySplit => {
            if input_pgn.contains(&0) {
                return Err(RecordError::Corrupt("NUL byte (0x00) is forbidden in PGN input".into()));
            }
            let ranges = crate::pgn::split_game_ranges(input_pgn);
            let mut out = Vec::with_capacity(ranges.len());
            for r in ranges {
                cancel.check()?;
                out.push((r.start as u64, r.end as u64, &input_pgn[r.start..r.end]));
            }
            Ok(out)
        }
        PgnIngestEngine::PgnVaultNative => {
            let (part, rep) = scan_partition(input_pgn, &ingest.replay.parse_options);
            cancel.check()?;
            for d in &rep.diagnostics {
                diagnostics.push(format!("{:?}: {}", d.kind, d.detail));
            }
            if !rep.decoder_verified {
                if rep.cancelled {
                    return Err(RecordError::Cancelled);
                }
                if rep
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, pgnvault_core::policy::DiagnosticKind::BudgetExceeded(_)))
                {
                    return Err(RecordError::ResourceLimit);
                }
                if ingest.replay.parse_options.parse_mode == ParseMode::Strict {
                    return Err(RecordError::Corrupt(format!("PGN scan failed: {:?}", rep.diagnostics)));
                }
            }
            let mut out = Vec::with_capacity(part.records.len());
            for span in part.records {
                cancel.check()?;
                let s = span.trimmed_range.start as usize;
                let e = span.trimmed_range.end as usize;
                out.push((span.trimmed_range.start, span.trimmed_range.end, &input_pgn[s..e]));
            }
            Ok(out)
        }
    }
}

/// Ingest `input_pgn` through `engine` into a durable file-backed
/// [`pgnvault_driver::PgnDatabase`] workspace using [`DurableBatchWriter::commit_batch`]
/// (chunked at `<= 10,000` records per batch).
///
/// The target directory is initialized with an empty immutable `base.pgn` and a
/// `<target_dir>/workspace/` holding `manifest.v1` + `gen-<G>.pgn`, so reopening via
/// `PgnDatabase::open_with_workspace(target_dir.join("base.pgn"), target_dir.join("workspace"), ingest)`
/// recovers the exact committed games, `GameId`s, annotations, and snapshot identity.
pub fn ingest_pgn_to_workspace(
    input_pgn: &[u8],
    target_dir: &Path,
    engine: PgnIngestEngine,
    ingest: DriverIngestConfig,
    cancel: &Cancel,
) -> Result<PgnIngestReport, RecordError> {
    cancel.check()?;
    fs::create_dir_all(target_dir).map_err(|e| RecordError::Io(format!("create target dir: {e}")))?;
    let base_pgn = target_dir.join("base.pgn");
    let ws_dir = target_dir.join("workspace");
    if !base_pgn.exists() {
        File::create(&base_pgn)
            .and_then(|f| f.sync_all())
            .map_err(|e| RecordError::Io(format!("create base.pgn: {e}")))?;
    }

    let mut diagnostics = Vec::new();
    let slices = collect_candidate_slices(input_pgn, engine, &ingest, cancel, &mut diagnostics)?;

    let strict = ingest.replay.parse_options.parse_mode == ParseMode::Strict;
    let mut mutations: Vec<Mutation> = Vec::with_capacity(slices.len());
    let mut rejected = 0usize;

    for (idx, (start, end, slice)) in slices.into_iter().enumerate() {
        cancel.check()?;
        let span = RecordSpan {
            id: RecordId(idx as u64),
            preceding_gap: ByteSpan::new(start, start),
            trimmed_range: ByteSpan::new(start, end),
            status: RecordStatus::Incomplete,
            coverage: CoverageLevel::StructuralOnly,
        };
        match build_indexed_record(slice, span, &ingest.replay) {
            Ok(rec) => mutations.push(Mutation::InsertRecord(rec.playable)),
            Err(err) => {
                diagnostics.push(format!("record {idx}: {err}"));
                rejected += 1;
                if strict {
                    return Err(err);
                }
            }
        }
    }

    cancel.check()?;
    let db = PgnDatabase::open_with_workspace(&base_pgn, &ws_dir, ingest)?;
    let mut snap = db.snapshot();
    let max_batch = db.max_batch_size().map_or(10_000, |n| n.get());

    for chunk in mutations.chunks(max_batch) {
        cancel.check()?;
        let receipt = db.commit_batch(snap, chunk.to_vec(), cancel)?;
        snap = receipt.snapshot;
    }

    let games_committed = db.len();
    let workspace_bytes = dir_size_bytes(target_dir);
    Ok(PgnIngestReport {
        engine,
        games_committed,
        rejected_records: rejected,
        diagnostics,
        snapshot: snap,
        workspace_bytes,
    })
}

/// High-scale (e.g. 1,000,000-game) persisted PGN ingestion into a file-backed
/// [`pgnvault_driver::PgnDatabase`] target without `O(N^2)` batch rewrites.
///
/// Both [`PgnIngestEngine::LegacySplit`] and [`PgnIngestEngine::PgnVaultNative`] slice
/// and validate `input_pgn` under identical `ingest` and `cancel` policies, write the
/// validated PGN atomically (`tmp` + `sync_all` + rename) to `<target_dir>/ingested.pgn`,
/// and open/verify it as a durable [`PgnDatabase`] workspace (`<target_dir>/workspace`).
pub fn ingest_pgn_bulk_to_workspace(
    input_pgn: &[u8],
    target_dir: &Path,
    engine: PgnIngestEngine,
    ingest: DriverIngestConfig,
    cancel: &Cancel,
) -> Result<PgnIngestReport, RecordError> {
    cancel.check()?;
    fs::create_dir_all(target_dir).map_err(|e| RecordError::Io(format!("create target dir: {e}")))?;

    let mut diagnostics = Vec::new();
    let slices = collect_candidate_slices(input_pgn, engine, &ingest, cancel, &mut diagnostics)?;

    let out_tmp = target_dir.join(format!("ingested.pgn.tmp.{}", std::process::id()));
    let out_final = target_dir.join("ingested.pgn");
    let ws_dir = target_dir.join("workspace");

    {
        let file = File::create(&out_tmp).map_err(|e| RecordError::Io(format!("create bulk ingest tmp: {e}")))?;
        let mut w = std::io::BufWriter::with_capacity(1 << 20, file);
        for (idx, (_, _, slice)) in slices.iter().enumerate() {
            if idx % 4096 == 0 {
                cancel.check()?;
            }
            if idx > 0 {
                w.write_all(b"\n\n").map_err(|e| RecordError::Io(format!("write separator: {e}")))?;
            }
            w.write_all(slice).map_err(|e| RecordError::Io(format!("write record: {e}")))?;
        }
        if !slices.is_empty() {
            w.write_all(b"\n").map_err(|e| RecordError::Io(format!("write trailing newline: {e}")))?;
        }
        w.flush().map_err(|e| RecordError::Io(format!("flush bulk ingest tmp: {e}")))?;
        w.into_inner()
            .map_err(|e| RecordError::Io(format!("unwrap bulk writer: {e}")))?
            .sync_all()
            .map_err(|e| RecordError::Io(format!("sync bulk ingest tmp: {e}")))?;
    }
    fs::rename(&out_tmp, &out_final).map_err(|e| RecordError::Io(format!("rename bulk ingested.pgn: {e}")))?;

    let db = PgnDatabase::open_with_workspace(&out_final, &ws_dir, ingest)?;
    let games_committed = db.len();
    let snap = db.snapshot();
    let workspace_bytes = dir_size_bytes(target_dir);

    Ok(PgnIngestReport { engine, games_committed, rejected_records: 0, diagnostics, snapshot: snap, workspace_bytes })
}
