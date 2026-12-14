//! The "Game data" search over generated classic and 2CBH databases: every
//! field alone, combined, and the queries that must be refused.

use cbvault::bridge::{Database, Range, SearchContext};
mod support;
use cbvault::query::NativeQueryError;
use cbvault::query::{NativeQuerySession, TextMatch, TimeControl, contracts as q};
use q::DateRange;
use support::*;

use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_fixtures::twocbh;
use gigachess::Board;

/// The date field both formats pack: year, month and day in one integer.
fn packed(year: u32, month: u32, day: u32) -> u32 {
    year << 9 | month << 5 | day
}

/// The ECO field of `code` (0-499) and `sub`.
fn eco(code: u16, sub: u16) -> u16 {
    (code + 1) * 128 + sub
}

/// One game's header fields, as the test sets them.
struct Game {
    white: u32,
    black: u32,
    tournament: u32,
    annotator: u32,
    date: (u32, u32, u32),
    result: u8,
    elo: (u16, u16),
    eco: u16,
    moves: u8,
    mate: bool,
}

/// The five games both databases hold, in this order:
///
/// 1. Morphy-Anderssen, Paris 1858.12.27, 1-0, 2600/2500, C50, 30 moves
/// 2. Anderssen-Morphy, Paris 1858.12.28, 0-1, 2500/2600, B20, 40 moves
/// 3. González-Carlsen, Wijk aan Zee (NED) 2026.01.20, ½, 2700/2850, E99/3,
///    22 moves, annotated by Kasparov
/// 4. Carlsen-González, Wijk aan Zee 2026.11.05, 0-0, -/2700, A00, 10 moves
/// 5. Morphy-Anderssen 2025.06.01, 0-1 by fool's mate, no ECO, 2 moves
///
/// Players 0 and 1 are Morphy and Anderssen, 2 González and 3 Carlsen;
/// tournament 0 is Paris and 1 Wijk aan Zee; annotator 1 is Kasparov.
fn games() -> Vec<Game> {
    let g = |white, black, tournament, annotator, date, result, elo, eco, moves, mate| Game {
        white,
        black,
        tournament,
        annotator,
        date,
        result,
        elo,
        eco,
        moves,
        mate,
    };
    vec![
        g(0, 1, 0, 0, (1858, 12, 27), 2, (2600, 2500), eco(50, 0), 30, false),
        g(1, 0, 0, 0, (1858, 12, 28), 0, (2500, 2600), eco(120, 0), 40, false),
        g(2, 3, 1, 1, (2026, 1, 20), 1, (2700, 2850), eco(499, 3), 22, false),
        g(3, 2, 1, 0, (2026, 11, 5), 7, (0, 2700), eco(0, 0), 10, false),
        g(0, 1, 0, 0, (2025, 6, 1), 0, (0, 0), 0, 2, true),
    ]
}

/// The classic database: the five games and a guiding text (record 6).
fn classic_db(name: &str) -> cbvault_fixtures::TempDb {
    classic_records(name, games())
}
fn classic_records(name: &str, records: Vec<Game>) -> cbvault_fixtures::TempDb {
    let board = Board::startpos();
    let quiet = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&board, &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false),
    );
    let mate = classic::move_record(
        0,
        None,
        None,
        &classic::encode(
            &board,
            &[Tok::Mv("f2f3"), Tok::Mv("e7e5"), Tok::Mv("g2g4"), Tok::Mv("d8h4"), Tok::End],
            0,
            false,
        ),
    );
    let mut b = Builder::new();
    b.player("González", "José");
    b.player("Carlsen", "Magnus");
    b.tournament("Wijk aan Zee", "NED");
    b.annotator("Kasparov");
    for g in records {
        let h = b.game(if g.mate { &mate } else { &quiet });
        h[0x09..0x0c].copy_from_slice(&g.white.to_be_bytes()[1..]);
        h[0x0c..0x0f].copy_from_slice(&g.black.to_be_bytes()[1..]);
        h[0x0f..0x12].copy_from_slice(&g.tournament.to_be_bytes()[1..]);
        h[0x12..0x15].copy_from_slice(&g.annotator.to_be_bytes()[1..]);
        h[0x18..0x1b].copy_from_slice(&packed(g.date.0, g.date.1, g.date.2).to_be_bytes()[1..]);
        h[0x1b] = g.result;
        h[0x1f..0x21].copy_from_slice(&g.elo.0.to_be_bytes());
        h[0x21..0x23].copy_from_slice(&g.elo.1.to_be_bytes());
        h[0x23..0x25].copy_from_slice(&g.eco.to_be_bytes());
        h[0x2d] = g.moves;
    }
    b.text(&[(0, b"A guiding text")]);
    b.write(name)
}

/// The 2CBH database: the same five games, with Paris a classical event and
/// Wijk aan Zee a blitz one. Its annotator is a player, as in a real 2CBH
/// set: Kasparov is player 4.
fn twocbh_db(name: &str) -> cbvault_fixtures::TempDb {
    twocbh_records(name, games())
}
fn twocbh_records(name: &str, records: Vec<Game>) -> cbvault_fixtures::TempDb {
    let temp = cbvault_fixtures::TempDb::create(name);
    let mut b = twocbh::Builder::new();
    for (last, first) in [("Morphy", "Paul"), ("Anderssen", "Adolf"), ("González", "José"), ("Carlsen", "Magnus")] {
        b.player(last, first);
    }
    let kasparov = b.player("Kasparov", "Garry");
    b.tournament_with_type("Paris", "FRA", 0, 0);
    b.tournament_with_type("Wijk aan Zee", "NED", 0, 0x20);
    let mut board = Board::startpos();
    let quiet = b.moves(1, &twocbh::words(&mut board, "e2e4 e7e5"));
    let mut board = Board::startpos();
    let mate = b.moves(1, &twocbh::words(&mut board, "f2f3 e7e5 g2g4 d8h4"));
    for g in records {
        let rec = b.game(if g.mate { mate } else { quiet });
        twocbh::set_entities(rec, i64::from(g.white), i64::from(g.black), i64::from(g.tournament));
        let annotator = if g.annotator == 1 { kasparov } else { -1 };
        rec[0x30..0x38].copy_from_slice(&annotator.to_le_bytes());
        rec[0x38..0x40].copy_from_slice(&(-1i64).to_le_bytes());
        twocbh::set_teams(rec, -1, -1);
        rec[0x50..0x58].copy_from_slice(&(-1i64).to_le_bytes());
        rec[0x58] = g.result;
        twocbh::set_elos(rec, g.elo.0 as i16, g.elo.1 as i16);
        rec[0x80..0x82].copy_from_slice(&g.eco.to_le_bytes());
        rec[0x8a..0x8c].copy_from_slice(&i16::from(g.moves).to_le_bytes());
        rec[0xbc..0xc0].copy_from_slice(&packed(g.date.0, g.date.1, g.date.2).to_le_bytes());
    }
    b.write_to(&temp);
    temp
}

fn ids(db: &Database, query: &FixtureCriteria) -> Vec<u32> {
    let one = search(db, query, 1).expect("a search").ids;
    let many = search(db, query, 4).expect("a parallel search").ids;
    assert_eq!(one, many, "the thread count does not change the answer");
    one
}

fn white(last: &str) -> FixtureCriteria {
    FixtureCriteria { white: FixturePlayer::parse(last), ..FixtureCriteria::default() }
}

