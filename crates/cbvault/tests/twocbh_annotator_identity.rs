//! Generated regression: a numeric annotator reference is an entity ID,
//! not an implicit absence marker when it happens to be zero or two.
use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault::pgn::PgnOptions;
use cbvault::query::{GameId, NativeQuerySession, TextMatch, contracts as q};
use cbvault_fixtures::{TempDb, twocbh};
use chessdb::record::Cancel;
use gigachess::Board;

fn fixture(blank_at_zero: bool) -> (TempDb, [(i64, Option<&'static str>); 3]) {
    let temp = TempDb::create(if blank_at_zero { "annotator-zero-blank" } else { "annotator-zero-named" });
    let mut b = twocbh::Builder::new();
    let (blank, alice, carol) = if blank_at_zero {
        let blank = b.player("", "");
        let alice = b.player("Alice", "");
        let carol = b.player("Carol", "");
        (blank, alice, carol)
    } else {
        let alice = b.player("Alice", "");
        let carol = b.player("Carol", "");
        let blank = b.player("", "");
        (blank, alice, carol)
    };
    let bob = b.player("Bob", "");
    let tournament = b.tournament("Synthetic event", "Test venue", 20260101);
    // Including a source creates the six-type 2LID layout. No actual source
    // is associated with the games.
    b.source("Unused synthetic source");
    let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let named = if blank_at_zero { (carol, Some("Carol")) } else { (alice, Some("Alice")) };
    let cases = [(blank, None), named, (-1, None)];
    for (annotator, _) in cases {
        let record = b.game(moves);
        twocbh::set_entities(record, alice, bob, tournament);
        twocbh::set_annotator(record, annotator);
    }
    b.write_to(&temp);
    (temp, cases)
}

fn page_ids(session: &NativeQuerySession<'_>, atom: q::MetadataAtom) -> Vec<GameId> {
    let query = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(atom)));
    session.page(&query, &q::PageRequest::new(10).unwrap(), q::Cancellation::default()).unwrap().ids
}

#[test]
fn allocated_blank_and_named_annotator_refs_are_not_interchangeable() {
    for blank_at_zero in [true, false] {
        let (temp, cases) = fixture(blank_at_zero);
        assert_eq!(cases[0].0, if blank_at_zero { 0 } else { 2 });
        assert_eq!(cases[1].0, if blank_at_zero { 2 } else { 0 });
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(temp.base(), mode).unwrap();
            let mut scratch = GameBuf::new();
            let cancel = Cancel::default();
            for (offset, (reference, expected)) in cases.into_iter().enumerate() {
                let id = u32::try_from(offset + 1).unwrap();
                assert_eq!(db.header_ref(id).unwrap().annotator(), reference);
                let metadata = db.metadata(id).unwrap();
                assert_eq!(metadata.white.unwrap().last, "Alice");
                assert_eq!(metadata.black.unwrap().last, "Bob");
                // Preserve the distinction at the native metadata boundary:
                // an allocated blank is resolved to an empty string, whereas
                // the negative reference names no allocated record.
                assert_eq!(
                    metadata.annotator.as_deref(),
                    if reference < 0 { None } else { Some(expected.unwrap_or("")) }
                );
                assert_eq!(db.game(id, &mut scratch).unwrap().annotator, expected.unwrap_or(""));
                let logical = db.playable_record(GameId(u64::from(id)), &cancel).unwrap().record;
                assert_eq!(logical.game.header.white.name.as_deref(), Some("Alice"));
                assert_eq!(logical.game.header.black.name.as_deref(), Some("Bob"));
                assert_eq!(logical.attributes.annotator.as_deref(), expected);
                let standard = db.game_pgn_with(id, &mut scratch, false).unwrap();
                assert!(!standard.contains("[Annotator "));
                let gui = db.game_pgn_with_options(id, &mut scratch, false, PgnOptions { gui_tags: true }).unwrap();
                if let Some(name) = expected {
                    assert!(gui.contains(&format!("[Annotator \"{name}\"]")), "{gui}");
                } else {
                    assert!(!gui.contains("[Annotator "), "{gui}");
                }
            }
            let session = NativeQuerySession::new(&db).unwrap();
            let field = q::TextField::Annotator;
            assert_eq!(page_ids(&session, q::MetadataAtom::Missing(q::Field::Text(field))), [GameId(1), GameId(3)]);
            assert_eq!(page_ids(&session, q::MetadataAtom::Present(q::Field::Text(field))), [GameId(2)]);
            let wanted = cases[1].1.unwrap();
            assert_eq!(
                page_ids(&session, q::MetadataAtom::Text { field, mode: TextMatch::Exact, value: wanted.into() }),
                [GameId(2)]
            );
            assert!(
                page_ids(&session, q::MetadataAtom::Text { field, mode: TextMatch::Exact, value: "Bob".into() })
                    .is_empty()
            );
        }
    }
}
