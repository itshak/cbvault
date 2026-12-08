//! Native ChessDB query execution over classic CBH and 2CBH databases.
//! Header-first execution, selective native replay and borrowed annotation facts.
use super::names::{self, FoldedTable, Table};
use crate::bridge::{
    Database, GameHeaderRef,
    search::{HeaderPredicate, ranges_sized, visit_query_records},
};
use cbvault_format::{
    error::Error,
    game::{Eco, Head, ROUND_TEXT_BYTES, RecordKind, round_text},
};
use chessdb::query as q;
use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

/// Preserve underlying native read errors, alongside portable query errors.
#[derive(Debug)]
#[non_exhaustive]
pub enum NativeQueryError {
    /// Portable validation, capability, cancellation or cursor error.
    Contract(q::QueryError),
    /// Underlying native reader failure, preserving native details.
    Database(Error),
    /// Canonical owned-record or scoped read error.
    Logical(chessdb::record::Error),
}
impl From<q::QueryError> for NativeQueryError {
    fn from(e: q::QueryError) -> Self {
        Self::Contract(e)
    }
}
impl From<Error> for NativeQueryError {
    fn from(e: Error) -> Self {
        Self::Database(e)
    }
}
impl From<chessdb::record::Error> for NativeQueryError {
    fn from(e: chessdb::record::Error) -> Self {
        Self::Logical(e)
    }
}
impl chessdb::read::ClassifiedError for NativeQueryError {
    fn kind(&self) -> chessdb::read::ErrorKind {
        use chessdb::read::{ClassifiedError, ErrorKind as K};
        match self {
            Self::Contract(e) => ClassifiedError::kind(e),
            Self::Logical(e) => ClassifiedError::kind(e),
            Self::Database(e) => match e {
                Error::Io { .. } => K::Io,
                Error::MissingFile { .. } => K::Unavailable,
                Error::Corrupt { .. } | Error::Truncated { .. } | Error::Move { .. } => K::Corrupt,
                Error::WrongPassword { .. } => K::Invalid,
                Error::NoSuchGame { .. } => K::Missing,
            },
        }
    }
}
impl std::fmt::Display for NativeQueryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Contract(e) => write!(f, "{e}"),
            Self::Database(e) => write!(f, "{e}"),
            Self::Logical(e) => write!(f, "{e}"),
        }
    }
}
impl std::error::Error for NativeQueryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Contract(e) => Some(e),
            Self::Database(e) => Some(e),
            Self::Logical(e) => Some(e),
        }
    }
}
pub(super) type Result<T> = std::result::Result<T, NativeQueryError>;

fn new_diagnostics(header_only: bool) -> chessdb_exec::query::ExecutionDiagnostics {
    let mut d = chessdb_exec::query::ExecutionDiagnostics::default();
    d.header_only = header_only;
    d.annotation_payload_records = Some(0);
    d.annotation_topology_records = Some(0);
    d
}
/// Supported metadata fields, scope and sorts for this execution slice.
pub struct NativeCapabilities {
    twocbh: bool,
    witnesses: bool,
}
impl q::Capabilities for NativeCapabilities {
    fn eco_scheme(&self, scheme: q::EcoScheme) -> bool {
        scheme == q::EcoScheme::ChessBase
    }
    fn record_atom(&self, atom: &q::RecordAtom) -> bool {
        matches!(
            atom,
            q::RecordAtom::Metadata(_)
                | q::RecordAtom::Annotation(_)
                | q::RecordAtom::Exists(_)
                | q::RecordAtom::Terminal(_)
        )
    }
    fn board_atom(&self, atom: &q::BoardAtom) -> bool {
        matches!(
            atom,
            q::BoardAtom::Exact(_)
                | q::BoardAtom::Material(_)
                | q::BoardAtom::Fragment(_)
                | q::BoardAtom::RoleCount { .. }
                | q::BoardAtom::PawnMask { .. }
        )
    }
    fn variation_scope(&self, scope: q::VariationScope) -> bool {
        matches!(scope, q::VariationScope::Mainline | q::VariationScope::AllVariations)
    }
    fn projection(&self, projection: q::Projection) -> bool {
        if self.witnesses {
            matches!(projection, q::Projection::FirstWitnessPerClause | q::Projection::AllWitnesses)
        } else {
            projection == q::Projection::Ids
        }
    }
    fn annotation_inventory(&self) -> q::annotation::Inventory {
        q::annotation::Inventory::NativeSource
    }

    fn annotation(&self, p: &q::annotation::Predicate) -> bool {
        use q::annotation::{Criterion, Kind, Scope};
        matches!(p.scope, Scope::Any | Scope::Record | Scope::MainlineMove | Scope::VariationMove)
            && match &p.criterion {
                Criterion::Any | Criterion::Text { .. } | Criterion::WholeWord(_) | Criterion::Symbol(_) => true,
                Criterion::Kind(k) => matches!(
                    k,
                    Kind::Text
                        | Kind::Symbol
                        | Kind::ColoredSquare
                        | Kind::ColoredArrow
                        | Kind::Training
                        | Kind::Multimedia
                        | Kind::PawnStructure
                        | Kind::PiecePath
                        | Kind::CriticalPosition
                        | Kind::Medal
                        | Kind::Clock
                        | Kind::Evaluation
                ),
                _ => false,
            }
    }

