//! The "Position" search over generated classic and 2CBH databases: each board,
//! the jokers, the mirrors, First / Length / Last, and the combinations with
//! the "Game data" page.

use cbvault::bridge::Database;
mod support;
use cbvault::query::NativeQueryError;
use cbvault::query::{MoveNumbering, NativeQuerySession, contracts as q, parse_fragment};
use q::Eligibility;
use support::*;

use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_fixtures::twocbh;
use gigachess::Board;

/// The games both databases hold, in this order (White is player 0 in all
/// but game 2):
///
/// 1. 1.e4 e5 2.Nf3 Nc6 3.Bc4: the bishop reaches c4 on the last move
/// 2. 1.f3 e5 2.g4 Qh4#: fool's mate, White is player 1
/// 3. 1.e4 e5 2.Nf3 Nc6 3.Bc4 Bc5 4.d3: the bishop stays on c4
/// 4. no moves at all
const LINES: [&str; 4] = ["e2e4 e7e5 g1f3 b8c6 f1c4", "f2f3 e7e5 g2g4 d8h4", "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 d2d3", ""];

/// The classic database: the four games and, with `variation`, a fifth whose
/// main line is 1.e4 e5 2.Nf3 with 2.Bc4 only as a variation.
fn classic_db(name: &str, variation: bool) -> cbvault_fixtures::TempDb {
    let board = Board::startpos();
    let record = |toks: &[Tok<'_>]| classic::move_record(0, None, None, &classic::encode(&board, toks, 0, false));
    let mut records: Vec<Vec<u8>> = LINES
        .iter()
        .map(|line| {
            let mut toks: Vec<Tok<'_>> = line.split_whitespace().map(Tok::Mv).collect();
            toks.push(Tok::End);
            record(&toks)
        })
        .collect();
    if variation {
        records.push(record(&[
            Tok::Mv("e2e4"),
            Tok::Mv("e7e5"),
            Tok::Var,
            Tok::Mv("g1f3"),
            Tok::End,
            Tok::Mv("f1c4"),
            Tok::End,
        ]));
    }
    let mut b = Builder::new();
    for (i, r) in records.iter().enumerate() {
        let h = b.game(r);
        if i == 1 {
            h[0x09..0x0c].copy_from_slice(&1u32.to_be_bytes()[1..]);
            h[0x0c..0x0f].copy_from_slice(&0u32.to_be_bytes()[1..]);
            h[0x1b] = 0;
        }
    }
    b.write(name)
}

/// The 2CBH database: the four games.
fn twocbh_db(name: &str) -> cbvault_fixtures::TempDb {
    let temp = cbvault_fixtures::TempDb::create(name);
    let mut b = twocbh::Builder::new();
    b.player("Morphy", "Paul");
    b.player("Anderssen", "Adolf");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    let moves: Vec<i64> = LINES.iter().map(|line| b.moves(1, &twocbh::words(&mut Board::startpos(), line))).collect();
    for (i, m) in moves.into_iter().enumerate() {
        let rec = b.game(m);
        let (white, black) = if i == 1 { (1, 0) } else { (0, 1) };
        twocbh::set_entities(rec, white, black, 0);
        rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
        rec[0x58] = if i == 1 { 0 } else { 2 };
    }
    b.write_to(&temp);
    temp
}

fn ids(db: &Database, query: &FixtureCriteria) -> Vec<u32> {
    let one = search(db, query, 1).expect("a search").ids;
    let many = search(db, query, 4).expect("a parallel search").ids;
    assert_eq!(one, many, "the thread count does not change the answer");
    one
}

/// A query with only the "Position" page, built by `set`.
fn position(set: impl FnOnce(&mut FixturePosition)) -> FixtureCriteria {
    let mut p = FixturePosition::default();
    set(&mut p);
    FixtureCriteria { position: Some(p), ..FixtureCriteria::default() }
}

fn board_of(text: &str) -> cbvault::query::Fragment {
    parse_fragment(text).expect("a board")
}

/// The checks both generations must pass alike.
fn shared_checks(db: &Database) {
    // "Look for": every man on its square, other squares free.
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("Bc4"))), [1, 3]);
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("Bc4 bc5"))), [3]);
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("qh4 Pf3g4"))), [2]);
    // The start position counts, and so does a game without moves.
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("Ke1 Pe2"))), [1, 2, 3, 4]);

    // Jokers: any white man on f3 (a knight in 1 and 3, a pawn in 2).
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("Xf3"))), [1, 2, 3]);
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("xf3"))), [] as [u32; 0]);

    // "Or": at least one of its men, together with "Look for".
    let or = position(|p| {
        p.look_for = board_of("Ke1");
        p.or = board_of("Bc4 qh4");
    });
    assert_eq!(ids(db, &or), [1, 2, 3]);
    assert_eq!(ids(db, &position(|p| p.or = board_of("bc5 qh4"))), [2, 3]);

    // "Exclude": none of its men; several may share a square.
    let exclude = |men: &str| {
        position(|p| {
            p.look_for = board_of("Bc4");
            p.exclude = board_of(men);
        })
    };
    assert_eq!(ids(db, &exclude("bc5")), [1, 3], "game 3 has Bc4 before ...Bc5 too");
    assert_eq!(ids(db, &exclude("Pe2 Pe4")), [] as [u32; 0], "the e-pawn is on e4 in both");
    assert_eq!(ids(db, &exclude("Pd2 Pd3")), [] as [u32; 0]);
    assert_eq!(
        ids(
            db,
            &position(|p| {
                p.look_for = board_of("Bc4");
                p.exclude = board_of("bc5");
                p.length = 2;
            })
        ),
        [] as [u32; 0],
        "in game 3 the second position with Bc4 has ...Bc5"
    );

    // Mirrors: vertical reflects left to right; horizontal top to bottom with
    // the colours swapped.
    assert_eq!(ids(db, &position(|p| p.look_for = board_of("Bf4"))), [] as [u32; 0]);
    assert_eq!(
        ids(
            db,
            &position(|p| {
                p.look_for = board_of("Bf4");
                p.mirror_vertical = true;
            })
        ),
        [1, 3]
    );
    assert_eq!(
        ids(
            db,
            &position(|p| {
                p.look_for = board_of("Qh5");
                p.mirror_horizontal = true;
            })
        ),
        [2],
        "the white queen on h5, reflected, is the black queen on h4"
    );

    // Bounded inclusive window First..=Last: First defines the start, Last
    // defines the end, and both initial and final positions count when inside.
    let window = |first, length, last| {
        position(|p| {
            p.look_for = board_of("qh4");
            (p.first, p.length, p.last) = (first, length, last);
        })
    };
    assert_eq!(ids(db, &window(1, 1, 40)), [2]);
    assert_eq!(ids(db, &window(1, 1, 1)), [] as [u32; 0], "Last 1 stops before move 2");
    assert_eq!(ids(db, &window(2, 1, 2)), [2], "qh4 arrives on move 2");
    assert_eq!(ids(db, &window(3, 1, 40)), [] as [u32; 0], "First 3 excludes move 2");
    let last2 = |men: &str| {
        position(|p| {
            p.look_for = board_of(men);
            p.last = 2;
        })
    };
    assert_eq!(ids(db, &last2("Bc4")), [] as [u32; 0], "3.Bc4 is strictly past Last 2");
    assert_eq!(ids(db, &last2("bc5")), [] as [u32; 0], "3...bc5 is strictly past Last 2");
    let last3 = |men: &str| {
        position(|p| {
            p.look_for = board_of(men);
            p.last = 3;
        })
    };
    assert_eq!(ids(db, &last3("Bc4")), [1, 3], "3.Bc4 is inside Last 3 (including final position of game 1)");
    assert_eq!(ids(db, &last3("bc5")), [3], "3...bc5 is inside Last 3");
    assert_eq!(ids(db, &window(1, 2, 40)), [] as [u32; 0], "the game ends as she arrives");
    let bishop = |length| {
        position(|p| {
            p.look_for = board_of("Bc4");
            p.length = length;
        })
    };
    assert_eq!(ids(db, &bishop(3)), [3], "Bc4, ...Bc5, d3: three positions");
    assert_eq!(ids(db, &bishop(4)), [] as [u32; 0]);

    // Combined with the "Game data" page: names, results and endings.
    let mut q = position(|p| p.look_for = board_of("qh4"));
    q.endings = FixtureEndings { mate: true, ..FixtureEndings::default() };
    assert_eq!(ids(db, &q), [2]);
    let mut q = position(|p| p.look_for = board_of("Bc4"));
    q.endings = FixtureEndings { mate: true, ..FixtureEndings::default() };
    assert_eq!(ids(db, &q), [] as [u32; 0]);
    let mut q = position(|p| p.look_for = board_of("Ke1"));
    q.white = FixturePlayer::parse("Anderssen");
    assert_eq!(ids(db, &q), [2]);

    // Refusals.
    let refused = |q: FixtureCriteria| search(db, &q, 1).expect_err("refused");
    assert!(matches!(
        refused(position(|p| p.sacrifice = true)),
        NativeQueryError::Contract(q::QueryError::Unsupported(_))
    ));
    assert!(matches!(refused(position(|_| {})), NativeQueryError::Contract(q::QueryError::Invalid(_))));
    assert!(matches!(
        refused(position(|p| {
            p.look_for = board_of("Ke1");
            (p.first, p.last) = (10, 5);
        })),
        NativeQueryError::Contract(q::QueryError::Invalid(_))
    ));
}

