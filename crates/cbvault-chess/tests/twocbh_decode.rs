// Copyright (c) 2026 the cbvault contributors (MIT). See LICENSE.
//! Unit tests for 2CBH move decoding.

use std::path::Path;

use cbvault_chess::decode::{GameRef, MoveSink};
use cbvault_chess::start::{Start, start_board};
use cbvault_chess::tree::{MovesBuf, decode_v2_into};
use cbvault_chess::v2::{decode_v2_start, walk_v2};
use cbvault_fixtures::twocbh::{framed, words, words_960};
use cbvault_format::twocbh::moves::GameMoves;
use gigachess::{Board, Move, Square};

struct CollectMoves(Vec<u16>);

impl MoveSink for CollectMoves {
    fn play(&mut self, _board: &Board, mv: u16, _main: bool) {
        self.0.push(mv);
    }
    fn played(&mut self, _board: &Board) {}
    fn branch(&mut self) {}
    fn resume(&mut self) {}
}

#[test]
fn test_v2_standard_game_replay() {
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6");
    let mut content = Vec::new();
    content.extend(0xfffcu16.to_le_bytes()); // MOVES
    for w in move_words {
        content.extend(w.to_le_bytes());
    }
    content.extend(0xffffu16.to_le_bytes()); // END_OF_LINE

    let raw = framed(1, &content);
    let game = GameMoves::parse(Path::new("test.2cbg"), &raw).expect("parse game");
    assert!(!game.is_chess960());

    let mut sink = CollectMoves(Vec::new());
    let stats = walk_v2(GameRef::new(1), &game, &mut sink).expect("walk game");
    assert_eq!(stats.total_plies, 6);
    assert_eq!(stats.main_line_plies, 6);
    assert_eq!(stats.lines, 1);
    assert_eq!(sink.0.len(), 6);

    // Test with MovesBuf
    let mut buf = MovesBuf::default();
    let stats2 = decode_v2_into(GameRef::new(1), &game, &mut buf).expect("decode into");
    assert_eq!(stats2.total_plies, 6);
    assert_eq!(buf.len(), 6);
}

#[test]
fn test_v2_null_move_replay() {
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 -- g1f3");
    let mut content = Vec::new();
    content.extend(0xfffcu16.to_le_bytes());
    for w in move_words {
        content.extend(w.to_le_bytes());
    }
    content.extend(0xffffu16.to_le_bytes());

    let raw = framed(1, &content);
    let game = GameMoves::parse(Path::new("test.2cbg"), &raw).expect("parse game");

    let mut sink = CollectMoves(Vec::new());
    let stats = walk_v2(GameRef::new(1), &game, &mut sink).expect("walk game");
    assert_eq!(stats.total_plies, 3);
}

#[test]
fn test_v2_castling_standard() {
    let mut board = Board::startpos();
    let move_words = words(&mut board, "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 e1g1 g8f6");
    let mut content = Vec::new();
    content.extend(0xfffcu16.to_le_bytes());
    for w in move_words {
        content.extend(w.to_le_bytes());
    }
    content.extend(0xffffu16.to_le_bytes());

    let raw = framed(1, &content);
    let game = GameMoves::parse(Path::new("test.2cbg"), &raw).expect("parse game");

    let mut sink = CollectMoves(Vec::new());
    let stats = walk_v2(GameRef::new(1), &game, &mut sink).expect("walk game");
    assert_eq!(stats.total_plies, 8);
    // White castling e1g1 is at ply 7 (index 6), king-to-rook: e1h1 (e1 = 4, h1 = 7)
    let castle_move = sink.0[6];
    let mv = Move::from_word(castle_move);
    assert_eq!(mv.from(), Square(4));
    assert_eq!(mv.to(), Square(7));
}

#[test]
fn test_v2_chess960_castling() {
    let mut board = start_board(&Start::Chess960(0)).unwrap();
    let move_words = words_960(&mut board, 0, "d2d4");
    let mut content = Vec::new();
    content.extend(0xfffbu16.to_le_bytes()); // START_POSITION
    content.extend(0u16.to_le_bytes()); // Chess960 pos 0
    content.extend(0xfffcu16.to_le_bytes()); // MOVES
    for w in move_words {
        content.extend(w.to_le_bytes());
    }
    content.extend(0xffffu16.to_le_bytes());

    let raw = framed(2, &content); // tag 2 = Chess960
    let game = GameMoves::parse(Path::new("test.2cbg"), &raw).expect("parse game");
    assert!(game.is_chess960());

    let start = decode_v2_start(&game).expect("start");
    assert_eq!(start, Start::Chess960(0));
    assert_cache_policies(&game);

    let mut sink = CollectMoves(Vec::new());
    let stats = walk_v2(GameRef::new(1), &game, &mut sink).expect("walk game");
    assert_eq!(stats.total_plies, 1);
}

