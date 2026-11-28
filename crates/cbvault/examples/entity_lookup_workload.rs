//! Compare indexed entity lookup with independent physical ID enumeration.
use cbvault::bridge::{Database, Entity, NameMatch, ReadMode};
use cbvault_format::twocbh::entities::{PLAYER, TOURNAMENT};
use std::time::Instant;

fn fingerprint(rows: &[Vec<i64>]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for row in rows {
        for word in std::iter::once(row.len() as u64).chain(row.iter().map(|&id| id as u64)) {
            for b in word.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
            }
        }
    }
    h
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let read = match args[2].as_str() {
        "mapped" => ReadMode::MappedPreferred,
        "positioned" => ReadMode::Positioned,
        _ => return Err("invalid read mode".into()),
    };
    let db = Database::open_with_mode(&args[1], read)?;
    let source = db.entity_source();
    let mut queries = Vec::new();
    for entity in [Entity::Player, Entity::Tournament] {
        let count = if let Some(c) = source.as_classic() {
            c.counts()[if entity == Entity::Player { 0 } else { 1 }] as i64
        } else {
            source.as_twocbh().unwrap().stored_count(if entity == Entity::Player { PLAYER } else { TOURNAMENT })
        };
        let step = (count / 12).max(1);
        let mut id = 0;
        while id < count && queries.iter().filter(|(e, _, _)| *e == entity).count() < 24 {
            let name = source.name(entity, id)?;
            let key = name.last_text();
            if !key.is_empty() {
                let prefix: String = key.chars().take(4).collect();
                queries.push((entity, key.into_owned(), NameMatch::Exact));
                queries.push((entity, prefix, NameMatch::Prefix));
            }
            id += step;
        }
        queries.push((entity, "~~cbvault-benchmark-miss~~".to_owned(), NameMatch::Exact));
    }
    let started = Instant::now();
    let expected: Vec<Vec<i64>> = queries
        .iter()
        .map(|(kind, q, m)| source.find(*kind, q, *m).map(|ids| ids.ids().to_vec()))
        .collect::<Result<_, _>>()?;
    let cold_seconds = started.elapsed().as_secs_f64();
    // Independent oracle: physical entity enumeration and decoded name
    // comparison, no sorted-key implementation or cached lookup.
    let started = Instant::now();
    let mut oracle = vec![Vec::new(); queries.len()];
    for kind in [Entity::Player, Entity::Tournament] {
        let count = if let Some(c) = source.as_classic() {
            c.counts()[if kind == Entity::Player { 0 } else { 1 }] as i64
        } else {
            source.as_twocbh().unwrap().stored_count(if kind == Entity::Player { PLAYER } else { TOURNAMENT })
        };
        for id in 0..count {
            let name = source.name(kind, id)?;
            let key = name.last_text();
            if key.is_empty() {
                continue;
            }
            for (i, (entity, q, mode)) in queries.iter().enumerate() {
                if *entity == kind
                    && match mode {
                        NameMatch::Exact => key.as_ref() == q,
                        NameMatch::Prefix => key.starts_with(q),
                    }
                {
                    oracle[i].push(id);
                }
            }
        }
    }
    let oracle_seconds = started.elapsed().as_secs_f64();
    assert_eq!(expected, oracle);
    let mut ns = Vec::new();
    let started = Instant::now();
    for _ in 0..100 {
        for (i, (entity, q, m)) in queries.iter().enumerate() {
            let t = Instant::now();
            let ids = source.find(*entity, q, *m)?;
            ns.push(t.elapsed().as_nanos());
            assert_eq!(ids.ids(), expected[i]);
        }
    }
    let warm_seconds = started.elapsed().as_secs_f64();
    ns.sort_unstable();
    let count = expected.iter().map(Vec::len).sum::<usize>();
    println!(
        "{{\"queries\":{},\"matches\":{count},\"fingerprint\":\"{:016x}\",\"cold_seconds\":{cold_seconds},\"oracle_seconds\":{oracle_seconds},\"warm_seconds\":{warm_seconds},\"warm_p50_ns\":{},\"warm_p95_ns\":{}}}",
        queries.len(),
        fingerprint(&expected),
        ns[ns.len() / 2],
        ns[ns.len() * 95 / 100]
    );
    Ok(())
}