#[test]
fn every_position_feature_works_on_a_classic_database() {
    let temp = classic_db("query_position_classic", false);
    let db = Database::open(temp.base()).expect("open");
    shared_checks(&db);
    let temp = classic_db("query_position_variation", true);
    let db = Database::open(temp.base()).expect("open");
    // Only the main line is searched by default: game 5 has Bc4 in a variation only.
    assert_eq!(ids(&db, &position(|p| p.look_for = board_of("Nf3"))), [1, 3, 5]);
    assert_eq!(ids(&db, &position(|p| p.look_for = board_of("Bc4"))), [1, 3]);
    // With include_variations enabled, game 5 matches as well.
    assert_eq!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Bc4");
                p.include_variations = true;
            })
        ),
        [1, 3, 5]
    );
}

#[test]
fn every_position_feature_works_on_a_twocbh_database() {
    let temp = twocbh_db("query_position_twocbh");
    let db = Database::open(temp.base()).expect("open");
    shared_checks(&db);
}

#[test]
fn cancelled_position_search_reports_incomplete() {
    let temp = twocbh_db("query_position_cancel");
    let db = Database::open(temp.base()).expect("open");
    let q = position(|p| p.look_for = board_of("Ke1"));
    assert!(matches!(
        run(
            &db,
            &q,
            &cbvault::bridge::SearchContext::new(2).unwrap(),
            1,
            db.records(),
            None,
            q::Cancellation(Some(&|| true))
        ),
        Err(NativeQueryError::Contract(q::QueryError::Cancelled))
    ));
}

/// A 2CBH database of `games`, each a list of raw move words.
fn twocbh_words_db(name: &str, games: &[Vec<u16>]) -> cbvault_fixtures::TempDb {
    let temp = cbvault_fixtures::TempDb::create(name);
    let mut b = twocbh::Builder::new();
    b.player("Morphy", "Paul");
    b.player("Anderssen", "Adolf");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    let moves: Vec<i64> = games.iter().map(|w| b.moves(1, w)).collect();
    for m in moves {
        let rec = b.game(m);
        twocbh::set_entities(rec, 0, 1, 0);
        rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
    }
    b.write_to(&temp);
    temp
}

#[test]
fn twocbh_variations_are_not_searched() {
    // 1.e4 e5 2.Nf3 (2.Bc4): Bc4 stands in the variation only.
    let mut board = Board::startpos();
    let mut words = twocbh::words(&mut board, "e2e4 e7e5");
    let mut after = board;
    words.extend(twocbh::words(&mut board, "g1f3"));
    words.extend([0xfffd, 0xffff]);
    words.extend(twocbh::words(&mut after, "f1c4"));
    words.push(0xffff);
    let temp = twocbh_words_db("query_position_twocbh_variation", &[words]);
    let db = Database::open(temp.base()).expect("open");
    assert_eq!(ids(&db, &position(|p| p.look_for = board_of("Nf3"))), [1]);
    assert_eq!(ids(&db, &position(|p| p.look_for = board_of("Bc4"))), [] as [u32; 0]);
    assert_eq!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Bc4");
                p.include_variations = true;
            })
        ),
        [1]
    );
}

#[test]
fn the_search_stops_at_last_before_a_corrupt_move() {
    use cbvault_chess::movetable::{Color as MColor, Piece as MPiece};
    // 1.e4 e5 2.Nf3 Nc6 3.Bc4, then a word that is not a legal move for Black.
    let mut board = Board::startpos();
    let mut words = twocbh::words(&mut board, "e2e4 e7e5 g1f3 b8c6 f1c4");
    words.push(twocbh::quiet(MColor::Black, MPiece::Queen, "d8", "d1"));
    let temp = twocbh_words_db("query_position_corrupt_after_last", &[words]);
    let db = Database::open(temp.base()).expect("open");
    let q = position(|p| {
        p.look_for = board_of("Nc3");
        p.last = 2;
    });
    let found = search(&db, &q, 1).expect("a search");
    assert!(found.ids.is_empty());

    let q = position(|p| p.look_for = board_of("Nc3"));
    assert!(matches!(search(&db, &q, 1), Err(NativeQueryError::Database(_))));
}

#[test]
fn boundaries_mirrors_and_conflicts() {
    let temp = twocbh_db("query_position_boundaries");
    let db = Database::open(temp.base()).expect("open");
    // Both mirrors add the reflection through the centre: a white queen on a5
    // becomes the black queen on h4 of game 2, which neither mirror alone finds.
    let qa5 = |h, v| {
        position(|p| {
            p.look_for = board_of("Qa5");
            (p.mirror_vertical, p.mirror_horizontal) = (h, v);
        })
    };
    assert_eq!(ids(&db, &qa5(true, false)), [] as [u32; 0]);
    assert_eq!(ids(&db, &qa5(false, true)), [] as [u32; 0]);
    assert_eq!(ids(&db, &qa5(true, true)), [2]);
    // Length up to Last: in game 3, Bc4 stands after 3.Bc4, 3...Bc5 and 4.d3.
    let span = |last| {
        position(|p| {
            p.look_for = board_of("Bc4");
            p.length = 3;
            p.last = last;
        })
    };
    assert_eq!(ids(&db, &span(3)), [] as [u32; 0], "Last 3 counts only 3.Bc4 and 3...Bc5 (2 plies)");
    assert_eq!(ids(&db, &span(4)), [3], "Last 4 counts 3.Bc4, 3...Bc5 and 4.d3 (3 plies)");
    // The same man on one square in "Look for" and "Exclude" never matches;
    // other men on that square in "Exclude" do not get in the way.
    let conflict = |exclude: &str| {
        position(|p| {
            p.look_for = board_of("Bc4");
            p.exclude = board_of(exclude);
        })
    };
    assert_eq!(ids(&db, &conflict("Bc4")), [] as [u32; 0]);
    assert_eq!(ids(&db, &conflict("bc4 Nc4")), [1, 3]);
}

#[test]
fn a_set_up_start_counts_with_its_own_move_number() {
    use gigachess::{Color, Role};
    // Black to move on move 10: 10...Kd8 11.e4 Ke8.
    let board = gigachess::fen::parse_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 10").expect("a FEN");
    let pieces = [("e8", Role::King, Color::Black), ("e2", Role::Pawn, Color::White), ("e1", Role::King, Color::White)];
    let mut setup = classic::start_position(&pieces, true, 0, 0);
    setup[3] = 10;
    let toks = [Tok::Mv("e8d8"), Tok::Mv("e2e4"), Tok::Mv("d8e8"), Tok::End];
    let record = classic::move_record(0x40 | 4, Some(&setup), None, &classic::encode(&board, &toks, 4, false));
    let mut b = Builder::new();
    b.game(&record);
    let temp = b.write("query_position_setup");
    let db = Database::open(temp.base()).expect("open");
    let window = |men: &str, first, last| {
        position(|p| {
            p.look_for = board_of(men);
            (p.first, p.last) = (first, last);
        })
    };
    assert_eq!(ids(&db, &window("Pe2 ke8", 10, 10)), [1], "the start position is move 10's");
    assert_eq!(ids(&db, &window("Pe2", 1, 9)), [] as [u32; 0]);
    assert_eq!(ids(&db, &window("Pe4 kd8", 11, 11)), [1]);
    assert_eq!(ids(&db, &window("Pe4", 1, 9)), [] as [u32; 0], "the game starts after the window");
}

