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

/// Authored, format-independent reproduction of the Hydra64 text concerns.
/// The same unlabelled legacy bytes can mean Western or Cyrillic text;
/// retaining the original bytes is mandatory, guessing is not a fix.
#[test]
fn authored_annotation_encoding_ambiguity_keeps_native_bytes() {
    use cbvault_format::codepage::CodePage;
    use cbvault_format::game::annotations::{Annotation, decode};

    let texts: [&[u8]; 5] = [
        "Привет ♘ {literal}".as_bytes(),
        "שלום".as_bytes(),
        "ÀÁ".as_bytes(),
        "\u{e028} literal punctuation!".as_bytes(),
        &[0xc0, 0xc1],
    ];
    let mut classic = Builder::new();
    let line = [Tok::Mv("e2e4"), Tok::End];
    let rec = classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &line, 0, false));
    classic.game(&rec);
    let items: Vec<_> = texts
        .iter()
        .map(|bytes| {
            let mut payload = vec![0, 0];
            payload.extend_from_slice(bytes);
            (-1, 0x02, payload)
        })
        .collect();
    classic.annotations(&classic::annotation_items(1, &items));
    let a = classic.write("authored-encoding-classic");

    let b = TempDb::create("authored-encoding-modern");
    let mut modern = twocbh::Builder::new();
    let moves = modern.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    let items = texts
        .iter()
        .map(|bytes| {
            let mut item = twocbh::text_annotation(false, 7, "");
            item[6..10].copy_from_slice(&(bytes.len() as i32).to_le_bytes());
            item.extend_from_slice(bytes);
            item
        })
        .collect();
    let ann = modern.annotations(&twocbh::annotations(&[(-1, items)]));
    modern.annotated_game(moves, ann);
    modern.write_to(&b);

    for path in [a.base(), b.base()] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let mut scratch = Vec::new();
            let mut seen = Vec::new();
            let status = db
                .visit_annotation_facts(1, &mut scratch, |f| {
                    assert_eq!(f.attachment, A::Record);
                    let Annotation::Text { text, .. } = f.annotation else {
                        panic!("expected text");
                    };
                    seen.push(text.to_vec());
                    Ok(())
                })
                .unwrap();
            assert_eq!(status, AnnotationRead::Present(texts.len() as u32));
            assert_eq!(seen, texts);
        }
    }
    for bytes in &texts[..4] {
        assert_eq!(decode(bytes), std::str::from_utf8(bytes).unwrap());
    }
    assert_eq!(decode(texts[4]), "ÀÁ");
    assert_eq!(CodePage::new(1251).decode(texts[4]), "АБ");
}
