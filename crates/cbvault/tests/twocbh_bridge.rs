//! Integration tests for reading 2CBH databases through `cbvault::bridge`.

use cbvault::bridge::{Database, GameBuf, GameSink, Generation, for_each_game};
use cbvault_fixtures::TempDb;
use cbvault_fixtures::twocbh::{Builder, set_elos, set_entities, words};
use gigachess::Board;

struct Collector {
    games: Vec<(u32, String, String, usize)>, // (id, white, black, ply_count)
    failed: Vec<u32>,
}

impl Collector {
    fn new() -> Self {
        Self { games: Vec::new(), failed: Vec::new() }
    }
}

impl GameSink for Collector {
    fn game(&mut self, game: cbvault::bridge::GameRef<'_>) {
        self.games.push((game.id, game.white.to_string(), game.black.to_string(), game.moves.len()));
    }

    fn failed(&mut self, id: u32, _error: &cbvault::bridge::Error) {
        self.failed.push(id);
    }
}

#[test]
fn explicit_generation_survives_parallel_export_and_verify_with_both_stems() {
    let temp = TempDb::create("v2_explicit_parallel_generation_selection");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let offset = builder.moves(1, &words(&mut board, "e2e4 e7e5"));
    builder.game(offset);
    builder.write_to(&temp);

    // An incomplete classic sibling is enough to expose accidental
    // extension stripping: explicit v2 must still work, and bare is ambiguous.
    let classic = temp.base().with_extension("cbh");
    std::fs::write(&classic, b"classic sibling").unwrap();
    let v2 = temp.base().with_extension("2cbh");

    let mut output = Vec::new();
    let (exported, failures) = cbvault::pgn::parallel::export_span_report(&v2, &mut output, 1, 2, 10, 1, 0).unwrap();
    assert_eq!(exported.games, 1);
    assert_eq!(exported.failures, 0);
    assert!(failures.is_empty());
    assert!(String::from_utf8(output).unwrap().contains("1. e4 e5"));

    let (verified, failures) = cbvault::replay::verify_parallel(&v2, 1, 2, 10).unwrap();
    assert_eq!(verified.games, 1);
    assert_eq!(verified.failures, 0);
    assert!(failures.is_empty());

    assert!(cbvault::replay::verify_parallel(&temp.base(), 1, 2, 10).is_err());
    assert!(cbvault::pgn::parallel::export_span_report(&temp.base(), &mut Vec::new(), 1, 2, 10, 1, 0).is_err());
    assert!(cbvault::replay::verify_parallel(&classic, 1, 2, 10).is_err());
    assert!(cbvault::pgn::parallel::export_span_report(&classic, &mut Vec::new(), 1, 2, 10, 1, 0).is_err());
}

