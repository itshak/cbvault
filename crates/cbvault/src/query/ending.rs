//! The final position of a game: mate, stalemate, check, or none of them.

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

#[derive(Default)]
struct FinalBoard {
    main: bool,
    last: Option<Board>,
}
impl MoveSink for FinalBoard {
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
    fn wants_checkers(&self) -> bool {
        true
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

/// Classify the actual native start or final mainline board once.
pub(crate) fn ending(db: &Database, id: u32, scratch: &mut Vec<u8>, cache: &mut StartCache) -> Option<Ending> {
    let mut sink = FinalBoard::default();
    let initial = walk_selected(db, id, scratch, cache, &mut sink).ok()?;
    let board = sink.last.unwrap_or(initial);
    let check = board.in_check();
    let stuck = board.legal_moves().is_empty();
    Some(match (check, stuck) {
        (true, true) => Ending::Mate,
        (false, true) => Ending::Stalemate,
        (true, false) => Ending::Check,
        (false, false) => Ending::Other,
    })
}
