//! Emit small, generated public fixture sets and exact native PGN outputs for
//! the independent JavaScript/WASM consumer tests. No external data.
use cbvault::bridge::{Database, GameBuf};
use cbvault_fixtures::{TempDb, classic, twocbh};
use gigachess::Board;
fn main() {
    let path = std::env::args_os().nth(1).expect("output directory");
    let out = std::path::PathBuf::from(path);
    std::fs::create_dir_all(&out).unwrap();
    let mut classic = classic::Builder::new();
    let bytes = classic::encode(
        &Board::startpos(),
        &[classic::Tok::Mv("e2e4"), classic::Tok::End, classic::Tok::Mv("e7e5"), classic::Tok::End],
        0,
        false,
    );
    classic.game(&classic::move_record(0, None, None, &bytes));
    let cl = classic.write("portable-classic");
    let tw = TempDb::create("portable-v2");
    let mut modern = twocbh::Builder::new();
    let moves = modern.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let ann = modern.annotations(&twocbh::annotations(&[(0, vec![twocbh::text_annotation(false, 1, "note")])]));
    modern.annotated_game(moves, ann);
    modern.write_to(&tw);
    for (fixture, ext) in [(&cl, ".cbh"), (&tw, ".2cbh")] {
        let primary = fixture.path(ext);
        let name = primary.file_stem().unwrap();
        let directory = out.join(name);
        std::fs::create_dir(&directory).unwrap();
        for entry in std::fs::read_dir(fixture.dir()).unwrap() {
            let source = entry.unwrap().path();
            std::fs::copy(&source, directory.join(source.file_name().unwrap())).unwrap();
        }
        let db = Database::open(&primary).unwrap();
        let pgn = db.game_pgn_with(1, &mut GameBuf::new(), true).unwrap();
        std::fs::write(out.join(name).with_extension("pgn"), pgn).unwrap();
        let mut buf = GameBuf::new();
        let g = db.game_with(1, &mut buf, false).unwrap();
        std::fs::write(
            out.join(name).with_extension("moves"),
            g.moves.iter().flat_map(|m| m.to_le_bytes()).collect::<Vec<_>>(),
        )
        .unwrap();
    }
}
