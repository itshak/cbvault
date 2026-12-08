// Compare every packed word against the existing canonical validator on
// independently generated and adversarial legal starting positions.
use gigachess::{Board, Move, Variant, fen::parse_fen_with_variant};

fn check(board: &Board) {
    let mut canonical = [false; 65536];
    for m in board.legal_moves() {
        canonical[usize::from(m.word())] = true;
    }
    for word in 0..=u16::MAX {
        let mv = Move::from_word(word);
        let mut candidate = *board;
        let actual = candidate.play(mv).is_ok();
        let expected = if mv == Move::NULL {
            let mut reference = *board;
            reference.play(mv).is_ok()
        } else {
            canonical[usize::from(word)]
        };
        assert_eq!(actual, expected, "packed word {word:04x}");
    }
}

#[test]
fn checked_application_matches_canonical_move_words() {
    check(&Board::startpos());
    for (s, v) in [
        ("4k3/1p6/8/3P4/3b4/8/2N5/4K3 w - - 0 19", Variant::Standard),
        ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", Variant::Standard),
        ("4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1", Variant::Standard),
        ("4k3/P7/8/8/8/8/8/4K3 w - - 0 1", Variant::Standard),
        ("4k3/8/8/8/8/8/7p/4K3 b - - 0 1", Variant::Standard),
        ("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1", Variant::Standard),
        (
            "rkrbbqnn/pppppppp/8/8/8/8/PPPPPPPP/RKRBBQNN w ACac - 0 1",
            Variant::Chess960,
        ),
        ("4k3/8/8/8/8/8/4r3/4K3 w - - 0 1", Variant::Standard),
        ("k3r3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", Variant::Standard),
    ] {
        check(&parse_fen_with_variant(s, v).unwrap());
    }
    let mut seed = 0x4e31_47a1_2759_a899u64;
    let mut checked = 0;
    for _ in 0..16 {
        let mut b = Board::startpos();
        for ply in 0..128 {
            if ply % 4 == 0 {
                check(&b);
                checked += 1;
            }
            let moves = b.legal_moves();
            if moves.is_empty() {
                break;
            }
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            b.play(moves[(seed >> 32) as usize % moves.len()]).unwrap();
        }
    }
    assert!(checked > 400);
}

// The heavier qualification enumerates every Chess960 back rank and
// every sparse castling geometry for both colors. Keep it separate from
// ordinary debug test execution; CI runs it explicitly in release mode.
fn rank(cells: &[u8; 8]) -> String {
    let mut out = String::new();
    let mut empty = 0u8;
    for &piece in cells {
        if piece == b' ' {
            empty += 1;
        } else {
            if empty != 0 {
                out.push(char::from(b'0' + empty));
                empty = 0;
            }
            out.push(char::from(piece));
        }
    }
    if empty != 0 {
        out.push(char::from(b'0' + empty));
    }
    out
}

#[test]
#[ignore = "exhaustive release-mode Chess960 qualification"]
fn all_chess960_back_ranks_and_castling_geometries() {
    let mut positions = 0;
    for light in [0, 2, 4, 6] {
        for dark in [1, 3, 5, 7] {
            for queen in 0..8 {
                if queen == light || queen == dark {
                    continue;
                }
                for n1 in 0..8 {
                    if [light, dark, queen].contains(&n1) {
                        continue;
                    }
                    for n2 in n1 + 1..8 {
                        if [light, dark, queen].contains(&n2) {
                            continue;
                        }
                        let mut white = [b' '; 8];
                        white[light] = b'B';
                        white[dark] = b'B';
                        white[queen] = b'Q';
                        white[n1] = b'N';
                        white[n2] = b'N';
                        let rest: Vec<_> = (0..8).filter(|&i| white[i] == b' ').collect();
                        let [left, king, right] = rest[..] else {
                            panic!("three open files");
                        };
                        white[left] = b'R';
                        white[king] = b'K';
                        white[right] = b'R';
                        let black = white.map(|p| p.to_ascii_lowercase());
                        let rights: String = [
                            b'A' + left as u8,
                            b'A' + right as u8,
                            b'a' + left as u8,
                            b'a' + right as u8,
                        ]
                        .into_iter()
                        .map(char::from)
                        .collect();
                        for turn in ['w', 'b'] {
                            let fen = format!(
                                "{}/pppppppp/8/8/8/8/PPPPPPPP/{} {turn} {rights} - 0 1",
                                rank(&black),
                                rank(&white)
                            );
                            let board = parse_fen_with_variant(&fen, Variant::Chess960).unwrap();
                            check(&board);
                            check(&Board::from_board96(&board.to_board96().unwrap()).unwrap());
                            positions += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(positions, 1920);
    let mut geometries = 0;
    for left in 0..6 {
        for king in left + 1..7 {
            for right in king + 1..8 {
                let mut active = [b' '; 8];
                active[left] = b'R';
                active[king] = b'K';
                active[right] = b'R';
                let mut passive = [b' '; 8];
                passive[king] = b'k';
                let rights = format!(
                    "{}{}",
                    char::from(b'A' + left as u8),
                    char::from(b'A' + right as u8)
                );
                let white_fen = format!(
                    "{}/8/8/8/8/8/8/{} w {rights} - 0 1",
                    rank(&passive),
                    rank(&active)
                );
                let black_fen = format!(
                    "{}/8/8/8/8/8/8/{} b {} - 0 1",
                    rank(&active.map(|p| p.to_ascii_lowercase())),
                    rank(&passive.map(|p| p.to_ascii_uppercase())),
                    rights.to_ascii_lowercase()
                );
                for fen in [white_fen, black_fen] {
                    let board = parse_fen_with_variant(&fen, Variant::Chess960).unwrap();
                    check(&board);
                    for mv in board.legal_moves() {
                        let mut next = board;
                        next.play(mv).unwrap();
                        check(&next);
                    }
                    geometries += 1;
                }
            }
        }
    }
    assert_eq!(geometries, 112);
}
