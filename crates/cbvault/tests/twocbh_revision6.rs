//! The bridge reads the same games and annotations in revision 5 and 6.

use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault::pgn;
use cbvault::query::{MoveNumbering, NativeQuerySession, TextMatch, contracts as q, parse_fragment};
use cbvault_fixtures::{TempDb, twocbh};
use gigachess::Board;
use q::annotation::{Criterion, Predicate, Scope};
use twocbh::{QUOTATION_BATCH_GAMES, QUOTATION_FOLLOWUP, QUOTATION_GAME_ID};

#[derive(Debug, PartialEq)]
struct Reading {
    listed: Vec<String>,
    count: u64,
    games: Vec<(Vec<u16>, String)>,
    annotated_pgn: String,
}

fn read_all(db: &TempDb, mode: ReadMode) -> Reading {
    let database = Database::open_with_mode(db.path(".2cbh"), mode).unwrap();
    assert_eq!(database.read_mode(), mode);
    let listed = database.headers().map(|h| format!("{:?}", h.unwrap())).collect();
    let count = database.game_count().unwrap();
    let mut buf = GameBuf::new();
    let games = (1..=QUOTATION_BATCH_GAMES)
        .map(|id| {
            let game = database.game(id, &mut buf).unwrap();
            (game.moves.to_vec(), game.white.to_owned())
        })
        .collect();
    buf.set_wants(false, true);
    let annotated_pgn = database.game_pgn(QUOTATION_GAME_ID, &mut buf).unwrap();
    Reading { listed, count, games, annotated_pgn }
}

#[test]
fn revision_6_reads_like_revision_5() {
    let v5 = twocbh::quotation_batch_fixture("bridge-revision-5", false);
    let v6 = twocbh::quotation_batch_fixture("bridge-revision-6", true);
    let expected = read_all(&v5, ReadMode::MappedPreferred);
    assert_eq!(expected.count, u64::from(QUOTATION_BATCH_GAMES));
    assert!(
        expected.annotated_pgn.contains(
            "1-0 QuotedWhite,A-QuotedBlack,B Practice match Test City 1995 Example source [Example annotator]"
        ),
        "{}",
        expected.annotated_pgn
    );
    assert!(expected.annotated_pgn.contains(QUOTATION_FOLLOWUP), "{}", expected.annotated_pgn);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        assert_eq!(read_all(&v5, mode), expected, "revision 5, {mode:?}");
        assert_eq!(read_all(&v6, mode), expected, "revision 6, {mode:?}");
    }
}

#[test]
fn native_query_finds_the_text_immediately_after_a_filled_quotation() {
    let query = q::Query::new(q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(
        Scope::Any,
        Criterion::Text { value: QUOTATION_FOLLOWUP.into(), mode: TextMatch::Contains },
    ))));
    let request = q::PageRequest::new(20).unwrap().with_total();
    for revision6 in [false, true] {
        let fixture = twocbh::quotation_batch_fixture("query-quotation-followup", revision6);
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.path(".2cbh"), mode).unwrap();
            let page =
                NativeQuerySession::new(&db).unwrap().page(&query, &request, q::Cancellation::default()).unwrap();
            assert_eq!(page.ids, vec![cbvault::query::GameId(u64::from(QUOTATION_GAME_ID))]);
            assert_eq!(page.exact_total, Some(1));
        }
    }
}

#[test]
fn native_position_and_material_queries_match_across_revisions_and_modes() {
    // Game 4 plays 1.e4 c5 2.c3; all other games play 1.a3/b3/c3/d4/f3/g3/h3.
    let frag = parse_fragment("Pe4c3 pc5").unwrap();
    let pos_query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(frag))),
            q::Window::new(1, 20, 1, MoveNumbering::Relative, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));
    let side = |n| q::SideMaterial { pawns: Some(q::Count::exactly(n)), ..Default::default() };
    let mat_all = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
                white: side(8),
                black: side(8),
                ..Default::default()
            })),
            q::Window::new(1, 20, 1, MoveNumbering::Relative, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));
    let mat_none = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
                white: side(7),
                black: side(8),
                ..Default::default()
            })),
            q::Window::new(1, 20, 1, MoveNumbering::Relative, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));
    let request = q::PageRequest::new(20).unwrap().with_total();
    let expected_all: Vec<_> = (1..=QUOTATION_BATCH_GAMES).map(|id| cbvault::query::GameId(u64::from(id))).collect();
    for revision6 in [false, true] {
        let fixture = twocbh::quotation_batch_fixture("query-pos-mat", revision6);
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.path(".2cbh"), mode).unwrap();
            let session = NativeQuerySession::new(&db).unwrap();
            let cancel = q::Cancellation::default();

            let pos_page = session.page(&pos_query, &request, cancel).unwrap();
            assert_eq!(pos_page.ids, vec![cbvault::query::GameId(u64::from(QUOTATION_GAME_ID))]);
            assert_eq!(pos_page.exact_total, Some(1));

            let mat_page = session.page(&mat_all, &request, cancel).unwrap();
            assert_eq!(mat_page.ids, expected_all);
            assert_eq!(mat_page.exact_total, Some(u64::from(QUOTATION_BATCH_GAMES)));

            let none_page = session.page(&mat_none, &request, cancel).unwrap();
            assert!(none_page.ids.is_empty());
            assert_eq!(none_page.exact_total, Some(0));
        }
    }
}

