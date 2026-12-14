//! Generated 2CBH error and annotation-preservation regressions.
//! No licensed real ChessBase game or native database is included.

use cbvault::bridge::{Database, GameBuf, GameRef, GameSink, for_each_game};
use cbvault_fixtures::TempDb;
use cbvault_fixtures::twocbh::{Builder, annotations, text_annotation, words};
use gigachess::Board;

#[derive(Default)]
struct AnnotatedCollector {
    seen: usize,
    items: usize,
    failed: Vec<u32>,
}

impl GameSink for AnnotatedCollector {
    fn wants_annotations(&self) -> bool {
        true
    }

    fn game(&mut self, game: GameRef<'_>) {
        self.seen += 1;
        assert!(game.annotations.is_none(), "v2 is not classic CBA");
        let anns = game.twocbh_annotations.expect("requested native 2CBA must be present");
        self.items += anns.iter_items().collect::<Result<Vec<_>, _>>().unwrap().len();
    }

    fn failed(&mut self, id: u32, _: &cbvault::bridge::Error) {
        self.failed.push(id);
    }
}

#[test]
fn requested_v2_annotations_are_borrowed_and_available_in_the_sink() {
    let temp = TempDb::create("v2_anns_visible_to_sink");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let offset = builder.moves(1, &words(&mut board, "e2e4 e7e5"));
    let content = annotations(&[(0, vec![text_annotation(false, 1, "A generated example")])]);
    let ann_offset = builder.annotations(&content);
    builder.annotated_game(offset, ann_offset);
    builder.write_to(&temp);

    let db = Database::open(temp.base()).unwrap();
    let mut buf = GameBuf::new();
    let g = db.game_with(1, &mut buf, true).unwrap();
    let a = g.twocbh_annotations.expect("native annotations");
    assert_eq!(a.texts(), vec!["A generated example".to_string()]);
    let pgn = db.game_pgn_with(1, &mut buf, true).unwrap();
    assert!(pgn.contains("A generated example"), "{pgn}");

    let mut sink = AnnotatedCollector::default();
    let stats = for_each_game(&db, &mut sink).unwrap();
    assert_eq!(stats.games, 1);
    assert_eq!(stats.failures, 0);
    assert_eq!(sink.seen, 1);
    assert_eq!(sink.items, 1);
}

#[test]
fn unknown_annotation_type_must_fail_the_game_and_pgn_not_strip_the_comment() {
    let temp = TempDb::create("v2_unknown_anns_are_errors");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let offset = builder.moves(1, &words(&mut board, "d2d4 d7d5"));
    let content = annotations(&[(0, vec![0x77u16.to_le_bytes().to_vec()])]);
    let ann_offset = builder.annotations(&content);
    builder.annotated_game(offset, ann_offset);
    builder.write_to(&temp);

    let db = Database::open(temp.base()).unwrap();
    let mut buf = GameBuf::new();
    assert!(db.game_with(1, &mut buf, true).is_err());
    assert!(db.game_pgn_with(1, &mut buf, true).is_err());
    let mut sink = AnnotatedCollector::default();
    let stats = for_each_game(&db, &mut sink).unwrap();
    assert_eq!(stats.games, 0);
    assert_eq!(stats.failures, 1);
    assert_eq!(sink.failed, vec![1]);
    assert_eq!(sink.seen, 0);
}

#[test]
fn referenced_out_of_range_annotation_frame_must_fail() {
    let temp = TempDb::create("v2_missing_anns_are_errors");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let offset = builder.moves(1, &words(&mut board, "e2e4"));
    builder.annotated_game(offset, 100_000_000);
    builder.write_to(&temp);

    let db = Database::open(temp.base()).unwrap();
    let mut buf = GameBuf::new();
    assert!(db.game_with(1, &mut buf, true).is_err());
    assert!(db.game_pgn_with(1, &mut buf, true).is_err());
    let mut sink = AnnotatedCollector::default();
    let stats = for_each_game(&db, &mut sink).unwrap();
    assert_eq!(stats.failures, 1);
    assert_eq!(sink.seen, 0);
}