#[test]
fn test_2cbh_bridge_read_and_pgn() {
    let temp = TempDb::create("twocbh_bridge_test");
    let mut builder = Builder::new();

    let p1 = builder.player("Kasparov", "Garry");
    let p2 = builder.player("Deep Blue", "");
    let tour = builder.tournament("Man vs Machine", "Philadelphia", 19960210);

    // Game 1: 1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 c7c5 g1f3 d7d6 d2d4 c5d4 f3d4 g8f6 b1c3 a7a6");
    let moves_offset = builder.moves(1, &move_words);

    let g1 = builder.game(moves_offset);
    set_entities(g1, p1, p2, tour);
    set_elos(g1, 2785, 2700);

    // Add record 2: Guiding text
    builder.text(1, 1, 12);

    // Add record 3: Deleted game
    builder.deleted_game(moves_offset);

    // Add record 4: Second game (1. d4 d5 2. c4)
    let mut board2 = Board::startpos();
    let move_words2 = words(&mut board2, "d2d4 d7d5 c2c4");
    let moves_offset2 = builder.moves(4, &move_words2);
    let g4 = builder.game(moves_offset2);
    set_entities(g4, p2, p1, tour);

    builder.write_to(&temp);

    // 1. Open database through Database façade
    let db = Database::open(temp.base()).expect("2CBH database opens");
    assert_eq!(db.generation(), Generation::TwoCbh);
    assert_eq!(db.records(), 4);

    // 2. Walk headers
    let mut headers = db.headers();
    let mut seen_ids = Vec::new();
    for h in headers.by_ref() {
        let h = h.expect("valid header");
        seen_ids.push(h.id);
    }
    // Only games (1 and 4) are yielded by Headers iterator; texts and deleted are skipped
    assert_eq!(seen_ids, vec![1, 4]);
    assert_eq!(headers.stats().games, 2);
    assert_eq!(headers.stats().texts, 1);
    assert_eq!(headers.stats().deleted, 1);

    for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let names: Vec<_> = db
            .headers()
            .map(|h| {
                let h = h.unwrap();
                (
                    h.id,
                    h.white.last_text().into_owned(),
                    h.white.first_text().into_owned(),
                    h.black.last_text().into_owned(),
                    h.event.last_text().into_owned(),
                    h.site.last_text().into_owned(),
                )
            })
            .collect();
        assert_eq!(
            names,
            vec![
                (
                    1,
                    "Kasparov".into(),
                    "Garry".into(),
                    "Deep Blue".into(),
                    "Man vs Machine".into(),
                    "Philadelphia".into()
                ),
                (4, "Deep Blue".into(), "".into(), "Kasparov".into(), "Man vs Machine".into(), "Philadelphia".into())
            ]
        );
        assert_eq!(db.game_count().unwrap(), 2);
    }

    // 3. Read single game
    let mut buf = GameBuf::new();
    let game1 = db.game(1, &mut buf).expect("game 1 reads");
    assert_eq!(game1.id, 1);
    assert_eq!(game1.white, "Kasparov, Garry");
    assert_eq!(game1.black, "Deep Blue");
    assert_eq!(game1.event, "Man vs Machine");
    assert_eq!(game1.site, "Philadelphia");
    assert_eq!(game1.moves.len(), 10);

    let mut keyed = GameBuf::with_capacity(256);
    keyed.set_wants(true, false);
    for id in [1, 4] {
        let a = db.game_with(id, &mut buf, false).unwrap();
        let b = db.game_with(id, &mut keyed, false).unwrap();
        assert_eq!(a.moves, b.moves);
        assert_eq!(a.start_fen, b.start_fen);
        assert_eq!(a.start_chess960, b.start_chess960);
        assert!(a.keys.is_empty());
        assert_eq!(b.keys.len(), b.moves.len() + 1);
    }

    // 4. Export single game PGN
    let pgn1 = db.game_pgn(1, &mut buf).expect("game 1 exports to PGN");
    assert!(pgn1.contains("[White \"Kasparov, Garry\"]"), "{pgn1}");
    assert!(pgn1.contains("[Black \"Deep Blue\"]"), "{pgn1}");
    assert!(pgn1.contains("[Event \"Man vs Machine\"]"), "{pgn1}");
    assert!(pgn1.contains("[Site \"Philadelphia\"]"), "{pgn1}");
    assert!(pgn1.contains("[WhiteElo \"2785\"]"), "{pgn1}");
    assert!(pgn1.contains("[BlackElo \"2700\"]"), "{pgn1}");
    assert!(pgn1.contains("1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6"), "{pgn1}");

    // 5. Sequential stream via for_each_game
    let mut collector = Collector::new();
    let stats = for_each_game(&db, &mut collector).expect("streaming conversion");
    assert_eq!(stats.games, 2);
    assert_eq!(collector.games.len(), 2);
    assert_eq!(collector.games[0], (1, "Kasparov, Garry".into(), "Deep Blue".into(), 10));
    assert_eq!(collector.games[1], (4, "Deep Blue".into(), "Kasparov, Garry".into(), 3));
    assert!(collector.failed.is_empty());
}

#[test]
fn test_2cbh_malformed_frame_recovery() {
    let temp = TempDb::create("twocbh_corrupt_test");
    let mut builder = Builder::new();

    // Game 1: valid moves
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 e7e5");
    let moves_offset = builder.moves(1, &move_words);
    builder.game(moves_offset);

    // Game 2: corrupted moves frame (bad checksum)
    let bad_moves = cbvault_fixtures::twocbh::corrupted_checksum_frame(2, &[0x00, 0x01, 0x02, 0x03]);
    let bad_offset = builder.move_frame_raw(&bad_moves);
    builder.game(bad_offset);

    // Game 3: valid moves
    let mut board3 = Board::startpos();
    let move_words3 = words(&mut board3, "d2d4 d7d5");
    let moves_offset3 = builder.moves(3, &move_words3);
    builder.game(moves_offset3);

    builder.write_to(&temp);

    let db = Database::open(temp.base()).expect("database opens");
    let mut collector = Collector::new();
    let stats = for_each_game(&db, &mut collector).expect("stream continues after failure");

    // Games 1 and 3 succeed; game 2 fails cleanly without panic
    assert_eq!(stats.games, 2);
    assert_eq!(stats.failures, 1);
    assert_eq!(collector.failed, vec![2]);
    assert_eq!(collector.games.len(), 2);
    assert_eq!(collector.games[0].0, 1);
    assert_eq!(collector.games[1].0, 3);
}

