//! Synthetic companion and kind-specific metadata regression coverage.
use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault::pgn::PgnOptions;
use cbvault_fixtures::{TempDb, classic, twocbh};
use gigachess::Board;

#[test]
fn classic_cbj_malformed_and_disagreeing_offsets_are_not_absent() {
    let mut b = classic::Builder::new();
    let stream = classic::encode(&Board::startpos(), &[classic::Tok::Mv("e2e4"), classic::Tok::End], 0, false);
    b.game(&classic::move_record(0, None, None, &stream));
    let fixture = b.write("metadata-cbj");
    let opts = PgnOptions { gui_tags: true };
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let path = fixture.path(".cbj");
        let _ = std::fs::remove_file(&path);
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        let h = db.header_ref(1).unwrap();
        let (moves, anns) = (h.moves_offset(), h.annotations_offset());
        assert!(db.cbj().unwrap().is_none());
        drop(db);
        let mut bytes = vec![0u8; 32 + 120];
        bytes[..4].copy_from_slice(&6u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&120u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        bytes[32..40].fill(255);
        bytes[32 + 0x0c..32 + 0x14].copy_from_slice(&anns.to_be_bytes());
        bytes[32 + 0x1e..32 + 0x26].copy_from_slice(&moves.to_be_bytes());
        bytes[32 + 0x50..32 + 0x58].copy_from_slice(&0x123456789u64.to_be_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        assert_eq!(db.metadata(1).unwrap().game_id, Some(0x123456789));
        assert!(db.game_pgn_with_options(1, &mut GameBuf::new(), false, opts).unwrap().contains("4886718345"));
        drop(db);
        bytes[32 + 0x1e..32 + 0x26].copy_from_slice(&(moves + 1).to_be_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        assert!(db.metadata(1).is_err());
        assert!(db.game_pgn_with_options(1, &mut GameBuf::new(), false, opts).is_err());
        drop(db);
        std::fs::write(&path, [0u8; 3]).unwrap();
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        assert!(db.cbj().is_err());
        assert!(db.metadata(1).is_err());
    }
}
#[test]
fn native_game_tags_and_non_game_authors_are_resolved_by_kind() {
    let temp = TempDb::create("metadata-native-kinds");
    let mut b = twocbh::Builder::new();
    let author = b.player("Éric", "A");
    let tag = b.tag("Study title");
    let tournament = b.tournament("Event", "Paris", 20250101);
    let at = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    let game = b.game(at);
    game[0x50..0x58].copy_from_slice(&tag.to_le_bytes());
    let text = b.text(tag, author, at);
    text[0x10..0x18].copy_from_slice(&tournament.to_le_bytes());
    b.analysis(tag, author, at);
    b.write_to(&temp);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        for id in 1..=3 {
            let m = db.metadata(id).unwrap();
            assert_eq!(m.game_tags[0].text, "Study title");
            if id != 1 {
                assert_eq!(m.author.unwrap().last, "Éric");
                assert!(m.white.is_none());
                assert!(m.annotator.is_none());
            }
            if id == 2 {
                assert_eq!(m.tournament.unwrap().title, "Event");
            }
        }
    }
}
