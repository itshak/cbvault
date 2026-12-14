//! Interactive prepared vs ordinary opening explorer qualification harness (Workstream C6 Phase D).
#![allow(missing_docs)]

use cbvault::bridge::{Database, ReadMode};
use chessdb::{
    query::{ExactPosition, Expr, MetadataAtom, PageRequest, PlayerSide, Query, RatingKind, RecordAtom, Sort},
    read::{
        Database as ReadDatabase, OpeningCount, OpeningPreparationLimits, OpeningRows, OpeningStatistics,
        PreparedOpening, PreparedOpeningExplorer,
    },
    record::Cancel,
};
use gigachess::{Board, Move, Square};
use std::time::Instant;

fn play_alg(board: &mut Board, from: &str, to: &str) {
    let mv = Move::new(Square::from_alg(from).unwrap(), Square::from_alg(to).unwrap(), None);
    board.play(mv).unwrap();
}

fn interactive_ordinary(db: &Database, selection: &Query, target: &ExactPosition) -> (u64, usize) {
    let cancel = Cancel::default();
    let count = ReadDatabase::read(db, &cancel, |s| OpeningCount::opening_count(s, selection, target)).unwrap();
    let stats =
        ReadDatabase::read(db, &cancel, |s| OpeningStatistics::opening_statistics(s, selection, target)).unwrap();
    assert_eq!(stats.total, count);

    let mut total_rows = 0usize;
    let q_elo = selection.clone().with_sort(Sort::WhiteEloDescending);
    let p1 = ReadDatabase::read(db, &cancel, |s| {
        OpeningRows::opening_rows(s, &q_elo, target, &PageRequest::new(25).unwrap())
    })
    .unwrap();
    total_rows += p1.rows.len();
    if let Some(cur) = p1.page.next {
        let p2 = ReadDatabase::read(db, &cancel, |s| {
            OpeningRows::opening_rows(s, &q_elo, target, &PageRequest::new(25).unwrap().after(cur.clone()))
        })
        .unwrap();
        total_rows += p2.rows.len();
        let p2_wide = ReadDatabase::read(db, &cancel, |s| {
            OpeningRows::opening_rows(s, &q_elo, target, &PageRequest::new(50).unwrap().after(cur))
        })
        .unwrap();
        total_rows += p2_wide.rows.len();
    }
    for sort in [Sort::DateDescending, Sort::DateAscending, Sort::Id] {
        let q_s = selection.clone().with_sort(sort);
        let p = ReadDatabase::read(db, &cancel, |s| {
            OpeningRows::opening_rows(s, &q_s, target, &PageRequest::new(25).unwrap())
        })
        .unwrap();
        total_rows += p.rows.len();
    }
    (count, total_rows)
}

