// Copyright (c) 2026 the cbvault contributors (MIT License). See LICENSE.

//! Integration tests for CLI `book verify` exit status behavior.

use std::process::Command;

use cbvault_fixtures::TempDb;
use cbvault_fixtures::ctg::{connected_parent_child_book, malformed_unclosed_book, unknown_move_byte_book};

#[test]
fn cli_verify_exits_with_error_on_damaged_book() {
    let temp = TempDb::create("cli_verify_bin_damaged");
    let ctg_bytes = malformed_unclosed_book();
    let path = temp.write(".ctg", &ctg_bytes);

    let status = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["book", "verify", path.to_str().unwrap()])
        .status()
        .expect("run cbvault book verify");

    assert!(!status.success(), "cbvault book verify must exit with non-zero code on damaged book");
}

#[test]
fn cli_verify_exits_with_error_on_unknown_move() {
    let temp = TempDb::create("cli_verify_bin_unknown");
    let ctg_bytes = unknown_move_byte_book();
    let path = temp.write(".ctg", &ctg_bytes);

    let status = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["book", "verify", path.to_str().unwrap()])
        .status()
        .expect("run cbvault book verify");

    assert!(!status.success(), "cbvault book verify must exit with non-zero code on unknown moves");
}

#[test]
fn cli_verify_missing_children_policy() {
    let temp = TempDb::create("cli_verify_bin_children");
    let ctg_bytes = connected_parent_child_book();
    let path = temp.write(".ctg", &ctg_bytes);

    let status_no_children = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["book", "verify", path.to_str().unwrap()])
        .status()
        .expect("run cbvault book verify without --children");
    assert!(
        status_no_children.success(),
        "cbvault book verify without --children should exit 0 even if leaf positions have missing children"
    );

    let status_children = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["book", "verify", path.to_str().unwrap(), "--children"])
        .status()
        .expect("run cbvault book verify with --children");
    assert!(
        !status_children.success(),
        "cbvault book verify with --children must exit nonzero when child positions are missing"
    );
}

#[test]
fn cli_verify_exits_nonzero_on_duplicate_keys_and_corrupt_native_cto() {
    use cbvault_chess::ctg::{key_candidates, stored_form};
    use cbvault_format::ctg::PAGE_SIZE;
    use gigachess::Board;

    let temp = TempDb::create("cli_verify_dup_and_native");
    let st = stored_form(&Board::startpos());
    let (k, l) = key_candidates(&st).next().unwrap();
    let mut entry = Vec::new();
    entry.extend_from_slice(&k[..l]);
    entry.push(1);
    entry.extend_from_slice(&[0u8; 33]);
    let mut page = vec![0u8; PAGE_SIZE];
    let pos = 4 + entry.len();
    page[0..2].copy_from_slice(&2u16.to_be_bytes());
    page[2..4].copy_from_slice(&((4 + 2 * entry.len()) as u16).to_be_bytes());
    page[4..pos].copy_from_slice(&entry);
    page[pos..pos + entry.len()].copy_from_slice(&entry);

    let mut ctg = vec![0u8; PAGE_SIZE];
    ctg.extend_from_slice(&page);
    let path = temp.write(".ctg", &ctg);

    // Duplicate keys fail verify even without --native
    let status_dup = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["book", "verify", path.to_str().unwrap()])
        .status()
        .expect("run cbvault book verify on duplicate keys");
    assert!(!status_dup.success(), "duplicate keys must fail strict verify");

    // Verify --native succeeds with valid single-slot CTO/CTB even with CBVAULT_NO_MMAP=1, and fails when CTO is missing/corrupt
    let clean_path = TempDb::create("cli_verify_native_clean");
    let ctg_clean = connected_parent_child_book();
    let clean = clean_path.write(".ctg", &ctg_clean);
    let status_missing_native = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["book", "verify", clean.to_str().unwrap(), "--native"])
        .status()
        .expect("run --native missing cto");
    assert!(!status_missing_native.success(), "--native must fail when .cto is missing");

    let mut cto = vec![0u8; 20];
    cto[0..4].copy_from_slice(&0x0010_0001u32.to_be_bytes());
    cto[4..8].copy_from_slice(&1u32.to_be_bytes());
    clean_path.write(".cto", &cto);
    let mut ctb = vec![0u8; 12];
    ctb[0..4].copy_from_slice(&0x000c_0001u32.to_be_bytes());
    clean_path.write(".ctb", &ctb);

    let status_ok_unmapped = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .env("CBVAULT_NO_MMAP", "1")
        .args(["book", "verify", clean.to_str().unwrap(), "--native"])
        .status()
        .expect("run --native valid no-mmap");
    assert!(status_ok_unmapped.success(), "--native must pass with valid single-slot cto/ctb under NO_MMAP");

    // Probe works cleanly on unmapped AdaptiveBook via CLI too
    let probe_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .env("CBVAULT_NO_MMAP", "1")
        .args(["book", "probe", clean.to_str().unwrap(), "--json"])
        .output()
        .expect("run book probe no-mmap");
    assert!(probe_out.status.success());
    let stdout = String::from_utf8_lossy(&probe_out.stdout);
    assert!(stdout.contains("\"found\":true"), "unexpected probe output: {stdout}");
}