#[test]
fn test_twocbh_960_and_variations() {
    let temp = TempDb::create("twocbh_960_var_test");
    let mut builder = Builder::new();

    // 1. Chess960 game (position 0: BBQNNRKR)
    let mut b960 = cbvault_chess::start::start_board(&cbvault_chess::start::Start::Chess960(0)).unwrap();
    let move_words_960 = cbvault_fixtures::twocbh::words_960(&mut b960, 0, "d2d4");
    let mut c960 = Vec::new();
    c960.extend(0xfffbu16.to_le_bytes()); // START_POSITION
    c960.extend(0u16.to_le_bytes()); // Chess960 pos 0
    c960.extend(0xfffcu16.to_le_bytes()); // MOVES
    for w in move_words_960 {
        c960.extend(w.to_le_bytes());
    }
    c960.extend(0xffffu16.to_le_bytes());
    let raw_960 = cbvault_fixtures::twocbh::framed(2, &c960); // tag 2 = Chess960
    let offset_960 = builder.move_frame_raw(&raw_960);
    builder.game(offset_960);

    // 2. Variations game: 1. e4 e5 (1... c5) 2. Nf3
    let mut b0 = Board::startpos();
    let w_e4 = words(&mut b0, "e2e4")[0];
    let mut b1 = b0;
    let w_e5 = words(&mut b1, "e7e5")[0];
    let w_nf3 = words(&mut b1, "g1f3")[0];
    let mut b_alt = b0;
    let w_c5 = words(&mut b_alt, "c7c5")[0];

    let mut c_var = Vec::new();
    c_var.extend(0xfffcu16.to_le_bytes()); // MOVES
    c_var.extend(w_e4.to_le_bytes());
    c_var.extend(w_e5.to_le_bytes());
    c_var.extend(0xfffdu16.to_le_bytes()); // ALTERNATIVE on e5
    c_var.extend(w_nf3.to_le_bytes()); // continues main line
    c_var.extend(0xffffu16.to_le_bytes()); // END_OF_LINE for main line
    c_var.extend(w_c5.to_le_bytes()); // alternative c5
    c_var.extend(0xffffu16.to_le_bytes()); // END_OF_LINE for c5
    let raw_var = cbvault_fixtures::twocbh::framed(1, &c_var);
    let offset_var = builder.move_frame_raw(&raw_var);
    builder.game(offset_var);

    builder.write_to(&temp);

    let db = Database::open(temp.base()).expect("database opens");
    assert_eq!(db.records(), 2);

    let mut buf = GameBuf::new();

    // Verify game 1 (Chess960)
    let g1 = db.game(1, &mut buf).expect("read 960 game");
    assert_eq!(g1.moves.len(), 1);
    assert!(g1.start_fen.is_some(), "Chess960 game has start FEN");
    let pgn1 = db.game_pgn(1, &mut buf).expect("export 960 PGN");
    assert!(pgn1.contains("[SetUp \"1\"]"), "{pgn1}");
    assert!(pgn1.contains("[Variant \"Chess960\"]") || pgn1.contains("[FEN "), "{pgn1}");

    // Verify game 2 (Variations)
    let g2 = db.game(2, &mut buf).expect("read variation game");
    assert_eq!(g2.moves.len(), 3); // Main line: 1. e4 e5 2. Nf3
    let pgn2 = db.game_pgn(2, &mut buf).expect("export variation PGN");
    assert!(pgn2.contains("1. e4 e5 (1... c5) 2. Nf3"), "{pgn2}");
}

#[test]
fn test_twocbh_analysis_record_recipe_6_1() {
    let temp = TempDb::create("twocbh_analysis_test");
    let mut builder = Builder::new();

    let author_id = builder.player("Kasparov", "Garry");
    let title_id = builder.tag("Scotch Game Analysis");

    // 4 plies: 1. e4 e5 2. Nf3 Nc6
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 e7e5 g1f3 b8c6");
    let moves_offset = builder.moves(1, &move_words);

    let packed_date = (2024u32 << 9) | (11u32 << 5) | 5u32;
    builder.analysis_full(title_id, author_id, moves_offset, packed_date, 4);

    builder.write_to(&temp);

    let db = Database::open(temp.base()).expect("database opens");
    assert_eq!(db.records(), 1);

    let mut buf = GameBuf::new();
    let game = db.game(1, &mut buf).expect("read analysis record");
    assert_eq!(game.id, 1);
    assert_eq!(game.analysis_title, "Scotch Game Analysis");
    assert_eq!(game.analysis_author, "Kasparov, Garry");
    assert!(game.event.is_empty() && game.white.is_empty());
    assert_eq!(game.moves.len(), 4);
    assert_eq!(game.header.played_date().year(), 2024);
    assert_eq!(game.header.played_date().month(), 11);
    assert_eq!(game.header.played_date().day(), 5);

    let pgn = db.game_pgn(1, &mut buf).expect("export analysis PGN");
    assert!(pgn.contains("[Event \"?\"]"), "{pgn}");
    assert!(pgn.contains("[Date \"2024.11.05\"]"), "{pgn}");
    assert!(pgn.contains("1. e4 e5 2. Nf3 Nc6"), "{pgn}");
}