/// The fragment, tested square by square: the reference the bitboards must equal.
fn reference_holds(q: &FixturePosition, board: &Board) -> bool {
    use cbvault::query::Man;
    [(false, false), (true, false), (false, true), (true, true)].iter().any(|&(h, v)| {
        if (h && !q.mirror_vertical) || (v && !q.mirror_horizontal) {
            return false;
        }
        let on = |sq: u8, man: Man| {
            let sq = if h { sq ^ 7 } else { sq };
            let (sq, man) = if v {
                let swapped = match man {
                    Man::Piece(c, r) => Man::Piece(c.other(), r),
                    Man::Any(c) => Man::Any(c.other()),
                };
                (sq ^ 56, swapped)
            } else {
                (sq, man)
            };
            match (board.piece_at(gigachess::Square::new(sq)), man) {
                (Some(p), Man::Piece(c, r)) => p.color == c && p.role == r,
                (Some(p), Man::Any(c)) => p.color == c,
                (None, _) => false,
            }
        };
        q.look_for.men.iter().all(|&(s, m)| on(s, m))
            && (q.or.men.is_empty() || q.or.men.iter().any(|&(s, m)| on(s, m)))
            && !q.exclude.men.iter().any(|&(s, m)| on(s, m))
    })
}

/// The games of [`LINES`] matching `q`, by replaying each with gigachess.
fn reference(q: &FixturePosition) -> Vec<u32> {
    let mut out = Vec::new();
    for (i, line) in LINES.iter().enumerate() {
        let mut board = Board::startpos();
        let mut positions = vec![(board, board.fullmove_number(), false)];
        for uci in line.split_whitespace() {
            let number = board.fullmove_number();
            let mv = board.legal_moves().into_iter().find(|m| m.to_string() == uci).expect("a legal move");
            board.play(mv).expect("legal");
            positions.push((board, number, board.turn() == gigachess::Color::Black));
        }
        // Canonical bounded inclusive window First..=Last.
        let (mut run, mut hit) = (0, false);
        for (b, n, _) in positions {
            let n = u32::from(n);
            if n < u32::from(q.first) {
                run = 0;
                continue;
            }
            if n > u32::from(q.last) {
                break;
            }
            run = if reference_holds(q, &b) { run + 1 } else { 0 };
            hit |= run >= q.length;
        }
        if hit {
            out.push(i as u32 + 1);
        }
    }
    out
}

#[test]
fn bitboards_equal_an_exhaustive_square_by_square_reference() {
    use cbvault::query::{Fragment, Man};
    use gigachess::{Color, Role};
    let temp = twocbh_db("query_position_reference");
    let db = Database::open(temp.base()).expect("open");
    let run = |q: &FixturePosition| {
        let query = FixtureCriteria { position: Some(q.clone()), ..FixtureCriteria::default() };
        assert_eq!(search(&db, &query, 1).expect("a search").ids, reference(q), "{q:?}");
    };
    let roles = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King];
    let mut men = Vec::new();
    for c in [Color::White, Color::Black] {
        men.push(Man::Any(c));
        men.extend(roles.iter().map(|&r| Man::Piece(c, r)));
    }
    // Every man on every square, alone.
    for &man in &men {
        for sq in 0..64u8 {
            run(&FixturePosition { look_for: Fragment { men: vec![(sq, man)] }, ..FixturePosition::default() });
        }
    }
    // Pseudo-random combinations of the three boards, mirrors and windows.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut combined = 0;
    while combined < 2000 {
        let counts = (next(3), next(3), next(3));
        let mut fragment = |count: u64| Fragment {
            men: (0..count).map(|_| (next(64) as u8, men[next(men.len() as u64) as usize])).collect(),
        };
        let (look_for, or, exclude) = (fragment(counts.0), fragment(counts.1), fragment(counts.2));
        let twice = look_for.men.iter().enumerate().any(|(i, a)| look_for.men[..i].iter().any(|b| a.0 == b.0));
        if twice || (look_for.is_empty() && or.is_empty() && exclude.is_empty()) {
            continue;
        }
        let first = 1 + next(3) as u16;
        run(&FixturePosition {
            look_for,
            or,
            exclude,
            mirror_vertical: next(2) == 1,
            mirror_horizontal: next(2) == 1,
            first,
            last: first + next(4) as u16,
            length: 1 + next(3) as u16,
            numbering: if next(2) == 0 { MoveNumbering::Fen } else { MoveNumbering::Relative },
            include_variations: false,
            sacrifice: false,
        });
        combined += 1;
    }
}

#[test]
fn start_position_match_does_not_decode_corrupt_first_move() {
    use cbvault_chess::movetable::{Color as MColor, Piece as MPiece};
    // The queen cannot move through the d2 pawn.
    let bad = twocbh::quiet(MColor::White, MPiece::Queen, "d1", "d8");
    let temp = twocbh_words_db("query_position_bad_first", &[vec![bad, 0xffff]]);
    let db = Database::open(temp.base()).expect("open");
    let q = position(|p| p.look_for = board_of("Pe2"));
    let found = search(&db, &q, 1).expect("search");
    assert_eq!(found.ids, [1]);

    let q = position(|p| p.look_for = board_of("Pe4"));
    assert!(matches!(search(&db, &q, 1), Err(NativeQueryError::Database(_))));
    let mut q = position(|p| p.look_for = board_of("Pe2"));
    q.endings = FixtureEndings { mate: true, ..FixtureEndings::default() };
    assert!(matches!(search(&db, &q, 1), Err(NativeQueryError::Database(_))));
}

#[test]
fn strict_window_and_execution_paths_agree() {
    use cbvault::bridge::SearchContext;
    let temp = twocbh_db("query_position_strict");
    let db = Database::open(temp.base()).expect("open");
    let q = position(|p| {
        p.look_for = board_of("Bc4");
        p.first = 1;
        p.last = 2;
    });
    assert!(ids(&db, &q).is_empty());
    let q = position(|p| {
        p.look_for = board_of("Bc4");
        p.first = 3;
        p.last = 3;
        p.length = 2;
    });
    assert_eq!(ids(&db, &q), [3]);
    let q = position(|p| {
        p.look_for = board_of("Pe2");
        p.first = 2;
        p.last = 2;
    });
    assert_eq!(ids(&db, &q), [2]);
    let q = position(|p| p.look_for = board_of("Bc4"));
    let expected = ids(&db, &q);
    let context = SearchContext::new(2).expect("context");
    let got = run(&db, &q, &context, 1, db.records(), None, q::Cancellation::default()).unwrap();
    assert_eq!(got.ids, expected);
    let session = NativeQuerySession::new(&db).unwrap();
    let typed = q.compile().unwrap();
    let (ids, d) =
        session.search_range(&typed, &context, 1, db.records(), Some(1), q::Cancellation::default()).unwrap();
    assert_eq!(ids, [cbvault::query::GameId(1)]);
    assert_eq!(d.matches, 2);
}

