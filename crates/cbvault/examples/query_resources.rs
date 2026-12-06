//! Resource acceptance for generated header workloads, independent of timing benchmarks.
#![allow(missing_docs, unsafe_code)]
use cbvault::bridge::{Database, ReadMode, SearchContext};
use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
#[path = "../tests/support/mod.rs"]
mod support;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use support::{FixtureCriteria, FixturePlayer};

struct Tracked;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
fn added(size: usize) {
    let total = LIVE.fetch_add(size, Relaxed) + size;
    PEAK.fetch_max(total, Relaxed);
}
// SAFETY: all allocation/deallocation calls delegate the same pointer/layout
// to System. Accounting is atomic and never allocates.
unsafe impl GlobalAlloc for Tracked {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            added(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(p, layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let next = unsafe { System.realloc(p, layout, size) };
        if !next.is_null() {
            if size > layout.size() {
                added(size - layout.size());
            } else {
                LIVE.fetch_sub(layout.size() - size, Relaxed);
            }
        }
        next
    }
}
#[global_allocator]
static ALLOC: Tracked = Tracked;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("db");
    let n: u32 = args.next().expect("generated game count").parse().unwrap();
    let mode = match args.next().as_deref() {
        Some("mapped") => ReadMode::MappedPreferred,
        Some("positioned") => ReadMode::Positioned,
        _ => panic!("mode"),
    };
    let db = Database::open_with_mode(&path, mode).unwrap();
    let ctx = SearchContext::new(4).unwrap();
    let expected: Vec<u32> = (0..n).filter(|i| !i.is_multiple_of(103)).map(|i| i + 1).collect();
    let query = q::Query::new(q::Expr::True);
    let session = NativeQuerySession::new(&db).unwrap();
    // Warm the fixed worker/runtime and I/O buffers before measuring query heap.
    let _ = session.page(&query, &q::PageRequest::new(1).unwrap(), q::Cancellation::default()).unwrap();
    for size in [50, 100, 1000] {
        let base = LIVE.load(Relaxed);
        PEAK.store(base, Relaxed);
        let page =
            session.page(&query, &q::PageRequest::new(size).unwrap().with_total(), q::Cancellation::default()).unwrap();
        let count = page.exact_total.unwrap();
        let first = page.ids.iter().map(|x| x.0 as u32).collect::<Vec<_>>();
        let mut offset = 0usize;
        let mut next = page.next;
        let mut deep = first.clone();
        while let Some(cursor) = next {
            let page = session
                .page(&query, &q::PageRequest::new(size).unwrap().after(cursor), q::Cancellation::default())
                .unwrap();
            offset += deep.len();
            deep = page.ids.iter().map(|x| x.0 as u32).collect();
            next = page.next;
        }
        let peak = PEAK.load(Relaxed).saturating_sub(base);
        // Query page plan uses <=768KiB in fixed concurrent input windows.
        let bytes_per_header = if path.ends_with(".2cbh") { 192 } else { 46 };
        let batch = (768 * 1024 / (4 * bytes_per_header)).clamp(1, 8192);
        let chunks = (db.records() as usize).div_ceil(batch);
        let budget = 1024 * 1024 + 128 * chunks + 128 * size;
        assert_eq!(count, expected.len() as u64);
        assert_eq!(first, expected[..size]);
        assert_eq!(deep, expected[offset..]);
        println!("page,{mode:?},{n},{size},{peak},{budget}");
        assert!(peak <= budget, "page heap peak {peak} exceeds {budget}");
    }
    for case in ["header", "name", "ending"] {
        let mut ack = Vec::new();
        for _ in 0..20 {
            let mut q = FixtureCriteria::default();
            if case == "name" {
                q.white = FixturePlayer::parse("Player0000");
            }
            if case == "ending" {
                q.endings.mate = true;
            }
            // Fresh Database for each name test: cancellation includes cache build.
            let fresh = Database::open_with_mode(&path, mode).unwrap();
            let source = if case == "name" { &fresh } else { &db };
            let flag = AtomicBool::new(false);
            let started = AtomicBool::new(false);
            let elapsed = std::thread::scope(|s| {
                let t = s.spawn(|| {
                    started.store(true, Relaxed);
                    NativeQuerySession::new(source).unwrap().search_range(
                        &q.clone().compile().unwrap(),
                        &ctx,
                        1,
                        source.records(),
                        None,
                        q::Cancellation(Some(&|| flag.load(Relaxed))),
                    )
                });
                while !started.load(Relaxed) {
                    std::thread::yield_now();
                }
                std::thread::sleep(Duration::from_millis(1));
                let start = Instant::now();
                flag.store(true, Relaxed);
                let found = t.join().unwrap();
                let elapsed = start.elapsed();
                let ids = match found {
                    Ok((ids, _)) => ids,
                    Err(NativeQueryError::Contract(q::QueryError::Cancelled)) => Vec::new(),
                    Err(e) => panic!("{e:?}"),
                };
                for id in ids {
                    let i = id.0 as u32 - 1;
                    assert!(i < n && !i.is_multiple_of(103));
                    if case == "ending" {
                        assert_eq!(i % 101, 0);
                    }
                    if case == "name" {
                        assert!((i % (n / 10).clamp(100, 100_000)) < 100);
                    }
                }
                elapsed
            });
            ack.push(elapsed.as_micros());
        }
        ack.sort_unstable();
        let p95 = ack[18];
        let max = ack[19];
        println!("cancel,{mode:?},{n},{case},{p95},{max}");
        assert!(p95 <= 100_000 && max <= 500_000, "cancellation latency gate");
    }
}
