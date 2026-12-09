//! Named classic CBH searches agree in mapped and positioned modes.
use cbvault::bridge::{Database, Filter, NameMatch, ReadMode, scan};
use cbvault_fixtures::classic::Builder;
use cbvault_format::cbh::Entity;

#[test]
fn positioned_name_resolution_and_named_scans_match_mapped() {
    let mut b = Builder::new();
    let a = b.player("Shared", "Alice");
    let c = b.player("Shared", "Éric");
    let event = b.tournament("Café", "Paris");
    for i in 0..3000 {
        b.player(&format!("Name{i:04}"), "First");
    }
    let z = b.player("Shared", "Late");
    for i in 0..17000 {
        let h = b.game(&[0; 6]);
        let white = if i % 2 == 0 { a } else { c };
        h[0x09..0x0c].copy_from_slice(&white.to_be_bytes()[1..]);
        h[0x0c..0x0f].copy_from_slice(&z.to_be_bytes()[1..]);
        h[0x0f..0x12].copy_from_slice(&event.to_be_bytes()[1..]);
    }
    let fixture = b.write("classic-positioned-names");
    // Inject a legacy Windows-1252 byte into an otherwise generated fixture.
    let path = fixture.base().with_extension("cbp");
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.windows(5).position(|w| w == b"Alice").unwrap();
    bytes[at] = 0xc9;
    std::fs::write(&path, bytes).unwrap();

    let mapped = Database::open_with_mode(fixture.base(), ReadMode::MappedPreferred).unwrap();
    let low = Database::open_with_mode(fixture.base(), ReadMode::Positioned).unwrap();
    for db in [&mapped, &low] {
        let entities = db.entity_source().as_classic().unwrap();
        assert_eq!(
            db.entity_source().find(Entity::Player, "Shared", NameMatch::Exact).unwrap().ids(),
            &[i64::from(a), i64::from(c), i64::from(z)]
        );
        assert_eq!(
            db.entity_source().find(Entity::Player, "Share", NameMatch::Prefix).unwrap().ids(),
            &[i64::from(a), i64::from(c), i64::from(z)]
        );
        assert!(db.entity_source().find(Entity::Player, "Missing", NameMatch::Exact).unwrap().is_empty());
        assert_eq!(
            db.entity_source().find(Entity::Tournament, "Café", NameMatch::Exact).unwrap().ids(),
            &[i64::from(event)]
        );
        let mut out = String::new();
        assert!(entities.player_text(a, &mut out).unwrap());
        assert_eq!(out, "Shared, Élice");
        let mut found = Vec::new();
        entities
            .for_each(Entity::Player, |id, name| {
                let mut s = String::new();
                name.push_text(&mut s);
                found.push((id, s));
            })
            .unwrap();
        assert!(found.contains(&(z, "Shared, Late".to_string())));
        assert!(found.contains(&(a, "Shared, Élice".to_string())));
        assert!(entities.with_name(Entity::Player, u32::MAX, |n| n.is_none()).unwrap());
    }
    let mut mapped_list = mapped.headers();
    let mut low_list = low.headers();
    for (x, y) in mapped_list.by_ref().zip(low_list.by_ref()) {
        let (x, y) = (x.unwrap(), y.unwrap());
        assert_eq!(x.id, y.id);
        assert_eq!(x.header.bytes(), y.header.bytes());
        assert_eq!(x.white, y.white);
        assert_eq!(x.black, y.black);
        assert_eq!(x.event, y.event);
        assert_eq!(x.site, y.site);
        assert_eq!(x.white.last_text(), y.white.last_text());
        assert_eq!(x.white.first_text(), y.white.first_text());
    }
    assert_eq!(mapped_list.stats().games, 17000);
    assert_eq!(mapped_list.stats(), low_list.stats());
    assert_eq!(low.game_count().unwrap(), 17000);
    for filter in [
        Filter::All,
        Filter::player(a),
        Filter::player(z),
        Filter::EloAtLeast(0),
        Filter::EloAtLeast(1800),
        Filter::WhiteEloAtLeast(0).and(Filter::BlackEloAtLeast(0)),
    ] {
        let expected = scan(&mapped, &filter, 1).unwrap();
        let plan = cbvault::bridge::IdPagePlan::new(&low, &filter, 4).unwrap();
        for (offset, limit) in [(0, 0), (0, 100), (8190, 100), (16000, 100), (20000, 100)] {
            let page = plan.metadata_page(offset as u64, limit).unwrap();
            let start = offset.min(expected.len());
            let end = (start + limit).min(expected.len());
            assert_eq!(page.stats().matches, expected.len() as u64);
            assert_eq!(page.matches().len(), end - start);
            for (x, y) in page.matches().iter().zip(&expected.matches()[start..end]) {
                assert_eq!(x.id, y.id);
                assert_eq!(x.header.bytes(), y.header.bytes());
                assert_eq!(x.white, y.white);
                assert_eq!(x.black, y.black);
                assert_eq!(x.event, y.event);
            }
        }

        for threads in [1, 4] {
            let mapped_parallel = scan(&mapped, &filter, threads).unwrap();
            assert_eq!(mapped_parallel.ids(), expected.ids());
            for (x, y) in mapped_parallel.matches().iter().zip(expected.matches()) {
                assert_eq!(x.header.bytes(), y.header.bytes());
                assert_eq!((&x.white, &x.black, &x.event), (&y.white, &y.black, &y.event));
            }
            let actual = scan(&low, &filter, threads).unwrap();
            assert_eq!(actual.ids(), expected.ids());
            assert_eq!(actual.is_empty(), expected.is_empty());
            for (x, y) in actual.matches().iter().zip(expected.matches()) {
                assert_eq!(x.header.bytes(), y.header.bytes());
                assert_eq!(x.white, y.white);
                assert_eq!(x.black, y.black);
                assert_eq!(x.event, y.event);
                assert_eq!(x.event.first(), b"");
                assert_eq!(x.event.last(), "Café".as_bytes());
            }
        }
    }
}
