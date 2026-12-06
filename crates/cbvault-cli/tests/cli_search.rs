// Copyright (c) 2026 the cbvault contributors (MIT License). See LICENSE.

//! Integration tests for `cbvault search`: the options reach the query, the
//! JSON is the matches, and a bad option is an error rather than a search.

use std::process::Command;

use cbvault_fixtures::TempDb;
use cbvault_fixtures::classic::{self, Builder, Tok};
use gigachess::Board;

/// Three games: Morphy-Anderssen 1-0 (2600/2500), Anderssen-Morphy 0-1
/// (2500/2600), Carlsen-Morphy ½ (2850/2600), and a guiding text.
fn db(name: &str) -> TempDb {
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false),
    );
    let mut b = Builder::new();
    let carlsen = b.player("Carlsen", "Magnus");
    for (white, black, result, elo) in
        [(0u32, 1u32, 2u8, (2600u16, 2500u16)), (1, 0, 0, (2500, 2600)), (carlsen, 0, 1, (2850, 2600))]
    {
        let h = b.game(&record);
        h[0x09..0x0c].copy_from_slice(&white.to_be_bytes()[1..]);
        h[0x0c..0x0f].copy_from_slice(&black.to_be_bytes()[1..]);
        h[0x1b] = result;
        h[0x1f..0x21].copy_from_slice(&elo.0.to_be_bytes());
        h[0x21..0x23].copy_from_slice(&elo.1.to_be_bytes());
    }
    b.text(&[(0, b"A guiding text")]);
    b.write(name)
}

