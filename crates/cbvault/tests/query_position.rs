//! The "Position" search over generated classic and 2CBH databases: each board,
//! the jokers, the mirrors, First / Length / Last, and the combinations with
//! the "Game data" page.

use cbvault::bridge::Database;
use cbvault::query::{Endings, GameDataQuery, PlayerName, PositionQuery, QueryError, parse_fragment, search};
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

fn ids(db: &Database, query: &GameDataQuery) -> Vec<u32> {
    let one = search(db, query, 1).expect("a search").ids;
    let many = search(db, query, 4).expect("a parallel search").ids;
    assert_eq!(one, many, "the thread count does not change the answer");
    one
}

/// A query with only the "Position" page, built by `set`.
fn position(set: impl FnOnce(&mut PositionQuery)) -> GameDataQuery {
    let mut p = PositionQuery::default();
    set(&mut p);
    GameDataQuery { position: Some(p), ..GameDataQuery::default() }
}

fn board(text: &str) -> cbvault::query::Fragment {
    parse_fragment(text).expect("a board")
}

/// The checks both generations must pass alike.
fn shared_checks(db: &Database) {
    // "Look for": every man on its square, other squares free.
    assert_eq!(ids(db, &position(|p| p.look_for = board("Bc4"))), [1, 3]);
    assert_eq!(ids(db, &position(|p| p.look_for = board("Bc4 bc5"))), [3]);
    assert_eq!(ids(db, &position(|p| p.look_for = board("qh4 Pf3g4"))), [2]);
    // The start position counts, and so does a game without moves.
    assert_eq!(ids(db, &position(|p| p.look_for = board("Ke1 Pe2"))), [1, 2, 3, 4]);

    // Jokers: any white man on f3 (a knight in 1 and 3, a pawn in 2).
    assert_eq!(ids(db, &position(|p| p.look_for = board("Xf3"))), [1, 2, 3]);
    assert_eq!(ids(db, &position(|p| p.look_for = board("xf3"))), [] as [u32; 0]);

    // "Or": at least one of its men, together with "Look for".
    let or = position(|p| {
        p.look_for = board("Ke1");
        p.or = board("Bc4 qh4");
    });
    assert_eq!(ids(db, &or), [1, 2, 3]);
    assert_eq!(ids(db, &position(|p| p.or = board("bc5 qh4"))), [2, 3]);

    // "Exclude": none of its men; several may share a square.
    let exclude = |men: &str| {
        position(|p| {
            p.look_for = board("Bc4");
            p.exclude = board(men);
        })
    };
    assert_eq!(ids(db, &exclude("bc5")), [1, 3], "game 3 has Bc4 before ...Bc5 too");
    assert_eq!(ids(db, &exclude("Pe2 Pe4")), [] as [u32; 0], "the e-pawn is on e4 in both");
    assert_eq!(ids(db, &exclude("Pd2 Pd3")), [] as [u32; 0]);
    assert_eq!(
        ids(
            db,
            &position(|p| {
                p.look_for = board("Bc4");
                p.exclude = board("bc5");
                p.length = 2;
            })
        ),
        [] as [u32; 0],
        "in game 3 the second position with Bc4 has ...Bc5"
    );

    // Mirrors: horizontal reflects left to right; vertical top to bottom with
    // the colours swapped.
    assert_eq!(ids(db, &position(|p| p.look_for = board("Bf4"))), [] as [u32; 0]);
    assert_eq!(
        ids(
            db,
            &position(|p| {
                p.look_for = board("Bf4");
                p.mirror_horizontal = true;
            })
        ),
        [1, 3]
    );
    assert_eq!(
        ids(
            db,
            &position(|p| {
                p.look_for = board("Qh5");
                p.mirror_vertical = true;
            })
        ),
        [2],
        "the white queen on h5, reflected, is the black queen on h4"
    );

    // First, Length, Last: moves, and consecutive positions.
    let window = |first, length, last| {
        position(|p| {
            p.look_for = board("qh4");
            (p.first, p.length, p.last) = (first, length, last);
        })
    };
    assert_eq!(ids(db, &window(1, 1, 40)), [2]);
    assert_eq!(ids(db, &window(1, 1, 1)), [] as [u32; 0], "the queen arrives on move 2");
    assert_eq!(ids(db, &window(3, 1, 40)), [] as [u32; 0]);
    assert_eq!(ids(db, &window(1, 2, 40)), [] as [u32; 0], "the game ends as she arrives");
    let bishop = |length| {
        position(|p| {
            p.look_for = board("Bc4");
            p.length = length;
        })
    };
    assert_eq!(ids(db, &bishop(3)), [3], "Bc4, ...Bc5, d3: three positions");
    assert_eq!(ids(db, &bishop(4)), [] as [u32; 0]);

    // Combined with the "Game data" page: names, results and endings.
    let mut q = position(|p| p.look_for = board("qh4"));
    q.endings = Endings { mate: true, ..Endings::default() };
    assert_eq!(ids(db, &q), [2]);
    let mut q = position(|p| p.look_for = board("Bc4"));
    q.endings = Endings { mate: true, ..Endings::default() };
    assert_eq!(ids(db, &q), [] as [u32; 0]);
    let mut q = position(|p| p.look_for = board("Ke1"));
    q.white = PlayerName::parse("Anderssen");
    assert_eq!(ids(db, &q), [2]);

    // Refusals.
    let refused = |q: GameDataQuery| search(db, &q, 1).expect_err("refused");
    assert!(matches!(refused(position(|p| p.sacrifice = true)), QueryError::Unsupported(_)));
    assert!(matches!(refused(position(|_| {})), QueryError::Invalid(_)));
    assert!(matches!(
        refused(position(|p| {
            p.look_for = board("Ke1");
            (p.first, p.last) = (10, 5);
        })),
        QueryError::Invalid(_)
    ));
}

#[test]
fn every_position_feature_works_on_a_classic_database() {
    let temp = classic_db("query_position_classic", false);
    let db = Database::open(temp.base()).expect("open");
    shared_checks(&db);
    let temp = classic_db("query_position_variation", true);
    let db = Database::open(temp.base()).expect("open");
    // Only the main line is searched: game 5 has Bc4 in a variation only.
    assert_eq!(ids(&db, &position(|p| p.look_for = board("Nf3"))), [1, 3, 5]);
    assert_eq!(ids(&db, &position(|p| p.look_for = board("Bc4"))), [1, 3]);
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
    let q = position(|p| p.look_for = board("Ke1"));
    let stop = || true;
    let options = cbvault::query::SearchOptions { threads: 2, cancelled: Some(&stop), ..Default::default() };
    let found = cbvault::query::search_with(&db, &q, options).expect("a cancelled search is not an error");
    assert!(!found.complete);
    assert!(found.ids.is_empty());
}
