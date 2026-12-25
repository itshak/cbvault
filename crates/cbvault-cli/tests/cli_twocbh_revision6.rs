//! Real CLI coverage for the batch readers, with read policies in child
//! processes so there is no mutation of the test runner's environment.

use std::process::{Command, Output};

use cbvault::bridge::{Database, GameBuf, ReadMode};
use cbvault_fixtures::{TempDb, twocbh};
use twocbh::{QUOTATION_BATCH_GAMES, QUOTATION_FOLLOWUP};

fn cli(action: &str, db: &TempDb, workers: &str, positioned: bool) -> Output {
    let path = db.path(".2cbh");
    let mut command = Command::new(env!("CARGO_BIN_EXE_cbvault"));
    command.env_remove("CBVAULT_NO_MMAP").arg(action).arg(path).args([
        "--threads",
        workers,
        "--batch-size",
        "2",
        "--json",
    ]);
    if positioned {
        command.arg("--no-mmap");
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{command:?}: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

#[test]
fn batch_verify_and_pgn_agree_across_revisions_workers_and_read_modes() {
    let v5 = twocbh::quotation_batch_fixture("cli-revision-5", false);
    let v6 = twocbh::quotation_batch_fixture("cli-revision-6", true);
    // Build the oracle by exporting each game in-order via the sequential API.
    let database = Database::open_with_mode(v5.path(".2cbh"), ReadMode::MappedPreferred).unwrap();
    let mut buf = GameBuf::new();
    buf.set_wants(false, true);
    let expected: String = (1..=QUOTATION_BATCH_GAMES).map(|id| database.game_pgn(id, &mut buf).unwrap()).collect();
    assert!(expected.contains("QuotedWhite,A-QuotedBlack,B"));
    assert!(expected.contains(QUOTATION_FOLLOWUP));

    for (revision, db) in [(5, &v5), (6, &v6)] {
        for positioned in [false, true] {
            for workers in ["1", "3"] {
                let verified = cli("verify", db, workers, positioned);
                let report = String::from_utf8(verified.stdout).unwrap();
                assert!(report.contains(&format!("\"records\":{QUOTATION_BATCH_GAMES},")), "{report}");
                assert!(report.contains(&format!("\"games\":{QUOTATION_BATCH_GAMES},")), "{report}");
                assert!(report.contains("\"failed\":0,"), "{report}");

                let pgn = cli("pgn", db, workers, positioned);
                assert_eq!(
                    String::from_utf8(pgn.stdout).unwrap(),
                    expected,
                    "revision {revision}, {workers} workers, positioned = {positioned}"
                );
            }
        }
    }
}
