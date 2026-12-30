//! The "Game data" search against the bridge's own tag scan.
//!
//! - The **fixture** benches scan a generated set of 20,000 games on one
//!   thread: the bridge's `scan` with `EloAtLeast(1)`, the same criterion as a
//!   [`FixtureCriteria`], and a query that sets every header field at once. The
//!   first two compare the two scans on equal work; the third is the cost of a
//!   full form.
//! - The **annotation** benches count the "Annotations" page's expressions
//!   (text, whole word, colours, two ticked boxes) over a generated set where
//!   every game carries a text, a symbol and a coloured square or arrow.
//! - The **report** times a set of queries over a whole database, on one
//!   thread and ten. It is asked for with `CBVAULT_QUERY_REPORT=1` and needs
//!   `CBVAULT_TEST_DB` (a `.cbh` or `.2cbh` path or base); without it, it says
//!   so and stops.
//!
//! ```text
//! cargo bench -p cbvault --bench query
//! CBVAULT_QUERY_REPORT=1 CBVAULT_TEST_DB="Mega Database 2026.2cbh" cargo bench -p cbvault --bench query
//! ```
#![allow(missing_docs)]

use std::time::Instant;

use cbvault::bridge::{Database, Filter, Range, scan};
use cbvault::query::parse_fragment;
#[path = "../tests/support/mod.rs"]
mod support;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use support::{FixtureCriteria, FixtureElo, FixtureEloMode, FixturePlayer, FixturePosition, search};

/// How many games the fixture benches scan per iteration.
const GAMES: u32 = 20_000;

fn fixture(criterion: &mut Criterion) {
    if std::env::var_os("CBVAULT_QUERY_REPORT").is_some() {
        return;
    }
    let db = build();
    let database = Database::open(db.base()).expect("the fixture set");
    let mut group = criterion.benchmark_group("query_fixture");
    group.throughput(Throughput::Elements(u64::from(GAMES)));
    group.bench_function("bridge_scan_elo_1_thread", |b| {
        b.iter(|| std::hint::black_box(scan(&database, &Filter::EloAtLeast(1), 1).expect("a scan").len()))
    });
    let elo = FixtureCriteria {
        elo: Some(FixtureElo { range: Range::at_least(1), mode: FixtureEloMode::One }),
        ..FixtureCriteria::default()
    };
    group.bench_function("query_elo_1_thread", |b| {
        b.iter(|| std::hint::black_box(search(&database, &elo, 1).expect("a search").ids.len()))
    });
    let full = full_query();
    group.bench_function("query_every_field_1_thread", |b| {
        b.iter(|| std::hint::black_box(search(&database, &full, 1).expect("a search").ids.len()))
    });
    // The replay stage: every game's main line, to its end (mate) or to the
    // first position that settles the fragment.
    let mut mate = FixtureCriteria::default();
    mate.endings.mate = true;
    group.bench_function("query_mate_1_thread", |b| {
        b.iter(|| std::hint::black_box(search(&database, &mate, 1).expect("a search").ids.len()))
    });
    let knight = position("Nf3 pe5");
    group.bench_function("query_position_1_thread", |b| {
        b.iter(|| std::hint::black_box(search(&database, &knight, 1).expect("a search").ids.len()))
    });
    group.finish();
}

/// The "Annotations" page: each box's expression, counted natively over
/// [`GAMES`] annotated games on one thread.
fn annotations(criterion: &mut Criterion) {
    use cbvault::query::{NativeQuerySession, TextMatch, contracts as q};
    use q::annotation::{Criterion as By, Kind, Predicate, Scope};
    if std::env::var_os("CBVAULT_QUERY_REPORT").is_some() {
        return;
    }
    let db = build_annotated();
    let database = Database::open(db.base()).expect("the fixture set");
    let session = NativeQuerySession::new(&database).expect("a session");
    let atom = |by: By| q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(Scope::Any, by)));
    let kind = |k: Kind| atom(By::Kind(k));
    let queries = [
        ("text_contains", atom(By::Text { value: "dramatic".into(), mode: TextMatch::Contains })),
        ("whole_word", atom(By::WholeWord("dramatic".into()))),
        ("colours", kind(Kind::ColoredSquare).or(kind(Kind::ColoredArrow))),
        ("text_and_symbols", kind(Kind::Text).and(kind(Kind::Symbol))),
    ];
    let mut group = criterion.benchmark_group("query_annotations");
    group.throughput(Throughput::Elements(u64::from(GAMES)));
    for (name, expr) in queries {
        let query = q::Query::new(expr);
        group.bench_function(format!("{name}_1_thread"), |b| {
            b.iter(|| std::hint::black_box(session.count(&query, q::Cancellation::default()).expect("a count")))
        });
    }
    group.finish();
}

