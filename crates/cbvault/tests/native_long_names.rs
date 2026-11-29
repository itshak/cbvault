//! Native metadata must never be truncated to classic fixed field widths.
use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault::pgn::{PgnOptions, export_span_with_options};
use cbvault_fixtures::{
    TempDb,
    twocbh::{Builder, set_entities, words},
};
use gigachess::Board;

#[test]
fn native_long_unicode_names_survive_random_and_parallel_pgn() {
    let fixture = TempDb::create("native-long-names");
    let mut b = Builder::new();
    let last = "Ж".repeat(41);
    let first = "棋".repeat(31);
    let event = "大会".repeat(23);
    let site = "مدينة".repeat(11);
    let white = b.player(&last, &first);
    let black = b.player("Short", "Name");
    let tournament = b.tournament(&event, &site, 20250101);
    let at = b.moves(1, &words(&mut Board::startpos(), "e2e4"));
    set_entities(b.game(at), white, black, tournament);
    set_entities(b.game(at), black, white, tournament);
    b.write_to(&fixture);
    let base = fixture.path(".2cbh");
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(&base, mode).unwrap();
        let mut buf = GameBuf::new();
        for gui_tags in [false, true] {
            let opts = PgnOptions { gui_tags };
            let a = db.game_pgn_with_options(1, &mut buf, true, opts).unwrap();
            let b = db.game_pgn_with_options(2, &mut buf, true, opts).unwrap();
            assert!(a.contains(&format!("[White \"{last}, {first}\"]")));
            assert!(a.contains(&format!("[Event \"{event}\"]")));
            assert!(a.contains(&format!("[Site \"{site}\"]")));
            assert!(b.contains(&format!("[Black \"{last}, {first}\"]")));
            assert!(b.contains("[White \"Short, Name\"]"));
            let mut all = Vec::new();
            let stats = export_span_with_options(&base, &mut all, 2, 1, 8, 1, 2, opts).unwrap();
            assert_eq!(stats.failures, 0);
            assert_eq!(String::from_utf8(all).unwrap(), a + &b);
        }
    }
}
