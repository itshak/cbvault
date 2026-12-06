//! Running a [`GameDataQuery`]: the parallel header scan, then the replay
//! stage on the survivors.

use super::header::Compiled;
use super::{GameDataQuery, QueryError, QueryResult, ending};
use crate::bridge::{
    Database, EntityIdSet, Filter, SearchContext,
    search::{
        HeaderPredicate, SelectedReplay, ranges_of, ranges_sized, visit_filter_ids, visit_matching_ids,
        visit_matching_records, visit_query_ids, visit_query_records,
    },
};
use cbvault_format::error::Error;
use cbvault_format::game::{Head, RecordKind};

// Still traverse the requested header windows: the physical scan count,
// cancellation checkpoints and read errors retain their original contract.
struct RejectAll;
impl HeaderPredicate for RejectAll {
    #[inline(always)]
    fn accepts<H: Head>(&self, _: u32, _: &H) -> bool {
        false
    }
}

struct LiveTournamentOne(i64);
impl HeaderPredicate for LiveTournamentOne {
    #[inline(always)]
    fn accepts<H: Head>(&self, _: u32, h: &H) -> bool {
        h.kind() == RecordKind::Game && !h.is_deleted() && h.tournament() == self.0
    }
}

struct LiveTournamentSet<'a>(&'a EntityIdSet);
impl HeaderPredicate for LiveTournamentSet<'_> {
    #[inline(always)]
    fn accepts<H: Head>(&self, _: u32, h: &H) -> bool {
        h.kind() == RecordKind::Game && !h.is_deleted() && self.0.contains(h.tournament())
    }
}

struct LiveTournamentOneAndElo(i64, i32);
impl HeaderPredicate for LiveTournamentOneAndElo {
    #[inline(always)]
    fn accepts<H: Head>(&self, _: u32, h: &H) -> bool {
        if h.kind() != RecordKind::Game || h.is_deleted() || h.tournament() != self.0 {
            return false;
        }
        let (w, b) = h.elo();
        w >= self.1 || b >= self.1
    }
}

struct LiveTournamentSetAndElo<'a>(&'a EntityIdSet, i32);
impl HeaderPredicate for LiveTournamentSetAndElo<'_> {
    #[inline(always)]
    fn accepts<H: Head>(&self, _: u32, h: &H) -> bool {
        if h.kind() != RecordKind::Game || h.is_deleted() || !self.0.contains(h.tournament()) {
            return false;
        }
        let (w, b) = h.elo();
        w >= self.1 || b >= self.1
    }
}

pub use chessdb_core_poc::SearchOptions;
/// Native search membership and completion counters.
pub type Found = chessdb_core_poc::Membership<u32>;

// Optional static-dispatch trait directly on the native Database.
impl chessdb_core_poc::ReadSearch<GameDataQuery> for Database {
    type Id = u32;
    type Error = QueryError;
    #[inline]
    fn search(&self, q: &GameDataQuery, opts: SearchOptions<'_>) -> QueryResult<Found> {
        search_with(self, q, opts)
    }
}

/// Every game of `db` matching `query`, on `threads` threads.
pub fn search(db: &Database, query: &GameDataQuery, threads: usize) -> QueryResult<Found> {
    search_with(db, query, SearchOptions { threads, ..SearchOptions::default() })
}

/// [`search`] with every option.
pub fn search_with(db: &Database, query: &GameDataQuery, options: SearchOptions<'_>) -> QueryResult<Found> {
    let cancelled = || options.cancelled.is_some_and(|f| f());
    if cancelled() {
        return Ok(Found::default());
    }
    let context =
        SearchContext::new(options.threads).map_err(|e| Error::corrupt(db.base(), 0, format!("thread pool: {e}")))?;
    search_with_context(db, query, &context, options)
}

/// Native filter extension. The common query itself has no backend types.
pub fn search_with_filter(
    db: &Database,
    query: &GameDataQuery,
    filter: &Filter,
    options: SearchOptions<'_>,
) -> QueryResult<Found> {
    let cancelled = || options.cancelled.is_some_and(|f| f());
    if cancelled() {
        return Ok(Found::default());
    }
    let ctx =
        SearchContext::new(options.threads).map_err(|e| Error::corrupt(db.base(), 0, format!("thread pool: {e}")))?;
    let plan = match QueryPlan::new_with_filter(db, query, filter, &cancelled) {
        Ok(p) => p,
        Err(QueryError::Cancelled) => return Ok(Found::default()),
        Err(e) => return Err(e),
    };
    plan.execute(&ctx, options)
}

