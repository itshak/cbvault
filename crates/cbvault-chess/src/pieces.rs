//! The piece lists of the compact encoding. Pieces of a kind are numbered in
//! the order a scan of the start position finds them (`a1`, `a2`, … `h8`); a
//! captured piece other than a pawn makes the ones above it move down, and a
//! pawn keeps its number all game. Only three pieces of a non-pawn kind
//! have compact numbers; further promotions use square-addressed moves and
//! remain unnumbered even after a numbered piece is captured. A subsequent
//! promotion fills the next available compact number.
//!
//! Ported from `cbformat`'s `cbh/pieces.rs` (MIT, `oschess-cb-bridge` @
//! `ca9e8f8e`), re-based on `gigachess`. See `docs/provenance.md`.

use cbvault_format::error::{Error, Result};
use gigachess::{Board, Color, Move, Role, Square};

use super::start::from_cb_square;

/// The kinds the compact encoder numbers, in list order.
pub(crate) const KINDS: [Role; 4] = [Role::Queen, Role::Rook, Role::Bishop, Role::Knight];

/// The pieces of one kind of one side, by ChessBase square, in encoding order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Kind {
    sq: [u8; 10],
    len: u8,
    // Numbered prefix; the remaining live squares are explicit-address-only.
    numbered: u8,
}

impl Kind {
    #[inline(always)]
    pub(crate) fn get(&self, i: usize) -> Option<u8> {
        (i < self.numbered as usize).then(|| self.sq[i])
    }
    #[inline(always)]
    fn position(&self, s: u8) -> Option<usize> {
        let len = self.len as usize;
        (0..len).find(|&i| self.sq[i] == s)
    }
    #[inline(always)]
    fn push(&mut self, s: u8) -> bool {
        let ok = (self.len as usize) < self.sq.len();
        if ok {
            if self.numbered < 3 {
                self.sq.copy_within(self.numbered as usize..self.len as usize, self.numbered as usize + 1);
                self.sq[self.numbered as usize] = s;
                self.numbered += 1;
            } else {
                self.sq[self.len as usize] = s;
            }
            self.len += 1;
        }
        ok
    }
    #[inline(always)]
    fn remove(&mut self, s: u8) -> bool {
        let Some(i) = self.position(s) else { return false };
        self.sq.copy_within(i + 1..self.len as usize, i);
        self.len -= 1;
        if i < self.numbered as usize {
            self.numbered -= 1;
        }
        true
    }
    #[inline(always)]
    fn relocate(&mut self, from: u8, to: u8) -> bool {
        let Some(i) = self.position(from) else { return false };
        self.sq[i] = to;
        true
    }
}

/// Eight permanently numbered pawn slots, one byte each. A captured or
/// promoted pawn has an out-of-board sentinel, never a recycled number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pawns([u8; 8]);

impl Pawns {
    const ABSENT: u8 = 255;

    #[inline(always)]
    fn get(self, index: usize) -> Option<u8> {
        let square = self.0[index];
        (square != Self::ABSENT).then_some(square)
    }

    #[inline(always)]
    fn position(self, square: u8) -> Option<usize> {
        // Exact parallel byte equality. The low seven bits of each byte
        // plus 0x7f cannot carry into an adjacent byte. A zero byte in x
        // has neither high bit set, while every nonzero byte has one.
        let x = u64::from_le_bytes(self.0) ^ u64::from(square).wrapping_mul(0x0101_0101_0101_0101);
        let low = 0x7f7f_7f7f_7f7f_7f7f;
        let matches = !(x | ((x & low) + low)) & 0x8080_8080_8080_8080;
        (matches != 0).then(|| (matches.trailing_zeros() / 8) as usize)
    }

    #[inline(always)]
    fn remove(&mut self, square: u8) -> bool {
        let Some(index) = self.position(square) else { return false };
        self.0[index] = Self::ABSENT;
        true
    }
}

/// Queens, rooks, bishops and knights in encoding order, and the pawns by
/// their fixed numbers, for both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pieces {
    pub(crate) kinds: [[Kind; 4]; 2],
    pawns: [Pawns; 2],
}

#[inline(always)]
fn kind_index(role: Role) -> Option<usize> {
    match role {
        Role::Queen => Some(0),
        Role::Rook => Some(1),
        Role::Bishop => Some(2),
        Role::Knight => Some(3),
        _ => None,
    }
}

