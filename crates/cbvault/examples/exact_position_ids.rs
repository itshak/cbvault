//! Ordered, unique record IDs for an exact Polyglot-key replay.
//! Diagnostic for downstream position indexes; not a fragment query.
#![allow(missing_docs)]
use cbvault::bridge::{Database, PositionQuery, for_each_position_key};
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("usage: exact_position_ids DB FEN THREADS OUTPUT_IDS".into());
    }
    let db = Database::open(&args[0])?;
    let board = gigachess::fen::parse_fen(&args[1]).map_err(|_| "invalid FEN")?;
    let threads = args[2].parse::<usize>()?;
    if threads == 0 {
        return Err("threads must be positive".into());
    }
    let mut out = BufWriter::new(OpenOptions::new().write(true).create_new(true).open(&args[3])?);
    let key = board.zobrist();
    let query = PositionQuery::of(key);
    let mut previous = 0;
    let mut count = 0u64;
    let mut error = None;
    let stats = for_each_position_key(&db, &query, threads, |hit| {
        if error.is_some() || hit.game == previous {
            return;
        }
        if hit.game < previous {
            error = Some(std::io::Error::other("out-of-order replay hit"));
            return;
        }
        match writeln!(out, "{}", hit.game) {
            Ok(()) => {
                count += 1;
                previous = hit.game;
            }
            Err(e) => error = Some(e),
        }
    })?;
    if let Some(e) = error {
        return Err(e.into());
    }
    out.flush()?;
    eprintln!(
        "{{\"key\":\"{key:016x}\",\"records\":{},\"unique_ids\":{count},\"hits\":{},\"failures\":{},\"complete\":{}}}",
        db.records(),
        stats.hits,
        stats.failures,
        stats.complete
    );
    if !stats.complete {
        return Err("incomplete exact-key replay".into());
    }
    Ok(())
}