/// The checks both generations must pass alike.
fn shared_checks(db: &Database, classic_count: bool) {
    let q = FixtureCriteria::default;
    assert_eq!(ids(db, &q()), [1, 2, 3, 4, 5], "an empty query is every game, and only games");

    // Players, colours and wins.
    assert_eq!(ids(db, &white("Morphy")), [1, 5]);
    assert_eq!(ids(db, &FixtureCriteria { ignore_colours: true, ..white("Morphy") }), [1, 2, 5]);
    assert_eq!(ids(db, &FixtureCriteria { ignore_colours: true, wins_only: true, ..white("Morphy") }), [1, 2]);
    assert_eq!(ids(db, &FixtureCriteria { wins_only: true, ..white("Morphy") }), [1]);
    assert_eq!(ids(db, &white("gonzalez")), [3], "case and accents fold away");
    assert_eq!(ids(db, &white("Gonza\u{301}lez")), [3]);
    assert_eq!(ids(db, &FixtureCriteria { ignore_colours: true, ..white("GONZ") }), [3, 4]);
    assert_eq!(ids(db, &white(", Magnus")), [4], "a forename alone");
    assert!(ids(db, &white("arlsen")).is_empty(), "names match from their start by default");
    assert_eq!(ids(db, &FixtureCriteria { names_match: TextMatch::Contains, ..white("arlsen") }), [4]);
    let both = FixtureCriteria { black: FixturePlayer::parse("Carlsen"), ignore_colours: true, ..white("González") };
    assert_eq!(ids(db, &both), [3, 4]);

    // Tournament and annotator.
    assert_eq!(ids(db, &FixtureCriteria { tournament: Some("wijk".into()), ..q() }), [3, 4]);
    assert_eq!(ids(db, &FixtureCriteria { tournament: Some("NED".into()), ..q() }), [3, 4], "the place counts");
    assert_eq!(ids(db, &FixtureCriteria { annotator: Some("kasp".into()), ..q() }), [3]);

    // Dates.
    let date = |text: &str| FixtureCriteria { date: text.parse::<DateRange>().unwrap(), ..q() };
    assert_eq!(ids(db, &date("2026")), [3, 4]);
    assert_eq!(ids(db, &date("2026-2026.10")), [3]);
    assert_eq!(ids(db, &date("1858.12.28-")), [2, 3, 4, 5]);

    // ECO.
    let eco = |text: &str| FixtureCriteria { eco: Some(text.parse().unwrap()), ..q() };
    assert_eq!(ids(db, &eco("B20-E99")), [2, 3], "an upper bound without a sub-code takes them all");
    assert_eq!(ids(db, &eco("B20-E99/02")), [2]);
    assert_eq!(ids(db, &eco("A00-E99/99")), [1, 2, 3, 4], "a game without ECO is outside every range");

    // Moves.
    // A modern raw count has no established precision guarantee; it
    // cannot prove a bound on the true count. Classic values below the cap can.
    let expected: &[u32] = if classic_count { &[3, 4, 5] } else { &[] };
    assert_eq!(ids(db, &FixtureCriteria { moves: Some(Range::new(0, 22)), ..q() }), expected);

    // Elo, in each mode, and the difference.
    let elo = |low, high, mode| FixtureCriteria { elo: Some(FixtureElo { range: Range::new(low, high), mode }), ..q() };
    assert_eq!(ids(db, &elo(2550, 2650, FixtureEloMode::One)), [1, 2]);
    assert_eq!(ids(db, &elo(2600, 2900, FixtureEloMode::Both)), [3]);
    assert!(ids(db, &elo(0, 100, FixtureEloMode::One)).is_empty(), "missing Elo is not zero Elo");
    assert!(ids(db, &elo(0, 3000, FixtureEloMode::Both)).iter().all(|id| *id <= 3));
    assert_eq!(ids(db, &elo(2700, 2800, FixtureEloMode::Average)), [3]);
    let diff = |d| FixtureCriteria { elo_difference: Some(d), ..q() };
    assert_eq!(ids(db, &diff(FixtureEloDifference::AtMost(100))), [1, 2], "both ratings must be known");
    assert_eq!(ids(db, &diff(FixtureEloDifference::AtLeast(150))), [3]);

    // Results and endings.
    let mut r = q();
    r.results.white_wins = true;
    assert_eq!(ids(db, &r), [1]);
    let mut r = q();
    r.results.black_wins = true;
    assert_eq!(ids(db, &r), [2, 5]);
    let mut r = q();
    r.results.draw = true;
    r.results.both_lost = true;
    assert_eq!(ids(db, &r), [3, 4]);
    let mut r = q();
    r.endings.mate = true;
    let found = search(db, &r, 2).unwrap();
    assert_eq!(found.ids, [5], "the fool's mate is the one game that ends in mate");
    assert_eq!(found.replayed, 5);

    let mut r = q();
    r.endings.stalemate = true;
    r.endings.check = true;
    assert!(ids(db, &r).is_empty());

    // Any text, with and without "not".
    let any =
        |text: &str, negate| FixtureCriteria { any_text: Some(FixtureAnyText { text: text.into(), negate }), ..q() };
    assert_eq!(ids(db, &any("kasparov", false)), [3]);
    assert_eq!(ids(db, &any("kasparov", true)), [1, 2, 4, 5]);
    assert_eq!(ids(db, &any("paris", false)), [1, 2, 5]);

    // Everything at once.
    let all = FixtureCriteria {
        ignore_colours: true,
        tournament: Some("Wijk".into()),
        date: "2026".parse().unwrap(),
        eco: Some("E00-E99/99".parse().unwrap()),
        moves: Some(Range::at_most(30)),
        elo: Some(FixtureElo { range: Range::at_least(2700), mode: FixtureEloMode::Both }),
        ..white("Carlsen")
    };
    let mut all = all;
    all.results.draw = true;
    assert_eq!(ids(db, &all), if classic_count { vec![3] } else { vec![] });

    // A caller can intersect typed membership with an external selection.
    assert_eq!(ids(db, &white("Anderssen")).into_iter().filter(|id| [2, 3, 4].contains(id)).collect::<Vec<_>>(), [2]);

    // Refusals.
    let wins = FixtureCriteria { wins_only: true, ..q() };
    assert!(matches!(search(db, &wins, 1), Err(NativeQueryError::Contract(q::QueryError::Invalid(_)))));
    let mut text_mate = FixtureCriteria { text_records: true, ..q() };
    text_mate.endings.mate = true;
    assert!(matches!(search(db, &text_mate, 1), Err(NativeQueryError::Contract(q::QueryError::Invalid(_)))));
}

#[test]
fn every_game_data_field_works_on_a_classic_database() {
    let temp = classic_db("query-classic");
    let db = Database::open(temp.base()).expect("open");
    shared_checks(&db, true);
    assert_eq!(ids(&db, &FixtureCriteria { text_records: true, ..FixtureCriteria::default() }), [6]);
    let blitz = FixtureCriteria { time_control: Some(TimeControl::Blitz), ..FixtureCriteria::default() };
    assert!(
        matches!(search(&db, &blitz, 1), Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))),
        "the classic tournament type is not decoded, so the time control is refused rather than guessed"
    );
}

#[test]
fn every_game_data_field_works_on_a_twocbh_database() {
    let temp = twocbh_db("query-twocbh");
    let db = Database::open(temp.base().with_extension("2cbh")).expect("open");
    shared_checks(&db, false);
    let tc = |t| FixtureCriteria { time_control: Some(t), ..FixtureCriteria::default() };
    assert_eq!(ids(&db, &tc(TimeControl::Blitz)), [3, 4]);
    assert_eq!(ids(&db, &tc(TimeControl::Classical)), [1, 2, 5]);
    assert!(ids(&db, &tc(TimeControl::Rapid)).is_empty());
}

#[test]
fn a_header_only_search_never_opens_the_moves_file() {
    let temp = classic_db("query-nomoves");
    let db = Database::open(temp.base()).expect("open");
    let hidden = temp.dir().join("query-nomoves.cbg.hidden");
    std::fs::rename(temp.path(".cbg"), &hidden).expect("hide .cbg");
    let found = search(&db, &FixtureCriteria { ignore_colours: true, ..white("Morphy") }, 2);
    std::fs::rename(&hidden, temp.path(".cbg")).expect("put .cbg back");
    assert_eq!(found.expect("a search with .cbg absent").ids, [1, 2, 5]);
}

#[test]
fn invalid_query_criteria_are_not_silently_ignored() {
    let temp = classic_db("query-invalid");
    let db = Database::open(temp.base()).unwrap();
    for query in [
        FixtureCriteria { text_records: true, ..white("Morphy") },
        FixtureCriteria { date: "2026-2020".parse().unwrap(), ..FixtureCriteria::default() },
        FixtureCriteria { elo_difference: Some(FixtureEloDifference::AtMost(-1)), ..FixtureCriteria::default() },
        FixtureCriteria {
            any_text: Some(FixtureAnyText { text: " ".into(), negate: true }),
            ..FixtureCriteria::default()
        },
    ] {
        assert!(matches!(search(&db, &query, 1), Err(NativeQueryError::Contract(q::QueryError::Invalid(_)))));
    }
    assert!("2026.02.29".parse::<cbvault::query::PartialDate>().is_err());
    assert!("2024.02.29".parse::<cbvault::query::PartialDate>().is_ok());
}

