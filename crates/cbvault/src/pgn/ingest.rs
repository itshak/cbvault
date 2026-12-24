//! Transactional persisted PGN ingestion parity harness comparing CBVault's legacy
//! [`crate::pgn::split_game_ranges`] path against [`pgnvault_core`] / [`pgnvault_driver`]
//! into the exact same writable [`pgnvault_driver::PgnDatabase`] workspace target.
//!
//! CBVault remains a read-only ChessBase (`.cbh`/`.2cbh`) reader; this module never
//! writes ChessBase binary files. Both [`PgnIngestEngine::LegacySplit`] and
//! [`PgnIngestEngine::PgnVaultNative`] validate every candidate record under identical
//! [`pgnvault_core::replay::ReplayConfig`], [`pgnvault_core::policy::ParseMode`], and
//! [`chessdb::record::Cancel`] policies BEFORE publishing a single durable generation
//! through [`pgnvault_driver::PgnDatabase`]'s lock-coordinated two-phase manifest commit
//! (`commit_batch` / `commit_bulk_batch` / `commit_bulk_idempotent`).
//!
//! Consequently, invalid input, cancellation, or pre-commit failures leave any
//! preexisting destination workspace intact and readable, and invalid records are never
//! written or counted as committed.

use std::fs::{self, File};
use std::path::Path;

use chessdb::query::Snapshot;
use chessdb::record::{Cancel, Error as RecordError};
use chessdb::write::{DurableBatchWriter, Mutation, MutationKey};
use pgnvault_core::policy::{ByteSpan, CoverageLevel, DiagnosticKind, ParseMode, RecordId, RecordStatus};
use pgnvault_core::scan::{RecordSpan, scan_partition};
use pgnvault_driver::record_map::build_indexed_record;
use pgnvault_driver::{DriverIngestConfig, PgnDatabase, validate_writable_record};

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

/// Summary receipt returned by [`ingest_pgn_to_workspace`],
/// [`ingest_pgn_bulk_to_workspace`], and [`ingest_pgn_idempotent_to_workspace`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgnIngestReport {
    /// Engine that executed the ingest.
    pub engine: PgnIngestEngine,
    /// Number of valid games newly committed by this ingest call (never includes
    /// rejected/invalid rows or preexisting records).
    pub games_committed: usize,
    /// Cumulative number of active games durably persisted in the target workspace
    /// after this call completes.
    pub total_games: usize,
    /// Number of candidate records rejected (non-zero in `Tolerant` mode; `Strict` mode
    /// fails closed with `Err` and leaves the destination unchanged).
    pub rejected_records: usize,
    /// Structured diagnostic messages recorded during scanning and record validation.
    pub diagnostics: Vec<String>,
    /// Final committed snapshot identity of the target workspace.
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
            for (idx, r) in ranges.into_iter().enumerate() {
                if idx & 255 == 0 {
                    cancel.check()?;
                }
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
                if rep.diagnostics.iter().any(|d| matches!(d.kind, DiagnosticKind::NulByte)) {
                    // Per PgnVault Erratum C4(c) / G09, NUL (0x00) aborts scanning in both Strict
                    // and Tolerant modes; fail closed identically to LegacySplit rather than
                    // silently committing a prefix with zero reported rejections.
                    return Err(RecordError::Corrupt("NUL byte (0x00) is forbidden in PGN input".into()));
                }
                if rep.diagnostics.iter().any(|d| matches!(d.kind, DiagnosticKind::BudgetExceeded(_))) {
                    return Err(RecordError::ResourceLimit);
                }
                // Any other fatal scanner stop left unconsumed input past the failure point;
                // fail closed instead of dropping trailing records silently.
                return Err(RecordError::Corrupt(format!("PGN scan failed: {:?}", rep.diagnostics)));
            }
            let mut out = Vec::with_capacity(part.records.len());
            for (idx, span) in part.records.into_iter().enumerate() {
                if idx & 255 == 0 {
                    cancel.check()?;
                }
                let s = span.trimmed_range.start as usize;
                let e = span.trimmed_range.end as usize;
                out.push((span.trimmed_range.start, span.trimmed_range.end, &input_pgn[s..e]));
            }
            Ok(out)
        }
    }
}

