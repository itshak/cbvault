//! Mainline-only consumers must retain identical keys and checks, without
//! skipping legality checks or branch delivery in either wire format.
use cbvault_chess::decode::{GameRef, MoveSink, walk};
use cbvault_chess::v2::walk_v2;
use cbvault_fixtures::{
    classic::{self, Tok},
    twocbh::{framed, words},
};
use gigachess::Board;
use std::path::Path;

#[derive(Default)]
struct Trace {
    main_only: bool,
    main: bool,
    moves: Vec<(u16, bool)>,
    keys: Vec<(u64, u64)>,
    full_keys: Vec<u64>,
    branches: usize,
    resumes: usize,
}
impl MoveSink for Trace {
    fn play(&mut self, _: &Board, mv: u16, main: bool) {
        self.main = main;
        self.moves.push((mv, main));
    }
    fn played(&mut self, b: &Board) {
        self.full_keys.push(b.zobrist_full());
        if self.main || !self.main_only {
            assert_eq!(b.zobrist(), b.zobrist_full());
        }
        if self.main {
            self.keys.push((b.zobrist(), b.checkers_bb()));
        }
    }
    fn branch(&mut self) {
        self.branches += 1;
    }
    fn resume(&mut self) {
        self.resumes += 1;
    }
    fn wants_zobrist(&self) -> bool {
        true
    }
    fn wants_checkers(&self) -> bool {
        true
    }
    fn wants_variation_caches(&self) -> bool {
        !self.main_only
    }
}
fn parity(a: &Trace, b: &Trace) {
    assert_eq!(a.moves, b.moves);
    assert_eq!(a.keys, b.keys);
    assert_eq!(a.full_keys, b.full_keys);
    assert_eq!((a.branches, a.resumes), (b.branches, b.resumes));
    assert!(a.moves.iter().any(|(_, main)| !*main));
}
#[test]
fn classic_nested_variation_caches_match() {
    let toks = [
        Tok::Mv("e2e4"),
        Tok::Mv("e7e5"),
        Tok::Var,
        Tok::Mv("g1f3"),
        Tok::Mv("b8c6"),
        Tok::End,
        Tok::Mv("f1c4"),
        Tok::Var,
        Tok::Mv("g8f6"),
        Tok::Mv("d2d3"),
        Tok::End,
        Tok::Mv("f8c5"),
        Tok::End,
    ];
    let board = Board::startpos();
    for mode in [0, 4, 5, 10] {
        let raw = classic::move_record(mode, None, None, &classic::encode(&board, &toks, mode, false));
        let game = cbvault_format::cbh::moves::GameMoves::parse(Path::new("cache.cbg"), &raw).unwrap();
        let mut a = Trace::default();
        let mut b = Trace { main_only: true, ..Default::default() };
        assert_eq!(walk(GameRef::new(1), &game, &mut a).unwrap(), walk(GameRef::new(1), &game, &mut b).unwrap());
        parity(&a, &b);
    }
}
#[test]
fn native_variation_caches_match_and_illegal_variation_still_fails() {
    let mut root = Board::startpos();
    let e4 = words(&mut root, "e2e4")[0];
    let mut main = root;
    let line = words(&mut main, "e7e5 g1f3");
    let mut alt = root;
    let branch = words(&mut alt, "c7c5 g1f3");
    for corrupt in [false, true] {
        let mut content = Vec::new();
        for w in [
            0xfffc,
            e4,
            line[0],
            0xfffd,
            line[1],
            0xffff,
            branch[0],
            if corrupt { branch[0] } else { branch[1] },
            0xffff,
        ] {
            content.extend(w.to_le_bytes());
        }
        let raw = framed(1, &content);
        let game = cbvault_format::twocbh::moves::GameMoves::parse(Path::new("cache.2cbg"), &raw).unwrap();
        let mut a = Trace::default();
        let mut b = Trace { main_only: true, ..Default::default() };
        let x = walk_v2(GameRef::new(1), &game, &mut a);
        let y = walk_v2(GameRef::new(1), &game, &mut b);
        if corrupt {
            assert_eq!(x.unwrap_err().to_string(), y.unwrap_err().to_string());
        } else {
            assert_eq!(x.unwrap(), y.unwrap());
        }
        parity(&a, &b);
    }
}