#[test]
fn cancelled_ending_query_never_returns_header_candidates() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let temp = classic_db("query-cancel");
    let db = Database::open(temp.base()).unwrap();
    let ctx = SearchContext::new(1).unwrap();
    let mut query = FixtureCriteria::default();
    query.endings.mate = true;
    for limit in 0..12 {
        let calls = AtomicUsize::new(0);
        let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= limit;
        match run(&db, &query, &ctx, 1, db.records(), None, q::Cancellation(Some(&cancel))) {
            Ok(got) => assert_eq!(got.ids, [5]),
            Err(NativeQueryError::Contract(q::QueryError::Cancelled)) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
}

#[test]
fn plans_stream_and_page_in_both_read_modes() {
    use cbvault::bridge::ReadMode;
    for (temp, native) in [(classic_db("query-page-classic"), false), (twocbh_db("query-page-native"), true)] {
        let path = temp.base().with_extension(if native { "2cbh" } else { "cbh" });
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let mut mate = FixtureCriteria::default();
            mate.endings.mate = true;
            let elo = |min| FixtureCriteria {
                elo: Some(FixtureElo { range: Range::at_least(min), mode: FixtureEloMode::One }),
                ..Default::default()
            };
            for query in [FixtureCriteria::default(), white("Morphy"), mate, elo(0), elo(2700)] {
                let expected =
                    run(&db, &query, &SearchContext::new(1).unwrap(), 2, 5, None, q::Cancellation::default()).unwrap();
                for workers in [1, 2, 4] {
                    let context = SearchContext::new(workers).unwrap();
                    let got = run(&db, &query, &context, 2, 5, None, q::Cancellation::default()).unwrap();
                    assert_eq!(got, expected);
                    let (bounded, d) = NativeQuerySession::new(&db)
                        .unwrap()
                        .search_range(
                            &query.clone().compile().unwrap(),
                            &context,
                            2,
                            5,
                            Some(1),
                            q::Cancellation::default(),
                        )
                        .unwrap();
                    assert_eq!(
                        bounded.iter().map(|x| x.0 as u32).collect::<Vec<_>>(),
                        expected.ids.iter().take(1).copied().collect::<Vec<_>>()
                    );
                    assert_eq!(d.matches, expected.ids.len() as u64);
                }
                let session = NativeQuerySession::new(&db).unwrap();
                let typed = query.clone().compile().unwrap();
                let all = session.search_ids(&typed, q::Cancellation::default()).unwrap().0;
                let page = session
                    .page(&typed, &q::PageRequest::new(1).unwrap().with_total(), q::Cancellation::default())
                    .unwrap();
                assert_eq!(page.exact_total, Some(all.len() as u64));
                assert_eq!(page.ids, all.iter().take(1).copied().collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn cancelled_name_compilation_never_publishes_partial_cache() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    for (temp, native) in [(classic_db("query-cache-classic"), false), (twocbh_db("query-cache-native"), true)] {
        let path = temp.base().with_extension(if native { "2cbh" } else { "cbh" });
        for limit in 0..24 {
            let db = Database::open(&path).unwrap();
            let calls = AtomicUsize::new(0);
            let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= limit;
            let query = white("Morphy");
            match run(
                &db,
                &query,
                &SearchContext::new(1).unwrap(),
                1,
                db.records(),
                None,
                q::Cancellation(Some(&cancel)),
            ) {
                Ok(found) => assert_eq!(found.ids, [1, 5]),
                Err(NativeQueryError::Contract(q::QueryError::Cancelled)) => {}
                Err(e) => panic!("{e:?}"),
            }
            assert_eq!(search(&db, &query, 2).unwrap().ids, [1, 5]);
            assert_eq!(search(&db, &white("Carlsen"), 2).unwrap().ids, [4]);
        }
    }
}

#[test]
fn native_sources_are_not_game_tags_and_text_is_searchable() {
    let mut b = twocbh::Builder::new();
    let player = b.player("Name", "First");
    let source = b.source("Actual Source");
    let tag = b.tag("Unrelated Tag");
    assert_eq!(source, tag, "deliberately colliding table IDs");
    let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    for src in [source, -1, i64::from(u32::MAX) + 1] {
        let h = b.game(moves);
        twocbh::set_entities(h, player, player, -1);
        twocbh::set_annotator(h, -1);
        twocbh::set_source(h, src);
    }
    let text = b.text(tag, player, 0);
    text[0xbc..0xc0].copy_from_slice(&packed(2026, 1, 1).to_le_bytes());
    let temp = cbvault_fixtures::TempDb::create("query-native-source");
    b.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    let any = |s: &str| FixtureCriteria {
        any_text: Some(FixtureAnyText { text: s.into(), negate: false }),
        ..Default::default()
    };
    let ctx = SearchContext::new(1).unwrap();
    assert_eq!(run(&db, &any("Actual Source"), &ctx, 1, 2, None, q::Cancellation::default()).unwrap().ids, [1]);
    assert!(run(&db, &any("Unrelated Tag"), &ctx, 1, 2, None, q::Cancellation::default()).unwrap().ids.is_empty());
    assert!(matches!(
        search(&db, &any("Actual Source"), 1),
        Err(NativeQueryError::Contract(q::QueryError::Undecodable(_))) | Err(NativeQueryError::Database(_))
    ));
    assert_eq!(ids(&db, &FixtureCriteria { text_records: true, ..Default::default() }), [4]);
    assert_eq!(
        ids(&db, &FixtureCriteria { text_records: true, date: "2026".parse().unwrap(), ..Default::default() }),
        [4]
    );
    let set = cbvault::bridge::EntityIdSet::from_ids([-1, 0, 1, i64::from(u32::MAX) + 1]);
    assert!(set.contains(i64::from(u32::MAX) + 1) && set.contains(0) && !set.contains(-1));
}

#[test]
fn native_custom_chess960_endings_use_actual_setup() {
    use cbvault_chess::movetable::{self, Color as C, Piece as P};
    let mut b = twocbh::Builder::new();
    // Black to move; three distinct final positions. Mark the header Chess960
    // #518 deliberately: reconstructing that start would misclassify all three.
    for pieces in [
        [(C::Black, P::King, 56), (C::White, P::King, 42), (C::White, P::Queen, 41)], // stalemate
        [(C::Black, P::King, 56), (C::White, P::King, 42), (C::White, P::Queen, 49)], // mate
        [(C::Black, P::King, 56), (C::White, P::King, 7), (C::White, P::Rook, 0)],    // check
    ] {
        let mut words = vec![0xfffbu16, 1000, 1, 1, 0];
        words.extend(pieces.into_iter().map(|(c, p, sq)| movetable::encode_piece_word(c, p, sq).unwrap()));
        words.extend([0xfffc, 0xffff]);
        let bytes: Vec<_> = words.into_iter().flat_map(u16::to_le_bytes).collect();
        let offset = b.move_frame_raw(&twocbh::framed(2, &bytes));
        let h = b.game(offset);
        h[0x80..0x82].copy_from_slice(&(64576u16 + 518).to_le_bytes());
    }
    // Unreadable record: a complete search requiring it must fail.
    b.game(i64::MAX);
    let temp = cbvault_fixtures::TempDb::create("query-native-setup");
    b.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    for (id, endings) in [
        (1, FixtureEndings { stalemate: true, ..Default::default() }),
        (2, FixtureEndings { mate: true, ..Default::default() }),
        (3, FixtureEndings { check: true, ..Default::default() }),
    ] {
        let query = FixtureCriteria { endings, ..Default::default() };
        let found = run(&db, &query, &SearchContext::new(4).unwrap(), 1, 3, None, q::Cancellation::default()).unwrap();
        assert_eq!(found.ids, [id]);
        assert_eq!(found.replayed, 3);
        assert!(matches!(search(&db, &query, 4), Err(NativeQueryError::Database(_))));
    }
}

#[test]
fn concurrent_cancellation_does_not_cancel_another_query() {
    let temp = twocbh_db("query-concurrent");
    let db = Database::open(temp.base()).unwrap();
    let ctx = SearchContext::new(4).unwrap();
    std::thread::scope(|scope| {
        let cancelled =
            scope.spawn(|| run(&db, &white("Morphy"), &ctx, 1, db.records(), None, q::Cancellation(Some(&|| true))));
        let normal = scope
            .spawn(|| run(&db, &white("Carlsen"), &ctx, 1, db.records(), None, q::Cancellation::default()).unwrap());
        assert!(matches!(cancelled.join().unwrap(), Err(NativeQueryError::Contract(q::QueryError::Cancelled))));
        assert_eq!(normal.join().unwrap().ids, [4]);
    });
}

#[test]
fn specialized_tournament_and_combined_match_general_path() {
    use cbvault::bridge::ReadMode;
    let classic = classic_db("query-tourn-spec-cbh");
    let native = twocbh_db("query-tourn-spec-2cbh");
    let queries = [
        FixtureCriteria { tournament: Some("Wijk".into()), ..Default::default() },
        FixtureCriteria {
            tournament: Some("a".into()),
            texts_match: FixtureTextMatch(TextMatch::Contains),
            ..Default::default()
        },
        FixtureCriteria {
            tournament: Some("Wijk".into()),
            elo: Some(FixtureElo { range: Range::at_least(2700), mode: FixtureEloMode::One }),
            ..Default::default()
        },
        FixtureCriteria {
            tournament: Some("a".into()),
            texts_match: FixtureTextMatch(TextMatch::Contains),
            elo: Some(FixtureElo { range: Range::at_least(0), mode: FixtureEloMode::One }),
            ..Default::default()
        },
    ];
    for path in [classic.base(), native.base().with_extension("2cbh")] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            for q in &queries {
                let expected = NativeQuerySession::new(&db)
                    .unwrap()
                    .search_ids(&q.clone().compile().unwrap(), q::Cancellation::default())
                    .unwrap()
                    .0
                    .into_iter()
                    .map(|id| id.0 as u32)
                    .collect::<Vec<_>>();
                for threads in [1, 4] {
                    let actual = search(&db, q, threads).unwrap().ids;
                    assert_eq!(actual, expected, "{path:?} {mode:?} threads={threads} {q:?}");
                }
            }
        }
    }
}

#[test]
fn empty_required_sets_preserve_scan_counts_pages_and_cancellation() {
    use cbvault::bridge::{ReadMode, SearchContext};
    let classic = classic_db("query-empty-cbh");
    let native = twocbh_db("query-empty-native");
    for path in [classic.base().to_owned(), native.base().with_extension("2cbh")] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let queries = [
                FixtureCriteria {
                    white: FixturePlayer::parse("NoSuchPlayer"),
                    ignore_colours: true,
                    wins_only: true,
                    ..Default::default()
                },
                FixtureCriteria { black: FixturePlayer::parse("NoSuchPlayer"), ..Default::default() },
                FixtureCriteria { tournament: Some("NoSuchEvent".into()), ..Default::default() },
                FixtureCriteria { annotator: Some("NoSuchAnnotator".into()), ..Default::default() },
                FixtureCriteria {
                    any_text: Some(FixtureAnyText { text: "NoSuchEntity".into(), negate: false }),
                    ..Default::default()
                },
                FixtureCriteria {
                    white: FixturePlayer::parse("NoSuchPlayer"),
                    endings: FixtureEndings { mate: true, ..Default::default() },
                    ..Default::default()
                },
            ];
            for q in queries {
                for threads in [1, 4] {
                    let ctx = SearchContext::new(threads).unwrap();
                    let found = run(&db, &q, &ctx, 2, 4, None, q::Cancellation::default()).unwrap();
                    assert!(found.ids.is_empty());
                    assert_eq!(found.replayed, 0);
                    assert!(matches!(
                        run(&db, &q, &ctx, 2, 4, None, q::Cancellation(Some(&|| true))),
                        Err(NativeQueryError::Contract(q::QueryError::Cancelled))
                    ));
                    let (ids, d) = NativeQuerySession::new(&db)
                        .unwrap()
                        .search_range(&q.clone().compile().unwrap(), &ctx, 2, 4, Some(50), q::Cancellation::default())
                        .unwrap();
                    assert!(ids.is_empty());
                    assert_eq!(d.matches, 0);
                }
            }
            let negated = FixtureCriteria {
                any_text: Some(FixtureAnyText { text: "NoSuchEntity".into(), negate: true }),
                ..Default::default()
            };
            assert_eq!(search(&db, &negated, 1).unwrap(), search(&db, &FixtureCriteria::default(), 1).unwrap());
        }
    }
}

