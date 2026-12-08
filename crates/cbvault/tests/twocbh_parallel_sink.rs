//! True multiworker 2CBH conversion must have byte-for-byte-equivalent
//! game payloads, keys, native annotations and failure IDs in input order.
//! Synthetic fixture only; no licensed real data in GitHub.

use cbvault::bridge::{Database, GameRef, GameSink, convert_parallel, for_each_game};
use cbvault_fixtures::TempDb;
use cbvault_fixtures::twocbh::{Builder, annotations, corrupted_checksum_frame, text_annotation, words};
use gigachess::Board;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    id: u32,
    moves: Vec<u16>,
    keys: Vec<u64>,
    annotations: Option<Vec<u8>>,
}

#[derive(Default)]
struct Collector {
    games: Vec<Seen>,
    failed: Vec<u32>,
}

impl GameSink for Collector {
    fn wants_annotations(&self) -> bool {
        true
    }
    fn wants_keys(&self) -> bool {
        true
    }
    fn game(&mut self, game: GameRef<'_>) {
        assert_eq!(game.keys.len(), game.moves.len() + 1);
        let annotations = game.twocbh_annotations.as_ref().and_then(|a| {
            a.iter_items()
                .collect::<Result<Vec<_>, _>>()
                .expect("all requested annotations must parse without silent termination");
            (!a.is_empty()).then(|| a.content().to_vec())
        });
        self.games.push(Seen { id: game.id, moves: game.moves.to_vec(), keys: game.keys.to_vec(), annotations });
    }
    fn failed(&mut self, id: u32, _: &cbvault::bridge::Error) {
        self.failed.push(id);
    }
}

#[test]
fn multiworker_v2_conversion_matches_sequential_annotated_and_keyed_stream() {
    let temp = TempDb::create("v2_parallel_annotated_sink");
    let mut b = Builder::new();
    for id in 1..=12 {
        if id == 6 {
            let bad = corrupted_checksum_frame(1, &[1, 2, 3, 4]);
            let at = b.move_frame_raw(&bad);
            b.game(at);
            continue;
        }
        let mut board = Board::startpos();
        let line = if id % 2 == 0 { "e2e4 e7e5 g1f3" } else { "d2d4 d7d5 c2c4" };
        let at = b.moves(1, &words(&mut board, line));
        if id % 3 == 0 {
            // Include an unknown native annotation kind as an independent
            // failure, not merely an invalid move-record checksum.
            let item =
                if id == 9 { 0x77u16.to_le_bytes().to_vec() } else { text_annotation(false, 1, "Synthetic note") };
            let data = annotations(&[(0, vec![item])]);
            let ann_at = b.annotations(&data);
            b.annotated_game(at, ann_at);
        } else {
            b.game(at);
        }
    }
    b.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();

    let mut serial = Collector::default();
    let a = for_each_game(&db, &mut serial).unwrap();
    assert_eq!(a.games, 10);
    assert_eq!(a.failures, 2);
    assert_eq!(serial.failed, vec![6, 9]);
    assert_eq!(serial.games.iter().filter(|g| g.annotations.is_some()).count(), 2);

    for threads in [2, 4] {
        let mut parallel = Collector::default();
        let b = convert_parallel(&db, &mut parallel, threads, 2).unwrap();
        assert_eq!(b.records, a.records, "threads={threads}");
        assert_eq!(b.games, a.games, "threads={threads}");
        assert_eq!(b.failures, a.failures, "threads={threads}");
        assert_eq!(b.plies, a.plies, "threads={threads}");
        assert_eq!(b.keys, a.keys, "threads={threads}");
        assert_eq!(parallel.games, serial.games, "threads={threads}");
        assert_eq!(parallel.failed, serial.failed, "threads={threads}");
        assert!(b.complete);
    }
}

#[derive(Default)]
struct StopAfterFirst {
    seen: Vec<u32>,
}

impl GameSink for StopAfterFirst {
    fn game(&mut self, game: GameRef<'_>) {
        self.seen.push(game.id);
    }

    fn cancelled(&self) -> bool {
        !self.seen.is_empty()
    }
}

#[test]
fn multiworker_v2_cancel_is_an_ordered_prefix_not_an_entire_prefetched_wave() {
    let temp = TempDb::create("v2_parallel_cancel_prefix");
    let mut builder = Builder::new();
    for _ in 0..8 {
        let mut board = Board::startpos();
        let at = builder.moves(1, &words(&mut board, "e2e4 e7e5"));
        builder.game(at);
    }
    builder.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();

    for threads in [2, 4] {
        let mut sink = StopAfterFirst::default();
        let stats = convert_parallel(&db, &mut sink, threads, 2).unwrap();
        assert!(!stats.complete, "cancelled 2CBH conversion cannot be reported complete");
        assert_eq!(sink.seen, vec![1], "no additional game may be delivered after cancellation");
        assert_eq!(stats.games, 1);
        assert_eq!(stats.records, 1);
    }
}

