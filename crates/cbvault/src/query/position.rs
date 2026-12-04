//! The "Position" page of ChessBase's search dialog: a partial position that
//! must stand on the board at some point of a game's main line.
//!
//! [`PositionQuery`] holds the page's three boards and its options:
//!
//! - **Look for**: every man set here stands on its square.
//! - **Or**: at least one of the men set here stands on its square. A square
//!   may hold several alternatives.
//! - **Exclude**: none of the men set here stands on its square. A square may
//!   hold several.
//! - **Mirror**: the fragment is also looked for reflected across the
//!   horizontal axis, top to bottom with the colours swapped (horizontal), and
//!   across the vertical axis, left to right (vertical).
//! - **First, Length, Last**: as ChessBase answers them, the positions from
//!   the start through move `max(last, first + 1)` count, and the one after
//!   White's following move; the fragment must stand in `length` consecutive
//!   positions of them.
//!
//! A man is a piece of a colour, or the dialog's "joker": any man of a colour.
//!
//! The fragment compiles to one set of bitboards per orientation, so testing a
//! position is a few integer operations and no allocation.

use gigachess::{Board, Color, Role};

/// What may stand on a square of a fragment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Man {
    /// A piece of a colour.
    Piece(Color, Role),
    /// Any man of a colour: the dialog's white or black joker.
    Any(Color),
}

impl Man {
    /// The man with its colour swapped.
    fn swapped(self) -> Man {
        match self {
            Man::Piece(c, r) => Man::Piece(c.other(), r),
            Man::Any(c) => Man::Any(c.other()),
        }
    }
}

/// One board of the page: men on squares (0 = a1 … 63 = h8).
///
/// On the "Or" and "Exclude" boards a square may hold several men.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fragment {
    /// The men and their squares.
    pub men: Vec<(u8, Man)>,
}

impl Fragment {
    /// Whether nothing is set on this board.
    pub fn is_empty(&self) -> bool {
        self.men.is_empty()
    }
}

/// How move numbers are assigned to positions during a position search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveNumbering {
    /// Use each position's game/FEN fullmove number: starts at the initial
    /// board's fullmove number and advances after each Black move.
    #[default]
    Fen,
    /// Number moves relative to the start of the record: the initial board and
    /// first move are labelled move 1 regardless of a custom FEN fullmove
    /// number, advancing after each Black move (preserving turn semantics).
    Relative,
}

/// The "Position" search predicate: a partial board that must stand on the
/// board within the bounded move window `first..=last`.
///
/// Defaults: empty boards, no mirror, moves 1 to 40, `length` 1,
/// [`MoveNumbering::Fen`], mainline only (`include_variations: false`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PositionQuery {
    /// The "Look for" board.
    pub look_for: Fragment,
    /// The "Or" board.
    pub or: Fragment,
    /// The "Exclude" board.
    pub exclude: Fragment,
    /// "Mirror: Horizontal": also look for the fragment reflected across the
    /// horizontal axis (ranks 1↔8), with the colours swapped.
    pub mirror_horizontal: bool,
    /// "Mirror: Vertical": also look for the fragment reflected across the
    /// vertical axis (files a↔h).
    pub mirror_vertical: bool,
    /// First counted move number (inclusive, >= 1).
    pub first: u16,
    /// "Length": how many consecutive counted positions (plies) within
    /// `first..=last` the fragment must stand in.
    pub length: u16,
    /// Last counted move number (inclusive, >= `first`).
    pub last: u16,
    /// Whether `first` and `last` refer to FEN fullmove numbers or
    /// record-relative move numbers.
    pub numbering: MoveNumbering,
    /// Also search variation branches (branch-local state; persistence never
    /// spans unrelated branches). Default `false` (main line only).
    pub include_variations: bool,
    /// "Sacrifice": unsupported without an independently specified algorithm.
    pub sacrifice: bool,
}

impl Default for PositionQuery {
    fn default() -> PositionQuery {
        PositionQuery {
            look_for: Fragment::default(),
            or: Fragment::default(),
            exclude: Fragment::default(),
            mirror_horizontal: false,
            mirror_vertical: false,
            first: 1,
            length: 1,
            last: 40,
            numbering: MoveNumbering::default(),
            include_variations: false,
            sacrifice: false,
        }
    }
}