#[test]
fn shared_expression_native_header_pages() {
    use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
    let classic = classic_db("shared-expression-classic");
    let native = twocbh_db("shared-expression-2cbh");
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let text = |field, value: &str| {
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
                field,
                mode: TextMatch::Exact,
                value: value.into(),
            }))
        };
        let event = text(q::TextField::Event, "Wijk aan Zee");
        let site = text(q::TextField::Site, "NED");
        let query = q::Query::new(event.clone().and(site.clone())).with_sort(q::Sort::WhiteEloDescending);
        let p =
            session.page(&query, &q::PageRequest::new(1).unwrap().with_total(), q::Cancellation::default()).unwrap();
        assert_eq!(p.ids, vec![cbvault::query::GameId(3)]);
        assert_eq!(p.exact_total, Some(2));
        assert_eq!(session.count(&query, q::Cancellation::default()).unwrap(), 2);
        let wire = p.next.unwrap().encode().unwrap();
        let cursor = q::Cursor::decode(&wire, session.snapshot(), &query, None).unwrap();
        let req = q::PageRequest::new(1).unwrap().after(cursor).with_total();
        assert_eq!(
            session.page(&query, &req, q::Cancellation::default()).unwrap().ids,
            vec![cbvault::query::GameId(4)]
        );
        let other = NativeQuerySession::new(&db).unwrap();
        assert_eq!(q::Cursor::decode(&wire, other.snapshot(), &query, None), Err(q::QueryError::StaleCursor));
        assert!(matches!(
            other.page(&query, &req, q::Cancellation::default()),
            Err(NativeQueryError::Contract(q::QueryError::StaleCursor))
        ));
        let wrong = q::Query::new(text(q::TextField::Event, "NED").or(text(q::TextField::Site, "Wijk aan Zee")));
        assert!(
            session.page(&wrong, &q::PageRequest::new(10).unwrap(), q::Cancellation::default()).unwrap().ids.is_empty()
        );
        let missing = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Missing(q::Field::Rating(
            q::PlayerSide::White,
            q::RatingKind::ELO,
        ))));
        assert_eq!(
            session
                .page(&q::Query::new(missing), &q::PageRequest::new(10).unwrap(), q::Cancellation::default())
                .unwrap()
                .ids,
            vec![cbvault::query::GameId(4), cbvault::query::GameId(5)]
        );
        let unsupported = q::Query::new(q::Expr::True.or(q::Expr::atom(q::RecordAtom::Metadata(
            q::MetadataAtom::Present(q::Field::Number(q::NumberField::MainlinePlies)),
        ))));
        assert!(matches!(
            session.page(&unsupported, &q::PageRequest::new(1).unwrap(), q::Cancellation::default()),
            Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))
        ));
        assert!(matches!(
            session.page(&query, &q::PageRequest::new(1).unwrap(), q::Cancellation(Some(&|| true))),
            Err(NativeQueryError::Contract(q::QueryError::Cancelled))
        ));
    }
}

#[test]
fn shared_native_temporal_mainline_witnesses() {
    use cbvault::query::{NativeQuerySession, contracts as q};
    let classic = classic_db("shared-temporal-classic");
    let native = twocbh_db("shared-temporal-2cbh");
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let window =
            q::Window::new(1, 40, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline).unwrap();
        let board = |name| {
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                cbvault::query::parse_fragment(name).unwrap(),
            )))
        };
        let e4 = board("Pe4");
        let e2 = board("Pe2");
        let exists =
            |expression| q::Expr::atom(q::RecordAtom::Exists(q::PositionSearch::new(expression, window).unwrap()));
        let independent = q::Query::new(exists(e4.clone()).and(exists(e2.clone())));
        let simultaneous = q::Query::new(exists(e4.clone().and(e2)));
        let absent = q::Query::new(exists(e4).negate());
        let req = q::PageRequest::new(10).unwrap().with_total();
        let c = q::Cancellation::default();
        let ids =
            |query: &q::Query| session.page(query, &req, c).unwrap().ids.iter().map(|id| id.0).collect::<Vec<_>>();
        assert_eq!(ids(&independent), vec![1, 2, 3, 4]);
        assert!(ids(&simultaneous).is_empty());
        assert_eq!(ids(&absent), vec![5]);
        let witnesses = session
            .record_witnesses(
                cbvault::query::GameId(1),
                &independent.with_projection(q::Projection::FirstWitnessPerClause),
                c,
            )
            .unwrap()
            .unwrap();
        assert_eq!(witnesses.iter().map(|w| (w.clause, w.ply)).collect::<Vec<_>>(), vec![(1, 0), (0, 1)]);
        assert!(witnesses.iter().all(|w| w.borrowed().well_formed()));
        assert_eq!(
            session
                .record_witnesses(
                    cbvault::query::GameId(5),
                    &absent.with_projection(q::Projection::FirstWitnessPerClause),
                    c
                )
                .unwrap(),
            Some(vec![])
        );
    }
}

#[test]
fn shared_exact_start_and_terminal_predicates() {
    use cbvault::query::{NativeQuerySession, contracts as q};
    let classic = classic_db("shared-exact-classic");
    let native = twocbh_db("shared-exact-2cbh");
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let w = q::Window::new(1, 1, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline).unwrap();
        let exact = q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                q::Expr::atom(q::BoardAtom::Exact(q::ExactPosition::from_board(&Board::startpos()))),
                w,
            )
            .unwrap(),
        ));
        let mate = q::Expr::atom(q::RecordAtom::Terminal(cbvault::query::Ending::Mate));
        let req = q::PageRequest::new(10).unwrap().with_total();
        let cancel = q::Cancellation::default();
        let ids = |expr| {
            session.page(&q::Query::new(expr), &req, cancel).unwrap().ids.iter().map(|id| id.0).collect::<Vec<_>>()
        };
        assert_eq!(ids(exact.clone()), vec![1, 2, 3, 4, 5]);
        assert_eq!(ids(exact.clone().and(mate.clone())), vec![5]);
        assert_eq!(ids(exact.and(mate.negate())), vec![1, 2, 3, 4]);
    }
}

