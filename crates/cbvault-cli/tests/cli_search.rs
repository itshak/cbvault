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

/// The same four games in either format: (1) "A dramatic finish; café" after the
/// first move, `!!` and a coloured square; (2) "dramatically" on the record
/// and an arrow; (3) only a `?`; (4) no annotations.
fn annotated_db(native: bool, name: &str) -> TempDb {
    if native {
        use cbvault_fixtures::twocbh;
        fn absent_entities(h: &mut [u8; 192]) {
            twocbh::set_entities(h, -1, -1, -1);
            twocbh::set_annotator(h, -1);
            twocbh::set_source(h, -1);
            twocbh::set_teams(h, -1, -1);
            h[0x50..0x58].copy_from_slice(&(-1i64).to_le_bytes());
        }
        let temp = TempDb::create(name);
        let mut b = twocbh::Builder::new();
        let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
        for blocks in [
            vec![(
                0,
                vec![
                    twocbh::text_annotation(false, 1, "A dramatic finish; café"),
                    twocbh::symbols_annotation(3, 0, 0),
                    twocbh::squares_annotation(&[(2, "e4")]),
                ],
            )],
            vec![
                (-1, vec![twocbh::text_annotation(false, 1, "Played dramatically")]),
                (0, vec![twocbh::arrows_annotation(&[(4, "e2", "e4")])]),
            ],
            vec![(0, vec![twocbh::symbols_annotation(2, 0, 0)])],
        ] {
            let ann = b.annotations(&twocbh::annotations(&blocks));
            let header = b.annotated_game(moves, ann);
            absent_entities(header);
            twocbh::set_elos(header, 2500, 2400);
        }
        absent_entities(b.game(moves));
        b.write_to(&temp);
        temp
    } else {
        let record = classic::move_record(
            0,
            None,
            None,
            &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
        );
        let mut b = Builder::new();
        let h = b.game(&record);
        h[0x1f..0x21].copy_from_slice(&2500u16.to_be_bytes());
        h[0x21..0x23].copy_from_slice(&2400u16.to_be_bytes());
        b.annotations(&classic::annotation_items(
            1,
            &[
                classic::text_item(0, false, 42, "A dramatic finish; café"),
                classic::symbols_item(0, 3, 0, 0),
                classic::squares_item(0, &[(2, 29)]),
            ],
        ));
        let h = b.game(&record);
        h[0x1f..0x21].copy_from_slice(&2500u16.to_be_bytes());
        h[0x21..0x23].copy_from_slice(&2400u16.to_be_bytes());
        b.annotations(&classic::annotation_items(
            2,
            &[classic::text_item(-1, false, 42, "Played dramatically"), classic::arrows_item(0, &[(4, 26, 28)])],
        ));
        let h = b.game(&record);
        h[0x1f..0x21].copy_from_slice(&2500u16.to_be_bytes());
        h[0x21..0x23].copy_from_slice(&2400u16.to_be_bytes());
        b.annotations(&classic::annotation_items(3, &[classic::symbols_item(0, 2, 0, 0)]));
        b.game(&record);
        b.write(name)
    }
}

fn ids(temp: &TempDb, args: &[&str]) -> String {
    let mut all = vec!["--ids-only", "--limit", "0"];
    all.extend_from_slice(args);
    let (ok, text) = search(temp, &all);
    assert!(ok, "{args:?}");
    text.split_whitespace().collect::<Vec<_>>().join(",")
}