impl PositionQuery {
    /// Checks the page is answerable, before any database I/O.
    pub(crate) fn validate(&self) -> Result<(), super::QueryError> {
        use super::QueryError::{Invalid, Unsupported};
        if self.sacrifice {
            return Err(Unsupported("\"Sacrifice\": which sacrifices ChessBase finds is not established"));
        }
        if self.look_for.is_empty() && self.or.is_empty() && self.exclude.is_empty() {
            return Err(Invalid("a position search needs at least one man on a board"));
        }
        let boards = [&self.look_for, &self.or, &self.exclude];
        if boards.iter().any(|b| b.men.iter().any(|&(sq, _)| sq > 63)) {
            return Err(Invalid("a square is outside the board"));
        }
        for (i, &(sq, _)) in self.look_for.men.iter().enumerate() {
            if self.look_for.men[..i].iter().any(|&(s, _)| s == sq) {
                return Err(Invalid("the \"Look for\" board has two men on one square"));
            }
        }
        if self.first == 0 || self.length == 0 || self.first > self.last {
            return Err(Invalid("First, Length and Last need 1 <= First <= Last and Length >= 1"));
        }
        Ok(())
    }
}

/// One board compiled for one orientation: bitboards per colour and role
/// (`[colour][role]`, colours as `Color::index`) and per colour for jokers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Masks {
    pieces: [[u64; 6]; 2],
    any: [u64; 2],
}

impl Masks {
    fn of(fragment: &Fragment, flip_files: bool, flip_ranks: bool) -> Masks {
        let mut m = Masks::default();
        for &(sq, man) in &fragment.men {
            let mut sq = sq;
            if flip_files {
                sq ^= 7;
            }
            let man = if flip_ranks {
                sq ^= 56;
                man.swapped()
            } else {
                man
            };
            let bit = 1u64 << sq;
            match man {
                Man::Piece(c, r) => m.pieces[c.index()][r.index()] |= bit,
                Man::Any(c) => m.any[c.index()] |= bit,
            }
        }
        m
    }

    fn is_empty(&self) -> bool {
        self.any == [0; 2] && self.pieces.iter().all(|p| *p == [0; 6])
    }
}

const ROLES: [Role; 6] = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King];

/// P3's selective bitboard primitive. Lane order matches PlyByte's existing
/// conservative reachability summary: white roles, black roles, white and
/// black occupancy. Only the precompiled active lanes are read.
#[inline]
fn holds_lanes(
    board: &Board,
    required: &[u64; 14],
    alternatives: &[u64; 14],
    forbidden: &[u64; 14],
    active: &[usize],
    has_or: bool,
) -> bool {
    const COLORS: [Color; 2] = [Color::White, Color::Black];
    const ROLES: [Role; 6] = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King];
    let mut or_match = !has_or;
    for &i in active {
        let have = if i < 12 { board.piece_bb(COLORS[i / 6], ROLES[i % 6]) } else { board.occ_color(COLORS[i - 12]) };
        if have & required[i] != required[i] || have & forbidden[i] != 0 {
            return false;
        }
        or_match |= have & alternatives[i] != 0;
    }
    or_match
}

// Alternative kernel uses the exact same active-lane primitive as PlyByte.
// Fixed-size active lane list: no extra heap allocation for the compiler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Oriented {
    required: [u64; 14],
    alternatives: [u64; 14],
    forbidden: [u64; 14],
    active: [usize; 14],
    count: usize,
    has_or: bool,
}
impl Oriented {
    fn compile(look_for: Masks, or: Masks, exclude: Masks) -> Self {
        fn lanes(m: Masks) -> [u64; 14] {
            let mut out = [0u64; 14];
            for (i, c) in [Color::White, Color::Black].into_iter().enumerate() {
                for (j, r) in ROLES.into_iter().enumerate() {
                    out[i * 6 + j] = m.pieces[c.index()][r.index()];
                }
                out[12 + i] = m.any[c.index()];
            }
            out
        }
        let required = lanes(look_for);
        let alternatives = lanes(or);
        let forbidden = lanes(exclude);
        let mut active = [0usize; 14];
        let mut count = 0;
        for i in 0..14 {
            if required[i] | alternatives[i] | forbidden[i] != 0 {
                active[count] = i;
                count += 1;
            }
        }
        Self { required, alternatives, forbidden, active, count, has_or: !or.is_empty() }
    }
    #[inline]
    fn holds(&self, board: &Board) -> bool {
        holds_lanes(board, &self.required, &self.alternatives, &self.forbidden, &self.active[..self.count], self.has_or)
    }
}

/// A [`PositionQuery`] ready to test positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    orientations: Vec<Oriented>,
    first: u16,
    length: u16,
    last: u16,
    numbering: MoveNumbering,
    include_variations: bool,
}