#[test]
fn shared_measured_id_resume_and_header_rejection() {
    use cbvault::query::{NativeQuerySession, contracts as q};
    let source = twocbh_db("shared-diagnostics");
    let db = Database::open(source.base()).unwrap();
    let session = NativeQuerySession::new(&db).unwrap();
    let c = q::Cancellation::default();
    let all = q::Query::new(q::Expr::True);
    let first = session.page_measured(&all, &q::PageRequest::new(1).unwrap(), c).unwrap();
    assert_eq!(first.diagnostics.eligible_headers, 2);
    let req = q::PageRequest::new(1).unwrap().after(first.page.next.unwrap());
    let second = session.page_measured(&all, &req, c).unwrap();
    assert_eq!(second.page.ids, vec![cbvault::query::GameId(2)]);
    assert!(second.diagnostics.resumed_id_scan);
    assert_eq!(second.diagnostics.eligible_headers, 2);
    let counted = session.page_measured(&all, &req.with_total(), c).unwrap();
    assert!(!counted.diagnostics.resumed_id_scan);
    assert_eq!(counted.page.exact_total, Some(5));
    let event = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Text {
        field: q::TextField::Event,
        mode: TextMatch::Exact,
        value: "missing-event-never-matches".into(),
    }));
    let terminal = q::Expr::atom(q::RecordAtom::Terminal(cbvault::query::Ending::Mate));
    let empty = session
        .page_measured(&q::Query::new(event.and(terminal)), &q::PageRequest::new(10).unwrap().with_total(), c)
        .unwrap();
    assert_eq!(empty.page.exact_total, Some(0));
    assert_eq!(empty.diagnostics.header_rejected, 5);
    assert_eq!(empty.diagnostics.replayed_records, 0);
}

#[test]
fn shared_typed_metadata_nonempty_native_fixtures() {
    use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
    use q::{MetadataAtom as M, RecordAtom};
    let classic = classic_db("typed-native-classic");
    let native = twocbh_db("typed-native-2cbh");
    for (db, is_2cbh) in
        [(Database::open(classic.base()).unwrap(), false), (Database::open(native.base()).unwrap(), true)]
    {
        let session = NativeQuerySession::new(&db).unwrap();
        let page = |atom| {
            session.page(
                &q::Query::new(q::Expr::atom(RecordAtom::Metadata(atom))),
                &q::PageRequest::new(10).unwrap().with_total(),
                q::Cancellation::default(),
            )
        };
        let ids = |atom| page(atom).unwrap().ids.into_iter().map(|id| id.0).collect::<Vec<_>>();
        assert_eq!(ids(M::Score(q::Score::BothLost)), vec![4]);
        assert_eq!(ids(M::Score(q::Score::Draw)), vec![3]);
        assert_eq!(
            ids(M::Date(q::DateRange {
                from: Some(q::PartialDate { year: 2026, month: Some(1), day: None }),
                to: Some(q::PartialDate { year: 2026, month: Some(1), day: None })
            })),
            vec![3]
        );
        assert_eq!(
            ids(M::Text { field: q::TextField::Annotator, mode: TextMatch::Contains, value: "Kasparov".into() }),
            vec![3]
        );
        if is_2cbh {
            assert_eq!(ids(M::TimeControl(q::TimeControl::Blitz)), vec![3, 4]);
            assert_eq!(ids(M::TimeControl(q::TimeControl::Classical)), vec![1, 2, 5]);
        } else {
            assert!(matches!(
                page(M::TimeControl(q::TimeControl::Blitz)),
                Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))
            ));
        }
    }
    let temp = cbvault_fixtures::TempDb::create("typed-source-rapid");
    let mut b = twocbh::Builder::new();
    let white = b.player("White", "A");
    let black = b.player("Black", "B");
    let tournament = b.tournament_with_type("Rapid", "Place", 0, 0x40);
    let source = b.source("Archive");
    let mut board = Board::startpos();
    let moves = b.moves(1, &twocbh::words(&mut board, "e2e4"));
    let r = b.game(moves);
    twocbh::set_entities(r, white, black, tournament);
    r[0x30..0x38].copy_from_slice(&(-1i64).to_le_bytes());
    r[0x38..0x40].copy_from_slice(&source.to_le_bytes());
    b.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    let session = NativeQuerySession::new(&db).unwrap();
    let query = q::Query::new(
        q::Expr::atom(RecordAtom::Metadata(M::Text {
            field: q::TextField::Source,
            mode: TextMatch::Exact,
            value: "Archive".into(),
        }))
        .and(q::Expr::atom(RecordAtom::Metadata(M::TimeControl(q::TimeControl::Rapid)))),
    );
    assert_eq!(
        session
            .page(&query, &q::PageRequest::new(10).unwrap().with_total(), q::Cancellation::default())
            .unwrap()
            .exact_total,
        Some(1)
    );
}

#[test]
fn shared_explorer_native_scores_ratings_terminal_and_cursor() {
    use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
    let classic = classic_db("explorer-classic");
    let native = twocbh_db("explorer-2cbh");
    let start = Board::startpos();
    let target = q::ExactPosition::from_board(&start);
    let moves = |b: &Board, from: u8, to: u8| {
        b.legal_moves().iter().find(|m| m.from().index() as u8 == from && m.to().index() as u8 == to).copied().unwrap()
    };
    let e4 = moves(&start, 12, 28);
    let f3 = moves(&start, 13, 21);
    let mut end = start;
    end.play_checkered(e4).unwrap();
    let e5 = moves(&end, 52, 36);
    end.play_checkered(e5).unwrap();
    let terminal = q::ExactPosition::from_board(&end);
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let query = q::Query::new(q::Expr::True).with_sort(q::Sort::WhiteEloDescending);
        let req = q::PageRequest::new(1).unwrap().with_total();
        let cancel = q::Cancellation::default();
        let page = session.opening_page(&query, &target, &req, cancel).unwrap();
        assert_eq!(page.total, 5);
        assert_eq!(page.page.ids, vec![cbvault::query::GameId(3)]);
        let quiet = &page.continuations[&Some(e4.word())];
        assert_eq!((quiet.count, quiet.white_wins, quiet.black_wins, quiet.draws, quiet.both_lost), (4, 1, 1, 1, 1));
        assert_eq!(quiet.rating_sum, [7800, 10650]);
        assert_eq!(quiet.rating_count, [3, 4]);
        let mate = &page.continuations[&Some(f3.word())];
        assert_eq!((mate.count, mate.black_wins, mate.rating_count), (1, 1, [0, 0]));
        let stats = session.opening_statistics(&query, &target, cancel).unwrap();
        assert_eq!(stats.continuations, page.continuations);
        assert_eq!(stats.total, page.total);
        assert!(stats.matches(session.snapshot(), &query.clone().with_sort(q::Sort::DateDescending), &target));
        assert_eq!(session.opening_count(&query, &target, cancel).unwrap(), page.total);
        let rows = session.opening_rows(&query, &target, &req, cancel).unwrap();
        assert_eq!(rows.rows, page.rows);
        assert_eq!(rows.page, page.page);
        let wire = page.page.next.clone().unwrap().encode().unwrap();
        let cursor = q::Cursor::decode(&wire, session.snapshot(), &query, Some(&target)).unwrap();
        let next_req = q::PageRequest::new(1).unwrap().after(cursor);
        let second = session.opening_page(&query, &target, &next_req, cancel).unwrap();
        assert_eq!(second.page.ids, vec![cbvault::query::GameId(1)]);
        assert_eq!(second.continuations, page.continuations);
        let rows = session.opening_rows(&query, &target, &next_req, cancel).unwrap();
        assert_eq!(rows.rows, second.rows);
        assert_eq!(rows.page, second.page);
        assert!(rows.page.exact_total.is_none());

        assert!(matches!(
            session.opening_page(&query, &terminal, &next_req, cancel),
            Err(NativeQueryError::Contract(q::QueryError::CursorQueryMismatch))
        ));
        let end = session.opening_page(&query, &terminal, &req, cancel).unwrap();
        assert_eq!(end.total, 4);
        assert_eq!(end.continuations.len(), 1);
        assert_eq!(end.continuations[&None], *quiet);
        assert!(matches!(
            session.opening_page(&query, &target, &req, q::Cancellation(Some(&|| true))),
            Err(NativeQueryError::Contract(q::QueryError::Cancelled))
        ));
    }
    for path in [classic.base(), native.base()] {
        for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let stale_db = Database::open_with_mode(&path, mode).unwrap();
            let full_query = q::Query::new(q::Expr::True).with_sort(q::Sort::WhiteEloDescending);
            let full_req = q::PageRequest::new(10).unwrap().with_total();
            let expected = NativeQuerySession::new(&db)
                .unwrap()
                .opening_page(&full_query, &target, &full_req, q::Cancellation::default())
                .unwrap();
            let golden = chessdb_conformance::GoldenPreparedOpening {
                opening: chessdb_conformance::GoldenOpening {
                    query: &full_query,
                    target: &target,
                    rows: &expected.rows,
                    continuations: &expected.continuations,
                },
                additional_sorts: &[
                    q::Sort::Id,
                    q::Sort::BlackEloDescending,
                    q::Sort::StrongestDescending,
                    q::Sort::DateAscending,
                    q::Sort::DateDescending,
                    q::Sort::YearAscending,
                    q::Sort::YearDescending,
                ],
                mismatch_target: &terminal,
                stale_database: Some(&stale_db),
            };
            chessdb_conformance::check_prepared_opening(&db, &golden).unwrap();

            // Multiple simultaneously retained prepared handles across distinct read scopes.
            let cancel = chessdb::record::Cancel::default();
            let (p_root, p_term) = chessdb::read::Database::read(&db, &cancel, |s| {
                use chessdb::read::{OpeningPreparationLimits, PreparedOpeningExplorer};
                let lim = OpeningPreparationLimits::default();
                Ok((
                    PreparedOpeningExplorer::prepare_opening(s, &full_query, &target, lim)?,
                    PreparedOpeningExplorer::prepare_opening(s, &full_query, &terminal, lim)?,
                ))
            })
            .unwrap();
            chessdb::read::Database::read(&db, &cancel, |s| {
                use chessdb::read::PreparedOpeningExplorer;
                assert_eq!(PreparedOpeningExplorer::prepared_opening_count(s, &p_root)?, 5);
                assert_eq!(PreparedOpeningExplorer::prepared_opening_count(s, &p_term)?, 4);
                Ok(())
            })
            .unwrap();
        }
    }
}