    fn field(&self, f: q::Field) -> bool {
        if let q::Field::Rating(_, kind) = f {
            return kind == q::RatingKind::ELO;
        }
        // A classic header stores a capped move count, not exact plies.
        // Do not label that value as shared MainlinePlies.
        (self.twocbh
            && matches!(
                f,
                q::Field::TimeControl | q::Field::Text(q::TextField::AnalysisTitle | q::TextField::AnalysisAuthor)
            ))
            || matches!(
                f,
                q::Field::Text(
                    q::TextField::White
                        | q::TextField::Black
                        | q::TextField::WhiteLastName
                        | q::TextField::WhiteFirstName
                        | q::TextField::BlackLastName
                        | q::TextField::BlackFirstName
                        | q::TextField::Event
                        | q::TextField::Site
                        | q::TextField::Eco
                        | q::TextField::Round
                        | q::TextField::Annotator
                        | q::TextField::Source
                ) | q::Field::Number(q::NumberField::Year)
                    | q::Field::EcoCode
                    | q::Field::Date
                    | q::Field::Score
                    | q::Field::AwardMethod
                    | q::Field::ReportedCount(q::CountUnit::FullMoves)
            )
    }
    fn eligibility(&self, s: q::Eligibility) -> bool {
        matches!(
            s,
            q::Eligibility::Games
                | q::Eligibility::Analysis
                | q::Eligibility::GamesAndAnalysis
                | q::Eligibility::GuidingTexts
        )
    }
    fn sort(&self, s: q::Sort) -> bool {
        matches!(
            s,
            q::Sort::Id
                | q::Sort::YearAscending
                | q::Sort::YearDescending
                | q::Sort::WhiteEloDescending
                | q::Sort::BlackEloDescending
                | q::Sort::StrongestDescending
                | q::Sort::DateAscending
                | q::Sort::DateDescending
        )
    }
}
/// Cold-selected concrete scalar membership; all semantic facts use the
/// same canonical calendar and score projections as the general evaluator.
trait NativeScalarPredicate {
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth>;
}
struct NativeDate(chessdb::metadata::CompiledDateRange);
impl NativeScalarPredicate for NativeDate {
    #[inline]
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth> {
        let d = h.played_date();
        self.0.evaluate_parts(
            (d.year() != 0).then_some(d.year()),
            (d.month() != 0).then_some(d.month()),
            (d.day() != 0).then_some(d.day()),
        )
    }
}
struct NativeScore(q::Score);
impl NativeScalarPredicate for NativeScore {
    #[inline]
    fn evaluate<H: Head>(&self, h: H) -> q::Result<q::Truth> {
        match q::MetadataView::score(&ScalarFacts(h)) {
            q::Fact::Value(s) => Ok(q::Truth::known(s == self.0)),
            q::Fact::Missing => Ok(q::Truth::Unknown),
            q::Fact::Undecodable => Err(q::QueryError::Undecodable("metadata field")),
            q::Fact::Unsupported => Err(q::QueryError::Unsupported("metadata field")),
        }
    }
}
struct Eligible(q::Eligibility);
impl HeaderPredicate for Eligible {
    fn accepts<H: Head>(&self, _: u32, h: &H) -> bool {
        !h.is_deleted()
            && self.0.accepts(match h.kind() {
                RecordKind::Game => q::RecordKind::Game,
                RecordKind::Analysis => q::RecordKind::Analysis,
                RecordKind::Text => q::RecordKind::GuidingText,
                RecordKind::Unknown(_) => q::RecordKind::NonPlayable,
            })
    }
}
/// Session-local cursor identity. CBVault has no MVCC: callers must keep
/// source files immutable throughout the session. No persistent cursor,
/// external-write detection or cross-open snapshot equivalence is promised.
pub struct NativeQuerySession<'db> {
    db: &'db Database,
    snapshot: q::Snapshot,
    scoped_cancel: Option<&'db chessdb::record::Cancel>,
}
impl q::QueryPages for NativeQuerySession<'_> {
    fn capabilities(&self) -> impl q::Capabilities + '_ {
        self.capabilities()
    }
    fn page(&self, query: &q::Query, request: &q::PageRequest, cancel: q::Cancellation<'_>) -> Result<q::Page> {
        let cancelled = || self.read_cancel().check().is_err() || cancel.check().is_err();
        self.page(query, request, q::Cancellation(Some(&cancelled)))
    }
}
impl q::QueryWitnesses for NativeQuerySession<'_> {
    fn witness_capabilities(&self) -> impl q::Capabilities + '_ {
        self.witness_capabilities()
    }
    fn record_witnesses(
        &self,
        id: GameId,
        query: &q::Query,
        cancel: q::Cancellation<'_>,
    ) -> Result<Option<Vec<q::Witness>>> {
        let cancelled = || self.read_cancel().check().is_err() || cancel.check().is_err();
        self.record_witnesses(id, query, q::Cancellation(Some(&cancelled)))
    }
}
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
static SESSION_NAMESPACE: OnceLock<u64> = OnceLock::new();
impl<'db> NativeQuerySession<'db> {
    fn validate_scope(query: &q::Query) -> Result<()> {
        if query.eligibility() != q::Eligibility::GuidingTexts {
            return Ok(());
        }
        fn metadata_only(e: &q::Expr<q::RecordAtom>) -> bool {
            match e {
                q::Expr::Atom(a) => matches!(a, q::RecordAtom::Metadata(_)),
                q::Expr::All(v) | q::Expr::Any(v) => v.iter().all(metadata_only),
                q::Expr::Not(e) => metadata_only(e),
                _ => true,
            }
        }
        if !metadata_only(query.expression()) {
            return Err(q::QueryError::Unsupported("guiding texts have no playable board or move annotations").into());
        }
        Ok(())
    }
    /// Bind a new in-process query session to an immutable open database.
    pub fn new(db: &'db Database) -> Result<Self> {
        let serial = loop {
            let current = NEXT_SESSION.load(Ordering::Relaxed);
            let next = current.checked_add(1).ok_or(q::QueryError::ResourceLimit)?;
            if NEXT_SESSION.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed).is_ok() {
                break current;
            }
        };
        let mut source = [0; 16];
        // Prevent a serialized cursor from aliasing the first session of a
        // different process. RandomState supplies a process-random namespace;
        // the serial is unique within this process. This is not token authentication.
        let namespace =
            SESSION_NAMESPACE.get_or_init(|| RandomState::new().hash_one("CBVault query session namespace"));
        source[..8].copy_from_slice(&namespace.to_le_bytes());
        source[8..].copy_from_slice(&serial.to_le_bytes());
        Ok(Self { db, snapshot: q::Snapshot { source, generation: 0 }, scoped_cancel: None })
    }
    /// Live session identity for validating a portable cursor. A fresh
    /// session, even over the same files, is a different snapshot.
    pub fn snapshot(&self) -> q::Snapshot {
        self.snapshot
    }
    /// Semantic support, not a guarantee of indexed acceleration.
    pub fn capabilities(&self) -> NativeCapabilities {
        NativeCapabilities { twocbh: self.db.entity_source().as_twocbh().is_some(), witnesses: false }
    }
    /// Capabilities for single-record evidence rather than ID pagination.
    /// The shared Page type contains IDs, not witnesses.
    pub fn witness_capabilities(&self) -> NativeCapabilities {
        NativeCapabilities { witnesses: true, ..self.capabilities() }
    }
    /// Execute a validated query with bounded result storage. The initial
    /// temporal slice supports mainline and variation-local clauses; metadata-only
    /// queries never open the move file.
    pub fn page(&self, query: &q::Query, request: &q::PageRequest, cancel: q::Cancellation<'_>) -> Result<q::Page> {
        Ok(self.page_measured(query, request, cancel)?.page)
    }
    /// Execute the same native plan with observed header/replay record counts.
    pub fn page_measured(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        cancel.check()?;
        if query.projection() != q::Projection::Ids {
            return Err(q::QueryError::Unsupported("use record_witnesses for evidence").into());
        }
        // Select scalar execution once, outside the concrete native scan.
        if query.sort() == q::Sort::Id && query.eligibility() == q::Eligibility::Games {
            match query.expression() {
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Date(range))) => {
                    return self.native_scalar_page(
                        query,
                        request,
                        NativeDate(chessdb::metadata::CompiledDateRange::new(*range)?),
                        cancel,
                    );
                }
                q::Expr::Atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(score))) => {
                    return self.native_scalar_page(query, request, NativeScore(*score), cancel);
                }
                _ => (),
            }
        }
        let mut collector = chessdb_exec::query::PageCollector::new(self.snapshot, query, request)?;
        let resume = collector.ordered_resume_after();
        let first_id = if let Some(after) = resume {
            if after.0 >= u64::from(self.db.records()) {
                // Validate the query even if the cursor exhausts the range.
                Self::validate_scope(query)?;
                let plan = chessdb_exec::query::ReplayPlan::new(query, &self.capabilities())?;
                let mut diagnostics = new_diagnostics(!plan.needs_replay() && !query.references_annotations());
                diagnostics.resumed_id_scan = true;
                return Ok(chessdb_exec::query::MeasuredPage { page: collector.finish()?, diagnostics });
            }
            u32::try_from(after.0 + 1).map_err(|_| q::QueryError::ResourceLimit)?
        } else {
            1
        };
        let mut diagnostics = self.scan_ids(query, first_id, 0, cancel, |id, view| {
            collector.push(id, view)?;
            Ok(!collector.ordered_id_complete())
        })?;
        diagnostics.resumed_id_scan = resume.is_some();
        Ok(chessdb_exec::query::MeasuredPage { page: collector.finish()?, diagnostics })
    }
    fn native_scalar_page<P: NativeScalarPredicate>(
        &self,
        query: &q::Query,
        request: &q::PageRequest,
        predicate: P,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::MeasuredPage> {
        let prepared = request.prepare(self.snapshot, query, None)?;
        Self::validate_scope(query)?;
        q::validate_capabilities(query, &self.capabilities())?;
        let after = prepared.boundary().map(|k| k.id().0);
        let resume = if request.wants_total() { None } else { after };
        let first = resume.map_or(1, |id| id.saturating_add(1));
        let last = self.db.records();
        let mut d = new_diagnostics(true);
        d.resumed_id_scan = resume.is_some();
        let mut keys = Vec::with_capacity(request.limit());
        let mut more = false;
        let mut scratch = Vec::new();
        // The closure's predicate is monomorphized separately for the two
        // formats. No enum-wrapped GameHeaderRef or generic replay state.
        fn one<H: Head, P: NativeScalarPredicate>(
            h: H,
            p: &P,
            after: Option<u64>,
            request: &q::PageRequest,
            keys: &mut Vec<q::SortKey>,
            more: &mut bool,
            d: &mut chessdb_exec::query::ExecutionDiagnostics,
        ) -> Result<bool> {
            if !Eligible(q::Eligibility::Games).accepts(h.id(), &h) {
                return Ok(true);
            }
            d.eligible_headers += 1;
            if p.evaluate(h)? != q::Truth::Yes {
                d.header_rejected += 1;
                return Ok(true);
            }
            d.header_accepted += 1;
            d.matches += 1;
            let id = GameId(u64::from(h.id()));
            if !request.is_count_only() && after.is_none_or(|a| id.0 > a) {
                if keys.len() < request.limit() {
                    keys.push(q::SortKey::by_id(id));
                } else {
                    *more = true;
                }
            }
            Ok(!*more || request.wants_total())
        }
        if first <= u64::from(last) {
            'ranges: for (lo, hi) in ranges_sized(self.db, first as u32, last, 8192) {
                cancel.check()?;
                match self.db.header_source() {
                    crate::bridge::HeaderSource::Classic(_) => {
                        for h in self.db.record_batch(lo, hi)? {
                            if h.id().is_multiple_of(256) {
                                cancel.check()?;
                            }
                            if !one(h, &predicate, after, request, &mut keys, &mut more, &mut d)? {
                                break 'ranges;
                            }
                        }
                    }
                    crate::bridge::HeaderSource::TwoCbh(_) => {
                        let window = self.db.v2_header_window(lo, hi, &mut scratch)?;
                        for id in lo..=hi {
                            if id.is_multiple_of(256) {
                                cancel.check()?;
                            }
                            let h = window.get(id).ok_or(Error::NoSuchGame { id })?;
                            if !one(h, &predicate, after, request, &mut keys, &mut more, &mut d)? {
                                break 'ranges;
                            }
                        }
                    }
                }
            }
        }
        cancel.check()?;
        let page = prepared.finish_ordered(keys.into_iter(), more, request.wants_total().then_some(d.matches))?;
        Ok(chessdb_exec::query::MeasuredPage { page, diagnostics: d })
    }
    /// Exact complete ascending ID membership. Unlike a page, this
    /// intentionally materializes all matching IDs, without occurrences.
    /// Useful for equivalent-output comparisons and explicit bulk callers.
    pub fn search_ids(
        &self,
        query: &q::Query,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<GameId>, chessdb_exec::query::ExecutionDiagnostics)> {
        if query.sort() != q::Sort::Id || query.projection() != q::Projection::Ids {
            return Err(q::QueryError::Unsupported("complete ID search requires ID sort and ID projection").into());
        }
        if Self::scalar_metadata(query) {
            Self::validate_scope(query)?;
            let plan = chessdb_exec::query::CompiledMetadata::new(query, &self.capabilities())?;
            return self.scalar_range(&plan, query.eligibility(), 1, self.db.records(), None, cancel);
        }
        let mut ids = Vec::new();
        let diagnostics = self.scan_ids(query, 1, 0, cancel, |id, _| {
            ids.push(id);
            Ok(true)
        })?;
        Ok((ids, diagnostics))
    }
    fn scalar_metadata(query: &q::Query) -> bool {
        fn scalar(e: &q::Expr<q::RecordAtom>) -> bool {
            match e {
                q::Expr::True | q::Expr::False => true,
                q::Expr::Atom(q::RecordAtom::Metadata(m)) => m.fields().all(|f| {
                    matches!(
                        f,
                        q::Field::Number(_)
                            | q::Field::Date
                            | q::Field::EcoCode
                            | q::Field::Score
                            | q::Field::Rating(_, _)
                            | q::Field::ReportedCount(_)
                            | q::Field::AwardMethod
                    )
                }),
                q::Expr::All(v) | q::Expr::Any(v) => v.iter().all(scalar),
                q::Expr::Not(e) => scalar(e),
                _ => false,
            }
        }
        scalar(query.expression())
    }

    fn scalar_range(
        &self,
        plan: &chessdb_exec::query::CompiledMetadata,
        eligibility: q::Eligibility,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<GameId>, chessdb_exec::query::ExecutionDiagnostics)> {
        struct Scan<'a, 'c> {
            plan: &'a chessdb_exec::query::CompiledMetadata,
            eligible: Eligible,
            retain: Option<usize>,
            cancel: q::Cancellation<'c>,
            scratch: String,
            ids: Vec<GameId>,
            d: chessdb_exec::query::ExecutionDiagnostics,
        }
        impl Scan<'_, '_> {
            #[inline]
            fn visit<H: Head>(&mut self, h: H) -> Result<()> {
                if h.id().is_multiple_of(256) {
                    self.cancel.check()?;
                }
                if !self.eligible.accepts(h.id(), &h) {
                    return Ok(());
                }
                self.d.eligible_headers += 1;
                if self.plan.evaluate(&ScalarFacts(h), &mut self.scratch)? == q::Truth::Yes {
                    self.d.header_accepted += 1;
                    self.d.matches += 1;
                    if self.retain.is_none_or(|n| self.ids.len() < n) {
                        self.ids.push(GameId(u64::from(h.id())));
                    }
                } else {
                    self.d.header_rejected += 1;
                }
                Ok(())
            }
        }
        let mut scan = Scan {
            plan,
            eligible: Eligible(eligibility),
            retain,
            cancel,
            scratch: String::new(),
            ids: Vec::new(),
            d: new_diagnostics(true),
        };
        cancel.check()?;
        let mut bytes = Vec::new();
        for (lo, hi) in ranges_sized(self.db, first, last, 8192) {
            cancel.check()?;
            match self.db.header_source() {
                crate::bridge::HeaderSource::Classic(_) => {
                    for h in self.db.record_batch(lo, hi)? {
                        scan.visit(h)?;
                    }
                }
                crate::bridge::HeaderSource::TwoCbh(_) => {
                    let window = self.db.v2_header_window(lo, hi, &mut bytes)?;
                    for id in lo..=hi {
                        scan.visit(window.get(id).ok_or(Error::NoSuchGame { id })?)?;
                    }
                }
            }
        }
        cancel.check()?;
        Ok((scan.ids, scan.d))
    }

    /// Complete membership over an inclusive native record range, with bounded
    /// parallel workers and optionally bounded retained IDs. Diagnostics count
    /// the full range even when only the first N matching IDs are retained.
    /// No partial result is returned on cancellation or a required decode error.
    pub fn search_range(
        &self,
        query: &q::Query,
        context: &crate::bridge::SearchContext,
        first: u32,
        last: u32,
        retain: Option<usize>,
        cancel: q::Cancellation<'_>,
    ) -> Result<(Vec<GameId>, chessdb_exec::query::ExecutionDiagnostics)> {
        cancel.check()?;
        if query.sort() != q::Sort::Id || query.projection() != q::Projection::Ids {
            return Err(q::QueryError::Unsupported("bulk search requires ID sort and ID projection").into());
        }
        Self::validate_scope(query)?;
        let plan = chessdb_exec::query::ReplayPlan::new(query, &self.capabilities())?;
        let mut total = new_diagnostics(!plan.needs_replay() && !query.references_annotations());
        let first = first.max(1);
        let last = if last == 0 { self.db.records() } else { last.min(self.db.records()) };
        if first > last {
            return Ok((Vec::new(), total));
        }
        let scalar = if Self::scalar_metadata(query) {
            Some(chessdb_exec::query::CompiledMetadata::new(query, &self.capabilities())?)
        } else {
            None
        };
        let run = |lo, hi, retain| {
            if let Some(p) = &scalar {
                return self.scalar_range(p, query.eligibility(), lo, hi, retain, cancel);
            }
            let mut ids = Vec::new();
            let d = self.scan_ids(query, lo, hi, cancel, |id, _| {
                if retain.is_none_or(|limit| ids.len() < limit) {
                    ids.push(id);
                }
                Ok(true)
            })?;
            Ok((ids, d))
        };
        if context.threads() <= 1 {
            return run(first, last, retain);
        }
        // Name caches are shared; do not initialize a large per-record
        // view for scalar-only membership.
        if scalar.is_none() {
            drop(HeaderValues::new(self.db, query, cancel)?);
        }
        let workers = context.threads().min(u32::MAX as usize) as u32;
        let partitions = if plan.needs_replay() { workers.saturating_mul(8) } else { workers };
        let span = (last - first + 1).div_ceil(partitions).max(1024);
        let ranges = ranges_sized(self.db, first, last, span);
        let mut ids = Vec::new();
        for wave in ranges.chunks(context.threads().saturating_mul(2)) {
            let remaining = retain.map(|limit| limit.saturating_sub(ids.len()));
            let parts = context.collect_query_ranges(wave, |&(lo, hi)| run(lo, hi, remaining))?;
            for (part, d) in parts {
                let remaining = retain.map_or(usize::MAX, |limit| limit.saturating_sub(ids.len()));
                ids.extend(part.into_iter().take(remaining));
                total.eligible_headers += d.eligible_headers;
                total.header_accepted += d.header_accepted;
                total.header_rejected += d.header_rejected;
                total.replayed_records += d.replayed_records;
                *total.annotation_payload_records.get_or_insert(0) += d.annotation_payload_records.unwrap_or(0);
                *total.annotation_topology_records.get_or_insert(0) += d.annotation_topology_records.unwrap_or(0);
                total.matches += d.matches;
            }
        }
        cancel.check()?;
        Ok((ids, total))
    }
    fn scan_ids(
        &self,
        query: &q::Query,
        first_id: u32,
        last_id: u32,
        cancel: q::Cancellation<'_>,
        mut accept: impl FnMut(GameId, &View<'_, '_>) -> Result<bool>,
    ) -> Result<chessdb_exec::query::ExecutionDiagnostics> {
        cancel.check()?;
        Self::validate_scope(query)?;
        let plan = chessdb_exec::query::ReplayPlan::new(query, &self.capabilities())?;
        let mut diagnostics = new_diagnostics(!plan.needs_replay() && !query.references_annotations());
        let material = plan.material_existence();
        // Membership-only fragment/exact predicates need boards, not outgoing
        // edges. Never demand an irrelevant corrupt suffix to prove them.
        fn terminal(e: &q::Expr<q::RecordAtom>) -> bool {
            match e {
                q::Expr::Atom(q::RecordAtom::Terminal(_)) => true,
                q::Expr::All(xs) | q::Expr::Any(xs) => xs.iter().any(terminal),
                q::Expr::Not(x) => terminal(x),
                _ => false,
            }
        }
        let board_only = query.projection() == q::Projection::Ids
            && !plan.needs_variations()
            && !plan.has_material_bounds()
            && !terminal(query.expression());
        let mut values = HeaderValues::new(self.db, query, cancel)?;
        values.set_annotation_predicates(plan.annotation_predicates());
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let mut state = plan.state();
        let cancelled = || cancel.check().is_err();
        let mut stopped = false;
        for (first, last) in ranges_sized(self.db, first_id, last_id, 4096) {
            let mut error = None;
            let (_, complete) =
                visit_query_records(self.db, first, last, &Eligible(query.eligibility()), cancelled, |h| {
                    let result = (|| -> Result<bool> {
                        cancel.check()?;
                        values.with_view(h, |view, scratch| {
                            diagnostics.eligible_headers += 1;
                            let mut replayed = false;
                            let (matches, header_only) = if let Some(material) = &material {
                                replayed = true;
                                (replay_material(&mut replay, h, material, cancel)?, false)
                            } else if plan.needs_replay() {
                                let answer = plan.header_decision(view, scratch).or_else(|| {
                                    if !query.references_annotations() {
                                        return None;
                                    }
                                    let answer = plan.annotation_decision(view, scratch, 0);
                                    if answer.is_none() {
                                        // A speculative evaluation error must be retried only if the
                                        // final expression needs that fact, not leak out of the view.
                                        view.annotation_scratch.borrow_mut().error.take();
                                    }
                                    answer
                                });
                                if let Some(answer) = answer {
                                    (answer, !query.references_annotations())
                                } else {
                                    state.reset();
                                    replayed = true;
                                    if !plan.needs_variations() && query.projection() == q::Projection::Ids {
                                        replay_mainline_membership(&mut replay, h, &mut state, cancel, board_only)?;
                                    } else {
                                        replay_mainline(&mut replay, h, &mut state, cancel)?;
                                    }
                                    (state.finish(view, scratch)?.0 == q::Truth::Yes, false)
                                }
                            } else {
                                state.reset();
                                (state.finish(view, scratch)?.0 == q::Truth::Yes, !query.references_annotations())
                            };
                            let annotations = view.annotation_scratch.borrow();
                            diagnostics.replayed_records += u64::from(replayed);
                            *diagnostics.annotation_payload_records.get_or_insert(0) +=
                                u64::from(annotations.inspected);
                            *diagnostics.annotation_topology_records.get_or_insert(0) +=
                                u64::from(annotations.topology.ready && !annotations.topology.indices.is_empty());
                            if header_only {
                                if matches {
                                    diagnostics.header_accepted += 1;
                                } else {
                                    diagnostics.header_rejected += 1;
                                }
                            }
                            if matches {
                                diagnostics.matches += 1;
                                return accept(GameId(u64::from(view.header.id())), view);
                            }
                            Ok(true)
                        })
                    })();
                    match result {
                        Ok(v) => {
                            stopped = !v;
                            v
                        }
                        Err(e) => {
                            error = Some(e);
                            false
                        }
                    }
                })?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if stopped {
                break;
            }
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        cancel.check()?;
        Ok(diagnostics)
    }
    /// Exact first-mainline continuation statistics and a bounded ranked
    /// record page. Uses native headers and the selected replay decoder;
    /// no annotated game, variation tree or persistent aggregate cache.
    pub fn opening_page(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<chessdb_exec::query::ExplorerPage> {
        self.opening_mode(query, target, request, cancel, chessdb_exec::query::ExplorerOutput::Combined)
    }
    /// Exact continuation aggregates independent of ranking and pagination.
    pub fn opening_statistics(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningStatistics> {
        let selection = query.clone().with_sort(q::Sort::Id);
        Ok(self
            .opening_mode(
                &selection,
                target,
                &q::PageRequest::new(1)?,
                cancel,
                chessdb_exec::query::ExplorerOutput::Statistics,
            )?
            .into_statistics(&selection, target))
    }
    /// Exact explorer membership count, without rankings or score aggregation.
    pub fn opening_count(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        cancel: q::Cancellation<'_>,
    ) -> Result<u64> {
        let selection = query.clone().with_sort(q::Sort::Id);
        Ok(self
            .opening_mode(
                &selection,
                target,
                &q::PageRequest::count_only(),
                cancel,
                chessdb_exec::query::ExplorerOutput::Rows,
            )?
            .total)
    }
    /// Exact query membership count, without ranking or collecting witnesses.
    pub fn count(&self, query: &q::Query, cancel: q::Cancellation<'_>) -> Result<u64> {
        let selection = query.clone().with_sort(q::Sort::Id);
        if Self::scalar_metadata(&selection) {
            Self::validate_scope(&selection)?;
            let plan = chessdb_exec::query::CompiledMetadata::new(&selection, &self.capabilities())?;
            return Ok(self
                .scalar_range(&plan, selection.eligibility(), 1, self.db.records(), Some(0), cancel)?
                .1
                .matches);
        }
        self.page(&selection, &q::PageRequest::count_only(), cancel)?
            .exact_total
            .ok_or_else(|| q::QueryError::Backend("native query execution").into())
    }
    /// Bounded ranked first-occurrence rows with an optional exact total.
    pub fn opening_rows(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
    ) -> Result<q::OpeningRows> {
        Ok(self.opening_mode(query, target, request, cancel, chessdb_exec::query::ExplorerOutput::Rows)?.into_rows())
    }
    fn opening_mode(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
        cancel: q::Cancellation<'_>,
        output: chessdb_exec::query::ExplorerOutput,
    ) -> Result<chessdb_exec::query::ExplorerPage> {
        cancel.check()?;
        if query.eligibility() == q::Eligibility::GuidingTexts {
            return Err(q::QueryError::Unsupported("guiding texts have no opening position").into());
        }
        let mut collector = chessdb_exec::query::ExplorerCollector::new_mode(
            self.snapshot,
            query,
            target,
            request,
            &self.capabilities(),
            output,
        )?;
        let first_id = if let Some(after) = collector.ordered_resume_after() {
            if after.0 >= u64::from(self.db.records()) {
                return Ok(collector.finish()?);
            }
            u32::try_from(after.0 + 1).map_err(|_| q::QueryError::ResourceLimit)?
        } else {
            1
        };
        let mut values = HeaderValues::new(self.db, query, cancel)?;
        let mut replay = crate::bridge::search::SelectedReplay::new(self.db);
        let cancelled = || cancel.check().is_err();
        for (first, last) in ranges_sized(self.db, first_id, 0, 4096) {
            let mut error = None;
            let (_, complete) =
                visit_query_records(self.db, first, last, &Eligible(query.eligibility()), cancelled, |h| {
                    let result = values.with_view(h, |view, scratch| {
                        cancel.check()?;
                        if collector.matches_header(view, scratch)? {
                            let mut sink = OpeningSink { target, cancel, last: None, found: None, done: false, ply: 0 };
                            replay.walk_with_start(view.header, &mut sink, OpeningSink::start)?;
                            cancel.check()?;
                            sink.terminal();
                            if let Some((ply, next)) = sink.found {
                                collector.push(GameId(u64::from(view.header.id())), ply, next, view)?;
                            }
                        }
                        Ok(())
                    });
                    match result {
                        Ok(()) => !collector.ordered_id_complete(),
                        Err(e) => {
                            error = Some(e);
                            false
                        }
                    }
                })?;
            if let Some(e) = error {
                return Err(e);
            }
            cancel.check()?;
            if collector.ordered_id_complete() {
                break;
            }
            if !complete {
                return Err(q::QueryError::Backend("native query execution").into());
            }
        }
        cancel.check()?;
        Ok(collector.finish()?)
    }
    /// Visit borrowed logical annotations from one native record without
    /// replaying moves. Native attachment indices are retained until a
    /// canonical branch mapper is qualified. The callback is transient.
    /// This raw reader does not apply query eligibility; callers selecting
    /// records must enforce their explicit record scope.
    pub fn visit_annotations(
        &self,
        id: GameId,
        demand: q::annotation::Demand,
        scratch: &mut Vec<u8>,
        visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> Result<bool> {
        cancel.check()?;
        let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
        let h = self.db.header_ref(native)?;
        visit_native_annotations(
            self.db,
            &h,
            scratch,
            &mut AnnotationTopology::new(self.db),
            demand,
            false,
            visit,
            cancel,
        )
    }
    /// Visit borrowed annotations with canonical move paths and record-relative
    /// plies. Only the requested native attachment indices are replayed.
    /// Unmapped indices remain unresolved; initial-position identity is not
    /// inferred from record-level comments.
    pub fn visit_resolved_annotations(
        &self,
        id: GameId,
        demand: q::annotation::Demand,
        scratch: &mut Vec<u8>,
        visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> Result<bool> {
        cancel.check()?;
        let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
        let h = self.db.header_ref(native)?;
        visit_native_annotations(
            self.db,
            &h,
            scratch,
            &mut AnnotationTopology::new(self.db),
            demand,
            true,
            visit,
            cancel,
        )
    }
    /// Evaluate one eligible native record and return witnesses attributed
    /// to individual positive existential clauses. None means nonmembership,
    /// Some(empty) means membership without a positive witness.
    pub fn record_witnesses(
        &self,
        id: chessdb::GameId,
        query: &q::Query,
        cancel: q::Cancellation<'_>,
    ) -> Result<Option<Vec<q::Witness>>> {
        cancel.check()?;
        Self::validate_scope(query)?;
        let plan = chessdb_exec::query::ReplayPlan::new(query, &self.witness_capabilities())?;
        let native = u32::try_from(id).map_err(|_| q::QueryError::Invalid("record id outside native range"))?;
        let h = self.db.header_ref(native)?;
        if !Eligible(query.eligibility()).accepts(native, &h) {
            return Ok(None);
        }
        let mut values = HeaderValues::new(self.db, query, cancel)?;
        values.set_annotation_predicates(plan.annotation_predicates());
        let mut state = plan.state();
        let rejected = values.with_view(h, |view, scratch| Ok(plan.header_decision(view, scratch) == Some(false)))?;
        if rejected {
            return Ok(None);
        }
        if plan.needs_replay() {
            replay_mainline(&mut crate::bridge::search::SelectedReplay::new(self.db), h, &mut state, cancel)?;
        }
        cancel.check()?;
        values.with_view(h, |view, scratch| {
            let (truth, witnesses) = state.finish(view, scratch)?;
            Ok((truth == q::Truth::Yes).then(|| witnesses.to_vec()))
        })
    }
}
struct HeaderValues<'db, 'c> {
    db: &'db Database,
    cancel: q::Cancellation<'c>,
    annotation_scratch: std::cell::RefCell<AnnotationScratch<'db>>,
    annotation_predicates: Vec<chessdb_exec::annotation::Compiled>,
    players: Option<&'db FoldedTable>,
    tournaments: Option<&'db FoldedTable>,
    annotators: Option<&'db FoldedTable>,
    sources: Option<&'db FoldedTable>,
    flags: Option<&'db std::collections::BTreeMap<i64, u8>>,
    twocbh: bool,
    needs_eco: bool,
    needs_round: bool,
    white: String,
    black: String,
    annotator: String,
    author: String,
    scratch: String,
}
impl<'db, 'c> HeaderValues<'db, 'c> {
    fn new(db: &'db Database, query: &q::Query, cancel: q::Cancellation<'c>) -> Result<Self> {
        let mut flags = Fields::default();
        flags.visit(query.expression());
        let cancelled = || cancel.check().is_err();
        Ok(Self {
            db,
            cancel,
            annotation_scratch: std::cell::RefCell::new(AnnotationScratch::new(db)),
            annotation_predicates: Vec::new(),
            players: if flags.players { Some(names::cached(db, Table::Player, &cancelled)?) } else { None },
            tournaments: if flags.tournaments { Some(names::cached(db, Table::Tournament, &cancelled)?) } else { None },
            annotators: if query.references(q::Field::Text(q::TextField::Annotator)) {
                Some(names::cached(db, Table::Annotator, &cancelled)?)
            } else {
                None
            },
            sources: if query.references(q::Field::Text(q::TextField::Source)) {
                Some(names::cached(db, Table::Source, &cancelled)?)
            } else {
                None
            },
            flags: if query.references(q::Field::TimeControl) {
                Some(names::tournament_flags(db, &cancelled)?)
            } else {
                None
            },
            twocbh: db.entity_source().as_twocbh().is_some(),
            needs_eco: query.references(q::Field::Text(q::TextField::Eco)),
            needs_round: query.references(q::Field::Text(q::TextField::Round)),
            white: String::new(),
            black: String::new(),
            annotator: String::new(),
            author: String::new(),
            scratch: String::new(),
        })
    }
    fn set_annotation_predicates(&mut self, predicates: Vec<&chessdb_exec::annotation::Compiled>) {
        self.annotation_predicates = predicates.into_iter().cloned().collect();
        self.annotation_scratch.get_mut().truths.resize(self.annotation_predicates.len(), None);
    }
    fn with_view<R>(
        &mut self,
        h: GameHeaderRef<'_>,
        f: impl FnOnce(&View<'_, '_>, &mut String) -> Result<R>,
    ) -> Result<R> {
        let game = h.kind() == RecordKind::Game;
        let white_id = if game { h.white() } else { -1 };
        let black_id = if game { h.black() } else { -1 };
        let w = player(self.players, white_id, self.twocbh, &mut self.white);
        let b = player(self.players, black_id, self.twocbh, &mut self.black);
        let (white_last, white_first) = tournament(self.players, white_id, self.twocbh);
        let (black_last, black_first) = tournament(self.players, black_id, self.twocbh);
        let author =
            player(self.players, h.as_twocbh().map_or(-1, |v| v.analysis_author()), self.twocbh, &mut self.author);
        let (event, site) = tournament(self.tournaments, h.tournament(), self.twocbh);
        let annotator = player(self.annotators, h.annotator(), self.twocbh, &mut self.annotator);
        let source = self.sources.map_or(q::Fact::Unsupported, |t| {
            t.fields(h.source()).map_or_else(|| absent(h.source(), self.twocbh), |(title, _)| value(title))
        });
        let flags = self.flags.as_ref().map_or(q::Fact::Unsupported, |f| {
            f.get(&h.tournament()).copied().map_or_else(
                || if h.tournament() < 0 { q::Fact::Missing } else { q::Fact::Undecodable },
                q::Fact::Value,
            )
        });
        let eco = if self.needs_eco { h.eco().code_text() } else { None };
        let mut round = [0; ROUND_TEXT_BYTES];
        let round = if self.needs_round {
            let (r, s) = h.round();
            round_text(r, s, &mut round)
        } else {
            ""
        };
        self.annotation_scratch.get_mut().reset_record();
        let view = View {
            db: self.db,
            cancel: self.cancel,
            annotation_scratch: &self.annotation_scratch,
            annotation_predicates: &self.annotation_predicates,
            header: h,
            white: w,
            black: b,
            white_last,
            white_first,
            black_last,
            black_first,
            author,
            analysis_title: std::cell::OnceCell::new(),
            title_error_used: std::cell::Cell::new(false),
            event,
            site,
            annotator,
            source,
            flags,
            eco: eco.as_ref().and_then(|v| std::str::from_utf8(v).ok()),
            round,
        };
        let result = f(&view, &mut self.scratch);
        if result.is_err()
            && view.title_error_used.get()
            && let Some(Err(e)) = view.analysis_title.into_inner()
        {
            return Err(e.into());
        }
        if let Some(e) = self.annotation_scratch.get_mut().error.take() {
            return Err(e.into());
        }
        result
    }
}
use cbvault_chess::decode::MoveSink;
use chessdb::{GameId, OccurrenceRef};
use gigachess::Board;
/// Native decoder feeds the shared evaluator at each pre-move endpoint.
/// The terminal endpoint is emitted on resume/end, including empty lines.
// The outer Option distinguishes no occurrence from a terminal occurrence.
struct OpeningSink<'a, 'c> {
    target: &'a q::ExactPosition,
    cancel: q::Cancellation<'c>,
    last: Option<Board>,
    found: Option<(u32, Option<u16>)>,
    ply: u32,
    done: bool,
}
impl OpeningSink<'_, '_> {
    fn start(&mut self, b: &Board) -> bool {
        self.last = Some(*b);
        self.stopped()
    }
    fn terminal(&mut self) {
        if !self.done && self.found.is_none() && self.last.as_ref().is_some_and(|b| self.target.holds(b)) {
            self.found = Some((self.ply, None));
        }
    }
}
impl MoveSink for OpeningSink<'_, '_> {
    fn play(&mut self, b: &Board, mv: u16, _: bool) {
        if self.target.holds(b) {
            self.found = Some((self.ply, Some(mv)));
        }
    }
    fn played(&mut self, b: &Board) {
        self.ply += 1;
        self.last = Some(*b);
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.terminal();
        self.done = true;
    }
    fn stopped(&self) -> bool {
        self.done || self.found.is_some() || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        true
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

struct Branch {
    path: Vec<u32>,
    base: u32,
    prefix: Vec<q::Persistence>,
}
struct ReplaySink<'state, 'plan, 'cancel> {
    state: &'state mut chessdb_exec::query::ReplayState<'plan>,
    cancel: q::Cancellation<'cancel>,
    id: GameId,
    labels: Option<q::MoveLabels>,
    ply: u32,
    base: u32,
    path: Vec<u32>,
    last: Option<Board>,
    pending: Vec<Branch>,
    pre: Vec<q::Persistence>,
    at_root: bool,
    checkers: bool,
    variation_checkers: bool,
    done: bool,
    error: Option<q::QueryError>,
}
impl ReplaySink<'_, '_, '_> {
    fn start(&mut self, b: &Board) -> bool {
        self.labels = Some(q::MoveLabels::new(b));
        self.last = Some(*b);
        self.stopped()
    }
    fn endpoint(&mut self, b: Option<&Board>, next: Option<u16>) {
        if self.error.is_some() {
            return;
        }
        let endpoint = OccurrenceRef { game: self.id, variation: &self.path, ply: self.ply, next };
        let result = if self.at_root {
            self.at_root = false;
            self.state.branch_root(endpoint)
        } else {
            match (b, self.labels) {
                (Some(b), Some(labels)) => self.state.observe_native(b, labels, endpoint),
                _ => Err(q::QueryError::Backend("native query execution")),
            }
        };
        if let Err(e) = result {
            self.error = Some(e);
        }
    }
    fn terminal(&mut self) {
        if !self.done && !self.state.decided() {
            let b = self.last;
            self.endpoint(b.as_ref(), None);
        }
    }
}
impl MoveSink for ReplaySink<'_, '_, '_> {
    fn play(&mut self, b: &Board, mv: u16, _: bool) {
        self.endpoint(Some(b), Some(mv));
        // Decoder callbacks cannot skip a single branch without walking its
        // token stream. Only a mainline-only query may stop here.
        if !self.state.needs_variations()
            && self.labels.is_some_and(|labels| self.state.line_exhausted(labels, self.ply, false))
        {
            self.done = true;
        }
        if self.state.needs_variations() {
            self.state.save_prefix(&mut self.pre);
        }
    }
    fn played(&mut self, b: &Board) {
        if let Some(n) = self.ply.checked_add(1) {
            self.ply = n;
            self.last = Some(*b);
        } else {
            self.error = Some(q::QueryError::ResourceLimit);
        }
    }
    fn branch(&mut self) {
        if !self.state.needs_variations() {
            return;
        }
        let Some(base) = self.ply.checked_sub(1) else {
            self.error = Some(q::QueryError::Backend("native query execution"));
            return;
        };
        let Some(local) = base.checked_sub(self.base) else {
            self.error = Some(q::QueryError::Backend("native query execution"));
            return;
        };
        let Some(path) = crate::bridge::alternative_path(&self.path, local) else {
            self.error = Some(q::QueryError::ResourceLimit);
            return;
        };
        self.pending.push(Branch { path, base, prefix: self.pre.clone() });
    }
    fn resume(&mut self) {
        self.terminal();
        if !self.state.needs_variations() {
            self.done = true;
            return;
        }
        let Some(branch) = self.pending.pop() else {
            self.error = Some(q::QueryError::Backend("native query execution"));
            return;
        };
        if let Err(e) = self.state.restore_prefix(&branch.prefix) {
            self.error = Some(e);
            return;
        }
        self.path = branch.path;
        self.ply = branch.base;
        self.base = branch.base;
        self.last = None;
        self.at_root = true;
    }
    fn stopped(&self) -> bool {
        self.done || self.error.is_some() || self.cancel.check().is_err() || self.state.decided()
    }
    fn wants_checkers(&self) -> bool {
        self.checkers
    }
    fn wants_variation_caches(&self) -> bool {
        self.variation_checkers
    }
}

/// No occurrence collection or general Boolean lane bookkeeping for a
/// validated single material existential.
struct MaterialSink<'a, 'p, 'c> {
    plan: &'p chessdb_exec::query::MaterialExistence<'a>,
    state: Option<chessdb_exec::query::MaterialExistenceState<'a>>,
    cancel: q::Cancellation<'c>,
    ply: u32,
    last: Option<Board>,
    done: bool,
    overflow: bool,
}
impl MaterialSink<'_, '_, '_> {
    fn start(&mut self, b: &Board) -> bool {
        self.state = Some(self.plan.state(b));
        self.last = Some(*b);
        self.stopped()
    }
    fn terminal(&mut self) {
        if !self.done
            && let (Some(state), Some(b)) = (&mut self.state, &self.last)
        {
            state.observe(b, self.ply, None);
        }
    }
}
impl MoveSink for MaterialSink<'_, '_, '_> {
    fn play(&mut self, b: &Board, mv: u16, _: bool) {
        if let Some(state) = &mut self.state {
            state.observe(b, self.ply, Some(mv));
        }
    }
    fn played(&mut self, b: &Board) {
        if let Some(ply) = self.ply.checked_add(1) {
            self.ply = ply;
            self.last = Some(*b);
        } else {
            self.overflow = true;
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.terminal();
        self.done = true;
    }
    fn stopped(&self) -> bool {
        self.done || self.overflow || self.cancel.check().is_err() || self.state.as_ref().is_some_and(|s| s.done())
    }
    fn wants_checkers(&self) -> bool {
        false
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
fn replay_material(
    replay: &mut crate::bridge::search::SelectedReplay<'_>,
    h: GameHeaderRef<'_>,
    plan: &chessdb_exec::query::MaterialExistence<'_>,
    cancel: q::Cancellation<'_>,
) -> Result<bool> {
    let mut sink = MaterialSink { plan, state: None, cancel, ply: 0, last: None, done: false, overflow: false };
    replay.walk_with_start(h, &mut sink, MaterialSink::start)?;
    cancel.check()?;
    if sink.overflow {
        return Err(q::QueryError::ResourceLimit.into());
    }
    sink.terminal();
    Ok(sink.state.ok_or(q::QueryError::Backend("native query execution"))?.found())
}

// ID-only mainline execution needs neither a variation stack nor saved
// occurrence paths. Keep the shared replay evaluator, but avoid copying a
// terminal board for pure board membership and polling the same lanes twice.
struct MainlineMembership<'s, 'p, 'c> {
    state: &'s mut chessdb_exec::query::ReplayState<'p>,
    cancel: q::Cancellation<'c>,
    id: GameId,
    labels: Option<q::MoveLabels>,
    ply: u32,
    last: Option<Board>,
    board_only: bool,
    done: bool,
    error: Option<q::QueryError>,
}
impl MainlineMembership<'_, '_, '_> {
    fn start(&mut self, board: &Board) -> bool {
        self.labels = Some(q::MoveLabels::new(board));
        if self.board_only {
            self.observe(board, None);
        } else {
            self.last = Some(*board);
        }
        self.stopped()
    }
    #[inline]
    fn observe(&mut self, board: &Board, next: Option<u16>) {
        if self.done || self.error.is_some() {
            return;
        }
        let labels = self.labels.expect("initialized native start");
        if let Err(e) = self.state.observe_native(
            board,
            labels,
            OccurrenceRef { game: self.id, variation: &[], ply: self.ply, next },
        ) {
            self.error = Some(e);
            return;
        }
        let at = if self.board_only { self.ply.saturating_add(1) } else { self.ply };
        self.done = self.state.line_exhausted(labels, at, false);
    }
    fn terminal(&mut self) {
        if !self.board_only
            && !self.done
            && let Some(board) = self.last
        {
            self.observe(&board, None);
        }
        self.done = true;
    }
}
impl MoveSink for MainlineMembership<'_, '_, '_> {
    #[inline]
    fn play(&mut self, board: &Board, mv: u16, _: bool) {
        if !self.board_only {
            self.observe(board, Some(mv));
        }
    }
    #[inline]
    fn played(&mut self, board: &Board) {
        if self.done || self.error.is_some() {
            return;
        }
        let Some(ply) = self.ply.checked_add(1) else {
            self.error = Some(q::QueryError::ResourceLimit);
            return;
        };
        self.ply = ply;
        if self.board_only {
            self.observe(board, None);
        } else {
            self.last = Some(*board);
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        self.terminal();
    }
    #[inline]
    fn stopped(&self) -> bool {
        self.done || self.error.is_some() || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        self.state.needs_checkers()
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
fn replay_mainline_membership(
    replay: &mut crate::bridge::search::SelectedReplay<'_>,
    h: GameHeaderRef<'_>,
    state: &mut chessdb_exec::query::ReplayState<'_>,
    cancel: q::Cancellation<'_>,
    board_only: bool,
) -> Result<()> {
    let mut sink = MainlineMembership {
        state,
        cancel,
        id: GameId(u64::from(h.id())),
        labels: None,
        ply: 0,
        last: None,
        board_only,
        done: false,
        error: None,
    };
    replay.walk_with_start(h, &mut sink, MainlineMembership::start)?;
    cancel.check()?;
    sink.terminal();
    if let Some(e) = sink.error {
        return Err(e.into());
    }
    Ok(())
}

fn replay_mainline(
    replay: &mut crate::bridge::search::SelectedReplay<'_>,
    h: GameHeaderRef<'_>,
    state: &mut chessdb_exec::query::ReplayState<'_>,
    cancel: q::Cancellation<'_>,
) -> Result<()> {
    let checkers = state.needs_checkers();
    let variation_checkers = state.needs_variation_checkers();
    let mut sink = ReplaySink {
        state,
        cancel,
        id: GameId(u64::from(h.id())),
        labels: None,
        ply: 0,
        base: 0,
        path: Vec::new(),
        last: None,
        pending: Vec::new(),
        pre: Vec::new(),
        at_root: false,
        checkers,
        variation_checkers,
        done: false,
        error: None,
    };
    replay.walk_with_start(h, &mut sink, ReplaySink::start)?;
    cancel.check()?;
    sink.terminal();
    if let Some(e) = sink.error {
        return Err(e.into());
    }
    Ok(())
}

#[derive(Default)]
struct Fields {
    players: bool,
    tournaments: bool,
}
impl Fields {
    fn visit(&mut self, e: &q::Expr<q::RecordAtom>) {
        match e {
            q::Expr::All(v) | q::Expr::Any(v) => {
                for x in v {
                    self.visit(x);
                }
            }
            q::Expr::Not(x) => self.visit(x),
            q::Expr::Atom(q::RecordAtom::Metadata(m)) => {
                let field = match m {
                    q::MetadataAtom::Text { field, .. } => Some(*field),
                    q::MetadataAtom::Missing(q::Field::Text(f)) | q::MetadataAtom::Present(q::Field::Text(f)) => {
                        Some(*f)
                    }
                    _ => None,
                };
                match field {
                    Some(
                        q::TextField::White
                        | q::TextField::Black
                        | q::TextField::WhiteLastName
                        | q::TextField::WhiteFirstName
                        | q::TextField::BlackLastName
                        | q::TextField::BlackFirstName
                        | q::TextField::AnalysisAuthor,
                    ) => self.players = true,
                    Some(q::TextField::Event | q::TextField::Site) => self.tournaments = true,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
fn value(s: &str) -> q::Fact<&str> {
    if s.is_empty() { q::Fact::Missing } else { q::Fact::Value(s) }
}
/// Classic fixed-layout enumeration skips blank/deleted names. In 2CBH
/// a positive slot absent from the decoded cache can be malformed;
/// distinguish that uncertainty from an explicitly absent negative ID.
fn absent(id: i64, twocbh: bool) -> q::Fact<&'static str> {
    if id < 0 || !twocbh { q::Fact::Missing } else { q::Fact::Undecodable }
}
fn player<'a>(table: Option<&FoldedTable>, id: i64, twocbh: bool, out: &'a mut String) -> q::Fact<&'a str> {
    let Some(table) = table else { return q::Fact::Unsupported };
    let Some((last, first)) = table.fields(id) else { return absent(id, twocbh) };
    out.clear();
    out.push_str(last);
    if !first.is_empty() {
        if !last.is_empty() {
            out.push_str(", ");
        }
        out.push_str(first);
    }
    value(out)
}
fn tournament(table: Option<&FoldedTable>, id: i64, twocbh: bool) -> (q::Fact<&str>, q::Fact<&str>) {
    let Some(table) = table else { return (q::Fact::Unsupported, q::Fact::Unsupported) };
    match table.fields(id) {
        Some((title, place)) => (value(title), value(place)),
        None => (absent(id, twocbh), absent(id, twocbh)),
    }
}
fn annotation_error(e: &Error) -> q::QueryError {
    match e {
        Error::Io { .. } => q::QueryError::Backend("native query execution"),
        _ => q::QueryError::Undecodable("native annotation record"),
    }
}
/// Emit one borrowed logical annotation. A path is supplied only after
/// successful selective resolution; unresolved indices stay explicit.
fn emit_annotation_values(
    fact: crate::bridge::AnnotationFact<'_>,
    demand: q::annotation::Demand,
    mut visit: impl FnMut(
        q::annotation::Value<'_>,
        q::annotation::Placement,
        q::annotation::NativeProvenance<'_>,
    ) -> q::Result<()>,
    cancel: q::Cancellation<'_>,
) -> q::Result<()> {
    use crate::bridge::{AnnotationAttachment, Generation};
    use cbvault_format::game::annotations::{Annotation as A, Kind as K, decode};
    use q::annotation::{Kind, NativeProvenance, Placement, Value};
    let position = match fact.attachment {
        AnnotationAttachment::Record => -1,
        AnnotationAttachment::StoredMove(index) => {
            i32::try_from(index).map_err(|_| q::QueryError::Undecodable("annotation attachment"))?
        }
    };
    let (format, item_base) = match fact.generation {
        Generation::Classic => ("CBH", 0),
        Generation::TwoCbh => ("2CBH", cbvault_format::twocbh::bytes::FRAME_HEADER as u64),
        Generation::Unknown => return Err(q::QueryError::Undecodable("annotation generation")),
    };
    let offset = fact
        .record_offset
        .checked_add(item_base)
        .and_then(|base| base.checked_add(u64::from(fact.item_offset)))
        .ok_or(q::QueryError::ResourceLimit)?;
    cancel.check()?;
    // Keep the old attachment range check even on the scope-only path.
    let _ = position;
    let mut emit = |value, code, placement| visit(value, placement, NativeProvenance::new(format, code, offset));
    match fact.annotation {
        A::Text { before, text, .. } => {
            let code = if before { 0x82 } else { 2 };
            let placement = if before { Placement::Before } else { Placement::After };
            if demand.text {
                let decoded;
                let t = if let Ok(t) = std::str::from_utf8(text) {
                    t
                } else {
                    decoded = decode(text);
                    &decoded
                };
                emit(Value::Text(t), code, placement)?;
            } else {
                emit(Value::Kind(Kind::Text), code, placement)?;
            }
        }
        A::Symbols { on_move, on_position, prefix } => {
            if demand.symbols {
                let nags = [u16::from(on_move), u16::from(on_position), u16::from(prefix)];
                emit(Value::Symbols(&nags), 3, Placement::Unspecified)?;
            } else {
                emit(Value::Kind(Kind::Symbol), 3, Placement::Unspecified)?;
            }
        }
        A::Squares(_) => emit(Value::Kind(Kind::ColoredSquare), 4, Placement::Unspecified)?,
        A::Arrows(_) => emit(Value::Kind(Kind::ColoredArrow), 5, Placement::Unspecified)?,
        A::Other { code, .. } => emit(
            match K::of(code) {
                K::Training => Value::Kind(Kind::Training),
                K::Sound | K::Picture | K::Video | K::VideoStreamTime => Value::Kind(Kind::Multimedia),
                K::PawnStructure => Value::Kind(Kind::PawnStructure),
                K::PiecePath => Value::Kind(Kind::PiecePath),
                K::CriticalPosition => Value::Kind(Kind::CriticalPosition),
                K::Medal => Value::Kind(Kind::Medal),
                K::ClockWhite | K::ClockBlack | K::TimeSpent => Value::Kind(Kind::Clock),
                K::ComputerEvaluation | K::Evaluations => Value::Kind(Kind::Evaluation),
                K::Other(_) => Value::Opaque,
                _ => Value::OtherKnown,
            },
            code,
            Placement::Unspecified,
        )?,
    }
    Ok(())
}
fn emit_annotation(
    fact: crate::bridge::AnnotationFact<'_>,
    resolved: Option<&crate::bridge::ResolvedAnnotationMove>,
    demand: q::annotation::Demand,
    visit: &mut impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
    cancel: q::Cancellation<'_>,
) -> q::Result<()> {
    use crate::bridge::AnnotationAttachment;
    use q::annotation::{AnnotationRef, Attachment};
    emit_annotation_values(
        fact,
        demand,
        |value, placement, provenance| {
            let attachment = match fact.attachment {
                AnnotationAttachment::Record => Attachment::Record,
                AnnotationAttachment::StoredMove(index) => match resolved {
                    Some(m) => Attachment::Move { path: &m.variation, ply: m.ply, placement },
                    None => Attachment::UnresolvedMove { stored_index: index, placement },
                },
            };
            visit(AnnotationRef::new(attachment, value, Some(provenance)))
        },
        cancel,
    )
}
struct AnnotationTopology<'db, T> {
    replay: crate::bridge::search::SelectedReplay<'db>,
    indices: Vec<u32>,
    resolved: Vec<Option<T>>,
    ready: bool,
}
impl<'db, T> AnnotationTopology<'db, T> {
    fn new(db: &'db Database) -> Self {
        Self {
            replay: crate::bridge::search::SelectedReplay::new(db),
            indices: Vec::new(),
            resolved: Vec::new(),
            ready: false,
        }
    }
    fn reset_record(&mut self) {
        self.ready = false;
        self.indices.clear();
        self.resolved.clear();
    }
}
struct AnnotationScratch<'db> {
    bytes: Vec<u8>,
    topology: AnnotationTopology<'db, q::annotation::ObservedScope>,
    error: Option<Error>,
    truths: Vec<Option<q::Truth>>,
    inspected: bool,
}
impl<'db> AnnotationScratch<'db> {
    fn new(db: &'db Database) -> Self {
        Self {
            bytes: Vec::new(),
            topology: AnnotationTopology::new(db),
            error: None,
            truths: Vec::new(),
            inspected: false,
        }
    }
    fn reset_record(&mut self) {
        self.topology.reset_record();
        self.error = None;
        self.truths.fill(None);
        self.inspected = false;
    }
}
#[allow(clippy::too_many_arguments)]
fn visit_native_annotations(
    db: &Database,
    header: &GameHeaderRef<'_>,
    bytes: &mut Vec<u8>,
    topology: &mut AnnotationTopology<'_, crate::bridge::ResolvedAnnotationMove>,
    demand: q::annotation::Demand,
    resolve: bool,
    mut visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
    cancel: q::Cancellation<'_>,
) -> Result<bool> {
    visit_projected_native_annotations(
        db,
        header,
        bytes,
        topology,
        resolve,
        |path, local, ply, stored, word| crate::bridge::ResolvedAnnotationMove {
            variation: path.to_vec(),
            local_index: local,
            ply,
            stored_index: stored,
            word,
        },
        |fact, m| emit_annotation(fact, m, demand, &mut visit, cancel),
        cancel,
    )
}
#[allow(clippy::too_many_arguments)]
fn visit_projected_native_annotations<T>(
    db: &Database,
    header: &GameHeaderRef<'_>,
    bytes: &mut Vec<u8>,
    topology: &mut AnnotationTopology<'_, T>,
    resolve: bool,
    project: impl FnMut(&[u32], u32, u32, u32, u16) -> T,
    mut visit: impl FnMut(crate::bridge::AnnotationFact<'_>, Option<&T>) -> q::Result<()>,
    cancel: q::Cancellation<'_>,
) -> Result<bool> {
    use crate::bridge::{AnnotationAttachment, annotation_view::ResolveError};
    cancel.check()?;
    db.visit_prepared_annotation_facts(
        header,
        bytes,
        resolve,
        |indices| {
            if resolve && !topology.ready {
                topology.resolved = db
                    .resolve_annotation_indices_with(&mut topology.replay, header, indices, cancel, project)
                    .map_err(|e| match e {
                        ResolveError::Native(e) => NativeQueryError::Database(e),
                        ResolveError::Contract(e) => NativeQueryError::Contract(e),
                    })?;
                topology.indices.extend_from_slice(indices);
                topology.ready = true;
            }
            Ok::<_, NativeQueryError>(if resolve {
                Some((&topology.indices[..], &topology.resolved[..]))
            } else {
                None
            })
        },
        |fact, resolved| {
            let m = match (fact.attachment, resolved) {
                (AnnotationAttachment::StoredMove(index), Some((indices, results))) => {
                    indices.binary_search(&index).ok().and_then(|i| results[i].as_ref())
                }
                _ => None,
            };
            visit(fact, m)?;
            Ok::<(), NativeQueryError>(())
        },
        || Ok(cancel.check()?),
    )?;
    cancel.check()?;
    Ok(true)
}
struct View<'a, 'db> {
    db: &'a Database,
    cancel: q::Cancellation<'a>,
    annotation_scratch: &'a std::cell::RefCell<AnnotationScratch<'db>>,
    annotation_predicates: &'a [chessdb_exec::annotation::Compiled],
    header: GameHeaderRef<'a>,
    white: q::Fact<&'a str>,
    black: q::Fact<&'a str>,
    white_last: q::Fact<&'a str>,
    white_first: q::Fact<&'a str>,
    black_last: q::Fact<&'a str>,
    black_first: q::Fact<&'a str>,
    author: q::Fact<&'a str>,
    analysis_title: std::cell::OnceCell<std::result::Result<Option<String>, Error>>,
    title_error_used: std::cell::Cell<bool>,
    event: q::Fact<&'a str>,
    site: q::Fact<&'a str>,
    annotator: q::Fact<&'a str>,
    source: q::Fact<&'a str>,
    flags: q::Fact<u8>,
    eco: Option<&'a str>,
    round: &'a str,
}
impl View<'_, '_> {
    // No topology is needed by Any/Record/Initial scopes. Retain the
    // original attachment visitor and all framing/provenance checks.
    fn read_unscoped_annotations(
        &self,
        demand: q::annotation::Demand,
        mut visit: impl FnMut(q::annotation::AnnotationRef<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> q::Result<bool> {
        let mut state = self.annotation_scratch.borrow_mut();
        state.inspected = true;
        let AnnotationScratch { bytes, error, .. } = &mut *state;
        let result: Result<bool> = (|| {
            cancel.check()?;
            self.db.visit_prepared_annotation_facts(
                &self.header,
                bytes,
                false,
                |_| Ok::<_, NativeQueryError>(()),
                |fact, _| {
                    emit_annotation(fact, None, demand, &mut visit, cancel)?;
                    Ok(())
                },
                || Ok(cancel.check()?),
            )?;
            cancel.check()?;
            Ok(true)
        })();
        result.map_err(|e| match e {
            NativeQueryError::Contract(e) => e,
            NativeQueryError::Logical(_) => q::QueryError::Backend("unexpected logical error in native annotation"),
            NativeQueryError::Database(e) => {
                let portable = annotation_error(&e);
                *error = Some(e);
                portable
            }
        })
    }
    fn read_scope_annotations(
        &self,
        demand: q::annotation::Demand,
        mut visit: impl FnMut(q::annotation::ObservedScope, q::annotation::Value<'_>) -> q::Result<()>,
        cancel: q::Cancellation<'_>,
    ) -> q::Result<bool> {
        use q::annotation::ObservedScope as S;
        let mut state = self.annotation_scratch.borrow_mut();
        state.inspected = true;
        let AnnotationScratch { bytes, topology, error, .. } = &mut *state;
        visit_projected_native_annotations(
            self.db,
            &self.header,
            bytes,
            topology,
            true,
            |path, _, _, _, _| if path.is_empty() { S::MainlineMove } else { S::VariationMove },
            |fact, observed| {
                let scope = match fact.attachment {
                    crate::bridge::AnnotationAttachment::Record => S::Record,
                    crate::bridge::AnnotationAttachment::StoredMove(_) => {
                        observed.copied().unwrap_or(S::UnresolvedMove)
                    }
                };
                emit_annotation_values(fact, demand, |value, _, _| visit(scope, value), cancel)
            },
            cancel,
        )
        .map_err(|e| match e {
            NativeQueryError::Contract(e) => e,
            NativeQueryError::Logical(_) => q::QueryError::Backend("unexpected logical error in native annotation"),
            NativeQueryError::Database(e) => {
                let portable = annotation_error(&e);
                *error = Some(e);
                portable
            }
        })
    }
}
impl chessdb_exec::query::EvaluationView for View<'_, '_> {
    fn annotation(&self, p: &chessdb_exec::annotation::Compiled, scratch: &mut String) -> q::Result<q::Truth> {
        use q::annotation::Scope;
        let scoped = |p: &chessdb_exec::annotation::Compiled| {
            matches!(p.predicate().scope, Scope::MainlineMove | Scope::VariationMove)
        };
        let resolve = scoped(p);
        // A single leaf stays on the allocation-free fast path.
        if self.annotation_predicates.len() > 1
            && let Some(index) = self.annotation_predicates.iter().position(|x| x.predicate() == p.predicate())
        {
            if let Some(truth) = self.annotation_scratch.borrow().truths[index] {
                return Ok(truth);
            }
            let mut scans = self
                .annotation_predicates
                .iter()
                .enumerate()
                .filter(|(_, x)| scoped(x) == resolve)
                .map(|(i, x)| (i, x.scan()))
                .collect::<Vec<_>>();
            let mut text = false;
            let mut symbols = false;
            for &(i, _) in &scans {
                let demand = self.annotation_predicates[i].demand();
                text |= demand.text;
                symbols |= demand.symbols;
            }
            let demand = q::annotation::Demand::new(text, symbols);
            let complete = if resolve {
                self.read_scope_annotations(
                    demand,
                    |scope, value| {
                        for (_, scan) in &mut scans {
                            if !scan.matched() {
                                scan.observe_scope(scope, value, scratch, self.cancel)?;
                            }
                        }
                        Ok(())
                    },
                    self.cancel,
                )?
            } else {
                self.read_unscoped_annotations(
                    demand,
                    |item| {
                        for (_, scan) in &mut scans {
                            if !scan.matched() {
                                scan.observe(item, scratch, self.cancel)?;
                            }
                        }
                        Ok(())
                    },
                    self.cancel,
                )?
            };
            let mut state = self.annotation_scratch.borrow_mut();
            for (i, scan) in scans {
                state.truths[i] = Some(scan.finish(complete));
            }
            return state.truths[index].ok_or(q::QueryError::Backend("missing cached annotation truth"));
        }
        let index = self.annotation_predicates.iter().position(|x| x.predicate() == p.predicate());
        if let Some(i) = index
            && let Some(truth) = self.annotation_scratch.borrow().truths[i]
        {
            return Ok(truth);
        }
        let mut scan = p.scan();
        let complete = if resolve {
            self.read_scope_annotations(
                p.demand(),
                |scope, value| {
                    if scan.matched() { Ok(()) } else { scan.observe_scope(scope, value, scratch, self.cancel) }
                },
                self.cancel,
            )?
        } else {
            self.read_unscoped_annotations(
                p.demand(),
                |item| {
                    if scan.matched() { Ok(()) } else { scan.observe(item, scratch, self.cancel) }
                },
                self.cancel,
            )?
        };
        let truth = scan.finish(complete);
        if let Some(i) = index {
            self.annotation_scratch.borrow_mut().truths[i] = Some(truth);
        }
        Ok(truth)
    }
}
impl q::MetadataView for View<'_, '_> {
    fn text(&self, f: q::TextField) -> q::Fact<&str> {
        match f {
            q::TextField::White => self.white,
            q::TextField::Black => self.black,
            q::TextField::WhiteLastName => self.white_last,
            q::TextField::WhiteFirstName => self.white_first,
            q::TextField::BlackLastName => self.black_last,
            q::TextField::BlackFirstName => self.black_first,
            q::TextField::AnalysisAuthor => self.author,
            q::TextField::AnalysisTitle => {
                let Some(h) = self.header.as_twocbh() else { return q::Fact::Unsupported };
                let id = h.analysis_title();
                if id < 0 {
                    return q::Fact::Missing;
                }
                match self.analysis_title.get_or_init(|| {
                    let entities = self
                        .db
                        .entity_source()
                        .as_twocbh()
                        .ok_or_else(|| Error::corrupt(self.db.base(), 0, "missing native entity store"))?;
                    entities.title(id)
                }) {
                    Ok(Some(v)) => value(v),
                    Ok(None) => q::Fact::Missing,
                    Err(_) => {
                        self.title_error_used.set(true);
                        q::Fact::Undecodable
                    }
                }
            }
            q::TextField::Event => self.event,
            q::TextField::Site => self.site,
            q::TextField::Eco => {
                if matches!(self.header.eco(), Eco::Invalid(_)) {
                    q::Fact::Undecodable
                } else {
                    self.eco.map_or(q::Fact::Missing, q::Fact::Value)
                }
            }
            q::TextField::Round => value(self.round),
            q::TextField::Annotator => self.annotator,
            q::TextField::Source => self.source,
            _ => q::Fact::Unsupported,
        }
    }
    fn eco_code(&self) -> q::Fact<q::EcoCode> {
        q::MetadataView::eco_code(&ScalarFacts(self.header))
    }
    fn date(&self) -> q::Fact<q::PartialDate> {
        q::MetadataView::date(&ScalarFacts(self.header))
    }
    fn score(&self) -> q::Fact<q::Score> {
        q::MetadataView::score(&ScalarFacts(self.header))
    }
    fn time_controls(&self) -> q::Fact<q::TimeControls> {
        native_time_controls(self.flags)
    }
    #[inline]
    fn rating(&self, side: q::PlayerSide, kind: q::RatingKind) -> q::Fact<u32> {
        q::MetadataView::rating(&ScalarFacts(self.header), side, kind)
    }
    fn reported_count(&self, unit: q::CountUnit) -> q::Fact<q::ReportedCount> {
        q::MetadataView::reported_count(&ScalarFacts(self.header), unit)
    }
    fn award_method(&self) -> q::Fact<q::AwardMethod> {
        q::MetadataView::award_method(&ScalarFacts(self.header))
    }
    fn number(&self, f: q::NumberField) -> q::Fact<u32> {
        q::MetadataView::number(&ScalarFacts(self.header), f)
    }
}

// Read scalar facts directly from native headers. The canonical shared
// evaluator owns all comparison, presence, negation and Boolean semantics.
#[inline]
pub(crate) fn native_time_controls(flags: q::Fact<u8>) -> q::Fact<q::TimeControls> {
    use q::{Fact, TimeControl as T, TimeControls as Set};
    match flags {
        Fact::Value(flags) => {
            let mut classes = None;
            for (bit, class) in [(0x20, T::Blitz), (0x40, T::Rapid), (0x80, T::Correspondence)] {
                if flags & bit != 0 {
                    classes = Some(classes.map_or(Set::single(class), |s: Set| s.union(Set::single(class))));
                }
            }
            Fact::Value(classes.unwrap_or(Set::single(T::Classical)))
        }
        Fact::Missing => Fact::Missing,
        Fact::Undecodable => Fact::Undecodable,
        Fact::Unsupported => Fact::Unsupported,
    }
}

pub(crate) struct ScalarFacts<H: Head>(pub(crate) H);
impl<H: Head> q::MetadataView for ScalarFacts<H> {
    fn text(&self, _: q::TextField) -> q::Fact<&str> {
        q::Fact::Unsupported
    }
    fn eco_code(&self) -> q::Fact<q::EcoCode> {
        if self.0.kind() != RecordKind::Game {
            return q::Fact::Missing;
        }
        match self.0.eco() {
            Eco::Code { code, sub } => q::Fact::Value(q::EcoCode {
                code,
                extension: Some(q::EcoExtension { scheme: q::EcoScheme::ChessBase, subdivision: sub }),
            }),
            Eco::None | Eco::Chess960(_) => q::Fact::Missing,
            Eco::Invalid(_) => q::Fact::Undecodable,
        }
    }
    fn date(&self) -> q::Fact<q::PartialDate> {
        let d = self.0.played_date();
        q::date_fact(
            (d.year() != 0).then_some(d.year()),
            // Zero is the native unknown marker. Pass every nonzero
            // component to the shared validator, including corrupt months.
            (d.month() != 0).then_some(d.month()),
            (d.day() != 0).then_some(d.day()),
        )
    }
    fn score(&self) -> q::Fact<q::Score> {
        use cbvault_format::game::GameResult as R;
        if self.0.kind() == RecordKind::Text {
            return q::Fact::Missing;
        }
        q::Fact::Value(match self.0.result() {
            R::WhiteWins | R::WhiteWinsForfeit => q::Score::WhiteWin,
            R::BlackWins | R::BlackWinsForfeit => q::Score::BlackWin,
            R::Draw | R::DrawForfeit => q::Score::Draw,
            R::BothLost => q::Score::BothLost,
            R::Line => return q::Fact::Missing,
            R::Unknown(_) => return q::Fact::Undecodable,
        })
    }
    fn number(&self, f: q::NumberField) -> q::Fact<u32> {
        if f == q::NumberField::Year {
            return match self.date() {
                q::Fact::Value(d) => q::Fact::Value(u32::from(d.year)),
                q::Fact::Missing => q::Fact::Missing,
                q::Fact::Undecodable => q::Fact::Undecodable,
                q::Fact::Unsupported => q::Fact::Unsupported,
            };
        }
        q::Fact::Unsupported
    }
    #[inline]
    fn rating(&self, side: q::PlayerSide, kind: q::RatingKind) -> q::Fact<u32> {
        if kind != q::RatingKind::ELO {
            return q::Fact::Unsupported;
        }
        if self.0.kind() != RecordKind::Game {
            return q::Fact::Missing;
        }
        let (w, b) = self.0.elo();
        let n = match side {
            q::PlayerSide::White => w,
            q::PlayerSide::Black => b,
        };
        if n <= 0 { q::Fact::Missing } else { q::Fact::Value(n as u32) }
    }
    fn reported_count(&self, unit: q::CountUnit) -> q::Fact<q::ReportedCount> {
        use chessdb::metadata::CountPrecision;
        if unit != q::CountUnit::FullMoves {
            return q::Fact::Unsupported;
        }
        if self.0.kind() == RecordKind::Text {
            return q::Fact::Missing;
        }
        u32::try_from(self.0.move_count()).map_or(q::Fact::Undecodable, |value| {
            let precision = if !self.0.classic_move_count() {
                CountPrecision::Unspecified
            } else if value == 255 {
                CountPrecision::Saturated
            } else {
                CountPrecision::Exact
            };
            q::Fact::Value(q::ReportedCount { value, unit, precision })
        })
    }
    fn award_method(&self) -> q::Fact<q::AwardMethod> {
        use cbvault_format::game::GameResult as R;
        use q::{AwardMethod as A, Fact};
        if self.0.kind() != RecordKind::Game {
            return Fact::Missing;
        }
        match self.0.result() {
            R::BlackWins | R::WhiteWins | R::Draw => Fact::Value(A::NonForfeit),
            R::BlackWinsForfeit | R::WhiteWinsForfeit | R::DrawForfeit => Fact::Value(A::Forfeit),
            R::Line | R::BothLost => Fact::Missing,
            R::Unknown(_) => Fact::Undecodable,
        }
    }
}

/// Typed read-only source factory. Opening does not create or modify data.
#[derive(Clone, Copy, Debug, Default)]
pub struct DatabaseFactory;
impl chessdb::read::DatabaseDriver for DatabaseFactory {
    type Source = std::path::PathBuf;
    type Options = crate::bridge::ReadMode;
    type Database = Database;
    fn descriptor(&self) -> chessdb::read::DriverDescriptor {
        chessdb::read::DriverDescriptor::new("io.github.itshak.cbvault", "CBVault")
    }
    fn open(&self, source: Self::Source, options: Self::Options, cancel: &chessdb::record::Cancel) -> Result<Database> {
        cancel.check()?;
        let db = Database::open_with_mode(source, options)?;
        cancel.check()?;
        Ok(db)
    }
}

impl chessdb::read::Database for Database {
    type Error = NativeQueryError;
    type Session<'a> = NativeQuerySession<'a>;
    fn read<T>(
        &self,
        cancel: &chessdb::record::Cancel,
        operation: impl FnOnce(&Self::Session<'_>) -> Result<T>,
    ) -> Result<T> {
        cancel.check()?;
        let mut session = NativeQuerySession::new(self)?;
        session.scoped_cancel = Some(cancel);
        operation(&session)
    }
}

impl NativeQuerySession<'_> {
    fn read_cancel(&self) -> &chessdb::record::Cancel {
        static NO_CANCEL: OnceLock<chessdb::record::Cancel> = OnceLock::new();
        self.scoped_cancel.unwrap_or_else(|| NO_CANCEL.get_or_init(Default::default))
    }
}

impl chessdb::read::Session for NativeQuerySession<'_> {
    type Error = NativeQueryError;
    fn profiles(&self) -> &[chessdb::profile::SupportedProfile] {
        use chessdb::profile::{Profile as P, SupportedProfile as S};
        const PROFILES: &[S] = &[
            S::experimental(P::RecordBrowse),
            S::experimental(P::RecordRead),
            S::experimental(P::HeaderProjection),
            S::experimental(P::QueryPages),
            S::experimental(P::QueryWitnesses),
            S::experimental(P::QueryCount),
            S::experimental(P::OpeningStatistics),
            S::experimental(P::OpeningRows),
            S::experimental(P::OpeningCount),
            S::experimental(P::RecordStream),
            S::experimental(P::BorrowedMainline),
            S::experimental(P::BorrowedVariations),
        ];
        PROFILES
    }
    fn driver(&self) -> chessdb::read::DriverDescriptor {
        chessdb::read::DriverDescriptor::new("io.github.itshak.cbvault", "CBVault")
    }
    fn snapshot(&self) -> q::Snapshot {
        self.snapshot()
    }
    fn consistency(&self) -> chessdb::read::Consistency {
        chessdb::read::Consistency::ImmutableByContract
    }
}
impl chessdb::read::RecordBrowse for NativeQuerySession<'_> {
    fn supports_browse_count(&self, scope: q::Eligibility) -> bool {
        self.supports_eligibility(scope)
    }
    fn supports_eligibility(&self, scope: q::Eligibility) -> bool {
        q::Capabilities::eligibility(&self.capabilities(), scope)
    }
    fn browse(&self, scope: q::Eligibility, request: &q::PageRequest) -> Result<q::Page> {
        let cancelled = || self.read_cancel().check().is_err();
        self.page(&q::Query::new(q::Expr::True).with_eligibility(scope), request, q::Cancellation(Some(&cancelled)))
    }
}
impl chessdb::read::RecordRead for NativeQuerySession<'_> {
    type Scratch = crate::logical::LogicalScratch;
    type Coverage = crate::logical::NativeCoverage;
    fn read_record(
        &self,
        id: GameId,
        scratch: &mut Self::Scratch,
    ) -> Result<chessdb::read::ReadRecord<Self::Coverage>> {
        Ok(scratch.read(self.db, id, self.read_cancel())?)
    }
}

impl chessdb::read::SearchCount for NativeQuerySession<'_> {
    fn query_count(&self, query: &q::Query) -> Result<u64> {
        let cancelled = || self.read_cancel().check().is_err();
        self.count(query, q::Cancellation(Some(&cancelled)))
    }
}

impl chessdb::read::OpeningStatistics for NativeQuerySession<'_> {
    fn opening_statistics(&self, query: &q::Query, target: &q::ExactPosition) -> Result<q::OpeningStatistics> {
        let cancelled = || self.read_cancel().check().is_err();
        self.opening_statistics(query, target, q::Cancellation(Some(&cancelled)))
    }
}
impl chessdb::read::OpeningRows for NativeQuerySession<'_> {
    fn opening_rows(
        &self,
        query: &q::Query,
        target: &q::ExactPosition,
        request: &q::PageRequest,
    ) -> Result<q::OpeningRows> {
        let cancelled = || self.read_cancel().check().is_err();
        self.opening_rows(query, target, request, q::Cancellation(Some(&cancelled)))
    }
}
impl chessdb::read::OpeningCount for NativeQuerySession<'_> {
    fn opening_count(&self, query: &q::Query, target: &q::ExactPosition) -> Result<u64> {
        let cancelled = || self.read_cancel().check().is_err();
        self.opening_count(query, target, q::Cancellation(Some(&cancelled)))
    }
}

