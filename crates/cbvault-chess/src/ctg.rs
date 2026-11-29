//! Opening books: between a `gigachess` position and a `.ctg` entry.
//!
//! Original cbvault code, clean-room (see
//! `docs/research/ctg-observations-2026-11-14.md`).
//!
//! A book stores every position with **White to move**. A position with Black to
//! move is looked up with its colours swapped and its board turned upside down
//! (rank r ↔ 8 − r). After that, a position with **no castling rights** and the
//! white king on files a–d is mirrored left to right (file f ↔ h − f). Both
//! transforms are undone on the way back, when a book move is turned into a
//! legal `gigachess` move. Pawnless castling-free positions may additionally
//! reflect ranks and transpose files/ranks; exact lookup retains the matching
//! transform, including the legacy orientation for older books.

use cbvault_format::ctg::position::{
    self, AlignedPad, CASTLE_BLACK_KING, CASTLE_BLACK_QUEEN, CASTLE_WHITE_KING, CASTLE_WHITE_QUEEN, MAX_ENCODED,
};
use cbvault_format::ctg::{Kind, Man, MoveCode, RawPosition};
use gigachess::{Board, Board96Fields, Color, Move, Role, Square};

/// A position in the book's stored form, with the transforms that produced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    /// The stored position.
    pub raw: RawPosition,
    /// Colours were swapped and ranks reversed (Black was to move).
    pub flipped: bool,
    /// Files were reversed after color normalization.
    pub mirrored: bool,
    /// Additional rank reflection after color normalization (pawnless).
    pub rank_reflected: bool,
    /// File/rank transpose after reflections (pawnless).
    pub transposed: bool,
}

/// Why a book move could not be turned into a legal move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    /// The move byte's meaning is not established.
    UnknownByte(u8),
    /// Non-fixed CTG overflow marker; no unique move can be decoded.
    Overflow,
    /// The stored position has no such piece (kind and ordinal).
    NoSuchPiece,
    /// No legal move matches the decoded squares.
    Illegal,
}

impl std::fmt::Display for MoveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MoveError::UnknownByte(b) => write!(f, "move byte {b:#04x} is not established"),
            MoveError::Overflow => f.write_str("non-fixed CTG overflow move (0x1f)"),
            MoveError::NoSuchPiece => f.write_str("no piece of that kind and ordinal"),
            MoveError::Illegal => f.write_str("decodes to no legal move"),
        }
    }
}

fn kind_of(role: Role) -> Kind {
    match role {
        Role::Pawn => Kind::Pawn,
        Role::Knight => Kind::Knight,
        Role::Bishop => Kind::Bishop,
        Role::Rook => Kind::Rook,
        Role::Queen => Kind::Queen,
        Role::King => Kind::King,
    }
}

/// The real square of a stored square index (`rank * 8 + file`).
fn real_square(stored: &Stored, index: usize) -> Square {
    let (mut file, mut rank) = ((index % 8) as u8, (index / 8) as u8);
    if stored.transposed {
        std::mem::swap(&mut file, &mut rank);
    }
    if stored.rank_reflected {
        rank = 7 - rank;
    }
    if stored.mirrored {
        file = 7 - file;
    }
    if stored.flipped {
        rank = 7 - rank;
    }
    Square::from_coords(file, rank)
}

/// Whether a pawn of the side to move stands next to the pawn that just made a
/// double step, so that an en-passant capture is at least pseudo-legal. The
/// probed book only sets the en-passant flag in that case (2,752/2,752).
fn en_passant_file(board: &Board) -> Option<u8> {
    let ep = board.en_passant()?;
    let us = board.turn();
    let pawn_rank = if us == Color::White { 4 } else { 3 };
    let beside = [ep.file().checked_sub(1), Some(ep.file() + 1).filter(|&f| f < 8)];
    beside
        .into_iter()
        .flatten()
        .any(|f| board.piece_at(Square::from_coords(f, pawn_rank)) == Some(gigachess::Piece::new(us, Role::Pawn)))
        .then_some(ep.file())
}