#[test]
fn test_twocbh_results_and_tournament_types() {
    let temp = TempDb::create("twocbh_results_test");
    let mut builder = Builder::new();

    let p1 = builder.player("Carlsen", "Magnus");
    let p2 = builder.player("Nakamura", "Hikaru");
    let blitz_tour = builder.tournament_with_type("World Blitz", "Samarkand", 20231230, 0x20);

    // Moves: 1. e4 e5
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 e7e5");
    let moves_offset = builder.moves(1, &move_words);

    // Game 1: result 3 -> *
    let g1 = builder.game(moves_offset);
    set_entities(g1, p1, p2, blitz_tour);
    g1[0x58] = 3;

    // Game 2: result 1 -> 1/2-1/2
    let g2 = builder.game(moves_offset);
    set_entities(g2, p1, p2, blitz_tour);
    g2[0x58] = 1;

    // Game 3: result 2 -> 1-0
    let g3 = builder.game(moves_offset);
    set_entities(g3, p1, p2, blitz_tour);
    g3[0x58] = 2;

    // Game 4: result 0 -> 0-1
    let g4 = builder.game(moves_offset);
    set_entities(g4, p1, p2, blitz_tour);
    g4[0x58] = 0;

    builder.write_to(&temp);

    let db = Database::open(temp.base()).expect("database opens");
    assert_eq!(db.records(), 4);

    let mut buf = GameBuf::new();

    let r1 = db.game(1, &mut buf).unwrap();
    assert_eq!(r1.header.result(), cbvault_format::game::GameResult::Line);
    let pgn1 = db.game_pgn(1, &mut buf).unwrap();
    assert!(pgn1.contains("[Result \"*\"]"), "{pgn1}");

    let r2 = db.game(2, &mut buf).unwrap();
    assert_eq!(r2.header.result(), cbvault_format::game::GameResult::Draw);
    let pgn2 = db.game_pgn(2, &mut buf).unwrap();
    assert!(pgn2.contains("[Result \"1/2-1/2\"]"), "{pgn2}");

    let r3 = db.game(3, &mut buf).unwrap();
    assert_eq!(r3.header.result(), cbvault_format::game::GameResult::WhiteWins);
    let pgn3 = db.game_pgn(3, &mut buf).unwrap();
    assert!(pgn3.contains("[Result \"1-0\"]"), "{pgn3}");

    let r4 = db.game(4, &mut buf).unwrap();
    assert_eq!(r4.header.result(), cbvault_format::game::GameResult::BlackWins);
    let pgn4 = db.game_pgn(4, &mut buf).unwrap();
    assert!(pgn4.contains("[Result \"0-1\"]"), "{pgn4}");

    // Check tournament entity
    let entities = db.entity_source().as_twocbh().unwrap();
    let tour = entities.tournament(blitz_tour).unwrap().unwrap();
    assert_eq!(tour.title, "World Blitz");
    assert_eq!(tour.place, "Samarkand");
    assert!(tour.is_blitz());
    assert!(!tour.is_rapid());
    assert!(!tour.is_correspondence());
}

#[test]
fn explicitly_selected_v2_member_wins_over_same_stem_classic_file() {
    let temp = TempDb::create("v2_explicit_generation");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let w = words(&mut board, "e2e4 e7e5");
    let at = builder.moves(1, &w);
    builder.game(at);
    builder.write_to(&temp);

    // An unrelated classic header with the identical basename must never
    // redirect an explicitly selected .2cbh or .2lid source to classic.
    std::fs::write(temp.base().with_extension("cbh"), b"classic header present").unwrap();

    for ext in ["2cbh", "2cbg", "2cba", "2lid"] {
        let path = temp.base().with_extension(ext);
        assert_eq!(cbvault::bridge::generation_of(&path), Generation::TwoCbh);
        assert_eq!(Database::open(&path).unwrap().generation(), Generation::TwoCbh);
    }
    assert_eq!(cbvault::bridge::generation_of(temp.base().with_extension("cbh")), Generation::Classic);
    assert_eq!(
        cbvault::bridge::generation_of(temp.base()),
        Generation::Unknown,
        "ambiguous extensionless names must not guess"
    );
    assert!(Database::open(temp.base()).is_err());
}

