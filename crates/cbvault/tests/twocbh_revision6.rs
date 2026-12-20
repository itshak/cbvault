//! The bridge reads the same games and annotations in revision 5 and 6.

use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault::query::{NativeQuerySession, TextMatch, contracts as q};
use cbvault_fixtures::{TempDb, twocbh};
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
    assert!(expected.annotated_pgn.contains("QuotedWhite,A-QuotedBlack,B"), "{}", expected.annotated_pgn);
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
