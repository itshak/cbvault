// Independent consumer: compiled outside the CBVault workspace.
use cbvault::{
    bridge::{Database, GameRef, GameSink, ReadMode, generation_of},
    query::NativeQuerySession,
    stem_of,
};
use cbvault_chess::decode::MoveSink;
use cbvault_format::{Error, archive::Archive};
use chessdb::{GameId, query as q, record::Cancel};
use gigachess::Board;
use std::path::{Path, PathBuf};

struct ConsumerSink(Vec<u32>);
impl GameSink for ConsumerSink {
    fn game(&mut self, game: GameRef<'_>) {
        self.0.push(game.id);
    }
}
struct MoveConsumer;
impl MoveSink for MoveConsumer {
    fn play(&mut self, _: &Board, _: u16, _: bool) {}
    fn played(&mut self, _: &Board) {}
    fn branch(&mut self) {}
    fn resume(&mut self) {}
}

#[allow(dead_code)]
fn archive(path: &Path) -> cbvault_format::archive::Result<Archive> {
    Archive::open(path)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from("fixture.cbh");
    assert_eq!(stem_of(&path), PathBuf::from("fixture"));
    // An owned, non-Copy input is intentionally part of this compile contract.
    let _ = generation_of(path);
    let _: Option<Error> = None;
    let _ = MoveConsumer;
    for arg in std::env::args().skip(1) {
        let db = Database::open_with_mode(&arg, ReadMode::Positioned)?;
        let session = NativeQuerySession::new(&db)?;
        let query = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
            side: q::PlayerSide::White,
            kind: q::RatingKind::ELO,
            min: Some(2200),
            max: None,
        })));
        let expected: Vec<_> = (0..256u64).filter(|i| i % 103 != 0 && i % 801 >= 100).map(|i| GameId(i + 1)).collect();
        let cancel = q::Cancellation::default();
        let (ids, _) = session.search_ids(&query, cancel)?;
        assert_eq!(ids, expected);
        let page = session.page(&query, &q::PageRequest::new(3)?.with_total(), cancel)?;
        assert_eq!(page.exact_total, Some(expected.len() as u64));
        assert_eq!(page.ids, expected[..3]);
        let _ = db.playable_record(expected[0], &Cancel::default())?;
        let window = || q::Window::new(1, 40, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline);
        let position = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(cbvault::query::parse_fragment(
                "Ke1 Pe2",
            )?))),
            window()?,
        )?)));
        assert_eq!(session.count(&position, cancel)?, 253);
        let side = q::SideMaterial { pawns: Some(q::Count::exactly(8)), ..Default::default() };
        let material = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(q::PositionSearch::new(
            q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
                white: side.clone(),
                black: side,
                ..Default::default()
            })),
            window()?,
        )?)));
        assert_eq!(session.count(&material, cancel)?, 253);
        let annotation = q::Query::new(q::Expr::atom(q::RecordAtom::Annotation(q::annotation::Predicate::new(
            q::annotation::Scope::Any,
            q::annotation::Criterion::Any,
        ))));
        // The public generator has no annotation payloads.
        assert_eq!(session.count(&annotation, cancel)?, 0);
        let board = Board::startpos();
        let target = q::ExactPosition::from_board(&board);
        let all = q::Query::new(q::Expr::True);
        assert_eq!(session.opening_count(&all, &target, cancel)?, 253);
        let mut sink = ConsumerSink(Vec::new());
        cbvault::bridge::for_each_game(&db, &mut sink)?;
        assert!(sink.0.windows(2).all(|p| p[0] < p[1]));
    }
    Ok(())
}
