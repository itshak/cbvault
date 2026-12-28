//! The "Manoeuvres" page: games in which a sequence of moves was played.
//!
//! A [`Manoeuvre`] is a list of [`ManoeuvreStep`]s, a window of move numbers and a
//! length. The matcher keeps, per step, only the latest ply a partial match
//! may have started at, so a ply costs one test per step and no allocation.
//! `docs/search.md` states the exact semantics and which of them were measured.

use chessdb::query::{QueryError, Result};
use gigachess::move_event::{MoveAction, MoveEvent};
use gigachess::{Board, Color, Move, Role};

/// Most steps of an ordered manoeuvre.
pub const MAX_ORDERED_STEPS: usize = 16;
/// Most steps of an unordered manoeuvre: its state is one cell per subset.
pub const MAX_UNORDERED_STEPS: usize = 8;

/// What a step demands of the captured piece.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepCapture {
    /// The step says nothing about captures.
    #[default]
    Unspecified,
    /// The move captures nothing.
    Nothing,
    /// The move captures any piece.
    Any,
    /// The move captures this piece.
    Role(Role),
}

/// What a step demands of a promotion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepPromotion {
    /// The step says nothing about promotions.
    #[default]
    Unspecified,
    /// The move promotes, to any piece.
    Any,
    /// The move promotes to this piece.
    Role(Role),
}

/// One move of a manoeuvre. Every condition given must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManoeuvreStep {
    /// The step must *not* occur (`~`).
    pub absent: bool,
    /// The side that moves, or either.
    pub side: Option<Color>,
    /// The piece that moves, or any.
    pub piece: Option<Role>,
    /// The squares the move may start from.
    pub from: u64,
    /// The squares the move may end on. Castling ends on the king's square.
    pub to: u64,
    /// The captured piece; en passant captures a pawn.
    pub capture: StepCapture,
    /// The promotion.
    pub promotion: StepPromotion,
    /// The move gives check (mate included).
    pub check: bool,
    /// The move gives check with two pieces.
    pub double_check: bool,
    /// The move mates.
    pub mate: bool,
    /// The move stalemates.
    pub stalemate: bool,
}

impl Default for ManoeuvreStep {
    fn default() -> Self {
        Self {
            absent: false,
            side: None,
            piece: None,
            from: u64::MAX,
            to: u64::MAX,
            capture: StepCapture::default(),
            promotion: StepPromotion::default(),
            check: false,
            double_check: false,
            mate: false,
            stalemate: false,
        }
    }
}

impl ManoeuvreStep {
    fn needs_checkers(&self) -> bool {
        self.check || self.double_check || self.mate || self.stalemate
    }

    /// The same step for the other side of the board: g1 becomes g8.
    fn mirrored(self) -> Self {
        Self { side: self.side.map(Color::other), from: self.from.swap_bytes(), to: self.to.swap_bytes(), ..self }
    }

    /// The conditions known before the move is made.
    fn holds_before(&self, e: &MoveEvent) -> bool {
        let MoveAction::Piece { mover, from, to, resulting_role, captured, .. } = e.action else {
            return false; // a null move is not a move of any piece
        };
        self.side.is_none_or(|s| s == e.side)
            && self.piece.is_none_or(|p| p == mover.role)
            && self.from & (1 << from.index()) != 0
            && self.to & (1 << to.index()) != 0
            && match self.capture {
                StepCapture::Unspecified => true,
                StepCapture::Nothing => captured.is_none(),
                StepCapture::Any => captured.is_some(),
                StepCapture::Role(r) => captured.is_some_and(|c| c.piece.role == r),
            }
            && match self.promotion {
                StepPromotion::Unspecified => true,
                StepPromotion::Any => resulting_role != mover.role,
                StepPromotion::Role(r) => resulting_role != mover.role && resulting_role == r,
            }
    }

    /// The conditions on the position after the move, whose checkers are fresh.
    fn holds_after(&self, after: &Board) -> bool {
        let checkers = after.checkers_bb().count_ones();
        (!self.check || checkers > 0)
            && (!self.double_check || checkers > 1)
            && (!self.mate || (checkers > 0 && after.legal_moves().is_empty()))
            && (!self.stalemate || (checkers == 0 && after.legal_moves().is_empty()))
    }
}