impl Pattern {
    pub(crate) fn new(query: &PositionQuery) -> Pattern {
        let mut orientations: Vec<Oriented> = Vec::with_capacity(4);
        let mut add = |flip_files: bool, flip_ranks: bool| {
            let o = Oriented::compile(
                Masks::of(&query.look_for, flip_files, flip_ranks),
                Masks::of(&query.or, flip_files, flip_ranks),
                Masks::of(&query.exclude, flip_files, flip_ranks),
            );
            // A symmetric fragment reflects onto itself: test it once.
            if !orientations.contains(&o) {
                orientations.push(o);
            }
        };
        add(false, false);
        // The axis is the one each box names: "Vertical" reflects the files
        // across the vertical axis, "Horizontal" the ranks (and colours)
        // across the horizontal one.
        if query.mirror_vertical {
            add(true, false);
        }
        if query.mirror_horizontal {
            add(false, true);
        }
        if query.mirror_horizontal && query.mirror_vertical {
            add(true, true);
        }
        Pattern {
            orientations,
            first: query.first,
            length: query.length,
            last: query.last,
            numbering: query.numbering,
            include_variations: query.include_variations,
        }
    }

    #[inline]
    pub(crate) fn include_variations(&self) -> bool {
        self.include_variations
    }

    #[inline]
    fn holds(&self, board: &Board) -> bool {
        self.orientations.iter().any(|o| o.holds(board))
    }
}

/// Follows a game's line(s) through a [`Pattern`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tracker<'a> {
    pattern: &'a Pattern,
    run: u16,
    /// `Some` once the answer for the whole record is known.
    decided: Option<bool>,
}

