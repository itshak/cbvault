//! The replay stage: a game's main line, replayed once, against the final
//! position (mate, stalemate, check) and the "Position" page's fragment.

use super::Endings;
use super::position::{Pattern, Tracker};
use crate::bridge::{GameHeaderRef, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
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

/// The sink of an ending-only query: the final main-line board.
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

/// The sink of a query with a position fragment: every main-line position
/// through the [`Tracker`], and the final board when endings are wanted too.
struct MainLine<'a> {
    cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
    stopped: std::cell::Cell<bool>,
    /// Whether the last move reported belongs to the main line.
    main: bool,
    /// The number of the last main-line move reported.
    move_number: u16,
    /// The fullmove number of the next main-line move to be played.
    ///
    /// Tracked directly rather than read from `board.fullmove_number()` because
    /// `gigachess` increments `fullmove` on White null moves, whereas standard
    /// chess, PGN and ChessBase only advance the move number after Black moves.
    next_move: u16,
    /// Whether the final position is needed.
    endings: bool,
    last: Option<Board>,
    position: Tracker<'a>,
}

impl MainLine<'_> {
    fn start(&mut self, board: &Board) -> bool {
        self.next_move = board.fullmove_number();
        self.position.start(board);
        self.stopped()
    }
}

impl MoveSink for MainLine<'_> {
    fn play(&mut self, _: &Board, _: u16, main: bool) {
        self.main = main;
        self.move_number = self.next_move;
    }
    fn played(&mut self, board: &Board) {
        if self.main {
            if self.endings {
                self.last = Some(*board);
            }
            let after_white = board.turn() == gigachess::Color::Black;
            if !after_white {
                self.next_move = self.next_move.saturating_add(1);
            }
            self.position.position(board, self.move_number, after_white);
            // The next move is past "Last": no counted position can follow.
            self.position.passed(self.next_move);
        }
    }
    fn branch(&mut self) {}
    fn resume(&mut self) {
        // The main line has ended; a variation takes over.
        self.main = false;
    }
    fn stopped(&self) -> bool {
        let stop = self.stopped.get() || self.cancelled.is_some_and(|f| f());
        self.stopped.set(stop);
        // The main line is reported first: once a variation starts, it is over.
        // A fragment that failed fails the game; one that matched is enough
        // unless the final position is still needed.
        let t = &self.position;
        stop || !self.main || t.decided() && (!t.matched() || !self.endings)
    }
    fn wants_checkers(&self) -> bool {
        self.endings
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

/// Replays `header`'s main line once and tests the wanted endings and the
/// position fragment. `Ok(None)` when the game cannot be replayed.
pub(crate) fn matches_replay(
    replay: &mut SelectedReplay<'_>,
    header: GameHeaderRef<'_>,
    cancelled: Option<&(dyn Fn() -> bool + Sync)>,
    wanted: Endings,
    pattern: Option<&Pattern>,
) -> Result<Option<bool>, super::QueryError> {
    let Some(pattern) = pattern else {
        return final_board_matches(replay, header, cancelled, wanted);
    };
    let is_cancelled = || cancelled.is_some_and(|f| f());
    if is_cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let mut sink = MainLine {
        cancelled,
        stopped: std::cell::Cell::new(false),
        main: true,
        move_number: 0,
        next_move: 0,
        endings: wanted.is_set(),
        last: None,
        position: Tracker::new(pattern),
    };
    let initial = replay.walk_with_start(header, &mut sink, MainLine::start);
    if sink.stopped.get() || is_cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let Ok(initial) = initial else {
        return Ok(None);
    };
    if !sink.position.matched() {
        return Ok(Some(false));
    }
    if !wanted.is_set() {
        return Ok(Some(true));
    }
    Ok(Some(matches_ending(&sink.last.unwrap_or(initial), wanted)))
}

/// Classify the actual native start or final mainline board once.
fn final_board_matches(
    replay: &mut SelectedReplay<'_>,
    header: GameHeaderRef<'_>,
    cancelled: Option<&(dyn Fn() -> bool + Sync)>,
    wanted: Endings,
) -> Result<Option<bool>, super::QueryError> {
    let mut sink = FinalBoard { cancelled, stopped: std::cell::Cell::new(false), main: false, last: None };
    if sink.stopped() {
        return Err(super::QueryError::Cancelled);
    }
    let initial = replay.walk(header, &mut sink);
    if sink.stopped() {
        return Err(super::QueryError::Cancelled);
    }
    let Ok(initial) = initial else {
        return Ok(None);
    };
    Ok(Some(matches_ending(&sink.last.unwrap_or(initial), wanted)))
}

/// Classifies a final position against the wanted endings.
fn matches_ending(board: &Board, wanted: Endings) -> bool {
    let check = board.in_check();
    if !check && !wanted.stalemate || check && !wanted.mate && !wanted.check {
        return false;
    }
    if check && wanted.mate && wanted.check {
        return true;
    }
    let stuck = board.count_legal_moves() == 0;
    if check { if stuck { wanted.mate } else { wanted.check } } else { stuck && wanted.stalemate }
}