#[cfg(test)]
fn stored_form_reference(board: &Board) -> Stored {
    let flipped = board.turn() == Color::Black;
    let mut raw = RawPosition::empty();
    for i in 0..64u8 {
        let sq = Square::new(i);
        if let Some(p) = board.piece_at(sq) {
            let (file, mut rank) = (sq.file(), sq.rank());
            if flipped {
                rank = 7 - rank;
            }
            let white = (p.color == Color::White) != flipped;
            raw.squares[usize::from(rank * 8 + file)] = Some(Man { white, kind: kind_of(p.role) });
        }
    }
    // gigachess bits: 1 WK, 2 WQ, 4 BK, 8 BQ — the same values as the format's.
    let rights = board.castling_rights();
    raw.castling = if flipped {
        let has = |m: u8| rights & m != 0;
        let mut c = 0;
        if has(4) {
            c |= CASTLE_WHITE_KING;
        }
        if has(8) {
            c |= CASTLE_WHITE_QUEEN;
        }
        if has(1) {
            c |= CASTLE_BLACK_KING;
        }
        if has(2) {
            c |= CASTLE_BLACK_QUEEN;
        }
        c
    } else {
        rights & 0xF
    };
    raw.ep_file = en_passant_file(board);
    let white_king_file =
        raw.squares.iter().position(|m| *m == Some(Man { white: true, kind: Kind::King })).map(|i| i % 8);
    let mirrored = raw.castling == 0 && white_king_file.is_some_and(|f| f < 4);
    if mirrored {
        let mut squares = [None; 64];
        for (i, m) in raw.squares.iter().enumerate() {
            squares[(i / 8) * 8 + (7 - i % 8)] = *m;
        }
        raw.squares = squares;
        raw.ep_file = raw.ep_file.map(|f| 7 - f);
    }
    Stored { raw, flipped, mirrored, rank_reflected: false, transposed: false }
}

/// The stored form of `board`.
fn legacy_form(board: &Board) -> Stored {
    let flipped = board.turn() == Color::Black;
    let rights = board.castling_rights() & 0xf;
    let mirrored = rights == 0 && board.king_square(board.turn()).file() < 4;
    let mut raw = RawPosition::empty();
    // Both transforms are XOR permutations of rank-major square indices.
    // Walk occupied squares directly by color and role, avoiding piece_at's
    // repeated bitboard searches and the separate mirror pass.
    let mask = (if flipped { 56 } else { 0 }) | (if mirrored { 7 } else { 0 });
    for color in [Color::White, Color::Black] {
        let white = (color == Color::White) != flipped;
        for role in [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King] {
            let mut bits = board.piece_bb(color, role);
            let man = Some(Man { white, kind: kind_of(role) });
            while bits != 0 {
                let i = bits.trailing_zeros() as usize;
                raw.squares[i ^ mask] = man;
                bits &= bits - 1;
            }
        }
    }
    raw.castling = if flipped { ((rights & 3) << 2) | ((rights & 12) >> 2) } else { rights };
    raw.ep_file = en_passant_file(board).map(|f| if mirrored { 7 - f } else { f });
    Stored { raw, flipped, mirrored, rank_reflected: false, transposed: false }
}

// Transform relative to the legacy color/file-normalized form. Bits
// 0/1 reflect file/rank, bit 2 transposes. Undo in reverse order.
fn transform(base: &Stored, bits: u8) -> Stored {
    if bits == 0 {
        return base.clone();
    }
    let mut raw = base.raw.clone();
    for (i, man) in base.raw.squares.iter().copied().enumerate() {
        let j = i ^ (if bits & 1 != 0 { 7 } else { 0 }) ^ (if bits & 2 != 0 { 56 } else { 0 });
        let j = if bits & 4 != 0 { (j % 8) * 8 + j / 8 } else { j };
        raw.squares[j] = man;
    }
    Stored {
        raw,
        flipped: base.flipped,
        mirrored: base.mirrored ^ (bits & 1 != 0),
        rank_reflected: bits & 2 != 0,
        transposed: bits & 4 != 0,
    }
}

