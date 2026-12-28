//! The "Tactics" boxes of the "Manoeuvres" page, as definitions of our own.
//!
//! ChessBase does not publish what its boxes test, and its answers follow an
//! engine's line. Here every theme is a pattern on the board, plus, for most,
//! the condition that the move *wins material* as far as three plies show: the
//! move, any reply, and the best single exchange (or mate) after it. Nothing is
//! read from the rest of the game. `docs/search.md` states each definition.
//!
//! "Worth" is 1, 3, 3, 5 and 9 pawns, so a bishop for a knight is an even trade.

use gigachess::move_event::{MoveAction, MoveEvent};
use gigachess::see::{ExchangeMode, MaterialValues, evaluate_at_least, evaluate_square, evaluate_square_at_least};
use gigachess::{Board, Color, Move, Role, Square, geometry};

const VALUES: MaterialValues = MaterialValues { pawn: 100, knight: 300, bishop: 300, rook: 500, queen: 900 };
const LEGAL: ExchangeMode = ExchangeMode::Legal;
const PAWN: i32 = 100;

/// A set of tactical themes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Themes(u32);

impl Themes {
    /// No theme.
    pub const NONE: Self = Self(0);
    /// `pin`: the moved piece pins a piece, or stands where only a pinned piece could take it.
    pub const PIN: Self = Self(1);
    /// `frk`: the moved piece attacks two targets.
    pub const DOUBLE_ATTACK: Self = Self(1 << 1);
    /// `skw`: the moved piece attacks a piece with a lesser target behind it.
    pub const SKEWER: Self = Self(1 << 2);
    /// `dis`: the move opens another piece's attack.
    pub const DISCOVERED_ATTACK: Self = Self(1 << 3);
    /// `rmv`: the move captures a defender.
    pub const REMOVE_DEFENDER: Self = Self(1 << 4);
    /// `ovr`: a recapture would leave another piece undefended.
    pub const OVERWORKED: Self = Self(1 << 5);
    /// `dfl`: a piece that alone defends another is lured or driven away.
    pub const DEFLECTION: Self = Self(1 << 6);
    /// `dec`: taking the offered piece runs into mate or a double attack.
    pub const DECOY: Self = Self(1 << 7);
    /// `trp`: an attacked piece has no safe square.
    pub const TRAPPED: Self = Self(1 << 8);
    /// `zwz`: a stronger threat instead of a recapture.
    pub const ZWISCHENZUG: Self = Self(1 << 9);
    /// `bkr`: mate on the back rank, now or if the piece is taken.
    pub const BACK_RANK: Self = Self(1 << 10);
    /// `clr`: a sacrifice that clears a square or line for another piece.
    pub const CLEARANCE: Self = Self(1 << 11);
    /// `prm`: a promotion, now or against any reply.
    pub const PROMOTION: Self = Self(1 << 12);
    /// `dem`: a sacrifice against the pawns in front of the king.
    pub const DEMOLITION: Self = Self(1 << 13);
    /// `ray`: support through the enemy piece that could take.
    pub const X_RAY: Self = Self(1 << 14);
    /// `soh`: the exchange on the destination loses the exchange or more.
    pub const LOSES_MATERIAL: Self = Self(1 << 15);
    /// `!`: the exchange on the destination loses a pawn or more.
    pub const SACRIFICE: Self = Self(1 << 16);

