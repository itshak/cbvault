//! Running a [`GameDataQuery`]: the parallel header scan, then the ending
//! stage on the survivors.

use super::header::Compiled;
use super::{GameDataQuery, QueryError, QueryResult, ending};
use crate::bridge::{
    Database, SearchContext,
    search::{ranges_of, visit_query_ids},
};
use cbvault_chess::start::StartCache;
use cbvault_format::error::Error;

/// How to run a search.
#[derive(Clone, Copy, Default)]
pub struct SearchOptions<'a> {
    /// Worker threads; 0 or 1 searches on the calling thread.
    pub threads: usize,
    /// The first game number searched; 0 or 1 is the first game.
    pub first: u32,
    /// The last game number searched; 0 is the last game.
    pub last: u32,
    /// Polled between chunks; `true` stops the search with what it found so
    /// far, and [`Found::complete`] false.
    pub cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
}

/// What a search found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// The matching game numbers, ascending.
    pub ids: Vec<u32>,
    /// Header records scanned.
    pub records: u64,
    /// Games replayed by the ending stage.
    pub replayed: u64,
    /// Games the ending stage could not replay; they are not matches.
    pub failed: u64,
    /// Whether the search ran to the end, rather than being cancelled.
    pub complete: bool,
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
    let plan = QueryPlan::new(db, query)?;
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
        Ok(Self { db, compiled: Compiled::new(db, query)? })
    }

    /// Run with ordered, verified matches and bounded speculative chunks.
    pub fn execute(&self, context: &SearchContext, options: SearchOptions<'_>) -> QueryResult<Found> {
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
                let stats = self.chunk(first, last, &cancelled, |id| out.ids.push(id))?;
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
        cancelled: &impl Fn() -> bool,
        mut visit: impl FnMut(u32),
    ) -> Result<Found, Error> {
        let mut out = Found::default();
        let mut scratch = Vec::new();
        let mut cache = StartCache::new();
        let endings = self.compiled.endings;
        let (records, complete) = visit_query_ids(self.db, first, last, &self.compiled, cancelled, |id| {
            if endings.is_set() {
                if cancelled() {
                    return false;
                }
                out.replayed += 1;
                match ending::ending(self.db, id, &mut scratch, &mut cache) {
                    Some(end) if endings.accepts(end) => visit(id),
                    Some(_) => {}
                    None => out.failed += 1,
                }
            } else {
                visit(id);
            }
            true
        })?;
        out.records = records;
        out.complete = complete;
        Ok(out)
    }

    /// Count all matching records and retain only cumulative per-chunk counts.
    /// Reuse this plan for bounded pages, with only selected chunks revisited.
    pub fn prepare_pages(self, context: &SearchContext, options: SearchOptions<'_>) -> QueryResult<QueryPagePlan<'db>> {
        let cancelled = || options.cancelled.is_some_and(|f| f());
        let ranges = ranges_of(self.db, options.first, options.last);
        let mut ends = Vec::with_capacity(ranges.len());
        let mut stats = Found { complete: true, ..Found::default() };
        let mut count = 0;
        for wave in ranges.chunks(context.threads()) {
            if cancelled() {
                return Err(QueryError::Cancelled);
            }
            let parts = context.collect_ranges(self.db, wave, |&(first, last)| {
                let mut n = 0u64;
                let stats = self.chunk(first, last, &cancelled, |_| n += 1)?;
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
        let end = offset.saturating_add(limit as u64).min(self.count);
        let expected = end.saturating_sub(offset);
        let mut ids = Vec::with_capacity(expected as usize);
        if expected == 0 {
            return Ok(ids);
        }
        let first = self.ends.partition_point(|&n| n <= offset);
        let mut prefix = if first == 0 { 0 } else { self.ends[first - 1] };
        for (&(a, b), &chunk_end) in self.ranges[first..].iter().zip(&self.ends[first..]) {
            if prefix >= end {
                break;
            }
            if chunk_end > prefix {
                let mut rank = prefix;
                self.plan.chunk(a, b, &|| false, |id| {
                    if rank >= offset && rank < end {
                        ids.push(id);
                    }
                    rank += 1;
                })?;
                if rank != chunk_end {
                    return Err(Error::corrupt(self.plan.db.base(), 0, "query source changed").into());
                }
            }
            prefix = chunk_end;
        }
        if ids.len() as u64 != expected {
            return Err(Error::corrupt(self.plan.db.base(), 0, "incomplete query page").into());
        }
        Ok(ids)
    }
}
