//! Shared material board semantics on both native decoder generations.
use cbvault::bridge::Database;
use cbvault::query::native_expression::{MetadataSession, contracts as q};
use cbvault_fixtures::{
    classic::{self, Builder, Tok},
    twocbh,
};
use gigachess::Board;

const LINES: [&str; 3] = ["e2e4 d7d5 e4d5 d8d5", "f2f3 e7e5 g2g4 d8h4", ""];
fn classic_db(name: &str) -> cbvault_fixtures::TempDb {
    let mut b = Builder::new();
    for line in LINES {
        let mut toks: Vec<Tok<'_>> = line.split_whitespace().map(Tok::Mv).collect();
        toks.push(Tok::End);
        b.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &toks, 0, false)));
    }
    b.write(name)
}
fn twocbh_db(name: &str) -> cbvault_fixtures::TempDb {
    let tmp = cbvault_fixtures::TempDb::create(name);
    let mut b = twocbh::Builder::new();
    b.player("Morphy", "Paul");
    b.player("Anderssen", "Adolf");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    for line in LINES {
        let words = twocbh::words(&mut Board::startpos(), line);
        let moves = b.moves(1, &words);
        let rec = b.game(moves);
        twocbh::set_entities(rec, 0, 1, 0);
        rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
        rec[0x58] = 2;
    }
    b.write_to(&tmp);
    tmp
}
fn pawns(w: i8, b: i8) -> q::Expr<q::BoardAtom> {
    let side = |n| q::SideMaterial { pawns: Some(q::Count::exactly(n)), ..Default::default() };
    q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition { white: side(w), black: side(b), ..Default::default() }))
}
fn exists(board: q::Expr<q::BoardAtom>, last: u16, len: u16) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            board,
            q::Window::new(1, last, len, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    ))
}
#[test]
fn material_composition_and_witnesses() {
    let a = classic_db("shared-material-classic");
    let b = twocbh_db("shared-material-2cbh");
    for path in [a.base(), b.base()] {
        let db = Database::open(path).unwrap();
        let session = MetadataSession::new(&db).unwrap();
        let cancel = q::Cancellation::default();
        let req = q::PageRequest::new(10).unwrap().with_total();
        let ids = |expr| {
            session.page(&q::Query::new(expr), &req, cancel).unwrap().ids.into_iter().map(|id| id.0).collect::<Vec<_>>()
        };
        assert_eq!(ids(exists(pawns(7, 7), 40, 1)), vec![1]);
        assert_eq!(ids(exists(pawns(8, 7), 2, 1)), vec![1]);
        assert!(ids(exists(pawns(8, 7), 1, 1)).is_empty());
        assert!(ids(exists(pawns(8, 7), 40, 2)).is_empty());
        let e4 = q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
            cbvault::query::parse_fragment("Pe4").unwrap(),
        )));
        let independent = exists(e4.clone(), 40, 1).and(exists(pawns(7, 7), 40, 1));
        assert_eq!(ids(independent.clone()), vec![1]);
        assert!(ids(exists(e4.and(pawns(7, 7)), 40, 1)).is_empty());
        let witnesses = session
            .record_witnesses(
                cbvault::query::GameId(1),
                &q::Query::new(independent).with_projection(q::Projection::FirstWitnessPerClause),
                cancel,
            )
            .unwrap()
            .unwrap();
        assert_eq!(witnesses.iter().map(|w| (w.clause, w.ply)).collect::<Vec<_>>(), vec![(0, 1), (1, 4)]);
        assert!(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition { blocked: true, ..Default::default() })),
                q::Window::new(1, 40, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline).unwrap()
            )
            .is_err()
        );
    }
}

#[test]
fn legacy_material_and_typed_membership_agree() {
    use cbvault::bridge::{ReadMode, SearchContext};
    use cbvault::query::{GameDataQuery, MaterialPage, QueryPlan, SearchOptions};
    let a = classic_db("legacy-material-classic");
    let b = twocbh_db("legacy-material-2cbh");
    for path in [a.base(), b.base()] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let session = MetadataSession::new(&db).unwrap();
            for (white, black, last, length, expected) in [
                (8, 8, 1, 1, vec![1, 2, 3]),
                (7, 7, 40, 1, vec![1]),
                (8, 7, 2, 1, vec![1]),
                (8, 7, 1, 1, vec![]),
                (8, 7, 40, 2, vec![]),
            ] {
                let side = |n| q::SideMaterial { pawns: Some(q::Count::exactly(n)), ..Default::default() };
                let page = MaterialPage {
                    condition: q::MaterialCondition { white: side(white), black: side(black), ..Default::default() },
                    last,
                    length,
                    numbering: cbvault::query::MoveNumbering::Relative,
                };
                let query = GameDataQuery::default();
                let typed = q::Query::new(exists(pawns(white, black), last, length));
                let res = session.page(&typed, &q::PageRequest::new(10).unwrap(), q::Cancellation::default()).unwrap();
                assert_eq!(res.ids.iter().map(|id| id.0 as u32).collect::<Vec<_>>(), expected);
                assert_eq!(session.count(&typed, q::Cancellation::default()).unwrap(), expected.len() as u64);
                for threads in [1, 4] {
                    let context = SearchContext::new(threads).unwrap();
                    let found = QueryPlan::new_with_material(&db, &query, &page)
                        .unwrap()
                        .execute(&context, SearchOptions::default())
                        .unwrap();
                    assert!(found.complete);
                    assert_eq!(found.ids, expected);
                }
            }
        }
    }
}