    /// Every theme with the letters it has in ChessBase's list of steps.
    pub const ALL: [(Self, &'static str); 17] = [
        (Self::PIN, "pin"),
        (Self::DOUBLE_ATTACK, "frk"),
        (Self::SKEWER, "skw"),
        (Self::DISCOVERED_ATTACK, "dis"),
        (Self::REMOVE_DEFENDER, "rmv"),
        (Self::OVERWORKED, "ovr"),
        (Self::DEFLECTION, "dfl"),
        (Self::DECOY, "dec"),
        (Self::TRAPPED, "trp"),
        (Self::ZWISCHENZUG, "zwz"),
        (Self::BACK_RANK, "bkr"),
        (Self::CLEARANCE, "clr"),
        (Self::PROMOTION, "prm"),
        (Self::DEMOLITION, "dem"),
        (Self::X_RAY, "ray"),
        (Self::LOSES_MATERIAL, "soh"),
        (Self::SACRIFICE, "!"),
    ];

    /// Whether the set is empty.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether every theme of `other` is in this set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// The themes of either set.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// The themes of both sets.
    #[must_use]
    pub fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

/// Which of the `wanted` themes the legal move `mv` has, played on `before`.
/// `previous_capture` is the square the opponent's last move captured on, if it
/// was a capture; only [`Themes::ZWISCHENZUG`] uses it.
pub fn move_themes(before: &Board, mv: Move, previous_capture: Option<Square>, wanted: Themes) -> Themes {
    let mut after = *before;
    after.make_move_unchecked(mv);
    themes_between(before, &after, mv, previous_capture, wanted)
}

/// [`move_themes`] with the position after the move at hand, its checkers fresh.
pub(super) fn themes_between(
    before: &Board,
    after: &Board,
    mv: Move,
    previous_capture: Option<Square>,
    wanted: Themes,
) -> Themes {
    let Some(MoveEvent {
        side,
        action: MoveAction::Piece { mover, from, to, resulting_role, captured, castle_rook, .. },
        ..
    }) = MoveEvent::from_validated(before, mv)
    else {
        return Themes::NONE;
    };
    let mut gained = captured.map_or(0, |c| VALUES.value(c.piece.role));
    if resulting_role != mover.role {
        gained += VALUES.value(resulting_role) - PAWN;
    }
    let mut look = Look {
        before,
        after,
        side,
        enemy: side.other(),
        from,
        to,
        role: resulting_role,
        promotes: resulting_role != mover.role,
        castles: castle_rook.is_some(),
        captured: captured.map(|c| (c.square, c.piece.role)),
        gained,
        previous_capture,
        balance: None,
        wins: None,
        takers: None,
    };
    let mut found = Themes::NONE;
    for (theme, _) in Themes::ALL {
        if wanted.contains(theme) && look.has(theme) {
            found = found.union(theme);
        }
    }
    found
}

/// The squares of a bitboard.
fn squares(mut bits: u64) -> impl Iterator<Item = Square> {
    std::iter::from_fn(move || {
        if bits == 0 {
            return None;
        }
        let square = Square::new(bits.trailing_zeros() as u8);
        bits &= bits - 1;
        Some(square)
    })
}

/// What a piece is worth; more than anything for the king.
fn worth(role: Role) -> i32 {
    if role == Role::King { 10_000 } else { VALUES.value(role) }
}

fn role_at(board: &Board, square: Square) -> Role {
    board.piece_at(square).map_or(Role::Pawn, |p| p.role)
}

/// The squares attacked by the piece on `square`.
fn attacks(board: &Board, square: Square) -> u64 {
    board.piece_at(square).map_or(0, |p| geometry::attacks_from(square, p.color, p.role, board.occupied()))
}

/// The bishops, rooks and queens of `side`: the pieces that attack along lines.
fn sliders(board: &Board, side: Color) -> u64 {
    board.piece_bb(side, Role::Bishop) | board.piece_bb(side, Role::Rook) | board.piece_bb(side, Role::Queen)
}

fn play(board: &Board, mv: Move) -> Board {
    let mut next = *board;
    next.make_move_unchecked(mv);
    next
}

fn is_mate(board: &Board) -> bool {
    board.checkers_bb() != 0 && board.legal_moves().is_empty()
}

/// What `mv` captures and gains by promoting.
fn gain_of(board: &Board, mv: Move) -> i32 {
    let Some(MoveEvent { action: MoveAction::Piece { mover, resulting_role, captured, .. }, .. }) =
        MoveEvent::from_validated(board, mv)
    else {
        return 0;
    };
    let promotion = if resulting_role == mover.role { 0 } else { VALUES.value(resulting_role) - PAWN };
    captured.map_or(0, |c| VALUES.value(c.piece.role)) + promotion
}

/// What is left of `gained` once the side to move has taken on `square`, if it
/// likes to, and the exchange there has run its course.
fn after_exchange(board: &Board, square: Square, gained: i32) -> i32 {
    gained - evaluate_square(board, square, VALUES, LEGAL).unwrap_or(0).max(0)
}

/// Whether the side to move can take the piece on `square` at a profit.
fn is_loose(board: &Board, square: Square, by: Color) -> bool {
    let role = role_at(board, square);
    let attackers = geometry::geometric_attackers(board, square, by);
    role != Role::King
        && attackers != 0
        && (geometry::defenders(board, square) == 0
            || squares(attackers).any(|a| worth(role_at(board, a)) < worth(role)))
}

/// One move being classified. Costly answers are computed once, when asked.
struct Look<'b> {
    before: &'b Board,
    after: &'b Board,
    side: Color,
    enemy: Color,
    from: Square,
    to: Square,
    role: Role,
    promotes: bool,
    castles: bool,
    captured: Option<(Square, Role)>,
    gained: i32,
    previous_capture: Option<Square>,
    balance: Option<i32>,
    wins: Option<bool>,
    takers: Option<u64>,
}

impl Look<'_> {
    fn has(&mut self, theme: Themes) -> bool {
        match theme {
            Themes::SACRIFICE => self.balance() <= -PAWN,
            Themes::LOSES_MATERIAL => self.balance() <= -2 * PAWN,
            Themes::PIN => self.pins() && self.wins(),
            Themes::DOUBLE_ATTACK => self.targets(self.after, self.to).count_ones() >= 2 && self.wins(),
            Themes::SKEWER => self.skewers() && self.wins(),
            Themes::DISCOVERED_ATTACK => self.discovers() && self.wins(),
            Themes::REMOVE_DEFENDER => self.removes_defender() && self.wins(),
            Themes::OVERWORKED => self.overloads() && self.wins(),
            Themes::DEFLECTION => self.deflects() && self.wins(),
            Themes::DECOY => self.balance() <= -PAWN && self.decoys(),
            Themes::TRAPPED => self.traps() && self.wins(),
            Themes::ZWISCHENZUG => self.intervenes() && self.wins(),
            Themes::BACK_RANK => self.back_rank(),
            Themes::CLEARANCE => self.balance() <= -PAWN && self.clears(),
            Themes::PROMOTION => self.promotes || self.threatens_promotion(),
            Themes::DEMOLITION => self.demolishes(),
            Themes::X_RAY => self.x_rays() && self.wins(),
            _ => false,
        }
    }

