//! Compare prepared metadata pages against one complete materialized search.
use cbvault::bridge::{Database, Filter, IdPagePlan, Match, scan};
use std::time::Instant;

fn hash(h: &mut u64, b: &[u8]) {
    for byte in b {
        *h = (*h ^ u64::from(*byte)).wrapping_mul(1099511628211);
    }
}
fn hash_row(h: &mut u64, row: &Match<'_>) {
    hash(h, &row.id.to_le_bytes());
    hash(h, row.header.bytes());
    for name in [&row.white, &row.black, &row.event] {
        for bytes in [name.last(), name.first()] {
            hash(h, &(bytes.len() as u64).to_le_bytes());
            hash(h, bytes);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let db = Database::open(&args[1])?;
    let threads = args[2].parse()?;
    let filter = match args[3].as_str() {
        "broad" => Filter::EloAtLeast(1800),
        "selective" => Filter::WhiteEloAtLeast(2100).and(Filter::BlackEloAtLeast(2100)),
        _ => return Err("unknown filter".into()),
    };
    let start = Instant::now();
    let (full, plan, total) = match args[4].as_str() {
        "full" => {
            let full = scan(&db, &filter, threads)?;
            let n = full.len() as u64;
            (Some(full), None, n)
        }
        "page" => {
            let plan = IdPagePlan::new(&db, &filter, threads)?;
            let n = plan.stats().matches;
            (None, Some(plan), n)
        }
        _ => return Err("unknown strategy".into()),
    };
    let setup = start.elapsed().as_secs_f64();
    let mut fingerprint = 14695981039346656037u64;
    let mut latencies = Vec::new();
    let mut rows = 0usize;
    let mut seed = 0x8f2a31u64;
    let start = Instant::now();
    for i in 0..48 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let offset = match i {
            0 => 0,
            1 => total.saturating_sub(50),
            2 => total,
            _ => seed % total.max(1),
        };
        let t = Instant::now();
        if let Some(full) = &full {
            let first = offset.min(total) as usize;
            let end = (first + 100).min(full.len());
            let result = &full.matches()[first..end];
            latencies.push(t.elapsed().as_nanos());
            for row in result {
                hash_row(&mut fingerprint, row);
            }
            rows += result.len();
        } else {
            let result = plan.as_ref().unwrap().metadata_page(offset, 100)?;
            latencies.push(t.elapsed().as_nanos());
            assert_eq!(result.stats().matches, total);
            for row in result.matches() {
                hash_row(&mut fingerprint, row);
            }
            rows += result.matches().len();
        }
    }
    latencies.sort_unstable();
    println!(
        "{{\"setup_seconds\":{setup},\"page_seconds\":{},\"page_p95_ns\":{},\"total\":{total},\"rows\":{rows},\"fingerprint\":\"{fingerprint:016x}\"}}",
        start.elapsed().as_secs_f64(),
        latencies[latencies.len() * 95 / 100]
    );
    Ok(())
}
