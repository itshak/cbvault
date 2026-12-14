//! Identical source on the rank-qualified baseline and metadata candidate.
use cbvault::{bridge::Database, query::NativeQuerySession};
use chessdb::{GameId, query as q, record::Cancel};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

struct CountAlloc;
static ARMED: AtomicBool = AtomicBool::new(false);
static BYTES: AtomicU64 = AtomicU64::new(0);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for CountAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if ARMED.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(l.size() as u64, Relaxed);
        }
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if ARMED.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(l.size() as u64, Relaxed);
        }
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if ARMED.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(n as u64, Relaxed);
        }
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: CountAlloc = CountAlloc;

fn hash(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h = (*h ^ u64::from(*b)).wrapping_mul(1099511628211);
    }
}
// Diagnostic-only fingerprint of common logical values. No serde layout
// or source-specific wire representation is used as the comparison.
fn logical_facts(h: &mut u64, r: &chessdb::record::records::PlayableRecord) {
    use chessdb::metadata::{CountUnit, MetadataView, PlayerSide, RatingKind, TextField as T};
    struct Digest<'a>(&'a mut u64);
    impl std::fmt::Write for Digest<'_> {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            hash(self.0, s.as_bytes());
            Ok(())
        }
    }
    use std::fmt::Write;
    let mut d = Digest(h);
    for f in [
        T::White,
        T::Black,
        T::Event,
        T::Site,
        T::Eco,
        T::Round,
        T::Annotator,
        T::Source,
        T::WhiteLastName,
        T::WhiteFirstName,
        T::BlackLastName,
        T::BlackFirstName,
    ] {
        write!(d, "{f:?}={:?};", r.text(f)).unwrap();
    }
    for side in [PlayerSide::White, PlayerSide::Black] {
        write!(d, "{:?};", r.rating(side, RatingKind::ELO)).unwrap();
    }
    write!(
        d,
        "{:?};{:?};{:?};{:?};{:?};{:?};{:?};{:?};",
        r.date(),
        r.event_date(),
        r.score(),
        r.award_method(),
        r.reported_count(CountUnit::Plies),
        r.reported_count(CountUnit::FullMoves),
        r.eco_code(),
        r.time_controls()
    )
    .unwrap();
    // Identical canonical tree shape and annotations, including custom starts.
    write!(d, "{:?};{:?};{:?};{:?};", r.game.start, r.game.line, r.game.header.tags, r.attributes.kind).unwrap();
    if let Some(p) = &r.attributes.provenance {
        write!(d, "{:?};", p.view()).unwrap();
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let db = Database::open(&a[1])?;
    let games: u32 = a[2].parse()?;
    let op = &a[3];
    let mut digest = 14695981039346656037u64;
    let mut count = 0u64;
    let mut units = 0u64;
    let mut seed = 0x58b0a13du64;
    let mut lat = Vec::with_capacity(2048);
    let c = Cancel::default();
    ARMED.store(a.get(4).is_some_and(|v| v == "--alloc"), Relaxed);
    let start = Instant::now();
    if op == "logical-owned" || op == "logical-facts" {
        for _ in 0..2048 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let id = 1 + ((seed >> 32) % u64::from(games)) as u32;
            let t = Instant::now();
            let r = db.playable_record(GameId(u64::from(id)), &c)?;
            lat.push(t.elapsed().as_nanos());
            count += 1;
            units += u64::from(r.record.game.header.mainline_plies);
            hash(&mut digest, &id.to_le_bytes());
            for m in &r.record.game.line.moves {
                hash(&mut digest, &m.word.to_le_bytes());
            }
            hash(&mut digest, &r.coverage.source_items.to_le_bytes());
            if op == "logical-facts" {
                logical_facts(&mut digest, &r.record);
            }
            std::hint::black_box(&r);
        }
    } else {
        use q::{MetadataAtom as M, RecordAtom as R};
        let atom = match op.as_str() {
            "metadata-score" => M::Score(q::Score::Draw),
            "metadata-date" => M::Date("1900-2030".parse()?),
            _ => return Err("unknown operation".into()),
        };
        let session = NativeQuerySession::new(&db)?;
        let query = q::Query::new(q::Expr::atom(R::Metadata(atom)));
        let page = session.page(&query, &q::PageRequest::new(1000)?.with_total(), q::Cancellation::default())?;
        count = page.exact_total.ok_or("missing total")?;
        units = page.ids.len() as u64;
        for id in page.ids {
            hash(&mut digest, &id.0.to_le_bytes());
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    ARMED.store(false, Relaxed);
    lat.sort_unstable();
    let pct = |p: usize| lat.get(lat.len().saturating_sub(1) * p / 100).copied().unwrap_or(0);
    println!(
        "{{\"count\":{count},\"units\":{units},\"fingerprint\":\"{digest:016x}\",\"seconds\":{seconds:.9},\"p50_ns\":{},\"p95_ns\":{},\"p99_ns\":{},\"allocation_calls\":{},\"allocation_bytes\":{}}}",
        pct(50),
        pct(95),
        pct(99),
        ALLOCS.load(Relaxed),
        BYTES.load(Relaxed)
    );
    Ok(())
}
