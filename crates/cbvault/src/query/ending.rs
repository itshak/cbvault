//! The replay stage: a game's main line, replayed once, against the final
//! position (mate, stalemate, check), the "Position" page's fragment and the
//! "Material" page.

use super::Endings;
use super::material::Material;
use super::position::{MoveNumbering, Pattern, Predicate, Tracker};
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

/// The sink of a query with a per-position page ("Position", "Material"):
/// every main-line position through each page's [`Tracker`], and the final
/// board when endings are wanted too.
struct MainLine<'a> {
    cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
    stopped: std::cell::Cell<bool>,
    /// Whether the last move reported belongs to the main line.
    main: bool,
    /// Whether variations are also searched for the position fragment.
    include_variations: bool,
    /// The number of the last move reported.
    move_number: u16,
    /// The fullmove number of the next move to be played on the current line.
    ///
    /// Tracked directly rather than read from `board.fullmove_number()` because
    /// `gigachess` increments `fullmove` on White null moves, whereas standard
    /// chess and PGN only advance the move number after Black moves.
    next_move: u16,
    /// Branch-local `(next_move, persistence_run)` captured right before the
    /// last move played, pushed onto `branch_stack` if `branch()` fires.
    pre_move_next_move: u16,
    pre_move_run: u16,
    branch_stack: Vec<(u16, u16)>,
    /// Whether the final main-line position is needed.
    endings: bool,
    last: Option<Board>,
    position: Option<Tracker<'a, Pattern>>,
    /// The "Material" page, on the main line only.
    material: Option<Tracker<'a, Material>>,
    /// Whether a page has failed the game, kept by [`MainLine::settle`] so
    /// that [`MoveSink::stopped`], polled on every token, reads two flags.
    failed: bool,
    /// Whether every page has matched, kept by [`MainLine::settle`].
    matched: bool,
}

impl MainLine<'_> {
    fn start(&mut self, board: &Board) -> bool {
        let numbering = match (&self.position, &self.material) {
            (Some(t), _) => t.numbering(),
            (None, Some(t)) => t.numbering(),
            (None, None) => MoveNumbering::Fen,
        };
        self.next_move = match numbering {
            MoveNumbering::Fen => board.fullmove_number(),
            MoveNumbering::Relative => 1,
        };
        if let Some(t) = &mut self.position {
            t.start(board, self.next_move);
        }
        if let Some(t) = &mut self.material {
            t.start(board, self.next_move);
        }
        self.settle();
        self.stopped()
    }

    /// Records whether a page has failed the game and whether all matched.
    fn settle(&mut self) {
        self.failed = self.position.as_ref().is_some_and(|t| t.decided() && !t.matched())
            || self.material.as_ref().is_some_and(|t| t.decided() && !t.matched());
        self.matched =
            self.position.as_ref().is_none_or(Tracker::matched) && self.material.as_ref().is_none_or(Tracker::matched);
    }
}

impl MoveSink for MainLine<'_> {
    fn play(&mut self, _: &Board, _: u16, main: bool) {
        self.main = main;
        self.pre_move_next_move = self.next_move;
        self.pre_move_run = self.position.as_ref().map_or(0, Tracker::run);
        self.move_number = self.next_move;
    }
    fn played(&mut self, board: &Board) {
        if self.main || self.include_variations {
            if self.main && self.endings {
                self.last = Some(*board);
            }
            let after_white = board.turn() == gigachess::Color::Black;
            if !after_white {
                self.next_move = self.next_move.saturating_add(1);
            }
            if let Some(t) = &mut self.position {
                t.position(board, self.move_number);
                // The next move is past "Last": on mainline-only searches, no
                // further counted position can follow.
                t.passed(self.next_move);
            }
            if self.main
                && let Some(t) = &mut self.material
            {
                t.position(board, self.move_number);
                t.passed(self.next_move);
            }
            self.settle();
        }
    }
    fn branch(&mut self) {
        if self.include_variations {
            self.branch_stack.push((self.pre_move_next_move, self.pre_move_run));
        }
    }
    fn resume(&mut self) {
        // The main line (or current variation) has ended; a pending variation
        // takes over from its branch point.
        if self.main && self.material.as_ref().is_some_and(|t| !t.matched()) {
            // No variation can rescue an unsatisfied mainline-only predicate.
            self.failed = true;
        }
        self.main = false;
        if self.include_variations
            && let Some((saved_next_move, saved_run)) = self.branch_stack.pop()
        {
            self.next_move = saved_next_move;
            if let Some(t) = &mut self.position {
                t.restore_branch(saved_run);
            }
        }
    }
    fn stopped(&self) -> bool {
        let stop = self.stopped.get() || self.cancelled.is_some_and(|f| f());
        self.stopped.set(stop);
        if self.include_variations {
            // Stop once every page matched and either no ending is required
            // or the main line has already finished (so `self.last` is final).
            stop || self.failed || (self.matched && (!self.endings || !self.main))
        } else {
            // The main line is reported first: once a variation starts, it is over.
            // A page that failed fails the game; pages that matched are enough
            // unless the final position is still needed.
            stop || !self.main || self.failed || (self.matched && !self.endings)
        }
    }
    fn wants_checkers(&self) -> bool {
        self.endings
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

/// Replays `header`'s main line once and tests the wanted endings, the
/// position fragment and the material. `Ok(None)` when the game cannot be
/// replayed.
pub(crate) fn matches_replay(
    replay: &mut SelectedReplay<'_>,
    header: GameHeaderRef<'_>,
    cancelled: Option<&(dyn Fn() -> bool + Sync)>,
    wanted: Endings,
    pattern: Option<&Pattern>,
    material: Option<&Material>,
) -> Result<Option<bool>, super::QueryError> {
    if pattern.is_none() && material.is_none() {
        return final_board_matches(replay, header, cancelled, wanted);
    }
    let is_cancelled = || cancelled.is_some_and(|f| f());
    if is_cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let mut sink = MainLine {
        cancelled,
        stopped: std::cell::Cell::new(false),
        main: true,
        include_variations: pattern.is_some_and(|p| p.window().include_variations),
        move_number: 0,
        next_move: 0,
        pre_move_next_move: 0,
        pre_move_run: 0,
        branch_stack: Vec::new(),
        endings: wanted.is_set(),
        last: None,
        position: pattern.map(Tracker::new),
        material: material.map(Tracker::new),
        failed: false,
        matched: false,
    };
    let initial = replay.walk_with_start(header, &mut sink, MainLine::start);
    if sink.stopped.get() || is_cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let Ok(initial) = initial else {
        return Ok(None);
    };
    if !sink.matched {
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