/// Exercise actual replay occupancy changes, not just static FEN predicates.
#[test]
fn special_moves_update_the_fragment_in_both_generations() {
    let mut lines = vec![
        "e2e4 a7a6 e4e5 d7d5 e5d6".to_owned(), // en passant
        "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1 f8c5 d2d3 e8g8".to_owned(),
        "e2e4 -- g1f3 --".to_owned(),
    ];
    // Both sides promote by capturing the original rook. Cover every role.
    for role in ['q', 'r', 'b', 'n'] {
        lines.push(format!("a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2 b7a8{role} g2h1{role}"));
    }
    let mut classic = Builder::new();
    let mut native = twocbh::Builder::new();
    let native_temp = cbvault_fixtures::TempDb::create("query_special_native");
    native.player("White", "Test");
    native.player("Black", "Test");
    native.tournament_with_type("Test", "ISR", 0, 0);
    for line in &lines {
        let mut toks: Vec<_> =
            line.split_whitespace().map(|m| Tok::Mv(if m == "e1g1" || m == "e8g8" { "O-O" } else { m })).collect();
        toks.push(Tok::End);
        let stream = classic::encode(&Board::startpos(), &toks, 0, false);
        classic.game(&classic::move_record(0, None, None, &stream));
        let words = twocbh::words(&mut Board::startpos(), line);
        let offset = native.moves(1, &words);
        let record = native.game(offset);
        twocbh::set_entities(record, 0, 1, 0);
        record[0x30..0x40].copy_from_slice(&[0xff; 16]);
    }
    let classic_temp = classic.write("query_special_classic");
    native.write_to(&native_temp);
    for temp in [&classic_temp, &native_temp] {
        let db = Database::open(temp.base()).expect("open");
        let cases = [
            ("Pd6", "Xd5 xd5", 1, vec![1]),
            ("Kg1 Rf1 kg8 rf8", "", 1, vec![2]),
            ("Pe4 Nf3 pe7", "", 2, vec![3]),
            ("Qa8 qh1", "", 1, vec![4]),
            ("Ra8 rh1", "", 1, vec![5]),
            ("Ba8 bh1", "", 1, vec![6]),
            ("Na8 nh1", "", 1, vec![7]),
        ];
        for (look, exclude, length, expected) in cases {
            let q = position(|p| {
                p.look_for = board_of(look);
                if !exclude.is_empty() {
                    p.exclude = board_of(exclude);
                }
                p.length = length;
            });
            let found = search(&db, &q, 1).expect("search");

            assert_eq!(found.ids, expected, "{look}");
            assert_eq!(ids(&db, &q), expected, "{look}");
        }
    }
}

#[test]
fn corrupt_alternative_is_not_needed_for_position_and_ending() {
    use cbvault_chess::movetable::{Color as MColor, Piece as MPiece};
    let mut words = twocbh::words(&mut Board::startpos(), "f2f3 e7e5 g2g4 d8h4");
    words.extend([0xfffd, 0xffff]);
    words.push(twocbh::quiet(MColor::Black, MPiece::Queen, "d8", "d1"));
    words.push(0xffff);
    let temp = twocbh_words_db("query_bad_alternative", &[words]);
    let db = Database::open(temp.base()).expect("open");
    let mut q = position(|p| p.look_for = board_of("Pe2"));
    q.endings = FixtureEndings { mate: true, ..FixtureEndings::default() };
    let found = search(&db, &q, 1).expect("search");
    assert_eq!(found.ids, [1]);
}

#[test]
fn chess960_start_is_not_the_standard_board() {
    let temp = cbvault_fixtures::TempDb::create("query_chess960_start");
    let mut b = twocbh::Builder::new();
    b.player("White", "Test");
    b.player("Black", "Test");
    b.tournament_with_type("Test", "ISR", 0, 0);
    let mut board = cbvault_chess::start::start_board(&cbvault_chess::start::Start::Chess960(0)).unwrap();
    let mut words = vec![0xfffb, 0, 0xfffc];
    words.extend(twocbh::words_960(&mut board, 0, "d2d4"));
    words.push(0xffff);
    let offset = b.moves(2, &words);
    let record = b.game(offset);
    twocbh::set_entities(record, 0, 1, 0);
    record[0x30..0x40].copy_from_slice(&[0xff; 16]);
    b.write_to(&temp);
    let db = Database::open(temp.base()).expect("open");
    // Scharnagl index 0 is BBQNNRKR, not BBNNRKRQ.
    assert_eq!(ids(&db, &position(|p| p.look_for = board_of("Kg1 Ba1 Qc1"))), [1]);
    assert_eq!(ids(&db, &position(|p| p.look_for = board_of("Kg1 Pd4"))), [1]);
    assert!(ids(&db, &position(|p| p.look_for = board_of("Ke1"))).is_empty());
}

#[test]
fn white_null_move_does_not_advance_fullmove_number() {
    // 1. e4 e5 2. -- Nf6 (Black's knight reaches f6 on move 2, ply 4).
    // Without tracking fullmove independently of gigachess::Board::make_null_move,
    // the White null move would advance fullmove_number to 3 instead of 2.
    let classic_toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Mv("--"), Tok::Mv("g8f6"), Tok::End];
    let mut classic = Builder::new();
    let stream = classic::encode(&Board::startpos(), &classic_toks, 0, false);
    classic.game(&classic::move_record(0, None, None, &stream));
    let classic_temp = classic.write("query_white_null_classic");

    let native_temp = cbvault_fixtures::TempDb::create("query_white_null_native");
    let mut native = twocbh::Builder::new();
    native.player("White", "Test");
    native.player("Black", "Test");
    native.tournament_with_type("Test", "ISR", 0, 0);
    let words = twocbh::words(&mut Board::startpos(), "e2e4 e7e5 -- g8f6");
    let offset = native.moves(1, &words);
    let record = native.game(offset);
    twocbh::set_entities(record, 0, 1, 0);
    record[0x30..0x40].copy_from_slice(&[0xff; 16]);
    native.write_to(&native_temp);

    for temp in [&classic_temp, &native_temp] {
        let db = Database::open(temp.base()).expect("open");
        // 2... Nf6 is move 2 Black: matches 2..=2, misses 3..=3 and 1..=1.
        let hit = position(|p| {
            p.look_for = board_of("nf6");
            p.first = 2;
            p.last = 2;
        });
        assert_eq!(ids(&db, &hit), [1]);
        let miss_after = position(|p| {
            p.look_for = board_of("nf6");
            p.first = 3;
            p.last = 3;
        });
        assert!(ids(&db, &miss_after).is_empty());
        let miss_before = position(|p| {
            p.look_for = board_of("nf6");
            p.first = 1;
            p.last = 1;
        });
        assert!(ids(&db, &miss_before).is_empty());
    }
}

#[test]
fn relative_move_numbering_preserves_black_to_move_turns() {
    use gigachess::{Color, Role};
    // Black to move on move 10: 10...Kd8 11.e4 Ke8.
    // Under Relative: start=1, 1...Kd8=1, 2.e4=2, 2...Ke8=2.
    let board = gigachess::fen::parse_fen("4k3/8/8/8/8/8/4P3/4K3 b - - 0 10").expect("a FEN");
    let pieces = [("e8", Role::King, Color::Black), ("e2", Role::Pawn, Color::White), ("e1", Role::King, Color::White)];
    let mut setup = classic::start_position(&pieces, true, 0, 0);
    setup[3] = 10;
    let toks = [Tok::Mv("e8d8"), Tok::Mv("e2e4"), Tok::Mv("d8e8"), Tok::End];
    let record = classic::move_record(0x40 | 4, Some(&setup), None, &classic::encode(&board, &toks, 4, false));
    let mut b = Builder::new();
    b.game(&record);
    let temp = b.write("query_position_relative_btm");
    let db = Database::open(temp.base()).expect("open");

    // Relative: start and 1...Kd8 are move 1; 2.e4 is move 2.
    assert_eq!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Pe2 kd8");
                p.first = 1;
                p.last = 1;
                p.numbering = MoveNumbering::Relative;
            })
        ),
        [1]
    );
    assert!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Pe4");
                p.first = 1;
                p.last = 1;
                p.numbering = MoveNumbering::Relative;
            })
        )
        .is_empty(),
        "2.e4 is move 2 in relative numbering (Black-to-move 1...Kd8 completed move 1)"
    );
    assert_eq!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Pe4 kd8");
                p.first = 2;
                p.last = 2;
                p.numbering = MoveNumbering::Relative;
            })
        ),
        [1]
    );
}

