//! The final position of a game: mate, stalemate, check, or none of them.

use super::Endings;
use crate::bridge::{Database, search::walk_selected};
use cbvault_chess::decode::MoveSink;
use cbvault_chess::start::StartCache;
use gigachess::Board;

/// How a game's main line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The side to move is checkmated.
    Mate,
    /// The side to move is stalemated.
    Stalemate,
    /// The side to move is in check and has a legal move.
    Check,
    /// None of the above.
    Other,
}

struct FinalBoard<'a> {
    cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
    stopped: std::cell::Cell<bool>,
    main: bool,
    last: Option<Board>,
}
impl MoveSink for FinalBoard<'_> {
    fn play(&mut self, _: &Board, _: u16, main: bool) {
        self.main = main;
    }
    fn played(&mut self, board: &Board) {
        if self.main {
            self.last = Some(*board);
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {}
    fn stopped(&self) -> bool {
        let stop = self.stopped.get() || self.cancelled.is_some_and(|f| f());
        self.stopped.set(stop);
        stop
    }
    fn wants_checkers(&self) -> bool {
        true
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

/// Classify the actual native start or final mainline board once.
pub(crate) fn matches_ending(
    db: &Database,
    id: u32,
    scratch: &mut Vec<u8>,
    cache: &mut StartCache,
    cancelled: Option<&(dyn Fn() -> bool + Sync)>,
    wanted: Endings,
) -> Result<Option<bool>, super::QueryError> {
    let mut sink = FinalBoard { cancelled, stopped: std::cell::Cell::new(false), main: false, last: None };
    if sink.stopped() {
        return Err(super::QueryError::Cancelled);
    }
    let initial = walk_selected(db, id, scratch, cache, &mut sink);
    if sink.stopped() {
        return Err(super::QueryError::Cancelled);
    }
    let Ok(initial) = initial else {
        return Ok(None);
    };
    let board = sink.last.unwrap_or(initial);
    let check = board.in_check();
    if !check && !wanted.stalemate || check && !wanted.mate && !wanted.check {
        return Ok(Some(false));
    }
    if check && wanted.mate && wanted.check {
        return Ok(Some(true));
    }
    let stuck = board.count_legal_moves() == 0;
    Ok(Some(if check { if stuck { wanted.mate } else { wanted.check } } else { stuck && wanted.stalemate }))
}
