//! Native differential worker. PGN is not used for the header/move/tree workloads.
use cbvault::bridge::{Database, GameBuf};
use cbvault_format::game::RecordKind;
use chessdb::{BorrowedVariations, GameId};
use std::io::{self, BufWriter, Write};
use std::time::Instant;

fn hex(s: &str) -> String {
    s.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
fn name(s: &str) -> String {
    hex(if s == "?" { "" } else { s })
}
fn words(m: impl IntoIterator<Item = u16>) -> String {
    m.into_iter().map(|w| gigachess::Move::from_word(w).to_uci_string()).collect::<Vec<_>>().join(",")
}
fn row(db: &Database, id: u32, buf: &mut GameBuf, op: &str) -> cbvault::bridge::Result<Option<String>> {
    let h = db.header_ref(id)?;
    if h.is_deleted() || h.kind() != RecordKind::Game {
        return Ok(None);
    }
    let row = (|| -> cbvault::bridge::Result<String> {
        if op == "pgn" {
            return Ok(hex(&db.game_pgn_with_options(id, buf, true, cbvault::pgn::PgnOptions { gui_tags: true })?));
        }
        let g = db.game_with(id, buf, false)?;
        let mut lines = vec![(Vec::<u32>::new(), words(g.moves.iter().copied()))];
        if op == "tree" || op == "tree-parallel" {
            db.visit_variations(GameId(u64::from(id)), buf, |path, line| {
                lines.push((path.to_vec(), words(line.moves())));
                Ok(())
            })?;
        }
        lines.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(lines
            .into_iter()
            .map(|(p, m)| format!("{}:{m}", p.iter().map(u32::to_string).collect::<Vec<_>>().join(".")))
            .collect::<Vec<_>>()
            .join(";"))
    })();
    Ok(Some(match row {
        Ok(s) => s,
        Err(e) => format!("!error:{}", hex(&e.to_string())),
    }))
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let a: Vec<_> = std::env::args().collect();
    let op = a.get(2).ok_or("usage: worker DB headers|mainline|tree|pgn|startup LIMIT")?;
    let limit: u32 = a.get(3).ok_or("limit")?.parse()?;
    let t = Instant::now();
    let db = Database::open(&a[1])?;
    let open_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    let mut out = BufWriter::new(io::stdout().lock());
    let mut buf = GameBuf::with_capacity(512);
    buf.set_wants(false, false);
    let mut count = 0u64;
    if op == "headers" {
        for h in db.headers() {
            let h = h?;
            if h.id > limit {
                break;
            }
            let mut values = Vec::new();
            for field in [&h.white, &h.black, &h.event, &h.site, &h.annotator, &h.source] {
                let mut s = String::new();
                field.push_text(&mut s);
                values.push(name(&s));
            }
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}",
                h.id,
                values.join("\t"),
                h.header.played_date().pgn(),
                h.header.result().pgn(),
                h.header.white_elo(),
                h.header.black_elo()
            )?;
            count += 1;
        }
    } else if op == "tree-parallel" {
        use rayon::prelude::*;
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
        let last = db.records().min(limit);
        for first in (1..=last).step_by(256) {
            let rows = pool.install(|| {
                (first..=last.min(first.saturating_add(255)))
                    .into_par_iter()
                    .map_init(
                        || {
                            let mut b = GameBuf::with_capacity(512);
                            b.set_wants(false, false);
                            b
                        },
                        |b, id| row(&db, id, b, op).map(|r| (id, r)),
                    )
                    .collect::<Vec<_>>()
            });
            for r in rows {
                let (id, r) = r?;
                if let Some(s) = r {
                    writeln!(out, "{id}\t{s}")?;
                    count += 1;
                }
            }
        }
    } else if op == "search-e4" {
        if db.records() > limit {
            return Err("search requires full database slot limit".into());
        }
        let b = gigachess::fen::parse_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1")
            .map_err(|_| "FEN")?;
        let mut hits = std::collections::BTreeMap::<u32, Vec<u32>>::new();
        let stats =
            cbvault::bridge::for_each_position_key(&db, &cbvault::bridge::PositionQuery::of(b.zobrist()), 4, |h| {
                hits.entry(h.game).or_default().push(h.ply);
            })?;
        if !stats.complete || stats.failures != 0 {
            return Err(format!("incomplete search: {stats:?}").into());
        }
        for (id, plies) in hits {
            writeln!(out, "{id}\t{}", plies.iter().map(u32::to_string).collect::<Vec<_>>().join(","))?;
            count += 1;
        }
    } else if op != "startup" {
        for id in 1..=db.records().min(limit) {
            if let Some(s) = row(&db, id, &mut buf, op)? {
                writeln!(out, "{id}\t{s}")?;
                count += 1;
            }
        }
    }
    out.flush()?;
    eprintln!("METRICS\t{open_ns}\t{}\t{count}", t.elapsed().as_nanos());
    Ok(())
}
