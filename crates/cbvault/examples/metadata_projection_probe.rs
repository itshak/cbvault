//! Identical source on the rank-qualified baseline and metadata candidate.
use cbvault::{bridge::Database, query::NativeQuerySession};
use chessdb::{GameId, query as q, record::Cancel};
use std::time::Instant;
fn hash(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h = (*h ^ u64::from(*b)).wrapping_mul(1099511628211);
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
    let start = Instant::now();
    if op == "logical-owned" {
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
    lat.sort_unstable();
    let pct = |p: usize| lat.get(lat.len().saturating_sub(1) * p / 100).copied().unwrap_or(0);
    println!(
        "{{\"count\":{count},\"units\":{units},\"fingerprint\":\"{digest:016x}\",\"seconds\":{seconds:.9},\"p50_ns\":{},\"p95_ns\":{},\"p99_ns\":{}}}",
        pct(50),
        pct(95),
        pct(99)
    );
    Ok(())
}