fn ingest_pgn_transactional_inner(
    input_pgn: &[u8],
    target_dir: &Path,
    engine: PgnIngestEngine,
    ingest: DriverIngestConfig,
    idempotency: Option<(Snapshot, MutationKey)>,
    use_bulk_commit: bool,
    cancel: &Cancel,
) -> Result<PgnIngestReport, RecordError> {
    cancel.check()?;
    fs::create_dir_all(target_dir).map_err(|e| RecordError::Io(format!("create target dir: {e}")))?;
    let base_pgn = target_dir.join("base.pgn");
    let ws_dir = target_dir.join("workspace");

    // Validate the destination workspace before parsing or writing anything so a corrupt
    // or locked destination fails early, and an existing valid workspace is opened cleanly.
    if !base_pgn.exists() {
        File::create(&base_pgn)
            .and_then(|f| f.sync_all())
            .map_err(|e| RecordError::Io(format!("create base.pgn: {e}")))?;
    }
    let mut db_ingest = ingest.clone();
    db_ingest.replay.parse_options.parse_mode = ParseMode::Strict;
    let db = PgnDatabase::open_with_workspace(&base_pgn, &ws_dir, db_ingest)?;
    let expected = idempotency.map_or_else(|| db.snapshot(), |(snap, _)| snap);

    let mut diagnostics = Vec::new();
    let slices = collect_candidate_slices(input_pgn, engine, &ingest, cancel, &mut diagnostics)?;

    let strict = ingest.replay.parse_options.parse_mode == ParseMode::Strict;
    // Always validate each individual candidate record strictly so an illegal move or
    // malformed annotation is rejected rather than silently truncated into a 0-ply game.
    // `Strict` mode fails closed on the first bad record (leaving preexisting state intact);
    // `Tolerant` mode skips bad records, increments `rejected_records`, and commits only valid ones.
    let mut per_record_replay = ingest.replay.clone();
    per_record_replay.parse_options.parse_mode = ParseMode::Strict;
    let mut mutations: Vec<Mutation> = Vec::with_capacity(slices.len());
    let mut rejected = 0usize;

    // Unified resource & representability policy across both engines (`LegacySplit` and
    // `PgnVaultNative`):
    // - Fatal operational errors (`Cancelled`, `ResourceLimit` / any `ResourceBudget` exceeded,
    //   and NUL `0x00`) ALWAYS fail closed across the entire ingest in both `Strict` and
    //   `Tolerant` modes, leaving any preexisting destination workspace untouched.
    // - Per-record parse/legality/durability-representability errors (including `Fact::Missing`
    //   result, `Score::BothLost`, illegal SAN, or malformed annotations) are preflighted via
    //   `validate_writable_record` BEFORE the single atomic commit: `Strict` fails closed,
    //   while `Tolerant` skips the bad record, records its diagnostic/rejection count, and
    //   commits all valid representable records in one atomic manifest generation.
    for (idx, (start, end, slice)) in slices.into_iter().enumerate() {
        if idx & 63 == 0 {
            cancel.check()?;
        }
        let span = RecordSpan {
            id: RecordId(idx as u64),
            preceding_gap: ByteSpan::new(start, start),
            trimmed_range: ByteSpan::new(start, end),
            status: RecordStatus::Incomplete,
            coverage: CoverageLevel::StructuralOnly,
        };
        let validated = build_indexed_record(slice, span, &per_record_replay)
            .and_then(|rec| validate_writable_record(&rec.playable, &per_record_replay).map(|()| rec));
        match validated {
            Ok(rec) => mutations.push(Mutation::InsertRecord(rec.playable)),
            Err(err @ (RecordError::Cancelled | RecordError::ResourceLimit)) => {
                diagnostics.push(format!("record {idx}: {err}"));
                return Err(err);
            }
            Err(err) => {
                diagnostics.push(format!("record {idx}: {err}"));
                rejected += 1;
                if strict {
                    // Fail closed before publishing anything: preexisting generation stays intact.
                    return Err(err);
                }
            }
        }
    }

    cancel.check()?;

    let prev_len = db.len();
    let snap = if let Some((exp, key)) = idempotency {
        let receipt = db.commit_bulk_idempotent(exp, key, mutations, cancel)?;
        receipt.snapshot
    } else if mutations.is_empty() {
        expected
    } else if use_bulk_commit || mutations.len() > db.max_batch_size().map_or(10_000, |n| n.get()) {
        // Single atomic durable generation (`gen-<G+1>.pgn` + atomic `manifest.v1` publish):
        // guarantees all-or-nothing persistence and avoids O(N^2) multi-batch rewrites.
        let receipt = db.commit_bulk_batch(expected, mutations, cancel)?;
        receipt.snapshot
    } else {
        let receipt = db.commit_batch(expected, mutations, cancel)?;
        receipt.snapshot
    };

    let total_games = db.len();
    let newly_committed = total_games.saturating_sub(prev_len);
    let workspace_bytes = dir_size_bytes(target_dir);
    Ok(PgnIngestReport {
        engine,
        games_committed: newly_committed,
        total_games,
        rejected_records: rejected,
        diagnostics,
        snapshot: snap,
        workspace_bytes,
    })
}

