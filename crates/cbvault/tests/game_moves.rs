//! `Database::game_moves`: the same header and main line as `Database::game`,
//! with no names resolved, on both generations.

use cbvault::bridge::{Database, GameBuf};
use cbvault_fixtures::TempDb;
use cbvault_fixtures::classic::{self, Tok};
use cbvault_fixtures::twocbh::{self, set_entities, words};
use gigachess::Board;

fn same_moves_and_no_names(db: &Database, id: u32) {
    let mut full = GameBuf::new();
    let game = db.game(id, &mut full).expect("game");
    assert!(!game.white.is_empty(), "the full read resolves names");
    let (moves, start, header) = (game.moves.to_vec(), game.start_fen.map(str::to_owned), game.header.id());

    // The buffer is reused: names from the full read must not leak.
    let lean = db.game_moves(id, &mut full).expect("game_moves");
    assert_eq!(lean.moves, &moves[..]);
    assert_eq!(lean.start_fen.map(str::to_owned), start);
    assert_eq!(lean.header.id(), header);
    assert!(lean.white.is_empty() && lean.black.is_empty() && lean.event.is_empty());
}

#[test]
fn classic_game_moves() {
    let mut b = classic::Builder::new();
    let white = b.player("Carlsen", "Magnus");
    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Mv("g1f3"), Tok::End];
    let h = b.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &toks, 0, false)));
    h[0x09..0x0c].copy_from_slice(&white.to_be_bytes()[1..]);
    let db = b.write("game-moves-classic");
    let db = Database::open(db.path(".cbh")).unwrap();
    same_moves_and_no_names(&db, 1);
}

#[test]
fn twocbh_game_moves() {
    let temp = TempDb::create("game-moves-2cbh");
    let mut b = twocbh::Builder::new();
    let white = b.player("Kasparov", "Garry");
    let black = b.player("Deep Blue", "");
    let event = b.tournament("Man vs Machine", "Philadelphia", 19960210);
    let offset = b.moves(1, &words(&mut Board::startpos(), "e2e4 c7c5 g1f3"));
    set_entities(b.game(offset), white, black, event);
    b.write_to(&temp);
    let db = Database::open(temp.path(".2cbh")).unwrap();
    same_moves_and_no_names(&db, 1);
}
