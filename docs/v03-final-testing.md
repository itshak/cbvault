# v0.3 final testing handoff

The latest review branch is `integration/api-v03-release-review`, based on the local validation commit `503416c` (GigaChess 0.2.0).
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

## Local validation report (503416c)

The local agent reported a complete 3,410,497-game native strict gold
comparison with zero unexplained games and zero training-omission exceptions.
The full 11,743,083-record native database also verified with zero failures
in all four mapped/positioned and 1/4-worker configurations. Its raw gold
export was reported byte-identical to the pre-upgrade export with the same
training fixes. The private data and raw reports remain on the Mac; these
are reported results, not independently reproduced on aiserver.

Classic verification retained the five previously reported failures.
The classic 419,385-game comparison reported 407,396 exact matches, 11,980
SAN over-disambiguation-only differences and nine annotation-only differences,
with no decode or annotation-read errors and no other movetext differences.
The acceptance script returned nonzero; no independent source-corruption
evidence or legal-tree adjudication for all classic exceptions accompanied
the report. Do not waive these gates based solely on repeated counts.

The public engine-upgrade comparison on 2e107a2 is recorded in
[the GigaChess upgrade results](v03-gigachess-020-results.md). The review
branch adds documentation and CI selection only to 503416c; it does not
change the validated implementation. Final cross-platform CI is required
on this review tree. The public PGN digest comparisons preceded the
local training-renderer fixes and are not evidence of parity for those
newly changed comments.