/// The "Manoeuvres" page over the replay fixture, on one thread.
fn manoeuvres(criterion: &mut Criterion) {
    use cbvault::query::{Manoeuvre, NativeQuerySession, contracts as q, parse_manoeuvre};
    if std::env::var_os("CBVAULT_QUERY_REPORT").is_some() {
        return;
    }
    let temp = build();
    let db = Database::open(temp.base()).expect("the fixture set");
    let session = NativeQuerySession::new(&db).expect("a session");
    let context = cbvault::bridge::SearchContext::new(1).expect("a context");
    let every = q::Query::new(q::Expr::True);
    let mut group = criterion.benchmark_group("query_manoeuvre");
    group.throughput(Throughput::Elements(u64::from(GAMES)));
    // None occurs, so every main line is read to its end.
    for (name, steps, ordered) in [
        ("ordered", "wN????; bN????; wK??a8", true),
        ("any_order", "wN????; bN????; wK??a8", false),
        ("mate", "a?????#; wK??a8", true),
        ("sacrifice", "a?????!; wK??a8", true),
        ("double_attack", "a?????frk; wK??a8", true),
    ] {
        let mut m = Manoeuvre::new(parse_manoeuvre(steps).expect("steps"));
        m.ordered = ordered;
        group.bench_function(format!("{name}_1_thread"), |b| {
            b.iter(|| {
                let found = session.search_manoeuvre(&every, &m, &context, 1, 0, None, q::Cancellation::default());
                std::hint::black_box(found.expect("a search").1.matches)
            })
        });
    }
    group.finish();
}

/// The "Attacks" page over the replay fixture, on one thread.
fn attacks(criterion: &mut Criterion) {
    use cbvault::query::{AttackForce, Attacks, NativeQuerySession, contracts as q};
    if std::env::var_os("CBVAULT_QUERY_REPORT").is_some() {
        return;
    }
    let temp = build();
    let db = Database::open(temp.base()).expect("the fixture set");
    let session = NativeQuerySession::new(&db).expect("a session");
    let context = cbvault::bridge::SearchContext::new(1).expect("a context");
    let every = q::Query::new(q::Expr::True);
    let mut group = criterion.benchmark_group("query_attacks");
    group.throughput(Throughput::Elements(u64::from(GAMES)));
    // None occurs, so every position of every main line is read.
    for (name, target, men) in [("one_square", "bNe5", "QRRBBNNP"), ("every_pawn", "bP", "QRRBBNNP")] {
        let mut page = Attacks::parse_target(target).expect("a target");
        page.attacked_by = AttackForce::parse(men).expect("men");
        group.bench_function(format!("{name}_1_thread"), |b| {
            b.iter(|| {
                let none = q::Cancellation::default();
                let found = session.search_attacks(&every, &page, None, &context, 1, 0, None, none);
                std::hint::black_box(found.expect("a search").1.matches)
            })
        });
    }
    group.finish();
}

/// [`GAMES`] games of 1.e4, each with an English text after the move (every
/// third one says "dramatically", the others "a dramatic finish"), a `!` and a
/// coloured square or, on odd games, an arrow.
fn build_annotated() -> cbvault_fixtures::TempDb {
    use cbvault_fixtures::classic::{self, Builder, Tok};
    use gigachess::Board;

    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    let mut b = Builder::new();
    for i in 0..GAMES {
        b.game(&record);
        let text = if i % 3 == 0 { "Played dramatically" } else { "A dramatic finish" };
        let colour =
            if i % 2 == 0 { classic::squares_item(0, &[(2, 29)]) } else { classic::arrows_item(0, &[(4, 26, 28)]) };
        b.annotations(&classic::annotation_items(
            i + 1,
            &[classic::text_item(0, false, 42, text), classic::symbols_item(0, 1, 0, 0), colour],
        ));
    }
    b.write("query-bench-annotations")
}

/// A query with only the "Position" page: `look_for` on the dialog's defaults.
fn position(look_for: &str) -> FixtureCriteria {
    FixtureCriteria {
        position: Some(FixturePosition {
            look_for: parse_fragment(look_for).expect("a board"),
            ..FixturePosition::default()
        }),
        ..FixtureCriteria::default()
    }
}

/// A query that sets every header field the fixture can satisfy.
fn full_query() -> FixtureCriteria {
    let mut q = FixtureCriteria {
        white: FixturePlayer::parse("Keres"),
        ignore_colours: true,
        tournament: Some("Zurich".into()),
        date: "1950-1960".parse().expect("a date range"),
        eco: Some("A00-E99/99".parse().expect("an ECO range")),
        moves: Some(Range::new(0, 80)),
        elo: Some(FixtureElo { range: Range::new(2500, 2800), mode: FixtureEloMode::Average }),
        ..FixtureCriteria::default()
    };
    q.results.white_wins = true;
    q.results.draw = true;
    q
}

