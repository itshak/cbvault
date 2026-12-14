//! Aggregate-only local annotation query audit; never emits game IDs or text.
#![allow(missing_docs)]
use cbvault::bridge::{Database, SearchContext};
use cbvault::query::{NativeQuerySession, TextMatch, contracts as q};
use q::annotation::{Criterion, Kind, Predicate, Scope};
use std::{collections::BTreeSet, time::Instant};

fn main() {
    let path = std::env::args_os().nth(1).expect("database");
    let db = Database::open(path).unwrap();
    let s = NativeQuerySession::new(&db).unwrap();
    let ctx = SearchContext::new(4).unwrap();
    let c = q::Cancellation::default();
    let a = |scope, criterion| q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)));
    let run = |label: &str, expr| {
        let query = q::Query::new(expr).with_eligibility(q::Eligibility::GamesAndAnalysis);
        let t = Instant::now();
        let (ids, diag) = s.search_range_u32(&query, &ctx, 1, db.records(), None, c).unwrap();
        assert_eq!(diag.matches, ids.len() as u64);
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
        println!("{label}: {} matches, {:.3} seconds", ids.len(), t.elapsed().as_secs_f64());
        ids.into_iter().collect::<BTreeSet<_>>()
    };
    for whole in [false, true] {
        let criterion = || {
            if whole {
                Criterion::WholeWord("dramatic".into())
            } else {
                Criterion::Text { value: "dramatic".into(), mode: TextMatch::Contains }
            }
        };
        let name = if whole { "whole" } else { "contains" };
        let any = run(&format!("{name}/any"), a(Scope::Any, criterion()));
        let record = run(&format!("{name}/record"), a(Scope::Record, criterion()));
        let main = run(&format!("{name}/mainline"), a(Scope::MainlineMove, criterion()));
        let variation = run(&format!("{name}/variation"), a(Scope::VariationMove, criterion()));
        let moves = main.union(&variation).copied().collect::<BTreeSet<_>>();
        let resolved = moves.union(&record).copied().collect::<BTreeSet<_>>();
        assert!(resolved.is_subset(&any));
        println!("{name}/move_union: {}; unresolved_only: {}", moves.len(), any.difference(&resolved).count());
    }
    let square = a(Scope::Any, Criterion::Kind(Kind::ColoredSquare));
    let arrow = a(Scope::Any, Criterion::Kind(Kind::ColoredArrow));
    let squares = run("squares", square.clone());
    let arrows = run("arrows", arrow.clone());
    let either = run("either", square.clone().or(arrow.clone()));
    let both = run("both", square.and(arrow));
    assert_eq!(either, squares.union(&arrows).copied().collect());
    assert_eq!(both, squares.intersection(&arrows).copied().collect());
    println!("colour membership algebra: PASS");
}
