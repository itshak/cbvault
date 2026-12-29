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
    for rating in [2700u16, 2500, 2800] {
        classic.game(&classic::move_record(0, None, None, &bytes))[0x1f..0x21].copy_from_slice(&rating.to_be_bytes());
    }
    let cl = classic.write("portable-classic");
    let tw = TempDb::create("portable-v2");
    let mut modern = twocbh::Builder::new();
    let moves = modern.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
    let ann = modern.annotations(&twocbh::annotations(&[(0, vec![twocbh::text_annotation(false, 1, "note")])]));
    for rating in [2700i16, 2500, 2800] {
        modern.annotated_game(moves, ann)[0x60..0x62].copy_from_slice(&rating.to_le_bytes());
    }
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
        let mut bulk = Vec::new();
        cbvault::pgn::export_span(&primary, &mut bulk, 1, 32, 0, 1, 3).unwrap();
        std::fs::write(out.join(name).with_extension("bulk.pgn"), bulk).unwrap();
        let db = Database::open(&primary).unwrap();
        let pgn = db.game_pgn_with(1, &mut GameBuf::new(), true).unwrap();
        std::fs::write(out.join(name).with_extension("pgn"), pgn).unwrap();
        let query = chessdb::query::Query::new(chessdb::query::Expr::atom(chessdb::query::RecordAtom::Metadata(
            chessdb::query::MetadataAtom::Rating {
                side: chessdb::metadata::PlayerSide::White,
                kind: chessdb::metadata::RatingKind::ELO,
                min: Some(2600),
                max: None,
            },
        )));
        let session = cbvault::query::NativeQuerySession::new(&db).unwrap();
        let opening = session
            .opening_statistics(
                &chessdb::query::Query::new(chessdb::query::Expr::True),
                &chessdb::query::ExactPosition::from_board(&Board::startpos()),
                chessdb::query::Cancellation::default(),
            )
            .unwrap();
        let rows:Vec<_>=opening.continuations.iter().map(|(word,s)|serde_json::json!({"move":word,"count":s.count.to_string(),"whiteWins":s.white_wins.to_string(),"blackWins":s.black_wins.to_string(),"draws":s.draws.to_string(),"bothLost":s.both_lost.to_string(),"unfinished":s.unfinished.to_string(),"unscored":s.unscored.to_string(),"ratingSum":s.rating_sum.map(|n|n.to_string()),"ratingCount":s.rating_count.map(|n|n.to_string())})).collect();
        std::fs::write(
            out.join(name).with_extension("opening"),
            serde_json::to_string(&serde_json::json!({"total":opening.total.to_string(),"rows":rows})).unwrap(),
        )
        .unwrap();
        let count = session.count(&query, chessdb::query::Cancellation::default()).unwrap();
        std::fs::write(out.join(name).with_extension("count"), count.to_string()).unwrap();
        let logical = db.playable_record(chessdb::GameId(1), &chessdb::record::Cancel::default()).unwrap();
        std::fs::write(out.join(name).with_extension("json"), serde_json::to_string(&logical).unwrap()).unwrap();
        std::fs::write(
            out.join(name).with_extension("board96"),
            logical.record.game.start.board().unwrap().to_board96().unwrap(),
        )
        .unwrap();
        let mut buf = GameBuf::new();
        let g = db.game_with(1, &mut buf, false).unwrap();
        std::fs::write(
            out.join(name).with_extension("moves"),
            g.moves.iter().flat_map(|m| m.to_le_bytes()).collect::<Vec<_>>(),
        )
        .unwrap();
    }
}
