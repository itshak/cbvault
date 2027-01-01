//! The "Attacks" page: games with a position in which a man is attacked and
//! defended by the men asked for.
//!
//! `docs/search.md` states the exact semantics and which of them were measured.

use chessdb::query::{QueryError, Result};
use gigachess::geometry::attackers_with_occupancy;
use gigachess::{Board, Color, Role, Square};

const ROLES: [Role; 6] = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King];

/// The men of each side, indexed by [`Color`], that aim at `target`, whatever
/// stands on it.
///
/// A man that attacks the square counts, pinned or not, and so does one behind it
/// on the same line (a battery): a line passes through every pawn, bishop, rook or
/// queen of either side that itself aims at the square, never through a king.
#[must_use]
pub fn aimed_at(board: &Board, target: Square) -> [u64; 2] {
    let lines = [Role::Pawn, Role::Bishop, Role::Rook, Role::Queen]
        .iter()
        .fold(0, |bb, &role| bb | board.piece_bb(Color::White, role) | board.piece_bb(Color::Black, role));
    let mut occupied = board.occupied();
    let mut men = [0u64; 2];
    loop {
        let mut opened = 0;
        for color in [Color::White, Color::Black] {
            let side = &mut men[color.index()];
            let new = attackers_with_occupancy(board, target, color, occupied) & !*side;
            *side |= new;
            opened |= new & lines;
        }
        if opened == 0 {
            return men;
        }
        occupied &= !opened;
    }
}

/// The men asked for on one side of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttackForce {
    /// How many men of each kind, in [`Role`] order.
    pub men: [u8; 6],
    /// *Additional*: how many more, of any kind.
    pub additional: u8,
}

impl AttackForce {
    /// Parses one letter of `KQRBNP` per man, and one `*` per additional man of any
    /// kind: `RB*`.
    pub fn parse(text: &str) -> Result<Self> {
        const BAD: QueryError = QueryError::Invalid("men are given as letters of KQRBNP and *, e.g. RB*");
        let mut force = Self::default();
        let text = text.trim();
        // A side has sixteen men.
        if text.is_empty() || text.len() > 16 {
            return Err(BAD);
        }
        for c in text.chars() {
            if c == '*' {
                force.additional += 1;
            } else {
                force.men[role(c).ok_or(BAD)?.index()] += 1;
            }
        }
        Ok(force)
    }

    fn total(&self) -> u32 {
        self.men.iter().map(|&n| u32::from(n)).sum::<u32>() + u32::from(self.additional)
    }

    /// Whether `men` of `color` are enough, or, with `exact`, the right number.
    fn holds(&self, board: &Board, color: Color, men: u64, exact: bool) -> bool {
        let (count, asked) = (men.count_ones(), self.total());
        (if exact { count == asked } else { count >= asked })
            && ROLES
                .iter()
                .zip(self.men)
                .all(|(&role, n)| n == 0 || (men & board.piece_bb(color, role)).count_ones() >= u32::from(n))
    }

    /// Whether the side has the men at all, wherever they stand.
    fn on_board(&self, board: &Board, color: Color) -> bool {
        board.occ_color(color).count_ones() >= self.total()
            && ROLES
                .iter()
                .zip(self.men)
                .all(|(&role, n)| n == 0 || board.piece_bb(color, role).count_ones() >= u32::from(n))
    }
}

/// The "Attacks" page. Everything asked must hold for one man in one position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Attacks {
    /// The side of the man under attack.
    pub color: Color,
    /// The man under attack; not a king.
    pub role: Role,
    /// The square it stands on, or any.
    pub square: Option<Square>,
    /// The men of the other side that attack it.
    pub attacked_by: AttackForce,
    /// The men of its own side that defend it.
    pub defended_by: AttackForce,
    /// *No other attackers or defenders*: the totals are exactly the ones asked for.
    pub exact: bool,
    /// Whether the positions of variations count.
    pub include_variations: bool,
}

