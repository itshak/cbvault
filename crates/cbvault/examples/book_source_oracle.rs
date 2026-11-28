//! Check source-derived positions and fixed child offsets in every reader.
//! Input TSV: FEN, parent offset, game count, comma-separated byte:child-offset
//! (use "-" for recognized overflow), remaining source child offsets.
//! No fixture data is embedded.

use cbvault::book::{Book, NativeBook, Probe, ReadMode, ScanBook};
use cbvault_chess::ctg::MoveError;
use gigachess::fen::parse_fen;
use std::io::{BufRead, BufReader};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let path = &args[1];
    let rows: Vec<_> = BufReader::new(std::fs::File::open(&args[2])?).lines().collect::<Result<_, _>>()?;
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let scan = ScanBook::open_with_mode(path, mode)?;
        let native = NativeBook::open_with_mode(path, mode)?;
        native.validate()?;
        let adaptive = Book::open_with_options(
            path,
            cbvault::book::BookOptions { read_mode: mode, lookup: cbvault::book::LookupPolicy::VerifyAtOpen },
        )?;
        let mut checked = 0;
        let mut fixed = 0;
        let mut overflow = 0;
        let mut overflow_children = 0;
        let mut extra_children = 0;
        for line in &rows {
            let cols: Vec<_> = line.split('\t').collect();
            assert_eq!(cols.len(), 5);
            let board = parse_fen(cols[0])?;
            let offset: u64 = cols[1].parse()?;
            let games: u32 = cols[2].parse()?;
            let pos = scan.probe(&board)?.expect("missing source position");
            assert_eq!(pos.offset, offset, "{}", cols[0]);
            assert_eq!(pos.stats.games, games, "{}", cols[0]);
            assert_eq!(native.probe(&board)?, Probe::Found(pos.clone()));
            assert_eq!(adaptive.probe(&board)?, Probe::Found(pos.clone()));
            let stats = scan.probe_stats(&board)?.unwrap();
            assert_eq!(stats.offset, offset);
            assert_eq!(stats.stats, pos.stats);
            assert_eq!(native.probe_stats(&board)?, Probe::Found(stats.clone()));
            assert_eq!(adaptive.probe_stats(&board)?, Probe::Found(stats));
            let moves: Vec<_> = cols[3].split(',').filter(|v| !v.is_empty()).collect();
            assert_eq!(pos.moves.len(), moves.len());
            for (mv, expected) in pos.moves.iter().zip(moves) {
                let (byte, child) = expected.split_once(':').unwrap();
                assert_eq!(mv.byte, u8::from_str_radix(byte, 16)?);
                if child == "-" {
                    assert_eq!(mv.mv, Err(MoveError::Overflow));
                    overflow += 1;
                } else {
                    let decoded = mv.mv.expect("fixed move");
                    let result = scan.probe_stats_after(&board, decoded)?.expect("missing child");
                    assert_eq!(result.offset, child.parse::<u64>()?, "{} byte {}", cols[0], byte);
                    assert_eq!(native.probe_stats_after(&board, decoded)?, Probe::Found(result.clone()));
                    assert_eq!(adaptive.probe_stats_after(&board, decoded)?, Probe::Found(result));
                    fixed += 1;
                }
            }
            if pos.moves.iter().any(|m| m.mv == Err(MoveError::Overflow)) {
                let candidates = scan.probe_overflow_children(&board)?.unwrap();
                assert_eq!(native.probe_overflow_children(&board)?, Probe::Found(candidates.clone()));
                assert_eq!(adaptive.probe_overflow_children(&board)?, Probe::Found(candidates.clone()));
                let actual: std::collections::BTreeSet<u64> = candidates.iter().map(|c| c.child.offset).collect();
                let expected: std::collections::BTreeSet<u64> =
                    cols[4].split(',').filter(|s| !s.is_empty()).map(str::parse).collect::<Result<_, _>>()?;
                assert!(expected.is_subset(&actual), "missing source overflow children: {}", cols[0]);
                overflow_children += expected.len();
                extra_children += actual.difference(&expected).count();
            }
            checked += 1;
        }
        println!(
            "{mode:?}: {checked} source rows, {fixed} fixed moves, {overflow} overflow markers, {overflow_children} source overflow-child offsets, {extra_children} extra candidates; all readers equal"
        );
    }
    Ok(())
}