impl<'a> Tracker<'a> {
    pub(crate) fn new(pattern: &'a Pattern) -> Tracker<'a> {
        Tracker { pattern, run: 0, decided: None }
    }

    #[inline]
    pub(crate) fn numbering(&self) -> MoveNumbering {
        self.pattern.numbering
    }

    #[inline]
    pub(crate) fn run(&self) -> u16 {
        self.run
    }

    /// Restore branch-local persistence run when resuming a pending variation.
    #[inline]
    pub(crate) fn restore_branch(&mut self, run: u16) {
        self.run = run;
    }

    /// Evaluates the initial board at its configured starting move number.
    #[inline]
    pub(crate) fn start(&mut self, board: &Board, start_move: u16) {
        self.position(board, start_move);
    }

    /// Evaluates a position at `move_number` against the bounded window
    /// `first..=last`.
    #[inline]
    pub(crate) fn position(&mut self, board: &Board, move_number: u16) {
        if self.decided.is_some() {
            return;
        }
        if move_number < self.pattern.first {
            self.run = 0;
            return;
        }
        if move_number > self.pattern.last {
            if !self.pattern.include_variations {
                self.decided = Some(false);
            }
            self.run = 0;
            return;
        }
        if self.pattern.holds(board) {
            self.run += 1;
            if self.run >= self.pattern.length {
                self.decided = Some(true);
            }
        } else {
            self.run = 0;
        }
    }

    /// The move to come is `next_move`: past `last` on a mainline-only search,
    /// no further counted position can follow.
    #[inline]
    pub(crate) fn passed(&mut self, next_move: u16) {
        if !self.pattern.include_variations && self.decided.is_none() && next_move > self.pattern.last {
            self.decided = Some(false);
        }
    }

    /// Whether the answer is known before the walk ends.
    #[inline]
    pub(crate) fn decided(&self) -> bool {
        self.decided.is_some()
    }

    /// Whether the fragment matched.
    #[inline]
    pub(crate) fn matched(&self) -> bool {
        self.decided == Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gigachess::fen::parse_fen;

    fn sq(name: &str) -> u8 {
        let b = name.as_bytes();
        (b[1] - b'1') * 8 + (b[0] - b'a')
    }

    fn frag(men: &[(&str, Man)]) -> Fragment {
        Fragment { men: men.iter().map(|&(s, m)| (sq(s), m)).collect() }
    }

    fn holds(q: &PositionQuery, fen: &str) -> bool {
        Pattern::new(q).holds(&parse_fen(fen).unwrap())
    }

    const W: Color = Color::White;
    const B: Color = Color::Black;

    #[test]
    fn look_for_or_exclude_and_jokers() {
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let mut q = PositionQuery {
            look_for: frag(&[("e1", Man::Piece(W, Role::King)), ("d8", Man::Piece(B, Role::Queen))]),
            ..PositionQuery::default()
        };
        assert!(holds(&q, start));
        q.exclude = frag(&[("e4", Man::Any(W)), ("e4", Man::Any(B))]);
        assert!(holds(&q, start), "e4 is empty");
        q.exclude = frag(&[("e2", Man::Piece(W, Role::Knight)), ("e2", Man::Piece(W, Role::Pawn))]);
        assert!(!holds(&q, start), "a pawn stands on e2");
        q.exclude = Fragment::default();
        q.or = frag(&[("c4", Man::Piece(W, Role::Bishop)), ("b5", Man::Piece(W, Role::Bishop))]);
        assert!(!holds(&q, start));
        assert!(holds(&q, "rnbqkbnr/pppp1ppp/8/4p3/2B1P3/8/PPPP1PPP/RNBQK1NR b KQkq - 1 2"));
        q.look_for = frag(&[("a2", Man::Any(W)), ("a7", Man::Any(B))]);
        q.or = Fragment::default();
        assert!(holds(&q, start));
        q.look_for = frag(&[("a2", Man::Any(B))]);
        assert!(!holds(&q, start));
    }

    #[test]
    fn mirrors() {
        // A white bishop on h7 (the classic sacrifice square).
        let a7 = "4k3/B7/8/8/8/8/8/4K3 w - - 0 1";
        let h2_black = "4k3/8/8/8/8/8/7b/4K3 w - - 0 1";
        let mut q =
            PositionQuery { look_for: frag(&[("h7", Man::Piece(W, Role::Bishop))]), ..PositionQuery::default() };
        assert!(!holds(&q, a7) && !holds(&q, h2_black));
        q.mirror_vertical = true;
        assert!(holds(&q, a7) && !holds(&q, h2_black));
        q.mirror_vertical = false;
        q.mirror_horizontal = true;
        assert!(!holds(&q, a7) && holds(&q, h2_black));
    }

    #[test]
    fn first_length_last() {
        let q = PositionQuery {
            look_for: frag(&[("e1", Man::Piece(W, Role::King))]),
            first: 3,
            length: 2,
            last: 4,
            ..PositionQuery::default()
        };
        let p = Pattern::new(&q);
        let board = parse_fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let other = parse_fen("4k3/8/8/8/8/8/8/3K4 w - - 0 1").unwrap();
        // Bounded inclusive window First..=Last: positions before First are
        // skipped and cannot contribute to Length; nothing after Last counts.
        let mut t = Tracker::new(&p);
        t.position(&board, 1);
        t.position(&board, 2);
        assert!(!t.decided(), "positions before First do not match");
        t.position(&board, 3);
        assert!(!t.matched(), "run started at First, needs 2 counted plies");
        t.position(&board, 3);
        assert!(t.matched(), "two consecutive plies inside First..=Last match");

        let mut t = Tracker::new(&p);
        t.position(&other, 4);
        t.position(&board, 4);
        assert!(!t.matched(), "only 1 ply inside Last");
        t.position(&board, 5);
        assert!(t.decided() && !t.matched(), "move 5 is strictly outside Last=4");
    }

    #[test]
    fn refusals() {
        let mut q = PositionQuery::default();
        assert!(q.validate().is_err(), "empty boards");
        q.look_for = frag(&[("e1", Man::Piece(W, Role::King)), ("e1", Man::Any(W))]);
        assert!(q.validate().is_err(), "two men on one Look for square");
        q.look_for = frag(&[("e1", Man::Piece(W, Role::King))]);
        assert!(q.validate().is_ok());
        q.sacrifice = true;
        assert!(matches!(q.validate(), Err(crate::query::QueryError::Unsupported(_))));
    }

    #[test]
    fn fen_versus_relative_start_numbering() {
        let board = parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 10").unwrap();
        let mut q = PositionQuery {
            look_for: frag(&[("e2", Man::Piece(W, Role::Pawn))]),
            first: 1,
            last: 2,
            numbering: MoveNumbering::Fen,
            ..PositionQuery::default()
        };
        let p = Pattern::new(&q);
        let mut t = Tracker::new(&p);
        t.start(&board, board.fullmove_number());
        assert!(t.decided() && !t.matched(), "FEN fullmove 10 is outside 1..=2");

        q.numbering = MoveNumbering::Relative;
        let p = Pattern::new(&q);
        let mut t = Tracker::new(&p);
        t.start(&board, 1);
        assert!(t.matched(), "relative numbering labels the start board move 1");
    }
}
