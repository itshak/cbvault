# v0.3 final testing handoff

The single candidate is `integration/api-v03-combined-candidate`.
Use the exact frozen commit recorded by the test runner, not a floating
branch while tests are in progress. No release or main merge is authorized
by this document.

## Automated gates

Run `scripts/final-acceptance.sh /absolute/report-dir` in a clean worktree
with the pinned Rust toolchain and OpenSpec available. Use an isolated Cargo
target per worktree. Review cross-platform CI (Linux/macOS/Windows), fuzz,
and paired public-corpus jobs on the candidate. Compare combined benchmarks
to fidelity-only 9873e9a, which has the same PGN and annotation corrections.
Historical public PGN digests remain recorded; a changed digest needs explicit
review, and the paired baseline/candidate must still match exactly. Neither
a successful compile nor an old experiment proves cumulative performance.

## Private source acceptance

On the machine with the original licensed databases and reference exports:

```bash
export CBVAULT_TEST_DB="/private/path/Mega Database 2025.cbh"
export CBVAULT_TEST_DB_2CBH="/private/path/Mega Database 2026.2cbh"
export CBVAULT_2CBH_GOLD_PGN="/private/path/mega26_2cbh_export.pgn"
scripts/final-acceptance.sh /private/reports/cbvault-v03 --private
```

The classic oracle requires `test_games.pgn` alongside the classic database.
The native oracle requires the matching independent 3,410,497-game gold PGN.
Do not upload private inputs, per-game differences or private PGN outputs.
The script retains every failure; the classic verifier is expected to return
nonzero until its five previously reported source failures are adjudicated.

Acceptance criteria:

- Full native verification: 11,743,083 records, zero unexplained failures.
- Full classic verification: 11,151,119 records, no new failures; independently
  substantiate IDs 489834, 3079389, 3079410, 7168922, 8076798 as source damage
  or fix the decoder. Compare exact diagnostics across modes/worker counts.
- Native strict gold: complete count, zero unexplained mismatches, no training
  omission exception. Prior 72 differences are not a current passing result.
- Classic gold: 419,385 reference games accounted for, no decode/annotation
  read errors, all nine prior annotation differences resolved or independently
  explained, SAN-only differences proven equivalent by legal move trees.
- Verify structured guiding texts, training and extended metadata with real
  sources; raw-byte retention alone is not complete semantic decoding.
- Test CTG/book and archive workflows as covered by the existing OpenSpec
  changes and corpus gates; no change to their unresolved acceptance status.
- Review public cumulative timings and RSS, including mapped/positioned and
  cancellation behavior. Investigate material regressions before release.
- Do not mark fidelity tasks complete, archive the acceptance change, publish
  crates or merge to main until these gates are satisfied.

## Candidate changes after separate branch evaluation

The final combined tree includes five selected performance improvements and
the fidelity work, with corrections for full-length native Unicode names,
4 GiB annotation offsets, fail-closed classic conversion, game-level and
trailing training/comment placement, and impossible zero-move annotation
positions. The synthetic regressions do not replace the private gold tests.