#[test]
fn dense_positioned_prepared_opening_preserves_order_and_statistics() {
    use cbvault::bridge::ReadMode;
    let records = (0..600).flat_map(|_| games()).take(603).collect();
    let fixture = twocbh_records("prepared-dense-positioned", records);
    let db = Database::open_with_mode(fixture.base(), ReadMode::Positioned).unwrap();
    let session = NativeQuerySession::new(&db).unwrap();
    let target = q::ExactPosition::from_board(&Board::startpos());
    let query = q::Query::new(q::Expr::True).with_sort(q::Sort::WhiteEloDescending);
    let cancel = q::Cancellation::default();
    let prepared =
        session.prepare_opening(&query, &target, chessdb::read::OpeningPreparationLimits::default(), cancel).unwrap();
    assert_eq!(session.prepared_opening_count(&prepared, cancel).unwrap(), 603);
    assert_eq!(
        session.prepared_opening_statistics(&prepared, cancel).unwrap(),
        session.opening_statistics(&query, &target, cancel).unwrap(),
    );
    for sort in [q::Sort::Id, q::Sort::WhiteEloDescending, q::Sort::DateDescending] {
        let query = query.clone().with_sort(sort);
        let req = q::PageRequest::new(300).unwrap().with_total();
        let actual = session.prepared_opening_rows(&prepared, &query, &target, &req, cancel).unwrap();
        let expected = session.opening_rows(&query, &target, &req, cancel).unwrap();
        assert_eq!(actual.rows, expected.rows);
        assert_eq!(actual.page, expected.page);
        let next = req.after(actual.page.next.unwrap());
        let actual = session.prepared_opening_rows(&prepared, &query, &target, &next, cancel).unwrap();
        let expected = session.opening_rows(&query, &target, &next, cancel).unwrap();
        assert_eq!(actual.rows, expected.rows);
        assert_eq!(actual.page, expected.page);
    }
    assert!(matches!(
        session.prepared_opening_statistics(&prepared, q::Cancellation(Some(&|| true))),
        Err(NativeQueryError::Contract(q::QueryError::Cancelled))
    ));
}

/// Both native encodings reserve zero, not 13..=15, for an unknown month.
/// A corrupt needed date is an error even under negation or presence tests.
#[test]
fn shared_date_distinguishes_corruption_and_absence() {
    use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
    use q::{MetadataAtom as M, RecordAtom};
    for (year, month, day, corrupt) in [
        (0, 0, 0, false),
        (2026, 0, 0, false),
        (0, 13, 0, true),
        (2026, 13, 0, true),
        (2026, 14, 0, true),
        (2026, 15, 0, true),
        (2026, 2, 29, true),
    ] {
        let date = packed(year, month, day);
        let board = Board::startpos();
        let quiet =
            classic::move_record(0, None, None, &classic::encode(&board, &[Tok::Mv("e2e4"), Tok::End], 0, false));
        let mut classic = Builder::new();
        classic.game(&quiet)[0x18..0x1b].copy_from_slice(&date.to_be_bytes()[1..]);
        let classic = classic.write("shared-date-classic");
        let modern = cbvault_fixtures::TempDb::create("shared-date-2cbh");
        let mut b = twocbh::Builder::new();
        let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
        b.game(moves)[0xbc..0xc0].copy_from_slice(&date.to_le_bytes());
        b.write_to(&modern);
        for path in [classic.base(), modern.base()] {
            let db = Database::open(path).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let req = q::PageRequest::new(10).unwrap().with_total();
            let c = q::Cancellation::default();
            let range = M::Date(q::DateRange {
                from: Some(q::PartialDate { year: 2026, month: None, day: None }),
                to: Some(q::PartialDate { year: 2026, month: None, day: None }),
            });
            for (atom, negated, expected) in [
                (M::Missing(q::Field::Date), false, u64::from(year == 0)),
                (M::Present(q::Field::Date), false, u64::from(year != 0)),
                (range.clone(), false, u64::from(year == 2026)),
                (range, true, 0),
            ] {
                let expr = q::Expr::atom(RecordAtom::Metadata(atom));
                let query = q::Query::new(if negated { expr.negate() } else { expr });
                let result = s.page(&query, &req, c);
                if corrupt {
                    assert!(
                        matches!(result, Err(NativeQueryError::Contract(q::QueryError::Undecodable(_)))),
                        "corrupt date {year}-{month}-{day} must not become absent: {result:?}"
                    );
                } else {
                    assert_eq!(result.unwrap().exact_total, Some(expected));
                }
            }
        }
    }
}

#[test]
fn canonical_session_validates_projection_and_negation_before_empty_scan() {
    use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
    use q::QueryPages;
    fn page<S: QueryPages<Error = NativeQueryError>>(s: &S, query: &q::Query) -> Result<q::Page, NativeQueryError> {
        s.page(query, &q::PageRequest::new(1).unwrap(), q::Cancellation::default())
    }
    let classic = Builder::new().write("empty_classic_contract");
    let native = cbvault_fixtures::TempDb::create("empty_native_contract");
    twocbh::Builder::new().write_to(&native);
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let all = q::Query::new(q::Expr::True);
        assert!(page(&session, &all).unwrap().ids.is_empty());
        let unsupported = q::Query::new(
            q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Present(q::Field::Number(
                q::NumberField::MainlinePlies,
            ))))
            .negate(),
        );
        assert!(matches!(page(&session, &unsupported), Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))));
        assert!(matches!(
            page(&session, &all.with_projection(q::Projection::AllWitnesses)),
            Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))
        ));
    }
}

#[test]
fn canonical_eligibility_and_borrowed_analysis_metadata() {
    use cbvault::query::{NativeQuerySession, contracts as q};
    use chessdb::GameId;
    let temp = cbvault_fixtures::TempDb::create("native_analysis_eligibility");
    let mut b = twocbh::Builder::new();
    let white = b.player("White", "Test");
    let black = b.player("Black", "Test");
    let author = b.player("Analyst", "Ada");
    let tournament = b.tournament("Event", "Place", 0);
    let title = b.tag("Native study");
    let offset = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    twocbh::set_entities(b.game(offset), white, black, tournament);
    b.analysis(title, author, offset);
    b.deleted_game(offset);
    b.text(title, author, offset);
    b.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    let session = NativeQuerySession::new(&db).unwrap();
    let c = q::Cancellation::default();
    let req = q::PageRequest::new(10).unwrap();
    for (eligibility, expected) in [
        (q::Eligibility::Games, vec![GameId(1)]),
        (q::Eligibility::Analysis, vec![GameId(2)]),
        (q::Eligibility::GamesAndAnalysis, vec![GameId(1), GameId(2)]),
    ] {
        assert_eq!(
            session.page(&q::Query::new(q::Expr::True).with_eligibility(eligibility), &req, c).unwrap().ids,
            expected
        );
    }
    let mut scratch = cbvault::bridge::GameBuf::default();
    let record = db.borrowed_game(GameId(2), &mut scratch).unwrap();
    assert_eq!(record.analysis_title, "Native study");
    assert_eq!(record.analysis_author, "Analyst, Ada");
    assert!(record.white.is_empty() && record.black.is_empty() && record.event.is_empty());
    for id in [GameId(3), GameId(4)] {
        assert!(db.borrowed_game(id, &mut scratch).is_err());
        assert!(db.visit_variations(id, &mut scratch, |_, _| Ok(())).is_err());
    }
}

