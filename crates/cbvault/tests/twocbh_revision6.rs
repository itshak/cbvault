//! The same 2CBH set read as revision 5 (192-byte `.2cbh` records) and as
//! revision 6 (208-byte records, Mega Database 2027) gives the same games,
//! counts, verification and PGN. Each of these paths reads the header file in
//! batches, and with the mapped reader a batch borrows the mapping directly,
//! so a 192-byte stride over a 208-byte file would misread every record after
//! the first. Unmapped, the reader copies revision-6 records in spans, so
//! the test runs both ways.

use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault_fixtures::TempDb;
use cbvault_fixtures::twocbh::{self, set_entities, words};
use gigachess::Board;

/// Rewrites the set's `.2cbh` as revision 6: each record keeps its 192 bytes
/// and gains 16, and the file header states 208 at `0x0a` and 6 at `0x0d`.
fn to_revision_6(db: &TempDb) {
    let path = db.path(".2cbh");
    let old = std::fs::read(&path).unwrap();
    let mut new = Vec::new();
    for (i, rec) in old.as_chunks::<192>().0.iter().enumerate() {
        let mut rec = rec.to_vec();
        if i == 0 {
            rec[0x0a..0x0c].copy_from_slice(&208u16.to_le_bytes());
            rec[0x0d] = 6;
        }
        new.extend(rec);
        new.extend((-1i64).to_le_bytes());
        new.extend(88u64.to_le_bytes());
    }
    std::fs::write(&path, new).unwrap();
}

fn fixture(name: &str) -> TempDb {
    let temp = TempDb::create(name);
    let mut b = twocbh::Builder::new();
    let event = b.tournament("Man vs Machine", "Philadelphia", 19960210);
    let kasparov = b.player("Kasparov", "Garry");
    let deep_blue = b.player("Deep Blue", "");
    for (white, black, line) in [
        (deep_blue, kasparov, "e2e4 c7c5 c2c3"),
        (kasparov, deep_blue, "g1f3 d7d5 g2g3"),
        (deep_blue, kasparov, "e2e4 c7c6 d2d4 d7d5"),
    ] {
        let offset = b.moves(1, &words(&mut Board::startpos(), line));
        set_entities(b.game(offset), white, black, event);
    }
    b.write_to(&temp);
    temp
}

/// Everything the batch readers produce, for one set.
#[derive(Debug, PartialEq)]
struct Reading {
    listed: Vec<String>,
    count: u64,
    games: Vec<(Vec<u16>, String)>,
    verified: u64,
    pgn: Vec<u8>,
}

fn read_all(db: &TempDb, mode: ReadMode) -> Reading {
    let base = db.path(".2cbh");
    let database = Database::open(&base).unwrap();
    assert_eq!(database.read_mode(), mode);
    let listed = database.headers().map(|h| format!("{:?}", h.unwrap())).collect();
    let count = database.game_count().unwrap();
    let mut buf = GameBuf::new();
    let games = (1..=3)
        .map(|id| {
            let game = database.game(id, &mut buf).unwrap();
            (game.moves.to_vec(), game.white.to_owned())
        })
        .collect();
    let (verified, failures) = cbvault::replay::verify_parallel(&base, 1, 0, 16).unwrap();
    assert!(failures.is_empty(), "{failures:?}");
    let mut pgn = Vec::new();
    let exported = cbvault::pgn::parallel::export_parallel(&base, &mut pgn, 1, 0, 16).unwrap();
    assert_eq!(exported.failures, 0);
    Reading { listed, count, games, verified: verified.games, pgn }
}

#[test]
#[allow(unsafe_code)] // One `set_var` between the mapped and the positioned phase.
fn revision_6_reads_like_revision_5() {
    let db = fixture("rev6-bridge");
    let before = read_all(&db, ReadMode::MappedPreferred);
    assert_eq!((before.count, before.verified), (3, 3));
    to_revision_6(&db);
    assert_eq!(read_all(&db, ReadMode::MappedPreferred), before, "mapped");
    // SAFETY: this test binary runs this single test; no other thread reads
    // the variable, which is set once and never removed.
    unsafe { std::env::set_var("CBVAULT_NO_MMAP", "1") };
    assert_eq!(read_all(&db, ReadMode::Positioned), before, "positioned");
}
