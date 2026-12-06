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

/// Static page sets let the compiler specialize the common replay traversal
/// for a single tracker, without testing optional material/position pages on
/// every ply. Combined queries still replay each game only once.
trait Pages {
    fn numbering(&self) -> MoveNumbering;
    fn start(&mut self, board: &Board, number: u16);
    fn advance(&mut self, board: &Board, number: u16, next: u16, main: bool);
    fn run(&self) -> u16;
    fn restore(&mut self, run: u16);
    fn mainline_ended(&mut self);
    fn matched(&self) -> bool;
    fn stop(&self, variations: bool, main: bool, endings: bool) -> bool;
}

impl<P: Predicate> Pages for Tracker<'_, P> {
    #[inline]
    fn numbering(&self) -> MoveNumbering {
        Tracker::numbering(self)
    }
    #[inline]
    fn start(&mut self, board: &Board, number: u16) {
        Tracker::start(self, board, number);
    }
    #[inline]
    fn advance(&mut self, board: &Board, number: u16, next: u16, _: bool) {
        self.position(board, number);
        self.passed(next);
    }
    #[inline]
    fn run(&self) -> u16 {
        Tracker::run(self)
    }
    #[inline]
    fn restore(&mut self, run: u16) {
        self.restore_branch(run);
    }
    #[inline]
    fn mainline_ended(&mut self) {}
    #[inline]
    fn matched(&self) -> bool {
        Tracker::matched(self)
    }
    #[inline]
    fn stop(&self, variations: bool, main: bool, endings: bool) -> bool {
        if variations {
            self.matched() && (!endings || !main)
        } else {
            !main || self.decided() && (!self.matched() || !endings)
        }
    }
}

struct Combined<'a> {
    position: Tracker<'a, Pattern>,
    material: Tracker<'a, Material>,
    failed: bool,
    matched: bool,
}
impl Combined<'_> {
    #[inline]
    fn settle(&mut self) {
        self.failed = self.failed
            || self.position.decided() && !self.position.matched()
            || self.material.decided() && !self.material.matched();
        self.matched = self.position.matched() && self.material.matched();
    }
}
impl Pages for Combined<'_> {
    #[inline]
    fn numbering(&self) -> MoveNumbering {
        self.position.numbering()
    }
    #[inline]
    fn start(&mut self, board: &Board, number: u16) {
        self.position.start(board, number);
        self.material.start(board, number);
        self.settle();
    }
    #[inline]
    fn advance(&mut self, board: &Board, number: u16, next: u16, main: bool) {
        self.position.position(board, number);
        self.position.passed(next);
        if main {
            self.material.position(board, number);
            self.material.passed(next);
        }
        self.settle();
    }
    #[inline]
    fn run(&self) -> u16 {
        self.position.run()
    }
    #[inline]
    fn restore(&mut self, run: u16) {
        self.position.restore_branch(run);
    }
    #[inline]
    fn mainline_ended(&mut self) {
        // No variation can rescue an unsatisfied mainline-only predicate.
        self.failed |= !self.material.matched();
    }
    #[inline]
    fn matched(&self) -> bool {
        self.matched
    }
    #[inline]
    fn stop(&self, variations: bool, main: bool, endings: bool) -> bool {
        if variations {
            self.failed || self.matched && (!endings || !main)
        } else {
            !main || self.failed || self.matched && !endings
        }
    }
}

/// Common replay and variation traversal, statically specialized by page set.
struct MainLine<'a, P> {
    cancelled: Option<&'a (dyn Fn() -> bool + Sync)>,
    stopped: std::cell::Cell<bool>,
    main: bool,
    include_variations: bool,
    move_number: u16,
    /// Standard fullmove labels advance only after Black, including null moves.
    next_move: u16,
    pre_move_next_move: u16,
    pre_move_run: u16,
    branch_stack: Vec<(u16, u16)>,
    endings: bool,
    last: Option<Board>,
    pages: P,
}

impl<P: Pages> MainLine<'_, P> {
    fn start(&mut self, board: &Board) -> bool {
        self.next_move = match self.pages.numbering() {
            MoveNumbering::Fen => board.fullmove_number(),
            MoveNumbering::Relative => 1,
        };
        self.pages.start(board, self.next_move);
        self.stopped()
    }
}

impl<P: Pages> MoveSink for MainLine<'_, P> {
    fn play(&mut self, _: &Board, _: u16, main: bool) {
        self.main = main;
        self.pre_move_next_move = self.next_move;
        self.pre_move_run = self.pages.run();
        self.move_number = self.next_move;
    }
    fn played(&mut self, board: &Board) {
        if self.main || self.include_variations {
            if self.main && self.endings {
                self.last = Some(*board);
            }
            if board.turn() != gigachess::Color::Black {
                self.next_move = self.next_move.saturating_add(1);
            }
            self.pages.advance(board, self.move_number, self.next_move, self.main);
        }
    }
    fn branch(&mut self) {
        if self.include_variations {
            self.branch_stack.push((self.pre_move_next_move, self.pre_move_run));
        }
    }
    fn resume(&mut self) {
        if self.main {
            self.pages.mainline_ended();
        }
        self.main = false;
        if self.include_variations
            && let Some((saved_next_move, saved_run)) = self.branch_stack.pop()
        {
            self.next_move = saved_next_move;
            self.pages.restore(saved_run);
        }
    }
    fn stopped(&self) -> bool {
        let stop = self.stopped.get() || self.cancelled.is_some_and(|f| f());
        self.stopped.set(stop);
        stop || self.pages.stop(self.include_variations, self.main, self.endings)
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
    match (pattern, material) {
        (None, None) => final_board_matches(replay, header, cancelled, wanted),
        (Some(p), None) => {
            replay_pages(replay, header, cancelled, wanted, p.window().include_variations, Tracker::new(p))
        }
        (None, Some(m)) => replay_pages(replay, header, cancelled, wanted, false, Tracker::new(m)),
        (Some(p), Some(m)) => replay_pages(
            replay,
            header,
            cancelled,
            wanted,
            p.window().include_variations,
            Combined { position: Tracker::new(p), material: Tracker::new(m), failed: false, matched: false },
        ),
    }
}

fn replay_pages<P: Pages>(
    replay: &mut SelectedReplay<'_>,
    header: GameHeaderRef<'_>,
    cancelled: Option<&(dyn Fn() -> bool + Sync)>,
    wanted: Endings,
    include_variations: bool,
    pages: P,
) -> Result<Option<bool>, super::QueryError> {
    let is_cancelled = || cancelled.is_some_and(|f| f());
    if is_cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let mut sink = MainLine {
        cancelled,
        stopped: std::cell::Cell::new(false),
        main: true,
        include_variations,
        move_number: 0,
        next_move: 0,
        pre_move_next_move: 0,
        pre_move_run: 0,
        branch_stack: Vec::new(),
        endings: wanted.is_set(),
        last: None,
        pages,
    };
    let initial = replay.walk_with_start(header, &mut sink, MainLine::start);
    if sink.stopped.get() || is_cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let Ok(initial) = initial else {
        return Ok(None);
    };
    if !sink.pages.matched() {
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