fn pawnless_transform(board: &Board, base: &Stored) -> Option<u8> {
    if base.raw.castling != 0
        || board.piece_bb(Color::White, Role::Pawn) != 0
        || board.piece_bb(Color::Black, Role::Pawn) != 0
    {
        return None;
    }
    let king = |white| base.raw.squares.iter().position(|m| *m == Some(Man { white, kind: Kind::King }));
    let k = king(true)?;
    let other = king(false)?;
    let reflect = k / 8 >= 4;
    let mask = if reflect { 56 } else { 0 };
    let k = k ^ mask;
    let other = other ^ mask;
    let sum = k % 8 + k / 8;
    let transpose = sum < 7 || (sum == 7 && other % 8 + other / 8 < 7);
    Some((if reflect { 2 } else { 0 }) | (if transpose { 4 } else { 0 }))
}

/// The preferred stored form of `board`. Pawnless, castling-free positions
/// also use rank reflection and diagonal transpose, with a second-king
/// tie-break. Use [`stored_forms`] for lookup across book variants.
pub fn stored_form(board: &Board) -> Stored {
    let base = legacy_form(board);
    transform(&base, pawnless_transform(board, &base).unwrap_or(0))
}

/// Candidate orientations, preferred first. Only pawnless positions with no
/// castling rights can use the extra symmetries. The legacy orientation is
/// tried next; remaining dihedral transforms are exact-position fallbacks.
/// The caller must use the form that matched the actual encoded key when
/// decoding moves. No alternative is tried for positions with pawns/rights.
pub fn stored_forms(board: &Board) -> impl Iterator<Item = Stored> {
    let base = legacy_form(board);
    let preferred = pawnless_transform(board, &base);
    let first = preferred.unwrap_or(0);
    [first, 0, 1, 2, 3, 4, 5, 6, 7]
        .into_iter()
        .enumerate()
        .filter(move |&(i, bits)| i == 0 || (preferred.is_some() && bits != first && (i == 1 || bits != 0)))
        .map(move |(_, bits)| transform(&base, bits))
}

/// Find the exact orientation represented by a physical key, for validation
/// and inverse move decoding. Do not assume stored normalization is idempotent.
pub fn matching_form(board: &Board, key: &[u8]) -> Option<Stored> {
    let base = legacy_form(board);
    if pawnless_transform(board, &base).is_none() {
        let matches = key_candidates(&base).any(|(k, l)| &k[..l] == key);
        return matches.then_some(base);
    }
    if !base.flipped {
        // Physical traversal reconstructs the actual stored board. Preserve
        // that orientation even when another transform yields the same key.
        let identity = transform(&base, u8::from(base.mirrored));
        if key_candidates(&identity).any(|(k, l)| &k[..l] == key) {
            return Some(identity);
        }
    }
    stored_forms(board).find(|s| key_candidates(s).any(|(k, l)| &k[..l] == key))
}

/// The keys to look `stored` up under, most likely first.
///
/// Usually one. A key whose padding falls in a case never observed in a real
/// book gets the alternative too, so the lookup tries both rather than guess.
pub fn keys(stored: &Stored) -> Vec<([u8; MAX_ENCODED], usize)> {
    key_candidates(stored).collect()
}

/// Allocation-free key candidates in exactly the same order as [`keys`].
pub fn key_candidates(stored: &Stored) -> impl Iterator<Item = ([u8; MAX_ENCODED], usize)> {
    let raw = &stored.raw;
    let (pad, observed) = position::observed_aligned_pad(raw.castling != 0, raw.ep_file.is_some());
    let mut buf = [0; MAX_ENCODED];
    let first = position::encode_with(raw, pad, &mut buf).map(|len| (buf, len));
    let second = if observed {
        None
    } else {
        let other = if pad == AlignedPad::None { AlignedPad::FullByte } else { AlignedPad::None };
        position::encode_with(raw, other, &mut buf)
            .filter(|&len| first.as_ref().is_none_or(|(k, l)| k[..*l] != buf[..len]))
            .map(|len| (buf, len))
    };
    [first, second].into_iter().flatten()
}

/// The stored square (`rank * 8 + file`) of the `ordinal`-th white piece of
/// `kind`, counting in the key's square order (a1, a2, …, a8, b1, …, h8).
fn nth_piece(raw: &RawPosition, kind: Kind, ordinal: u8) -> Option<usize> {
    let wanted = Some(Man { white: true, kind });
    (0..8)
        .flat_map(|file| (0..8).map(move |rank| rank * 8 + file))
        .filter(|&i| raw.squares[i] == wanted)
        .nth(usize::from(ordinal))
}

