//! Native decoder-only diagnostic; no common metadata query or logical record
//! is constructed. Fixed input order and exact fingerprint outside timing.
use cbvault::bridge::{Database, GameBuf};
use std::{hint::black_box, time::Instant};
#[inline(never)]
fn decode_pass(db: &Database, ids: &[u32], buf: &mut GameBuf) -> Result<u64, cbvault::bridge::Error> {
    let mut plies = 0;
    for &id in ids {
        let g = db.game_with(id, buf, false)?;
        plies += black_box(g.moves).len() as u64;
    }
    Ok(plies)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let db = Database::open(&a[1])?;
    let games: u32 = a[2].parse()?;
    let mut seed = 0x58b0a13du64;
    let ids: Vec<_> = (0..2048)
        .map(|_| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            1 + ((seed >> 32) % u64::from(games)) as u32
        })
        .collect();
    let mut buf = GameBuf::with_capacity(512);
    let mut digest = 14695981039346656037u64;
    let mut units = 0;
    for &id in &ids {
        let g = db.game_with(id, &mut buf, false)?;
        units += g.moves.len() as u64;
        for b in id.to_le_bytes().into_iter().chain(g.moves.iter().flat_map(|m| m.to_le_bytes())) {
            digest = (digest ^ u64::from(b)).wrapping_mul(1099511628211);
        }
    }
    let start = Instant::now();
    for _ in 0..8 {
        assert_eq!(decode_pass(black_box(&db), black_box(&ids), &mut buf)?, units);
    }
    println!(
        "{{\"count\":2048,\"units\":{units},\"fingerprint\":\"{digest:016x}\",\"seconds\":{:.9}}}",
        start.elapsed().as_secs_f64() / 8.0
    );
    Ok(())
}