#[test]
fn annotation_options_reach_the_query() {
    for native in [false, true] {
        let temp = annotated_db(native, &format!("cli_search_annotations_{native}"));
        let t = &temp;
        assert_eq!(ids(t, &["--annotation-text", "dramatic"]), "1,2", "native={native}");
        assert_eq!(ids(t, &["--annotation-text", "DRAMATIC", "--whole-word"]), "1");
        assert_eq!(ids(t, &["--annotation-text", "finish", "--annotation-text", "dramatically"]), "1,2");
        assert_eq!(ids(t, &["--annotation-text", "nowhere"]), "");
        assert_eq!(ids(t, &["--symbols", "!!"]), "1");
        assert_eq!(ids(t, &["--symbols", "$2"]), "3");
        assert_eq!(ids(t, &["--annotations", "colours"]), "1,2");
        assert_eq!(ids(t, &["--annotations", "any-symbols"]), "1,3");
        assert_eq!(ids(t, &["--annotations", "any-text,any-symbols"]), "1");
        assert_eq!(ids(t, &["--annotations", "colours", "--symbols", "!!"]), "1");
        assert_eq!(ids(t, &["--annotations", "training"]), "");
        assert_eq!(ids(t, &["--annotation-text", "CAFE", "--whole-word"]), "1");
        assert_eq!(ids(t, &["--symbols", "$65535"]), "");
        for scope in ["games", "all"] {
            assert_eq!(ids(t, &["--records", scope, "--annotations", "colors"]), "1,2");
        }
        assert_eq!(ids(t, &["--records", "analysis", "--annotations", "colors"]), "");
        assert_eq!(
            ids(
                t,
                &[
                    "--annotation-text",
                    "dramatic",
                    "--elo",
                    "2300-",
                    "--elo-mode",
                    "both",
                    "--look-for",
                    "Pe4",
                    "--white-material",
                    "P8"
                ]
            ),
            "1,2"
        );
        assert_eq!(
            ids(
                t,
                &[
                    "--annotation-text",
                    "dramatic",
                    "--elo",
                    "2600-",
                    "--elo-mode",
                    "both",
                    "--look-for",
                    "Pe4",
                    "--white-material",
                    "P8"
                ]
            ),
            ""
        );
        assert_eq!(ids(t, &["--annotation-text", "dramatic", "--look-for", "Pe4", "--white-material", "P7"]), "");
        assert_eq!(ids(t, &["--annotation-text", "dramatic", "--look-for", "Pd4"]), "");
        assert_eq!(ids(t, &["--annotation-text", "dramatic", "--no-mmap", "--threads", "1"]), "1,2");
        let (ok, json) = search(t, &["--annotation-text", "dramatic", "--ids-only", "--limit", "1", "--json"]);
        assert!(ok && json.starts_with("{\"matches\":2,") && json.contains("\"ids\":[1]"), "{json}");

        for bad in [
            &["--whole-word"][..],
            &["--annotation-text", " "],
            &["--annotation-text", "a", "--annotation-text", "b", "--annotation-text", "c"],
            &["--symbols", "!!,?"],
            &["--symbols", "$0"],
            &["--symbols", "$65536"],
            &["--text", "--annotation-text", "dramatic"],
            &["--annotations", "variations"],
            &["--annotations", "critical-endgame"],
            &["--annotations", "960"],
            &["--annotations", "deleted"],
            &["--annotations", "sideways"],
            &["--annotations", ""],
            &["--annotations", " "],
            &["--annotations", ","],
            &["--annotations", "training,"],
            &["--annotations", ",training"],
            &["--annotations", "training,,any-text"],
        ] {
            assert!(!search(t, bad).0, "native={native} {bad:?}");
        }
    }
}

#[test]
fn corrupt_annotation_data_is_an_error_not_a_miss() {
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    let mut b = Builder::new();
    b.game(&record);
    b.annotations(&classic::annotation_items(1, &[classic::text_item(0, false, 42, "dramatic")]));
    let h = b.game(&record);
    h[5..9].copy_from_slice(&u32::MAX.to_be_bytes());
    let temp = b.write("cli_search_annotations_corrupt");
    assert!(!search(&temp, &["--annotation-text", "dramatic"]).0);
    assert_eq!(ids(&temp, &["--white", "nobody-at-all"]), "", "header-only searches still run");
}

#[test]
fn annotation_help_is_a_separate_topic() {
    let help = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_cbvault")).args(args).output().expect("run cbvault");
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr)
    };
    let topic = help(&["search", "--help", "annotations"]);
    assert!(topic.contains("--annotation-text") && topic.contains("--whole-word"), "{topic}");
    let legacy = help(&["search", "--help"]);
    assert!(!legacy.contains("--annotation-text"));
    assert_eq!(help(&["search", "annotations", "--help"]), legacy);
    assert_eq!(help(&["search", "--white", "annotations", "--help"]), legacy);
}

