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

/// Interpretation of the move-number window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PositionWindow {
    /// Reproduce the window observed in ChessBase's Position dialog.
    #[default]
    ChessBaseCompatible,
    /// Count only positions labelled with a move number in First..=Last.
    Strict,
}

/// The "Position" page of the search dialog.
///
/// The default is the dialog's: empty boards, no mirror, moves 1 to 40, a
/// length of one position.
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
    /// Lower move bound in strict mode; in compatibility mode it only
    /// makes the window reach at least move `first + 1`.
    pub first: u16,
    /// "Length": how many consecutive positions the fragment must stand in.
    pub length: u16,
    /// Last move number; compatibility mode also counts the extra positions
    /// observed in ChessBase.
    pub last: u16,
    /// How to interpret First and Last.
    pub window: PositionWindow,
    /// "Sacrifice": ChessBase's own sacrifice detection. Not established, so
    /// a query that sets it is refused.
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
            window: PositionWindow::default(),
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

const COLOURS: [Color; 2] = [Color::Black, Color::White];
const ROLES: [Role; 6] = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King];

/// A fragment in one orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Oriented {
    look_for: Masks,
    or: Option<Masks>,
    exclude: Masks,
}

impl Oriented {
    #[inline]
    fn holds(&self, board: &Board) -> bool {
        let mut any_or = self.or.is_none();
        for c in COLOURS {
            let i = c.index();
            let own = board.occ_color(c);
            if own & self.look_for.any[i] != self.look_for.any[i] || own & self.exclude.any[i] != 0 {
                return false;
            }
            if let Some(or) = &self.or {
                any_or |= own & or.any[i] != 0;
            }
            for r in ROLES {
                let j = r.index();
                let (need, banned) = (self.look_for.pieces[i][j], self.exclude.pieces[i][j]);
                let or_bits = self.or.as_ref().map_or(0, |o| o.pieces[i][j]);
                if need | banned | or_bits == 0 {
                    continue;
                }
                let have = board.piece_bb(c, r);
                if have & need != need || have & banned != 0 {
                    return false;
                }
                any_or |= have & or_bits != 0;
            }
        }
        any_or
    }
}

/// A [`PositionQuery`] ready to test positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    orientations: Vec<Oriented>,
    first: u16,
    length: u16,
    /// The last move whose positions all count: see [`window_end`].
    end: u16,
    window: PositionWindow,
}

/// The last move whose positions all count, as ChessBase answers the dialog.
///
/// Measured on Mega Database 2026 (`docs/search.md`): ChessBase looks at every
/// position from the start through move `max(Last, First + 1)`, and at the
/// position after White's following move as well. "First" only pushes that end.
fn window_end(first: u16, last: u16) -> u16 {
    last.max(first.saturating_add(1))
}

impl Pattern {
    pub(crate) fn new(query: &PositionQuery) -> Pattern {
        let mut orientations: Vec<Oriented> = Vec::with_capacity(4);
        let mut add = |flip_files: bool, flip_ranks: bool| {
            let or = Masks::of(&query.or, flip_files, flip_ranks);
            let o = Oriented {
                look_for: Masks::of(&query.look_for, flip_files, flip_ranks),
                or: (!or.is_empty()).then_some(or),
                exclude: Masks::of(&query.exclude, flip_files, flip_ranks),
            };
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
        let end = match query.window {
            PositionWindow::ChessBaseCompatible => window_end(query.first, query.last),
            PositionWindow::Strict => query.last,
        };
        Pattern { orientations, first: query.first, length: query.length, end, window: query.window }
    }

    #[inline]
    fn holds(&self, board: &Board) -> bool {
        self.orientations.iter().any(|o| o.holds(board))
    }
}

/// Follows one main line through a [`Pattern`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tracker<'a> {
    pattern: &'a Pattern,
    run: u16,
    /// `Some` once the answer is known.
    decided: Option<bool>,
}

