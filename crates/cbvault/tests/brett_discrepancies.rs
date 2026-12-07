//! Public minimal reproductions of Brett's reported classic CBH differences.
//! The fixtures are original synthetic data, not extracted private games.
use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault::pgn::PgnOptions;
use cbvault_fixtures::classic::{self, Builder, Tok};
use gigachess::Board;

#[test]
fn cp1252_tail_and_annotator_agree_across_reader_projections() {
    let mut b = Builder::new();
    let player = b.player("JiX", "");
    let annotator = b.annotator("Synthetic Reviewer");
    let moves = classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false);
    let h = b.game(&classic::move_record(0, None, None, &moves));
    h[9..12].copy_from_slice(&player.to_be_bytes()[1..]);
    h[18..21].copy_from_slice(&annotator.to_be_bytes()[1..]);
    let fixture = b.write("brett-discrepancies");
    let mut names = std::fs::read(fixture.path(".cbp")).unwrap();
    let at = 28 + player as usize * (58 + 9) + 9;
    assert_eq!(&names[at..at + 3], b"JiX");
    names[at + 2] = 0xed;
    fixture.write(".cbp", &names);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        let mut buf = GameBuf::new();
        let g = db.game_with(1, &mut buf, false).unwrap();
        assert_eq!(g.white, "Jií");
        assert_eq!(g.annotator, "Synthetic Reviewer");
        let ordinary = db.game_pgn_with_options(1, &mut buf, true, PgnOptions::default()).unwrap();
        assert!(ordinary.contains("[White \"Jií\"]"));
        assert!(!ordinary.contains("[Annotator "));
        let extended = db.game_pgn_with_options(1, &mut buf, true, PgnOptions { gui_tags: true }).unwrap();
        assert!(extended.contains("[White \"Jií\"]"));
        assert!(extended.contains("[Annotator \"Synthetic Reviewer\"]"));
    }
}