#[test]
fn canonical_parallel_range_retains_exact_totals_and_order() {
    use cbvault::bridge::SearchContext;
    use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
    for fixture in [classic_db("parallel-range"), twocbh_db("parallel-range-native")] {
        for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let session = NativeQuerySession::new(&db).unwrap();
            let query = q::Query::new(q::Expr::True);
            for threads in [1, 2, 4] {
                let ctx = SearchContext::new(threads).unwrap();
                let (ids, d) = session.search_range(&query, &ctx, 2, 5, Some(2), q::Cancellation::default()).unwrap();
                assert_eq!(ids, [cbvault::query::GameId(2), cbvault::query::GameId(3)]);
                assert_eq!(d.matches, 4);
                assert_eq!(d.eligible_headers, 4);
                assert_eq!(d.replayed_records, 0);
                assert!(matches!(
                    session.search_range(&query, &ctx, 2, 5, None, q::Cancellation(Some(&|| true))),
                    Err(NativeQueryError::Contract(q::QueryError::Cancelled))
                ));
            }
        }
    }
}

#[test]
fn native_date_page_matches_generic_membership_and_pagination() {
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    let a = classic_db("date-page-classic");
    let b = twocbh_db("date-page-modern");
    for fixture in [a, b] {
        let db = Database::open(fixture.base()).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let atom = Expr::atom(R::Metadata(M::Date("2025-2026".parse().unwrap())));
        let direct = q::Query::new(atom.clone());
        let fallback = q::Query::new(Expr::All(vec![atom, Expr::True]));
        let cancel = q::Cancellation::default();
        for query in [&direct, &fallback] {
            let count = session.page_measured(query, &q::PageRequest::count_only(), cancel).unwrap();
            assert_eq!(count.page.exact_total, Some(3));
            assert!(count.page.ids.is_empty() && count.page.next.is_none());
            assert_eq!(count.diagnostics.replayed_records, 0);
            assert_eq!(count.diagnostics.eligible_headers, 5);
            for limit in [1, 2, 3] {
                for counted in [false, true] {
                    let mut request = q::PageRequest::new(limit).unwrap();
                    if counted {
                        request = request.with_total();
                    }
                    let mut result = Vec::new();
                    loop {
                        let page = session.page(query, &request, cancel).unwrap();
                        assert_eq!(page.exact_total, counted.then_some(3));
                        result.extend(page.ids);
                        let Some(next) = page.next else {
                            break;
                        };
                        request = request.after(next);
                    }
                    assert_eq!(result, vec![chessdb::GameId(3), chessdb::GameId(4), chessdb::GameId(5)]);
                }
            }
        }
        let request = q::PageRequest::new(1).unwrap();
        let first = session.page(&direct, &request, cancel).unwrap();
        let after = request.after(first.next.unwrap());
        assert!(matches!(
            session.page(&fallback, &after, cancel),
            Err(NativeQueryError::Contract(q::QueryError::CursorQueryMismatch))
        ));
        let other = NativeQuerySession::new(&db).unwrap();
        assert!(matches!(
            other.page(&direct, &after, cancel),
            Err(NativeQueryError::Contract(q::QueryError::StaleCursor))
        ));
        assert!(matches!(
            session.page(&direct, &after, q::Cancellation(Some(&|| true))),
            Err(NativeQueryError::Contract(q::QueryError::Cancelled))
        ));
    }
}

#[test]
fn native_score_page_matches_generic_membership_and_pagination() {
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    for fixture in [classic_db("score-page-classic"), twocbh_db("score-page-modern")] {
        let db = Database::open(fixture.base()).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let cancel = q::Cancellation::default();
        for (score, expected) in [
            (q::Score::WhiteWin, vec![1]),
            (q::Score::BlackWin, vec![2, 5]),
            (q::Score::Draw, vec![3]),
            (q::Score::BothLost, vec![4]),
            (q::Score::Unfinished, vec![]),
        ] {
            let expected: Vec<_> = expected.into_iter().map(chessdb::GameId).collect();
            let atom = Expr::atom(R::Metadata(M::Score(score)));
            let direct = q::Query::new(atom.clone());
            let compound = q::Query::new(Expr::All(vec![atom, Expr::True]));
            for query in [&direct, &compound] {
                let count = session.page_measured(query, &q::PageRequest::count_only(), cancel).unwrap();
                assert_eq!(count.page.exact_total, Some(expected.len() as u64));
                assert!(count.page.ids.is_empty() && count.page.next.is_none());
                assert_eq!(count.diagnostics.replayed_records, 0);
                for counted in [false, true] {
                    let mut request = q::PageRequest::new(1).unwrap();
                    if counted {
                        request = request.with_total();
                    }
                    let mut ids = Vec::new();
                    loop {
                        let page = session.page(query, &request, cancel).unwrap();
                        assert_eq!(page.exact_total, counted.then_some(expected.len() as u64));
                        ids.extend(page.ids);
                        let Some(next) = page.next else { break };
                        request = request.after(next);
                    }
                    assert_eq!(ids, expected);
                }
            }
        }
    }
}

#[test]
fn native_score_page_preserves_forfeits_missing_and_corruption() {
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    let records = || {
        let mut gs = games();
        for (game, result) in gs.iter_mut().zip([6, 4, 5, 3, 255]) {
            game.result = result;
        }
        gs
    };
    for fixture in [classic_records("score-facts-classic", records()), twocbh_records("score-facts-modern", records())]
    {
        let db = Database::open(fixture.base()).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let cancel = q::Cancellation::default();
        // The invalid fifth result must not be interpreted as an absent score.
        for score in [q::Score::WhiteWin, q::Score::BlackWin, q::Score::Draw, q::Score::Unfinished] {
            let atom = Expr::atom(R::Metadata(M::Score(score)));
            for query in [q::Query::new(atom.clone()), q::Query::new(Expr::All(vec![atom, Expr::True]))] {
                assert!(matches!(
                    session.page(&query, &q::PageRequest::count_only(), cancel),
                    Err(NativeQueryError::Contract(q::QueryError::Undecodable(_)))
                ));
            }
        }
    }
}

#[test]
fn native_date_page_preserves_missing_partial_and_corrupt_facts() {
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    let records = || {
        let mut gs = games();
        gs[0].date = (2024, 2, 29);
        gs[1].date = (2024, 2, 0);
        gs[2].date = (2024, 0, 0);
        gs[3].date = (0, 0, 0);
        gs[4].date = (2023, 2, 29); // impossible date
        gs
    };
    let a = classic_records("date-errors-classic", records());
    let b = twocbh_records("date-errors-modern", records());
    for fixture in [a, b] {
        let db = Database::open(fixture.base()).unwrap();
        let session = NativeQuerySession::new(&db).unwrap();
        let atom = Expr::atom(R::Metadata(M::Date("2024.02".parse().unwrap())));
        let direct = q::Query::new(atom.clone());
        let fallback = q::Query::new(Expr::All(vec![atom, Expr::True]));
        for query in [&direct, &fallback] {
            let first = session.page(query, &q::PageRequest::new(1).unwrap(), q::Cancellation::default()).unwrap();
            assert_eq!(first.ids, vec![chessdb::GameId(1)]);
            assert!(first.next.is_some());
            assert!(matches!(
                session.page(query, &q::PageRequest::count_only(), q::Cancellation::default()),
                Err(NativeQueryError::Contract(q::QueryError::Undecodable(_)))
            ));
        }
    }
}

