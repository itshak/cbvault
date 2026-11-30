# v0.3.0 release validation and limitations

Release decision (2026-11-30): the maintainer explicitly directed publication rather than another local testing cycle. The release uses the Rust source from `f7822cd15847ce0ebd1dcd5cd026e47ca8e44113` with acceptance-tool hardening from `1d49d22` and documentation only. This decision does not mark unexecuted or failed OpenSpec gates passed.

## Public evidence

- [CI 46332645439](https://github.com/itshak/cbvault/actions/runs/46332645439): all nine jobs passed; Linux full 240 generated checks and eight resource groups, macOS and Windows 80 smoke checks each (41 measured repetitions); exact generated membership checks and all functional jobs.
- Consolidated `0e5fcbc` previously passed the complete local 240-check matrix and eight resource groups. Its hosted macOS attempts failed different p95 workloads, despite faster medians; both attempts are retained as evidence.
- The final no-match optimization passed 12/12 query integration tests and release workspace Clippy. Initial direct comparison to `0e5fcbc` passed 221/264 timing gates, with zero reported correctness mismatches; controlled rechecks passed 69/73, and two of ten same-binary controls failed timing thresholds. Local full A/B/C matrix passed 238/240 and eight resource groups. A 21-repetition repeat showed additional p95 failures; do not claim local performance acceptance without qualification. No thresholds were relaxed.
- Private manifest checker hardening passed seven generated-only negative-control test groups.

## Private evidence (preceding Rust revision 0e5fcbc)

The local Apple M1 Max agent reported: all eight Mega 2025/2026 verifier runs, 25/25 real tests, 419,385 classic gold PGN games and 3,410,497 native gold PGN games with zero unexplained differences, six CTG checks and two CBV archive checks passed. Exact ordered IDs agreed for 58/58 mapped/positioned comparisons; 56/58 original-PR comparisons agreed, with two intentional Unicode fixes. Real performance passed 124/126 initially and both failed cases passed controlled 20-repetition rechecks. Reported full-ID RSS decreased by approximately 41–43 MiB; page heap and cancellation passed. The local synthetic run passed 238/240 with two p95 failures. These figures describe the reported private testing of the preceding revision, not a new run on the final release source.

## Remaining verification

The full 74-case independent ChessBase membership manifest has not been produced because the Windows ChessBase environment was unavailable. A source fingerprint skeleton and independent partial PGN membership checks exist, but cannot establish full ChessBase query parity. Classic time-control remains unsupported; other uncertain query semantics are documented in [search.md](search.md). The maintainer chose to release despite the outstanding manifest, remaining local timing failures and lack of a complete private rerun on the last Rust revision. The active OpenSpec change is retained rather than archived as fully accepted. No commercial data or private reference memberships are distributed.
