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

#[cfg(test)]
use gigachess::{Color, Role};

pub use chessdb_core_poc::{Fragment, Man, MoveNumbering, PositionQuery};

pub(crate) use chessdb_core_poc::matcher::{Pattern, Tracker};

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
        assert!(matches!(q.validate(), Err(chessdb_core_poc::ValidationError::Unsupported(_))));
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