#[test]
fn variation_persistence_is_branch_local_and_restores_move_numbers() {
    // 1. e4 e5 2. Nf3 (2. Bc4 Nf6) Nc6 3. d3
    // In variation: 2. Bc4 (move 2, run=1), 2...Nf6 (move 2, run=2).
    // Branch-local check: persistence from mainline 2. Nf3 does NOT leak into 2. Bc4,
    // and move numbers restore to 2 when entering the variation after mainline reaches move 3.
    let mut board = Board::startpos();
    let mut words = twocbh::words(&mut board, "e2e4 e7e5");
    let mut var_board = board;
    words.extend(twocbh::words(&mut board, "g1f3"));
    words.push(0xfffd); // branch before 2.Nf3
    words.extend(twocbh::words(&mut board, "b8c6 d2d3"));
    words.push(0xffff); // end mainline
    words.extend(twocbh::words(&mut var_board, "f1c4 g8f6"));
    words.push(0xffff); // end variation
    let temp = twocbh_words_db("query_position_var_branch_local", &[words]);
    let db = Database::open(temp.base()).expect("open");

    // Move 2 only, Length 2 for Bc4: matches inside variation (2.Bc4, 2...Nf6),
    // proving move number restored from 3 back to 2 on resume().
    assert_eq!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Bc4");
                p.first = 2;
                p.last = 2;
                p.length = 2;
                p.include_variations = true;
            })
        ),
        [1]
    );
    // Mainline-only misses it.
    assert!(
        ids(
            &db,
            &position(|p| {
                p.look_for = board_of("Bc4");
                p.first = 2;
                p.last = 2;
                p.length = 2;
            })
        )
        .is_empty()
    );
    // Persistence must NOT span unrelated sibling branches:
    // "Or: Nf3 or Bc4" with Length=2 in 2..=2:
    // Mainline has 2.Nf3 (hit), 2...Nc6 (Nf3 still there -> hit! Wait, test with a piece that moves away).
    // Use Or: Pd3 (only mainline move 3) or Bc4 (only variation move 2), Length=2, First=2, Last=3:
    // Mainline has 3.d3 (1 ply); variation has 2.Bc4, 2...Nf6 (2 plies). Test Length=3:
    // Neither branch has 3 consecutive plies, even though mainline(1) + variation(2) = 3!
    assert!(
        ids(
            &db,
            &position(|p| {
                p.or = board_of("Pd3 Bc4");
                p.first = 2;
                p.last = 3;
                p.length = 3;
                p.include_variations = true;
            })
        )
        .is_empty(),
        "persistence must not bridge mainline 3.d3 and variation 2.Bc4"
    );
}

#[test]
fn record_scope_controls_game_and_analysis_eligibility() {
    use cbvault::bridge::Range;
    let temp = cbvault_fixtures::TempDb::create("query_record_scope");
    let mut b = twocbh::Builder::new();
    b.player("Morphy", "Paul");
    b.player("Anderssen", "Adolf");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    // Record 1: Live Game (Elo 2600/2500)
    let m1 = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let r1 = b.game(m1);
    twocbh::set_entities(r1, 0, 1, 0);
    r1[0x30..0x40].copy_from_slice(&[0xff; 16]);
    r1[0x60..0x62].copy_from_slice(&2600u16.to_le_bytes());
    r1[0x70..0x72].copy_from_slice(&2500u16.to_le_bytes());
    // Record 2: Analysis record (kind byte b[2] = 2, no Elo = 0)
    let m2 = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let r2 = b.game(m2);
    r2[0x02] = 2; // RecordKind::Analysis in 2CBH
    r2[0x30..0x40].copy_from_slice(&[0xff; 16]);
    // Record 3: Deleted Game (flag bit 0x80 on b[0])
    let m3 = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let r3 = b.game(m3);
    r3[0x00] |= 0x80;
    r3[0x30..0x40].copy_from_slice(&[0xff; 16]);
    // Record 4: Guiding Text (kind byte b[2] = 3)
    let m4 = b.moves(1, &twocbh::words(&mut Board::startpos(), ""));
    let r4 = b.game(m4);
    r4[0x02] = 3;
    r4[0x30..0x40].copy_from_slice(&[0xff; 16]);
    b.write_to(&temp);

    let db = Database::open(temp.base()).expect("open");
    // Default (Games): only record 1.
    let mut q = position(|p| p.look_for = board_of("Pe4"));
    assert_eq!(ids(&db, &q), [1]);
    // Analysis only: only record 2.
    q.record_scope = Eligibility::Analysis;
    assert_eq!(ids(&db, &q), [2]);
    // GamesAndAnalysis: records 1 and 2 (deleted 3 and guiding text 4 excluded).
    q.record_scope = Eligibility::GamesAndAnalysis;
    assert_eq!(ids(&db, &q), [1, 2]);
    // Missing metadata on Analysis record must NOT satisfy an Elo filter.
    q.elo = Some(FixtureElo { range: Range::at_least(2000), mode: FixtureEloMode::One });
    assert_eq!(ids(&db, &q), [1]);
    // Combining text_records with non-default record_scope is rejected.
    let bad = FixtureCriteria { text_records: true, record_scope: Eligibility::GamesAndAnalysis, ..Default::default() };
    assert!(matches!(search(&db, &bad, 1), Err(NativeQueryError::Contract(q::QueryError::Invalid(_)))));
}

/// Encodes a custom 2CBH setup section (`0xfffb ... 0xfffc`) for synthetic tests.
fn twocbh_setup_words(
    move_number: u16,
    black_to_move: bool,
    pieces: &[(&str, gigachess::Role, gigachess::Color)],
) -> Vec<u16> {
    use cbvault_chess::movetable::{Color as MColor, Piece as MPiece, encode_piece_word};
    let mut out = vec![0xfffb, move_number, u16::from(black_to_move), 0];
    for &(sq_name, role, color) in pieces {
        let b = sq_name.as_bytes();
        let sq = (b[1] - b'1') * 8 + (b[0] - b'a');
        let mc = if color == gigachess::Color::White { MColor::White } else { MColor::Black };
        let mp = match role {
            gigachess::Role::King => MPiece::King,
            gigachess::Role::Queen => MPiece::Queen,
            gigachess::Role::Rook => MPiece::Rook,
            gigachess::Role::Bishop => MPiece::Bishop,
            gigachess::Role::Knight => MPiece::Knight,
            gigachess::Role::Pawn => MPiece::Pawn,
        };
        let word = encode_piece_word(mc, mp, sq).expect("valid 2CBH piece word");
        out.push(word);
    }
    out.push(0xfffc);
    out
}