#[test]
fn twocbh_position_search_replays_v2_words_not_classic_cbg_framing() {
    use cbvault::bridge::{PositionQuery, for_each_position_key};

    let temp = TempDb::create("v2_position_search");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let encoded = words(&mut board, "e2e4 e7e5 g1f3");
    let at = builder.moves(1, &encoded);
    builder.game(at);
    builder.write_to(&temp);

    let mut expected_board = Board::startpos();
    words(&mut expected_board, "e2e4");
    let want = expected_board.zobrist();

    let db = Database::open(temp.base()).unwrap();
    let mut hits = Vec::new();
    let result = for_each_position_key(&db, &PositionQuery::of(want), 2, |hit| hits.push(hit)).unwrap();
    assert_eq!(result.failures, 0);
    assert_eq!(result.games, 1);
    assert!(result.complete);
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].game, hits[0].ply, hits[0].key), (1, 1, want));

    let cancel = || true;
    let mut cancelled_hits = Vec::new();
    let stats =
        for_each_position_key(&db, &PositionQuery::of(want).cancel_with(&cancel), 2, |hit| cancelled_hits.push(hit))
            .unwrap();
    assert!(!stats.complete);
    assert!(cancelled_hits.is_empty());
}

#[test]
fn twocbh_tag_scan_and_owned_names_use_v2_headers_and_lid() {
    use cbvault::bridge::{Filter, scan};
    use cbvault_format::game::GameResult;

    let temp = TempDb::create("v2_tag_scan");
    let mut builder = Builder::new();
    let white = builder.player("Carlsen", "Magnus");
    let black = builder.player("Nakamura", "Hikaru");
    let event = builder.tournament("World Blitz", "Samarkand", 20231230);
    let mut b = Board::startpos();
    let encoded = words(&mut b, "d2d4 d7d5");
    let offset = builder.moves(1, &encoded);
    let g = builder.game(offset);
    set_entities(g, white, black, event);
    set_elos(g, 2800, 2700);
    builder.write_to(&temp);

    let db = Database::open(temp.base()).unwrap();
    let named = scan(&db, &Filter::player(u32::try_from(white).unwrap()), 2).unwrap();
    assert_eq!(named.ids(), vec![1]);
    assert_eq!(named.matches()[0].header.white(), white);
    assert_eq!(named.matches()[0].white.last(), b"Carlsen");
    let mut name = String::new();
    named.matches()[0].white.push_text(&mut name);
    assert_eq!(name, "Carlsen, Magnus");

    assert_eq!(scan(&db, &Filter::WhiteEloAtLeast(2799), 1).unwrap().ids(), vec![1]);
    assert_eq!(scan(&db, &Filter::BlackEloAtLeast(2799), 1).unwrap().len(), 0);
    assert_eq!(scan(&db, &Filter::Result(GameResult::WhiteWins), 1).unwrap().ids(), vec![1]);
}

#[test]
fn v2_unified_header_and_entity_sources_are_safe_and_typed() {
    use cbvault::bridge::HeaderSource;

    let temp = TempDb::create("v2_typed_header_entity_sources");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4"));
    builder.game(at);
    builder.write_to(&temp);

    let db = Database::open(temp.base()).unwrap();
    assert!(db.header_source().as_classic().is_none());
    assert!(db.entity_source().as_classic().is_none());
    match db.header_source() {
        HeaderSource::TwoCbh(h) => assert_eq!(h.games(), 1),
        HeaderSource::Classic(_) => panic!("2CBH must not be presented as classic headers"),
    }
    assert!(db.entity_source().as_twocbh().is_some());
}

