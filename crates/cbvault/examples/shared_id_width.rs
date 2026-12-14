//! Native visitor result-width, allocation and query compilation benchmark.
// Test-only instrumentation delegates all memory operations to System.
#![allow(unsafe_code)]
use cbvault::{
    bridge::{Database, SearchContext},
    query::{GameId, NativeQuerySession, contracts as q, parse_fragment},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Instant,
};
struct Meter;
static ENABLED: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
// Count successful requested allocation bytes, including realloc requests;
// not live allocation or RSS. Instrumentation enabled only in separate trials.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() && ENABLED.load(Relaxed) {
            CALLS.fetch_add(1, Relaxed);
            BYTES.fetch_add(l.size() as u64, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let p = unsafe { System.realloc(p, l, n) };
        if !p.is_null() && ENABLED.load(Relaxed) {
            CALLS.fetch_add(1, Relaxed);
            BYTES.fetch_add(n as u64, Relaxed);
        }
        p
    }
}
#[global_allocator]
static ALLOC: Meter = Meter;
fn measured<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    CALLS.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    ENABLED.store(true, Relaxed);
    let result = f();
    ENABLED.store(false, Relaxed);
    (result, CALLS.load(Relaxed), BYTES.load(Relaxed))
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let db = Database::open(&a[1])?;
    let workers = a[2].parse()?;
    let ctx = SearchContext::new(workers)?;
    let query = q::Query::new(q::Expr::atom(q::RecordAtom::Exists(q::PositionSearch::new(
        q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(parse_fragment("Pe2")?))),
        q::Window::new(1, 1, 1, cbvault::query::MoveNumbering::Fen, q::VariationScope::Mainline)?,
    )?)));
    let session = NativeQuerySession::new(&db)?;
    let wide = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(session.search_range(&query, &ctx, 1, db.records(), None, q::Cancellation::default())?)
    };
    // Narrow output is an explicit caller conversion, not a competing executor.
    let narrow = || -> Result<_, Box<dyn std::error::Error>> {
        let (ids, d) = wide()?;
        Ok((ids.into_iter().map(|id| u32::try_from(id.0)).collect::<Result<Vec<_>, _>>()?, d))
    };
    let (expected, stats) = narrow()?;
    let (w, ws) = wide()?;
    assert_eq!(stats, ws);
    assert_eq!(expected.len(), w.len());
    assert!(expected.iter().zip(&w).all(|(&x, y)| u64::from(x) == y.0));
    println!(
        "matches={} replayed={} records={} narrow_capacity_bytes={} wide_capacity_bytes={}",
        expected.len(),
        stats.replayed_records,
        stats.eligible_headers,
        expected.capacity() * std::mem::size_of::<u32>(),
        w.capacity() * std::mem::size_of::<GameId>()
    );
    for rep in 0..21 {
        for is_wide in [rep % 2 == 0, rep % 2 != 0] {
            let t = Instant::now();
            if is_wide {
                let (v, s) = black_box(wide()?);
                let n = t.elapsed().as_nanos();
                assert_eq!(s, stats);
                assert!(v.iter().zip(&expected).all(|(x, &y)| x.0 == u64::from(y)));
                println!("wide_ns={n}");
            } else {
                let (v, s) = black_box(narrow()?);
                let n = t.elapsed().as_nanos();
                assert_eq!(s, stats);
                assert_eq!(v, expected);
                println!("narrow_ns={n}");
            }
        }
        let t = Instant::now();
        black_box(chessdb_exec::query::ReplayPlan::new(&query, &session.capabilities())?);
        println!("compile_ns={}", t.elapsed().as_nanos());
    }
    for _ in 0..3 {
        let (r, c, b) = measured(narrow);
        assert_eq!(r?.0, expected);
        println!("narrow_alloc_calls={c} bytes_requested={b}");
        let (r, c, b) = measured(wide);
        assert!(r?.0.iter().zip(&expected).all(|(x, &y)| x.0 == u64::from(y)));
        println!("wide_alloc_calls={c} bytes_requested={b}");
        let (r, c, b) = measured(|| chessdb_exec::query::ReplayPlan::new(&query, &session.capabilities()));
        black_box(r?);
        println!("compile_alloc_calls={c} bytes_requested={b}");
    }
    Ok(())
}
