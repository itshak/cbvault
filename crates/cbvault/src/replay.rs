//! High-throughput parallel replay and verification across database games.

use std::path::Path;

use cbvault_chess::decode::{GameRef, MoveSink, NULL_MOVE, TreeStats, start_as_played, walk_from};
use cbvault_chess::start::Start;
use cbvault_format::cbh::{Batch, Headers, Wide};
use cbvault_format::file::DbFile;
use cbvault_format::game::RecordKind;
use gigachess::{Board, Move};
use rayon::prelude::*;

/// Statistics aggregated during replay and verification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReplayStats {
    /// Number of game records verified.
    pub games: u64,
    /// Number of guiding text records encountered.
    pub texts: u64,
    /// Number of analysis or unknown records.
    pub unknowns: u64,
    /// Number of deleted records.
    pub deleted: u64,
    /// Number of Chess960 games.
    pub chess960: u64,
    /// Number of setup (custom FEN) games.
    pub setups: u64,
    /// Total plies played across all branches/variations.
    pub total_plies: u64,
    /// Main-line plies played.
    pub main_plies: u64,
    /// Null moves played.
    pub null_moves: u64,
    /// En-passant captures played.
    pub en_passant: u64,
    /// Promotion captures played.
    pub promo_captures: u64,
    /// Promotion captures where target piece != promoted role.
    pub promo_captures_distinct: u64,
    /// Annotated games count.
    pub annotated: u64,
    /// Number of games/records that failed verification.
    pub failures: u64,
}

impl ReplayStats {
    /// Merges another `ReplayStats` into `self`.
    pub fn merge(&mut self, other: &Self) {
        self.games += other.games;
        self.texts += other.texts;
        self.unknowns += other.unknowns;
        self.deleted += other.deleted;
        self.chess960 += other.chess960;
        self.setups += other.setups;
        self.total_plies += other.total_plies;
        self.main_plies += other.main_plies;
        self.null_moves += other.null_moves;
        self.en_passant += other.en_passant;
        self.promo_captures += other.promo_captures;
        self.promo_captures_distinct += other.promo_captures_distinct;
        self.annotated += other.annotated;
        self.failures += other.failures;
    }
}

#[derive(Default)]
struct MoveCounter {
    null_moves: u64,
    en_passant: u64,
    promo_captures: u64,
    promo_captures_distinct: u64,
}

impl MoveSink for MoveCounter {
    #[inline(always)]
    fn play(&mut self, before: &Board, mv: u16, _main: bool) {
        if mv == NULL_MOVE {
            self.null_moves += 1;
            return;
        }
        let mv = Move::from_word(mv);
        let from_bit = 1u64 << mv.from().index();
        let to_bit = 1u64 << mv.to().index();
        // One bitboard test instead of a piece scan for the common pawn check.
        let pawn = before.piece_bb(before.turn(), gigachess::Role::Pawn) & from_bit != 0;
        if pawn && mv.from().file() != mv.to().file() && before.occupied() & to_bit == 0 {
            self.en_passant += 1;
        }
        if let Some(promo) = mv.promotion()
            && before.occupied() & to_bit != 0
            && before.occ_color(before.turn()) & to_bit == 0
        {
            // A promotion onto an enemy piece: capture counted when colors differ.
            self.promo_captures += 1;
            if let Some(target) = before.piece_at(mv.to())
                && target.role != promo
            {
                self.promo_captures_distinct += 1;
            }
        }
    }
    fn played(&mut self, _board: &Board) {}
    fn branch(&mut self) {}
    fn resume(&mut self) {}
}

// Keep the sequential/default large-corpus path unchanged. On smaller
// databases provide enough tasks for work stealing without forcing a large
// number of tiny reads. Explicit caller batch sizes always take precedence.
fn verification_batch(total: u32, threads: usize, requested: u32) -> u32 {
    if requested != 0 {
        return requested;
    }
    if threads <= 1 {
        return 8192;
    }
    let target = (threads as u64).saturating_mul(8);
    let per_task = u64::from(total).div_ceil(target).clamp(512, 8192) as u32;
    per_task.next_power_of_two()
}