impl chessdb::read::RecordStream for NativeQuerySession<'_> {
    type Coverage = crate::logical::NativeCoverage;
    fn stream_records<V>(
        &self,
        scope: q::Eligibility,
        visit: impl FnMut(chessdb::read::ReadRecord<Self::Coverage>) -> std::result::Result<(), V>,
    ) -> std::result::Result<chessdb::read::RecordCatalogue, chessdb::read::VisitError<Self::Error, V>> {
        use chessdb::read::VisitError;
        crate::logical::stream_open_database(self.db, scope, self.read_cancel(), visit).map_err(|e| match e {
            VisitError::Request(e) => VisitError::Request(e),
            VisitError::Driver(e) => VisitError::Driver(e.into()),
            VisitError::Visitor(e) => VisitError::Visitor(e),
        })
    }
}

impl chessdb::header::HeaderReader for NativeQuerySession<'_> {
    fn field_origin(&self, field: q::Field) -> Option<chessdb::header::Origin> {
        use q::Capabilities;
        if !self.capabilities().field(field) {
            return None;
        }
        Some(if matches!(field, q::Field::Text(q::TextField::AnalysisTitle | q::TextField::GuidingTextBody)) {
            chessdb::header::Origin::BodyDerived
        } else {
            chessdb::header::Origin::Indexed
        })
    }
    fn max_header_batch(&self) -> std::num::NonZeroUsize {
        std::num::NonZeroUsize::new(10_000).unwrap()
    }
    fn visit_headers<V: chessdb::header::Visitor>(
        &self,
        request: chessdb::header::Request<'_>,
        visitor: &mut V,
    ) -> std::result::Result<(), chessdb::read::VisitError<Self::Error, V::Error>> {
        use chessdb::{read::VisitError, record::Error as E};
        request.validate(self).map_err(VisitError::Request)?;
        let fields = request.fields;
        fn active<'a>(db: &'a Database, id: GameId) -> Result<GameHeaderRef<'a>> {
            let native = u32::try_from(id).map_err(|_| E::NotFound)?;
            if native == 0 || native > db.records() {
                return Err(E::NotFound.into());
            }
            let h = db.header_ref(native)?;
            if h.is_deleted() {
                return Err(E::NotFound.into());
            }
            Ok(h)
        }
        let check = || self.read_cancel().check().map_err(|e| VisitError::Driver(e.into()));
        check()?;
        if fields.iter().all(|f| {
            matches!(
                f,
                q::Field::Number(_)
                    | q::Field::Date
                    | q::Field::EcoCode
                    | q::Field::Score
                    | q::Field::Rating(_, _)
                    | q::Field::AwardMethod
                    | q::Field::ReportedCount(_)
            )
        }) {
            for &id in request.ids {
                check()?;
                let scalar = ScalarFacts(active(self.db, id).map_err(VisitError::Driver)?);
                visitor.header(id, chessdb::header::Projection::new(fields, &scalar)).map_err(VisitError::Visitor)?;
            }
            return Ok(());
        }
        let query = q::Query::new(q::Expr::All(
            fields.iter().map(|f| q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Present(*f)))).collect(),
        ));
        let cancelled = || self.read_cancel().check().is_err();
        let mut values =
            HeaderValues::new(self.db, &query, q::Cancellation(Some(&cancelled))).map_err(VisitError::Driver)?;
        for &id in request.ids {
            check()?;
            let header = active(self.db, id).map_err(VisitError::Driver)?;
            // Keep the sink error in the inner Result, independent of the
            // native View's own decoding/error bookkeeping.
            values
                .with_view(header, |view, _| Ok(visitor.header(id, chessdb::header::Projection::new(fields, view))))
                .map_err(VisitError::Driver)?
                .map_err(VisitError::Visitor)?;
        }
        Ok(())
    }
}

