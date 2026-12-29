//! Independently invented fixture shaped like a paged desktop import worker.
//! No external application source or database content is included.
use cbvault::bridge::{Database, GameBuf};
use cbvault_fixtures::{TempDb, classic, twocbh};
use gigachess::Board;

fn replace_same_width(path: &std::path::Path, old: &[u8], new: &[u8]) {
    assert!(new.len() <= old.len());
    let mut bytes = std::fs::read(path).unwrap();
    let at = bytes.windows(old.len()).position(|w| w == old).unwrap();
    bytes[at..at + old.len()].fill(0);
    bytes[at..at + new.len()].copy_from_slice(new);
    std::fs::write(path, bytes).unwrap();
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args_os().nth(1).expect("output directory"));
    std::fs::create_dir_all(&out).unwrap();
    let mut cl = classic::Builder::new();
    let greek = cl.player("Παππάς", "Νίκος"); // valid UTF-8
    let western = cl.player("García", "José"); // mutated below to legacy CP1252
    let legacy = cl.player("LEGACY_GREEK", ""); // explicitly ambiguous CP1253
    let event = cl.tournament("Athens", "Ελλάδα");
    let legacy_event = cl.tournament("LEGACYEVENT", "Athens");
    let legacy_annotator = cl.annotator("LEGACYANNOTATOR");
    let encoded = classic::encode(&Board::startpos(), &[classic::Tok::Mv("e2e4"), classic::Tok::End], 0, false);
    let record = classic::move_record(0, None, None, &encoded);
    let h = cl.game(&record);
    h[9..12].copy_from_slice(&greek.to_be_bytes()[1..]);
    h[12..15].copy_from_slice(&western.to_be_bytes()[1..]);
    h[15..18].copy_from_slice(&event.to_be_bytes()[1..]);
    cl.annotations(&classic::annotation_items(1, &[classic::text_item(-1, false, 0, "A generated annotation.")]));
    cl.game(&record)[0] |= 0x80;
    cl.text(&[(0, b"Non-game text")]);
    let h = cl.game(&record);
    h[9..12].copy_from_slice(&legacy.to_be_bytes()[1..]);
    h[12..15].copy_from_slice(&western.to_be_bytes()[1..]);
    h[15..18].copy_from_slice(&legacy_event.to_be_bytes()[1..]);
    h[18..21].copy_from_slice(&legacy_annotator.to_be_bytes()[1..]);
    cl.annotations(&classic::annotation_items(4, &[classic::text_item(-1, false, 0, "GREEKX")]));
    cl.game(&classic::move_record(0, None, None, &[0xff]));
    let cl = cl.write("consumer-classic");
    replace_same_width(&cl.path(".cbp"), "García".as_bytes(), b"Garc\xeda");
    replace_same_width(&cl.path(".cbp"), b"LEGACY_GREEK", b"\xd0\xe1\xf0\xf0\xdc\xf2"); // Παππάς, CP1253
    replace_same_width(&cl.path(".cbt"), b"LEGACYEVENT", b"\xd0\xe1\xf0\xf0\xdc\xf2");
    replace_same_width(&cl.path(".cbc"), b"LEGACYANNOTATOR", b"\xd0\xe1\xf0\xf0\xdc\xf2");
    replace_same_width(&cl.path(".cba"), b"GREEKX", b"\xd0\xe1\xf0\xf0\xdc\xf2");
    // A separate explicit Greek-fallback set restores the Western label to
    // UTF-8, since mixed ambiguous legacy byte pages cannot be inferred.
    let greek_set = TempDb::create("consumer-greek");
    for entry in std::fs::read_dir(cl.dir()).unwrap() {
        let path = entry.unwrap().path();
        let ext = path.extension().unwrap().to_string_lossy();
        std::fs::copy(&path, greek_set.path(&format!(".{ext}"))).unwrap();
    }
    replace_same_width(&greek_set.path(".cbp"), b"Garc\xeda\0", "García".as_bytes());
    let modern = TempDb::create("consumer-v2");
    let mut tw = twocbh::Builder::new();
    let greek = tw.player("Παππάς", "Νίκος");
    let western = tw.player("García", "José");
    let event = tw.tournament("Athens", "Ελλάδα", 0);
    let moves = tw.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let annotation = tw
        .annotations(&twocbh::annotations(&[(0, vec![twocbh::text_annotation(false, 1, "A generated annotation.")])]));
    twocbh::set_entities(tw.annotated_game(moves, annotation), greek, western, event);
    tw.game(moves)[0] |= 0x80;
    tw.text(-1, -1, moves);
    twocbh::set_entities(tw.game(moves), western, greek, event);
    let bad = tw.move_frame_raw(&twocbh::corrupted_checksum_frame(1, &[1, 2, 3, 4]));
    tw.game(bad);
    tw.write_to(&modern);
    for (fixture, ext) in [(&cl, ".cbh"), (&modern, ".2cbh"), (&greek_set, ".cbh")] {
        let p = fixture.path(ext);
        let name = p.file_stem().unwrap();
        let dest = out.join(name);
        std::fs::create_dir(&dest).unwrap();
        for entry in std::fs::read_dir(fixture.dir()).unwrap() {
            let path = entry.unwrap().path();
            std::fs::copy(&path, dest.join(path.file_name().unwrap())).unwrap();
        }
        let db = if name == "consumer-greek" {
            Database::open_with_codepage(
                &p,
                cbvault::bridge::ReadMode::MappedPreferred,
                cbvault_format::codepage::CodePage::GREEK,
            )
            .unwrap()
        } else {
            Database::open(&p).unwrap()
        };
        assert!(matches!(db.game_pgn_with(5, &mut GameBuf::new(), true), Err(cbvault::bridge::Error::Corrupt { .. })));
        for id in [1, 4] {
            let pgn = db.game_pgn_with(id, &mut GameBuf::new(), true).unwrap();
            if name == "consumer-greek" && id == 4 {
                assert!(pgn.contains("Παππάς"));
                assert!(pgn.contains("García"));
                assert!(pgn.contains("{Παππάς}"));
                let md = db.metadata(id).unwrap();
                assert_eq!(md.white.unwrap().last, "Παππάς");
                assert_eq!(md.tournament.unwrap().title, "Παππάς");
                assert_eq!(md.annotator.as_deref(), Some("Παππάς"));
            }
            std::fs::write(out.join(format!("{}-{id}.pgn", name.to_string_lossy())), pgn).unwrap();
        }
    }
}