#[test]
fn reused_pgn_writer_matches_fresh_across_games_and_modes() {
    let temp = TempDb::create("v2_reused_pgn_writer");
    let mut builder = Builder::new();
    let white = builder.player("Carlsen", "Magnus");
    let black = builder.player("Nakamura", "Hikaru");
    let event = builder.tournament("World Blitz", "Samarkand", 20231230);
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4 e7e5 g1f3"));
    set_entities(builder.game(at), white, black, event);
    let mut board = Board::startpos();
    let at = builder.moves(2, &words(&mut board, "d2d4 d7d5"));
    set_entities(builder.game(at), black, white, event);
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    let mut reused = GameBuf::new();
    for (id, annotations) in [(1, true), (2, false), (1, false), (2, true), (1, true)] {
        let expected = db.game_pgn_with(id, &mut GameBuf::new(), annotations).unwrap();
        assert_eq!(db.game_pgn_with(id, &mut reused, annotations).unwrap(), expected);
    }
}

#[test]
fn v2_id_only_scan_matches_named_scan_across_batches() {
    use cbvault::bridge::{Filter, scan_ids_range, scan_range};
    let temp = TempDb::create("v2_idscan");
    let mut builder = Builder::new();
    let white = builder.player("Carlsen", "Magnus");
    let black = builder.player("Nakamura", "Hikaru");
    let event = builder.tournament("World Blitz", "Samarkand", 20231230);
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4"));
    for i in 0..17000 {
        let g = builder.game(at);
        set_entities(g, white, black, event);
        set_elos(g, if i % 3 == 0 { 2800 } else { 1600 }, 1800);
        if i % 7 == 0 {
            g[0] |= 0x80;
        }
    }
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    for filter in [
        Filter::All,
        Filter::WhiteEloAtLeast(2000),
        Filter::WhiteEloAtLeast(3100),
        Filter::WhiteEloAtLeast(2000).and(Filter::BlackEloAtLeast(1800)),
        Filter::BlackEloAtLeast(1800).and(Filter::WhiteEloAtLeast(2000)),
    ] {
        let full = cbvault::bridge::scan_ids(&db, &filter, 1).unwrap();
        let generic = Filter::All.and(filter.clone());
        assert_eq!(full.ids(), cbvault::bridge::scan_ids(&db, &generic, 1).unwrap().ids());
        for threads in [1, 4] {
            let ctx = cbvault::bridge::SearchContext::new(threads).unwrap();
            let plan = ctx.prepare_id_pages(&db, &filter).unwrap();
            for (offset, limit) in [
                (0, 0),
                (0, 50),
                (8150, 200),
                (full.ids().len().saturating_sub(10) as u64, 50),
                (u64::MAX, 50),
                (0, 20000),
            ] {
                let page = ctx.scan_id_page(&db, &filter, offset, limit).unwrap();
                assert_eq!(page, plan.page(offset, limit).unwrap());
                let start = offset.min(full.ids().len() as u64) as usize;
                let end = start.saturating_add(limit).min(full.ids().len());
                assert_eq!(page.ids(), &full.ids()[start..end]);
                assert_eq!(page.stats().matches, full.stats().matches);
                assert_eq!(page.stats().records, full.stats().records);
                assert_eq!(page.offset(), offset);
            }
        }
        for threads in [1, 2, 4] {
            let want = scan_range(&db, 3, 16999, &filter, threads).unwrap();
            let got = scan_ids_range(&db, 3, 16999, &filter, threads).unwrap();
            assert_eq!(got.ids(), want.ids());
            assert_eq!(got.stats(), want.stats());
        }
    }
}

#[test]
fn reusable_search_context_matches_standalone_queries() {
    use cbvault::bridge::{Filter, PositionQuery, SearchContext, for_each_position_key, scan_ids_range};
    let temp = TempDb::create("reusable_search");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4 e7e5"));
    for _ in 0..17000 {
        builder.game(at);
    }
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    for threads in [1, 2, 4] {
        let ctx = SearchContext::new(threads).unwrap();
        for filter in [Filter::All, Filter::EloAtLeast(2000), Filter::All] {
            assert_eq!(
                ctx.scan_ids_range(&db, 3, 16999, &filter).unwrap(),
                scan_ids_range(&db, 3, 16999, &filter, threads).unwrap()
            );
        }
        let q = PositionQuery::of(Board::startpos().zobrist());
        let mut old = Vec::new();
        let mut new = Vec::new();
        let a = for_each_position_key(&db, &q, threads, |h| old.push(h)).unwrap();
        let b = ctx.for_each_position_key(&db, &q, |h| new.push(h)).unwrap();
        assert_eq!(a, b);
        assert_eq!(old, new);
    }
}

