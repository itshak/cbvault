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
    } else if op != "startup" {
        for id in 1..=db.records().min(limit) {
            let h = db.header_ref(id)?;
            if h.is_deleted() || h.kind() != RecordKind::Game {
                continue;
            }
            count += 1;
            let row = (|| -> cbvault::bridge::Result<String> {
                if op == "pgn" {
                    return Ok(hex(&db.game_pgn_with_options(
                        id,
                        &mut buf,
                        true,
                        cbvault::pgn::PgnOptions { gui_tags: true },
                    )?));
                }
                let g = db.game_with(id, &mut buf, false)?;
                let mut lines = vec![(Vec::<u32>::new(), words(g.moves.iter().copied()))];
                if op == "tree" {
                    db.visit_variations(GameId(u64::from(id)), &mut buf, |path, line| {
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
            match row {
                Ok(s) => writeln!(out, "{id}\t{s}")?,
                Err(e) => writeln!(out, "{id}\t!error:{}", hex(&e.to_string()))?,
            }
        }
    }
    out.flush()?;
    eprintln!("METRICS\t{open_ns}\t{}\t{count}", t.elapsed().as_nanos());
    Ok(())
}