/// A sequence of moves to look for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manoeuvre {
    /// The steps. A step with [`ManoeuvreStep::absent`] may only be the second of two
    /// ordered steps, and only without a narrower window than moves 0 to 200.
    pub steps: Vec<ManoeuvreStep>,
    /// The steps occur in the order given; otherwise in any order, each on a
    /// move of its own.
    pub ordered: bool,
    /// Also look for the manoeuvre with colours and ranks exchanged.
    pub mirror: bool,
    /// First move number of the window. A move's number is that of the
    /// position it leads to: 4.Nf3 counts as 4, and 4...h6 as 5.
    pub first: u32,
    /// Last move number of the window.
    pub last: u32,
    /// Most plies from the first matched move to the last one.
    pub length: u32,
    /// Look in the variations too. Each line is searched as played from the
    /// start of the game, without the moves it replaces.
    pub include_variations: bool,
}

impl Manoeuvre {
    /// `steps` with the dialog's defaults: ordered, moves 0 to 200, length 6,
    /// main line only.
    pub fn new(steps: Vec<ManoeuvreStep>) -> Self {
        Self { steps, ordered: true, mirror: false, first: 0, last: 200, length: 6, include_variations: false }
    }

    /// Whether the manoeuvre can be searched for, before any record is read.
    pub fn validate(&self) -> Result<()> {
        if self.steps.is_empty() {
            return Err(QueryError::Invalid("a manoeuvre needs at least one step"));
        }
        if self.first > self.last {
            return Err(QueryError::Invalid("invalid manoeuvre move window"));
        }
        if self.steps.iter().any(|s| s.from == 0 || s.to == 0) {
            return Err(QueryError::Invalid("a manoeuvre step without squares"));
        }
        let limit = if self.ordered { MAX_ORDERED_STEPS } else { MAX_UNORDERED_STEPS };
        if self.steps.len() > limit {
            return Err(QueryError::ResourceLimit);
        }
        if self.steps.iter().any(|s| s.absent) {
            let measured = self.ordered && matches!(self.steps.as_slice(), [a, b] if !a.absent && b.absent);
            if !measured {
                return Err(QueryError::Unsupported("a Not step is only defined after one ordinary, ordered step"));
            }
            if self.first > 1 || self.last < 200 {
                return Err(QueryError::Unsupported("how a move window applies to a Not step is not established"));
            }
        }
        if (self.length as usize) < self.steps.len() - 1 || self.length == 0 {
            return Err(QueryError::Invalid("the manoeuvre length is shorter than its steps"));
        }
        Ok(())
    }
}

/// No partial match.
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
enum Mode {
    /// Cell `i`: the latest start of a match of steps `0..=i`.
    Ordered,
    /// Cell `s`: the latest first ply of distinct moves matching the steps in `s`.
    Unordered,
    /// Cell 0: the earliest first step not yet followed by the absent one.
    Absent,
}

/// A validated manoeuvre, ready to test moves.
#[derive(Debug)]
pub(crate) struct Compiled {
    /// The steps as given, then, for the mirror, the exchanged ones.
    tracks: Vec<Vec<ManoeuvreStep>>,
    mode: Mode,
    cells: usize,
    first: u32,
    last: u32,
    length: u32,
    pub(crate) variations: bool,
    pub(crate) checkers: bool,
}

impl Compiled {
    pub(crate) fn new(m: &Manoeuvre) -> Result<Self> {
        m.validate()?;
        let mut tracks = vec![m.steps.clone()];
        if m.mirror {
            let mirrored: Vec<ManoeuvreStep> = m.steps.iter().map(|s| s.mirrored()).collect();
            if mirrored != m.steps {
                tracks.push(mirrored);
            }
        }
        let mode = match m.steps.as_slice() {
            [_, b] if b.absent => Mode::Absent,
            _ if m.ordered => Mode::Ordered,
            _ => Mode::Unordered,
        };
        Ok(Self {
            tracks,
            mode,
            cells: match mode {
                Mode::Ordered => m.steps.len(),
                Mode::Unordered => 1 << m.steps.len(),
                Mode::Absent => 1,
            },
            first: m.first,
            last: m.last,
            length: m.length,
            variations: m.include_variations,
            checkers: m.steps.iter().any(ManoeuvreStep::needs_checkers),
        })
    }

    /// The state of a line on which nothing has been played.
    pub(crate) fn reset(&self, state: &mut Vec<u32>) {
        state.clear();
        state.resize(self.cells * self.tracks.len(), NONE);
    }