    /// The outcome of the exchange on the destination.
    fn balance(&mut self) -> i32 {
        *self.balance.get_or_insert_with(|| after_exchange(self.after, self.to, self.gained))
    }

    /// The enemy pieces that may legally take the moved piece.
    fn takers(&mut self) -> u64 {
        *self.takers.get_or_insert_with(|| geometry::legal_capture_origins(self.after, self.to))
    }

    /// Whether the move mates or, against every reply, leaves its side at least
    /// a pawn up after one more exchange, or able to mate.
    fn wins(&mut self) -> bool {
        if let Some(known) = self.wins {
            return known;
        }
        let replies = self.after.legal_moves();
        let wins = if replies.is_empty() {
            self.after.checkers_bb() != 0
        } else {
            replies.iter().all(|&reply| {
                let need = PAWN - self.gained + gain_of(self.after, reply);
                need <= 0 || {
                    let next = play(self.after, reply);
                    let moves = next.legal_moves();
                    moves.iter().any(|&m| match evaluate_at_least(&next, m, VALUES, LEGAL, need) {
                        Some(enough) => enough,
                        None => {
                            m.promotion().is_some()
                                && after_exchange(&play(&next, m), m.to(), gain_of(&next, m)) >= need
                        }
                    }) || moves.iter().any(|&m| is_mate(&play(&next, m)))
                }
            })
        };
        self.wins = Some(wins);
        wins
    }

