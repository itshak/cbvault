//! Test-only external worker compiled in the pinned upstream Brett checkout.
//! Brett's implementation and chess core remain independent of CBVault.
use brett::chess::{CastlingMode, UciMove};
use brett::{cbh::CbhLibrary, domain::Game, library::GameLibrary, twocbh::TwoCbhLibrary};
use std::io::{self, BufWriter, Write};
use std::time::Instant;

enum Db {
    Classic(CbhLibrary),
    Modern(TwoCbhLibrary),
}
impl Db {
    fn lib(&self) -> &dyn GameLibrary {
        match self {
            Self::Classic(d) => d,
            Self::Modern(d) => d,
        }
    }
    fn id(&self, i: usize) -> Option<u32> {
        match self {
            Self::Classic(d) => d.record_id_for_index(i),
            Self::Modern(d) => d.record_id_for_index(i),
        }
    }
}
fn hex(s: &str) -> String {
    s.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
fn name(s: &str) -> String {
    hex(if s == "?" { "" } else { s })
}
fn word(g: &Game, i: usize) -> anyhow::Result<String> {
    let node = &g.nodes[i];
    let ply = node.mv.as_ref().ok_or_else(|| anyhow::anyhow!("missing move"))?;
    if ply.uci == "0000" {
        return Ok("0000".into());
    }
    let parent = node.parent.ok_or_else(|| anyhow::anyhow!("missing parent"))?;
    let mv = UciMove::from_ascii(ply.uci.as_bytes())?.to_move(&g.nodes[parent].pos)?;
    Ok(mv.to_uci(CastlingMode::Chess960).to_string())
}
fn line(g: &Game, mut i: usize, path: Vec<u32>, all: bool, out: &mut Vec<(Vec<u32>, String)>) -> anyhow::Result<()> {
    let mut moves = Vec::new();
    loop {
        let parent = g.nodes[i].parent.ok_or_else(|| anyhow::anyhow!("missing parent"))?;
        if all {
            // The first node in an alternative has siblings already visited
            // by the parent line; only mainline nodes enumerate alternatives.
            if moves.len() != 0 || path.is_empty() {
                for (j, &other) in g.nodes[parent].children.iter().skip(1).enumerate() {
                    let mut p = path.clone();
                    p.extend([moves.len() as u32, j as u32]);
                    line(g, other, p, all, out)?;
                }
            }
        }
        moves.push(word(g, i)?);
        match g.nodes[i].children.first() {
            Some(&n) => i = n,
            None => break,
        }
    }
    out.push((path, moves.join(",")));
    Ok(())
}
fn tree(g: &Game, all: bool) -> anyhow::Result<String> {
    let mut lines = Vec::new();
    if let Some(&i) = g.nodes[0].children.first() {
        line(g, i, Vec::new(), all, &mut lines)?
    } else {
        lines.push((Vec::new(), String::new()))
    }
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(lines
        .into_iter()
        .map(|(p, m)| format!("{}:{m}", p.iter().map(u32::to_string).collect::<Vec<_>>().join(".")))
        .collect::<Vec<_>>()
        .join(";"))
}
fn main() -> anyhow::Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let op = &a[2];
    let limit: u32 = a[3].parse()?;
    let t = Instant::now();
    let db = if a[1].ends_with(".2cbh") {
        Db::Modern(TwoCbhLibrary::open(&a[1])?)
    } else {
        Db::Classic(CbhLibrary::open(&a[1])?)
    };
    let open_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    let mut out = BufWriter::new(io::stdout().lock());
    let mut count = 0u64;
    if op != "startup" {
        for i in 0..db.lib().len() {
            let id = db.id(i).ok_or_else(|| anyhow::anyhow!("missing record identity"))?;
            if id > limit {
                break;
            }
            let meta = db.lib().game_record_meta(i);
            if meta.deleted {
                continue;
            }
            count += 1;
            if op == "headers" {
                let h = db.lib().game_headers(i);
                let tag = |k: &str| h.iter().find(|(key, _)| key.as_str() == k).map(|(_, v)| v.as_str()).unwrap_or("");
                let values = ["White", "Black", "Event", "Site", "Annotator", "Source"]
                    .iter()
                    .map(|k| name(tag(k)))
                    .collect::<Vec<_>>();
                let date = tag("Date");
                let result = tag("Result");
                writeln!(
                    out,
                    "{id}\t{}\t{}\t{}\t{}\t{}",
                    values.join("\t"),
                    if date.is_empty() { "????.??.??" } else { date },
                    if result.is_empty() { "*" } else { result },
                    meta.white_elo,
                    meta.black_elo
                )?;
            } else {
                let row = db.lib().load(i).and_then(|g| {
                    if !g.errors.is_empty() {
                        anyhow::bail!("{}", g.errors.join("; "))
                    }
                    tree(&g, op == "tree")
                });
                match row {
                    Ok(s) => writeln!(out, "{id}\t{s}")?,
                    Err(e) => writeln!(out, "{id}\t!error:{}", hex(&e.to_string()))?,
                }
            }
        }
    }
    out.flush()?;
    eprintln!("METRICS\t{open_ns}\t{}\t{count}", t.elapsed().as_nanos());
    Ok(())
}