#[test]
fn canonical_rating_award_count_projection_and_sink_errors() {
    use chessdb::{
        BorrowedMainline, GameId, MainlineView,
        header::{HeaderReader, Projection, Request, Value, Visitor},
        metadata::{
            AwardMethod, CountPrecision, CountUnit, Fact, Field, MetadataView, PlayerSide, RatingKind, ReportedCount,
        },
        query::{self as q, Eligibility},
        read::{Database as ReadDatabase, RecordStream, VisitError},
        record::Cancel,
    };
    #[derive(Debug, PartialEq, Eq)]
    struct SinkFailure(GameId);
    struct Sink {
        classic: bool,
        visited: Vec<GameId>,
        stop: bool,
    }
    impl Visitor for Sink {
        type Error = SinkFailure;
        fn header<V: MetadataView>(&mut self, id: GameId, v: Projection<'_, V>) -> Result<(), SinkFailure> {
            if self.stop && id == GameId(2) {
                return Err(SinkFailure(id));
            }
            assert_eq!(v.get(Field::AwardMethod), Some(Value::AwardMethod(Fact::Value(AwardMethod::NonForfeit))));
            let rating = if id == GameId(1) { 2600 } else { 2500 };
            assert_eq!(
                v.get(Field::Rating(PlayerSide::White, RatingKind::ELO)),
                Some(Value::Number(Fact::Value(rating)))
            );
            assert_eq!(
                v.get(Field::ReportedCount(CountUnit::FullMoves)),
                Some(Value::ReportedCount(Fact::Value(ReportedCount {
                    value: if id == GameId(1) { 30 } else { 40 },
                    unit: CountUnit::FullMoves,
                    precision: if self.classic { CountPrecision::Exact } else { CountPrecision::Unspecified },
                })))
            );
            assert_eq!(v.get(Field::Score), None);
            self.visited.push(id);
            Ok(())
        }
    }
    for (classic, temp) in
        [(true, classic_db("canonical-projection-classic")), (false, twocbh_db("canonical-projection-modern"))]
    {
        let db = Database::open(temp.base()).unwrap();
        let cancel = Cancel::default();
        ReadDatabase::read(&db, &cancel, |s| {
            let fields = [
                Field::AwardMethod,
                Field::Rating(PlayerSide::White, RatingKind::ELO),
                Field::ReportedCount(CountUnit::FullMoves),
            ];
            let ids = [GameId(1), GameId(1), GameId(2)];
            let mut sink = Sink { classic, visited: vec![], stop: false };
            s.visit_headers(Request::indexed(&ids, &fields), &mut sink).unwrap();
            assert_eq!(sink.visited, ids);
            sink.visited.clear();
            sink.stop = true;
            assert!(matches!(
                s.visit_headers(Request::indexed(&ids, &fields), &mut sink),
                Err(VisitError::Visitor(SinkFailure(GameId(2))))
            ));
            assert_eq!(sink.visited, [GameId(1), GameId(1)]);
            sink.visited.clear();
            let unsupported = [fields[0], Field::ReportedCount(CountUnit::Plies)];
            assert!(matches!(
                s.visit_headers(Request::indexed(&ids, &unsupported), &mut sink),
                Err(VisitError::Request(_))
            ));
            assert!(sink.visited.is_empty());
            let mut scratch = Default::default();
            let main = s.borrowed_mainline(GameId(1), &mut scratch)?;
            assert_eq!(main.start().unwrap(), Board::startpos());
            assert_eq!(MainlineView::moves(&main).len(), 2);
            let mut delivered = vec![];
            let err = s.stream_records(Eligibility::Games, |r| {
                let id = r.record.game.header.id;
                if id == GameId(2) {
                    return Err(SinkFailure(id));
                }
                delivered.push(id);
                assert_eq!(r.record.rating(PlayerSide::White, RatingKind::ELO), Fact::Value(2600));
                assert_eq!(r.record.award_method(), Fact::Value(AwardMethod::NonForfeit));
                Ok(())
            });
            assert!(matches!(err, Err(VisitError::Visitor(SinkFailure(GameId(2))))), "{err:?}");
            assert_eq!(delivered, [GameId(1)]);
            let q = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
                side: PlayerSide::White,
                kind: RatingKind::ELO,
                min: Some(2600),
                max: None,
            })));
            let p = s.page_measured(&q, &q::PageRequest::new(10).unwrap().with_total(), q::Cancellation::default())?;
            assert_eq!(p.page.ids, [GameId(1), GameId(3)]);
            assert!(p.diagnostics.header_only);
            assert_eq!(p.diagnostics.replayed_records, 0);
            Ok(())
        })
        .unwrap();
    }
}

#[test]
fn classic_score_large_window_totals_cursors_and_unvisited_corruption() {
    use cbvault::bridge::ReadMode;
    use cbvault_format::cbh::RECORD_SIZE;
    use q::{Expr, MetadataAtom as M, RecordAtom as R};
    let mut b = Builder::new();
    let board = Board::startpos();
    let moves = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&board, &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false),
    );
    let mut expected = Vec::new();
    for id in 1..=9_000u64 {
        let h = b.game(&moves);
        h[0x1b] = (id % 8) as u8;
        if id % 11 == 0 {
            h[0] |= 0x80;
            h[0x1b] = 255; // ignored in inactive records
        } else if id % 8 == 1 || id % 8 == 5 {
            expected.push(chessdb::GameId(id));
        }
    }
    let f = b.write("score-window-boundaries");
    let atom = Expr::atom(R::Metadata(M::Score(q::Score::Draw)));
    let query = q::Query::new(atom.clone());
    let fallback = q::Query::new(Expr::All(vec![atom, Expr::True]));
    let cancel = q::Cancellation::default();
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(f.base(), mode).unwrap();
        let s = NativeQuerySession::new(&db).unwrap();
        assert_eq!(s.search_ids(&fallback, cancel).unwrap().0, expected);
        let total = s.page_measured(&query, &q::PageRequest::count_only(), cancel).unwrap();
        assert_eq!(total.page.exact_total, Some(expected.len() as u64));
        assert_eq!(total.diagnostics.matches, expected.len() as u64);
        assert_eq!(total.diagnostics.eligible_headers, 9_000 - 9_000 / 11);
        assert_eq!(total.diagnostics.header_rejected, total.diagnostics.eligible_headers - total.diagnostics.matches);
        assert_eq!(total.diagnostics.replayed_records, 0);
        for counted in [false, true] {
            let mut request = q::PageRequest::new(253).unwrap();
            if counted {
                request = request.with_total();
            }
            let mut actual = Vec::new();
            loop {
                let page = s.page(&query, &request, cancel).unwrap();
                assert_eq!(page.exact_total, counted.then_some(expected.len() as u64));
                actual.extend(page.ids);
                let Some(next) = page.next else { break };
                request = request.after(next);
            }
            assert_eq!(actual, expected);
        }
        assert!(matches!(
            s.page(&query, &q::PageRequest::count_only(), q::Cancellation(Some(&|| true))),
            Err(NativeQueryError::Contract(q::QueryError::Cancelled))
        ));
    }
    // The old scalar contract does not inspect beyond a no-total page's
    // lookahead, but an exact count must reject malformed active results.
    let mut data = std::fs::read(f.path(".cbh")).unwrap();
    data[8_999 * RECORD_SIZE + 0x1b] = 255;
    f.write(".cbh", &data);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(f.base(), mode).unwrap();
        let s = NativeQuerySession::new(&db).unwrap();
        assert_eq!(s.page(&query, &q::PageRequest::new(1).unwrap(), cancel).unwrap().ids, expected[..1]);
        for request in [q::PageRequest::count_only(), q::PageRequest::new(1).unwrap().with_total()] {
            assert!(matches!(
                s.page(&query, &request, cancel),
                Err(NativeQueryError::Contract(q::QueryError::Undecodable(_)))
            ));
        }
    }
}

#[test]
fn multi_wave_retained_ids_match_exact_membership() {
    use cbvault::query::{MoveNumbering, parse_fragment};
    let records = || (0..2400).flat_map(|_| games()).collect();
    let fixtures = [classic_records("multi-wave-classic", records()), twocbh_records("multi-wave-modern", records())];
    let all = q::Query::new(q::Expr::True);
    let replay = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(
        q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(parse_fragment("Pe4").unwrap()))),
            q::Window::new(1, 40, 1, MoveNumbering::Relative, q::VariationScope::Mainline).unwrap(),
        )
        .unwrap(),
    )));
    let dense: Vec<u32> = (1..=12000).collect();
    let selective: Vec<u32> = dense.iter().copied().filter(|id| id % 5 != 0).collect();
    for fixture in fixtures {
        for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let session = NativeQuerySession::new(&db).unwrap();
            for threads in [1, 4] {
                let ctx = SearchContext::new(threads).unwrap();
                for (query, expected) in [(&all, &dense), (&replay, &selective)] {
                    for retain in [Some(0), Some(1), Some(2049), Some(10000), None] {
                        let (ids, d) = session
                            .search_range_u32(query, &ctx, 1, 12000, retain, q::Cancellation::default())
                            .unwrap();
                        let count = retain.unwrap_or(expected.len()).min(expected.len());
                        assert_eq!(ids, expected[..count]);
                        assert_eq!(d.matches, expected.len() as u64);
                        assert_eq!(d.eligible_headers, 12000);
                    }
                }
            }
        }
    }
}
