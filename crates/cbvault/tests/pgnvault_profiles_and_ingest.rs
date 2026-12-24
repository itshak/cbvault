//! Integration tests for explicit CBVault PGN export profiles (`ChessBase` default vs
//! opt-in `Canonical` via `pgnvault-driver`), truthful `CanonicalLossReport` diagnostics,
//! edge-case representability, and transactional persisted PGN ingest parity
//! (`LegacySplit` vs `PgnVaultNative` over `PgnDatabase`'s single durable manifest commit).
#![cfg(feature = "pgnvault")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use cbvault::bridge::{Database, GameBuf};
use cbvault::pgn::{
    CanonicalLossReport, PgnExportConfig, PgnExportProfile, PgnIngestEngine, PgnOptions,
    export_span_report_with_options, export_span_report_with_profile, ingest_pgn_bulk_to_workspace,
    ingest_pgn_idempotent_to_workspace, ingest_pgn_to_workspace,
};
use cbvault_fixtures::classic::{self, Builder as ClassicBuilder, Tok};
use cbvault_fixtures::twocbh::{self, Builder as TwoCbhBuilder};
use chessdb::GameId;
use chessdb::read::{Database as ChessDbTrait, RecordRead};
use chessdb::record::{Cancel, Error as RecordError};
use chessdb::write::MutationKey;
use gigachess::Board;
use pgnvault_core::policy::ParseMode;
use pgnvault_driver::{DriverIngestConfig, PgnDatabase};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(tag: &str) -> PathBuf {
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("cbvault-pv-test-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn put_be24(dst: &mut [u8], at: usize, val: u32) {
    let b = val.to_be_bytes();
    dst[at..at + 3].copy_from_slice(&b[1..4]);
}

/// Build a heterogeneous multi-game annotated classic CBH fixture with unique per-game
/// metadata, opening variations, NAGs, and comments (no CB-only graphics so strict canonical passes).
fn build_hetero_classic_pgn_representable(name: &str, games: usize) -> cbvault_fixtures::TempDb {
    let board = Board::startpos();
    let templates: [Vec<Tok<'static>>; 4] = [
        vec![
            Tok::Mv("e2e4"),
            Tok::Mv("e7e5"),
            Tok::Var,
            Tok::Mv("g1f3"),
            Tok::Mv("b8c6"),
            Tok::End,
            Tok::Mv("d2d4"),
            Tok::End,
        ],
        vec![
            Tok::Mv("d2d4"),
            Tok::Mv("d7d5"),
            Tok::Mv("c2c4"),
            Tok::Var,
            Tok::Mv("e7e6"),
            Tok::Mv("b1c3"),
            Tok::End,
            Tok::Mv("d5c4"),
            Tok::End,
        ],
        vec![
            Tok::Mv("e2e4"),
            Tok::Mv("c7c5"),
            Tok::Mv("g1f3"),
            Tok::Mv("d7d6"),
            Tok::Var,
            Tok::Mv("d2d4"),
            Tok::Mv("c5d4"),
            Tok::Mv("f3d4"),
            Tok::End,
            Tok::Mv("f1b5"),
            Tok::Mv("c8d7"),
            Tok::End,
        ],
        vec![
            Tok::Mv("c2c4"),
            Tok::Mv("e7e5"),
            Tok::Mv("b1c3"),
            Tok::Mv("g8f6"),
            Tok::Var,
            Tok::Mv("g1f3"),
            Tok::Mv("b8c6"),
            Tok::Var,
            Tok::Mv("g2g3"),
            Tok::End,
            Tok::Mv("e2e3"),
            Tok::End,
            Tok::Mv("g2g3"),
            Tok::Mv("d7d5"),
            Tok::End,
        ],
    ];
    let encoded: Vec<Vec<u8>> = templates
        .iter()
        .map(|toks| {
            let stream = classic::encode(&board, toks, 0, false);
            classic::move_record(0, None, None, &stream)
        })
        .collect();

    let mut b = ClassicBuilder::new();
    for i in 0..games {
        let id = (i + 1) as u32;
        let w = b.player(&format!("White{id:04}"), "Test");
        let bl = b.player(&format!("Black{id:04}"), "Test");
        let t = b.tournament(&format!("HeteroEvt{id:04}"), &format!("City{:02}", i % 13));
        let a = b.annotator(&format!("Annotator{id:04}"));

        let h = b.game(&encoded[i % encoded.len()]);
        put_be24(h, 0x09, w);
        put_be24(h, 0x0c, bl);
        put_be24(h, 0x0f, t);
        put_be24(h, 0x12, a);
        h[0x1b] = (i % 3) as u8;
        h[0x1d] = ((i % 200) + 1) as u8;
        h[0x1f..0x21].copy_from_slice(&((1900 + (i % 900)) as u16).to_be_bytes());
        h[0x21..0x23].copy_from_slice(&((1850 + ((i * 5) % 900)) as u16).to_be_bytes());

        let intro = format!("UID={id:04} intro tpl={}", i % 4);
        let after = format!("UID={id:04} ply2 note");
        let sym = ((i % 6) + 1) as u8;
        let items = vec![
            classic::text_item(-1, false, 0, &intro),
            classic::symbols_item(0, sym, 0, 0),
            classic::text_item(2, false, 42, &after),
        ];
        b.annotations(&classic::annotation_items(id, &items));
    }
    b.write(name)
}

#[test]
fn chessbase_default_profile_is_byte_identical_and_canonical_is_opt_in_deterministic() {
    let db = build_hetero_classic_pgn_representable("profiles-hetero", 128);

    // 1. Default profile MUST match legacy export_span_report_with_options byte-for-byte
    let mut legacy_out = Vec::new();
    let (legacy_stats, legacy_fail) =
        export_span_report_with_options(&db.base(), &mut legacy_out, 4, 16, 16, 1, 0, PgnOptions::default()).unwrap();
    let mut default_out = Vec::new();
    let (default_stats, default_fail) =
        export_span_report_with_profile(&db.base(), &mut default_out, 4, 16, 16, 1, 0, PgnExportConfig::default())
            .unwrap();
    assert_eq!(default_out, legacy_out);
    assert_eq!(default_stats, legacy_stats);
    assert_eq!(default_fail, legacy_fail);
    assert!(default_stats.canonical_loss.is_lossless());

    // 2. Opt-in Canonical profile across 1, 2, 4, 8 workers MUST be byte-identical in monotonic ID order
    let mut canon_ref = Vec::new();
    let (canon_stats, canon_fail) =
        export_span_report_with_profile(&db.base(), &mut canon_ref, 1, 16, 16, 1, 0, PgnExportConfig::canonical(true))
            .unwrap();
    assert_eq!(canon_stats.games, 128, "failures: {canon_fail:?}");
    assert_eq!(canon_stats.failures, 0);
    assert!(canon_fail.is_empty());
    assert!(canon_stats.canonical_loss.is_lossless());

    for workers in [2usize, 4, 8] {
        let mut canon_par = Vec::new();
        let (st, fl) = export_span_report_with_profile(
            &db.base(),
            &mut canon_par,
            workers,
            16,
            16,
            1,
            0,
            PgnExportConfig::canonical(true),
        )
        .unwrap();
        assert_eq!(st.games, 128);
        assert_eq!(st.failures, 0);
        assert!(fl.is_empty());
        assert_eq!(canon_par, canon_ref, "canonical output diverged at workers={workers}");
    }

    // 3. Re-ingest both outputs with PgnDatabase and verify semantic equivalence & monotonic ordering
    let pv_cb = PgnDatabase::from_bytes_with_config(legacy_out, DriverIngestConfig::compact()).unwrap();
    let pv_can = PgnDatabase::from_bytes_with_config(canon_ref, DriverIngestConfig::compact()).unwrap();
    assert_eq!(pv_cb.len(), 128);
    assert_eq!(pv_can.len(), 128);

    let cancel = Cancel::default();
    for i in 0..128u64 {
        let g_cb = pv_cb.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record.game)).unwrap();
        let g_can = pv_can.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record.game)).unwrap();
        let expected_w = format!("White{:04}", i + 1);
        let expected_uid = format!("UID={:04} intro", i + 1);
        assert!(g_can.header.white.name.as_deref().unwrap().contains(&expected_w));
        assert!(g_can.line.initial_comments.iter().any(|c| c.contains(&expected_uid)));
        assert_eq!(g_can.header.event.name, g_cb.header.event.name);
        assert_eq!(g_can.header.site.name, g_cb.header.site.name);
        assert_eq!(g_can.header.white.name, g_cb.header.white.name);
        assert_eq!(g_can.header.black.name, g_cb.header.black.name);
        assert_eq!(g_can.header.date, g_cb.header.date);
        assert_eq!(g_can.header.round, g_cb.header.round);
        assert_eq!(g_can.header.result, g_cb.header.result);
        assert_eq!(g_can.header.white_elo, g_cb.header.white_elo);
        assert_eq!(g_can.header.black_elo, g_cb.header.black_elo);
        assert_eq!(g_can.line, g_cb.line, "move/annotation tree mismatch at game {i}");
    }
}