/// Run a query using an existing worker pool; context threads take precedence.
pub fn search_with_context(
    db: &Database,
    query: &GameDataQuery,
    context: &SearchContext,
    options: SearchOptions<'_>,
) -> QueryResult<Found> {
    let cancelled = || options.cancelled.is_some_and(|f| f());
    if cancelled() {
        return Ok(Found::default());
    }
    let plan = match QueryPlan::new_until(db, query, &cancelled) {
        Ok(plan) => plan,
        Err(QueryError::Cancelled) => return Ok(Found::default()),
        Err(e) => return Err(e),
    };
    plan.execute(context, options)
}

/// Compiled, reusable criteria bound to an immutable database.
pub struct QueryPlan<'db> {
    db: &'db Database,
    compiled: Compiled,
}

impl<'db> QueryPlan<'db> {
    /// Resolve names once; subsequent runs reuse resolved criteria.
    pub fn new(db: &'db Database, query: &GameDataQuery) -> QueryResult<Self> {
        Self::new_until(db, query, &|| false)
    }

    /// Compile a plan with cancellation during name resolution.
    pub fn new_until(db: &'db Database, query: &GameDataQuery, cancelled: &impl Fn() -> bool) -> QueryResult<Self> {
        Ok(Self { db, compiled: Compiled::new_until(db, query, cancelled, None)? })
    }

    /// Compile the legacy dialog plus a separate canonical Material page.
    /// Position and Material are independent record-level existential criteria.
    pub fn new_with_material(
        db: &'db Database,
        query: &GameDataQuery,
        material: &super::MaterialPage,
    ) -> QueryResult<Self> {
        if query.text_records {
            return Err(QueryError::Invalid("a guiding text has no material"));
        }
        if query.position.as_ref().is_some_and(|p| p.numbering != material.numbering) {
            return Err(QueryError::Invalid("Position and Material need the same move numbering"));
        }
        let mut plan = Self::new(db, query)?;
        plan.compiled.material = Some(super::material_page::MaterialPlan::new(material)?);
        Ok(plan)
    }

    /// A native resolved filter augments the portable query without copying it.
    pub fn new_with_filter(
        db: &'db Database,
        query: &GameDataQuery,
        filter: &Filter,
        cancelled: &impl Fn() -> bool,
    ) -> QueryResult<Self> {
        Ok(Self { db, compiled: Compiled::new_until(db, query, cancelled, Some(filter))? })
    }
    /// Run with ordered, verified matches and bounded speculative chunks.
    pub fn execute(&self, context: &SearchContext, options: SearchOptions<'_>) -> QueryResult<Found> {
        if options.cancelled.is_none() {
            let ranges = ranges_of(self.db, options.first, options.last);
            let mut total = Found { complete: true, ..Found::default() };
            if context.threads() == 1 {
                for (first, last) in ranges {
                    let part = self.chunk(first, last, None, |id| total.ids.push(id))?;
                    total.records += part.records;
                    total.replayed += part.replayed;
                    total.failed += part.failed;
                }
                return Ok(total);
            }
            // Bound speculative match buffers, but amortize pool scheduling.
            for wave in ranges.chunks(context.threads().saturating_mul(16)) {
                let parts = context.collect_ranges(self.db, wave, |&(first, last)| {
                    let mut ids = Vec::new();
                    let mut stats = self.chunk(first, last, None, |id| ids.push(id))?;
                    stats.ids = ids;
                    Ok(stats)
                })?;
                for mut part in parts {
                    total.records += part.records;
                    total.replayed += part.replayed;
                    total.failed += part.failed;
                    if total.ids.is_empty() {
                        total.ids = part.ids;
                    } else {
                        total.ids.append(&mut part.ids);
                    }
                }
            }
            return Ok(total);
        }
        let mut out = Found { complete: true, ..Found::default() };
        let complete = self.visit(context, options, |id| {
            out.ids.push(id);
        })?;
        out.records = complete.records;
        out.replayed = complete.replayed;
        out.failed = complete.failed;
        out.complete = complete.complete;
        Ok(out)
    }

