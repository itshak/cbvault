//! Legacy dialog transport for the canonical shared Material predicate.
use super::{MoveNumbering, QueryError, QueryResult};
use chessdb_core_poc::material::Material;
use chessdb_core_poc::query as q;
use gigachess::Board;
pub use q::{Count, MaterialCondition, PawnFlags, SideMaterial};

/// Mainline Material dialog: a canonical shared condition and inclusive move window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialPage {
    /// Canonical material predicate.
    pub condition: MaterialCondition,
    /// Consecutive positions required.
    pub length: u16,
    /// Last eligible move number.
    pub last: u16,
    /// Move numbering convention.
    pub numbering: MoveNumbering,
}
impl Default for MaterialPage {
    fn default() -> Self {
        Self { condition: MaterialCondition::default(), length: 1, last: 999, numbering: MoveNumbering::Fen }
    }
}
fn validation(e: q::QueryError) -> QueryError {
    match e {
        q::QueryError::Unsupported(s) => QueryError::Unsupported(s),
        q::QueryError::Invalid(s) => QueryError::Invalid(s),
        _ => QueryError::Invalid("invalid Material page"),
    }
}
#[derive(Debug)]
pub(crate) struct MaterialPlan {
    predicate: Material,
    window: q::Window,
}
impl MaterialPlan {
    pub(crate) fn new(page: &MaterialPage) -> QueryResult<Self> {
        Ok(Self {
            predicate: Material::new(&page.condition).map_err(validation)?,
            window: q::Window::new(1, page.last, page.length, page.numbering, q::VariationScope::Mainline)
                .map_err(validation)?,
        })
    }
}
pub(crate) struct MaterialTracker<'a> {
    plan: &'a MaterialPlan,
    persistence: q::Persistence,
    ply: u32,
    decided: Option<bool>,
}
impl<'a> MaterialTracker<'a> {
    pub(crate) fn new(plan: &'a MaterialPlan) -> Self {
        Self { plan, persistence: q::Persistence::default(), ply: 0, decided: None }
    }
    pub(crate) fn numbering(&self) -> MoveNumbering {
        self.plan.window.numbering()
    }
    pub(crate) fn position(&mut self, board: &Board, number: u16) {
        if self.decided.is_some() {
            return;
        }
        if number > self.plan.window.last() {
            self.decided = Some(false);
            return;
        }
        let matched = self.plan.predicate.holds(board);
        if self.persistence.observe(self.plan.window, self.ply, u32::from(number), matched).is_some() {
            self.decided = Some(true);
        } else if !matched && self.plan.predicate.hopeless(board) {
            self.decided = Some(false);
        }
        self.ply = self.ply.saturating_add(1);
    }
    pub(crate) fn passed(&mut self, next: u16) {
        if self.decided.is_none() && next > self.plan.window.last() {
            self.decided = Some(false);
        }
    }
    pub(crate) fn matched(&self) -> bool {
        self.decided == Some(true)
    }
    pub(crate) fn decided(&self) -> bool {
        self.decided.is_some()
    }
}