#[test]
fn position_callback_cancel_is_bounded_and_exact_v2() {
    use cbvault::bridge::{PositionQuery, SearchContext};
    use std::sync::atomic::{AtomicBool, Ordering};
    let temp = TempDb::create("v2_callback_cancel");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4 e7e5"));
    for _ in 0..20000 {
        builder.game(at);
    }
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    for threads in [1, 2, 4] {
        let ctx = SearchContext::new(threads).unwrap();
        let flag = AtomicBool::new(false);
        let cancel = || flag.load(Ordering::Relaxed);
        let mut hits = Vec::new();
        let stats = ctx
            .for_each_position_key(&db, &PositionQuery::of(Board::startpos().zobrist()).cancel_with(&cancel), |h| {
                hits.push(h);
                if hits.len() == 13 {
                    flag.store(true, Ordering::Relaxed);
                }
            })
            .unwrap();
        assert!(!stats.complete);
        assert_eq!(stats.hits, 13);
        assert!(stats.games <= 2048 * threads as u64);
        assert_eq!(hits.iter().map(|h| h.game).collect::<Vec<_>>(), (1..=13).collect::<Vec<_>>());
    }
}

#[test]
fn v2_continuous_stream_is_ordered_and_cancelled_at_exact_prefix() {
    use cbvault::bridge::{GameRef, GameSink, convert_parallel};
    struct Sink {
        ids: Vec<u32>,
        stop: usize,
        keys: u64,
    }
    impl GameSink for Sink {
        fn wants_keys(&self) -> bool {
            true
        }
        fn cancelled(&self) -> bool {
            self.ids.len() >= self.stop
        }
        fn game(&mut self, g: GameRef<'_>) {
            self.ids.push(g.id);
            self.keys += g.keys.len() as u64;
            assert_eq!(g.keys.len(), g.moves.len() + 1);
        }
        fn failed(&mut self, id: u32, e: &cbvault::bridge::Error) {
            panic!("unexpected failed game {id}: {e}");
        }
    }
    let temp = TempDb::create("v2_continuous_stream");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4 e7e5 g1f3"));
    for _ in 0..128 {
        builder.game(at);
    }
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    for threads in [2, 4, 8] {
        for batch in [1, 7, 32] {
            let mut sink = Sink { ids: Vec::new(), stop: usize::MAX, keys: 0 };
            let stats = convert_parallel(&db, &mut sink, threads, batch).unwrap();
            assert!(stats.complete);
            assert_eq!(sink.ids, (1..=128).collect::<Vec<_>>());
            assert_eq!(stats.keys, 512);
            for stop in [0, 1, 13, 63] {
                let mut sink = Sink { ids: Vec::new(), stop, keys: 0 };
                let stats = convert_parallel(&db, &mut sink, threads, batch).unwrap();
                assert!(!stats.complete);
                assert_eq!(sink.ids, (1..=stop as u32).collect::<Vec<_>>());
                assert_eq!(stats.games, stop as u64);
                assert_eq!(stats.keys, stop as u64 * 4);
            }
        }
    }
}

#[test]
fn direct_position_search_discards_hits_from_a_corrupt_game() {
    use cbvault::bridge::{PositionQuery, for_each_position_key};
    let temp = TempDb::create("direct_position_rollback");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let valid = words(&mut board, "e2e4");
    let mut invalid = valid.clone();
    invalid.push(valid[0]); // Repeat White's move on Black's turn.
    let bad = builder.moves(1, &invalid);
    let good = builder.moves(1, &valid);
    builder.game(bad);
    builder.game(good);
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    for key in [Board::startpos().zobrist(), board.zobrist()] {
        let mut hits = Vec::new();
        let result = for_each_position_key(&db, &PositionQuery::of(key), 2, |h| hits.push(h)).unwrap();
        assert!(result.complete);
        assert_eq!(result.failures, 1);
        assert_eq!(result.games, 1);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].game, 2);
    }
}

