//! Optional native event transport for future search pages. Ordinary
//! compiled queries do not instantiate this sink.
use super::NativeQueryError;
use crate::bridge::{Database, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::game::RecordKind;
use chessdb::{
    GameId, MoveNumbering, OccurrenceRef,
    events::{EventDemand, MoveEventRef},
    metadata::Fact,
    query::{Cancellation, QueryError, Snapshot, VariationScope},
    read::VisitError,
};
use gigachess::{Board, Move, move_event::MoveEvent};

type Failure<V> = VisitError<NativeQueryError, V>;
struct Branch {
    path: Vec<u32>,
    base: u32,
}
struct Events<'a, F, V> {
    id: GameId,
    snapshot: Snapshot,
    scope: VariationScope,
    numbering: MoveNumbering,
    demand: EventDemand,
    cancel: Cancellation<'a>,
    visit: F,
    root: Option<Board>,
    before: Option<(Board, u16)>,
    path: Vec<u32>,
    pending: Vec<Branch>,
    ply: u32,
    base: u32,
    failure: Option<Failure<V>>,
}
impl<F, V> Events<'_, F, V> {
    fn fail(&mut self, e: QueryError) {
        self.failure = Some(VisitError::Driver(e.into()));
    }
    fn checks(&self) -> bool {
        self.demand.check || self.demand.double_check || self.demand.mate || self.demand.stalemate
    }
}
impl<F, V> MoveSink for Events<'_, F, V>
where
    F: FnMut(MoveEventRef<'_>) -> Result<(), V>,
{
    fn play(&mut self, b: &Board, word: u16, main: bool) {
        self.before = if main || self.scope == VariationScope::AllVariations { Some((*b, word)) } else { None };
    }
    fn played(&mut self, after: &Board) {
        if self.failure.is_some() {
            return;
        }
        let Some(next) = self.ply.checked_add(1) else {
            self.fail(QueryError::ResourceLimit);
            return;
        };
        if let Some((before, word)) = self.before.take() {
            let Some(root) = self.root.as_ref() else {
                self.fail(QueryError::Backend("event root"));
                return;
            };
            let mut e = MoveEventRef::new(
                self.snapshot,
                root,
                &before,
                after,
                OccurrenceRef { game: self.id, variation: &self.path, ply: self.ply, next: Some(word) },
                self.numbering,
            );
            if self.demand.action {
                let Some(action) = MoveEvent::from_validated(&before, Move::from_word(word)) else {
                    self.fail(QueryError::Backend("validated move event"));
                    return;
                };
                e.action = Some(Fact::Value(action));
            }
            if self.checks() {
                let checkers = after.checkers_bb();
                let check = checkers != 0;
                if self.demand.check {
                    e.facts.check = Some(Fact::Value(check));
                }
                if self.demand.double_check {
                    e.facts.double_check = Some(Fact::Value(checkers.count_ones() > 1));
                }
                let terminal =
                    (self.demand.mate && check || self.demand.stalemate && !check) && after.count_legal_moves() == 0;
                if self.demand.mate {
                    e.facts.mate = Some(Fact::Value(check && terminal));
                }
                if self.demand.stalemate {
                    e.facts.stalemate = Some(Fact::Value(!check && terminal));
                }
            }
            if let Err(err) = (self.visit)(e) {
                self.failure = Some(VisitError::Visitor(err));
                return;
            }
        }
        self.ply = next;
    }
    fn branch(&mut self) {
        if self.failure.is_some() {
            return;
        }
        let Some(base) = self.ply.checked_sub(1) else {
            self.fail(QueryError::Backend("event branch anchor"));
            return;
        };
        let Some(local) = base.checked_sub(self.base) else {
            self.fail(QueryError::Backend("event branch base"));
            return;
        };
        let Some(path) = crate::bridge::alternative_path(&self.path, local) else {
            self.fail(QueryError::ResourceLimit);
            return;
        };
        if self.pending.len() >= 256 {
            self.fail(QueryError::ResourceLimit);
            return;
        }
        self.pending.push(Branch { path, base });
    }
    fn resume(&mut self) {
        if self.failure.is_some() {
            return;
        }
        if let Some(branch) = self.pending.pop() {
            self.path = branch.path;
            self.base = branch.base;
            self.ply = branch.base;
        }
    }
    fn stopped(&self) -> bool {
        self.failure.is_some() || self.cancel.check().is_err()
    }
    fn wants_checkers(&self) -> bool {
        self.checks()
    }
    fn wants_variation_caches(&self) -> bool {
        self.scope == VariationScope::AllVariations
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn visit<V>(
    db: &Database,
    snapshot: Snapshot,
    id: GameId,
    scope: VariationScope,
    numbering: MoveNumbering,
    demand: EventDemand,
    cancel: Cancellation<'_>,
    visitor: impl FnMut(MoveEventRef<'_>) -> Result<(), V>,
) -> Result<(), Failure<V>> {
    let driver = |e: QueryError| VisitError::Driver(e.into());
    cancel.check().map_err(driver)?;
    if !matches!(scope, VariationScope::Mainline | VariationScope::AllVariations) {
        return Err(driver(QueryError::Unsupported("move event scope")));
    }
    let native = u32::try_from(id).map_err(|_| driver(QueryError::Invalid("record id outside native range")))?;
    let h = db.header_ref(native).map_err(|e| VisitError::Driver(e.into()))?;
    if h.is_deleted() || !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
        return Err(driver(QueryError::Unsupported("move events require active playable record")));
    }
    let mut sink = Events {
        id,
        snapshot,
        scope,
        numbering,
        demand,
        cancel,
        visit: visitor,
        root: None,
        before: None,
        path: Vec::new(),
        pending: Vec::new(),
        ply: 0,
        base: 0,
        failure: None,
    };
    let result = SelectedReplay::new(db).walk_with_start(h, &mut sink, |s, b| {
        s.root = Some(*b);
        s.stopped()
    });
    if let Some(e) = sink.failure {
        return Err(e);
    }
    result.map_err(|e| VisitError::Driver(e.into()))?;
    cancel.check().map_err(driver)?;
    Ok(())
}