/// Turns move code `code` of the stored position into a legal move of `board`.
pub fn decode_move(board: &Board, stored: &Stored, code: MoveCode) -> Result<Move, MoveError> {
    let legal = board.legal_moves();
    decode_move_with_legal(board, stored, code, &legal)
}

/// Resolve a code with a legal move list already generated for this exact board.
/// The caller must supply the complete legal move list for `board`.
pub fn decode_move_with_legal(
    board: &Board,
    stored: &Stored,
    code: MoveCode,
    legal: &[Move],
) -> Result<Move, MoveError> {
    let from_i = nth_piece(&stored.raw, code.kind, code.ordinal).ok_or(MoveError::NoSuchPiece)?;
    let (file, rank) = (from_i % 8, from_i / 8);
    let to_i = ((rank + usize::from(code.drank)) % 8) * 8 + (file + usize::from(code.dfile)) % 8;
    let from = real_square(stored, from_i);
    let to = real_square(stored, to_i);
    let castle = code.kind == Kind::King && code.drank == 0 && (code.dfile == 2 || code.dfile == 6);
    let mut found: Option<Move> = None;
    for &mv in legal.iter() {
        if mv.from() != from {
            continue;
        }
        let hit = if castle {
            // gigachess castles king → rook; the book moves the king two files.
            let rook = Some(gigachess::Piece::new(board.turn(), Role::Rook));
            board.piece_at(mv.to()) == rook && (mv.to().file() > from.file()) == (to.file() > from.file())
        } else {
            mv.to() == to
        };
        // A move byte carries no promotion piece. A pawn reaching the last rank
        // is a queen promotion: in the probed book the position after the
        // queen promotion is in the book for 874/874 promotion bytes, and no
        // entry repeats a byte, so an under-promotion has no byte of its own.
        if hit && mv.promotion().is_none_or(|r| r == Role::Queen) {
            found = Some(mv);
            break;
        }
    }
    found.ok_or(MoveError::Illegal)
}

/// The stored position as a `gigachess` board with White to move, as the book
/// sees it. `None` when it is not a valid chess position.
pub fn board_of(raw: &RawPosition) -> Option<Board> {
    let mut roles = [0u64; 6];
    let mut colors = [0u64; 2];
    let mut kings = [255u8; 2];
    for (sq, piece) in raw.squares.iter().enumerate() {
        let Some(man) = piece else { continue };
        let color = if man.white { Color::White } else { Color::Black };
        let role = match man.kind {
            Kind::Pawn => Role::Pawn, Kind::Knight => Role::Knight,
            Kind::Bishop => Role::Bishop, Kind::Rook => Role::Rook,
            Kind::Queen => Role::Queen, Kind::King => Role::King,
        };
        roles[role.index()] |= 1u64 << sq;
        colors[color.index()] |= 1u64 << sq;
        if role == Role::King { kings[color.index()] = sq as u8; }
    }
    let rights = raw.castling & 15;
    let mut castling_rooks = [0u8;4];
    // Preserve parser's X-FEN selection for valid nonstandard positions:
    // outermost rook on the named wing of the king.
    for (i,(color,kingside)) in [(Color::White,true),(Color::White,false),(Color::Black,true),(Color::Black,false)].into_iter().enumerate() {
        if rights & (1 << i) == 0 { continue; }
        let king = kings[color.index()];
        if king >= 64 { return None; }
        let rank = king >> 3;
        let rooks = roles[Role::Rook.index()] & colors[color.index()] & (255u64 << (8*rank));
        if rooks == 0 { return None; }
        let sq = if kingside {63-rooks.leading_zeros() as u8} else {rooks.trailing_zeros() as u8};
        if (sq&7) == (king&7) || ((sq&7) > (king&7)) != kingside { return None; }
        castling_rooks[i] = sq;
    }
    let chess960 = rights != 0 && (kings != [60,4] ||
        castling_rooks.iter().enumerate().any(|(i,&sq)| rights & (1<<i) != 0 && sq != [7,0,63,56][i]));
    Board::from_board96_fields(Board96Fields {
        roles, colors, kings, castling_rooks, turn: Color::White,
        rights, ep: raw.ep_file.map_or(255, |f| 40+(f&7)),
        halfmove: 0, fullmove: 1, chess960,
    }).ok()

}