    /// The steps `mv` may match, as one bit per step and 16 bits per track.
    #[inline]
    pub(crate) fn before(&self, board: &Board, mv: u16) -> u32 {
        let mv = Move(mv);
        if mv.is_null() {
            return 0;
        }
        // Origins are the cheap filter; castling's destination needs the event.
        let origin = 1u64 << mv.from().index();
        let side = board.turn();
        let near = |s: &ManoeuvreStep| s.from & origin != 0 && s.side.is_none_or(|c| c == side);
        if !self.tracks.iter().flatten().any(near) {
            return 0;
        }
        let Some(event) = MoveEvent::from_validated(board, mv) else { return 0 };
        let mut hits = 0;
        for (t, steps) in self.tracks.iter().enumerate() {
            for (i, s) in steps.iter().enumerate() {
                if s.holds_before(&event) {
                    hits |= 1 << (16 * t + i);
                }
            }
        }
        hits
    }

    /// Records the move that led to `after`, the position at `ply`. Returns
    /// whether the manoeuvre is complete.
    #[inline]
    pub(crate) fn after(&self, state: &mut [u32], mut hits: u32, after: &Board, ply: u32) -> bool {
        if self.checkers && hits != 0 {
            let mut left = hits;
            while left != 0 {
                let bit = left.trailing_zeros() as usize;
                left &= left - 1;
                if !self.tracks[bit / 16][bit % 16].holds_after(after) {
                    hits &= !(1 << bit);
                }
            }
        }
        if hits == 0 && !matches!(self.mode, Mode::Absent) {
            return false;
        }
        let in_window = (self.first..=self.last).contains(&u32::from(after.fullmove_number()));
        for (t, cells) in state.chunks_exact_mut(self.cells).enumerate() {
            let hits = (hits >> (16 * t)) & 0xffff;
            if self.step(cells, hits, in_window, ply) {
                return true;
            }
        }
        false
    }

    #[inline]
    fn step(&self, cells: &mut [u32], hits: u32, in_window: bool, ply: u32) -> bool {
        let reaches = |start: u32| start != NONE && ply - start <= self.length;
        match self.mode {
            Mode::Ordered => {
                if !in_window {
                    return false;
                }
                // Last step first, so one move never serves two steps.
                for i in (0..cells.len()).rev() {
                    if hits & (1 << i) == 0 {
                        continue;
                    }
                    if i == 0 {
                        cells[0] = ply;
                    } else if reaches(cells[i - 1]) {
                        cells[i] = cells[i - 1];
                    }
                }
                hits & (1 << (cells.len() - 1)) != 0 && reaches(cells[cells.len() - 1])
            }
            Mode::Unordered => {
                if !in_window || hits == 0 {
                    return false;
                }
                // Larger subsets first, so one move never serves two steps.
                for set in (0..cells.len()).rev() {
                    let start = if set == 0 { ply } else { cells[set] };
                    if !reaches(start) {
                        continue;
                    }
                    let mut free = hits & !(set as u32);
                    while free != 0 {
                        let grown = set | (free & free.wrapping_neg()) as usize;
                        free &= free - 1;
                        if cells[grown] == NONE || cells[grown] < start {
                            cells[grown] = start;
                        }
                    }
                }
                reaches(cells[cells.len() - 1])
            }
            Mode::Absent => {
                // Validation allows no window here, so the absent step is
                // looked for over the whole length.
                if cells[0] != NONE && ply - cells[0] > self.length {
                    return true;
                }
                if hits & 2 != 0 {
                    cells[0] = NONE;
                }
                if hits & 1 != 0 && in_window && cells[0] == NONE {
                    cells[0] = ply;
                }
                false
            }
        }
    }

    /// Whether the end of a line completes the manoeuvre: the absent step can
    /// no longer occur.
    pub(crate) fn line_end(&self, state: &[u32]) -> bool {
        matches!(self.mode, Mode::Absent) && state.iter().any(|&c| c != NONE)
    }

    /// Whether no later move of the line can complete the manoeuvre.
    pub(crate) fn exhausted(&self, state: &[u32], after: &Board) -> bool {
        u32::from(after.fullmove_number()) > self.last && !self.line_end(state)
    }
}

/// Parses `;`-separated steps in the notation of ChessBase's own list, for
/// example `wB??h7xP+; bKg8h7xB; wN??g5`.
///
/// A step is `[~]SIDE PIECE FROM TO [xPIECE] [=PIECE] [SUFFIX]` without
/// blanks: the side is `w`, `b` or `a` (either); a piece is one of `KQRBNP` or
/// `?`; a square is two characters of which each may be `?` or `-` (any);
/// `x0` means "captures nothing". The suffix is `+` check, `#` mate or, in
/// CBVault only, `++` double check and `$` stalemate.
pub fn parse_manoeuvre(text: &str) -> Result<Vec<ManoeuvreStep>> {
    text.split(';').map(|s| parse_step(s.trim())).collect()
}