/// The ChessBase square (file-major) of a board square.
#[inline(always)]
pub(crate) fn to_cb(s: Square) -> u8 {
    s.file() * 8 + s.rank()
}

impl Pieces {
    /// Pre-computed piece lists for the standard start position (`Start::Standard`).
    pub(crate) fn standard() -> Self {
        // Hand-verified to exactly match `Pieces::scan(&Board::startpos())`:
        // Kinds: [Queen, Rook, Bishop, Knight]
        // White:
        // Queen:  d1 -> (file 3, rank 0) -> cb = 3*8+0 = 24
        // Rook:   a1 -> 0, h1 -> 56
        // Bishop: c1 -> 16, f1 -> 40
        // Knight: b1 -> 8, g1 -> 48
        // Pawns:  a2..h2 -> [1, 9, 17, 25, 33, 41, 49, 57]
        // Black:
        // Queen:  d8 -> (file 3, rank 7) -> cb = 3*8+7 = 31
        // Rook:   a8 -> 7, h8 -> 63
        // Bishop: c8 -> 23, f8 -> 47
        // Knight: b8 -> 15, g8 -> 55
        // Pawns:  a7..h7 -> [6, 14, 22, 30, 38, 46, 54, 62]
        Pieces {
            kinds: [
                [
                    // Black
                    Kind { sq: [31, 0, 0, 0, 0, 0, 0, 0, 0, 0], len: 1, numbered: 1 },
                    Kind { sq: [7, 63, 0, 0, 0, 0, 0, 0, 0, 0], len: 2, numbered: 2 },
                    Kind { sq: [23, 47, 0, 0, 0, 0, 0, 0, 0, 0], len: 2, numbered: 2 },
                    Kind { sq: [15, 55, 0, 0, 0, 0, 0, 0, 0, 0], len: 2, numbered: 2 },
                ],
                [
                    // White
                    Kind { sq: [24, 0, 0, 0, 0, 0, 0, 0, 0, 0], len: 1, numbered: 1 },
                    Kind { sq: [0, 56, 0, 0, 0, 0, 0, 0, 0, 0], len: 2, numbered: 2 },
                    Kind { sq: [16, 40, 0, 0, 0, 0, 0, 0, 0, 0], len: 2, numbered: 2 },
                    Kind { sq: [8, 48, 0, 0, 0, 0, 0, 0, 0, 0], len: 2, numbered: 2 },
                ],
            ],
            pawns: [Pawns([6, 14, 22, 30, 38, 46, 54, 62]), Pawns([1, 9, 17, 25, 33, 41, 49, 57])],
        }
    }

    /// The lists of `board`, in the order a scan by ChessBase square finds
    /// the pieces.
    pub(crate) fn scan(board: &Board) -> Result<Self> {
        let mut p = Pieces { kinds: Default::default(), pawns: [Pawns([Pawns::ABSENT; 8]); 2] };
        let mut next_pawn = [0usize; 2];
        for cb in 0..64u8 {
            let Some(piece) = board.piece_at(Square(from_cb_square(cb))) else { continue };
            let side = piece.color.index();
            if piece.role == Role::Pawn {
                let slot = p.pawns[side].0.get_mut(next_pawn[side]).ok_or_else(|| lists("more than eight pawns"))?;
                *slot = cb;
                next_pawn[side] += 1;
            } else if let Some(k) = kind_index(piece.role)
                && !p.kinds[side][k].push(cb)
            {
                return Err(lists("more than ten pieces of a kind"));
            }
        }
        Ok(p)
    }

    /// The pawn numbers of `us`, for the codes that name one.
    #[inline(always)]
    pub(crate) fn pawn(&self, us: Color, index: usize) -> Option<u8> {
        self.pawns[us.index()].get(index)
    }