impl<'a> Tracker<'a> {
    pub(crate) fn new(pattern: &'a Pattern) -> Tracker<'a> {
        Tracker { pattern, run: 0, decided: None }
    }

    /// The initial board is labelled with its own fullmove number. If a
    /// custom start is immediately before the compatibility window's final
    /// extra White move, the initial board is outside the window but that
    /// move's resulting position is still eligible.
    #[inline]
    pub(crate) fn start(&mut self, board: &Board) {
        if self.pattern.window == PositionWindow::ChessBaseCompatible
            && self.pattern.end.checked_add(1) == Some(board.fullmove_number())
            && board.turn() == Color::White
        {
            return;
        }
        self.position(board, board.fullmove_number(), false);
    }

    /// A position of the main line, in order: `move_number` is the number of
    /// the move that led to it (for the start position, the number of the
    /// first move to come), and `after_white` whether White's move led to it.
    #[inline]
    pub(crate) fn position(&mut self, board: &Board, move_number: u16, after_white: bool) {
        if self.decided.is_some() || (self.pattern.window == PositionWindow::Strict && move_number < self.pattern.first)
        {
            return;
        }
        let end = self.pattern.end;
        // The position after White's move following the window still counts.
        let extra = self.pattern.window == PositionWindow::ChessBaseCompatible
            && after_white
            && end.checked_add(1) == Some(move_number);
        if move_number > end && !extra {
            self.decided = Some(false);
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
        if extra && self.decided.is_none() {
            self.decided = Some(false);
        }
    }

    /// The move to come is `next_move`: past the window, the answer is known.
    #[inline]
    pub(crate) fn passed(&mut self, next_move: u16) {
        let limit = match self.pattern.window {
            PositionWindow::ChessBaseCompatible => self.pattern.end.saturating_add(1),
            PositionWindow::Strict => self.pattern.end,
        };
        if self.decided.is_none() && next_move > limit {
            self.decided = Some(false);
        }
    }

    /// Whether the answer is known before the main line ends.
    #[inline]
    pub(crate) fn decided(&self) -> bool {
        self.decided.is_some()
    }

    /// The answer once the main line has ended.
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
        // As ChessBase answers: First does not cut the start, and the position
        // after White's move following Last still counts.
        let mut t = Tracker::new(&p);
        t.position(&board, 1, false);
        t.position(&board, 1, true);
        assert!(t.matched(), "First does not cut the positions before it");
        let mut t = Tracker::new(&p);
        for (n, white) in [(3, true), (3, false), (4, true), (4, false)] {
            t.position(&other, n, white);
        }
        assert!(!t.decided());
        t.position(&board, 5, true);
        assert!(t.decided() && !t.matched(), "one position after Last is not two in a row");
        let mut t = Tracker::new(&p);
        t.position(&other, 4, true);
        t.position(&board, 4, false);
        t.position(&board, 5, true);
        assert!(t.matched(), "the position after White's move 5 counts");
        let mut t = Tracker::new(&p);
        t.position(&board, 5, false);
        assert!(t.decided() && !t.matched(), "after Black's move 5 nothing counts");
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
    fn custom_start_at_extra_white_move() {
        let mut q = PositionQuery {
            look_for: frag(&[("e4", Man::Piece(W, Role::Pawn))]),
            first: 1,
            last: 2,
            ..PositionQuery::default()
        };
        let before = parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 3").unwrap();
        let after = parse_fen("4k3/8/8/8/4P3/8/8/4K3 b - - 0 3").unwrap();
        let pattern = Pattern::new(&q);
        let mut tracker = Tracker::new(&pattern);
        tracker.start(&before);
        assert!(!tracker.decided());
        tracker.position(&after, 3, true);
        assert!(tracker.matched());

        q.look_for = frag(&[("e2", Man::Piece(W, Role::Pawn))]);
        let pattern = Pattern::new(&q);
        let mut tracker = Tracker::new(&pattern);
        tracker.start(&before);
        assert!(!tracker.decided());
        tracker.position(&after, 3, true);
        assert!(tracker.decided() && !tracker.matched());

        let black = parse_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 3").unwrap();
        let mut tracker = Tracker::new(&pattern);
        tracker.start(&black);
        assert!(tracker.decided() && !tracker.matched());

        q.window = PositionWindow::Strict;
        let pattern = Pattern::new(&q);
        let mut tracker = Tracker::new(&pattern);
        tracker.start(&before);
        assert!(tracker.decided() && !tracker.matched());
    }
}