    /// Stream confirmed IDs in order without materializing all results.
    /// Counters are returned in Found, whose IDs are empty for this method.
    pub fn visit(
        &self,
        context: &SearchContext,
        options: SearchOptions<'_>,
        mut deliver: impl FnMut(u32),
    ) -> QueryResult<Found> {
        let cancelled = || options.cancelled.is_some_and(|f| f());
        let ranges = ranges_of(self.db, options.first, options.last);
        let mut total = Found { complete: true, ..Found::default() };
        if cancelled() {
            total.complete = false;
            return Ok(total);
        }
        for wave in ranges.chunks(context.threads()) {
            if cancelled() {
                total.complete = false;
                break;
            }
            let parts = context.collect_ranges(self.db, wave, |&(first, last)| {
                let mut out = Found::default();
                let stats = self.chunk(first, last, options.cancelled, |id| out.ids.push(id))?;
                out.records = stats.records;
                out.replayed = stats.replayed;
                out.failed = stats.failed;
                out.complete = stats.complete;
                Ok(out)
            })?;
            for part in &parts {
                total.records += part.records;
                total.replayed += part.replayed;
                total.failed += part.failed;
            }
            for part in parts {
                for id in part.ids {
                    if cancelled() {
                        total.complete = false;
                        return Ok(total);
                    }
                    deliver(id);
                }
                if !part.complete || cancelled() {
                    total.complete = false;
                    return Ok(total);
                }
            }
        }
        Ok(total)
    }

    fn chunk(
        &self,
        first: u32,
        last: u32,
        cancel: Option<&(dyn Fn() -> bool + Sync)>,
        mut visit: impl FnMut(u32),
    ) -> Result<Found, Error> {
        let mut out = Found::default();
        let endings = self.compiled.endings;
        let pattern = self.compiled.position.as_ref();
        let material = self.compiled.material.as_ref();
        let replays = self.compiled.replays();
        if self.compiled.rejects_all() {
            if let Some(cancelled) = cancel {
                let (records, complete) = visit_query_ids(self.db, first, last, &RejectAll, cancelled, |_| true)?;
                out.records = records;
                out.complete = complete;
            } else {
                visit_matching_ids(self.db, first, last, &RejectAll, |_| {})?;
                out.records = u64::from(last - first) + 1;
                out.complete = true;
            }
            return Ok(out);
        }
        if cancel.is_none() {
            if replays {
                let mut replay = SelectedReplay::new(self.db);
                visit_matching_records(self.db, first, last, &self.compiled, |header| {
                    let id = header.id();
                    out.replayed += 1;
                    match ending::matches_replay(&mut replay, header, None, endings, pattern, material) {
                        Ok(Some(true)) => visit(id),
                        Ok(Some(false)) => {}
                        Ok(None) => out.failed += 1,
                        Err(_) => unreachable!("uncancellable replay"),
                    }
                })?;
            } else if let Some(filter) = self.compiled.simple_filter() {
                visit_filter_ids(self.db, first, last, &filter, visit)?;
            } else if let Some((ids, min_elo)) = self.compiled.simple_tournament() {
                match (ids.ids(), min_elo) {
                    (&[one], None) => visit_matching_ids(self.db, first, last, &LiveTournamentOne(one), visit)?,
                    (_, None) => visit_matching_ids(self.db, first, last, &LiveTournamentSet(ids), visit)?,
                    (&[one], Some(min)) => {
                        visit_matching_ids(self.db, first, last, &LiveTournamentOneAndElo(one, min), visit)?
                    }
                    (_, Some(min)) => {
                        visit_matching_ids(self.db, first, last, &LiveTournamentSetAndElo(ids, min), visit)?
                    }
                }
            } else {
                visit_matching_ids(self.db, first, last, &self.compiled, visit)?;
            }
            out.records = u64::from(last - first) + 1;
            out.complete = true;
            return Ok(out);
        }
        let cancelled = || cancel.is_some_and(|f| f());
        let mut replay = SelectedReplay::new(self.db);
        let (records, complete) = if !replays {
            visit_query_ids(self.db, first, last, &self.compiled, cancelled, |id| {
                visit(id);
                true
            })?
        } else {
            visit_query_records(self.db, first, last, &self.compiled, cancelled, |header| {
                let id = header.id();
                if cancelled() {
                    return false;
                }
                out.replayed += 1;
                match ending::matches_replay(&mut replay, header, cancel, endings, pattern, material) {
                    Ok(Some(true)) => visit(id),
                    Ok(Some(false)) => {}
                    Ok(None) => out.failed += 1,
                    Err(_) => return false,
                }
                true
            })?
        };
        out.records = records;
        out.complete = complete;
        Ok(out)
    }