#[test]
fn v2_header_windows_preserve_named_results_across_boundaries() {
    use cbvault::bridge::{Filter, scan_range};
    let temp = TempDb::create("v2_header_windows");
    let mut builder = Builder::new();
    let white = builder.player("Юрьев", "Éric");
    let black = builder.player("Nakamura", "Hikaru");
    let event = builder.tournament("World Blitz", "Samarkand", 20231230);
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4 e7e5"));
    for id in 1..=17001 {
        let h = builder.game(at);
        set_entities(h, white, black, event);
        set_elos(h, 2700, 2600);
        if id % 7 == 0 {
            h[0] |= 0x80;
        }
    }
    builder.write_to(&temp);
    for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let expected: Vec<_> = (3..=17000).filter(|id| id % 7 != 0).collect();
        for threads in [1, 4] {
            let got = scan_range(&db, 3, 17000, &Filter::All, threads).unwrap();
            let plan = cbvault::bridge::IdPagePlan::new(&db, &Filter::All, threads).unwrap();
            let full = cbvault::bridge::scan(&db, &Filter::All, threads).unwrap();
            for (offset, limit) in [(0, 0), (0, 100), (8190, 100), (15000, 500), (20000, 100)] {
                let page = plan.metadata_page(offset as u64, limit).unwrap();
                let start = offset.min(full.len());
                let end = (start + limit).min(full.len());
                assert_eq!(page.stats().matches, full.len() as u64);
                assert_eq!(page.offset(), offset as u64);
                assert_eq!(page.matches().len(), end - start);
                for (x, y) in page.matches().iter().zip(&full.matches()[start..end]) {
                    assert_eq!(x.id, y.id);
                    assert_eq!(x.header.bytes(), y.header.bytes());
                    assert_eq!(x.white, y.white);
                    assert_eq!(x.black, y.black);
                    assert_eq!(x.event, y.event);
                }
            }
            assert_eq!(got.ids(), expected);
            if mode == cbvault::bridge::ReadMode::Positioned {
                let first = &got.matches()[0];
                let second = &got.matches()[1];
                assert_eq!(first.white.last().as_ptr(), second.white.last().as_ptr());
                assert_eq!(first.event.last().as_ptr(), second.event.last().as_ptr());
            }
            for m in got.matches() {
                assert_eq!(m.header.bytes(), db.header_ref(m.id).unwrap().bytes());
                assert_eq!(m.white.last(), "Юрьев".as_bytes());
                assert_eq!(m.white.first(), "Éric".as_bytes());
                assert_eq!(m.black.last(), b"Nakamura");
                assert_eq!(m.event.last(), b"World Blitz");
            }
            assert!(scan_range(&db, 17002, 17003, &Filter::All, threads).unwrap().is_empty());
        }
    }
}

#[test]
fn v2_early_stop_predicate_sees_current_hash_and_checkers() {
    use cbvault::bridge::{Flow, PositionQuery, for_each_position_key};
    let temp = TempDb::create("v2_predicate_caches");
    let mut builder = Builder::new();
    let mut board = Board::startpos();
    let at = builder.moves(1, &words(&mut board, "e2e4 f7f6 d1h5"));
    builder.game(at);
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    let predicate = |board: &Board| {
        let rebuilt = gigachess::fen::parse_fen(&board.to_fen()).unwrap();
        assert_eq!(board.zobrist(), rebuilt.zobrist());
        assert_eq!(board.checkers_bb(), rebuilt.checkers_bb());
        Flow::Continue
    };
    let seg = cbvault_format::twocbh::Segment::open(temp.base().with_extension("2cbg")).unwrap();
    let frame = seg.record_at(at as u64).unwrap();
    let game = cbvault_format::twocbh::moves::GameMoves::from_record(seg.path(), frame.record()).unwrap();
    let mut buf = GameBuf::new();
    buf.set_wants(false, false);
    assert!(buf.walk_v2_with(1, at as u64, &game, Some(&predicate)).unwrap());
    assert!(buf.keys().is_empty());
    assert_eq!(buf.moves().len(), 3);
    let mut hits = Vec::new();
    let result = for_each_position_key(&db, &PositionQuery::of(board.zobrist()).early_stop_with(&predicate), 4, |h| {
        hits.push(h)
    })
    .unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].ply, 3);
    assert_eq!(result.failures, 0);
    assert_eq!(result.plies, 3);
}

#[test]
fn full_width_entity_ids_never_alias_low_32_bits() {
    use cbvault::bridge::{EntityIdSet, Filter, PlayerSide, ReadMode, scan_ids};
    let temp = TempDb::create("v2_full_width_entity_filters");
    let mut builder = Builder::new();
    let at = builder.moves(1, &words(&mut Board::startpos(), "e2e4"));
    let high = i64::from(u32::MAX) + 42;
    let low = high & i64::from(u32::MAX);
    for id in [low, high, -1] {
        let h = builder.game(at);
        set_entities(h, id, 0, id);
    }
    builder.write_to(&temp);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let get = |f| scan_ids(&db, &f, 4).unwrap().into_ids();
        assert_eq!(get(Filter::player(high)), vec![2]);
        assert_eq!(get(Filter::players(PlayerSide::White, [low, high])), vec![1, 2]);
        assert_eq!(get(Filter::Tournament(EntityIdSet::from_ids([high]))), vec![2]);
        assert!(get(Filter::players(PlayerSide::Either, [-1])).is_empty());
    }
}
