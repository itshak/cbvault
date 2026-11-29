//! Full offsets and identical failure semantics for classic annotation reads.
use cbvault::bridge::{Database, GameRef, GameSink, ReadMode, convert_parallel, for_each_game};
use cbvault_fixtures::classic::{self, Builder, Tok};
use gigachess::Board;

#[derive(Default)]
struct Collector {
    games: Vec<(u32, u32)>,
    errors: Vec<u32>,
}
impl GameSink for Collector {
    fn wants_annotations(&self) -> bool {
        true
    }
    fn game(&mut self, g: GameRef<'_>) {
        self.games.push((g.id, g.annotations.map_or(0, |a| a.count())));
    }
    fn failed(&mut self, id: u32, _: &cbvault::bridge::Error) {
        self.errors.push(id);
    }
}
#[test]
fn classic_requested_annotations_fail_consistently() {
    let mut b = Builder::new();
    let stream = classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false);
    let moves = classic::move_record(0, None, None, &stream);
    b.game(&moves);
    b.annotations(&classic::annotation_record(1, &[(0, 2, &[0, 42, b'x'])]));
    let h = b.game(&moves);
    h[5..9].copy_from_slice(&u32::MAX.to_be_bytes());
    b.game(&moves);
    let fixture = b.write("classic-annotation-errors");
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        let mut serial = Collector::default();
        let stats = for_each_game(&db, &mut serial).unwrap();
        assert_eq!(serial.games, [(1, 1), (3, 0)]);
        assert_eq!(serial.errors, [2]);
        assert_eq!(stats.failures, 1);
        let mut parallel = Collector::default();
        assert_eq!(convert_parallel(&db, &mut parallel, 2, 1).unwrap(), stats);
        assert_eq!(parallel.games, serial.games);
        assert_eq!(parallel.errors, serial.errors);
    }
}

// Linux regular files support sparse holes. The fixture writes only a small
// record at 4 GiB, never a dense 4 GiB allocation.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn annotation_at_exactly_four_gib_is_not_absent() {
    use cbvault::bridge::GameBuf;
    use std::io::{Seek, SeekFrom, Write};
    let mut b = Builder::new();
    let stream = classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false);
    b.game(&classic::move_record(0, None, None, &stream));
    let fixture = b.write("classic-wide-zero");
    let at = 1u64 << 32;
    let ann = classic::annotation_record(1, &[(0, 2, &[0, 42, b'x'])]);
    {
        let mut f = std::fs::OpenOptions::new().write(true).open(fixture.path(".cba")).unwrap();
        f.seek(SeekFrom::Start(at)).unwrap();
        f.write_all(&ann).unwrap();
    }
    let mut cbj = vec![0; 32 + 120];
    cbj[..4].copy_from_slice(&6u32.to_le_bytes());
    cbj[4..8].copy_from_slice(&120u32.to_le_bytes());
    cbj[8..12].copy_from_slice(&1u32.to_le_bytes());
    cbj[32..40].fill(255);
    cbj[32 + 0x0c..32 + 0x14].copy_from_slice(&at.to_be_bytes());
    cbj[32 + 0x1e..32 + 0x26].copy_from_slice(&26u64.to_be_bytes());
    fixture.write(".cbj", &cbj);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        let h = db.header_ref(1).unwrap();
        assert_eq!(h.annotations_offset(), 0);
        assert_eq!(db.annotation_offset(&h).unwrap(), at);
        let mut buf = GameBuf::new();
        assert_eq!(db.game_with(1, &mut buf, true).unwrap().annotations.unwrap().count(), 1);
        assert!(db.game_pgn_with(1, &mut buf, true).unwrap().contains("{x}"));
        let mut scratch = Vec::new();
        assert_eq!(db.classic_annotations_recoverable(1, &mut scratch).unwrap().0.unwrap().count(), 1);
        let mut serial = Collector::default();
        let s = for_each_game(&db, &mut serial).unwrap();
        let mut parallel = Collector::default();
        assert_eq!(convert_parallel(&db, &mut parallel, 2, 1).unwrap(), s);
        assert_eq!(serial.games, [(1, 1)]);
        assert_eq!(serial.games, parallel.games);
    }
    let mut pgn = Vec::new();
    assert_eq!(cbvault::pgn::export_span(&fixture.path(".cbh"), &mut pgn, 2, 1, 8, 1, 1).unwrap().failures, 0);
    assert!(String::from_utf8(pgn).unwrap().contains("{x}"));
    assert_eq!(cbvault::replay::verify_parallel(&fixture.path(".cbh"), 2, 1, 8).unwrap().0.annotated, 1);
}
