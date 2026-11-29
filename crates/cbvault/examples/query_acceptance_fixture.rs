//! Deterministic non-commercial header and move workloads shared by all baselines.
#![allow(missing_docs)]
use cbvault_fixtures::{
    TempDb,
    classic::{self, Builder, Tok},
    twocbh,
};
use gigachess::Board;

fn main() {
    let mut args = std::env::args().skip(1);
    let kind = args.next().expect("classic or native");
    let n: u32 = args.next().expect("size").parse().unwrap();
    let names = (n / 10).clamp(100, 100_000);
    let player = |id: u32| format!("Player{:06}", id);
    let fields = |i: u32| (i % names, (i * 17 + 9) % names, i % 20, 2100 + i % 801, 2100 + (i * 7) % 801);
    let temp = if kind == "classic" {
        let mut b = Builder::new();
        let players: Vec<_> = (0..names).map(|id| b.player(&player(id), "First")).collect();
        let events: Vec<_> = (0..20).map(|id| b.tournament(&format!("Event{id:02}"), "City")).collect();
        let quiet = classic::move_record(
            0,
            None,
            None,
            &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false),
        );
        let mate = classic::move_record(
            0,
            None,
            None,
            &classic::encode(
                &Board::startpos(),
                &[Tok::Mv("f2f3"), Tok::Mv("e7e5"), Tok::Mv("g2g4"), Tok::Mv("d8h4"), Tok::End],
                0,
                false,
            ),
        );
        for i in 0..n {
            let (w, bl, t, we, be) = fields(i);
            let h = b.game(if i % 101 == 0 { &mate } else { &quiet });
            h[0x09..0x0c].copy_from_slice(&players[w as usize].to_be_bytes()[1..]);
            h[0x0c..0x0f].copy_from_slice(&players[bl as usize].to_be_bytes()[1..]);
            h[0x0f..0x12].copy_from_slice(&events[t as usize].to_be_bytes()[1..]);
            h[0x1f..0x21].copy_from_slice(&(we as u16).to_be_bytes());
            h[0x21..0x23].copy_from_slice(&(be as u16).to_be_bytes());
            h[0x18..0x1b].copy_from_slice(&((2025u32 << 9) | (1 << 5) | 1).to_be_bytes()[1..]);
            h[0x23..0x25].copy_from_slice(&(((i % 500 + 1) * 128) as u16).to_be_bytes());
            h[0x2d] = 2;
            if i % 103 == 0 {
                h[0] |= 0x80;
            }
        }
        b.text(&[(0, b"Generated guiding text")]);
        b.write("query-acceptance")
    } else {
        assert_eq!(kind, "native");
        let mut b = twocbh::Builder::new();
        for id in 0..names {
            b.player(&player(id), "First");
        }
        for id in 0..20 {
            b.tournament(&format!("Event{id:02}"), "City", 0);
        }
        let quiet = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
        let mate = b.moves(1, &twocbh::words(&mut Board::startpos(), "f2f3 e7e5 g2g4 d8h4"));
        for i in 0..n {
            let (w, bl, t, we, be) = fields(i);
            let offset = if i % 101 == 0 { mate } else { quiet };
            let h = if i % 103 == 0 { b.deleted_game(offset) } else { b.game(offset) };
            twocbh::set_entities(h, i64::from(w), i64::from(bl), i64::from(t));
            twocbh::set_elos(h, we as i16, be as i16);
            h[0x30..0x38].copy_from_slice(&(-1i64).to_le_bytes());
            h[0x38..0x40].copy_from_slice(&(-1i64).to_le_bytes());
            h[0x80..0x82].copy_from_slice(&(((i % 500 + 1) * 128) as u16).to_le_bytes());
            h[0x8a..0x8c].copy_from_slice(&2i16.to_le_bytes());
            h[0xbc..0xc0].copy_from_slice(&((2025u32 << 9) | (1 << 5) | 1).to_le_bytes());
        }
        let temp = TempDb::create("query-acceptance");
        b.write_to(&temp);
        temp
    };
    let path = temp.base().with_extension(if kind == "native" { "2cbh" } else { "cbh" });
    temp.keep();
    println!("{}", path.display());
}
