//! Regression for issue #27: trailing Windows-1252 characters in classic
//! namebases survive metadata, search, and PGN export.

use std::process::Command;

use cbvault::bridge::{Database, NameMatch, ReadMode};
use cbvault_fixtures::TempDb;
use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_format::cbh::Entity;
use gigachess::Board;

fn patch_tail(db: &TempDb, extension: &str, marker: &[u8], replacement: u8) {
    let path = db.path(extension);
    let mut bytes = std::fs::read(&path).unwrap();
    let pos = bytes.windows(marker.len()).position(|w| w == marker).unwrap();
    bytes[pos + marker.len() - 1] = replacement;
    std::fs::write(path, bytes).unwrap();
}

fn output(db: &TempDb, action: &str, args: &[&str], positioned: bool) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cbvault"));
    command.env_remove("CBVAULT_NO_MMAP").arg(action).arg(db.base()).args(args);
    if positioned {
        command.env("CBVAULT_NO_MMAP", "1");
    }
    let out = command.output().unwrap();
    assert!(out.status.success(), "{command:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn classic_single_byte_suffix_survives_meta_search_and_pgn() {
    let mut builder = Builder::new();
    let white = builder.player("StrauX", "RenX");
    let black = builder.player("AndrX", "");
    let event = builder.tournament("CafX", "MalmX");
    let annotator = builder.annotator("AnnotX");
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::End], 0, false),
    );
    for _ in 0..3 {
        let h = builder.game(&record);
        for (offset, id) in [(0x09, white), (0x0c, black), (0x0f, event), (0x12, annotator)] {
            h[offset..offset + 3].copy_from_slice(&id.to_be_bytes()[1..]);
        }
    }
    let db = builder.write("classic-name-tail");
    patch_tail(&db, ".cbp", b"StrauX", 0xdf);
    patch_tail(&db, ".cbp", b"RenX", 0xe9);
    patch_tail(&db, ".cbp", b"AndrX", 0xe9);
    patch_tail(&db, ".cbt", b"CafX", 0xe9);
    patch_tail(&db, ".cbt", b"MalmX", 0xf6);
    patch_tail(&db, ".cbc", b"AnnotX", 0xe9);
    // The source title uses the owned decode path for metadata and the
    // borrowed path for reverse lookup. It must agree with both.
    let source = db.path(".cbs");
    let mut bytes = std::fs::read(&source).unwrap();
    bytes[37..43].copy_from_slice(b"Sourc\xe9");
    std::fs::write(source, bytes).unwrap();
    let mut expected_pgn = None;
    for positioned in [false, true] {
        let mode = if positioned { ReadMode::Positioned } else { ReadMode::MappedPreferred };
        let reader = Database::open_with_mode(db.base(), mode).unwrap();
        for (entity, full, truncated, id) in [
            (Entity::Player, "Strauß", "Strau", white),
            (Entity::Player, "André", "Andr", black),
            (Entity::Tournament, "Café", "Caf", event),
            (Entity::Annotator, "Annoté", "Annot", annotator),
            (Entity::Source, "Sourcé", "Sourc", 0),
        ] {
            assert_eq!(reader.entity_source().find(entity, full, NameMatch::Exact).unwrap().ids(), &[i64::from(id)]);
            assert!(reader.entity_source().find(entity, truncated, NameMatch::Exact).unwrap().is_empty());
            assert_eq!(
                reader.entity_source().find(entity, truncated, NameMatch::Prefix).unwrap().ids(),
                &[i64::from(id)]
            );
        }
        let meta = output(&db, "meta", &["1", "--json"], positioned);
        for tag in [
            "\"white\":\"Strauß, René\"",
            "\"black\":\"André\"",
            "\"event\":\"Café\"",
            "\"site\":\"Malmö\"",
            "\"annotator\":\"Annoté\"",
            "\"source_title\":\"Sourcé\"",
        ] {
            assert!(meta.contains(tag), "{tag} missing: {meta}");
        }
        let found = output(&db, "search", &["--white", "Strauß", "--json"], positioned);
        assert!(found.starts_with("{\"matches\":3,"), "{found}");
        assert!(found.contains("\"white\":\"Strauß, René\""), "{found}");
        for workers in ["1", "3"] {
            let pgn = output(&db, "pgn", &["--threads", workers, "--batch-size", "1"], positioned);
            for tag in ["[White \"Strauß, René\"]", "[Black \"André\"]", "[Event \"Café\"]", "[Site \"Malmö\"]"] {
                assert_eq!(pgn.matches(tag).count(), 3, "{pgn}");
            }
            if let Some(expected) = &expected_pgn {
                assert_eq!(&pgn, expected);
            } else {
                expected_pgn = Some(pgn);
            }
        }
    }
}
