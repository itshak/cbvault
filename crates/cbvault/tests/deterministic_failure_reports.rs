//! Both parallel exporters and replayers retain the earliest bounded errors.
use cbvault::pgn::parallel::export_span_report;
use cbvault::replay::verify_parallel;
use cbvault_fixtures::TempDb;
use cbvault_fixtures::classic::{self, Builder, Tok};
use gigachess::Board;

fn classic_fixture() -> TempDb {
    let record = classic::move_record(
        0,
        None,
        None,
        &classic::encode(&Board::startpos(), &[Tok::Mv("e2e4"), Tok::End], 0, false),
    );
    let mut builder = Builder::new();
    for id in 1..=64 {
        let h = builder.game(&record);
        if id % 3 == 0 {
            h[1..5].copy_from_slice(&u32::MAX.to_be_bytes());
        }
    }
    builder.write("bounded-errors-classic")
}

fn v2_fixture() -> TempDb {
    let temp = TempDb::create("bounded-errors-v2");
    let mut builder = cbvault_fixtures::twocbh::Builder::new();
    for id in 1..=64 {
        let at = builder.moves(id, &cbvault_fixtures::twocbh::words(&mut Board::startpos(), "e2e4"));
        builder.game(if id % 3 == 0 { i64::MAX } else { at });
    }
    builder.write_to(&temp);
    temp
}

#[test]
fn earliest_errors_and_successful_pgn_are_independent_of_workers_and_limit() {
    let classic = classic_fixture();
    let v2 = v2_fixture();
    for path in [classic.base().with_extension("cbh"), v2.base().with_extension("2cbh")] {
        // Batch size 1 makes every corrupt record a distinct task. The
        // same batch size across workers keeps batch diagnostics comparable.
        let mut expected = Vec::new();
        let (reference, errors) = export_span_report(&path, &mut expected, 1, 1, 100, 1, 0).unwrap();
        let (verify_reference, verify_errors) = verify_parallel(&path, 1, 1, 100).unwrap();
        assert_eq!(reference.games, 43);
        assert_eq!(reference.failures, 21);
        assert_eq!(verify_reference.failures, 21);
        assert_eq!(errors.len(), 21);
        assert_eq!(verify_errors.len(), 21);
        assert!(reference.peak_writer > 0);
        for threads in [0, 1, 2, 4, 8] {
            for batch in [0, 1, 8, 8192, 8193] {
                for limit in [0, 1, 4, 100] {
                    let mut actual = Vec::new();
                    let (stats, got) = export_span_report(&path, &mut actual, threads, batch, limit, 1, 0).unwrap();
                    assert_eq!(actual, expected);
                    assert_eq!(stats.games, reference.games);
                    assert_eq!(stats.failures, reference.failures);
                    assert_eq!(got, &errors[..limit.min(errors.len())]);
                    let (stats, got) = verify_parallel(&path, threads, batch, limit).unwrap();
                    assert_eq!(stats, verify_reference);
                    assert_eq!(got, &verify_errors[..limit.min(verify_errors.len())]);
                }
            }
        }
    }
}