#[test]
fn canonical_profile_edge_cases_and_truthful_loss_diagnostics() {
    // 1. Modern 2CBH fixture with Unicode names, text comment, NAGs, and Annotator
    let mut b2 = TwoCbhBuilder::new();
    let w = b2.player("Carlsen", "Magnus");
    let bl = b2.player("Nepomniachtchi", "Ian");
    let t = b2.tournament("TwoCbhCanonical", "Oslo", 0);
    let mut board = Board::startpos();
    let words = twocbh::words(&mut board, "e2e4 e7e5 g1f3 b8c6");
    let mv_off = b2.moves(1, &words);
    let ann_bytes = twocbh::annotations(&[
        (0, vec![twocbh::text_annotation(false, 0, "2CBH opening note: שלום / Привет")]),
        (1, vec![twocbh::symbols_annotation(1, 0, 0)]),
    ]);
    let ann_off = b2.annotations(&ann_bytes);
    let rec = b2.annotated_game(mv_off, ann_off);
    twocbh::set_entities(rec, w, bl, t);
    let temp2 = cbvault_fixtures::TempDb::create("canonical-2cbh");
    b2.write_to(&temp2);
    let two_path = temp2.path(".2cbh");

    let opened = Database::open(&two_path).unwrap();
    let mut gbuf = GameBuf::new();
    let (pgn_can, loss2) =
        opened.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(true)).unwrap();
    assert!(loss2.is_lossless());
    assert!(pgn_can.contains("[Event \"TwoCbhCanonical\"]"), "{pgn_can}");
    assert!(pgn_can.contains("{2CBH opening note: שלום / Привет}"), "{pgn_can}");
    assert!(pgn_can.contains("$1"), "{pgn_can}");

    // 2. Incompatible CLI/API combinations are rejected
    assert!(
        PgnExportConfig { profile: PgnExportProfile::Canonical, gui_tags: true, strict_canonical: false }
            .validate()
            .is_err()
    );
    assert!(
        PgnExportConfig { profile: PgnExportProfile::ChessBase, gui_tags: false, strict_canonical: true }
            .validate()
            .is_err()
    );

    // 3. Setup FEN + Chess960 castling + Annotator + Unicode round-trip cleanly in strict canonical mode
    let b960 = gigachess::fen::parse_fen("4k3/8/8/8/8/8/8/RK5R w KQ - 0 1").unwrap();
    assert!(b960.is_chess960());
    let cb_sq = |sq: gigachess::Square| sq.file() * 8 + sq.rank();
    let extra960 = [
        cb_sq(b960.king_square(gigachess::Color::White)),
        cb_sq(b960.king_square(gigachess::Color::Black)),
        255,
        cb_sq(gigachess::Square::from_alg("h1").unwrap()),
        255,
        255,
        0,
        0,
    ];
    let setup960 = classic::start_position(
        &[
            ("a1", gigachess::Role::Rook, gigachess::Color::White),
            ("b1", gigachess::Role::King, gigachess::Color::White),
            ("h1", gigachess::Role::Rook, gigachess::Color::White),
            ("e8", gigachess::Role::King, gigachess::Color::Black),
        ],
        false,
        0b0010,
        0,
    );
    let stream960 = classic::encode(&b960, &[Tok::Mv("O-O"), Tok::End], 10, false);
    let rec960 = classic::move_record(0x40 | 10, Some(&setup960), Some(&extra960), &stream960);
    let mut b_960 = ClassicBuilder::new();
    let w960 = b_960.player("Fischer", "Bobby");
    let bl960 = b_960.player("Spassky", "Boris");
    let t960 = b_960.tournament("Chess960 Match", "Reykjavík");
    let a960 = b_960.annotator("Grandmaster Annotator");
    let h960 = b_960.game(&rec960);
    put_be24(h960, 0x09, w960);
    put_be24(h960, 0x0c, bl960);
    put_be24(h960, 0x0f, t960);
    put_be24(h960, 0x12, a960);
    let db960 = b_960.write("canonical-960-setup");
    let opened960 = Database::open(db960.base()).unwrap();
    let (pgn960, loss960) =
        opened960.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(true)).unwrap();
    assert!(loss960.is_lossless());
    assert!(pgn960.contains("[SetUp \"1\"]"), "{pgn960}");
    assert!(pgn960.contains("[FEN \""), "{pgn960}");
    assert!(pgn960.contains("[Annotator \"Grandmaster Annotator\"]"), "{pgn960}");
    assert!(pgn960.contains("Reykjavík"), "{pgn960}");
    assert!(pgn960.contains("O-O"), "{pgn960}");

    // 4. Null move (`--`) explicitly rejected in both strict and non-strict canonical modes
    let board = Board::startpos();
    let null_stream = classic::encode(&board, &[Tok::Mv("e2e4"), Tok::Mv("--"), Tok::Mv("d2d4"), Tok::End], 0, false);
    let null_rec = classic::move_record(0, None, None, &null_stream);
    let mut b_null = ClassicBuilder::new();
    b_null.game(&null_rec);
    let db_null = b_null.write("canonical-reject-null");
    let opened_null = Database::open(db_null.base()).unwrap();
    assert!(
        opened_null.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(false)).is_err(),
        "null move must be rejected explicitly in canonical PGN"
    );
    assert!(
        opened_null.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(true)).is_err(),
        "null move must be rejected explicitly in strict canonical PGN"
    );

    // 5. Before-move comment rejected explicitly in canonical (both strict & non-strict)
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End];
    let stream = classic::encode(&board, &toks, 0, false);
    let move_rec = classic::move_record(0, None, None, &stream);
    let mut b_before = ClassicBuilder::new();
    b_before.game(&move_rec);
    let before_items = vec![classic::text_item(0, true, 0, "Comment before e4")];
    b_before.annotations(&classic::annotation_items(1, &before_items));
    let db_before = b_before.write("canonical-reject-before");
    let opened_b = Database::open(db_before.base()).unwrap();
    assert!(
        opened_b.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(false)).is_err(),
        "before-move comment must be explicitly rejected in canonical PGN"
    );

    // 6. ChessBase-only graphics (squares + arrows): rejected in strict mode;
    //    in non-strict mode, omitted items are EXPLICITLY reported in CanonicalLossReport (never silent!)
    let mut b_gfx = ClassicBuilder::new();
    b_gfx.game(&move_rec);
    let gfx_items = vec![
        classic::squares_item(0, &[(2, 28)]),
        classic::arrows_item(1, &[(4, 12, 28)]),
        classic::text_item(1, false, 0, "After e5"),
    ];
    b_gfx.annotations(&classic::annotation_items(1, &gfx_items));
    let db_gfx = b_gfx.write("canonical-loss-report");
    let opened_g = Database::open(db_gfx.base()).unwrap();
    assert!(
        opened_g.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(true)).is_err(),
        "strict canonical must reject ChessBase-only graphics annotations"
    );
    let (non_strict, loss) =
        opened_g.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(false)).unwrap();
    assert!(non_strict.contains("{After e5}"));

    // 3c. ChessBase game with missing/no result (result byte 3 = GameResult::Unknown -> Fact::Missing)
    //     MUST emit valid Edwards 1994 `[Result "*"]` (never `[Result "?"]`).
    let mut b_nores = ClassicBuilder::new();
    let h_nr = b_nores.game(&move_rec);
    h_nr[0x1b] = 3; // GameResult::Unknown / no result stored -> Fact::Missing
    let db_nores = b_nores.write("canonical-no-result-star");
    let opened_nr = Database::open(db_nores.base()).unwrap();
    let (nr_pgn, nr_loss) =
        opened_nr.game_pgn_with_profile_report(1, &mut gbuf, true, PgnExportConfig::canonical(true)).unwrap();
    assert!(nr_loss.is_lossless());
    assert!(nr_pgn.contains("[Result \"*\"]"), "missing CB result must emit [Result \"*\"], got:\n{nr_pgn}");
    assert!(!nr_pgn.contains("[Result \"?\"]"), "must never emit invalid [Result \"?\"]:\n{nr_pgn}");
    assert_eq!(
        loss,
        CanonicalLossReport { affected_games: 1, unrepresented_items: 2, unresolved_attachments: 0 },
        "non-strict canonical must report exact omitted CB-only annotation count"
    );

    // Parallel export_span_report_with_profile must also aggregate exact canonical_loss!
    let mut par_out = Vec::new();
    let (par_stats, par_fail) = export_span_report_with_profile(
        &db_gfx.base(),
        &mut par_out,
        2,
        16,
        16,
        1,
        0,
        PgnExportConfig::canonical(false),
    )
    .unwrap();
    assert_eq!(par_stats.games, 1);
    assert!(par_fail.is_empty());
    assert_eq!(par_stats.canonical_loss, loss);
}