fn search(temp: &TempDb, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
        .arg("search")
        .arg(temp.base())
        .args(args)
        .output()
        .expect("run cbvault search");
    if !out.status.success() {
        eprintln!("cbvault search {args:?}: {}\n{}", out.status, String::from_utf8_lossy(&out.stderr));
    }
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn search_options_reach_the_query() {
    let temp = db("cli_search_options");
    let (ok, json) = search(&temp, &["--white", "Morphy", "--ignore-colours", "--wins-only", "--json"]);
    assert!(ok);
    assert!(json.starts_with("{\"matches\":2,"), "{json}");
    assert!(json.contains("\"id\":1,") && json.contains("\"id\":2,"), "{json}");

    let (_, json) = search(&temp, &["--elo", "2550-", "--elo-mode", "both", "--result", "1/2", "--json"]);
    assert!(json.starts_with("{\"matches\":1,"), "{json}");
    assert!(json.contains("\"white\":\"Carlsen, Magnus\""), "{json}");

    let (_, json) = search(&temp, &["--text", "--json"]);
    assert!(json.starts_with("{\"matches\":1,"), "{json}");
}

#[test]
fn search_writes_the_matches_as_pgn() {
    let temp = db("cli_search_pgn");
    let out = temp.dir().join("found.pgn");
    let (ok, _) = search(&temp, &["--black", "Anderssen", "--pgn", out.to_str().unwrap()]);
    assert!(ok);
    let pgn = std::fs::read_to_string(&out).expect("the PGN file");
    assert_eq!(pgn.matches("[Event ").count(), 1, "{pgn}");
    assert!(pgn.contains("[Black \"Anderssen\"]"), "{pgn}");
}

#[test]
fn a_bad_option_is_an_error_not_a_search() {
    let temp = db("cli_search_bad");
    assert!(!search(&temp, &["--elo-mode", "median"]).0);
    assert!(!search(&temp, &["--year", "2026.13"]).0);
    assert!(!search(&temp, &["--wins-only"]).0, "wins only needs a White player");
    assert!(!search(&temp, &["--time-control", "blitz"]).0, "a classic database cannot tell the time control");
}

#[test]
fn metadata_listing_does_not_decode_moves() {
    let temp = db("cli_search_no_moves");
    let moves = temp.base().with_extension("cbg");
    // Keep the member present for database opening, but make move frames unreadable.
    std::fs::write(&moves, []).expect("truncate fixture moves");
    let (ok, json) = search(&temp, &["--white", "Morphy", "--json", "--no-mmap"]);
    assert!(ok && json.contains("Morphy"), "{json}");
    let out = temp.dir().join("incomplete.pgn");
    assert!(!search(&temp, &["--pgn", out.to_str().unwrap()]).0);
}

#[test]
fn search_cannot_overwrite_database_members() {
    let temp = db("cli_search_safe_export");
    let member = temp.base().with_extension("cbh");
    let bytes = std::fs::read(&member).unwrap();
    assert!(!search(&temp, &["--pgn", member.to_str().unwrap()]).0);
    assert_eq!(std::fs::read(&member).unwrap(), bytes);
}

#[test]
fn invalid_combinations_and_bounded_listing() {
    let temp = db("cli_search_bounds");
    for args in
        [&["--elo-mode", "both"][..], &["--elo-diff-min", "10", "--elo-diff-max", "30"], &["--from", "3", "--to", "1"]]
    {
        assert!(!search(&temp, args).0);
    }
    let (ok, json) = search(&temp, &["--limit", "1", "--json"]);
    assert!(ok);
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    assert_eq!(json.matches("\"id\":").count(), 1);
}

#[test]
fn id_only_export_is_ordered_and_has_exact_count() {
    let temp = db("cli_search_ids");
    let (ok, text) = search(&temp, &["--ids-only", "--limit", "0"]);
    assert!(ok);
    assert_eq!(text, "1\n2\n3\n");
    let (ok, json) = search(&temp, &["--ids-only", "--limit", "1", "--json"]);
    assert!(ok);
    assert!(json.starts_with("{\"matches\":3,"));
    assert!(json.contains("\"ids\":[1]"));
}

#[test]
fn position_options_reach_the_query() {
    let temp = db("cli_search_position");
    // Every game is 1.e4 e5: the e-pawns meet on e4 and e5 on move 1.
    let (ok, json) = search(&temp, &["--look-for", "Pe4 pe5", "--json"]);
    assert!(ok);
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "Pe4", "--exclude", "pe5", "--length", "2", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    // d4 reflected left to right is e4.
    let (_, json) = search(&temp, &["--look-for", "Pd4", "--white", "Carlsen", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "Pd4", "--mirror", "v", "--white", "Carlsen", "--json"]);
    assert!(json.starts_with("{\"matches\":1,") && json.contains("\"id\":3,"), "{json}");
    // The horizontal mirror swaps colours: a black pawn on e4 becomes a white
    // pawn on e5, not the black pawn that stands there.
    let (_, json) = search(&temp, &["--look-for", "pe4", "--mirror", "h", "--last-move", "1", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "pe4", "--mirror", "hv", "--last-move", "1", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "Pe2", "--first-move", "2", "--last-move", "2", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(
        &temp,
        &["--look-for", "Pe4", "--first-move", "1", "--last-move", "1", "--move-numbering", "relative", "--json"],
    );
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "Pe4", "--records", "games", "--json"]);
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "Pe4", "--records", "analysis", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(&temp, &["--look-for", "Pe4", "--records", "all", "--include-variations", "--json"]);
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    for bad in [
        &["--look-for", "Ki9"][..],
        &["--look-for", "Ke1", "--move-numbering", "invalid"],
        &["--look-for", "Ke1", "--records", "invalid"],
        &["--text", "--records", "all"],
        &["--mirror", "x", "--look-for", "Ke1"],
        &["--look-for", "Ke1", "--sacrifice"],
        &["--first-move", "5", "--last-move", "2", "--look-for", "Ke1"],
    ] {
        assert!(!search(&temp, bad).0, "{bad:?}");
    }
}

#[test]
fn material_options_reach_the_query() {
    let temp = db("cli_search_material");
    // Every game is 1.e4 e5: nothing is taken.
    let (ok, json) = search(&temp, &["--white-material", "Q1 R2 M4 P8 T8", "--black-material", "P8", "--json"]);
    assert!(ok);
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    let (_, json) = search(&temp, &["--white-material", "P7", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(&temp, &["--material-flags", "symmetric,both-wings", "--white", "Carlsen", "--json"]);
    assert!(json.starts_with("{\"matches\":1,") && json.contains("\"id\":3,"), "{json}");
    let (_, json) = search(&temp, &["--material-from-fen", "4k3/8/8/8/8/8/8/4K3 w - - 0 1", "--json"]);
    assert!(json.starts_with("{\"matches\":0,"), "{json}");
    let (_, json) = search(&temp, &["--white-pawns", "!doubled,!isolated", "--material-length", "3", "--json"]);
    assert!(json.starts_with("{\"matches\":3,"), "{json}");
    for bad in [
        &["--white-material", "K1"][..],
        &["--white-pawns", "hanging"],
        &["--material-flags", "sideways"],
        &["--material-flags", "tablebases"],
        &["--material-flags", "symmetric,not-symmetric"],
        &["--white-material", "R2..1"],
    ] {
        assert!(!search(&temp, bad).0, "{bad:?}");
    }
}
