//! Integration tests for explicit CBVault PGN export profiles (`ChessBase` default vs
//! opt-in `Canonical` via `pgnvault-driver`) and persisted PGN ingest parity
//! (`LegacySplit` vs `PgnVaultNative` into the same writable `PgnDatabase` workspace).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use cbvault::bridge::{Database, GameBuf};
use cbvault::pgn::{
    PgnExportConfig, PgnExportProfile, PgnIngestEngine, PgnOptions, export_span_report_with_options,
    export_span_report_with_profile, ingest_pgn_bulk_to_workspace, ingest_pgn_to_workspace,
};
use cbvault_fixtures::classic::{self, Builder as ClassicBuilder, Tok};
use cbvault_fixtures::twocbh::{self, Builder as TwoCbhBuilder};
use chessdb::GameId;
use chessdb::read::{Database as ChessDbTrait, RecordRead};
use chessdb::record::{Cancel, Error as RecordError};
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

    // 2. Opt-in Canonical profile across 1, 2, 4, 8 workers MUST be byte-identical in monotonic ID order
    let mut canon_ref = Vec::new();
    let (canon_stats, canon_fail) =
        export_span_report_with_profile(&db.base(), &mut canon_ref, 1, 16, 16, 1, 0, PgnExportConfig::canonical(true))
            .unwrap();
    assert_eq!(canon_stats.games, 128, "failures: {canon_fail:?}");
    assert_eq!(canon_stats.failures, 0);
    assert!(canon_fail.is_empty());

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
        // Exact move tree, variations, comments, NAGs, and result match between ChessBase and Canonical!
        assert_eq!(g_can.header.event.name, g_cb.header.event.name);
        assert_eq!(g_can.header.site.name, g_cb.header.site.name);
        assert_eq!(g_can.header.white.name, g_cb.header.white.name);
        assert_eq!(g_can.header.black.name, g_cb.header.black.name);
        assert_eq!(g_can.header.result, g_cb.header.result);
        assert_eq!(g_can.header.white_elo, g_cb.header.white_elo);
        assert_eq!(g_can.header.black_elo, g_cb.header.black_elo);
        assert_eq!(g_can.line, g_cb.line, "move/annotation tree mismatch at game {i}");
    }
}