#[test]
fn test_v2_variations() {
    // 1. e4 e5 (1... c5) 2. Nf3
    let mut b0 = Board::startpos();
    let w_e4 = words(&mut b0, "e2e4")[0];
    let mut b1 = b0;
    let w_e5 = words(&mut b1, "e7e5")[0];
    let w_nf3 = words(&mut b1, "g1f3")[0];
    let mut b_alt = b0;
    let w_c5 = words(&mut b_alt, "c7c5")[0];

    let mut content = Vec::new();
    content.extend(0xfffcu16.to_le_bytes()); // MOVES
    content.extend(w_e4.to_le_bytes());
    content.extend(w_e5.to_le_bytes());
    content.extend(0xfffdu16.to_le_bytes()); // ALTERNATIVE on e5
    content.extend(w_nf3.to_le_bytes()); // continues main line
    content.extend(0xffffu16.to_le_bytes()); // END_OF_LINE for main line
    content.extend(w_c5.to_le_bytes()); // alternative c5
    content.extend(0xffffu16.to_le_bytes()); // END_OF_LINE for c5

    let raw = framed(1, &content);
    let game = GameMoves::parse(Path::new("test.2cbg"), &raw).expect("parse game");

    let mut buf = MovesBuf::default();
    let stats = decode_v2_into(GameRef::new(1), &game, &mut buf).expect("decode into");
    assert_eq!(stats.lines, 2);
    assert_eq!(stats.total_plies, 4);
    assert_eq!(stats.main_line_plies, 3);
    assert_eq!(buf.is_main(), &[true, true, true, false]);
    assert_cache_policies(&game);
}

#[test]
fn test_v2_setup_castling_rights_recipe_6_2() {
    use cbvault_chess::movetable::{self, CastleSide, Color as MColor, MoveWord, Piece as MPiece};

    let mut content = Vec::new();
    // Start position marker
    content.extend(0xfffbu16.to_le_bytes());
    // Word 0: Move 1
    content.extend(1u16.to_le_bytes());
    // Word 1: White to move, rights: White O-O and White O-O-O (bits 0 and 1 -> 0x03 in high byte)
    let w1 = 0x03u16 << 8;
    content.extend(w1.to_le_bytes());
    // Word 2: Reserved (0)
    content.extend(0u16.to_le_bytes());

    // Piece placement:
    // White King on e1 (sq 4), White Rook on h1 (sq 7), Black King on e8 (sq 60)
    let pw_wk = movetable::encode_piece_word(MColor::White, MPiece::King, 4).unwrap();
    let pw_wr = movetable::encode_piece_word(MColor::White, MPiece::Rook, 7).unwrap();
    let pw_bk = movetable::encode_piece_word(MColor::Black, MPiece::King, 60).unwrap();
    content.extend(pw_wk.to_le_bytes());
    content.extend(pw_wr.to_le_bytes());
    content.extend(pw_bk.to_le_bytes());

    // Moves section
    content.extend(0xfffcu16.to_le_bytes());
    // Castling short for White
    let castle_word = movetable::encode(MoveWord::Castle { color: MColor::White, side: CastleSide::Short }).unwrap();
    content.extend(castle_word.to_le_bytes());
    content.extend(0xffffu16.to_le_bytes());

    let raw = framed(1, &content);
    let game = GameMoves::parse(Path::new("setup_castle.2cbg"), &raw).expect("parse game");
    let start = decode_v2_start(&game).expect("decode start");

    match start {
        Start::Setup(ref setup) => {
            assert_eq!(setup.move_number, 1);
            assert_eq!(setup.side_to_move, gigachess::Color::White);
            assert_eq!(setup.castling, 0x03);
        }
        _ => panic!("expected setup start"),
    }

    let mut sink = CollectMoves(Vec::new());
    let stats = walk_v2(GameRef::new(1), &game, &mut sink).expect("replay setup castling");
    assert_eq!(stats.total_plies, 1);
    let mv = Move::from_word(sink.0[0]);
    // Castling e1 to h1 (king to rook)
    assert_eq!(mv.from(), Square(4));
    assert_eq!(mv.to(), Square(7));
}

// Every mode must decode the same moves and positions; only the requested
// caches are observed. Recompute the key independently of the cache policy.
#[derive(Default)]
struct CacheTrace {
    hash: bool,
    checkers: bool,
    moves: Vec<(u16, bool)>,
    positions: Vec<u64>,
    checks: Vec<u64>,
}

impl MoveSink for CacheTrace {
    fn play(&mut self, _: &Board, mv: u16, main: bool) {
        self.moves.push((mv, main));
    }

    fn played(&mut self, board: &Board) {
        let key = board.zobrist_full();
        if self.hash {
            assert_eq!(board.zobrist(), key);
        }
        self.positions.push(key);
        if self.checkers {
            self.checks.push(board.checkers_bb());
        }
    }