impl Attacks {
    /// The page for a man, on any square, with nothing asked yet.
    #[must_use]
    pub fn new(color: Color, role: Role) -> Self {
        Self {
            color,
            role,
            square: None,
            attacked_by: AttackForce::default(),
            defended_by: AttackForce::default(),
            exact: false,
            include_variations: false,
        }
    }

    /// Parses the man under attack: its side, `w` or `b`, its letter and, if it must
    /// stand on one, its square: `bN` or `bNe5`.
    pub fn parse_target(text: &str) -> Result<Self> {
        const BAD: QueryError = QueryError::Invalid("the man under attack is given as e.g. bN or bNe5");
        let mut chars = text.trim().chars();
        let color = match chars.next() {
            Some('w') => Color::White,
            Some('b') => Color::Black,
            _ => return Err(BAD),
        };
        let mut page = Self::new(color, chars.next().and_then(role).ok_or(BAD)?);
        let square = chars.as_str();
        if !square.is_empty() {
            page.square = Some(Square::from_alg(square).ok_or(BAD)?);
        }
        Ok(page)
    }

    /// Refuses a page that asks for nothing or for a king under attack.
    pub fn validate(&self) -> Result<()> {
        if self.role == Role::King {
            return Err(QueryError::Invalid("the man under attack cannot be a king"));
        }
        // Direct Rust callers can construct AttackForce without the parser.
        // Enforce the same per-side capacity before any records are read.
        if self.attacked_by.total() > 16 || self.defended_by.total() > 16 {
            return Err(QueryError::Invalid("an attack force may ask for at most sixteen men"));
        }
        if self.attacked_by.total() + self.defended_by.total() == 0 {
            return Err(QueryError::Invalid("the Attacks page needs at least one attacker or defender"));
        }
        Ok(())
    }

    /// Whether a man of this position is attacked and defended as asked.
    /// Invalid pages never match; use `validate` for the typed diagnostic.
    #[must_use]
    pub fn holds(&self, board: &Board) -> bool {
        self.validate().is_ok() && self.holds_validated(board)
    }

    // The native session has validated the query once before opening records.
    pub(super) fn holds_validated(&self, board: &Board) -> bool {
        let mut targets = board.piece_bb(self.color, self.role);
        if let Some(square) = self.square {
            targets &= 1 << square.index();
        }
        let enemy = self.color.other();
        if targets == 0 || !self.attacked_by.on_board(board, enemy) || !self.defended_by.on_board(board, self.color) {
            return false;
        }
        while targets != 0 {
            let men = aimed_at(board, Square::new(targets.trailing_zeros() as u8));
            targets &= targets - 1;
            if self.attacked_by.holds(board, enemy, men[enemy.index()], self.exact)
                && self.defended_by.holds(board, self.color, men[self.color.index()], self.exact)
            {
                return true;
            }
        }
        false
    }
}

