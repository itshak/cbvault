//! Paired PGN boundary and durable-ingest qualification driver.
//! The baseline copies this example unchanged; native modes require the feature.
#![allow(unexpected_cfgs)]
use std::fs;
use std::hint::black_box;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

fn dump_ranges(path: &Path, ranges: &[std::ops::Range<usize>]) -> io::Result<()> {
    let mut f = io::BufWriter::new(fs::File::create(path)?);
    for range in ranges {
        f.write_all(&(range.start as u64).to_le_bytes())?;
        f.write_all(&(range.end as u64).to_le_bytes())?;
    }
    f.flush()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let mode = args[1].as_str();
    let input = fs::read(&args[2])?;
    let out = Path::new(&args[3]);
    match mode {
        "split" => {
            let t = Instant::now();
            let ranges = black_box(cbvault::pgn::split_game_ranges(black_box(&input)));
            let ms = t.elapsed().as_secs_f64() * 1000.;
            dump_ranges(out, &ranges)?;
            println!("{{\"ms\":{ms},\"records\":{},\"input_bytes\":{}}}", ranges.len(), input.len());
        }
        #[cfg(feature = "pgnvault")]
        "native-scan" => {
            let t = Instant::now();
            let (partition, report) = pgnvault_core::scan::scan_partition(black_box(&input), &Default::default());
            let ms = t.elapsed().as_secs_f64() * 1000.;
            assert!(report.decoder_verified);
            let ranges: Vec<_> = partition
                .records
                .iter()
                .map(|r| r.trimmed_range.start as usize..r.trimmed_range.end as usize)
                .collect();
            dump_ranges(out, &ranges)?;
            println!("{{\"ms\":{ms},\"records\":{},\"input_bytes\":{}}}", ranges.len(), input.len());
        }
        #[cfg(feature = "pgnvault")]
        "ingest-legacy" | "ingest-native" => {
            use cbvault::pgn::{PgnIngestEngine, ingest_pgn_bulk_to_workspace};
            use chessdb::record::Cancel;
            use pgnvault_driver::{DriverIngestConfig, PgnDatabase};
            let engine =
                if mode == "ingest-legacy" { PgnIngestEngine::LegacySplit } else { PgnIngestEngine::PgnVaultNative };
            let cfg = DriverIngestConfig::compact();
            let t = Instant::now();
            let r = ingest_pgn_bulk_to_workspace(&input, out, engine, cfg.clone(), &Cancel::default())?;
            let ms = t.elapsed().as_secs_f64() * 1000.;
            assert_eq!(r.rejected_records, 0);
            assert!(r.diagnostics.is_empty());
            assert_eq!(r.games_committed, r.total_games);
            let db = PgnDatabase::open_with_workspace(out.join("base.pgn"), out.join("workspace"), cfg)?;
            assert_eq!(db.len(), r.games_committed);
            fs::write(out.join("reopened.pgn"), db.export_passthrough_for_snapshot(db.snapshot())?)?;
            println!(
                "{{\"ms\":{ms},\"records\":{},\"input_bytes\":{},\"workspace_bytes\":{}}}",
                r.games_committed,
                input.len(),
                r.workspace_bytes
            );
        }
        #[cfg(feature = "pgnvault")]
        "canonicalize" => {
            use pgnvault_driver::{DriverIngestConfig, PgnDatabase};
            let t = Instant::now();
            let db = PgnDatabase::open_path(Path::new(&args[2]), DriverIngestConfig::compact())?;
            let bytes = db.export_canonical_for_snapshot(db.snapshot(), Default::default())?;
            fs::write(out, &bytes)?;
            println!(
                "{{\"ms\":{},\"records\":{},\"output_bytes\":{}}}",
                t.elapsed().as_secs_f64() * 1000.,
                db.len(),
                bytes.len()
            );
        }
        _ => return Err(format!("unsupported mode: {mode}").into()),
    }
    Ok(())
}