/// Decode a raw byte using the already generated complete legal move list.
pub fn decode_byte_with_legal(board: &Board, stored: &Stored, byte: u8, legal: &[Move]) -> Result<Move, MoveError> {
    if byte == cbvault_format::ctg::moves::OVERFLOW_MOVE_BYTE {
        return Err(MoveError::Overflow);
    }
    let code = cbvault_format::ctg::move_code(byte).ok_or(MoveError::UnknownByte(byte))?;
    decode_move_with_legal(board, stored, code, legal)
}

/// [`decode_move`] for a raw move byte.
pub fn decode_byte(board: &Board, stored: &Stored, byte: u8) -> Result<Move, MoveError> {
    if byte == cbvault_format::ctg::moves::OVERFLOW_MOVE_BYTE {
        return Err(MoveError::Overflow);
    }
    let code = cbvault_format::ctg::move_code(byte).ok_or(MoveError::UnknownByte(byte))?;
    decode_move(board, stored, code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gigachess::fen::parse_fen;

    /// The key of the initial position (the same in every book: it is only
    /// the encoding of the board).
    const ROOT_KEY: [u8; 22] = [
        0x56, 0xb6, 0x0f, 0x79, 0x60, 0xf3, 0xa6, 0x0f, 0x58, 0xb0, 0x78, 0xe0, 0xc1, 0xe1, 0xa6, 0x0f, 0x59, 0x60,
        0xf3, 0xb6, 0x0f, 0x7f,
    ];

    #[test]
    fn bitboard_normalization_matches_reference() {
        let check = |b: &Board| {
            let old = stored_form_reference(b);
            let new = legacy_form(b);
            assert_eq!(new, old, "{}", b.to_fen());
            assert_eq!(keys(&new), keys(&old));
        };
        for fen in [
            "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1",
            "4k3/P7/8/3pP3/8/8/8/4K3 w - d6 0 1",
            "7k/8/8/8/NNNNNNNN/N7/8/1K6 w - - 0 1",
            "1k6/8/n7/nnnnnnnn/8/8/8/7K b - - 0 1",
            "2k5/8/8/8/3pP3/8/8/6K1 b - e3 0 1",
        ] {
            check(&parse_fen(fen).unwrap());
        }
        let mut seed = 0x62c0_998f_e321_1f23u64;
        for _ in 0..256 {
            let mut board = Board::startpos();
            for _ in 0..160 {
                check(&board);
                let moves = board.legal_moves();
                if moves.is_empty() {
                    break;
                }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                board.play(moves[(seed >> 32) as usize % moves.len()]).unwrap();
            }
        }
    }

    #[test]
    fn pawnless_symmetry_and_inverse_moves() {
        // Synthetic anti-diagonal tie: after horizontal reflection the white
        // king is f3 and the black king a4. Transpose is required.
        let board = parse_fen("8/8/8/8/7k/2K5/R7/8 w - - 0 1").unwrap();
        let form = stored_form(&board);
        assert!(form.mirrored && form.transposed && !form.rank_reflected);
        let canonical = board_of(&form.raw).unwrap();
        assert_eq!(canonical.king_square(Color::White).to_string(), "c6");
        let (key, len) = keys(&form)[0];
        let exact = matching_form(&canonical, &key[..len]).unwrap();
        assert!(!exact.flipped && !exact.mirrored && !exact.rank_reflected && !exact.transposed);
        // Check every fixed displacement against independently transformed
        // squares, and reverse it to the original legal move.
        for stored in stored_forms(&board) {
            for byte in 0..=255u8 {
                if let Ok(mv) = decode_byte(&board, &stored, byte) {
                    assert!(board.legal_moves().contains(&mv));
                    let encoded = cbvault_format::ctg::move_code(byte).unwrap();
                    let i = nth_piece(&stored.raw, encoded.kind, encoded.ordinal).unwrap();
                    let mut f = mv.from().file();
                    let mut r = mv.from().rank();
                    if stored.flipped {
                        r = 7 - r;
                    }
                    if stored.mirrored {
                        f = 7 - f;
                    }
                    if stored.rank_reflected {
                        r = 7 - r;
                    }
                    if stored.transposed {
                        std::mem::swap(&mut f, &mut r);
                    }
                    assert_eq!(i, usize::from(r * 8 + f));
                }
            }
        }
        assert_eq!(decode_byte(&board, &form, 0x1f), Err(MoveError::Overflow));
        assert_eq!(decode_byte(&board, &form, 0xff), Err(MoveError::UnknownByte(0xff)));
    }

    #[test]
    fn shared_legal_list_and_stack_keys_preserve_decoding() {
        for fen in [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1",
            "4k3/P7/8/3pP3/8/8/8/4K3 w - d6 0 1",
            "7k/8/8/8/8/2N5/NN6/1K6 w - - 0 1",
        ] {
            let board = parse_fen(fen).unwrap();
            let stored = stored_form(&board);
            assert_eq!(keys(&stored), key_candidates(&stored).collect::<Vec<_>>());
            let legal = board.legal_moves();
            for byte in 0..=255u8 {
                assert_eq!(decode_byte(&board, &stored, byte), decode_byte_with_legal(&board, &stored, byte, &legal));
            }
            let canonical = board_of(&stored.raw).unwrap();
            let (key, len) = keys(&stored)[0];
            assert!(matching_form(&canonical, &key[..len]).is_some());
        }
    }

    #[test]
    fn scale_book_third_piece_moves() {
        // All twelve previously unknown occurrences from the public corpus.
        // Each expected move has the unique unassigned legal code whose
        // resulting position is independently present in the complete book.
        let cases = [
            (0x57, "1nbQQ1nr/r2p1ppp/pppb2k1/8/8/8/PPP2PPP/RNBQKBNR w KQ - 0 1", "e8e6"),
            (0xd4, "Q2Q1b1r/7p/5n1k/pp2p1p1/5p2/8/PPP2PPP/RNBQKBNR w KQ - 0 1", "d8f8"),
            (0x46, "rnbq1bQQ/1p1p4/p1p1p2p/8/1k6/5Q2/PPP3PP/RNB1KBNR w KQ - 0 1", "h8e5"),
            (0x4e, "5Q1Q/7p/4kn2/pp2p1p1/5p2/8/PPP2PPP/RNBQKBNR w KQ - 0 1", "h8f6"),
            (0x0b, "8/ppp1QppR/8/3k4/8/8/PPPP1PPP/RNB1KBNR w KQ - 0 1", "h7g7"),
            (0xd4, "Q4Q1r/7p/5nk1/pp2p1p1/5p2/8/PPP2PPP/RNBQKBNR w KQ - 0 1", "f8h8"),
            (0x4f, "r1b1k1B1/ppp1bp1r/2np1n1p/8/8/2N2N2/PPP1PPPP/R1BQKB1R w KQq - 0 1", "g8f7"),
            (0x3d, "r1b2b1N/pp5p/4p2k/3n4/1P1p4/3P1N2/P4PPP/RN2K2R w KQ - 0 1", "h8f7"),
            (0x3d, "r3k2r/3bn3/3q3p/4Npp1/3B4/2PN4/PP2PPPP/RN1QKB1R w KQkq - 0 1", "e5c4"),
            (0x3d, "rn1qk1Nr/pp1bb1pp/8/2p5/4Q3/8/PPP2PPP/RNB1K1NR w KQ - 0 1", "g8e7"),
            (0x1e, "r2Q3r/3Qnkb1/1p3ppp/1N1pp3/4P3/5N2/P1P2PPP/R1BQKB1R w KQ - 0 1", "d8e7"),
            (0xd6, "7R/ppp1Qppp/8/8/3k4/8/PPPP1PPP/RNB1KBNR w KQ - 0 1", "h8h7"),
        ];
        for (byte, fen, expected) in cases {
            let board = parse_fen(fen).unwrap();
            let stored = stored_form(&board);
            let mv = decode_byte(&board, &stored, byte).unwrap();
            assert_eq!(mv.to_string(), expected, "byte {byte:#04x}, {fen}");
            let mut next = board;
            assert!(next.play(mv).is_ok());
        }
    }

    #[test]
    fn the_start_position_keys_to_the_probed_root() {
        let stored = stored_form(&Board::startpos());
        assert!(!stored.flipped && !stored.mirrored);
        let keys = keys(&stored);
        assert_eq!(keys.len(), 1);
        assert_eq!(&keys[0].0[..keys[0].1], &ROOT_KEY);
    }

    #[test]
    fn the_twenty_root_bytes_decode_to_the_twenty_legal_moves() {
        let board = Board::startpos();
        let stored = stored_form(&board);
        // The bytes of the 20 legal moves of the initial position, sorted.
        let root = [
            0x04, 0x18, 0x34, 0x4a, 0x4c, 0x55, 0x5f, 0x62, 0x85, 0x9b, 0xa3, 0xb1, 0xbb, 0xc8, 0xcb, 0xcf, 0xdb, 0xe6,
            0xec, 0xf3,
        ];
        let mut got: Vec<Move> = root.iter().map(|&b| decode_byte(&board, &stored, b).unwrap()).collect();
        let mut legal: Vec<Move> = board.legal_moves().into_iter().collect();
        got.sort_by_key(|m| m.word());
        legal.sort_by_key(|m| m.word());
        assert_eq!(got, legal);
    }

    #[test]
    fn black_to_move_is_stored_flipped_as_white_to_move() {
        let after_e4 = parse_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1").unwrap();
        let stored = stored_form(&after_e4);
        assert!(stored.flipped);
        // The flipped board has White's pawns on rank 2 except one on rank 5
        // (the e-pawn, now Black's, seen from the other side).
        assert_eq!(stored.raw.squares[8 + 4], Some(Man { white: true, kind: Kind::Pawn }));
        assert_eq!(stored.raw.squares[32 + 4], Some(Man { white: false, kind: Kind::Pawn }));
        assert_eq!(stored.raw.castling, 0xF);
        // 0xe6 = (pawn, ordinal 3, +0, +2): the fourth stored pawn (d-file)
        // steps twice, which for Black is 1...d5.
        let mv = decode_byte(&after_e4, &stored, 0xe6).unwrap();
        assert_eq!(mv.to_string(), "d7d5");
    }

    #[test]
    fn a_castle_free_king_on_the_queen_side_is_mirrored() {
        let board = parse_fen("8/8/8/8/8/7P/5k2/1K6 w - - 0 1").unwrap();
        let stored = stored_form(&board);
        assert!(stored.mirrored && !stored.flipped);
        // b1 mirrored is g1.
        assert_eq!(stored.raw.squares[6], Some(Man { white: true, kind: Kind::King }));
        // King one file right (0xbe) in the stored form is one file left for real.
        let mv = decode_byte(&board, &stored, 0xbe).unwrap();
        assert_eq!(mv.to_string(), "b1a1");
    }

    #[test]
    fn castling_bytes_become_king_to_rook_moves() {
        let board = parse_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        let stored = stored_form(&board);
        assert_eq!(decode_byte(&board, &stored, 0x6b).unwrap().to_string(), "e1h1");
        assert_eq!(decode_byte(&board, &stored, 0xf6).unwrap().to_string(), "e1a1");
    }

    #[test]
    fn en_passant_is_keyed_only_when_a_pawn_can_take() {
        let can = parse_fen("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1").unwrap();
        assert_eq!(stored_form(&can).raw.ep_file, Some(3));
        let cannot = parse_fen("4k3/8/8/3p4/8/8/8/4K3 w - d6 0 1").unwrap();
        assert_eq!(stored_form(&cannot).raw.ep_file, None);
    }

    #[test]
    fn an_unknown_byte_is_a_typed_error() {
        let board = Board::startpos();
        let stored = stored_form(&board);
        assert_eq!(decode_byte(&board, &stored, 0x02), Err(MoveError::UnknownByte(0x02)));
    }
}
