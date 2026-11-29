//! The shared upstream Board96 interchange contract, not a CBVault ABI.
use cbvault_chess::start::{Start, start_board};
use gigachess::{BOARD96_SIZE, BOARD96_VERSION, Board, san::san_to_move};

fn roundtrip(board: &Board) {
    assert_eq!(std::mem::size_of::<Board>(), 96);
    assert_eq!(std::mem::align_of::<Board>(), 32);
    assert_eq!(BOARD96_SIZE, 96);
    assert_eq!(BOARD96_VERSION, 1);
    let bytes = board.to_board96().unwrap();
    let mut caller = [0u8; BOARD96_SIZE];
    board.encode_board96_into(&mut caller).unwrap();
    assert_eq!(caller, bytes);
    let restored = Board::from_board96(&caller).unwrap();
    assert_eq!(restored.to_fen(), board.to_fen());
    assert_eq!(restored.zobrist(), board.zobrist());
    assert_eq!(restored.in_check(), board.in_check());
    assert_eq!(restored.to_board96().unwrap(), bytes);
    assert!(Board::from_board96(&bytes[..95]).is_err());
}

#[test]
fn cbvault_starts_use_shared_board96() {
    let mut board = start_board(&Start::Standard).unwrap();
    roundtrip(&board);
    for san in ["e4", "e5", "Nf3", "Nc6", "Bc4", "Nf6", "O-O"] {
        let mv = san_to_move(&board, san).unwrap();
        board.play(mv).unwrap();
        roundtrip(&board);
    }
    for n in 0..960 {
        roundtrip(&start_board(&Start::Chess960(n)).unwrap());
    }
}
