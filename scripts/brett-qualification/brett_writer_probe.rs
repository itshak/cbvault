//! Generated fixtures only. Never point this at an existing database.
use brett::{
    cbh,
    domain::{Game, parse_pgn},
    twocbh,
};
use std::path::Path;

const PLAIN: &str = r#"[Event "Synthetic Event"]
[Site "Synthetic Site"]
[Date "2026.01.02"]
[Round "3"]
[White "Müller, Zoë"]
[Black "Łódź, Jan"]
[Annotator "Synthetic Reviewer"]
[WhiteElo "2400"]
[BlackElo "2300"]
[Result "*"]

1. e4 e5 (1... c5 2. Nf3) 2. Nf3 Nc6 *
"#;
const RICH: &str = r#"[Event "Synthetic Rich"]
[White "Alpha"]
[Black "Beta"]
[Result "*"]

1. e4 $1 {Original synthetic comment [%clk 0:03:00] [%eval 0.20] [%cal Ge2e4]} e5 (1... c5 {Original branch comment}) *
"#;
const CHESS960: &str = r#"[Event "Synthetic 960"]
[White "Alpha"]
[Black "Beta"]
[Variant "Chess960"]
[SetUp "1"]
[FEN "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"]
[Result "*"]

1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. O-O *
"#;
fn one(s: &str) -> anyhow::Result<Game> {
    let mut g = parse_pgn(s.as_bytes())?;
    anyhow::ensure!(g.len() == 1 && g[0].errors.is_empty(), "invalid generated test game");
    Ok(g.remove(0))
}
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let dir = Path::new(&args[1]);
    std::fs::create_dir(dir)?; // refuses existing directory
    let plain = one(PLAIN)?;
    for mode in [0, 4, 5] {
        cbh::write_database_with_options(
            &dir.join(format!("classic-{mode}.cbh")),
            cbh::CbhWriteOptions { mode: Some(mode), force_wide: true, ..Default::default() },
            [Ok(plain.clone())],
        )?;
    }
    cbh::write_database_with_options(
        &dir.join("classic-10.cbh"),
        cbh::CbhWriteOptions { mode: Some(10), ..Default::default() },
        [Ok(one(CHESS960)?)],
    )?;
    cbh::write_database(&dir.join("classic-rich.cbh"), [Ok(one(RICH)?)])?;
    twocbh::write_database(&dir.join("modern.2cbh"), [Ok(plain.clone()), Ok(one(CHESS960)?)])?;
    let rich = one(RICH)?;
    let rejected = dir.join("rejected.2cbh");
    anyhow::ensure!(twocbh::write_database(&rejected, [Ok(rich.clone())]).is_err(), "native rich writing must reject");
    anyhow::ensure!(!twocbh::existing_companion_files(&rejected).iter().any(|p| p.exists()), "partial rejected output");
    twocbh::write_database_with_options(
        &dir.join("sidecar.2cbh"),
        twocbh::TwoCbhWriteOptions { write_brett_annotations_sidecar: true, ..Default::default() },
        [Ok(rich)],
    )?;
    let existing = dir.join("classic-0.cbh");
    let before = cbh::existing_companion_files(&existing)
        .into_iter()
        .map(|p| Ok((p.clone(), std::fs::read(p)?)))
        .collect::<anyhow::Result<Vec<_>>>()?;
    anyhow::ensure!(
        cbh::write_database(&existing, [Ok(plain), Err(anyhow::anyhow!("synthetic interrupted input"))]).is_err(),
        "iterator failure expected"
    );
    for (p, bytes) in before {
        anyhow::ensure!(std::fs::read(p)? == bytes, "input failure changed target")
    }
    println!("writer fixtures and refusal/iterator failure checks completed");
    Ok(())
}