/// [`GAMES`] games of Keres in the Zurich Candidates, 1953, between 2600 and
/// 2700, with an ECO code and 41 moves.
fn build() -> cbvault_fixtures::TempDb {
    use cbvault_fixtures::classic::{self, Builder, Tok};
    use gigachess::Board;

    let toks = [Tok::Mv("e2e4"), Tok::Mv("e7e5"), Tok::Mv("g1f3"), Tok::End];
    let record = classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &toks, 0, false));
    let mut b = Builder::new();
    b.player("Keres", "Paul");
    b.tournament("Candidates", "Zurich");
    for i in 0..GAMES {
        let h = b.game(&record);
        h[0x09..0x0c].copy_from_slice(&2u32.to_be_bytes()[1..]);
        h[0x0f..0x12].copy_from_slice(&1u32.to_be_bytes()[1..]);
        h[0x18..0x1b].copy_from_slice(&(1953u32 << 9 | 9 << 5 | 1).to_be_bytes()[1..]);
        h[0x1b] = (i % 3) as u8;
        h[0x1f..0x21].copy_from_slice(&(2600 + (i % 100) as u16).to_be_bytes());
        h[0x21..0x23].copy_from_slice(&(2700 - (i % 100) as u16).to_be_bytes());
        h[0x23..0x25].copy_from_slice(&(((i % 500) as u16 + 1) * 128).to_be_bytes());
        h[0x2d] = 41;
    }
    b.write("query-bench")
}

/// The published numbers: each query over the whole database, one thread and
/// ten, after one warm pass.
fn report(_criterion: &mut Criterion) {
    if std::env::var_os("CBVAULT_QUERY_REPORT").is_none() {
        return;
    }
    let Some(path) = std::env::var_os("CBVAULT_TEST_DB") else {
        eprintln!("no report: CBVAULT_TEST_DB is not set. Nothing was measured; nothing passed.");
        return;
    };
    let db = Database::open(&path).expect("the reference set");
    println!("\n=== query report: {} ({} records) ===", path.to_string_lossy(), db.records());
    let elo = |low, mode| FixtureCriteria {
        elo: Some(FixtureElo { range: Range::at_least(low), mode }),
        ..FixtureCriteria::default()
    };
    let mut mate = FixtureCriteria { date: "2025-".parse().expect("a date range"), ..FixtureCriteria::default() };
    mate.endings.mate = true;
    let queries: Vec<(&str, FixtureCriteria)> = vec![
        ("bridge Filter::EloAtLeast(2700)", FixtureCriteria::default()),
        ("elo >= 2700, one", elo(2700, FixtureEloMode::One)),
        ("elo >= 2700, both", elo(2700, FixtureEloMode::Both)),
        (
            "white Carlsen, black Caruana, ignore colours",
            FixtureCriteria {
                white: FixturePlayer::parse("Carlsen, Magnus"),
                black: FixturePlayer::parse("Caruana"),
                ignore_colours: true,
                ..Default::default()
            },
        ),
        ("tournament contains Wijk", FixtureCriteria { tournament: Some("Wijk".into()), ..Default::default() }),
        (
            "ECO B20-B99, moves <= 22",
            FixtureCriteria {
                eco: Some("B20-B99".parse().expect("an ECO range")),
                moves: Some(Range::at_most(22)),
                ..Default::default()
            },
        ),
        ("mate, 2025 on (replays the year)", mate),
        ("position: white bishop on h7, moves 1-40", position("Bh7")),
        ("position: white pawn on e2, move 1", {
            let mut q = position("Pe2");
            q.position.as_mut().expect("a position").last = 1;
            q
        }),
        ("position: bishop h7 and Elo >= 2700, both", {
            let mut q = position("Bh7");
            q.elo = Some(FixtureElo { range: Range::at_least(2700), mode: FixtureEloMode::Both });
            q
        }),
    ];
    let _ = search(&db, &FixtureCriteria::default(), 10);
    println!("| query | matches | 1 thread | 10 threads |");
    println!("|---|---:|---:|---:|");
    for (name, query) in &queries {
        let time = |threads| {
            let started = Instant::now();
            let matches = if name.starts_with("bridge Filter") {
                scan(&db, &Filter::EloAtLeast(2700), threads).expect("bridge scan").len()
            } else {
                search(&db, query, threads).expect("typed search").ids.len()
            };
            (matches, started.elapsed().as_secs_f64())
        };
        let (matches, one) = time(1);
        let (_, ten) = time(10);
        println!("| {name} | {matches} | {one:.3} s | {ten:.3} s |");
    }
}

criterion_group!(benches, fixture, annotations, manoeuvres, attacks, report);
criterion_main!(benches);