fn role(c: char) -> Option<Role> {
    Some(match c {
        'P' => Role::Pawn,
        'N' => Role::Knight,
        'B' => Role::Bishop,
        'R' => Role::Rook,
        'Q' => Role::Queen,
        'K' => Role::King,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page over a position, written as `target attackers/defenders [=]`.
    fn holds(fen: &str, page: &str) -> bool {
        let board = gigachess::fen::parse_fen(fen).expect("a board");
        let mut parts = page.split_whitespace();
        let mut a = Attacks::parse_target(parts.next().unwrap()).unwrap();
        let (by, defended) = parts.next().unwrap().split_once('/').unwrap();
        let force = |t: &str| if t.is_empty() { AttackForce::default() } else { AttackForce::parse(t).unwrap() };
        (a.attacked_by, a.defended_by) = (force(by), force(defended));
        a.exact = parts.next() == Some("=");
        a.holds(&board)
    }

    #[test]
    fn each_box_counts_men_of_its_kind() {
        // Every white man attacks e5; the king from d5 is tested below.
        let fen = "6k1/8/8/4n2R/3P4/3N2B1/4Q3/7K w - - 0 1";
        for one in ["Q/", "R/", "B/", "N/", "P/", "*/", "QRBNP/", "*****/", "RB***/", "QRBNP/ =", "R****/ ="] {
            assert!(holds(fen, &format!("bN {one}")), "{one}");
        }
        for one in ["RR/", "K/", "******/", "QRBNP*/", "/P", "/*", "R/ =", "R***/ ="] {
            assert!(!holds(fen, &format!("bN {one}")), "{one}");
        }
        assert!(holds(fen, "bNe5 R/") && !holds(fen, "bNe4 R/"));
        assert!(!holds(fen, "wN R/") && !holds(fen, "bB R/"));
        assert!(holds("7k/8/8/3Kn3/8/8/8/8 w - - 0 1", "bN K/ ="));
        // A pawn attacks diagonally and only forwards.
        assert!(!holds("7k/8/8/4n3/4P3/8/8/7K w - - 0 1", "bN P/"));
        assert!(!holds("7k/8/3P4/4n3/8/8/8/7K w - - 0 1", "bN P/"));
    }

    #[test]
    fn defenders_are_the_men_of_the_target_side() {
        let fen = "4r3/8/3p1k2/2n1n3/8/3n2b1/8/4R2K w - - 0 1";
        for one in ["/R", "/B", "/P", "/K", "/N", "R/RBNPK =", "R/R**** =", "R/R"] {
            assert!(holds(fen, &format!("bNe5 {one}")), "{one}");
        }
        for one in ["/Q", "/RR", "R/R =", "R/RBNPK*"] {
            assert!(!holds(fen, &format!("bNe5 {one}")), "{one}");
        }
        // Black may attack too, and both sides are read on the same man.
        assert!(holds("4r2k/8/8/4N3/3P4/8/8/7K w - - 0 1", "wN R/P ="));
        let two = "7k/8/1n3p2/4n3/8/8/5B2/7K w - - 0 1";
        assert!(holds(two, "bN B/") && holds(two, "bN /P") && !holds(two, "bN B/P"));
    }

    #[test]
    fn a_battery_counts_through_men_that_aim_at_the_square() {
        for (fen, page) in [
            ("7k/8/8/4n3/8/8/4R3/4R2K w - - 0 1", "bN RR/ ="),
            ("7k/8/8/4n3/8/8/4Q3/4R2K w - - 0 1", "bN QR/ ="),
            ("7k/8/8/4n3/3Q4/2B5/8/7K w - - 0 1", "bN QB/ ="),
            // Behind its own pawn, and behind an enemy defender on the same line.
            ("7k/8/8/4n3/3P4/2B5/8/7K w - - 0 1", "bN PB/ ="),
            ("7k/8/8/4n3/8/4r3/4R3/7K w - - 0 1", "bN R/R ="),
            ("7k/8/3p4/4n3/8/8/8/7K w - - 0 1", "bN /P ="),
            ("7k/2B5/3p4/4n3/8/8/8/7K w - - 0 1", "bN B/P ="),
            // Three deep.
            ("7k/8/8/4n3/8/4Q3/4R3/4R2K w - - 0 1", "bN QRR/ ="),
        ] {
            assert!(holds(fen, page), "{fen} {page}");
        }
        for (fen, page) in [
            // Men that do not aim at the square close the line, and so does a king.
            ("7k/8/8/4n3/4P3/8/4R3/7K w - - 0 1", "bN R/"),
            ("7k/8/8/4n3/4b3/8/4R3/7K w - - 0 1", "bN R/"),
            ("7k/8/8/4n3/4N3/8/4R3/7K w - - 0 1", "bN R/"),
            ("7k/8/8/4n3/4K3/8/4R3/8 w - - 0 1", "bN R/"),
            ("7k/8/8/4n3/8/4B3/4R3/7K w - - 0 1", "bN R/"),
        ] {
            assert!(!holds(fen, page), "{fen} {page}");
        }
    }

    #[test]
    fn pins_and_the_side_to_move_do_not_matter() {
        // The rook e1 is pinned along the rank; the king d5 could not take a defended man.
        for side in ["w", "b"] {
            assert!(holds(&format!("7k/8/8/4n3/8/8/8/2r1R2K {side} - - 0 1"), "bN R/ ="));
            assert!(holds(&format!("7k/6b1/8/3Kn3/8/8/8/8 {side} - - 0 1"), "bN K/B ="));
        }
    }

    #[test]
    fn geometric_not_capture_semantics_for_empty_square_en_passant_and_promotion() {
        let ep = gigachess::fen::parse_fen("7k/8/8/3pP3/8/8/8/7K w - d6 0 2").unwrap();
        let square = |s| Square::from_alg(s).unwrap();
        let e5 = 1u64 << square("e5").index();
        assert_ne!(aimed_at(&ep, square("d6"))[Color::White.index()] & e5, 0);
        assert_eq!(aimed_at(&ep, square("d5"))[Color::White.index()] & e5, 0);
        // An empty en-passant destination has attackers but no target man.
        let mut empty = Attacks::parse_target("bPd6").unwrap();
        empty.attacked_by = AttackForce::parse("P").unwrap();
        assert!(!empty.holds(&ep));

        let mut promotion = gigachess::fen::parse_fen("1r5k/P7/8/8/8/8/8/7K w - - 0 1").unwrap();
        let mut victim = Attacks::parse_target("bRb8").unwrap();
        victim.attacked_by = AttackForce::parse("P").unwrap();
        victim.exact = true;
        assert!(victim.holds(&promotion), "one pawn, not four promotion moves");
        promotion.play(gigachess::Move::new(square("a7"), square("b8"), Some(Role::Queen))).unwrap();
        assert!(!victim.holds(&promotion));
        assert_ne!(aimed_at(&promotion, square("h8"))[Color::White.index()] & (1u64 << square("b8").index()), 0);
    }

    #[test]
    fn directly_constructed_force_obeys_parser_capacity() {
        let board = Board::startpos();
        let mut page = Attacks::new(Color::White, Role::Knight);
        assert!(!page.holds(&board));
        page.defended_by = AttackForce { men: [0, 0, 0, 1, 0, 0], additional: 16 };
        assert!(page.validate().is_err() && !page.holds(&board));
        page.defended_by = AttackForce { men: [0; 6], additional: 16 };
        assert!(page.validate().is_ok());
        assert!(!page.holds(&board), "the target itself cannot be a defender");
        page.defended_by = AttackForce::parse("R").unwrap();
        assert!(page.holds(&board));
        page.role = Role::King;
        assert!(page.validate().is_err() && !page.holds(&board));
    }

    #[test]
    fn an_empty_or_impossible_page_is_refused() {
        let mut page = Attacks::parse_target(" bN ").unwrap();
        assert!(page.validate().is_err(), "nothing asked");
        page.exact = true;
        assert!(page.validate().is_err(), "ChessBase does not activate this page");
        page.defended_by = AttackForce::parse("*").unwrap();
        assert!(page.validate().is_ok());
        page.role = Role::King;
        assert!(page.validate().is_err());
        for bad in ["", "b", "N", "BN", "xN", "bX", "bn", "bNe", "bNe9", "bNe55", "bNé5", "bN e5"] {
            assert!(Attacks::parse_target(bad).is_err(), "{bad:?}");
        }
        for bad in ["", " ", "r", "R B", "R1", "é", "RRRRRRRRRRRRRRRRR"] {
            assert!(AttackForce::parse(bad).is_err(), "{bad:?}");
        }
        assert_eq!(AttackForce::parse("BR*R").unwrap(), AttackForce { men: [0, 0, 1, 2, 0, 0], additional: 1 });
    }
}