#[test]
fn transactional_persisted_pgn_ingest_preserves_preexisting_workspace_and_reports_exact_rejections() {
    let valid_1 = b"[Event \"First\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let illegal_only = b"[Event \"Bad\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"1-0\"]\n\n1. Qxe8 1-0\n";
    let mixed = concat!(
        "[Event \"GoodMixed\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"3\"]\n[White \"W3\"]\n[Black \"B3\"]\n[Result \"1/2-1/2\"]\n\n1. d4 d5 1/2-1/2\n\n",
        "[Event \"BadMixed\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"4\"]\n[White \"W4\"]\n[Black \"B4\"]\n[Result \"1-0\"]\n\n1. Qxe8 1-0\n"
    )
    .as_bytes();
    let malformed_ann = b"[Event \"UnclosedComment\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"5\"]\n[White \"W5\"]\n[Black \"B5\"]\n[Result \"*\"]\n\n1. c4 {unclosed comment *\n";
    let retry_valid = b"[Event \"RetryGood\"]\n[Site \"Lab\"]\n[Date \"2026.12.21\"]\n[Round \"6\"]\n[White \"W6\"]\n[Black \"B6\"]\n[Result \"0-1\"]\n\n1. Nf3 d5 {Solid} 0-1\n";

    let cancel = Cancel::default();
    let mut dirs = Vec::new();
    let mut final_exports = Vec::new();

    for engine in [PgnIngestEngine::LegacySplit, PgnIngestEngine::PgnVaultNative] {
        let dir = temp_dir(&format!("tx-repro-{engine:?}"));
        dirs.push(dir.clone());

        // Step 1: Valid bulk import into fresh destination
        let r1 = ingest_pgn_bulk_to_workspace(valid_1, &dir, engine, DriverIngestConfig::compact(), &cancel).unwrap();
        assert_eq!(r1.games_committed, 1);
        assert_eq!(r1.total_games, 1);
        assert_eq!(r1.rejected_records, 0);
        assert!(r1.diagnostics.is_empty());

        // Capture exact persisted bytes of generation 1
        let db1 = PgnDatabase::open_with_workspace(
            dir.join("base.pgn"),
            dir.join("workspace"),
            DriverIngestConfig::compact(),
        )
        .unwrap();
        let snap1 = db1.snapshot();
        let pass1 = db1.export_passthrough_for_snapshot(snap1).unwrap();
        drop(db1);

        // Step 2 (Exact Reviewer Reproducer): Strict bulk import of illegal `1. Qxe8 1-0` into SAME destination
        let err_strict =
            ingest_pgn_bulk_to_workspace(illegal_only, &dir, engine, DriverIngestConfig::compact(), &cancel);
        assert!(err_strict.is_err(), "{engine:?}: Strict illegal bulk ingest must fail");

        // Destination MUST be unchanged and reopen cleanly!
        let db_after_strict = PgnDatabase::open_with_workspace(
            dir.join("base.pgn"),
            dir.join("workspace"),
            DriverIngestConfig::compact(),
        )
        .expect("preexisting workspace must remain readable after rejected Strict bulk ingest");
        assert_eq!(db_after_strict.snapshot(), snap1);
        assert_eq!(db_after_strict.len(), 1);
        assert_eq!(db_after_strict.export_passthrough_for_snapshot(snap1).unwrap(), pass1);
        drop(db_after_strict);

        // Step 3: Cancelled bulk import leaves preexisting workspace untouched
        let cancelled = Cancel::with_deadline(std::time::Instant::now() - std::time::Duration::from_secs(1));
        assert_eq!(
            ingest_pgn_bulk_to_workspace(retry_valid, &dir, engine, DriverIngestConfig::compact(), &cancelled),
            Err(RecordError::Cancelled)
        );
        let db_after_cancel = PgnDatabase::open_with_workspace(
            dir.join("base.pgn"),
            dir.join("workspace"),
            DriverIngestConfig::compact(),
        )
        .unwrap();
        assert_eq!(db_after_cancel.snapshot(), snap1);
        assert_eq!(db_after_cancel.len(), 1);
        drop(db_after_cancel);

        // Step 4: Malformed annotation in Strict mode fails closed without corrupting destination
        assert!(
            ingest_pgn_bulk_to_workspace(malformed_ann, &dir, engine, DriverIngestConfig::compact(), &cancel).is_err()
        );
        let db_after_ann = PgnDatabase::open_with_workspace(
            dir.join("base.pgn"),
            dir.join("workspace"),
            DriverIngestConfig::compact(),
        )
        .unwrap();
        assert_eq!(db_after_ann.snapshot(), snap1);
        assert_eq!(db_after_ann.len(), 1);
        drop(db_after_ann);

        // Step 5 (Exact Reviewer Reproducer): Tolerant bulk import of 1 valid + 1 illegal game
        let mut tol_cfg = DriverIngestConfig::compact();
        tol_cfg.replay.parse_options.parse_mode = ParseMode::Tolerant;
        let r_tol = ingest_pgn_bulk_to_workspace(mixed, &dir, engine, tol_cfg.clone(), &cancel).unwrap();
        assert_eq!(r_tol.games_committed, 1, "{engine:?}: must count only valid newly committed game");
        assert_eq!(r_tol.total_games, 2, "{engine:?}: preexisting 1 + valid 1 = 2");
        assert_eq!(r_tol.rejected_records, 1, "{engine:?}: must report exact 1 rejected record");
        assert!(!r_tol.diagnostics.is_empty(), "{engine:?}: must report diagnostic for rejected record");

        let db_after_tol = PgnDatabase::open_with_workspace(
            dir.join("base.pgn"),
            dir.join("workspace"),
            DriverIngestConfig::compact(),
        )
        .expect("reopen after Tolerant mixed ingest must succeed under Strict reader");
        assert_eq!(db_after_tol.len(), 2);
        drop(db_after_tol);

        // Step 6: Valid retry after earlier failures + Idempotent replay & conflict detection
        let base_snap = r_tol.snapshot;
        let key = MutationKey([0x42; 16]);
        let r_idem1 = ingest_pgn_idempotent_to_workspace(
            retry_valid,
            &dir,
            engine,
            DriverIngestConfig::compact(),
            base_snap,
            key,
            &cancel,
        )
        .unwrap();
        assert_eq!(r_idem1.games_committed, 1);
        assert_eq!(r_idem1.total_games, 3);

        // Same (expected, key, payload) is idempotent (no duplicate game)
        let r_idem2 = ingest_pgn_idempotent_to_workspace(
            retry_valid,
            &dir,
            engine,
            DriverIngestConfig::compact(),
            base_snap,
            key,
            &cancel,
        )
        .unwrap();
        assert_eq!(r_idem2.snapshot, r_idem1.snapshot);
        assert_eq!(r_idem2.games_committed, 0);
        assert_eq!(r_idem2.total_games, 3);

        // Same key + different payload MUST fail with Conflict
        let conflict = ingest_pgn_idempotent_to_workspace(
            valid_1,
            &dir,
            engine,
            DriverIngestConfig::compact(),
            base_snap,
            key,
            &cancel,
        );
        assert_eq!(conflict, Err(RecordError::Conflict));

        // Stale snapshot + fresh key MUST also fail with Conflict
        let stale_conflict = ingest_pgn_idempotent_to_workspace(
            valid_1,
            &dir,
            engine,
            DriverIngestConfig::compact(),
            base_snap,
            MutationKey([0x99; 16]),
            &cancel,
        );
        assert_eq!(stale_conflict, Err(RecordError::Conflict));

        let db_final = PgnDatabase::open_with_workspace(
            dir.join("base.pgn"),
            dir.join("workspace"),
            DriverIngestConfig::compact(),
        )
        .unwrap();
        assert_eq!(db_final.len(), 3);
        let records: Vec<_> = (0..3u64)
            .map(|id| db_final.read(&cancel, |s| Ok(s.read_record(GameId(id), &mut ())?.record)).unwrap())
            .collect();
        let bytes = db_final.export_passthrough_for_snapshot(db_final.snapshot()).unwrap();
        final_exports.push((records, bytes));
    }

    // Both engines MUST produce identical reopened records AND identical persisted PGN bytes!
    assert_eq!(final_exports[0].0, final_exports[1].0, "reopened PlayableRecords diverged between engines");
    assert_eq!(final_exports[0].1, final_exports[1].1, "persisted PGN bytes diverged between engines");

    for d in dirs {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn persisted_pgn_ingest_parity_legacy_split_vs_pgnvault_native() {
    let corpus = concat!(
        "[Event \"Ingest Parity 1\"]\n[Site \"Jerusalem\"]\n[Date \"2026.12.21\"]\n[Round \"1\"]\n",
        "[White \"Alice\"]\n[Black \"Bob\"]\n[Result \"1-0\"]\n[WhiteElo \"2410\"]\n[BlackElo \"2390\"]\n[ECO \"C65\"]\n\n",
        "{Game intro comment} 1. e4 $1 e5 {Symmetrical} 2. Nf3 (2. f4 exf4 {King's Gambit}) 2... Nc6 3. Bb5 Nf6 1-0\n\n",
        "[Event \"Ingest Parity 2\"]\n[Site \"Tel Aviv\"]\n[Date \"2026.12.21\"]\n[Round \"2\"]\n",
        "[White \"Carol\"]\n[Black \"Dave\"]\n[Result \"1/2-1/2\"]\n[SetUp \"1\"]\n",
        "[FEN \"rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2\"]\n\n",
        "2. Nf3 Nc6 (2... Nf6 {Petroff}) 3. d4 exd4 1/2-1/2\n"
    )
    .as_bytes();

    let dir_leg = temp_dir("ingest-legacy");
    let dir_pv = temp_dir("ingest-pgnvault");
    let cancel = Cancel::default();

    let rep_leg =
        ingest_pgn_to_workspace(corpus, &dir_leg, PgnIngestEngine::LegacySplit, DriverIngestConfig::compact(), &cancel)
            .unwrap();
    let rep_pv = ingest_pgn_to_workspace(
        corpus,
        &dir_pv,
        PgnIngestEngine::PgnVaultNative,
        DriverIngestConfig::compact(),
        &cancel,
    )
    .unwrap();

    assert_eq!(rep_leg.games_committed, 2);
    assert_eq!(rep_pv.games_committed, 2);
    assert_eq!(rep_leg.total_games, 2);
    assert_eq!(rep_pv.total_games, 2);
    assert_eq!(rep_leg.rejected_records, 0);
    assert_eq!(rep_pv.rejected_records, 0);

    let db_leg = PgnDatabase::open_with_workspace(
        dir_leg.join("base.pgn"),
        dir_leg.join("workspace"),
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let db_pv = PgnDatabase::open_with_workspace(
        dir_pv.join("base.pgn"),
        dir_pv.join("workspace"),
        DriverIngestConfig::compact(),
    )
    .unwrap();
    assert_eq!(db_leg.len(), db_pv.len());
    for i in 0..2u64 {
        let r_leg = db_leg.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record)).unwrap();
        let r_pv = db_pv.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record)).unwrap();
        assert_eq!(r_leg, r_pv, "persisted readback diverged at GameId({i})");
    }
    assert_eq!(
        db_leg.export_passthrough_for_snapshot(db_leg.snapshot()).unwrap(),
        db_pv.export_passthrough_for_snapshot(db_pv.snapshot()).unwrap()
    );

    for d in [dir_leg, dir_pv] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn ingest_legacy_split_and_native_agree_on_edge_cases_and_nul_policy() {
    let cancel = Cancel::default();

    // All 5 reviewer synthetic two-game cases where naive brace splitting previously dropped Game 2
    // or failed on a leading UTF-8 BOM: both engines MUST commit exactly 2 games with 0 rejections
    // in BOTH Strict and Tolerant modes, with byte-identical reopened records.
    let two_game_cases: [(&str, &[u8]); 7] = [
        (
            "brace-in-event-tag",
            b"[Event \"Open {2026\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n[Event \"Second\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n",
        ),
        (
            "brace-in-semicolon-comment",
            b"[Event \"Semi\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 ; comment with {\n1-0\n\n[Event \"Second\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n",
        ),
        (
            "percent-escape-with-brace",
            b"% leading escape with {\n[Event \"Pct\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n[Event \"Second\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n",
        ),
        (
            "adjacent-no-blank-line",
            b"[Event \"Adj1\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n[Event \"Adj2\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n",
        ),
        (
            "leading-utf8-bom",
            b"\xef\xbb\xbf[Event \"Bom1\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n[Event \"Bom2\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n",
        ),
        (
            "single-line-tag-plus-movetext",
            b"[Event \"Inline1\"] [Result \"1-0\"] 1. e4 e5 1-0\n[Event \"Inline2\"] [Result \"0-1\"] 1. d4 d5 0-1\n",
        ),
        (
            "mid-stream-percent-with-brace",
            b"[Event \"G1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n% mid-file escape {\n[Event \"G2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n",
        ),
    ];

    for (name, pgn) in two_game_cases {
        for mode in [ParseMode::Strict, ParseMode::Tolerant] {
            let mut cfg = DriverIngestConfig::compact();
            cfg.replay.parse_options.parse_mode = mode;

            let d_leg = temp_dir(&format!("edge-{name}-{mode:?}-leg"));
            let d_nat = temp_dir(&format!("edge-{name}-{mode:?}-nat"));

            let r_leg = ingest_pgn_bulk_to_workspace(pgn, &d_leg, PgnIngestEngine::LegacySplit, cfg.clone(), &cancel)
                .unwrap_or_else(|e| panic!("{name} ({mode:?}) LegacySplit failed: {e:?}"));
            let r_nat = ingest_pgn_bulk_to_workspace(pgn, &d_nat, PgnIngestEngine::PgnVaultNative, cfg, &cancel)
                .unwrap_or_else(|e| panic!("{name} ({mode:?}) PgnVaultNative failed: {e:?}"));

            assert_eq!(r_leg.games_committed, 2, "{name} ({mode:?}) LegacySplit dropped a game!");
            assert_eq!(r_nat.games_committed, 2, "{name} ({mode:?}) PgnVaultNative count mismatch");
            assert_eq!(r_leg.rejected_records, 0, "{name} ({mode:?}) LegacySplit unexpected rejection");
            assert_eq!(r_nat.rejected_records, 0, "{name} ({mode:?}) PgnVaultNative unexpected rejection");

            let db_leg = PgnDatabase::open_with_workspace(
                d_leg.join("base.pgn"),
                d_leg.join("workspace"),
                DriverIngestConfig::compact(),
            )
            .unwrap();
            let db_nat = PgnDatabase::open_with_workspace(
                d_nat.join("base.pgn"),
                d_nat.join("workspace"),
                DriverIngestConfig::compact(),
            )
            .unwrap();
            assert_eq!(db_leg.len(), 2);
            assert_eq!(db_nat.len(), 2);
            for i in 0..2u64 {
                let a = db_leg.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record)).unwrap();
                let b = db_nat.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record)).unwrap();
                assert_eq!(a, b, "{name} ({mode:?}) reopened GameId({i}) diverged");
            }
            let _ = std::fs::remove_dir_all(&d_leg);
            let _ = std::fs::remove_dir_all(&d_nat);
        }
    }

    // Reviewer Finding B: Valid game followed by a game containing a NUL byte inside a tag.
    // Both LegacySplit and PgnVaultNative MUST enforce the exact same fail-closed Corrupt policy
    // in BOTH Strict and Tolerant modes, leaving preexisting workspaces untouched and never
    // reporting 0 rejections on a dropped NUL record.
    let valid_seed = b"[Event \"Seed\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let nul_in_tag = b"[Event \"Good\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"1\"]\n[White \"W1\"]\n[Black \"B1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n[Event \"Bad\0Tag\"]\n[Site \"Lab\"]\n[Date \"2026.12.22\"]\n[Round \"2\"]\n[White \"W2\"]\n[Black \"B2\"]\n[Result \"0-1\"]\n\n1. d4 d5 0-1\n";

    for engine in [PgnIngestEngine::LegacySplit, PgnIngestEngine::PgnVaultNative] {
        for mode in [ParseMode::Strict, ParseMode::Tolerant] {
            let d = temp_dir(&format!("nul-policy-{engine:?}-{mode:?}"));
            let seed_rep =
                ingest_pgn_bulk_to_workspace(valid_seed, &d, engine, DriverIngestConfig::compact(), &cancel).unwrap();
            assert_eq!(seed_rep.total_games, 1);

            let mut cfg = DriverIngestConfig::compact();
            cfg.replay.parse_options.parse_mode = mode;
            let res = ingest_pgn_bulk_to_workspace(nul_in_tag, &d, engine, cfg, &cancel);
            assert!(
                matches!(res, Err(RecordError::Corrupt(_))),
                "{engine:?} ({mode:?}) must fail closed with Corrupt on NUL byte, got {res:?}"
            );

            // Preexisting workspace remains intact and readable with exact 1 seed game
            let db = PgnDatabase::open_with_workspace(
                d.join("base.pgn"),
                d.join("workspace"),
                DriverIngestConfig::compact(),
            )
            .unwrap();
            assert_eq!(db.len(), 1);
            assert_eq!(db.snapshot(), seed_rep.snapshot);
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}

#[test]
fn persisted_pgn_ingest_inter_tag_comments_and_authoritative_result_parity() {
    let pgn = concat!(
        "[Event \"InterTagFen\"]\n",
        "{brace comment before SetUp}\n",
        "; semicolon comment before FEN\n",
        "[SetUp \"1\"]\n",
        "[FEN \"4k3/8/4K3/4P3/8/8/8/8 w - - 0 1\"]\n",
        "[Result \"1-0\"]\n\n",
        "1. Kf6 Kf8 2. e6 Ke8 3. e7 1-0\n\n",
        "[Event \"TaglessOutcomeCheck\"]\n",
        "[Site \"Lab\"]\n",
        "[Date \"2026.12.23\"]\n",
        "[Round \"1\"]\n",
        "[White \"W\"]\n",
        "[Black \"B\"]\n\n",
        "1. e4 e5 0-1\n"
    )
    .as_bytes();

    let cancel = Cancel::default();
    let d_leg = temp_dir("inter-tag-legacy");
    let d_pv = temp_dir("inter-tag-pgnvault");

    let r_leg =
        ingest_pgn_bulk_to_workspace(pgn, &d_leg, PgnIngestEngine::LegacySplit, DriverIngestConfig::compact(), &cancel)
            .unwrap();
    let r_pv = ingest_pgn_bulk_to_workspace(
        pgn,
        &d_pv,
        PgnIngestEngine::PgnVaultNative,
        DriverIngestConfig::compact(),
        &cancel,
    )
    .unwrap();
    assert_eq!(r_leg.games_committed, 2);
    assert_eq!(r_pv.games_committed, 2);
    assert_eq!(r_leg.rejected_records, 0);
    assert_eq!(r_pv.rejected_records, 0);

    let db_leg = PgnDatabase::open_with_workspace(
        d_leg.join("base.pgn"),
        d_leg.join("workspace"),
        DriverIngestConfig::compact(),
    )
    .unwrap();
    let db_pv =
        PgnDatabase::open_with_workspace(d_pv.join("base.pgn"), d_pv.join("workspace"), DriverIngestConfig::compact())
            .unwrap();
    assert_eq!(db_leg.len(), 2);
    assert_eq!(db_pv.len(), 2);
    for id in [GameId(0), GameId(1)] {
        let a = db_leg.read(&cancel, |s| Ok(s.read_record(id, &mut ())?.record)).unwrap();
        let b = db_pv.read(&cancel, |s| Ok(s.read_record(id, &mut ())?.record)).unwrap();
        assert_eq!(a, b, "reopened record mismatch at {id:?}");
    }
    let rec1 = db_pv.read(&cancel, |s| Ok(s.read_record(GameId(1), &mut ())?.record)).unwrap();
    assert_eq!(rec1.game.header.result, chessdb::metadata::Fact::Value(chessdb::metadata::Score::BlackWin));

    let _ = std::fs::remove_dir_all(&d_leg);
    let _ = std::fs::remove_dir_all(&d_pv);
}

#[test]
fn ingest_token_aware_boundaries_unified_resource_policy_and_tolerant_missing_result_preflight() {
    let cancel = Cancel::default();

    // 1. Token-aware boundaries: two tagless games + same-line records + inter-tag comments after blank lines
    let multi_cases: &[(&str, &[u8], usize)] = &[
        ("tagless-two", b"1. e4 e5 1-0\n\n1. d4 d5 0-1\n", 2),
        ("same-line-tagged", b"[Event \"A\"] [Result \"1-0\"] 1. e4 e5 1-0 [Event \"B\"] [Result \"0-1\"] 1. d4 d5 0-1\n", 2),
        (
            "inter-tag-blank-line",
            b"[Event \"A\"]\n\n{note after blank}\n\n; semi after blank\n\n[White \"W\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n",
            1,
        ),
    ];

    for &(label, pgn, expected_games) in multi_cases {
        for mode in [ParseMode::Strict, ParseMode::Tolerant] {
            for bulk in [false, true] {
                let mut exports = Vec::new();
                for engine in [PgnIngestEngine::LegacySplit, PgnIngestEngine::PgnVaultNative] {
                    let dir = temp_dir(&format!("tok-{label}-{mode:?}-{bulk}-{engine:?}"));
                    let mut cfg = DriverIngestConfig::compact();
                    cfg.replay.parse_options.parse_mode = mode;
                    let rep = if bulk {
                        ingest_pgn_bulk_to_workspace(pgn, &dir, engine, cfg, &cancel)
                    } else {
                        ingest_pgn_to_workspace(pgn, &dir, engine, cfg, &cancel)
                    }
                    .unwrap_or_else(|e| panic!("{label}/{mode:?}/bulk={bulk}/{engine:?} failed: {e}"));
                    assert_eq!(rep.games_committed, expected_games, "{label}/{engine:?}");
                    assert_eq!(rep.rejected_records, 0, "{label}/{engine:?}");
                    let db = PgnDatabase::open_with_workspace(
                        dir.join("base.pgn"),
                        dir.join("workspace"),
                        DriverIngestConfig::compact(),
                    )
                    .unwrap();
                    assert_eq!(db.len(), expected_games);
                    let recs: Vec<_> = (0..expected_games as u64)
                        .map(|i| db.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record)).unwrap())
                        .collect();
                    exports.push(recs);
                    let _ = std::fs::remove_dir_all(&dir);
                }
                assert_eq!(exports[0], exports[1], "{label}/{mode:?}/bulk={bulk} diverged between engines");
            }
        }
    }

    // 2. Unified resource-limit policy: over-budget comment MUST fail closed with ResourceLimit
    //    across BOTH engines in BOTH Strict and Tolerant modes, leaving preexisting data intact!
    let seed = b"[Event \"Seed\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n";
    let over_budget = concat!(
        "[Event \"Good1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n",
        "[Event \"TooBig\"]\n[Result \"1-0\"]\n\n1. d4 {1234567890123456789012345678901234567890} d5 1-0\n\n",
        "[Event \"Good2\"]\n[Result \"0-1\"]\n\n1. c4 e5 0-1\n"
    )
    .as_bytes();
    for mode in [ParseMode::Strict, ParseMode::Tolerant] {
        for engine in [PgnIngestEngine::LegacySplit, PgnIngestEngine::PgnVaultNative] {
            let dir = temp_dir(&format!("budget-pol-{mode:?}-{engine:?}"));
            let r_seed =
                ingest_pgn_bulk_to_workspace(seed, &dir, engine, DriverIngestConfig::compact(), &cancel).unwrap();
            let mut cfg = DriverIngestConfig::compact();
            cfg.replay.parse_options.parse_mode = mode;
            cfg.replay.parse_options.budget.max_comment_bytes = 16;
            let res = ingest_pgn_bulk_to_workspace(over_budget, &dir, engine, cfg, &cancel);
            assert_eq!(
                res,
                Err(RecordError::ResourceLimit),
                "over-budget input must fail closed with ResourceLimit for {engine:?} in {mode:?}, got {res:?}"
            );
            let db = PgnDatabase::open_with_workspace(
                dir.join("base.pgn"),
                dir.join("workspace"),
                DriverIngestConfig::compact(),
            )
            .unwrap();
            assert_eq!(db.snapshot(), r_seed.snapshot, "preexisting workspace must remain intact on ResourceLimit");
            assert_eq!(db.len(), 1);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    // 3. Per-record representability preflight: missing-result (`Fact::Missing`) record MUST fail closed
    //    in Strict mode (preserving preexisting state) and MUST be rejected individually in Tolerant mode
    //    while committing all valid representable records in one atomic commit across BOTH engines!
    let with_missing_res = concat!(
        "[Event \"Valid1\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n",
        "[Event \"NoResult\"]\n\n1. d4 d5\n\n",
        "[Event \"Valid2\"]\n[Result \"0-1\"]\n\n1. c4 e5 0-1\n"
    )
    .as_bytes();
    for bulk in [false, true] {
        let mut tol_records = Vec::new();
        for engine in [PgnIngestEngine::LegacySplit, PgnIngestEngine::PgnVaultNative] {
            let dir = temp_dir(&format!("missing-res-preflight-bulk{bulk}-{engine:?}"));
            let r_seed =
                ingest_pgn_bulk_to_workspace(seed, &dir, engine, DriverIngestConfig::compact(), &cancel).unwrap();

            // Strict fails closed with Unsupported and leaves seed intact
            let strict_res = if bulk {
                ingest_pgn_bulk_to_workspace(with_missing_res, &dir, engine, DriverIngestConfig::compact(), &cancel)
            } else {
                ingest_pgn_to_workspace(with_missing_res, &dir, engine, DriverIngestConfig::compact(), &cancel)
            };
            assert!(
                matches!(strict_res, Err(RecordError::Unsupported(_))),
                "Strict must reject Fact::Missing with Unsupported for {engine:?}, got {strict_res:?}"
            );
            let db_after_strict = PgnDatabase::open_with_workspace(
                dir.join("base.pgn"),
                dir.join("workspace"),
                DriverIngestConfig::compact(),
            )
            .unwrap();
            assert_eq!(db_after_strict.snapshot(), r_seed.snapshot);
            assert_eq!(db_after_strict.len(), 1);
            drop(db_after_strict);

            // Tolerant rejects ONLY the missing-result record and atomically commits Valid1 + Valid2
            let mut tol_cfg = DriverIngestConfig::compact();
            tol_cfg.replay.parse_options.parse_mode = ParseMode::Tolerant;
            let tol_rep = if bulk {
                ingest_pgn_bulk_to_workspace(with_missing_res, &dir, engine, tol_cfg, &cancel)
            } else {
                ingest_pgn_to_workspace(with_missing_res, &dir, engine, tol_cfg, &cancel)
            }
            .unwrap_or_else(|e| panic!("Tolerant preflight failed for {engine:?}/bulk={bulk}: {e}"));
            assert_eq!(tol_rep.games_committed, 2, "{engine:?}: must commit 2 valid records");
            assert_eq!(tol_rep.total_games, 3, "{engine:?}: seed 1 + valid 2 = 3");
            assert_eq!(tol_rep.rejected_records, 1, "{engine:?}: must reject exactly 1 missing-result record");
            assert!(
                tol_rep.diagnostics.iter().any(|d| d.contains("record 1:") && d.contains("Fact::Missing")),
                "{engine:?}: missing diagnostic for Fact::Missing: {:?}",
                tol_rep.diagnostics
            );

            let db_reopened = PgnDatabase::open_with_workspace(
                dir.join("base.pgn"),
                dir.join("workspace"),
                DriverIngestConfig::compact(),
            )
            .unwrap();
            assert_eq!(db_reopened.len(), 3);
            let recs: Vec<_> = (0..3u64)
                .map(|i| db_reopened.read(&cancel, |s| Ok(s.read_record(GameId(i), &mut ())?.record)).unwrap())
                .collect();
            tol_records.push(recs);
            let _ = std::fs::remove_dir_all(&dir);
        }
        assert_eq!(tol_records[0], tol_records[1], "bulk={bulk}: reopened records diverged between engines");
    }
}
