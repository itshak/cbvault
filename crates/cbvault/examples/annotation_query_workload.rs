//! Native query membership and count benchmark, portable to P0's 84fa110.
#![allow(missing_docs)]
use cbvault::bridge::{Database, ReadMode};
use cbvault::query::{NativeQuerySession, contracts as q};
use q::annotation::{Criterion, Kind, Predicate, Scope};
use std::time::Instant;

fn annotation(scope: Scope, criterion: Criterion) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mode = match args[2].as_str() {
        "mapped" => ReadMode::MappedPreferred,
        "positioned" => ReadMode::Positioned,
        _ => panic!("mode"),
    };
    let db = Database::open_with_mode(&args[1], mode).unwrap();
    let s = NativeQuerySession::new(&db).unwrap();
    let c = q::Cancellation::default();
    let any = || annotation(Scope::Any, Criterion::Any);
    let kind = |k| annotation(Scope::Any, Criterion::Kind(k));
    let meta = || {
        q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Rating {
            side: q::PlayerSide::White,
            kind: q::RatingKind::ELO,
            min: Some(2200),
            max: None,
        }))
    };
    let exists = |b| {
        q::Expr::atom(q::RecordAtom::Exists(
            q::PositionSearch::new(
                b,
                q::Window::new(1, 40, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline).unwrap(),
            )
            .unwrap(),
        ))
    };
    let material = || {
        let side = q::SideMaterial {
            queens: Some(q::Count::exactly(0)),
            rooks: Some(q::Count::exactly(1)),
            bishops: Some(q::Count::exactly(0)),
            knights: Some(q::Count::exactly(0)),
            ..Default::default()
        };
        exists(q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
            white: side,
            black: side,
            ..Default::default()
        })))
    };
    let position = || {
        exists(q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
            cbvault::query::parse_fragment("Bh7").unwrap(),
        ))))
    };
    let expr = match args[3].as_str() {
        "metadata" => meta(),
        "material" => material(),
        "position" => position(),
        "any" => any(),
        "no_any" => any().negate(),
        "text" => kind(Kind::Text),
        "no_text" => kind(Kind::Text).negate(),
        "symbol" => annotation(Scope::Any, Criterion::Symbol(1)),
        "whole_word" => annotation(Scope::Any, Criterion::WholeWord("the".into())),
        "medal" => kind(Kind::Medal),
        "arrow" => kind(Kind::ColoredArrow),
        "record" => annotation(Scope::Record, Criterion::Any),
        "mainline" => annotation(Scope::MainlineMove, Criterion::Any),
        "variation" => annotation(Scope::VariationMove, Criterion::Any),
        "not_variation" => annotation(Scope::VariationMove, Criterion::Any).negate(),
        "mainline_text" => annotation(Scope::MainlineMove, Criterion::Kind(Kind::Text)),
        "annotation_metadata" => any().and(meta()),
        "annotation_material" => any().and(material()),
        "annotation_position" => any().and(position()),
        "annotation_or_material" => any().or(material()),
        _ => panic!("unknown case"),
    };
    let q = q::Query::new(expr);
    let start = Instant::now();
    let (ids, d) = s.search_ids(&q, c).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let count = s.count(&q, c).unwrap();
    let count_seconds = start.elapsed().as_secs_f64();
    assert_eq!(count, ids.len() as u64);
    assert!(ids.windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(count, d.matches);
    println!(
        "{seconds:.9}\t{count_seconds:.9}\t{count}\t{}\t{}\t{}\t{}",
        d.eligible_headers, d.replayed_records, d.header_accepted, d.header_rejected
    );
    for id in ids {
        println!("{}", id.0);
    }
}