    /// The enemy pieces the piece on `square` attacks that are the king, worth
    /// more than it, or undefended.
    fn targets(&self, board: &Board, square: Square) -> u64 {
        let own = worth(role_at(board, square));
        squares(attacks(board, square) & board.occ_color(self.enemy))
            .filter(|&t| self.is_target(board, t, own))
            .fold(0, |all, t| all | t.bit())
    }

    fn is_target(&self, board: &Board, square: Square, attacker: i32) -> bool {
        worth(role_at(board, square)) > attacker || geometry::defenders(board, square) == 0
    }

    /// Each pair of enemy pieces in line with the moved piece, nearest first.
    fn lines(&self) -> impl Iterator<Item = (Square, Square)> + '_ {
        let enemies = self.after.occ_color(self.enemy);
        let long = matches!(self.role, Role::Bishop | Role::Rook | Role::Queen);
        let near = if long && !self.castles { attacks(self.after, self.to) & enemies } else { 0 };
        squares(near).filter_map(move |front| {
            let behind =
                geometry::xray_from(self.to, self.side, self.role, self.after.occupied(), front.bit()) & enemies;
            squares(behind).next().map(|back| (front, back))
        })
    }

    fn pins(&mut self) -> bool {
        let own = worth(self.role);
        let pinned = self.lines().any(|(front, back)| {
            let (front, back) = (worth(role_at(self.after, front)), worth(role_at(self.after, back)));
            front < back && back > own
        });
        pinned || {
            // A piece that would take, were it not pinned to its king.
            let (straight, diagonal) = geometry::absolute_pins(self.after, self.enemy);
            let held = geometry::geometric_attackers(self.after, self.to, self.enemy) & (straight | diagonal);
            held & !self.takers() != 0
        }
    }

    fn skewers(&self) -> bool {
        let own = worth(self.role);
        self.lines().any(|(front, back)| {
            let ahead = worth(role_at(self.after, front));
            ahead > own && ahead >= worth(role_at(self.after, back)) && self.is_target(self.after, back, own)
        })
    }

    fn discovers(&self) -> bool {
        squares(sliders(self.after, self.side) & sliders(self.before, self.side) & !self.to.bit()).any(|s| {
            let own = worth(role_at(self.after, s));
            let opened = attacks(self.after, s) & !attacks(self.before, s) & self.after.occ_color(self.enemy);
            squares(opened).any(|t| self.is_target(self.after, t, own))
        })
    }

    fn removes_defender(&self) -> bool {
        let Some((square, _)) = self.captured else { return false };
        squares(attacks(self.before, square) & self.after.occ_color(self.enemy))
            .any(|x| is_loose(self.after, x, self.side) && !is_loose(self.before, x, self.side))
    }

    /// The pieces of `defenders` that alone protect another attacked piece.
    fn overburdened(&self, defenders: u64) -> impl Iterator<Item = Square> + '_ {
        squares(defenders).filter(|&d| {
            squares(attacks(self.after, d) & self.after.occ_color(self.enemy)).any(|x| {
                role_at(self.after, x) != Role::King
                    && geometry::defenders(self.after, x) == d.bit()
                    && geometry::geometric_attackers(self.after, x, self.side) & !self.to.bit() != 0
            })
        })
    }

    /// The captured piece had a defender that alone protects another one too.
    fn overloads(&mut self) -> bool {
        let takers = squares(self.takers()).filter(|&d| attacks(self.before, d) & self.to.bit() != 0);
        let takers = takers.fold(0, |all, d| all | d.bit());
        self.captured.is_some() && self.overburdened(takers).next().is_some()
    }

    /// A lone defender is lured away by an offer, or driven away by an attack.
    fn deflects(&mut self) -> bool {
        let lured = if self.balance() <= -PAWN { self.takers() } else { 0 };
        let driven = self.targets(self.after, self.to);
        self.overburdened(lured | driven).next().is_some()
    }

    /// Whether the king, or a piece worth more than the one offered, may take
    /// it and then be mated or hit, safely, by a double attack.
    fn decoys(&mut self) -> bool {
        let own = worth(self.role);
        squares(self.takers()).any(|v| {
            let lured = worth(role_at(self.after, v));
            lured > own && {
                let taken = play(self.after, Move::new(v, self.to, None));
                taken.legal_moves().iter().any(|&m| {
                    let next = play(&taken, m);
                    if is_mate(&next) {
                        return true;
                    }
                    let targets = self.targets(&next, m.to());
                    targets & self.to.bit() != 0
                        && targets.count_ones() >= 2
                        && after_exchange(&next, m.to(), gain_of(&taken, m)) >= 0
                })
            }
        })
    }

    fn traps(&self) -> bool {
        if self.after.checkers_bb() != 0 {
            return false;
        }
        let pieces = self.after.occ_color(self.enemy)
            & !self.after.piece_bb(self.enemy, Role::Pawn)
            & !self.after.piece_bb(self.enemy, Role::King);
        let mut moves = None;
        squares(pieces).any(|x| {
            is_loose(self.after, x, self.side)
                && moves
                    .get_or_insert_with(|| self.after.legal_moves())
                    .iter()
                    .filter(|m| m.from() == x)
                    .all(|&m| after_exchange(&play(self.after, m), m.to(), gain_of(self.after, m)) < 0)
        })
    }

    fn intervenes(&self) -> bool {
        let Some(square) = self.previous_capture.filter(|&s| s != self.to) else { return false };
        let ahead = worth(role_at(self.before, square));
        let threat = self.after.checkers_bb() != 0
            || squares(attacks(self.after, self.to) & self.after.occ_color(self.enemy))
                .any(|t| worth(role_at(self.after, t)) > ahead);
        threat && evaluate_square_at_least(self.before, square, VALUES, LEGAL, 0) == Some(true)
    }

    /// Whether `board` is mate by a rook or queen along the king's first rank.
    fn is_back_rank_mate(&self, board: &Board) -> bool {
        let king = board.king_square(self.enemy);
        let home = if self.enemy == Color::White { 0 } else { 7 };
        king.rank() == home
            && squares(board.checkers_bb())
                .any(|c| c.rank() == home && matches!(role_at(board, c), Role::Rook | Role::Queen))
            && is_mate(board)
    }

    fn back_rank(&mut self) -> bool {
        if self.is_back_rank_mate(self.after) {
            return true;
        }
        let home = if self.enemy == Color::White { 0 } else { 7 };
        if self.after.king_square(self.enemy).rank() != home {
            return false;
        }
        squares(self.takers()).any(|d| {
            let last = self.to.rank() == 0 || self.to.rank() == 7;
            let promotion = (last && role_at(self.after, d) == Role::Pawn).then_some(Role::Queen);
            let taken = play(self.after, Move::new(d, self.to, promotion));
            let heavy = taken.piece_bb(self.side, Role::Rook) | taken.piece_bb(self.side, Role::Queen);
            taken.legal_moves().iter().any(|&m| {
                heavy & m.from().bit() != 0 && m.to().rank() == home && self.is_back_rank_mate(&play(&taken, m))
            })
        })
    }

    fn clears(&self) -> bool {
        let replies = self.after.legal_moves();
        !replies.is_empty()
            && replies.iter().all(|&reply| {
                let next = play(self.after, reply);
                let need = PAWN - self.gained + gain_of(self.after, reply);
                next.legal_moves().iter().any(|&m| {
                    let through = m.to().bit() | geometry::between(m.from(), m.to());
                    m.from() != self.to
                        && through & self.from.bit() != 0
                        && (evaluate_at_least(&next, m, VALUES, LEGAL, need) == Some(true) || is_mate(&play(&next, m)))
                })
            })
    }

    fn threatens_promotion(&self) -> bool {
        let ready = if self.side == Color::White { 0x00ff_0000_0000_0000 } else { 0xff00 };
        if self.after.piece_bb(self.side, Role::Pawn) & ready == 0 {
            return false;
        }
        let replies = self.after.legal_moves();
        !replies.is_empty()
            && replies.iter().all(|&reply| {
                let next = play(self.after, reply);
                let need = PAWN - self.gained + gain_of(self.after, reply);
                next.legal_moves().iter().any(|&m| {
                    m.promotion().is_some() && after_exchange(&play(&next, m), m.to(), gain_of(&next, m)) >= need
                })
            })
    }

    fn demolishes(&mut self) -> bool {
        let king = self.after.king_square(self.enemy);
        let depth = if self.enemy == Color::White { king.rank() } else { 7 - king.rank() };
        self.captured.is_some_and(|(_, role)| role == Role::Pawn)
            && !matches!(self.role, Role::Pawn | Role::King)
            && depth <= 1
            && king.distance(self.to) == 1
            && self.balance() <= -PAWN
    }

    fn x_rays(&mut self) -> bool {
        let occupied = self.after.occupied();
        let supports = sliders(self.after, self.side) & !self.to.bit();
        let direct = geometry::geometric_attackers(self.after, self.to, self.side);
        squares(self.takers()).any(|taker| {
            geometry::attackers_with_occupancy(self.after, self.to, self.side, occupied & !taker.bit())
                & supports
                & !direct
                != 0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Themes {
        Themes::ALL.iter().fold(Themes::NONE, |all, &(theme, _)| all.union(theme))
    }

    /// The themes of a move written as two squares, by their letters.
    fn themes(fen: &str, uci: &str, previous: Option<&str>) -> Vec<&'static str> {
        let board = gigachess::fen::parse_fen(fen).expect("a board");
        let legal = board.legal_moves();
        let mv = legal.iter().find(|m| m.to_uci_string() == uci).expect("a legal move");
        let previous = previous.map(|s| Square::from_alg(s).expect("a square"));
        let found = move_themes(&board, *mv, previous, all());
        Themes::ALL.iter().filter(|(t, _)| found.contains(*t)).map(|&(_, name)| name).collect()
    }

    /// For each theme an invented move that has it and one that has not.
    #[test]
    fn every_theme_has_a_move_with_it_and_one_without() {
        let previous = Some("d4");
        for (theme, fen, with, without) in [
            // The knight may not leave the king's file.
            ("pin", "4k3/8/8/4n3/8/8/8/R5K1 w - - 0 1", "a1e1", "a1d1"),
            ("frk", "r3k3/8/8/1N6/8/8/8/4K3 w - - 0 1", "b5c7", "b5d4"),
            // The king must leave the rook behind it.
            ("skw", "8/8/8/r2k4/8/8/8/1K5R w - - 0 1", "h1h5", "h1h4"),
            // The bishop checks and opens the rook on the queen.
            ("dis", "3qk3/8/8/8/8/3B4/8/3RK3 w - - 0 1", "d3b5", "e1e2"),
            // The knight was all that held the bishop.
            ("rmv", "6k1/8/2n5/4b3/B7/8/4R3/6K1 w - - 0 1", "a4c6", "a4b3"),
            // The rook holds both the knight and the bishop.
            ("ovr", "b2r2k1/8/8/8/3n4/8/8/R2R2K1 w - - 0 1", "d1d4", "d1d2"),
            // The knight that holds the bishop must go, or fall.
            ("dfl", "b5k1/8/1n6/8/2P5/8/8/R5K1 w - - 0 1", "c4c5", "g1f1"),
            // Kxh8 meets a fork of king and queen.
            ("dec", "3q4/5pk1/8/4N3/8/8/8/6KQ w - - 0 1", "h1h8", "h1h2"),
            // Pawns cover both squares of the knight.
            ("trp", "n7/8/3P4/P7/8/6k1/8/1K5R w - - 0 1", "h1h8", "h1f1"),
            // Black took on d4; the check comes first, the rook takes back later.
            ("zwz", "6k1/8/8/8/3n4/8/8/R2R2K1 w - - 0 1", "a1a8", "d1d4"),
            ("bkr", "6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", "a1a8", "a1a7"),
            // The knight offers itself with check to free the rook's file.
            ("clr", "3q2k1/4p1p1/8/3N4/8/8/8/3RK3 w - - 0 1", "d5f6", "d5c3"),
            ("prm", "4k3/8/P7/8/8/8/8/4K3 w - - 0 1", "a6a7", "e1e2"),
            ("dem", "5rk1/5ppp/8/8/8/3B4/8/6K1 w - - 0 1", "d3h7", "d3e2"),
            // The rook on d1 supports d5 through the rook that would take there.
            ("ray", "6k1/8/8/3p4/2Br4/8/8/3R2K1 w - - 0 1", "c4d5", "d1e1"),
            ("soh", "6k1/1p6/2b5/8/8/8/8/2R3K1 w - - 0 1", "c1c6", "c1d1"),
            // A pawn is a sacrifice, but no loss of material.
            ("!", "6k1/8/5p2/8/4P3/8/8/6K1 w - - 0 1", "e4e5", "g1g2"),
        ] {
            assert!(themes(fen, with, previous).contains(&theme), "{theme} {with}: {:?}", themes(fen, with, previous));
            assert!(!themes(fen, without, previous).contains(&theme), "{theme} {without}");
        }
    }

    #[test]
    fn exchanges_are_counted_to_the_end() {
        // Rook for a protected knight is the exchange; for a loose one, a gain.
        let has = |fen, mv, theme| themes(fen, mv, None).contains(&theme);
        assert!(has("6k1/1p6/2n5/8/8/8/8/2R3K1 w - - 0 1", "c1c6", "soh"));
        assert!(!has("6k1/8/2n5/8/8/8/8/2R3K1 w - - 0 1", "c1c6", "!"));
        // A bishop for a protected knight is an even trade.
        assert!(!has("6k1/1p6/2n5/1B6/8/8/8/6K1 w - - 0 1", "b5c6", "!"));
        // A pawn offered is a sacrifice, not a loss of the exchange.
        assert!(!has("6k1/8/5p2/8/4P3/8/8/6K1 w - - 0 1", "e4e5", "soh"));
        // A pinned pawn cannot take.
        assert!(has("6k1/8/5p2/8/4N3/8/8/6K1 w - - 0 1", "e4g5", "!"));
        assert!(!has("7k/8/5p2/8/3BN3/8/8/6K1 w - - 0 1", "e4g5", "!"));
    }

    #[test]
    fn a_zwischenzug_needs_a_capture_to_answer() {
        let fen = "6k1/8/8/8/3n4/8/8/R2R2K1 w - - 0 1";
        assert!(!themes(fen, "a1a8", None).contains(&"zwz"));
    }

    #[test]
    fn both_colours_are_alike() {
        // The fork above with colours and ranks exchanged.
        assert!(themes("4k3/8/8/8/1n6/8/8/R3K3 b - - 0 1", "b4c2", None).contains(&"frk"));
        assert!(themes("r5k1/8/8/8/8/8/5PPP/6K1 b - - 0 1", "a8a1", None).contains(&"bkr"));
    }

    #[test]
    fn letters_are_unique() {
        for (i, (theme, name)) in Themes::ALL.iter().enumerate() {
            for (other, letters) in &Themes::ALL[i + 1..] {
                assert!(name != letters && theme.intersection(*other).is_empty());
            }
        }
    }
}