#[test]
fn cli_info_pgn_meta_and_text_subcommands_work() {
    use cbvault_fixtures::classic::{self, Builder, Tok};

    let board = gigachess::Board::startpos();
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End];
    let stream = classic::encode(&board, &toks, 0, false);
    let mut b = Builder::new();
    b.game(&classic::move_record(0, None, None, &stream));
    let db = b.write("cli_meta_pgn_info");

    let info_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["info", db.base().to_str().unwrap(), "--json"])
        .output()
        .expect("run cbvault info");
    assert!(info_out.status.success());
    let info_json = String::from_utf8_lossy(&info_out.stdout);
    assert!(info_json.contains("\"teams\":"), "expected teams in info json: {info_json}");
    assert!(info_json.contains("\"has_cbj\":"), "expected has_cbj in info json: {info_json}");

    let meta_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["meta", db.base().to_str().unwrap(), "1", "--json"])
        .output()
        .expect("run cbvault meta");
    assert!(meta_out.status.success());
    let meta_json = String::from_utf8_lossy(&meta_out.stdout);
    assert!(meta_json.contains("\"id\":1"), "expected id:1 in meta json: {meta_json}");

    let pgn_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["pgn", db.base().to_str().unwrap(), "--gui-tags"])
        .output()
        .expect("run cbvault pgn --gui-tags");
    assert!(pgn_out.status.success());
    let pgn_text = String::from_utf8_lossy(&pgn_out.stdout);
    assert!(pgn_text.contains("[PlyCount \"2\"]"), "expected PlyCount tag: {pgn_text}");
}

#[test]
fn cli_pgn_explicit_profiles_preserve_default_and_expose_canonical() {
    use cbvault_fixtures::classic::{self, Builder, Tok};
    let board = gigachess::Board::startpos();
    let stream = classic::encode(&board, &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false);
    let rec = classic::move_record(0, None, None, &stream);
    let mut b = Builder::new();
    b.game(&rec);
    b.annotations(&classic::annotation_items(
        1,
        &[classic::text_item(0, false, 0, "Center pawn"), classic::squares_item(1, &[(2, 28)])],
    ));
    let db = b.write("cli_pgn_profiles");

    let def_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["pgn", db.base().to_str().unwrap()])
        .output()
        .expect("run default cbvault pgn");
    assert!(def_out.status.success());

    let cb_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["pgn", db.base().to_str().unwrap(), "--profile", "chessbase"])
        .output()
        .expect("run chessbase cbvault pgn");
    assert!(cb_out.status.success());
    assert_eq!(def_out.stdout, cb_out.stdout, "default profile must match --profile chessbase byte-for-byte");

    // Incompatible --gui-tags + --profile canonical must always fail explicitly
    let bad = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["pgn", db.base().to_str().unwrap(), "--profile", "canonical", "--gui-tags"])
        .output()
        .expect("run invalid flag combo");
    assert!(!bad.status.success());

    #[cfg(feature = "pgnvault")]
    {
        // Non-strict canonical exports cleanly AND surfaces explicit annotation-loss counts on stderr
        let can_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
            .args(["pgn", db.base().to_str().unwrap(), "--profile", "canonical", "--json"])
            .output()
            .expect("run canonical cbvault pgn");
        assert!(can_out.status.success(), "stderr={}", String::from_utf8_lossy(&can_out.stderr));
        let can_text = String::from_utf8_lossy(&can_out.stdout);
        let can_err = String::from_utf8_lossy(&can_out.stderr);
        assert!(can_text.contains("{Center pawn}"), "{can_text}");
        assert!(can_text.contains("1. e4"), "{can_text}");
        assert!(can_err.contains("\"canonical_loss\":{\"affected_games\":1,\"unrepresented_items\":1"), "{can_err}");

        // Strict canonical explicitly rejects the game carrying CB-only graphics
        let strict_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
            .args(["pgn", db.base().to_str().unwrap(), "--profile", "canonical", "--strict-canonical"])
            .output()
            .expect("run strict canonical cbvault pgn");
        assert!(!strict_out.status.success(), "strict canonical must fail on CB-only squares");
    }

    #[cfg(not(feature = "pgnvault"))]
    {
        let can_out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
            .args(["pgn", db.base().to_str().unwrap(), "--profile", "canonical"])
            .output()
            .expect("run canonical without pgnvault feature");
        assert!(!can_out.status.success());
        let err = String::from_utf8_lossy(&can_out.stderr);
        assert!(err.contains("pgnvault"), "expected explicit feature-gate message: {err}");
    }
}