#[test]
fn revision_6_wdl_0x0a_and_unnamed_1_2_quotation_export_cleanly() {
    let db = TempDb::create("rev6-wdl-and-unnamed-quote");
    let mut builder = twocbh::Builder::new();
    let event = builder.tournament("Synthetic Event", "Test City", 20260101);
    let white = builder.player("Alpha", "A");
    let black = builder.player("Beta", "B");

    // Game 1: 0x000a WDL JSON followed by text at ply 0.
    let wdl_json = br#"{ "d": 991, "l": 4, "w": 5 }"#;
    let mut wdl = 0x000au16.to_le_bytes().to_vec();
    wdl.extend((wdl_json.len() as i32).to_le_bytes());
    wdl.extend_from_slice(wdl_json);
    wdl.extend(1u32.to_le_bytes());
    let ann1 = builder.annotations(&twocbh::annotations(&[(
        0,
        vec![wdl, twocbh::text_annotation(false, 1, "After WDL annotation.")],
    )]));
    let mv1 = builder.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let rec1 = builder.annotated_game(mv1, ann1);
    twocbh::set_entities(rec1, white, black, event);

    // Game 2: structurally valid unnamed [1, 2] 0x13 item with embedded moves, followed by text at ply 0.
    let mut unnamed = 0x13u16.to_le_bytes().to_vec();
    unnamed.extend([1, 2, 0, 0, 0, 1, 0, 0, 0, 0]);
    for _ in 0..6 {
        unnamed.extend([1, 0]); // empty strings
    }
    unnamed.extend([0; 12]);
    unnamed.extend([1, 0, 1, 0]); // empty source, publisher
    unnamed.extend([0; 10]);
    unnamed.extend([1, 0]); // empty annotator
    unnamed.extend([0; 25]);
    unnamed.extend(4i32.to_le_bytes());
    unnamed.extend(b"FIDE");
    unnamed.extend([1, 0, 0]); // standard setup flag
    unnamed.extend(2i32.to_le_bytes());
    unnamed.extend([0x21, 0x23, 0, 0, 0, 0x16, 0x14, 0, 0, 0]); // 2 embedded 5-byte moves
    unnamed.extend([0; 4]);
    let ann2 = builder.annotations(&twocbh::annotations(&[(
        0,
        vec![unnamed, twocbh::text_annotation(false, 1, "After unnamed quotation.")],
    )]));
    let mv2 = builder.moves(1, &twocbh::words(&mut Board::startpos(), "d2d4 d7d5"));
    let rec2 = builder.annotated_game(mv2, ann2);
    twocbh::set_entities(rec2, black, white, event);

    builder.write_to(&db);
    // Upgrade .2cbh to revision 6 (208-byte records).
    let mut headers = std::fs::read(db.path(".2cbh")).unwrap();
    headers[0x0a..0x0c].copy_from_slice(&208u16.to_le_bytes());
    headers[0x0d] = 6;
    let mut expanded = Vec::new();
    for record in headers.as_chunks::<192>().0 {
        expanded.extend_from_slice(record);
        expanded.extend((-1i64).to_le_bytes());
        expanded.extend(88u64.to_le_bytes());
    }
    db.write(".2cbh", &expanded);

    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let database = Database::open_with_mode(db.path(".2cbh"), mode).unwrap();
        let mut buf = GameBuf::new();
        buf.set_wants(false, true);
        let pgn1 = database.game_pgn(1, &mut buf).unwrap();
        let pgn2 = database.game_pgn(2, &mut buf).unwrap();
        assert!(pgn1.contains("After WDL annotation."), "{pgn1}");
        assert!(!pgn1.contains("991"), "{pgn1}");
        assert!(pgn2.contains("After unnamed quotation."), "{pgn2}");

        let mut par_out = Vec::new();
        let report = pgn::export_parallel(&db.path(".2cbh"), &mut par_out, 2, 1, 10).unwrap();
        assert_eq!(report.failures, 0);
        assert_eq!(report.games, 2);
        assert_eq!(String::from_utf8(par_out).unwrap(), format!("{pgn1}{pgn2}"));
    }
}