    /// Captures only the facts needed for updating the lists. Compact
    /// codes already identify a moving piece slot, so retain that evidence
    /// when the pre-move board confirms its role and color.
    #[inline(always)]
    pub(crate) fn prepare_hint(before: &Board, mv: Move, hint: SourceHint) -> PieceUpdate {
        let us = before.turn();
        let to_bit = 1u64 << mv.to().index();
        let target = if before.occupied() & to_bit != 0 { before.piece_at(mv.to()) } else { None };
        let role = match hint {
            SourceHint::Unknown => None,
            SourceHint::King => Some(Role::King),
            SourceHint::Pawn(_) => Some(Role::Pawn),
            SourceHint::Kind(kind, _) => Some(KINDS[kind as usize]),
        };
        let confirmed = role.filter(|&role| before.piece_bb(us, role) & (1u64 << mv.from().index()) != 0);
        let (moving, hint) = if confirmed.is_some() {
            (confirmed, hint)
        } else {
            (before.piece_at(mv.from()).map(|p| p.role), SourceHint::Unknown)
        };
        PieceUpdate { us, mv, moving, target, hint }
    }

    #[cfg(test)]
    fn prepare(before: &Board, mv: Move) -> PieceUpdate {
        Self::prepare_hint(before, mv, SourceHint::Unknown)
    }

    /// Apply the captured facts only after the board accepts the move.
    #[inline(always)]
    pub(crate) fn apply(&mut self, update: PieceUpdate) -> Result<()> {
        let PieceUpdate { us, mv, moving, target, hint } = update;
        let (me, them) = (us.index(), us.other().index());
        let (from, to) = (to_cb(mv.from()), to_cb(mv.to()));
        if moving == Some(Role::King)
            && let Some(p) = target
            && p.role == Role::Rook
            && p.color == us
        {
            // Castling is the king taking its own rook; the rook lands next to
            // the king's destination.
            let file = if mv.to().file() > mv.from().file() { 5 } else { 3 };
            let rook_to = to_cb(Square::from_coords(file, mv.to().rank()));
            if self.kinds[me][1].relocate(to, rook_to) {
                return Ok(());
            }
            return Err(lists("castling rook"));
        }
        let taken = match target {
            Some(p) if p.color != us => Some((p.role, to)),
            _ if moving == Some(Role::Pawn) && mv.from().file() != mv.to().file() => {
                Some((Role::Pawn, to_cb(Square::from_coords(mv.to().file(), mv.from().rank()))))
            }
            _ => None,
        };
        if let Some((role, at)) = taken {
            let removed = match kind_index(role) {
                Some(k) => self.kinds[them][k].remove(at),
                None => self.pawns[them].remove(at),
            };
            if !removed && role != Role::King {
                return Err(lists("captured piece"));
            }
        }
        let ok = match moving {
            Some(Role::Pawn) => {
                let index = match hint {
                    SourceHint::Pawn(index) if self.pawns[me].get(index as usize) == Some(from) => Some(index as usize),
                    _ => self.pawns[me].position(from),
                };
                match index {
                    Some(index) => match mv.promotion() {
                        Some(role) => {
                            self.pawns[me].0[index] = Pawns::ABSENT;
                            kind_index(role).is_some_and(|k| self.kinds[me][k].push(to))
                        }
                        None => {
                            self.pawns[me].0[index] = to;
                            true
                        }
                    },
                    None => false,
                }
            }
            Some(role) => kind_index(role).is_none_or(|k| {
                let slots = &mut self.kinds[me][k];
                match hint {
                    SourceHint::Kind(kind, index)
                        if usize::from(kind) == k && slots.get(index as usize) == Some(from) =>
                    {
                        slots.sq[index as usize] = to;
                        true
                    }
                    _ => slots.relocate(from, to),
                }
            }),
            None => false,
        };
        ok.then_some(()).ok_or_else(|| lists("moving piece"))
    }