    /// Count all matching records and retain only cumulative per-chunk counts.
    /// Reuse this plan for bounded pages, with only selected chunks revisited.
    pub fn prepare_pages(self, context: &SearchContext, options: SearchOptions<'_>) -> QueryResult<QueryPagePlan<'db>> {
        let cancelled = || options.cancelled.is_some_and(|f| f());
        // Keep concurrent positioned-read windows below 768 KiB even
        // when mmap falls back. The mapped path benefits from bounded pages too.
        let bytes_per_header = if self.db.generation() == crate::bridge::Generation::Classic { 46 } else { 192 };
        let batch = (768 * 1024 / context.threads().saturating_mul(bytes_per_header)).clamp(1, 8192) as u32;
        let ranges = ranges_sized(self.db, options.first, options.last, batch);
        let mut ends = Vec::with_capacity(ranges.len());
        let mut stats = Found { complete: true, ..Found::default() };
        let mut count = 0;
        for wave in ranges.chunks(context.threads().saturating_mul(if options.cancelled.is_none() { 8 } else { 1 })) {
            if cancelled() {
                return Err(QueryError::Cancelled);
            }
            let parts = context.collect_ranges(self.db, wave, |&(first, last)| {
                let mut n = 0u64;
                let stats = self.chunk(first, last, options.cancelled, |_| n += 1)?;
                Ok((n, stats))
            })?;
            for (n, part) in parts {
                if !part.complete || cancelled() {
                    return Err(QueryError::Cancelled);
                }
                count += n;
                ends.push(count);
                stats.records += part.records;
                stats.replayed += part.replayed;
                stats.failed += part.failed;
            }
        }
        if cancelled() {
            return Err(QueryError::Cancelled);
        }
        Ok(QueryPagePlan { plan: self, ranges, ends, stats, count })
    }
}

/// Bounded page plan: no all-match ID vector is retained. Source must remain
/// immutable. Final-position pages replay only the chunks intersecting the page.
pub struct QueryPagePlan<'db> {
    plan: QueryPlan<'db>,
    ranges: Vec<(u32, u32)>,
    ends: Vec<u64>,
    stats: Found,
    count: u64,
}

impl QueryPagePlan<'_> {
    /// Exact number of matches.
    pub fn count(&self) -> u64 {
        self.count
    }
    /// Work counters from the preparation scan (IDs are empty).
    pub fn stats(&self) -> &Found {
        &self.stats
    }
    /// Read a bounded, zero-based page of confirmed IDs.
    pub fn page(&self, offset: u64, limit: usize) -> QueryResult<Vec<u32>> {
        self.page_with_cancel(offset, limit, None)
    }

    /// A cancelled page is an error, never an incomplete page presented as exact.
    pub fn page_with_cancel(
        &self,
        offset: u64,
        limit: usize,
        cancel: Option<&(dyn Fn() -> bool + Sync)>,
    ) -> QueryResult<Vec<u32>> {
        let cancelled = || cancel.is_some_and(|f| f());
        if cancelled() {
            return Err(QueryError::Cancelled);
        }
        let end = offset.saturating_add(limit as u64).min(self.count);
        let expected = end.saturating_sub(offset);
        let mut ids = Vec::with_capacity(expected as usize);
        if expected == 0 {
            return Ok(ids);
        }
        let first = self.ends.partition_point(|&n| n <= offset);
        let mut prefix = if first == 0 { 0 } else { self.ends[first - 1] };
        for (&(a, b), &chunk_end) in self.ranges[first..].iter().zip(&self.ends[first..]) {
            if cancelled() {
                return Err(QueryError::Cancelled);
            }
            if prefix >= end {
                break;
            }
            if chunk_end > prefix {
                let mut rank = prefix;
                let stats = self.plan.chunk(a, b, cancel, |id| {
                    if rank >= offset && rank < end {
                        ids.push(id);
                    }
                    rank += 1;
                })?;
                if !stats.complete || cancelled() {
                    return Err(QueryError::Cancelled);
                }
                if rank != chunk_end {
                    return Err(Error::corrupt(self.plan.db.base(), 0, "query source changed").into());
                }
            }
            prefix = chunk_end;
        }
        if cancelled() {
            return Err(QueryError::Cancelled);
        }
        if ids.len() as u64 != expected {
            return Err(Error::corrupt(self.plan.db.base(), 0, "incomplete query page").into());
        }
        Ok(ids)
    }
}