/// Ingest `input_pgn` through `engine` into a durable file-backed
/// [`pgnvault_driver::PgnDatabase`] workspace in a single atomic durable transaction.
///
/// The target directory holds an immutable `base.pgn` and `<target_dir>/workspace/`
/// (`manifest.v1` + `gen-<G>.pgn`), so reopening via
/// `PgnDatabase::open_with_workspace(target_dir.join("base.pgn"), target_dir.join("workspace"), ingest)`
/// recovers the exact committed games, `GameId`s, annotations, and snapshot identity.
/// On invalid input (in `Strict` mode), cancellation, or pre-commit failure, any
/// preexisting destination generation remains intact and readable.
pub fn ingest_pgn_to_workspace(
    input_pgn: &[u8],
    target_dir: &Path,
    engine: PgnIngestEngine,
    ingest: DriverIngestConfig,
    cancel: &Cancel,
) -> Result<PgnIngestReport, RecordError> {
    ingest_pgn_transactional_inner(input_pgn, target_dir, engine, ingest, None, false, cancel)
}

/// High-scale transactional persisted PGN ingestion into a file-backed
/// [`pgnvault_driver::PgnDatabase`] workspace using PgnVault's single atomic durable
/// two-phase manifest transaction (`commit_bulk_batch`).
///
/// Unlike an unvalidated raw file overwrite, every candidate record is validated under
/// `ingest` and `cancel` BEFORE `manifest.v1` is published: preexisting workspaces remain
/// readable on `Strict` errors or cancellation, and `Tolerant` mode commits only valid
/// records while reporting exact `rejected_records` and `diagnostics`.
pub fn ingest_pgn_bulk_to_workspace(
    input_pgn: &[u8],
    target_dir: &Path,
    engine: PgnIngestEngine,
    ingest: DriverIngestConfig,
    cancel: &Cancel,
) -> Result<PgnIngestReport, RecordError> {
    ingest_pgn_transactional_inner(input_pgn, target_dir, engine, ingest, None, true, cancel)
}

/// Idempotent transactional persisted PGN ingestion into a file-backed
/// [`pgnvault_driver::PgnDatabase`] workspace via `commit_bulk_idempotent`.
///
/// Replaying the same `key` with the same validated records returns the prior committed
/// snapshot without duplicating games; reusing `key` with different records fails with
/// [`RecordError::Conflict`].
pub fn ingest_pgn_idempotent_to_workspace(
    input_pgn: &[u8],
    target_dir: &Path,
    engine: PgnIngestEngine,
    ingest: DriverIngestConfig,
    expected: Snapshot,
    key: MutationKey,
    cancel: &Cancel,
) -> Result<PgnIngestReport, RecordError> {
    ingest_pgn_transactional_inner(input_pgn, target_dir, engine, ingest, Some((expected, key)), true, cancel)
}