#[test]
fn training_questions_render_and_bad_markers_fail_closed() {
    use cbvault::bridge::ReadMode;
    let temp = TempDb::create("training-marker-parity");
    let mut b = Builder::new();
    let at = b.moves(1, &words(&mut Board::startpos(), "e2e4 e7e5"));
    let mut t = vec![9, 0, 1, 1];
    t.extend(1i32.to_le_bytes());
    t.extend(300i32.to_le_bytes());
    t.extend(10u16.to_le_bytes());
    t.extend(1u16.to_le_bytes());
    t.extend(0u16.to_le_bytes());
    let prompt = b"Find the opening move";
    t.extend((prompt.len() as i32).to_le_bytes());
    t.extend(prompt);
    t.extend([0; 6]);
    t.push(1);
    t.extend([33, 35, 0, 10]); // e2-e4, 10 points
    t.extend(0u16.to_le_bytes());
    let ann = b.annotations(&annotations(&[(0, vec![t.clone()])]));
    b.annotated_game(at, ann);
    t[2] = 0;
    let ann = b.annotations(&annotations(&[(0, vec![t])]));
    b.annotated_game(at, ann);
    b.write_to(&temp);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let mut buf = GameBuf::new();
        let pgn = db.game_pgn_with(1, &mut buf, true).unwrap();
        assert!(pgn.contains(r#"[%tqu "En","Find the opening move","","","e2e4","",10]"#), "{pgn}");
        assert!(db.game_with(2, &mut buf, true).is_err());
        assert!(db.game_pgn_with(2, &mut buf, true).is_err());
        assert!(db.game_with(1, &mut buf, true).is_ok());
    }
}

#[test]
fn reused_random_buffers_recover_after_move_and_annotation_errors() {
    use cbvault::bridge::ReadMode;
    let temp = TempDb::create("v2_random_scratch_recovery");
    let mut builder = Builder::new();
    let a = builder.moves(1, &words(&mut Board::startpos(), "e2e4 e7e5"));
    let b = builder.moves(2, &words(&mut Board::startpos(), "d2d4 d7d5 c2c4"));
    let note = builder.annotations(&annotations(&[(0, vec![text_annotation(false, 1, "First note")])]));
    builder.annotated_game(a, note);
    builder.game(i64::MAX);
    builder.annotated_game(b, 100_000_000);
    builder.game(b);
    builder.write_to(&temp);
    let mapped = Database::open_with_mode(temp.base(), ReadMode::MappedPreferred).unwrap();
    let positioned = Database::open_with_mode(temp.base(), ReadMode::Positioned).unwrap();
    for db in [&mapped, &positioned] {
        let mut buf = GameBuf::new();
        for _ in 0..4 {
            assert!(db.game_with(2, &mut buf, true).is_err());
            assert!(db.game_with(3, &mut buf, true).is_err());
            assert!(db.game_pgn_with(2, &mut buf, true).is_err());
            assert!(db.game_pgn_with(3, &mut buf, true).is_err());
            for (id, want) in [(1, true), (4, false), (1, false), (3, false), (4, true)] {
                let actual = db.game_with(id, &mut buf, want).unwrap();
                let mut fresh = GameBuf::new();
                let expected = mapped.game_with(id, &mut fresh, want).unwrap();
                assert_eq!(actual.moves, expected.moves);
                assert_eq!(
                    actual.twocbh_annotations.map(|a| a.texts()),
                    expected.twocbh_annotations.map(|a| a.texts())
                );
                assert_eq!(
                    db.game_pgn_with(id, &mut buf, want).unwrap(),
                    mapped.game_pgn_with(id, &mut fresh, want).unwrap()
                );
            }
        }
    }
}

#[test]
fn native_game_and_past_move_notes_are_not_dropped_or_duplicated() {
    let temp = TempDb::create("native-placement");
    let mut b = Builder::new();
    let at = b.moves(1, &words(&mut Board::startpos(), "e2e4"));
    let empty = b.moves(1, &[]);
    let mut q = vec![9, 0, 1, 1];
    q.extend(1i32.to_le_bytes());
    q.extend(60i32.to_le_bytes());
    q.extend(1u16.to_le_bytes());
    q.extend(1u16.to_le_bytes());
    q.extend(0u16.to_le_bytes());
    let prompt = b"Training at unusual position";
    q.extend((prompt.len() as i32).to_le_bytes());
    q.extend(prompt);
    q.extend([0; 6]);
    q.push(0);
    let ann = b.annotations(&annotations(&[
        (-1, vec![text_annotation(true, 1, "Game before note"), q.clone()]),
        (2, vec![text_annotation(true, 1, "Past before note"), text_annotation(false, 1, "Past after note"), q]),
    ]));
    b.annotated_game(at, ann);
    let ann = b.annotations(&annotations(&[(0, vec![text_annotation(false, 1, "Impossible placement")])]));
    b.annotated_game(empty, ann);
    b.write_to(&temp);
    for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let mut buf = GameBuf::new();
        let pgn = db.game_pgn_with(1, &mut buf, true).unwrap();
        for phrase in ["Game before note", "Past before note", "Past after note"] {
            assert_eq!(pgn.matches(phrase).count(), 1, "{phrase}: {pgn}");
        }
        assert_eq!(pgn.matches("Training at unusual position").count(), 2, "{pgn}");
        assert!(db.game_pgn_with(2, &mut buf, true).is_err());
    }
}

#[test]
fn sparse_comments_survive_unannotated_moves_and_past_end_attachment() {
    use cbvault_format::file::ReadMode;
    let temp = TempDb::create("v2_sparse_notes");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let offset = builder.moves(1, &words(&mut board, "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6"));
    let content = annotations(&[
        (0, vec![text_annotation(false, 1, "First note")]),
        (4, vec![text_annotation(false, 1, "Later note")]),
        (8, vec![text_annotation(false, 1, "Past the final move")]),
    ]);
    let ann_offset = builder.annotations(&content);
    builder.annotated_game(offset, ann_offset);
    builder.write_to(&temp);
    let mut reference = None;
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let mut buf = GameBuf::new();
        for _ in 0..3 {
            let pgn = db.game_pgn_with(1, &mut buf, true).unwrap();
            let text = pgn.trim_end().lines().last().unwrap();
            let first = text.find("First note").unwrap();
            let later = text.find("Later note").unwrap();
            let past = text.find("Past the final move").unwrap();
            assert!(first < later && later < past && text.find("Nf6").unwrap() < past, "{pgn}");
            if let Some(expected) = &reference {
                assert_eq!(&pgn, expected);
            } else {
                reference = Some(pgn);
            }
            assert!(!db.game_pgn_with(1, &mut buf, false).unwrap().contains("note"));
        }
    }
}
