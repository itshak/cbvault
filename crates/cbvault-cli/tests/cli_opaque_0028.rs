//! Regression for issue #26: a framed opaque game-level 0x0028 item does
//! not hide later readable annotations or change ChessBase-style PGN.

use std::process::Command;

use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault_fixtures::{TempDb, twocbh};
use cbvault_format::game::annotations::{Annotation, Kind};
use gigachess::Board;

fn fixture(name: &str, opaque: bool, malformed: bool) -> TempDb {
    let db = TempDb::create(name);
    let mut b = twocbh::Builder::new();
    let event = b.tournament("Generated Event", "Test City", 20260101);
    let white = b.player("Alpha", "A");
    let black = b.player("Beta", "B");
    let payload = [0x03, 0, 0xff, 0x7f];
    for _ in 0..4 {
        let mut game_items = Vec::new();
        if opaque {
            let mut item = 0x0028u16.to_le_bytes().to_vec();
            item.extend(if malformed { &payload[..2] } else { &payload });
            game_items.push(item);
        }
        if !malformed {
            game_items.push(twocbh::text_annotation(false, 1, "Followup at game level."));
        }
        let blocks = if malformed {
            vec![(-1, game_items)]
        } else {
            vec![(-1, game_items), (0, vec![twocbh::text_annotation(false, 1, "Followup at first move.")])]
        };
        let a = b.annotations(&twocbh::annotations(&blocks));
        let m = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4 e7e5"));
        twocbh::set_entities(b.annotated_game(m, a), white, black, event);
    }
    b.write_to(&db);
    db
}

fn command(db: &TempDb, action: &str, workers: &str, positioned: bool) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cbvault"));
    cmd.env_remove("CBVAULT_NO_MMAP").arg(action).arg(db.path(".2cbh")).args([
        "--threads",
        workers,
        "--batch-size",
        "1",
        "--json",
    ]);
    if positioned {
        cmd.env("CBVAULT_NO_MMAP", "1");
    }
    cmd.output().unwrap()
}

#[test]
fn opaque_0028_survives_reader_and_exports_identically_to_control() {
    let annotated = fixture("opaque-0028", true, false);
    let control = fixture("opaque-0028-control", false, false);
    let expected = command(&control, "pgn", "1", false);
    assert!(expected.status.success(), "{}", String::from_utf8_lossy(&expected.stderr));
    let pgn = String::from_utf8(expected.stdout.clone()).unwrap();
    assert_eq!(pgn.matches("Followup at game level.").count(), 4);
    assert_eq!(pgn.matches("Followup at first move.").count(), 4);
    assert!(!pgn.contains("[TimeControl"));

    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(annotated.path(".2cbh"), mode).unwrap();
        let mut buf = GameBuf::new();
        buf.set_wants(false, true);
        let game = db.game_with(1, &mut buf, true).unwrap();
        let raw = game.twocbh_annotations.unwrap();
        let items: Vec<_> = raw.iter_items().collect::<Result<_, _>>().unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].position, -1);
        assert_eq!(items[0].annotation.kind(), Kind::Other(0x28));
        assert_eq!(items[0].annotation, Annotation::Other { code: 0x28, data: &[0x03, 0, 0xff, 0x7f] });
        assert_eq!(items[1].position, -1);
        assert_eq!(items[2].position, 0);
        for workers in ["1", "3"] {
            let positioned = mode == ReadMode::Positioned;
            let out = command(&annotated, "pgn", workers, positioned);
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(out.stdout, expected.stdout);
            let verified = command(&annotated, "verify", workers, positioned);
            assert!(verified.status.success(), "{}", String::from_utf8_lossy(&verified.stdout));
        }
    }
}

#[test]
fn truncated_opaque_0028_fails_annotation_read_and_export_in_all_modes() {
    let malformed = fixture("opaque-0028-malformed", true, true);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(malformed.path(".2cbh"), mode).unwrap();
        let mut buf = GameBuf::new();
        assert!(db.game_with(1, &mut buf, true).is_err());
        assert!(db.game_pgn_with(1, &mut buf, true).is_err());
        for workers in ["1", "3"] {
            let out = command(&malformed, "pgn", workers, mode == ReadMode::Positioned);
            assert!(!out.status.success(), "truncated item must fail");
            assert!(out.stdout.is_empty(), "malformed games must not export as unannotated");
        }
    }
}