#[test]
fn annotation_exact_errors_and_exit_codes() {
    for native in [false, true] {
        let t = annotated_db(native, &format!("annotation-errors-{native}"));
        for (args, reason) in [
            (&["--annotations", "critical-endgame"][..], "Unsupported"),
            (&["--annotations", ""][..], "Invalid"),
            (&["--annotations", "unknown"][..], "Invalid"),
            (&["--annotation-text", " "][..], "Invalid"),
            (&["--whole-word"][..], "Invalid"),
            (&["--symbols", "$+1"][..], "Invalid"),
            (&["--symbols", "!!,"][..], "Invalid"),
            (&["--symbols", "!! ?"][..], "Invalid"),
            (&["--symbols", "$65536"][..], "Invalid"),
            (&["--symbols", "?", "--symbols", "!"][..], "Invalid"),
        ] {
            let out = Command::new(env!("CARGO_BIN_EXE_cbvault"))
                .arg("search")
                .arg(t.base())
                .args(args)
                .arg("--json")
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{args:?}");
            assert!(out.stdout.is_empty(), "{args:?}");
            assert!(String::from_utf8_lossy(&out.stderr).contains(reason), "{args:?}: {:?}", out.stderr);
        }
    }
}

#[test]
fn annotation_eligibility_excludes_deleted_and_guiding_text() {
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    let mut cb = Builder::new();
    for id in 1..=2 {
        let h = cb.game(&record);
        if id == 2 {
            h[0] |= 0x80;
        }
        cb.annotations(&classic::annotation_items(id, &[classic::text_item(0, false, 42, "eligible target")]));
    }
    cb.text(&[(0, b"eligible target")]);
    let old = cb.write("annotation-eligibility-classic");
    use cbvault_fixtures::twocbh;
    let modern = TempDb::create("annotation-eligibility-modern");
    let mut b = twocbh::Builder::new();
    let author = b.player("Analyst", "Test");
    let title = b.tag("Study");
    let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    let ann = b.annotations(&twocbh::annotations(&[(0, vec![twocbh::text_annotation(false, 0, "eligible target")])]));
    b.annotated_game(moves, ann);
    b.analysis(title, author, moves)[0x10..0x18].copy_from_slice(&ann.to_le_bytes());
    b.deleted_game(moves)[0x10..0x18].copy_from_slice(&ann.to_le_bytes());
    b.text(title, author, moves);
    b.write_to(&modern);
    for (t, analysis, all) in [(&old, "", "1"), (&modern, "2", "1,2")] {
        for (scope, expected) in [("games", "1"), ("analysis", analysis), ("all", all)] {
            assert_eq!(ids(t, &["--records", scope, "--annotation-text", "eligible target"]), expected);
        }
    }
}

#[test]
fn legacy_error_usage_remains_byte_identical_to_help() {
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_cbvault")).args(args).output().unwrap();
    let help = run(&["search", "--help"]);
    assert!(help.status.success());
    let usage = String::from_utf8(help.stdout).unwrap();
    for (args, prefix) in [
        (&["search"][..], ""),
        (&["search", "--unknown-legacy-flag"][..], "unknown option \"--unknown-legacy-flag\"\n\n"),
        (&["search", "first", "second"][..], ""),
    ] {
        let out = run(args);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let error = String::from_utf8(out.stderr).unwrap();
        assert_eq!(error, format!("error: {prefix}{usage}"));
    }
}