#[test]
fn custom_fen_null_moves_boundaries_and_mirror_switch_agree_across_generations() {
    use gigachess::{Color, Role};
    let fen_btm10 = "4k3/8/8/8/8/8/4P3/4K3 b - - 0 10";
    let fen_wtm10 = "4k3/8/8/8/8/8/4P3/4K3 w - - 0 10";
    let fen_mirror = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";
    let p_ep = [("e8", Role::King, Color::Black), ("e2", Role::Pawn, Color::White), ("e1", Role::King, Color::White)];
    let p_kk = [("e8", Role::King, Color::Black), ("e1", Role::King, Color::White)];

    // Classic CBH database
    let mut cb = Builder::new();
    // 1: Black-to-move move 10: 10...Kd8 11.e4 Ke8
    let mut s1 = classic::start_position(&p_ep, true, 0, 0);
    s1[3] = 10;
    let b1 = gigachess::fen::parse_fen(fen_btm10).unwrap();
    let t1 = [Tok::Mv("e8d8"), Tok::Mv("e2e4"), Tok::Mv("d8e8"), Tok::End];
    cb.game(&classic::move_record(0x40 | 4, Some(&s1), None, &classic::encode(&b1, &t1, 4, false)));
    // 2: White-to-move move 10 with White & Black null moves: 10.-- Kd8 11.e4 --
    let mut s2 = classic::start_position(&p_ep, false, 0, 0);
    s2[3] = 10;
    let b2 = gigachess::fen::parse_fen(fen_wtm10).unwrap();
    let t2 = [Tok::Mv("--"), Tok::Mv("e8d8"), Tok::Mv("e2e4"), Tok::Mv("--"), Tok::End];
    cb.game(&classic::move_record(0x40 | 4, Some(&s2), None, &classic::encode(&b2, &t2, 4, false)));
    // 3: Mixed mirror-orientation persistence: Ke1 -> Kd1 (vertical mirror Length=2)
    let mut s3 = classic::start_position(&p_kk, false, 0, 0);
    s3[3] = 1;
    let b3 = gigachess::fen::parse_fen(fen_mirror).unwrap();
    let t3 = [Tok::Mv("e1d1"), Tok::End];
    cb.game(&classic::move_record(0x40 | 4, Some(&s3), None, &classic::encode(&b3, &t3, 4, false)));
    // 4: Final position after White's move 2: 1.e4 e5 2.Nf3
    let t4 = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Mv("g1f3"), Tok::End];
    cb.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &t4, 0, false)));
    // 5: Final position after Black's move 2: 1.e4 e5 2.Nf3 Nc6
    let t5 = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Mv("g1f3"), Tok::Mv("b8c6"), Tok::End];
    cb.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &t5, 0, false)));
    let classic_temp = cb.write("query_cross_gen_edge_classic");

    // Equivalent 2CBH database
    let native_temp = cbvault_fixtures::TempDb::create("query_cross_gen_edge_native");
    let mut nb = twocbh::Builder::new();
    nb.player("White", "Test");
    nb.player("Black", "Test");
    nb.tournament_with_type("Test", "ISR", 0, 0);
    let mut add_2cbh = |words: Vec<u16>| {
        let off = nb.moves(1, &words);
        let rec = nb.game(off);
        twocbh::set_entities(rec, 0, 1, 0);
        rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
    };
    let mut w1 = twocbh_setup_words(10, true, &p_ep);
    w1.extend(twocbh::words(&mut gigachess::fen::parse_fen(fen_btm10).unwrap(), "e8d8 e2e4 d8e8"));
    w1.push(0xffff);
    add_2cbh(w1);
    let mut w2 = twocbh_setup_words(10, false, &p_ep);
    w2.extend(twocbh::words(&mut gigachess::fen::parse_fen(fen_wtm10).unwrap(), "-- e8d8 e2e4 --"));
    w2.push(0xffff);
    add_2cbh(w2);
    let mut w3 = twocbh_setup_words(1, false, &p_kk);
    w3.extend(twocbh::words(&mut gigachess::fen::parse_fen(fen_mirror).unwrap(), "e1d1"));
    w3.push(0xffff);
    add_2cbh(w3);
    add_2cbh(twocbh::words(&mut Board::startpos(), "e2e4 e7e5 g1f3"));
    add_2cbh(twocbh::words(&mut Board::startpos(), "e2e4 e7e5 g1f3 b8c6"));
    nb.write_to(&native_temp);

    let db_cbh = Database::open(classic_temp.base()).expect("open cbh");
    let db_2cbh = Database::open(native_temp.base()).expect("open 2cbh");

    // Independent expected numbering for custom starts and null moves,
    // including the White null at move 10 and Black null at move 11.
    for db in [&db_cbh, &db_2cbh] {
        let session = NativeQuerySession::new(db).unwrap();
        for (id, numbering, expected) in [
            (1, MoveNumbering::Fen, vec![10, 11, 11]),
            (2, MoveNumbering::Fen, vec![10, 10, 11, 11]),
            (1, MoveNumbering::Relative, vec![1, 2, 2]),
            (2, MoveNumbering::Relative, vec![1, 1, 2, 2]),
        ] {
            let mut demand = chessdb::events::EventDemand::default();
            demand.action = true;
            let mut observed = Vec::new();
            let mut nulls = 0;
            session
                .visit_move_events(
                    chessdb::GameId(id),
                    q::VariationScope::AllVariations,
                    numbering,
                    demand,
                    q::Cancellation::default(),
                    |event| {
                        event.validate(demand).unwrap();
                        let mv = gigachess::Move::from_word(event.endpoint.next.unwrap());
                        nulls += u32::from(mv.is_null());
                        observed.push(event.move_number);
                        Ok::<_, std::convert::Infallible>(())
                    },
                )
                .unwrap();
            assert_eq!(observed, expected);
            assert_eq!(nulls, if id == 2 { 2 } else { 0 });
        }
    }
    let queries: Vec<(&str, FixtureCriteria, Vec<u32>)> = vec![
        // Black-to-move FEN numbering: 10...Kd8 is move 10, 11.e4 is move 11.
        (
            "fen_btm_m10",
            position(|p| {
                p.look_for = board_of("Pe2 kd8");
                (p.first, p.last) = (10, 10);
            }),
            vec![1, 2],
        ),
        (
            "fen_btm_m11",
            position(|p| {
                p.look_for = board_of("Pe4 kd8");
                (p.first, p.last) = (11, 11);
            }),
            vec![1, 2],
        ),
        // White + Black null moves on custom FEN move 10 do NOT drift move 11 to 12.
        (
            "fen_null_no_drift",
            position(|p| {
                p.look_for = board_of("Pe4 kd8");
                (p.first, p.last) = (12, 12);
            }),
            vec![],
        ),
        // Relative numbering: start & move 1 = 1, next move = 2 (preserving Black-to-move turn!).
        (
            "rel_m1",
            position(|p| {
                p.look_for = board_of("Pe2 kd8");
                (p.first, p.last) = (1, 1);
                p.numbering = MoveNumbering::Relative;
            }),
            vec![1, 2],
        ),
        (
            "rel_m2",
            position(|p| {
                p.look_for = board_of("Pe4 kd8");
                (p.first, p.last) = (2, 2);
                p.numbering = MoveNumbering::Relative;
            }),
            vec![1, 2],
        ),
        // Mixed mirror-orientation persistence: Ke1 -> Kd1 satisfies Ke1 + vertical mirror Length=2.
        (
            "mirror_switch",
            position(|p| {
                p.look_for = board_of("Ke1");
                p.mirror_vertical = true;
                p.length = 2;
                p.last = 2;
            }),
            vec![3, 4, 5],
        ),
        // First respected & Last not silently extended: Nf3 arrives move 2, NOT move 1.
        (
            "last1_not_extended",
            position(|p| {
                p.look_for = board_of("Pe4 pe5 Nf3");
                p.last = 1;
            }),
            vec![],
        ),
        (
            "first2_last2_final_white",
            position(|p| {
                p.look_for = board_of("Pe4 pe5 Nf3");
                (p.first, p.last) = (2, 2);
            }),
            vec![4, 5],
        ),
        (
            "first2_last2_final_black",
            position(|p| {
                p.look_for = board_of("Pe4 pe5 Nf3 nc6");
                (p.first, p.last) = (2, 2);
            }),
            vec![5],
        ),
        (
            "first3_excludes_m2",
            position(|p| {
                p.look_for = board_of("Nf3");
                (p.first, p.last) = (3, 10);
            }),
            vec![],
        ),
    ];
    for (label, q, expected) in queries {
        let cbh_ids = ids(&db_cbh, &q);
        let twocbh_ids = ids(&db_2cbh, &q);
        assert_eq!(cbh_ids, expected, "CBH mismatch for {label}");
        assert_eq!(twocbh_ids, expected, "2CBH mismatch for {label}");
        assert_eq!(cbh_ids, twocbh_ids, "cross-generation mismatch for {label}");
    }
}

