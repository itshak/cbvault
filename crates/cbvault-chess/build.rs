//! Generate the compact modern decoder from the authoritative wire enumeration.
use std::{env, fmt::Write, path::PathBuf};

#[allow(dead_code, unused_imports, missing_docs)]
#[path = "src/movetable/mod.rs"]
mod movetable;
use movetable::{Captured, Color, MoveWord, Piece};

fn main() {
    println!("cargo:rerun-if-changed=src/movetable");
    println!("cargo:rerun-if-changed=build.rs");
    let role = |p| match p {
        Piece::King => 0u32,
        Piece::Queen => 1,
        Piece::Rook => 2,
        Piece::Bishop => 3,
        Piece::Knight => 4,
        Piece::Pawn => 5,
    };
    let mut entries = vec![0u32];
    for word in 1..=u16::MAX {
        let Some(MoveWord::Normal { color, piece, from, to, captured, promotion }) = movetable::decode(word) else {
            break;
        };
        let cap = match captured {
            Captured::Nothing => 0u32,
            Captured::Queen => 1,
            Captured::Rook => 2,
            Captured::Bishop => 3,
            Captured::Knight => 4,
            Captured::Pawn => 5,
            Captured::EnPassant => 6,
        };
        // GigaChess's documented moves2 format. A library test independently
        // checks every generated word using Move::new from the actual dependency.
        let promo = match promotion {
            None => 0u32,
            Some(Piece::Knight) => 1,
            Some(Piece::Bishop) => 2,
            Some(Piece::Rook) => 3,
            Some(Piece::Queen) => 4,
            _ => panic!("invalid promotion in wire enumeration"),
        };
        let moves2 = u32::from(from) | (u32::from(to) << 6) | (promo << 12);
        entries.push(moves2 | (u32::from(color == Color::Black) << 16) | (role(piece) << 17) | (cap << 20) | (1 << 23));
    }
    assert_eq!(entries.len(), 0xb129);
    let mut out = String::new();
    writeln!(out, "static COMPACT_MOVES: [u32; {}] = [", entries.len()).unwrap();
    for chunk in entries.chunks(8) {
        for entry in chunk {
            write!(out, "0x{entry:08x},").unwrap();
        }
        out.push('\n');
    }
    out.push_str("];\n");
    std::fs::write(PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR")).join("compact_moves.rs"), out)
        .unwrap();
}