impl chessdb::BorrowedMainline for NativeQuerySession<'_> {
    type Scratch = crate::bridge::GameBuf;
    type Mainline<'a>
        = crate::bridge::GameRef<'a>
    where
        Self: 'a;
    fn borrowed_mainline<'a>(&'a self, id: GameId, scratch: &'a mut Self::Scratch) -> Result<Self::Mainline<'a>> {
        self.read_cancel().check()?;
        let game = self.db.borrowed_game(id, scratch)?;
        self.read_cancel().check()?;
        Ok(game)
    }
}
impl chessdb::BorrowedVariations for NativeQuerySession<'_> {
    type Scratch = crate::bridge::GameBuf;
    fn visit_variations(
        &self,
        id: GameId,
        scratch: &mut Self::Scratch,
        mut visit: impl FnMut(&[u32], chessdb::VariationLine<'_>) -> Result<()>,
    ) -> Result<()> {
        self.read_cancel().check()?;
        let mut failure = None;
        let result = self.db.visit_variations(id, scratch, |path, line| {
            if let Err(e) = self.read_cancel().check() {
                failure = Some(e.into());
                return Err(Error::corrupt(self.db.base(), 0, "cancelled visitor"));
            }
            visit(path, line).map_err(|e| {
                failure = Some(e);
                Error::corrupt(self.db.base(), 0, "visitor stopped")
            })
        });
        if let Some(e) = failure {
            return Err(e);
        }
        result?;
        self.read_cancel().check()?;
        Ok(())
    }
}
