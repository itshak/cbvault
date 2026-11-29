//! The same decoded entity search contract in both native database generations.
use cbvault::bridge::{Database, Filter, GameBuf, NameMatch, PlayerSide, ReadMode, scan_ids};
use cbvault_fixtures::{TempDb, classic, twocbh};
use cbvault_format::cbh::Entity;
use gigachess::Board;

#[test]
fn unicode_duplicate_names_and_concurrent_cold_lookup() {
    let mut c = classic::Builder::new();
    let mut v = twocbh::Builder::new();
    let ca = c.player("Xric", "Paul");
    let va = v.player("Éric", "Paul");
    let cb = c.player("Éric", "Anna");
    let vb = v.player("Éric", "Anna");
    for i in 0..5000 {
        let name = format!("Filler{i:05}");
        c.player(&name, "");
        v.player(&name, "");
    }
    let cc = c.player("Érica", "Beth");
    let vc = v.player("Érica", "Beth");
    let ct = c.tournament("Café", "Paris");
    let vt = v.tournament("Café", "Paris", 20260101);
    let ct2 = c.tournament("Café", "Lyon");
    let vt2 = v.tournament("Café", "Lyon", 20260102);
    let ca2 = c.annotator("Commentator");
    let va2 = v.player("Commentator", "Alice");
    let vs = v.source("Journal");
    let vteam1 = v.team("SC Bayern", 2025, 53);
    let vteam2 = v.team("SC Werder", 2024, 53);
    let _vtag = v.tag("GameTagShouldNotShadowSourceOrAnnotator");
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[classic::Tok::Mv("e2e4"), classic::Tok::End], 0, false),
    );
    let at = v.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    for (w, b, t) in [(ca, cc, ct), (cb, cc, ct2), (cc, cc, ct)] {
        let h = c.game(&record);
        h[0x09..0x0c].copy_from_slice(&w.to_be_bytes()[1..]);
        h[0x0c..0x0f].copy_from_slice(&b.to_be_bytes()[1..]);
        h[0x0f..0x12].copy_from_slice(&t.to_be_bytes()[1..]);
    }
    for (idx, (w, b, t)) in [(va, vc, vt), (vb, vc, vt2), (vc, vc, vt)].into_iter().enumerate() {
        let h = v.game(at);
        twocbh::set_entities(h, w, b, t);
        if idx == 0 {
            twocbh::set_annotator(h, va2);
            twocbh::set_source(h, vs);
            twocbh::set_teams(h, vteam1, vteam2);
        }
    }
    let classic = c.write("unified-classic-names");
    let path = classic.base().with_extension("cbp");
    let mut bytes = std::fs::read(&path).unwrap();
    let pos = bytes.windows(4).position(|w| w == b"Xric").unwrap();
    bytes[pos] = 0xc9;
    // Invalidate tree root; enumeration must still find all matches.
    bytes[4..8].copy_from_slice(&(-1i32).to_le_bytes());
    std::fs::write(&path, bytes).unwrap();
    let native = TempDb::create("unified-native-names");
    v.write_to(&native);
    for (path, players, tours, annotator, source, teams) in [
        (
            classic.base().with_extension("cbh"),
            [i64::from(ca), i64::from(cb), i64::from(cc)],
            [i64::from(ct), i64::from(ct2)],
            i64::from(ca2),
            None,
            None,
        ),
        (native.base().with_extension("2cbh"), [va, vb, vc], [vt, vt2], va2, Some(vs), Some(([vteam1, vteam2], va2))),
    ] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| {
                        let entities = db.entity_source();
                        let exact = entities.find(Entity::Player, "Éric", NameMatch::Exact).unwrap();
                        assert_eq!(exact.ids(), &players[..2]);
                        let prefix = entities.find(Entity::Player, "Éri", NameMatch::Prefix).unwrap();
                        assert_eq!(prefix.ids(), &players);
                        assert_eq!(entities.find(Entity::Tournament, "Café", NameMatch::Exact).unwrap().ids(), &tours);
                        assert_eq!(
                            entities.find(Entity::Annotator, "Commentator", NameMatch::Exact).unwrap().ids(),
                            &[annotator]
                        );
                        assert!(entities.find(Entity::Annotator, "GameTag", NameMatch::Prefix).unwrap().is_empty());
                        if let Some(id) = source {
                            assert_eq!(
                                entities.find(Entity::Source, "Journal", NameMatch::Exact).unwrap().ids(),
                                &[id]
                            );
                        }
                        if let Some((team_ids, ann_id)) = teams {
                            assert_eq!(
                                entities.find(Entity::Team, "SC Bayern", NameMatch::Exact).unwrap().ids(),
                                &[team_ids[0]]
                            );
                            assert_eq!(entities.find(Entity::Team, "SC ", NameMatch::Prefix).unwrap().ids(), &team_ids);
                            assert_eq!(entities.name(Entity::Team, team_ids[0]).unwrap().last_text(), "SC Bayern");
                            assert_eq!(entities.name(Entity::Annotator, ann_id).unwrap().first_text(), "Alice");
                        }
                        for absent in ["", "éRIC", "Nobody"] {
                            assert!(entities.find(Entity::Player, absent, NameMatch::Prefix).unwrap().is_empty());
                        }
                        for &id in exact.ids() {
                            assert_eq!(entities.name(Entity::Player, id).unwrap().last_text(), "Éric");
                        }
                    });
                }
            });
            let ids = db.entity_source().find(Entity::Player, "Éric", NameMatch::Exact).unwrap();
            let filter = Filter::Players { side: PlayerSide::Either, ids };
            assert_eq!(scan_ids(&db, &filter, 4).unwrap().ids(), &[1, 2]);
            if teams.is_some() {
                let mut gbuf = GameBuf::new();
                let game = db.game(1, &mut gbuf).unwrap();
                assert_eq!(game.annotator, "Commentator, Alice");
                assert_eq!(game.source, "Journal");
                assert_eq!(game.header.as_twocbh().unwrap().white_team(), vteam1);
                assert_eq!(game.header.as_twocbh().unwrap().black_team(), vteam2);
            }
        }
    }
}
