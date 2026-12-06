//! The "Material" search over generated classic and 2CBH databases: counts,
//! Length / Last, a right-column box, and the combination with the "Position"
//! page.

use cbvault::bridge::Database;
use cbvault::query::{
    Count, GameDataQuery, MaterialQuery, MoveNumbering, PositionQuery, QueryError, SideMaterial, parse_fragment, search,
};
use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_fixtures::twocbh;
use gigachess::Board;

/// The games both databases hold, in this order:
///
/// 1. 1.e4 d5 2.exd5 Qxd5: White wins a pawn on move 2, Black wins it back
/// 2. 1.f3 e5 2.g4 Qh4#: nothing is taken
/// 3. no moves at all
const LINES: [&str; 3] = ["e2e4 d7d5 e4d5 d8d5", "f2f3 e7e5 g2g4 d8h4", ""];

fn classic_db(name: &str) -> cbvault_fixtures::TempDb {
    let board = Board::startpos();
    let mut b = Builder::new();
    for line in LINES {
        let mut toks: Vec<Tok<'_>> = line.split_whitespace().map(Tok::Mv).collect();
        toks.push(Tok::End);
        b.game(&classic::move_record(0, None, None, &classic::encode(&board, &toks, 0, false)));
    }
    b.write(name)
}

fn twocbh_db(name: &str) -> cbvault_fixtures::TempDb {
    let temp = cbvault_fixtures::TempDb::create(name);
    let mut b = twocbh::Builder::new();
    b.player("Morphy", "Paul");
    b.player("Anderssen", "Adolf");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    let moves: Vec<i64> = LINES.iter().map(|line| b.moves(1, &twocbh::words(&mut Board::startpos(), line))).collect();
    for m in moves {
        let rec = b.game(m);
        twocbh::set_entities(rec, 0, 1, 0);
        rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
        rec[0x58] = 2;
    }
    b.write_to(&temp);
    temp
}

fn ids(db: &Database, query: &GameDataQuery) -> Vec<u32> {
    let one = search(db, query, 1).expect("a search").ids;
    assert_eq!(one, search(db, query, 4).expect("a parallel search").ids);
    one
}

fn pawns(white: i8, black: i8) -> MaterialQuery {
    let side = |n| SideMaterial { pawns: Some(Count::exactly(n)), ..SideMaterial::default() };
    MaterialQuery { white: side(white), black: side(black), ..MaterialQuery::default() }
}

fn query(material: MaterialQuery) -> GameDataQuery {
    GameDataQuery { material: Some(material), ..GameDataQuery::default() }
}

fn check(db: &Database) {
    assert_eq!(ids(db, &query(MaterialQuery::default())), [1, 2, 3], "empty boxes: the start position counts");
    assert_eq!(ids(db, &query(pawns(7, 7))), [1]);
    assert_eq!(ids(db, &query(pawns(8, 7))), [1], "after 2.exd5");
    assert!(ids(db, &query(MaterialQuery { length: 2, ..pawns(8, 7) })).is_empty(), "it lasts one ply");
    assert!(ids(db, &query(MaterialQuery { last: 1, ..pawns(8, 7) })).is_empty(), "2.exd5 is past Last");
    assert_eq!(ids(db, &query(MaterialQuery { last: 2, ..pawns(8, 7) })), [1]);
    let not_symmetric = MaterialQuery { not_symmetric: true, ..MaterialQuery::default() };
    assert_eq!(ids(db, &query(not_symmetric)), [1]);

    let both = GameDataQuery {
        material: Some(pawns(7, 7)),
        position: Some(PositionQuery { look_for: parse_fragment("qh4").unwrap(), ..PositionQuery::default() }),
        ..GameDataQuery::default()
    };
    assert!(ids(db, &both).is_empty(), "the queen reaches h4 only in game 2, where no pawn falls");

    // Pages can match at different positions: starting material P8/P8,
    // followed by the position after 2.exd5 in game 1.
    let mut independent = query(pawns(8, 8));
    independent.position = Some(PositionQuery { look_for: parse_fragment("Pd5").unwrap(), ..Default::default() });
    assert_eq!(ids(db, &independent), [1]);
    let cancelled = || true;
    let options = cbvault::query::SearchOptions { threads: 2, cancelled: Some(&cancelled), ..Default::default() };
    let found = cbvault::query::search_with(db, &independent, options).unwrap();
    assert!(!found.complete);
    assert!(found.ids.is_empty());
    independent.material.as_mut().unwrap().numbering = MoveNumbering::Relative;
    assert!(matches!(search(db, &independent, 1), Err(QueryError::Invalid(_))));
    let refused = query(MaterialQuery { tablebases: true, ..MaterialQuery::default() });
    assert!(matches!(search(db, &refused, 1), Err(QueryError::Unsupported(_))));
}

#[test]
fn material_on_a_classic_database() {
    let temp = classic_db("query_material_classic");
    check(&Database::open(temp.base()).expect("the database"));
}

#[test]
fn material_on_a_2cbh_database() {
    let temp = twocbh_db("query_material_2cbh");
    check(&Database::open(temp.base()).expect("the database"));
}