/// Replays a database in parallel using Rayon work-stealing across `threads` workers.
///
/// If `threads` is 0 or 1, runs on a single thread. Otherwise runs across the Rayon
/// thread pool configured with `threads`.
/// A zero batch size chooses bounded adaptive task granularity; nonzero
/// values retain the exact caller-selected batch size. On damaged classic
/// databases, batch-open diagnostics reflect the selected chunk boundaries.
pub fn verify_parallel(
    base: &Path,
    threads: usize,
    batch_size: u32,
    failure_limit: usize,
) -> cbvault_format::error::Result<(ReplayStats, Vec<String>)> {
    // Explicit .cbh/.2cbh choices must survive into the verifier, even if
    // the same stem has both generations of source files.
    let generation = crate::bridge::generation_of(base);
    let stem = crate::bridge::stem_of(base);
    let base = stem.as_path();
    if generation == crate::bridge::Generation::Unknown
        && cbvault_format::twocbh::sibling(base, ".cbh").exists()
        && cbvault_format::twocbh::sibling(base, ".2cbh").exists()
    {
        return Err(cbvault_format::error::Error::corrupt(
            base,
            0,
            "both classic and 2CBH exist: pass an explicit .cbh or .2cbh path",
        ));
    }
    if generation == crate::bridge::Generation::TwoCbh {
        return verify_parallel_v2(base, threads, batch_size, failure_limit);
    }
    let headers = Headers::open(base)?;
    let cbg_path = base.with_extension("cbg");
    let cbg = DbFile::open(cbg_path)?;
    // One `.cbj` rule everywhere: skipped below 2^32 like the export path
    // (`Wide::open_auto`), enforced above it. `verify` used to ignore `.cbj`
    // entirely, so a `.cbj`/`.cbh` disagreement passed here and failed there.
    let wide = Wide::open_auto(base)?;
    let total = headers.records();

    let batch_size = verification_batch(total, threads, batch_size);
    let mut chunks = Vec::new();
    let mut id = 1u32;
    while id <= total {
        let last = id.saturating_add(batch_size - 1).min(total);
        chunks.push((id, last));
        if last == total {
            break;
        }
        id = last + 1;
    }

    let failures = crate::failures::FailureLog::new(failure_limit);

    let run_chunk = |(first, last): (u32, u32)| -> ReplayStats {
        let mut stats = ReplayStats::default();
        let mut counting = MoveCounter::default();
        let mut scratch = Vec::new();

        let batch = match Batch::open(&headers, &cbg, wide.as_ref(), first, last) {
            Ok(b) => b,
            Err(e) => {
                stats.failures += 1;
                failures.record(first, 0, || format!("batch open {first}..={last}: {e}"));
                return stats;
            }
        };

        for header in batch.iter_records() {
            let rec_id = header.id();

            if header.is_deleted() {
                stats.deleted += 1;
            }
            match header.kind() {
                RecordKind::Game => stats.games += 1,
                RecordKind::Text => {
                    stats.texts += 1;
                    continue;
                }
                RecordKind::Analysis | RecordKind::Unknown(_) => {
                    stats.unknowns += 1;
                    continue;
                }
            }

            let game = match batch.moves_of_ref(&header, &mut scratch) {
                Ok(g) => g,
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };

            if game.is_chess960() {
                stats.chess960 += 1;
            }
            let (at, annotation_at) = if let Some(w) = wide.as_ref() {
                match w.offsets(rec_id, (header.moves_offset(), header.annotations_offset())) {
                    Ok(offsets) => offsets,
                    Err(e) => {
                        stats.failures += 1;
                        failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                        continue;
                    }
                }
            } else {
                (u64::from(header.moves_offset()), u64::from(header.annotations_offset()))
            };
            let what = GameRef::at(rec_id, at);
            let is_setup = game.start_position().is_some();
            let start = if is_setup {
                match start_as_played(what, &game) {
                    Ok(s) => {
                        if matches!(s, Start::Setup(_)) {
                            stats.setups += 1;
                        }
                        s
                    }
                    Err(e) => {
                        stats.failures += 1;
                        failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                        continue;
                    }
                }
            } else {
                Start::Standard
            };

            let tree_stats: TreeStats = match walk_from(what, &game, &start, &mut counting) {
                Ok(s) => s,
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };
            stats.main_plies += u64::from(tree_stats.main_line_plies);
            stats.total_plies += u64::from(tree_stats.total_plies);
            if annotation_at != 0 {
                stats.annotated += 1;
            }
        }

        stats.null_moves += counting.null_moves;
        stats.en_passant += counting.en_passant;
        stats.promo_captures += counting.promo_captures;
        stats.promo_captures_distinct += counting.promo_captures_distinct;

        stats
    };

    let total_stats = if threads <= 1 {
        // Sequential single-threaded execution
        chunks.into_iter().map(run_chunk).fold(ReplayStats::default(), |mut acc, s| {
            acc.merge(&s);
            acc
        })
    } else {
        // Rayon parallel execution
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .map_err(|e| cbvault_format::error::Error::corrupt(base, 0, format!("thread pool creation failed: {e}")))?;

        pool.install(|| {
            chunks.into_par_iter().map(run_chunk).reduce(ReplayStats::default, |mut acc, s| {
                acc.merge(&s);
                acc
            })
        })
    };

    let failures = failures.finish();
    Ok((total_stats, failures))
}

