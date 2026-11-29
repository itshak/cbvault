//! Portable benchmark worker; copied unchanged to original PR A.
#![allow(missing_docs)]
use cbvault::bridge::{Database, Range};
use cbvault::query::{EloMode, EloQuery, GameDataQuery, PlayerName, search};
use std::io::{self, BufRead, Write};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let db = Database::open(args.next().expect("db")).unwrap();
    let workers: usize = args.next().expect("workers").parse().unwrap();
    let n: u32 = args.next().expect("generated records (0 for private)").parse().unwrap();
    let names = (n / 10).clamp(100, 100_000);
    for cmd in io::stdin().lock().lines() {
        let cmd = cmd.unwrap();
        let mut q = GameDataQuery::default();
        match cmd.as_str() {
            "all" => {}
            "empty" => q.white = PlayerName::parse("Nonexistent"),
            "elo" => q.elo = Some(EloQuery { range: Range::at_least(2700), mode: EloMode::One }),
            "name" => q.white = PlayerName::parse("Player0000"),
            "name_changed" => q.white = PlayerName::parse("Player0001"),
            "event" => q.tournament = Some("Event07".into()),
            "combined" => {
                q.tournament = Some("Event07".into());
                q.elo = Some(EloQuery { range: Range::at_least(2700), mode: EloMode::One });
            }
            "mate" => q.endings.mate = true,
            _ => panic!("unknown case {cmd}"),
        }
        let t = Instant::now();
        let found = match search(&db, &q, workers) {
            Ok(found) => found,
            Err(error) => {
                println!("ERROR\t{cmd}\t{error}");
                io::stdout().flush().unwrap();
                continue;
            }
        };
        let elapsed = t.elapsed().as_nanos();
        if !found.complete || found.failed != 0 {
            println!("ERROR\t{cmd}\treplay failures: {} complete: {}", found.failed, found.complete);
            io::stdout().flush().unwrap();
            continue;
        }
        if n != 0 {
            let expected: Vec<u32> = (0..n)
                .filter(|&i| {
                    if i % 103 == 0 {
                        return false;
                    }
                    let elo = 2100 + i % 801 >= 2700 || 2100 + (i * 7) % 801 >= 2700;
                    match cmd.as_str() {
                        "all" => true,
                        "empty" => false,
                        "elo" => elo,
                        "name" => (i % names) < 100,
                        "name_changed" => (100..200).contains(&(i % names)),
                        "event" => i % 20 == 7,
                        "combined" => elo && i % 20 == 7,
                        "mate" => i % 101 == 0,
                        _ => false,
                    }
                })
                .map(|i| i + 1)
                .collect();
            assert_eq!(found.ids, expected, "independent expected IDs: {cmd}");
        }
        // Deterministic sequence fingerprint. Exact vector equality above is the
        // synthetic correctness oracle; this fingerprint is for cross-run checks.
        let digest = found.ids.iter().fold(0xcbf29ce484222325u64, |hash, id| {
            id.to_le_bytes().iter().fold(hash, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
        });
        println!(
            "{cmd}\t{elapsed}\t{}\t{digest:016x}\t{}\t{}\t{}",
            found.ids.len(),
            found.records,
            found.replayed,
            found.failed
        );
        io::stdout().flush().unwrap();
    }
}