#[test]
fn annotation_delivery_rejects_bad_frame_checksum_and_preserves_order() {
    let temp = TempDb::create("v2_bad_annotation_checksum");
    let mut b = Builder::new();
    let mut board = Board::startpos();
    let at = b.moves(1, &words(&mut board, "e2e4 e7e5"));
    let data = annotations(&[(0, vec![text_annotation(false, 1, "Unicode: Éric")])]);
    let good = b.annotations(&data);
    let bad = b.annotations(&data);
    b.annotated_game(at, good);
    b.annotated_game(at, bad);
    b.annotated_game(at, good);
    b.write_to(&temp);
    let path = temp.base().with_extension("2cba");
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[bad as usize + 16] ^= 1;
    std::fs::write(path, bytes).unwrap();
    let db = Database::open(temp.base()).unwrap();
    let mut serial = Collector::default();
    let expected = for_each_game(&db, &mut serial).unwrap();
    assert_eq!(serial.failed, vec![2]);
    let mut parallel = Collector::default();
    let got = convert_parallel(&db, &mut parallel, 4, 1).unwrap();
    assert_eq!(got.games, expected.games);
    assert_eq!(got.failures, expected.failures);
    assert_eq!(parallel.games, serial.games);
    assert_eq!(parallel.failed, serial.failed);
}

#[test]
fn sequential_header_windows_preserve_range_and_error_order() {
    use cbvault::bridge::{ReadMode, for_each_range};
    let temp = TempDb::create("v2_sequential_header_windows");
    let mut b = Builder::new();
    let at = b.moves(1, &words(&mut Board::startpos(), "e2e4 e7e5"));
    for id in 1..=1050 {
        if id == 512 || id == 1024 {
            b.game(i64::MAX);
        } else if id == 513 {
            b.deleted_game(at);
        } else {
            b.game(at);
        }
    }
    b.write_to(&temp);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let mut serial = Collector::default();
        let s = for_each_range(&db, 1, 1050, &mut serial).unwrap();
        assert_eq!(s.records, 1050);
        assert_eq!(s.games, 1047);
        assert_eq!(s.skipped, 1);
        assert_eq!(serial.failed, vec![512, 1024]);
        let mut parallel = Collector::default();
        let p = convert_parallel(&db, &mut parallel, 4, 127).unwrap();
        assert_eq!(p.games, s.games);
        assert_eq!(parallel.games, serial.games);
        assert_eq!(parallel.failed, serial.failed);
        let mut partial = Collector::default();
        let r = for_each_range(&db, 510, 515, &mut partial).unwrap();
        assert_eq!(r.records, 6);
        assert_eq!(partial.failed, vec![512]);
        assert_eq!(partial.games.iter().map(|g| g.id).collect::<Vec<_>>(), vec![510, 511, 514, 515]);
        let mut cancelled = StopAfterFirst::default();
        let r = for_each_range(&db, 511, 1050, &mut cancelled).unwrap();
        assert_eq!(r.records, 1);
        assert!(!r.complete);
        assert_eq!(cancelled.seen, vec![511]);
    }
}

#[test]
fn modern_parallel_ring_reuses_slots_and_recovers_from_consumer_panic() {
    let temp = TempDb::create("v2_parallel_ring");
    let mut builder = Builder::new();
    let at = builder.moves(1, &words(&mut Board::startpos(), "e2e4 e7e5"));
    let note = annotations(&[(0, vec![text_annotation(false, 1, "Reused annotation storage")])]);
    let ann = builder.annotations(&note);
    for _ in 0..127 {
        builder.annotated_game(at, ann);
    }
    builder.write_to(&temp);
    for mode in [cbvault::bridge::ReadMode::MappedPreferred, cbvault::bridge::ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        struct Slow {
            seen: u32,
            fail: bool,
        }
        impl GameSink for Slow {
            fn wants_keys(&self) -> bool {
                true
            }
            fn wants_annotations(&self) -> bool {
                true
            }
            fn game(&mut self, game: GameRef<'_>) {
                self.seen += 1;
                assert_eq!(game.id, self.seen);
                assert_eq!(game.keys.len(), game.moves.len() + 1);
                assert!(game.twocbh_annotations.as_ref().is_some_and(|a| !a.is_empty()));
                if self.seen.is_multiple_of(4) {
                    std::thread::sleep(std::time::Duration::from_micros(100));
                }
                if self.fail && self.seen == 17 {
                    panic!("test consumer failure");
                }
            }
        }
        let mut sink = Slow { seen: 0, fail: false };
        let result = convert_parallel(&db, &mut sink, 4, 2).unwrap();
        assert_eq!(result.games, 127);
        assert!(result.complete);
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut sink = Slow { seen: 0, fail: true };
            let _ = convert_parallel(&db, &mut sink, 4, 2);
        }));
        assert!(failure.is_err());
        let mut sink = Slow { seen: 0, fail: false };
        assert_eq!(convert_parallel(&db, &mut sink, 4, 2).unwrap().games, 127);
    }
}