    #[cfg(test)]
    #[inline(always)]
    fn reference_update(&mut self, before: &Board, us: Color, mv: Move) -> Result<()> {
        let (me, them) = (us.index(), us.other().index());
        let (from, to) = (to_cb(mv.from()), to_cb(mv.to()));
        let to_bit = 1u64 << mv.to().index();
        let target_occupied = before.occupied() & to_bit != 0;
        let target = if target_occupied { before.piece_at(mv.to()) } else { None };
        let moving = before.piece_at(mv.from()).map(|p| p.role);
        if moving == Some(Role::King)
            && let Some(p) = target
            && p.role == Role::Rook
            && p.color == us
        {
            // Castling is the king taking its own rook; the rook lands next to
            // the king's destination.
            let file = if mv.to().file() > mv.from().file() { 5 } else { 3 };
            let rook_to = to_cb(Square::from_coords(file, mv.to().rank()));
            if self.kinds[me][1].relocate(to, rook_to) {
                return Ok(());
            }
            return Err(lists("castling rook"));
        }
        let taken = match target {
            Some(p) if p.color != us => Some((p.role, to)),
            _ if moving == Some(Role::Pawn) && mv.from().file() != mv.to().file() => {
                Some((Role::Pawn, to_cb(Square::from_coords(mv.to().file(), mv.from().rank()))))
            }
            _ => None,
        };
        if let Some((role, at)) = taken {
            let removed = match kind_index(role) {
                Some(k) => self.kinds[them][k].remove(at),
                None => self.pawns[them].remove(at),
            };
            if !removed && role != Role::King {
                return Err(lists("captured piece"));
            }
        }
        let ok = match moving {
            Some(Role::Pawn) => match self.pawns[me].position(from) {
                Some(index) => match mv.promotion() {
                    Some(role) => {
                        self.pawns[me].0[index] = Pawns::ABSENT;
                        kind_index(role).is_some_and(|k| self.kinds[me][k].push(to))
                    }
                    None => {
                        self.pawns[me].0[index] = to;
                        true
                    }
                },
                None => false,
            },
            Some(role) => kind_index(role).is_none_or(|k| self.kinds[me][k].relocate(from, to)),
            None => false,
        };
        ok.then_some(()).ok_or_else(|| lists("moving piece"))
    }

    #[cfg(test)]
    fn update(&mut self, before: &Board, us: Color, mv: Move) -> Result<()> {
        assert_eq!(before.turn(), us);
        self.apply(Self::prepare(before, mv))
    }
}

/// Compact pre-move facts; never persisted and independent of board caches.
#[derive(Clone, Copy)]
pub(crate) enum SourceHint {
    Unknown,
    King,
    Pawn(u8),
    Kind(u8, u8),
}

pub(crate) struct PieceUpdate {
    us: Color,
    mv: Move,
    moving: Option<Role>,
    target: Option<gigachess::Piece>,
    hint: SourceHint,
}