#[test]
fn nested_and_sibling_variation_persistence_in_both_generations() {
    // 1. e4 e5 2. Nf3 (2. Bc4 Nf6 (2... Bc5 3. d3)) Nc6 3. d3
    let classic_toks = [
        Tok::Mv("e2e4"),
        Tok::Mv("e7e5"),
        Tok::Var,
        Tok::Mv("g1f3"),
        Tok::Mv("b8c6"),
        Tok::Mv("d2d3"),
        Tok::End,
        Tok::Mv("f1c4"),
        Tok::Var,
        Tok::Mv("g8f6"),
        Tok::End,
        Tok::Mv("f8c5"),
        Tok::Mv("d2d3"),
        Tok::End,
    ];
    let mut cb = Builder::new();
    cb.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &classic_toks, 0, false)));
    let classic_temp = cb.write("query_nested_var_classic");

    let mut b_main = Board::startpos();
    let mut words = twocbh::words(&mut b_main, "e2e4 e7e5");
    let mut b_var1 = b_main;
    words.extend(twocbh::words(&mut b_main, "g1f3"));
    words.push(0xfffd); // branch before 2.Nf3
    words.extend(twocbh::words(&mut b_main, "b8c6 d2d3"));
    words.push(0xffff); // end mainline
    words.extend(twocbh::words(&mut b_var1, "f1c4"));
    let mut b_var2 = b_var1;
    words.extend(twocbh::words(&mut b_var1, "g8f6"));
    words.push(0xfffd); // branch before 2...Nf6
    words.push(0xffff); // end 2...Nf6
    words.extend(twocbh::words(&mut b_var2, "f8c5 d2d3"));
    words.push(0xffff); // end nested 2...Bc5 3.d3
    let native_temp = twocbh_words_db("query_nested_var_native", &[words]);

    let db_cbh = Database::open(classic_temp.base()).expect("open cbh");
    let db_2cbh = Database::open(native_temp.base()).expect("open 2cbh");

    let checks: Vec<(&str, FixtureCriteria, Vec<u32>)> = vec![
        // Nested variation Bc4 + bc5 + Pd3 on move 3: only with include_variations.
        (
            "nested_off",
            position(|p| {
                p.look_for = board_of("Bc4 bc5 Pd3");
            }),
            vec![],
        ),
        (
            "nested_on",
            position(|p| {
                p.look_for = board_of("Bc4 bc5 Pd3");
                (p.first, p.last) = (3, 3);
                p.include_variations = true;
            }),
            vec![1],
        ),
        // Persistence carries from 2.Bc4 into nested 2...Bc5 -> 3.d3 (3 consecutive plies).
        (
            "nested_persist_3",
            position(|p| {
                p.look_for = board_of("Bc4");
                (p.first, p.last, p.length) = (2, 3, 3);
                p.include_variations = true;
            }),
            vec![1],
        ),
        // Persistence must NOT bridge sibling branches 2...Nf6 (1 ply) and 2...Bc5 (1 ply on move 2).
        (
            "sibling_no_bridge",
            position(|p| {
                p.or = board_of("nf6 bc5");
                (p.first, p.last, p.length) = (2, 2, 2);
                p.include_variations = true;
            }),
            vec![],
        ),
    ];
    // Canonical branch-local endpoints, not merely matching record IDs.
    for db in [&db_cbh, &db_2cbh] {
        use chessdb::GameId;
        let mut scratch = cbvault::bridge::GameBuf::default();
        let header = db.header_ref(1).unwrap();
        assert_eq!(header.id(), 1);
        let record = db.borrowed_game(GameId(1), &mut scratch).unwrap();
        let moves = record.moves.iter().map(|&w| gigachess::Move::from_word(w).to_uci_string()).collect::<Vec<_>>();
        assert_eq!(moves, ["e2e4", "e7e5", "g1f3", "b8c6", "d2d3"]);
        let mut lines = Vec::new();
        db.visit_variations(GameId(1), &mut scratch, |path, line| {
            lines.push((
                path.to_vec(),
                line.moves().map(|w| gigachess::Move::from_word(w).to_uci_string()).collect::<Vec<_>>(),
            ));
            Ok(())
        })
        .unwrap();
        lines.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            lines,
            vec![
                (vec![2, 0], vec!["f1c4".to_owned(), "g8f6".to_owned()]),
                (vec![2, 0, 1, 0], vec!["f8c5".to_owned(), "d2d3".to_owned()]),
            ]
        );

        let q = FixturePosition {
            look_for: board_of("Bc4"),
            include_variations: true,
            first: 2,
            last: 3,
            length: 1,
            ..Default::default()
        };
        use cbvault::query::{NativeQuerySession, contracts as typed};
        let session = NativeQuerySession::new(db).unwrap();
        #[derive(Debug, PartialEq, Eq)]
        struct Destination(u32);
        let mut delivered = 0;
        let err = chessdb::BorrowedVariations::visit_variations(&session, GameId(1), &mut scratch, |_, line| {
            assert!(!line.is_empty());
            delivered += 1;
            Err(Destination(91))
        });
        assert_eq!(delivered, 1);
        assert!(matches!(err, Err(chessdb::read::VisitError::Visitor(Destination(91)))));
        let err = chessdb::BorrowedVariations::visit_variations(&session, GameId(u64::MAX), &mut scratch, |_, _| {
            Ok::<_, Destination>(())
        });
        assert!(matches!(err, Err(chessdb::read::VisitError::Driver(_))));
        // New contributor-side algorithms use the existing common event
        // vocabulary with native traversal. No owned game or query-core change.
        use chessdb::events::{
            EventDemand, SequenceLimits, SequenceMode, SequenceShape, SequenceWitnessRef, StepWitnessRef,
        };
        let mut demand = EventDemand::default();
        demand.action = true;
        demand.check = true;
        demand.double_check = true;
        demand.mate = true;
        demand.stalemate = true;
        let mut observed = Vec::new();
        session
            .visit_move_events(
                GameId(1),
                typed::VariationScope::AllVariations,
                MoveNumbering::Relative,
                demand,
                typed::Cancellation::default(),
                |e| {
                    e.validate(demand).unwrap();
                    let mv = gigachess::Move::from_word(e.endpoint.next.unwrap());
                    let mut expected = *e.before;
                    expected.play(mv).unwrap();
                    assert_eq!(expected.to_fen(), e.after.to_fen());
                    assert_eq!(
                        e.action,
                        Some(chessdb::metadata::Fact::Value(
                            gigachess::move_event::MoveEvent::legal(e.before, mv).unwrap()
                        ))
                    );
                    observed.push((
                        e.endpoint.variation.to_vec(),
                        e.endpoint.ply,
                        mv.to_uci_string(),
                        e.move_number,
                        mv.word(),
                    ));
                    Ok::<_, Destination>(())
                },
            )
            .unwrap();
        assert_eq!(observed.len(), 9);
        assert!(observed.contains(&(vec![2, 0, 1, 0], 3, "f8c5".into(), 2, observed[7].4)));
        assert!(observed.contains(&(vec![2, 0, 1, 0], 4, "d2d3".into(), 3, observed[8].4)));
        // Demonstrate a contributor-defined ordered manoeuvre witness
        // crossing an ancestor prefix and a nested branch.
        let selected = [&observed[5], &observed[7]];
        assert_eq!(selected[0].2, "f1c4");
        assert_eq!(selected[1].2, "f8c5");
        let steps = selected
            .iter()
            .enumerate()
            .map(|(i, r)| {
                StepWitnessRef::new(
                    i as u16,
                    chessdb::OccurrenceRef { game: GameId(1), variation: &r.0, ply: r.1, next: Some(r.4) },
                    r.3,
                )
            })
            .collect::<Vec<_>>();
        SequenceWitnessRef::new(session.snapshot(), GameId(1), 0, &[2, 0, 1, 0], &steps)
            .validate(
                SequenceShape::new(
                    SequenceMode::OrderedSubsequence,
                    2,
                    1,
                    10,
                    8,
                    MoveNumbering::Relative,
                    typed::VariationScope::AllVariations,
                ),
                SequenceLimits::new(16, 64),
            )
            .unwrap();
        let mut count = 0;
        session
            .visit_move_events(
                GameId(1),
                typed::VariationScope::Mainline,
                MoveNumbering::Relative,
                EventDemand::default(),
                typed::Cancellation::default(),
                |e| {
                    assert!(e.endpoint.variation.is_empty());
                    assert!(e.action.is_none());
                    assert!(e.facts.check.is_none());
                    count += 1;
                    Ok::<_, Destination>(())
                },
            )
            .unwrap();
        assert_eq!(count, 5);
        let err = session.visit_move_events(
            GameId(1),
            typed::VariationScope::AllVariations,
            MoveNumbering::Relative,
            EventDemand::default(),
            typed::Cancellation::default(),
            |_| Err(Destination(92)),
        );
        assert!(matches!(err, Err(chessdb::read::VisitError::Visitor(Destination(92)))));
        // A downstream crate can define a typed operation and request/response
        // types without editing the common query API or the native planner.
        use chessdb::extension::{
            Descriptor, Effect, Extension, ExtensionOperation, QueryPredicate, SchemaId, Version,
        };
        struct EventCount;
        const EVENT_COUNT: Descriptor = Descriptor::new(
            "forceply.cbvault",
            "test-event-count",
            Version { major: 1, minor: 0, patch: 0 },
            SchemaId::new("forceply.cbvault", "event-count-request", 1),
            SchemaId::new("forceply.cbvault", "event-count-result", 1),
            Effect::ReadOnly,
        );
        impl Extension for EventCount {
            type Request = GameId;
            type Response = u32;
            const DESCRIPTOR: Descriptor = EVENT_COUNT;
        }
        struct Contributor<'a, 'db>(&'a NativeQuerySession<'db>);
        impl ExtensionOperation<EventCount> for Contributor<'_, '_> {
            type Error = NativeQueryError;
            fn advertised(&self) -> Option<Descriptor> {
                Some(EVENT_COUNT)
            }
            fn execute(&self, id: GameId) -> Result<u32, NativeQueryError> {
                let mut n = 0;
                self.0
                    .visit_move_events(
                        id,
                        typed::VariationScope::AllVariations,
                        MoveNumbering::Relative,
                        EventDemand::default(),
                        typed::Cancellation::default(),
                        |_| {
                            n += 1;
                            Ok::<_, std::convert::Infallible>(())
                        },
                    )
                    .map_err(|e| match e {
                        chessdb::read::VisitError::Driver(e) => e,
                        chessdb::read::VisitError::Request(e) => e.into(),
                        chessdb::read::VisitError::Visitor(v) => match v {},
                    })?;
                Ok(n)
            }
        }
        assert_eq!(chessdb::extension::invoke::<EventCount, _>(&Contributor(&session), GameId(1)).unwrap(), 9);
        struct NativeOnly;
        impl QueryPredicate for NativeOnly {
            type Parameters = u32;
            const DESCRIPTOR: Descriptor = Descriptor::new(
                "forceply.cbvault",
                "test-event-membership",
                Version { major: 1, minor: 0, patch: 0 },
                SchemaId::new("forceply.cbvault", "event-count-threshold", 1),
                SchemaId::new("forceply.cbvault", "truth", 1),
                Effect::ReadOnly,
            );
            fn encode(n: &u32) -> chessdb::record::Result<Vec<u8>> {
                Ok(n.to_le_bytes().to_vec())
            }
        }
        let extension = chessdb::extension::Predicate::new::<NativeOnly>(&2).unwrap();
        assert_eq!(extension.parameters(), &2u32.to_le_bytes());
        let extension_query = typed::Query::new(typed::Expr::atom(typed::RecordAtom::Extension(extension)));
        assert!(typed::validate_capabilities(&extension_query, &session.capabilities()).is_err());
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let stop = || cancelled.load(std::sync::atomic::Ordering::Relaxed);
        let mut delivered = 0;
        let err = session.visit_move_events(
            GameId(1),
            typed::VariationScope::AllVariations,
            MoveNumbering::Relative,
            EventDemand::default(),
            typed::Cancellation(Some(&stop)),
            |_| {
                delivered += 1;
                cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                Ok::<_, Destination>(())
            },
        );
        assert_eq!(delivered, 1);
        assert!(matches!(err, Err(chessdb::read::VisitError::Driver(_))));
        let witnesses = |p: &FixturePosition| {
            let fragment = typed::FragmentCondition::new(p.look_for.clone());
            let window =
                typed::Window::new(p.first, p.last, p.length, p.numbering, typed::VariationScope::AllVariations)
                    .unwrap();
            let query = typed::Query::new(typed::Expr::atom(typed::RecordAtom::Exists(
                typed::PositionSearch::new(typed::Expr::atom(typed::BoardAtom::Fragment(fragment)), window).unwrap(),
            )))
            .with_projection(typed::Projection::AllWitnesses);
            session
                .record_witnesses(cbvault::query::GameId(1), &query, typed::Cancellation::default())
                .unwrap()
                .unwrap()
                .into_iter()
                .map(|w| {
                    assert!(w.borrowed().well_formed());
                    (w.variation, w.ply, w.next)
                })
                .collect::<Vec<_>>()
        };
        let got = witnesses(&q);
        let n = got.len();
        assert_eq!(n, 5);
        assert_eq!(
            got.iter().map(|(p, ply, next)| (p.clone(), *ply, next.is_some())).collect::<Vec<_>>(),
            vec![
                (vec![2, 0], 3, true),
                (vec![2, 0], 4, false),
                (vec![2, 0, 1, 0], 3, true),
                (vec![2, 0, 1, 0], 4, true),
                (vec![2, 0, 1, 0], 5, false)
            ]
        );
        let q = FixturePosition { length: 3, ..q };
        let got = witnesses(&q);
        assert_eq!(got, vec![(vec![2, 0, 1, 0], 5, None)]);
    }
    for (label, q, expected) in checks {
        let cbh_ids = ids(&db_cbh, &q);
        let twocbh_ids = ids(&db_2cbh, &q);
        assert_eq!(cbh_ids, expected, "CBH mismatch for {label}");
        assert_eq!(twocbh_ids, expected, "2CBH mismatch for {label}");
    }
}

