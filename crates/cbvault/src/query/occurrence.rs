//! Native position occurrence verification. The membership fast path
//! remains independent. Only matching endpoints are retained for canonical
//! ordering; no complete move tree or annotated game is materialized.
use super::{MoveNumbering, PositionQuery, QueryError, QueryResult, RecordScope};
use crate::bridge::{Database, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::game::RecordKind;
use chessdb_core_poc::{
    GameId, OccurrenceRef,
    matcher::{Pattern, persistence},
};
use gigachess::{Board, Color};

/// A per-record occurrence query. The limit bounds retained matching
/// endpoints, not the number of results silently returned.
#[derive(Clone, Copy)]
pub struct OccurrenceOptions<'a> {
    /// Eligible live playable record kinds.
    pub scope: RecordScope,
    /// Maximum retained matching endpoints for this record.
    pub max_hits: usize,
    /// Optional cooperative cancellation callback.
    pub cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
}
impl Default for OccurrenceOptions<'_> {
    fn default() -> Self {
        Self { scope: RecordScope::Games, max_hits: 1_000_000, cancelled: None }
    }
}
#[derive(Clone, Copy, Default)]
struct State {
    base: u32,
    local: u32,
    next: u32,
    run: u16,
}
#[derive(Default)]
struct Branch {
    state: State,
    path: Vec<u32>,
}
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Endpoint {
    path: Vec<u32>,
    ply: u32,
    next: Option<u16>,
}
struct Sink<'a> {
    query: &'a PositionQuery,
    pattern: Pattern,
    opts: OccurrenceOptions<'a>,
    current: Branch,
    pre: State,
    pending: Vec<Branch>,
    hits: Vec<Endpoint>,
    limit: bool,
    done: bool,
}
impl Sink<'_> {
    fn start(&mut self, b: &Board) -> bool {
        self.current.state.next = match self.query.numbering {
            MoveNumbering::Fen => u32::from(b.fullmove_number()),
            MoveNumbering::Relative => 1,
        };
        self.current.state.run = self.evaluate(b, self.current.state.next, 0);
        self.stopped()
    }
    fn evaluate(&self, b: &Board, n: u32, run: u16) -> u16 {
        if n < u32::from(self.query.first) || n > u32::from(self.query.last) {
            return 0;
        }
        persistence(run, self.pattern.holds(b))
    }
    fn emit(&mut self, next: Option<u16>) {
        if self.current.state.run < self.query.length {
            return;
        }
        if self.hits.len() >= self.opts.max_hits {
            self.limit = true;
            return;
        }
        let Some(ply) = self.current.state.base.checked_add(self.current.state.local) else {
            self.limit = true;
            return;
        };
        self.hits.push(Endpoint { path: self.current.path.clone(), ply, next });
    }
}
impl MoveSink for Sink<'_> {
    fn play(&mut self, _: &Board, mv: u16, _: bool) {
        self.emit(Some(mv));
        self.pre = self.current.state;
    }
    fn played(&mut self, b: &Board) {
        let state = self.pre;
        self.current.state.run = self.evaluate(b, state.next, state.run);
        self.current.state.next = state.next + u32::from(b.turn() == Color::White);
        if let Some(local) = state.local.checked_add(1) {
            self.current.state.local = local;
        } else {
            self.limit = true;
        }
    }
    fn branch(&mut self) {
        if !self.query.include_variations {
            return;
        }
        // A branch of the first move of an alternative is its next sibling,
        // not a nested variation rooted at a fictitious zero-ply move.
        let mut path = self.current.path.clone();
        let mut state = self.pre;
        if state.local == 0 && !path.is_empty() {
            let Some(n) = path.last_mut().and_then(|n| n.checked_add(1)) else {
                self.limit = true;
                return;
            };
            *path.last_mut().expect("nonempty") = n;
        } else {
            if path.len() >= 256 {
                self.limit = true;
                return;
            }
            path.extend([state.local, 0]);
            let Some(base) = state.base.checked_add(state.local) else {
                self.limit = true;
                return;
            };
            state.base = base;
        }
        state.local = 0;
        self.pending.push(Branch { state, path });
    }
    fn resume(&mut self) {
        self.emit(None);
        if !self.query.include_variations {
            self.done = true;
            return;
        }
        match self.pending.pop() {
            Some(branch) => self.current = branch,
            None => self.limit = true,
        }
    }
    fn stopped(&self) -> bool {
        self.done || self.limit || self.opts.cancelled.is_some_and(|f| f())
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
/// Visit every matching endpoint of an eligible native record in canonical
/// branch-path order. Native decoder order differs from public ordering,
/// so the bounded per-record endpoint list is sorted before delivery.
/// Unlike the early-stop membership path, this validates the selected
/// line(s) to their end. A corrupt record or cancellation during replay emits no list;
/// cancellation during delivery returns an error after the delivered prefix.
pub fn visit_position_occurrences(
    db: &Database,
    id: GameId,
    query: &PositionQuery,
    opts: OccurrenceOptions<'_>,
    mut visit: impl FnMut(OccurrenceRef<'_>),
) -> QueryResult<u64> {
    query.validate()?;
    if opts.max_hits == 0 {
        return Err(QueryError::Invalid("zero occurrence limit"));
    }
    let cancelled = || opts.cancelled.is_some_and(|f| f());
    if cancelled() {
        return Err(QueryError::Cancelled);
    }
    let native = u32::try_from(id).map_err(|_| QueryError::Invalid("record id outside native range"))?;
    let h = db.header_ref(native)?;
    let eligible = match opts.scope {
        RecordScope::Games => h.kind() == RecordKind::Game,
        RecordScope::Analysis => h.kind() == RecordKind::Analysis,
        RecordScope::GamesAndAnalysis => matches!(h.kind(), RecordKind::Game | RecordKind::Analysis),
    };
    if h.is_deleted() || !eligible {
        return Ok(0);
    }
    let mut sink = Sink {
        query,
        pattern: Pattern::new(query),
        opts,
        current: Branch::default(),
        pre: State::default(),
        pending: vec![],
        hits: vec![],
        limit: false,
        done: false,
    };
    SelectedReplay::new(db).walk_with_start(h, &mut sink, Sink::start)?;
    if cancelled() {
        return Err(QueryError::Cancelled);
    }
    if !sink.done {
        sink.emit(None);
    }
    if sink.limit {
        return Err(QueryError::Invalid("occurrence resource limit"));
    }
    sink.hits.sort_unstable();
    for h in &sink.hits {
        if cancelled() {
            return Err(QueryError::Cancelled);
        }
        visit(OccurrenceRef { game: id, variation: &h.path, ply: h.ply, next: h.next });
    }
    Ok(sink.hits.len() as u64)
}