fn parse_step(text: &str) -> Result<ManoeuvreStep> {
    const BAD: QueryError = QueryError::Invalid("bad manoeuvre step: use for example wN??g5, wB??h7xP+ or ~b?????xN");
    fn role(c: u8) -> Option<Role> {
        Some(match c {
            b'K' => Role::King,
            b'Q' => Role::Queen,
            b'R' => Role::Rook,
            b'B' => Role::Bishop,
            b'N' => Role::Knight,
            b'P' => Role::Pawn,
            _ => return None,
        })
    }
    fn squares(file: u8, rank: u8) -> Option<u64> {
        let any = |c| c == b'?' || c == b'-';
        let files = match file {
            b'a'..=b'h' => 0x0101_0101_0101_0101 << (file - b'a'),
            c if any(c) => u64::MAX,
            _ => return None,
        };
        let ranks = match rank {
            b'1'..=b'8' => 0xff << (8 * (rank - b'1')),
            c if any(c) => u64::MAX,
            _ => return None,
        };
        Some(files & ranks)
    }

    let (absent, body) = match text.strip_prefix('~') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let &[side, piece, f1, r1, f2, r2, ref rest @ ..] = body.as_bytes() else { return Err(BAD) };
    let mut step = ManoeuvreStep {
        absent,
        side: match side {
            b'w' => Some(Color::White),
            b'b' => Some(Color::Black),
            b'a' => None,
            _ => return Err(BAD),
        },
        piece: if piece == b'?' { None } else { Some(role(piece).ok_or(BAD)?) },
        from: squares(f1, r1).ok_or(BAD)?,
        to: squares(f2, r2).ok_or(BAD)?,
        ..ManoeuvreStep::default()
    };
    let mut rest = rest;
    if let [b'x', c, tail @ ..] = rest {
        step.capture = match c {
            b'0' => StepCapture::Nothing,
            b'?' | b'-' => StepCapture::Any,
            b'K' => return Err(QueryError::Invalid("a king cannot be captured")),
            _ => StepCapture::Role(role(*c).ok_or(BAD)?),
        };
        rest = tail;
    }
    if let [b'=', c, tail @ ..] = rest {
        step.promotion = match c {
            b'?' | b'-' => StepPromotion::Any,
            b'K' | b'P' => return Err(QueryError::Invalid("a pawn promotes to a queen, rook, bishop or knight")),
            _ => StepPromotion::Role(role(*c).ok_or(BAD)?),
        };
        rest = tail;
    }
    match rest {
        b"" => {}
        b"+" => step.check = true,
        b"++" => step.double_check = true,
        b"#" => step.mate = true,
        b"$" => step.stalemate = true,
        b"^" => return Err(QueryError::Unsupported("the Win box (^) needs an engine evaluation")),
        b":" => return Err(QueryError::Unsupported("the Only move box (:) needs an engine evaluation")),
        _ => return Err(BAD),
    }
    Ok(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: &str) -> Vec<ManoeuvreStep> {
        parse_manoeuvre(text).expect("a manoeuvre")
    }

    #[test]
    fn notation_covers_every_box() {
        let s = steps("wB??f7xP+")[0];
        assert_eq!((s.side, s.piece), (Some(Color::White), Some(Role::Bishop)));
        assert_eq!((s.from, s.to), (u64::MAX, 1 << 53));
        assert_eq!((s.capture, s.check, s.absent), (StepCapture::Role(Role::Pawn), true, false));
    }

    #[test]
    fn jokers_are_per_character() {
        let s = steps("a??3?3")[0];
        assert_eq!((s.side, s.piece, s.from, s.to), (None, None, 0xff_0000, 0xff_0000));
        assert_eq!(steps("w?e???")[0].from, 0x1010_1010_1010_1010);
        assert_eq!(steps("w?----"), steps("w?????"));
        assert_eq!(steps("~b?????x0=N")[0].capture, StepCapture::Nothing);
        assert_eq!(steps("wP????x?=?")[0].promotion, StepPromotion::Any);
        assert!(steps("w?????++")[0].double_check && steps("w?????$")[0].stalemate && steps("w?????#")[0].mate);
    }

    #[test]
    fn malformed_steps_are_invalid_and_engine_boxes_unsupported() {
        for bad in [
            "", "w", "wN??g", "xN??g5", "wX??g5", "wN??i5", "wN??g9", "wN??g5!", "wN??g5;", "wNçg5", "wP????=K",
            "wQ????xK",
        ] {
            assert!(matches!(parse_manoeuvre(bad), Err(QueryError::Invalid(_))), "{bad:?}");
        }
        for engine in ["wN??g5^", "bK??e8:"] {
            assert!(matches!(parse_manoeuvre(engine), Err(QueryError::Unsupported(_))), "{engine:?}");
        }
    }

    #[test]
    fn undefined_manoeuvres_are_refused() {
        let with = |text: &str, set: fn(&mut Manoeuvre)| {
            let mut m = Manoeuvre::new(steps(text));
            set(&mut m);
            m.validate()
        };
        assert!(with("wN??g5", |_| ()).is_ok());
        assert!(with("wN??g5; ~b?????xN", |_| ()).is_ok());
        for text in ["~wN??g5", "~wN??g5; wN??g5", "wN??g5; wN??f3; ~b?????", "wN??g5; ~b?????; ~w?????"] {
            assert!(matches!(with(text, |_| ()), Err(QueryError::Unsupported(_))), "{text}");
        }
        assert!(matches!(with("wN??g5; ~b?????", |m| m.ordered = false), Err(QueryError::Unsupported(_))));
        assert!(matches!(with("wN??g5; ~b?????", |m| m.last = 40), Err(QueryError::Unsupported(_))));
        assert!(matches!(with("wN??g5", |m| m.steps.clear()), Err(QueryError::Invalid(_))));
        assert!(matches!(with("wN??g5", |m| m.first = 201), Err(QueryError::Invalid(_))));
        assert!(matches!(with("wN??g5; w?????; w?????", |m| m.length = 1), Err(QueryError::Invalid(_))));
        assert!(matches!(
            with("wN??g5", |m| m.steps = vec![ManoeuvreStep::default(); 17]),
            Err(QueryError::ResourceLimit)
        ));
        assert!(matches!(
            with("wN??g5", |m| {
                m.steps = vec![ManoeuvreStep::default(); 9];
                m.ordered = false;
                m.length = 20;
            }),
            Err(QueryError::ResourceLimit)
        ));
    }

    /// Every assignment of plies to steps, straight from the definition.
    fn oracle(line: &[(u32, bool)], n: usize, length: u32, mode: Mode) -> bool {
        fn assign(line: &[(u32, bool)], n: usize, length: u32, ordered: bool, chosen: &mut Vec<usize>) -> bool {
            if chosen.len() == n {
                let (lo, hi) = (chosen.iter().min().unwrap(), chosen.iter().max().unwrap());
                return (hi - lo) as u32 <= length;
            }
            (0..line.len()).any(|p| {
                let (hits, inside) = line[p];
                if !inside
                    || hits & (1 << chosen.len()) == 0
                    || chosen.contains(&p)
                    || (ordered && chosen.last().is_some_and(|&l| l >= p))
                {
                    return false;
                }
                chosen.push(p);
                let found = assign(line, n, length, ordered, chosen);
                chosen.pop();
                found
            })
        }
        match mode {
            Mode::Absent => (0..line.len()).any(|p| {
                line[p].0 & 1 != 0
                    && line[p].1
                    && !line[p + 1..].iter().take(length as usize).any(|(hits, _)| hits & 2 != 0)
            }),
            _ => assign(line, n, length, matches!(mode, Mode::Ordered), &mut Vec::new()),
        }
    }

    #[test]
    fn the_matcher_agrees_with_every_assignment() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = |bound: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % bound
        };
        let mut found = [[0u32; 2]; 3];
        for round in 0..60_000u32 {
            let which = (round % 3) as usize;
            let mode = [Mode::Ordered, Mode::Unordered, Mode::Absent][which];
            let n = if which == 2 { 2 } else { 1 + next(4) as usize };
            let mut m = Manoeuvre::new(vec![ManoeuvreStep::default(); n]);
            m.ordered = which != 1;
            m.length = (n as u32 - 1).max(1) + next(5) as u32;
            if which == 2 {
                m.steps[1].absent = true;
            }
            let c = Compiled::new(&m).expect("a valid manoeuvre");
            let line: Vec<(u32, bool)> =
                (0..1 + next(12)).map(|_| ((next(1 << n) & next(1 << n)) as u32, next(8) != 0)).collect();
            let mut state = Vec::new();
            c.reset(&mut state);
            let got = line.iter().zip(1u32..).any(|(&(hits, inside), ply)| c.step(&mut state, hits, inside, ply))
                || c.line_end(&state);
            assert_eq!(got, oracle(&line, n, m.length, mode), "{m:?} on {line:?}");
            found[which][usize::from(got)] += 1;
        }
        assert!(found.iter().flatten().all(|&n| n > 1_000), "both answers are exercised: {found:?}");
    }
}