#[test]
fn classic_record_scope_and_missing_metadata() {
    use cbvault::bridge::Range;
    let line = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End];
    let rec_bytes = classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &line, 0, false));
    let mut b = Builder::new();
    // 1: Live game with Elo 2600/2500
    let h1 = b.game(&rec_bytes);
    h1[0x1f..0x21].copy_from_slice(&2600u16.to_be_bytes());
    h1[0x21..0x23].copy_from_slice(&2500u16.to_be_bytes());
    // 2: Live game with missing Elo (0/0)
    b.game(&rec_bytes);
    // 3: Deleted game (0x81)
    let h3 = b.game(&rec_bytes);
    h3[0] = 0x81;
    // 4: Guiding text (0x03)
    let h4 = b.game(&rec_bytes);
    h4[0] = 0x03;
    let temp = b.write("query_classic_record_scope");
    let db = Database::open(temp.base()).expect("open");

    let mut q = position(|p| p.look_for = board_of("Pe4"));
    assert_eq!(ids(&db, &q), [1, 2]);
    // Classic CBH has no Analysis record kind: returns empty without error.
    q.record_scope = Eligibility::Analysis;
    assert!(ids(&db, &q).is_empty());
    // GamesAndAnalysis returns live games only (deleted 3 and guiding text 4 excluded).
    q.record_scope = Eligibility::GamesAndAnalysis;
    assert_eq!(ids(&db, &q), [1, 2]);
    // Missing Elo on game 2 must NOT satisfy Elo >= 2000.
    q.elo = Some(FixtureElo { range: Range::at_least(2000), mode: FixtureEloMode::One });
    assert_eq!(ids(&db, &q), [1]);
}

#[test]
fn exact_castling_free_variant_identity_is_native_in_both_generations() {
    use cbvault::query::{NativeQuerySession, contracts as q};
    use chessdb::GameId;
    use gigachess::{Color, Role, Variant, fen::parse_fen_with_variant};
    let fen = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";
    let standard = parse_fen_with_variant(fen, Variant::Standard).unwrap();
    let frc = parse_fen_with_variant(fen, Variant::Chess960).unwrap();
    let pieces = [("e8", Role::King, Color::Black), ("e1", Role::King, Color::White)];
    let setup = classic::start_position(&pieces, false, 0, 0);
    let toks = [Tok::Mv("e1d1"), Tok::End];
    let mut cb = Builder::new();
    cb.game(&classic::move_record(0x40, Some(&setup), None, &classic::encode(&standard, &toks, 0, false)));
    cb.game(&classic::move_record(
        0x4a,
        Some(&setup),
        Some(&[32, 39, 255, 255, 255, 255, 0, 0]),
        &classic::encode(&frc, &toks, 10, false),
    ));
    let classic = cb.write("native_variant_identity_classic");
    let native = cbvault_fixtures::TempDb::create("native_variant_identity_2cbh");
    let mut b = twocbh::Builder::new();
    let w = b.player("White", "Test");
    let bl = b.player("Black", "Test");
    let t = b.tournament("Event", "Place", 0);
    for (tag, mut board) in [(1, standard), (2, frc)] {
        let mut words = twocbh_setup_words(1, false, &pieces);
        words.extend(twocbh::words(&mut board, "e1d1"));
        words.push(0xffff);
        let offset = b.moves(tag, &words);
        twocbh::set_entities(b.game(offset), w, bl, t);
    }
    b.write_to(&native);
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let window =
            q::Window::new(1, 1, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline).unwrap();
        let req = q::PageRequest::new(10).unwrap();
        let mut scratch = cbvault::bridge::GameBuf::default();
        for (expected, board, variant) in [(GameId(1), standard, false), (GameId(2), frc, true)] {
            let query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
                q::PositionSearch::new(
                    q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(&board))),
                    window,
                )
                .unwrap(),
            )));
            assert_eq!(session.page(&query, &req, q::Cancellation::default()).unwrap().ids, [expected]);
            assert_eq!(db.borrowed_game(expected, &mut scratch).unwrap().start_chess960, variant);
        }
    }
}