#[cfg(feature = "pgnvault")]
#[test]
fn cli_search_pgn_canonical_json_emits_structured_canonical_loss() {
    use cbvault_fixtures::classic::{self, Builder, Tok};
    let board = gigachess::Board::startpos();
    let stream = classic::encode(&board, &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false);
    let rec = classic::move_record(0, None, None, &stream);
    let mut b = Builder::new();
    let w = b.player("Carlsen", "Magnus");
    let h = b.game(&rec);
    let wb = w.to_be_bytes();
    h[0x09..0x0c].copy_from_slice(&wb[1..4]);
    let items = vec![
        classic::squares_item(0, &[(2, 28)]),
        classic::arrows_item(1, &[(4, 12, 28)]),
        classic::text_item(1, false, 0, "Keep text"),
    ];
    b.annotations(&classic::annotation_items(1, &items));
    let db = b.write("cli_search_canonical_loss_json");

    let out1 = db.dir().join("search_can.pgn");
    let res1 = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args([
            "search",
            db.base().to_str().unwrap(),
            "--white",
            "Carlsen",
            "--pgn",
            out1.to_str().unwrap(),
            "--profile",
            "canonical",
            "--json",
        ])
        .output()
        .expect("run search --pgn --profile canonical --json");
    assert!(res1.status.success(), "stderr={}", String::from_utf8_lossy(&res1.stderr));
    let stdout1 = String::from_utf8_lossy(&res1.stdout);
    assert!(
        stdout1.contains(
            "\"export\":{\"profile\":\"canonical\",\"strict_canonical\":false,\"attempted\":1,\"written\":1,\"failed\":0,\"complete\":true,\"canonical_loss\":{\"affected_games\":1,\"unrepresented_items\":2,\"unresolved_attachments\":0}}"
        ),
        "normal search --json must include structured export + canonical_loss: {stdout1}"
    );

    // Default chessbase --json must stay unchanged (no canonical_loss field)
    let out2 = db.dir().join("search_cb.pgn");
    let res2 = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args(["search", db.base().to_str().unwrap(), "--white", "Carlsen", "--pgn", out2.to_str().unwrap(), "--json"])
        .output()
        .expect("run search --pgn --json");
    assert!(res2.status.success(), "stderr={}", String::from_utf8_lossy(&res2.stderr));
    let stdout2 = String::from_utf8_lossy(&res2.stdout);
    assert!(!stdout2.contains("canonical_loss"), "default search --json must not emit canonical_loss: {stdout2}");
    assert!(
        stdout2.contains(
            "\"export\":{\"profile\":\"chessbase\",\"attempted\":1,\"written\":1,\"failed\":0,\"complete\":true}"
        ),
        "default search --pgn --json must report truthful separate export status: {stdout2}"
    );

    // Human-readable (non-JSON) canonical export still emits stderr omission summary
    let out3 = db.dir().join("search_can_text.pgn");
    let res3 = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args([
            "search",
            db.base().to_str().unwrap(),
            "--white",
            "Carlsen",
            "--pgn",
            out3.to_str().unwrap(),
            "--profile",
            "canonical",
        ])
        .output()
        .expect("run search --pgn --profile canonical");
    assert!(res3.status.success(), "stderr={}", String::from_utf8_lossy(&res3.stderr));
    let stderr3 = String::from_utf8_lossy(&res3.stderr);
    assert!(stderr3.contains("canonical annotation omissions: 1 games affected, 2 ChessBase-only"), "{stderr3}");

    // Strict canonical rejects CB-only graphics explicitly with nonzero exit
    let out4 = db.dir().join("search_can_strict.pgn");
    let res4 = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .args([
            "search",
            db.base().to_str().unwrap(),
            "--white",
            "Carlsen",
            "--pgn",
            out4.to_str().unwrap(),
            "--profile",
            "canonical",
            "--strict-canonical",
            "--json",
        ])
        .output()
        .expect("run search --pgn --profile canonical --strict-canonical --json");
    assert!(!res4.status.success(), "strict canonical must fail on CB-only graphics");
    let stdout4 = String::from_utf8_lossy(&res4.stdout);
    assert!(
        stdout4.contains(
            "\"export\":{\"profile\":\"canonical\",\"strict_canonical\":true,\"attempted\":1,\"written\":0,\"failed\":1,\"complete\":false,\"canonical_loss\":{\"affected_games\":0,\"unrepresented_items\":0,\"unresolved_attachments\":0}}"
        ),
        "strict canonical failure JSON must report export attempted=1, written=0, failed=1, complete=false separately from search results: {stdout4}"
    );
    assert_eq!(std::fs::read(&out4).unwrap().len(), 0, "strict canonical failure must write no PGN bytes");
}
