//! Portable bridge benchmark worker; copied unchanged to pre-integration B.
#![allow(missing_docs)]
use cbvault::bridge::{Database, Filter, SearchContext};
use std::io::{self, BufRead, Write};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let db = Database::open(args.next().expect("db")).unwrap();
    let workers: usize = args.next().expect("workers").parse().unwrap();
    let n: u32 = args.next().expect("generated records").parse().unwrap();
    let ctx = SearchContext::new(workers).unwrap();
    for cmd in io::stdin().lock().lines() {
        let cmd = cmd.unwrap();
        let filter = Filter::EloAtLeast(2700);
        let start = Instant::now();
        let (ids, count) = match cmd.as_str() {
            "bridge_ids" => {
                let found = ctx.scan_ids(&db, &filter).unwrap();
                let count = found.ids().len() as u64;
                (found.into_ids(), count)
            }
            "bridge_page" => {
                let plan = ctx.prepare_id_pages(&db, &filter).unwrap();
                let count = plan.stats().matches;
                (plan.page(500, 100).unwrap().ids().to_vec(), count)
            }
            _ => panic!("unknown case {cmd}"),
        };
        let elapsed = start.elapsed().as_nanos();
        if n != 0 {
            let expected: Vec<u32> = (0..n)
                .filter(|&i| i % 103 != 0 && (2100 + i % 801 >= 2700 || 2100 + (i * 7) % 801 >= 2700))
                .map(|i| i + 1)
                .collect();
            assert_eq!(count, expected.len() as u64);
            if cmd == "bridge_page" {
                assert_eq!(ids, expected.iter().skip(500).take(100).copied().collect::<Vec<_>>());
            } else {
                assert_eq!(ids, expected);
            }
        }
        let digest = ids.iter().fold(0xcbf29ce484222325u64, |hash, id| {
            id.to_le_bytes().iter().fold(hash, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
        });
        println!("{cmd}\t{elapsed}\t{count}\t{digest:016x}");
        io::stdout().flush().unwrap();
    }
}