#[test]
fn canonical_profile_works_on_2cbh_and_explicitly_rejects_unrepresentable_content() {
    // 1. Modern 2CBH fixture with variations, text comment, and NAGs
    let mut b2 = TwoCbhBuilder::new();
    let w = b2.player("Carlsen", "Magnus");
    let bl = b2.player("Caruana", "Fabiano");
    let t = b2.tournament("TwoCbhCanonical", "Oslo", 0);
    let mut board = Board::startpos();
    let words = twocbh::words(&mut board, "e2e4 e7e5 g1f3 b8c6");
    let mv_off = b2.moves(1, &words);
    let ann_bytes = twocbh::annotations(&[
        (0, vec![twocbh::text_annotation(false, 0, "2CBH opening note")]),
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
    let pgn_can = opened.game_pgn_with_profile(1, &mut gbuf, true, PgnExportConfig::canonical(true)).unwrap();
    assert!(pgn_can.contains("[Event \"TwoCbhCanonical\"]"), "{pgn_can}");
    assert!(pgn_can.contains("{2CBH opening note}"), "{pgn_can}");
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

    // 3. Classic fixture with ChessBase-only coloured squares/arrows + before-move comment
    let board = Board::startpos();
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End];
    let stream = classic::encode(&board, &toks, 0, false);
    let move_rec = classic::move_record(0, None, None, &stream);

    // 3a. Before-move comment rejected in canonical (both strict & non-strict)
    let mut b_before = ClassicBuilder::new();
    b_before.game(&move_rec);
    let before_items = vec![classic::text_item(0, true, 0, "Comment before e4")];
    b_before.annotations(&classic::annotation_items(1, &before_items));
    let db_before = b_before.write("canonical-reject-before");
    let opened_b = Database::open(db_before.base()).unwrap();
    assert!(
        opened_b.game_pgn_with_profile(1, &mut gbuf, true, PgnExportConfig::canonical(false)).is_err(),
        "before-move comment must be explicitly rejected in canonical PGN"
    );

    // 3b. ChessBase squares/arrows rejected in strict canonical mode (allowed with omission in non-strict)
    let mut b_gfx = ClassicBuilder::new();
    b_gfx.game(&move_rec);
    let gfx_items = vec![
        classic::squares_item(0, &[(2, 28)]),
        classic::arrows_item(1, &[(4, 12, 28)]),
        classic::text_item(1, false, 0, "After e5"),
    ];
    b_gfx.annotations(&classic::annotation_items(1, &gfx_items));
    let db_gfx = b_gfx.write("canonical-reject-gfx");
    let opened_g = Database::open(db_gfx.base()).unwrap();
    assert!(
        opened_g.game_pgn_with_profile(1, &mut gbuf, true, PgnExportConfig::canonical(true)).is_err(),
        "strict canonical must reject ChessBase-only graphics annotations"
    );
    let non_strict = opened_g.game_pgn_with_profile(1, &mut gbuf, true, PgnExportConfig::canonical(false)).unwrap();
    assert!(non_strict.contains("{After e5}"));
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
    assert_eq!(rep_leg.rejected_records, 0);
    assert_eq!(rep_pv.rejected_records, 0);

    // Reopen BOTH persisted workspaces independently and compare every PlayableRecord verbatim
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

    // Bulk persisted ingest parity
    let dir_bleg = temp_dir("bulk-legacy");
    let dir_bpv = temp_dir("bulk-pgnvault");
    let brep_leg = ingest_pgn_bulk_to_workspace(
        corpus,
        &dir_bleg,
        PgnIngestEngine::LegacySplit,
        DriverIngestConfig::compact(),
        &cancel,
    )
    .unwrap();
    let brep_pv = ingest_pgn_bulk_to_workspace(
        corpus,
        &dir_bpv,
        PgnIngestEngine::PgnVaultNative,
        DriverIngestConfig::compact(),
        &cancel,
    )
    .unwrap();
    assert_eq!(brep_leg.games_committed, 2);
    assert_eq!(brep_pv.games_committed, 2);
    assert_eq!(
        std::fs::read(dir_bleg.join("ingested.pgn")).unwrap(),
        std::fs::read(dir_bpv.join("ingested.pgn")).unwrap()
    );

    // Rejections & diagnostics parity (Strict rejects illegal SAN; Tolerant skips rejected record)
    let bad_corpus = concat!(
        "[Event \"Good\"]\n[White \"A\"]\n[Black \"B\"]\n[Result \"1-0\"]\n\n1. e4 e5 1-0\n\n",
        "[Event \"BadSan\"]\n[White \"C\"]\n[Black \"D\"]\n[Result \"1-0\"]\n\n1. Qxe8 1-0\n"
    )
    .as_bytes();
    let d_s1 = temp_dir("strict-leg");
    let d_s2 = temp_dir("strict-pv");
    assert!(
        ingest_pgn_to_workspace(
            bad_corpus,
            &d_s1,
            PgnIngestEngine::LegacySplit,
            DriverIngestConfig::compact(),
            &cancel
        )
        .is_err()
    );
    assert!(
        ingest_pgn_to_workspace(
            bad_corpus,
            &d_s2,
            PgnIngestEngine::PgnVaultNative,
            DriverIngestConfig::compact(),
            &cancel
        )
        .is_err()
    );

    let mut tol_cfg = DriverIngestConfig::compact();
    tol_cfg.replay.parse_options.parse_mode = ParseMode::Tolerant;
    let d_t1 = temp_dir("tol-leg");
    let d_t2 = temp_dir("tol-pv");
    let rt_leg =
        ingest_pgn_to_workspace(bad_corpus, &d_t1, PgnIngestEngine::LegacySplit, tol_cfg.clone(), &cancel).unwrap();
    let rt_pv = ingest_pgn_to_workspace(bad_corpus, &d_t2, PgnIngestEngine::PgnVaultNative, tol_cfg, &cancel).unwrap();
    assert_eq!(rt_leg.games_committed, rt_pv.games_committed);
    assert_eq!(rt_leg.rejected_records, rt_pv.rejected_records);

    // Cooperative cancellation parity
    let cancelled = Cancel::with_deadline(std::time::Instant::now() - std::time::Duration::from_secs(1));
    let d_c1 = temp_dir("cancel-leg");
    let d_c2 = temp_dir("cancel-pv");
    assert_eq!(
        ingest_pgn_to_workspace(corpus, &d_c1, PgnIngestEngine::LegacySplit, DriverIngestConfig::compact(), &cancelled),
        Err(RecordError::Cancelled)
    );
    assert_eq!(
        ingest_pgn_to_workspace(
            corpus,
            &d_c2,
            PgnIngestEngine::PgnVaultNative,
            DriverIngestConfig::compact(),
            &cancelled
        ),
        Err(RecordError::Cancelled)
    );

    for d in [dir_leg, dir_pv, dir_bleg, dir_bpv, d_s1, d_s2, d_t1, d_t2, d_c1, d_c2] {
        let _ = std::fs::remove_dir_all(d);
    }
}