#[test]
fn manoeuvre_options_reach_the_query() {
    // 1.e4 e5 in all three games; the moves decide, the players narrow.
    let t = db("cli_search_manoeuvres");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4; bPe7e5"]), "1,2,3");
    assert_eq!(ids(&t, &["--manoeuvre", "bPe7e5; wPe2e4"]), "");
    assert_eq!(ids(&t, &["--manoeuvre", "bPe7e5; wPe2e4", "--manoeuvre-any-order"]), "1,2,3");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4", "--white", "Carlsen"]), "3");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe7e5"]), "");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe7e5x0; bPe2e4", "--manoeuvre-any-order"]), "");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4; bPe7e5", "--manoeuvre-length", "1", "--manoeuvre-mirror"]), "1,2,3");
    // 1...e5 leads to a position of move 2.
    assert_eq!(ids(&t, &["--manoeuvre", "bPe7e5", "--manoeuvre-moves", "2-2"]), "1,2,3");
    assert_eq!(ids(&t, &["--manoeuvre", "bPe7e5", "--manoeuvre-moves", "0-1"]), "");
    // The letters of the "Tactics" boxes; 1.e4 is none of them.
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4!pinfrk"]), "");
    // The flag alone does not add a "Position" page.
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4", "--include-variations"]), "1,2,3");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4", "--look-for", "Pe4 pe5"]), "1,2,3");
    assert_eq!(ids(&t, &["--manoeuvre", "wPe2e4", "--look-for", "Pd4"]), "");
    for (args, reason) in [
        (&["--manoeuvre", ""][..], "Invalid"),
        (&["--manoeuvre", "wNg5"][..], "Invalid"),
        (&["--manoeuvre", "wPe2e4fork"][..], "Invalid"),
        (&["--manoeuvre", "wPe2e4", "--manoeuvre", "bPe7e5"][..], "Invalid"),
        (&["--manoeuvre-mirror"][..], "Invalid"),
        (&["--manoeuvre-moves", "5-10"][..], "Invalid"),
        (&["--manoeuvre", "wPe2e4", "--manoeuvre-moves", "9"][..], "Invalid"),
        (&["--manoeuvre", "wPe2e4", "--manoeuvre-moves", "9-2"][..], "Invalid"),
        (&["--manoeuvre", "wPe2e4", "--manoeuvre-length", "x"][..], "Invalid"),
        (&["--manoeuvre", "wNb1a3^"][..], "Unsupported"),
        (&["--manoeuvre", "bK??e8:"][..], "Unsupported"),
        (&["--manoeuvre", "~wPe2e4"][..], "Unsupported"),
        (&["--manoeuvre", "wPe2e4", "--text"][..], "Unsupported"),
        (&["--manoeuvre", "wPe2e4", "--move-numbering", "relative"][..], "not supported"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_cbvault")).arg("search").arg(t.base()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason), "{args:?}: {:?}", out.stderr);
    }
    let help = Command::new(env!("CARGO_BIN_EXE_cbvault")).args(["search", "--help", "manoeuvres"]).output().unwrap();
    assert!(String::from_utf8_lossy(&help.stdout).contains("--manoeuvre-any-order"));
    let help = String::from_utf8_lossy(&help.stdout);
    for (_, letters) in cbvault::query::Themes::ALL {
        assert!(help.contains(&format!("{letters} ")), "{letters}");
    }
}

#[test]
fn attack_options_reach_the_query() {
    // 1.e4 e5 in all three games.
    let t = db("cli_search_attacks");
    assert_eq!(ids(&t, &["--attacked", "wNb1", "--defended-by", "R"]), "1,2,3");
    assert_eq!(ids(&t, &["--attacked", "wNb1", "--defended-by", "RR"]), "");
    assert_eq!(ids(&t, &["--attacked", "wPf2", "--defended-by", "K", "--attack-exact"]), "1,2,3");
    assert_eq!(ids(&t, &["--attacked", "wPf2", "--defended-by", "K*", "--attack-exact"]), "");
    assert_eq!(ids(&t, &["--attacked", "bP", "--attacked-by", "P"]), "");
    // The other pages narrow, and the flag alone does not add a "Position" page.
    let page = ["--attacked", "wPd2", "--defended-by", "QBNK"];
    assert_eq!(ids(&t, &[&page[..], &["--white", "Carlsen"]].concat()), "3");
    assert_eq!(ids(&t, &[&page[..], &["--include-variations"]].concat()), "1,2,3");
    assert_eq!(ids(&t, &[&page[..], &["--manoeuvre", "wPe2e4"]].concat()), "1,2,3");
    assert_eq!(ids(&t, &[&page[..], &["--manoeuvre", "wPd2d4"]].concat()), "");
    for (args, reason) in [
        (&["--attacked", "bN"][..], "Invalid"),
        (&["--attacked", "bN", "--attack-exact"][..], "Invalid"),
        (&["--attacked", "bK", "--attacked-by", "R"][..], "Invalid"),
        (&["--attacked", "", "--attacked-by", "R"][..], "Invalid"),
        (&["--attacked", "bN", "--attacked-by", ""][..], "Invalid"),
        (&["--attacked", "bN", "--attacked-by", "R", "--defended-by", ""][..], "Invalid"),
        (&["--attacked", "bN", "--attacked-by", "R", "--attacked-by", "B"][..], "Invalid"),
        (&["--attacked", "bN", "--attacked", "bB", "--attacked-by", "R"][..], "Invalid"),
        (&["--attacked-by", "R"][..], "Invalid"),
        (&["--defended-by", "R"][..], "Invalid"),
        (&["--attack-exact"][..], "Invalid"),
        (&["--attacked", "bN", "--attacked-by", "R", "--text"][..], "Unsupported"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_cbvault")).arg("search").arg(t.base()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason), "{args:?}: {:?}", out.stderr);
    }
    let help = Command::new(env!("CARGO_BIN_EXE_cbvault")).args(["search", "--help", "attacks"]).output().unwrap();
    assert!(String::from_utf8_lossy(&help.stdout).contains("--attack-exact"));
}