fn interactive_prepared(db: &Database, selection: &Query, target: &ExactPosition) -> (u64, usize, usize, f64, f64) {
    let cancel = Cancel::default();
    let t_prep = Instant::now();
    let prepared = ReadDatabase::read(db, &cancel, |s| {
        PreparedOpeningExplorer::prepare_opening(s, selection, target, OpeningPreparationLimits::default())
    })
    .unwrap();
    let prep_ms = t_prep.elapsed().as_secs_f64() * 1000.0;
    let retained = prepared.retained_bytes();

    let count =
        ReadDatabase::read(db, &cancel, |s| PreparedOpeningExplorer::prepared_opening_count(s, &prepared)).unwrap();
    let stats = ReadDatabase::read(db, &cancel, |s| PreparedOpeningExplorer::prepared_opening_statistics(s, &prepared))
        .unwrap();
    assert_eq!(stats.total, count);

    let mut total_rows = 0usize;
    let q_elo = selection.clone().with_sort(Sort::WhiteEloDescending);
    let p1 = ReadDatabase::read(db, &cancel, |s| {
        PreparedOpeningExplorer::prepared_opening_rows(s, &prepared, &q_elo, target, &PageRequest::new(25).unwrap())
    })
    .unwrap();
    total_rows += p1.rows.len();
    if let Some(cur) = p1.page.next {
        let p2 = ReadDatabase::read(db, &cancel, |s| {
            PreparedOpeningExplorer::prepared_opening_rows(
                s,
                &prepared,
                &q_elo,
                target,
                &PageRequest::new(25).unwrap().after(cur.clone()),
            )
        })
        .unwrap();
        total_rows += p2.rows.len();
        let p2_wide = ReadDatabase::read(db, &cancel, |s| {
            PreparedOpeningExplorer::prepared_opening_rows(
                s,
                &prepared,
                &q_elo,
                target,
                &PageRequest::new(50).unwrap().after(cur),
            )
        })
        .unwrap();
        total_rows += p2_wide.rows.len();
    }
    for sort in [Sort::DateDescending, Sort::DateAscending, Sort::Id] {
        let q_s = selection.clone().with_sort(sort);
        let p = ReadDatabase::read(db, &cancel, |s| {
            PreparedOpeningExplorer::prepared_opening_rows(s, &prepared, &q_s, target, &PageRequest::new(25).unwrap())
        })
        .unwrap();
        total_rows += p.rows.len();
    }
    let t_drop = Instant::now();
    drop(prepared);
    let drop_ms = t_drop.elapsed().as_secs_f64() * 1000.0;
    (count, total_rows, retained, prep_ms, drop_ms)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: prepared_explorer_bench <db-path> [mapped|positioned]");
    let mode = match args.get(2).map(String::as_str).unwrap_or("mapped") {
        "positioned" => ReadMode::Positioned,
        _ => ReadMode::MappedPreferred,
    };
    let db = Database::open_with_mode(path, mode).unwrap();

    let root = ExactPosition::from_board(&Board::startpos());
    let mut open_board = Board::startpos();
    for (f, t) in [("e2", "e4"), ("c7", "c5"), ("g1", "f3"), ("d7", "d6")] {
        play_alg(&mut open_board, f, t);
    }
    let sicilian = ExactPosition::from_board(&open_board);

    let all_q = Query::new(Expr::True);
    let rated_q = Query::new(Expr::atom(RecordAtom::Metadata(MetadataAtom::Rating {
        side: PlayerSide::White,
        kind: RatingKind::ELO,
        min: Some(2400),
        max: None,
    })));

    let scenarios = [
        ("dense_root", &all_q, &root),
        ("sparse_opening", &all_q, &sicilian),
        ("sparse_rated_opening", &rated_q, &sicilian),
    ];

    print!("{{\"records\":{},\"scenarios\":[", db.records());
    for (idx, (name, query, target)) in scenarios.iter().enumerate() {
        if idx > 0 {
            print!(",");
        }
        let cancel = Cancel::default();
        let t_one = Instant::now();
        let one_stats =
            ReadDatabase::read(&db, &cancel, |s| OpeningStatistics::opening_statistics(s, query, target)).unwrap();
        let one_page = ReadDatabase::read(&db, &cancel, |s| {
            OpeningRows::opening_rows(
                s,
                &(*query).clone().with_sort(Sort::WhiteEloDescending),
                target,
                &PageRequest::new(25).unwrap(),
            )
        })
        .unwrap();
        let single_ord_ms = t_one.elapsed().as_secs_f64() * 1000.0;

        let t_ord = Instant::now();
        let (ord_count, ord_rows) = interactive_ordinary(&db, query, target);
        let ord_ms = t_ord.elapsed().as_secs_f64() * 1000.0;

        let t_prep_total = Instant::now();
        let (prep_count, prep_rows, retained_bytes, prep_only_ms, drop_ms) = interactive_prepared(&db, query, target);
        let prep_total_ms = t_prep_total.elapsed().as_secs_f64() * 1000.0;

        assert_eq!(ord_count, prep_count);
        assert_eq!(ord_count, one_stats.total);
        assert_eq!(ord_rows, prep_rows);
        let _ = one_page;

        let followup_ms = (prep_total_ms - prep_only_ms - drop_ms).max(0.0);
        let speedup = ord_ms / prep_total_ms.max(1e-6);
        print!(
            "{{\"name\":\"{name}\",\"matches\":{ord_count},\"single_ordinary_ms\":{single_ord_ms:.3},\"interactive_ordinary_ms\":{ord_ms:.3},\"interactive_prepared_total_ms\":{prep_total_ms:.3},\"prepare_ms\":{prep_only_ms:.3},\"followup_queries_ms\":{followup_ms:.3},\"dispose_ms\":{drop_ms:.3},\"retained_bytes\":{retained_bytes},\"speedup\":{speedup:.3}}}"
        );
    }
    println!("]}}");
}
