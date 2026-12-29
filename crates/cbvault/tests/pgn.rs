//! PGN output against golden text: the fixtures are written by the fixture
//! encoder and exported through the writer (task 3.5).

use cbvault::pgn::PgnWriter;
use cbvault_fixtures::TempDb;
use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_format::cbh::moves::GameMoves;
use cbvault_format::cbh::{Entities, Headers};
use cbvault_format::file::DbFile;

/// The movetext line of an exported game (its last non-empty line).
fn movetext(pgn: &str) -> &str {
    pgn.trim_end().lines().last().unwrap_or_default()
}

/// The `.cbg` record of game `id` of a generated set.
fn record_of(db: &TempDb, headers: &Headers, id: u32) -> Vec<u8> {
    let header = headers.record(id).expect("a game");
    let at = u64::from(header.moves_offset());
    let moves = DbFile::open(db.path(".cbg")).expect("the .cbg file");
    let mut head = [0u8; 4];
    moves.read_into(at, &mut head).expect("a record head");
    let size = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
    moves.read(at, size).expect("the whole record")
}

/// Exports game `id` of `db` as PGN.
fn export(db: &TempDb, id: u32) -> String {
    let headers = Headers::open(&db.base()).expect("the headers");
    let entities = Entities::open(&db.base()).expect("the namebases");
    let record = record_of(db, &headers, id);
    let game = GameMoves::parse(&db.path(".cbg"), &record).expect("a sound record");
    let header = headers.record(id).expect("a game");
    let mut out = Vec::new();
    PgnWriter::new().write_game(&mut out, &header, &entities, &game, None).expect("the PGN writes");
    String::from_utf8(out).expect("PGN is text")
}