fn verify_parallel_v2(
    base: &Path,
    threads: usize,
    batch_size: u32,
    failure_limit: usize,
) -> cbvault_format::error::Result<(ReplayStats, Vec<String>)> {
    let headers = cbvault_format::twocbh::Headers::open(base)?;
    let cbg_path = cbvault_format::twocbh::sibling(base, ".2cbg");
    let cbg = cbvault_format::twocbh::Segment::open(cbg_path)?;
    let total = headers.games();

    let batch_size = verification_batch(total, threads, batch_size);
    let mut chunks = Vec::new();
    let mut id = 1u32;
    while id <= total {
        let last = id.saturating_add(batch_size - 1).min(total);
        chunks.push((id, last));
        if last == total {
            break;
        }
        id = last + 1;
    }

    let failures = crate::failures::FailureLog::new(failure_limit);
    // A small bounded window removes most positioned frame reads on
    // sequential verification. Mapped readers bypass window allocation.
    let read_ahead = 64 * 1024;

    let run_chunk = |(first, last): (u32, u32)| -> ReplayStats {
        let mut stats = ReplayStats::default();
        let mut counting = MoveCounter::default();

        use cbvault_format::twocbh::{GameHeader, RECORD_SIZE};
        let mut frames = cbvault_format::twocbh::segment::SegmentReader::new(&cbg, read_ahead);
        let mut header_scratch = Vec::new();
        let count = last - first + 1;
        let offset = u64::from(first) * RECORD_SIZE as u64;
        // Bulk header reads with the same record-level recovery as the old
        // verifier. Limit the extra arena even for huge user-defined batches.
        let window = if count <= 8192 {
            let len = count as usize * RECORD_SIZE;
            if let Some(mapped) = headers.db_file().slice_at(offset, len) {
                Some(mapped)
            } else {
                header_scratch.resize(len, 0);
                match headers.read_records(first, count, &mut header_scratch) {
                    Ok(n) if n == count => Some(header_scratch.as_slice()),
                    _ => None,
                }
            }
        } else {
            None
        };
        let window = window.map(|bytes| bytes.as_chunks::<RECORD_SIZE>().0);
        for rec_id in first..=last {
            let header = match window
                .and_then(|w| w.get((rec_id - first) as usize))
                .map(|b| GameHeader::from_bytes(rec_id, b))
                .map_or_else(|| headers.record(rec_id), Ok)
            {
                Ok(h) => h,
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };

            if header.is_deleted() {
                stats.deleted += 1;
            }
            match header.kind() {
                RecordKind::Game => stats.games += 1,
                RecordKind::Text => {
                    stats.texts += 1;
                    continue;
                }
                RecordKind::Analysis | RecordKind::Unknown(_) => {
                    stats.unknowns += 1;
                    continue;
                }
            }

            let at = header.moves_offset();
            let seg_rec = match frames.record(at) {
                Ok(r) => r,
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };
            let game = match cbvault_format::twocbh::moves::GameMoves::from_record(cbg.path(), seg_rec.record()) {
                Ok(m) => m,
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };

            if game.is_chess960() {
                stats.chess960 += 1;
            }
            let what = cbvault_chess::decode::GameRef::at(rec_id, at);
            let start = match cbvault_chess::v2::decode_v2_start(&game) {
                Ok(s) => {
                    if matches!(s, Start::Setup(_)) {
                        stats.setups += 1;
                    }
                    s
                }
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };

            let tree_stats = match cbvault_chess::v2::walk_v2_from(what, &game, &start, &mut counting) {
                Ok(s) => s,
                Err(e) => {
                    stats.failures += 1;
                    failures.record(rec_id, 0, || format!("game {rec_id}: {e}"));
                    continue;
                }
            };
            stats.main_plies += u64::from(tree_stats.main_line_plies);
            stats.total_plies += u64::from(tree_stats.total_plies);
            if header.annotations_offset() != 0 {
                stats.annotated += 1;
            }
        }

        stats.null_moves += counting.null_moves;
        stats.en_passant += counting.en_passant;
        stats.promo_captures += counting.promo_captures;
        stats.promo_captures_distinct += counting.promo_captures_distinct;

        stats
    };

    let total_stats = if threads <= 1 {
        chunks.into_iter().map(run_chunk).fold(ReplayStats::default(), |mut acc, s| {
            acc.merge(&s);
            acc
        })
    } else {
        use rayon::prelude::*;
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .map_err(|e| cbvault_format::error::Error::corrupt(base, 0, format!("thread pool creation failed: {e}")))?;

        pool.install(|| {
            chunks.into_par_iter().map(run_chunk).reduce(ReplayStats::default, |mut acc, s| {
                acc.merge(&s);
                acc
            })
        })
    };

    let failures = failures.finish();
    Ok((total_stats, failures))
}

#[cfg(test)]
mod batch_policy_tests {
    use super::verification_batch;

    #[test]
    fn adaptive_batches_keep_small_workloads_parallel_and_large_ones_bounded() {
        assert_eq!(verification_batch(10_000, 4, 0), 512);
        assert_eq!(verification_batch(100_000, 4, 0), 4096);
        assert_eq!(verification_batch(1_000_000, 4, 0), 8192);
        assert_eq!(verification_batch(10_000, 1, 0), 8192);
        assert_eq!(verification_batch(10_000, 0, 0), 8192);
        assert_eq!(verification_batch(0, 4, 0), 512);
        assert_eq!(verification_batch(u32::MAX, usize::MAX, 0), 512);
        for requested in [1, 512, 8192, 32768, u32::MAX] {
            assert_eq!(verification_batch(10_000, 4, requested), requested);
        }
    }
}