    fn branch(&mut self) {}
    fn resume(&mut self) {}
    fn wants_zobrist(&self) -> bool {
        self.hash
    }
    fn wants_checkers(&self) -> bool {
        self.checkers
    }
}

fn assert_cache_policies(game: &GameMoves<'_>) {
    let mut reference = CacheTrace { hash: true, checkers: true, ..Default::default() };
    let stats = walk_v2(GameRef::new(1), game, &mut reference).unwrap();
    for (hash, checkers) in [(false, false), (true, false), (false, true)] {
        let mut trace = CacheTrace { hash, checkers, ..Default::default() };
        let got = walk_v2(GameRef::new(1), game, &mut trace).unwrap();
        assert_eq!(got.total_plies, stats.total_plies);
        assert_eq!(got.main_line_plies, stats.main_line_plies);
        assert_eq!(got.lines, stats.lines);
        assert_eq!(trace.moves, reference.moves);
        assert_eq!(trace.positions, reference.positions);
        if checkers {
            assert_eq!(trace.checks, reference.checks);
        }
    }
}

#[test]
fn v2_cache_policies_preserve_positions_and_requested_caches() {
    for line in [
        "e2e4 -- g1f3",
        "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 e1g1 g8f6",
        "e2e4 a7a6 e4e5 d7d5 e5d6",
        "a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2 b7a8q g2h1q",
        "e2e4 e7e5 f1b5 a7a6 b5d7",
    ] {
        let mut board = Board::startpos();
        let mut content = 0xfffcu16.to_le_bytes().to_vec();
        for w in words(&mut board, line) {
            content.extend(w.to_le_bytes());
        }
        content.extend(0xffffu16.to_le_bytes());
        let raw = framed(1, &content);
        let game = GameMoves::parse(Path::new("cache.2cbg"), &raw).unwrap();
        assert_cache_policies(&game);
    }
}

#[test]
fn v2_cache_policies_reject_pass_in_check() {
    let mut board = Board::startpos();
    let mut content = 0xfffcu16.to_le_bytes().to_vec();
    for w in words(&mut board, "e2e4 f7f6 d1h5") {
        content.extend(w.to_le_bytes());
    }
    assert!(board.in_check());
    content.extend(cbvault_chess::movetable::NULL_MOVE.to_le_bytes());
    content.extend(0xffffu16.to_le_bytes());
    let raw = framed(1, &content);
    let game = GameMoves::parse(Path::new("illegal-pass.2cbg"), &raw).unwrap();
    for (hash, checkers) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut trace = CacheTrace { hash, checkers, ..Default::default() };
        assert!(walk_v2(GameRef::new(1), &game, &mut trace).is_err());
        assert_eq!(trace.positions.len(), 3);
    }
}

#[test]
fn reused_variation_storage_recovers_after_error_and_stop() {
    use cbvault_chess::v2::WalkScratch;
    struct StopAtBranch(bool);
    impl MoveSink for StopAtBranch {
        fn play(&mut self, _: &Board, _: u16, _: bool) {}
        fn played(&mut self, _: &Board) {}
        fn branch(&mut self) {
            self.0 = true;
        }
        fn resume(&mut self) {}
        fn stopped(&self) -> bool {
            self.0
        }
    }
    let e4 = words(&mut Board::startpos(), "e2e4")[0];
    let d4 = words(&mut Board::startpos(), "d2d4")[0];
    let valid = [0xfffc, e4, 0xfffd, 0xffff, d4, 0xffff];
    let broken = [0xfffc, e4, 0xfffd];
    let plain = [0xfffc, d4, 0xffff];
    let frame = |ws: &[u16]| framed(1, &ws.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>());
    let raw = frame(&valid);
    let broken = frame(&broken);
    let plain = frame(&plain);
    let path = Path::new("scratch.2cbg");
    let game = GameMoves::parse(path, &raw).unwrap();
    let bad = GameMoves::parse(path, &broken).unwrap();
    let plain = GameMoves::parse(path, &plain).unwrap();
    let mut scratch = WalkScratch::default();
    for _ in 0..8 {
        assert!(scratch.walk(GameRef::new(1), &bad, &Start::Standard, &mut CollectMoves(Vec::new())).is_err());
        let mut stopped = StopAtBranch(false);
        scratch.walk(GameRef::new(1), &game, &Start::Standard, &mut stopped).unwrap();
        assert!(stopped.0);
        for g in [&game, &plain] {
            let mut actual = MovesBuf::default();
            let mut expected = MovesBuf::default();
            let stats = scratch.walk(GameRef::new(2), g, &Start::Standard, &mut actual).unwrap();
            let reference = decode_v2_into(GameRef::new(2), g, &mut expected).unwrap();
            assert_eq!(stats, reference);
            assert_eq!(actual.moves(), expected.moves());
            assert_eq!(actual.parents(), expected.parents());
            assert_eq!(actual.is_main(), expected.is_main());
        }
    }
}