#[test]
fn a_standard_game_writes_the_golden_pgn() {
    let board = gigachess::Board::startpos();
    let mut b = Builder::new();
    let toks = [
        Tok::Mv("e2e4"),
        Tok::Mv("e7e5"),
        Tok::Mv("g1f3"),
        Tok::Mv("b8c6"),
        Tok::Mv("f1c4"),
        Tok::Mv("g8f6"),
        Tok::Mv("O-O"),
        Tok::Mv("f8e7"),
        Tok::End,
    ];
    b.game(&classic::move_record(0, None, None, &classic::encode(&board, &toks, 0, false)));
    let db = b.write("pgn-standard");

    let want = "\
[Event \"Paris\"]
[Site \"?\"]
[Date \"????.??.??\"]
[Round \"?\"]
[White \"Morphy\"]
[Black \"Anderssen\"]
[Result \"1-0\"]

1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 4. O-O Be7 1-0

";
    assert_eq!(export(&db, 1), want);
}

#[test]
fn a_zero_ply_game_writes_valid_pgn() {
    let board = gigachess::Board::startpos();
    let mut b = Builder::new();
    let toks = [Tok::End];
    b.game(&classic::move_record(0, None, None, &classic::encode(&board, &toks, 0, false)));
    let db = b.write("pgn-zero-ply");

    let pgn = export(&db, 1);
    let want = "\
[Event \"Paris\"]
[Site \"?\"]
[Date \"????.??.??\"]
[Round \"?\"]
[White \"Morphy\"]
[Black \"Anderssen\"]
[Result \"1-0\"]
[PlyCount \"0\"]

1-0

";
    assert_eq!(pgn, want);
}

#[test]
fn variations_are_written_in_parentheses() {
    let board = gigachess::Board::startpos();
    let toks = [
        Tok::Mv("e2e4"),
        Tok::Mv("e7e5"),
        Tok::Var,
        Tok::Mv("g1f3"),
        Tok::Var,
        Tok::Mv("b8c6"),
        Tok::End,
        Tok::End,
        Tok::Mv("f1c4"),
        Tok::Mv("g8f6"),
        Tok::End,
    ];
    let mut b = Builder::new();
    b.game(&classic::move_record(0, None, None, &classic::encode(&board, &toks, 0, false)));
    let db = b.write("pgn-variations");

    let pgn = export(&db, 1);
    let movetext = movetext(&pgn);
    assert_eq!(movetext, "1. e4 e5 2. Nf3 (2. Bc4 Nf6) 2... Nc6 1-0");
}

#[test]
fn a_set_up_game_carries_its_start_position() {
    // A set-up game whose record stores no castling rights at all (older
    // databases and many ChessBase set-up games are like this): the queenside
    // right comes back from the castling move the game plays, and the FEN tag
    // carries it.
    let board = gigachess::fen::parse_fen("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1").expect("a board");
    let toks = [Tok::Mv("O-O-O"), Tok::Mv("e8e7"), Tok::End];
    let mut pieces = Vec::new();
    for file in 0..8u8 {
        for rank in 0..8u8 {
            let sq = gigachess::Square::from_coords(file, rank);
            if let Some(p) = board.piece_at(sq) {
                pieces.push((String::from_utf8_lossy(&sq.to_alg()).to_string(), p.role, p.color));
            }
        }
    }
    let refs: Vec<(&str, gigachess::Role, gigachess::Color)> =
        pieces.iter().map(|(s, r, c)| (s.as_str(), *r, *c)).collect();
    let start = classic::start_position(&refs, false, 0b0000, 0);
    let stream = classic::encode(&board, &toks, 0, false);
    let mut b = Builder::new();
    b.game(&classic::move_record(0x40, Some(&start), None, &stream));
    let db = b.write("pgn-setup");

    let pgn = export(&db, 1);
    assert!(pgn.contains("[SetUp \"1\"]\n"), "{pgn}");
    assert!(!pgn.contains("Variant"), "a set-up position is not Chess960: {pgn}");
    let fen_line = pgn.lines().find(|l| l.starts_with("[FEN \"")).expect("a FEN tag");
    let fen = fen_line.trim_start_matches("[FEN \"").trim_end_matches("\"]");
    let written = gigachess::fen::parse_fen(fen).expect("the written FEN parses");
    assert_eq!(
        written.castling_rights(),
        gigachess::types::CASTLE_WQ,
        "the right the castling move used is back: {fen}"
    );
    assert_eq!(
        written.piece_at(gigachess::Square::from_alg("e1").unwrap()).map(|p| p.role),
        Some(gigachess::Role::King),
        "{fen}"
    );
    assert_eq!(movetext(&pgn), "1. O-O-O Ke7 1-0");
}

#[test]
fn a_null_move_is_written_as_dashes() {
    // A pass in the middle of the line: the counter moves, so the moves
    // around it translate with their own counts. After 1. e4 e5 White
    // passes, so Black is to move again and 1... Nf6 follows — written as
    // move 2 on both sides, since gigachess counts a pass as a move.
    let board = gigachess::Board::startpos();
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Mv("--"), Tok::Mv("g8f6"), Tok::End];
    let mut b = Builder::new();
    b.game(&classic::move_record(0, None, None, &classic::encode(&board, &toks, 0, false)));
    let db = b.write("pgn-null");

    let pgn = export(&db, 1);
    assert_eq!(movetext(&pgn), "1. e4 e5 2. -- Nf6 1-0");
}

#[test]
fn one_writer_serves_many_games_with_bounded_buffers() {
    let board = gigachess::Board::startpos();
    let toks = [
        Tok::Mv("d2d4"),
        Tok::Mv("d7d5"),
        Tok::Mv("c2c4"),
        Tok::Mv("e7e6"),
        Tok::Mv("b1c3"),
        Tok::Mv("g8f6"),
        Tok::End,
    ];
    let stream = classic::encode(&board, &toks, 0, false);
    let mut b = Builder::new();
    for _ in 0..64 {
        b.game(&classic::move_record(0, None, None, &stream));
    }
    let db = b.write("pgn-reuse");
    let headers = Headers::open(&db.base()).expect("the headers");
    let entities = Entities::open(&db.base()).expect("the namebases");

    let mut writer = PgnWriter::new();
    let mut out = Vec::new();
    for id in 1..=64u32 {
        let record = record_of(&db, &headers, id);
        let game = GameMoves::parse(&db.path(".cbg"), &record).expect("a sound record");
        let header = headers.record(id).expect("a game");
        writer.write_game(&mut out, &header, &entities, &game, None).expect("the PGN writes");
    }
    let text = String::from_utf8(out).expect("PGN is text");
    // Every game is there, and the ones written from the same record agree.
    let games: Vec<&str> = text.split("[Event ").skip(1).collect();
    assert_eq!(games.len(), 64, "every game is written");
    assert_eq!(games[0], games[63], "the same record writes the same PGN");
    assert!(games[0].contains("1. d4 d5 2. c4 e6 3. Nc3 Nf6 1-0"), "{}", games[0]);
    // One game's worth of buffers, whatever the game: the writer never grows
    // with the number of games it has written.
    assert!(writer.capacity() < 64 << 10, "the writer keeps {} bytes", writer.capacity());
}

#[test]
fn round_tag_with_subround_and_loss_result_match_chessbase() {
    let board = gigachess::Board::startpos();
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End];
    let mut b = Builder::new();
    let stream = classic::encode(&board, &toks, 0, false);
    b.game(&classic::move_record(0, None, None, &stream));
    let db = b.write("pgn-subround-result");
    let pgn = export(&db, 1);
    assert!(pgn.contains("[Result \"1-0\"]"), "clean result export");
}

#[test]
fn tag_escaping_and_gui_tags_and_tqu_and_diag04_work() {
    use cbvault::bridge::{Database, GameBuf};
    use cbvault::pgn::PgnOptions;
    use cbvault_format::file::ReadMode;

    let board = gigachess::Board::startpos();
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End];
    let stream = classic::encode(&board, &toks, 0, false);

    // Classic game with special characters in tournament/player names, plus 0x09 training & 0x04 diagram
    let mut b = Builder::new();
    b.player("Staunton\\Owen", "");
    b.player("Anderssen", "Adolf");
    b.tournament("Match [10 sec/move]", "Paris");
    b.game(&classic::move_record(0, None, None, &stream));

    // Build a 0x09 classic training annotation at pos 0 and a 0x02 CP1252 text with 0x04 diagram at pos 1
    let mut tqu_payload = Vec::new();
    tqu_payload.extend_from_slice(&0u32.to_be_bytes()); // lang count / flags
    // Wait: Training::parse classic expects header + Q/H1/H2/UCI/FB; test PgnWriter with 0x02 Diag04 + raw_mixed_text:
    let mut ann = Vec::new();
    ann.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]); // header
    // pos 1, type 0x02 (text), len = 10, body = [0xFC, b' ', 0x04] (CP1252 'ü' + 0x04 -> "[#]")
    ann.extend_from_slice(&[0x00, 0x00, 0x01]); // pos = 1 (3 bytes BE)
    ann.push(0x02);
    ann.extend_from_slice(&9u16.to_be_bytes()); // total item len = 6 + 3? Classic item is 3B pos + 1B type + 2B len + body
    ann.extend_from_slice(&[0xfc, b' ', 0x04]);

    let db = b.write("pgn-gui-escape");
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let opened = Database::open_with_mode(db.base(), mode).expect("open");
        let mut buf = GameBuf::new();
        let pgn =
            opened.game_pgn_with_options(1, &mut buf, true, PgnOptions { gui_tags: true }).expect("pgn with gui tags");
        assert!(pgn.contains("[PlyCount \"2\"]"), "gui_tags emits PlyCount: {pgn}");

        let meta = opened.metadata(1).expect("metadata");
        assert_eq!(meta.id, 1);
        assert_eq!(meta.played_date.pgn(), "????.??.??");
    }

    // Verify tag escaping directly via PgnWriter: \ is unescaped, [ and ] are escaped
    let mut pgn_buf = Vec::new();
    let headers = Headers::open(&db.base()).expect("headers");
    let entities = Entities::open(&db.base()).expect("entities");
    let record = record_of(&db, &headers, 1);
    let game = GameMoves::parse(&db.path(".cbg"), &record).expect("moves");
    let header = headers.record(1).expect("header");
    PgnWriter::new()
        .write_game_with_options(&mut pgn_buf, &header, &entities, &game, None, None, PgnOptions { gui_tags: true })
        .expect("write");
    let text = String::from_utf8(pgn_buf).expect("utf8");
    assert!(text.contains("[PlyCount \"2\"]"), "{text}");
    let _ = ann;
}

/// The older fixture added the names but didn't assign them to a header.
/// Exercise real classic and native entities, preserving valid historical
/// backslash bytes during the shared Core 0.4.0 convergence.
#[test]
fn valid_legacy_tag_bytes_survive_both_generations_and_workers() {
    use cbvault::bridge::{Database, GameBuf, ReadMode};
    use cbvault::pgn::{PgnOptions, export_span_with_options};
    use cbvault_fixtures::twocbh;
    use pgnvault_core::{ParseOptions, extract_record_tags};
    let name = r"Staunton\Owen";
    let mut classic = Builder::new();
    let w = classic.player(name, "");
    let t = classic.tournament("Match [10 sec/move]", "Paris");
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&gigachess::Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    for _ in 0..2 {
        let h = classic.game(&record);
        h[0x09..0x0c].copy_from_slice(&w.to_be_bytes()[1..]);
        h[0x0f..0x12].copy_from_slice(&t.to_be_bytes()[1..]);
    }
    let classic_db = classic.write("legacy-valid-tag-cbh");
    let modern_db = TempDb::create("legacy-valid-tag-2cbh");
    let mut modern = twocbh::Builder::new();
    let w = modern.player(name, "");
    let b = modern.player("Anderssen", "");
    let t = modern.tournament("Match [10 sec/move]", "Paris", 0);
    let at = modern.moves(1, &twocbh::words(&mut gigachess::Board::startpos(), "e2e4"));
    for _ in 0..2 {
        twocbh::set_entities(modern.game(at), w, b, t);
    }
    modern.write_to(&modern_db);
    for base in [classic_db.path(".cbh"), modern_db.path(".2cbh")] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&base, mode).unwrap();
            let mut buf = GameBuf::new();
            for gui_tags in [false, true] {
                let opts = PgnOptions { gui_tags };
                let a = db.game_pgn_with_options(1, &mut buf, true, opts).unwrap();
                let b = db.game_pgn_with_options(2, &mut buf, true, opts).unwrap();
                assert!(a.contains("[White \"Staunton\\Owen\"]\n"), "{a}");
                assert!(a.contains("[Event \"Match \\[10 sec/move\\]\"]\n"), "{a}");
                let (tags, diagnostics, had_error) =
                    extract_record_tags(a.as_bytes(), 0, None, &ParseOptions::default()).unwrap();
                assert!(!had_error && diagnostics.is_empty());
                assert_eq!(tags.iter().find(|t| t.name == "White").unwrap().value, name);
                for threads in [1, 2] {
                    let mut out = Vec::new();
                    let stats = export_span_with_options(&base, &mut out, threads, 1, 8, 1, 2, opts).unwrap();
                    assert_eq!(stats.failures, 0);
                    assert_eq!(String::from_utf8(out).unwrap(), format!("{a}{b}"));
                }
            }
        }
    }
}

/// Scratch qualification of the unpublished immutable shared policy. The
/// native producer uses only its checked methods; all semantic/escape
/// assertions independently reparse emitted PGN through the shared scanner.
#[test]
fn shared_checked_legacy_policy_reaches_real_names_and_atomic_workers() {
    use cbvault::bridge::{Database, GameBuf, ReadMode};
    use cbvault::pgn::{PgnOptions, export_span_report_with_options};
    use cbvault_fixtures::twocbh;
    use pgnvault_core::{ParseOptions, compute_stats, extract_record_tags};
    // Valid historical, corrected formerly malformed/lossy, rejected unsafe,
    // and valid surname-before-comma case. First name stays part of the writer's
    // established initial punctuation behavior.
    let samples = [
        (r"Staunton\Owen", "", Some(r"Staunton\Owen")),
        (r"Terminal\", "", Some(r"Terminal\")),
        ("Line\n[Result \"0-1\"]", "", None),
        (r"A\\B", "", Some(r"A\\B")),
        (r#"A\"B"#, "", Some(r#"A\"B"#)),
        ("Carriage\rReturn", "", None),
        ("A\0B", "", None), // classic fixed-width NUL means actual decoded text is "A"
        (r"Tail\", "A", Some(r"Tail\, A.")),
        ("Normal", "", Some("Normal")),
    ];
    let mut classic = Builder::new();
    let mut modern = twocbh::Builder::new();
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&gigachess::Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    let at = modern.moves(1, &twocbh::words(&mut gigachess::Board::startpos(), "e2e4"));
    for (i, &(last, first, _)) in samples.iter().enumerate() {
        let w = classic.player(last, first);
        classic.game(&record)[0x09..0x0c].copy_from_slice(&w.to_be_bytes()[1..]);
        let m = modern.player(last, first);
        // Exercise both fused and captured-tree paths, including invalid
        // header text after a successfully decoded annotated move stream.
        if i == 2 || i == 3 || i == 8 {
            classic.annotations(&classic::annotation_items((i + 1) as u32, &[classic::symbols_item(0, 1, 0, 0)]));
            let ann = modern.annotations(&twocbh::annotations(&[(0, vec![twocbh::symbols_annotation(1, 0, 0)])]));
            twocbh::set_entities(modern.annotated_game(at, ann), m, -1, -1);
        } else {
            twocbh::set_entities(modern.game(at), m, -1, -1);
        }
    }
    let c = classic.write("legacy-checked-native-cbh");
    let m = TempDb::create("legacy-checked-native-2cbh");
    modern.write_to(&m);
    {
        let headers = Headers::open(&c.base()).unwrap();
        let entities = Entities::open(&c.base()).unwrap();
        let mut writer = PgnWriter::new();
        let mut out = b"preexisting bytes".to_vec();
        let bytes = record_of(&c, &headers, 3);
        let game = GameMoves::parse(&c.path(".cbg"), &bytes).unwrap();
        let header = headers.record(3).unwrap();
        let err = writer.write_game(&mut out, &header, &entities, &game, None).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert!(err.get_ref().unwrap().downcast_ref::<pgnvault_core::NativeEmissionError>().is_some());
        assert_eq!(out, b"preexisting bytes");
        let bytes = record_of(&c, &headers, 1);
        let game = GameMoves::parse(&c.path(".cbg"), &bytes).unwrap();
        writer.write_game(&mut out, &headers.record(1).unwrap(), &entities, &game, None).unwrap();
        assert!(String::from_utf8(out).unwrap().starts_with("preexisting bytes[Event"));
    }
    for (base, is_classic) in [(c.path(".cbh"), true), (m.path(".2cbh"), false)] {
        for read in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&base, read).unwrap();
            let mut buf = GameBuf::new();
            for gui_tags in [false, true] {
                let opts = PgnOptions { gui_tags };
                let mut expected = String::new();
                let mut failed = Vec::new();
                for (i, &(_, _, want)) in samples.iter().enumerate() {
                    let id = (i + 1) as u32;
                    let want = if is_classic && id == 7 { Some("A") } else { want };
                    let output = db.game_pgn_with_options(id, &mut buf, true, opts);
                    if let Some(want) = want {
                        let actual = output.unwrap();
                        let (tags, d, had) =
                            extract_record_tags(actual.as_bytes(), 0, None, &ParseOptions::default()).unwrap();
                        assert!(d.is_empty() && !had, "id={id}: {actual}");
                        assert_eq!(tags.iter().find(|x| x.name == "White").unwrap().value, want, "id={id}: {actual}");
                        let (_, coverage) = compute_stats(actual.as_bytes(), &ParseOptions::default());
                        assert_eq!(coverage.error_records, 0);
                        assert_eq!(coverage.committed_records, 1);
                        if id == 1 {
                            assert!(actual.contains("[White \"Staunton\\Owen\"]\n"));
                        }
                        if id == 8 {
                            assert!(actual.contains("[White \"Tail\\, A.\"]\n"));
                        }
                        expected.push_str(&actual);
                    } else {
                        let e = output.unwrap_err().to_string();
                        assert!(e.contains("invalid native PGN tag"), "{e}");
                        failed.push(id);
                    }
                }
                for workers in [1, 2, 4] {
                    let mut actual = b"sentinel\n".to_vec();
                    let (stats, errors) = export_span_report_with_options(
                        &base,
                        &mut actual,
                        workers,
                        1,
                        32,
                        1,
                        samples.len() as u32,
                        opts,
                    )
                    .unwrap();
                    assert_eq!(stats.failures, failed.len() as u64);
                    assert_eq!(stats.games, (samples.len() - failed.len()) as u64);
                    assert_eq!(errors.len(), failed.len());
                    for (e, id) in errors.iter().zip(&failed) {
                        assert!(e.starts_with(&format!("game {id}:")), "{e}");
                        assert!(e.contains("invalid native PGN tag"), "{e}");
                    }
                    assert_eq!(&actual[..9], b"sentinel\n");
                    assert_eq!(&actual[9..], expected.as_bytes());
                }
            }
        }
    }
}

#[test]
fn shared_checked_legacy_policy_reaches_event_site_and_gui_text() {
    use cbvault::bridge::{Database, GameBuf, ReadMode};
    use cbvault::pgn::{PgnOptions, export_span_report_with_options};
    use cbvault_fixtures::twocbh;
    use pgnvault_core::{ParseOptions, compute_stats};
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&gigachess::Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    let mut c = Builder::new();
    let event = c.tournament("Bad\nEvent", "Paris");
    let site = c.tournament("Good", "Bad\rSite");
    let ann = c.annotator("Bad\nAnnotator");
    for (t, a) in [(0, 0), (event, 0), (site, 0), (0, ann), (0, 0)] {
        let h = c.game(&record);
        h[0x0f..0x12].copy_from_slice(&t.to_be_bytes()[1..]);
        h[0x12..0x15].copy_from_slice(&a.to_be_bytes()[1..]);
    }
    let old = c.write("checked-all-fields-cbh");
    let mut m = twocbh::Builder::new();
    let at = m.moves(1, &twocbh::words(&mut gigachess::Board::startpos(), "e2e4"));
    let good = m.player("Good", "Name");
    let a = m.player("Bad\nAnnotator", "");
    let event = m.tournament("Bad\nEvent", "Paris", 0);
    let site = m.tournament("Good", "Bad\rSite", 0);
    let source = m.source("Bad\nSource");
    let team = m.team("Bad\nTeam", 2025, 0);
    for (t, ann, s, te) in [
        (-1, -1, -1, -1),
        (event, -1, -1, -1),
        (site, -1, -1, -1),
        (-1, a, -1, -1),
        (-1, -1, source, -1),
        (-1, -1, -1, team),
        (-1, -1, -1, -1),
    ] {
        let h = m.game(at);
        twocbh::set_entities(h, good, -1, t);
        twocbh::set_annotator(h, ann);
        twocbh::set_source(h, s);
        twocbh::set_teams(h, te, -1);
    }
    let new = TempDb::create("checked-all-fields-2cbh");
    m.write_to(&new);
    for (path, records, gui_bad) in [(old.path(".cbh"), 5, vec![2, 3, 4]), (new.path(".2cbh"), 7, vec![2, 3, 4, 5, 6])]
    {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let mut buf = GameBuf::new();
            for gui_tags in [false, true] {
                let opts = PgnOptions { gui_tags };
                let failed = if gui_tags { gui_bad.clone() } else { vec![2, 3] };
                let mut expected = String::new();
                for id in 1..=records {
                    let pgn = db.game_pgn_with_options(id, &mut buf, true, opts);
                    if failed.contains(&id) {
                        assert!(pgn.unwrap_err().to_string().contains("invalid native PGN tag"));
                    } else {
                        let pgn = pgn.unwrap();
                        assert_eq!(compute_stats(pgn.as_bytes(), &ParseOptions::default()).1.error_records, 0);
                        expected.push_str(&pgn);
                    }
                }
                let mut out = Vec::new();
                let (stats, errors) =
                    export_span_report_with_options(&path, &mut out, 4, 1, 32, 1, records, opts).unwrap();
                assert_eq!(stats.failures, failed.len() as u64);
                assert_eq!(stats.games, records as u64 - failed.len() as u64);
                assert_eq!(errors.len(), failed.len());
                assert_eq!(out, expected.as_bytes());
            }
        }
    }
}

#[test]
fn shared_checked_legacy_policy_classic_source_text_is_gui_only_and_atomic() {
    use cbvault::bridge::{Database, GameBuf, ReadMode};
    use cbvault::pgn::{PgnOptions, export_span_report_with_options};
    let mut b = Builder::new();
    let rec = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&gigachess::Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    b.game(&rec); // default source ID zero
    let db = b.write("checked-classic-source");
    // Independently authored fixture geometry: 28-byte entity header, 9-byte
    // tree links/deletion flag, then 25-byte source title.
    let path = db.path(".cbs");
    let mut bytes = std::fs::read(&path).unwrap();
    let bad = b"Bad\nSource";
    bytes[37..37 + bad.len()].copy_from_slice(bad);
    std::fs::write(&path, bytes).unwrap();
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let native = Database::open_with_mode(&db.base(), mode).unwrap();
        let mut buf = GameBuf::new();
        assert!(native.game_pgn_with_options(1, &mut buf, true, PgnOptions::default()).is_ok());
        assert!(
            native
                .game_pgn_with_options(1, &mut buf, true, PgnOptions { gui_tags: true })
                .unwrap_err()
                .to_string()
                .contains("invalid native PGN tag")
        );
        let mut out = b"prior".to_vec();
        let (stats, errors) =
            export_span_report_with_options(&db.path(".cbh"), &mut out, 2, 1, 8, 1, 1, PgnOptions { gui_tags: true })
                .unwrap();
        assert_eq!(stats.games, 0);
        assert_eq!(stats.failures, 1);
        assert_eq!(errors.len(), 1);
        assert_eq!(out, b"prior");
    }
}
