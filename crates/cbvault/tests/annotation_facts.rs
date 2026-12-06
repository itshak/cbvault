//! Synthetic native annotation facts and attachment identity.
use cbvault::bridge::{AnnotationAttachment as A, AnnotationRead, Database, ReadMode};
use cbvault_fixtures::{
    TempDb,
    classic::{self, Builder, Tok},
    twocbh,
};
use gigachess::Board;

fn classic_db() -> TempDb {
    let mut b = Builder::new();
    let line = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Var, Tok::Mv("g1f3"), Tok::End, Tok::Mv("f1c4"), Tok::End];
    let rec = classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &line, 0, false));
    b.game(&rec);
    b.annotations(&classic::annotation_items(
        1,
        &[classic::text_item(-1, false, 42, "whole game"), classic::symbols_item(3, 1, 0, 0), (3, 0xee, vec![4, 5])],
    ));
    b.game(&rec);
    b.write("annotation-facts-classic")
}
fn modern_db() -> TempDb {
    let tmp = TempDb::create("annotation-facts-modern");
    let mut b = twocbh::Builder::new();
    b.player("White", "A");
    b.player("Black", "B");
    b.tournament_with_type("Event", "FRA", 0, 0);
    let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let good = b.annotations(&twocbh::annotations(&[
        (-1, vec![twocbh::text_annotation(false, 1, "whole game")]),
        (1, vec![twocbh::symbols_annotation(1, 0, 0)]),
    ]));
    let bad = b.annotations(&twocbh::annotations(&[
        (-1, vec![twocbh::text_annotation(false, 1, "prefix")]),
        (1, vec![vec![0xff, 0xff]]),
    ]));
    b.annotated_game(moves, good);
    b.game(moves);
    b.annotated_game(moves, bad);
    b.write_to(&tmp);
    tmp
}
#[test]
fn borrowed_annotation_facts_and_attachments() {
    let a = classic_db();
    let b = modern_db();
    for (path, modern) in [(a.base(), false), (b.base(), true)] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let mut scratch = Vec::new();
            let mut facts = Vec::new();
            let state = db
                .visit_annotation_facts(1, &mut scratch, |f| {
                    assert_eq!(f.game, 1);
                    assert!(f.record_offset > 0);
                    facts.push((f.attachment, format!("{:?}", f.kind()), f.item_offset));
                    Ok(())
                })
                .unwrap();
            assert_eq!(state, AnnotationRead::Present(if modern { 2 } else { 3 }));
            assert_eq!(facts[0].0, A::Record);
            assert_eq!(facts[0].1, "Text");
            assert_eq!(facts[1].0, A::StoredMove(if modern { 1 } else { 3 }));
            assert_eq!(facts[1].1, "Symbols");
            assert!(facts[0].2 < facts[1].2);
            assert_eq!(
                db.visit_annotation_facts(2, &mut scratch, |_| panic!("absent annotation callback")).unwrap(),
                if modern { AnnotationRead::Present(0) } else { AnnotationRead::Absent }
            );
            let m = db.resolve_annotation_move(1, if modern { 1 } else { 3 }).unwrap().unwrap();
            assert_eq!(m.variation, if modern { vec![] } else { vec![2, 0] });
            assert_eq!(m.local_index, if modern { 1 } else { 0 });
            assert!(db.resolve_annotation_move(1, 100).unwrap().is_none());
            if modern {
                assert!(
                    db.visit_annotation_facts(3, &mut scratch, |_| panic!("partial invalid frame delivered")).is_err()
                );
            } else {
                assert!(facts[2].1.starts_with("Other"));
            }
        }
    }
}