fn lists(what: &str) -> Error {
    Error::corrupt("<.cbg>", 0, format!("piece lists: {what} does not match the board"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::MAX_VARIATION_DEPTH;

    #[test]
    fn compact_update_matches_board_copy_oracle() {
        let starts = [
            Board::startpos(),
            gigachess::fen::parse_fen("r3k2r/ppp2ppp/8/3pP3/8/8/PPP2PPP/R3K2R w KQkq d6 0 20").unwrap(),
            gigachess::fen::parse_fen("4k3/P6p/8/3q4/4R3/8/p6P/4K3 b - - 0 42").unwrap(),
        ];
        let mut rng = 41u64;
        for initial in starts {
            let mut board = initial;
            let mut actual = Pieces::scan(&board).unwrap();
            let mut expected = actual;
            for _ in 0..300 {
                let moves = board.legal_moves();
                if moves.is_empty() {
                    break;
                }
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                for &candidate in &moves {
                    let role = board.piece_at(candidate.from()).unwrap().role;
                    let us = board.turn();
                    let from = to_cb(candidate.from());
                    let hint = match role {
                        Role::King => SourceHint::King,
                        Role::Pawn => actual.pawns[us.index()]
                            .position(from)
                            .map_or(SourceHint::Unknown, |i| SourceHint::Pawn(i as u8)),
                        _ => kind_index(role)
                            .and_then(|k| actual.kinds[us.index()][k].position(from).map(|i| (k, i)))
                            .map_or(SourceHint::Unknown, |(k, i)| SourceHint::Kind(k as u8, i as u8)),
                    };
                    let mut oracle = actual;
                    oracle.reference_update(&board, us, candidate).unwrap();
                    for evidence in [hint, SourceHint::Unknown, SourceHint::Pawn(7), SourceHint::Kind(1, 2)] {
                        let mut result = actual;
                        result.apply(Pieces::prepare_hint(&board, candidate, evidence)).unwrap();
                        assert_eq!(result, oracle);
                    }
                }
                let mv = moves[(rng as usize) % moves.len()];
                let facts = Pieces::prepare(&board, mv);
                expected.reference_update(&board, board.turn(), mv).unwrap();
                board.play(mv).unwrap();
                actual.apply(facts).unwrap();
                assert_eq!(actual, expected);
            }
        }
        assert!(std::mem::size_of::<PieceUpdate>() < std::mem::size_of::<Board>());
    }

    #[test]
    fn packed_pawn_lookup_matches_scalar_for_all_squares_and_slots() {
        for square in 0..64u8 {
            for slot in 0..8 {
                let mut p = Pawns([Pawns::ABSENT; 8]);
                p.0[slot] = square;
                for query in 0..64 {
                    assert_eq!(p.position(query), p.0.iter().position(|&s| s == query));
                }
                assert!(p.remove(square));
                assert_eq!(p.get(slot), None);
                assert!(!p.remove(square));
            }
        }
        // Adjacent byte values, including zero, and multiple equal bytes
        // must not introduce a false match through cross-byte arithmetic.
        let mut seed = 42u64;
        for _ in 0..10000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let p = Pawns(seed.to_le_bytes().map(|v| if v < 192 { v % 64 } else { 255 }));
            for q in 0..64 {
                assert_eq!(p.position(q), p.0.iter().position(|&s| s == q));
            }
        }
        assert_eq!(std::mem::size_of::<Pawns>(), 8);
    }

    #[test]
    fn uses_compact_gigachess_board() {
        // Detect a layout regression without imposing an ABI or persisting
        // native memory images. All replay paths use the upstream Board.
        assert_eq!(std::mem::size_of::<Board>(), gigachess::board::BOARD_SIZE);
        assert!(std::mem::size_of::<Board>() <= 96);
    }

    #[test]
    fn the_variation_stack_stays_small() {
        // An open variation keeps a board and the piece lists.
        let entry = std::mem::size_of::<(Board, Pieces)>();
        assert!(entry * MAX_VARIATION_DEPTH < 400 << 10, "{entry} bytes per open variation");
    }

    #[test]
    fn a_scan_numbers_the_pieces_of_the_start_position() {
        let board = Board::startpos();
        let pieces = Pieces::scan(&board).unwrap();
        let white = Color::White.index();
        // White's rooks a1 and h1 are numbers 1 and 2, in scan order.
        assert_eq!(pieces.kinds[white][1].get(0), Some(0), "a1");
        assert_eq!(pieces.kinds[white][1].get(1), Some(56), "h1");
        assert_eq!(pieces.kinds[white][1].get(2), None);
        assert_eq!(pieces.pawn(Color::White, 0), Some(to_cb(Square::from_alg("a2").unwrap())));
    }
    #[test]
    fn startpos_pieces_matches_scan() {
        let board = Board::startpos();
        let scanned = Pieces::scan(&board).unwrap();
        let standard = Pieces::standard();
        assert_eq!(scanned.pawns, standard.pawns);
        for c in 0..2 {
            for k in 0..4 {
                assert_eq!(scanned.kinds[c][k].sq, standard.kinds[c][k].sq);
                assert_eq!(scanned.kinds[c][k].len, standard.kinds[c][k].len);
                assert_eq!(scanned.kinds[c][k].numbered, standard.kinds[c][k].numbered);
            }
        }
    }

    #[test]
    fn moves_relocate_and_captures_shift_the_lists() {
        let mut board = Board::startpos();
        let mut pieces = Pieces::scan(&board).unwrap();
        // 1. e4 a6 2. Bxa6: the bishop leaves f1 for a6 and the a6 pawn is gone.
        for alg in ["e2e4", "a7a6", "f1a6"] {
            let mv = Move::new(Square::from_alg(&alg[0..2]).unwrap(), Square::from_alg(&alg[2..4]).unwrap(), None);
            let us = board.turn();
            pieces.update(&board, us, mv).unwrap();
            board.play(mv).unwrap();
        }
        let white_bishops = pieces.kinds[Color::White.index()][2];
        assert_eq!(
            white_bishops.get(0),
            Some(to_cb(Square::from_alg("c1").unwrap())),
            "the c1 bishop keeps its number"
        );
        assert_eq!(
            white_bishops.get(1),
            Some(to_cb(Square::from_alg("a6").unwrap())),
            "the f1 bishop now stands on a6"
        );
        let black_pawns = pieces.pawns[Color::Black.index()];
        assert!(black_pawns.position(to_cb(Square::from_alg("a6").unwrap())).is_none(), "the a6 pawn was taken");
    }
}
