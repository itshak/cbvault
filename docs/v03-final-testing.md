# v0.3 final testing handoff

The current qualification branch is `integration/api-v03-board96-final`, based on `ad5d9d4` (GigaChess 0.3.0) and the prior private validation commit `cb71216` (GigaChess 0.2.0).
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

## Classic fidelity closure (`release/v0.3-final-validation`)

1. **Classic `gold_pgn --cbh` semantic verification (`419,385` games, `53,179` annotated)**:
   - Extended `crates/cbvault/examples/gold_pgn.rs` with
     `verify_semantic_tree_equivalence` using `gigachess::Board` and
     `gigachess::san::san_to_move`, plus synthetic positive and adversarial
     rejection unit tests (`cargo test --locked --release -p cbvault --example gold_pgn`).
   - Verified `407,396` exact matches, `11,980` board-verified SAN
     over-disambiguation equivalences (identical start position, variation
     nesting, `Result`, resolved legal `Move`, null moves, NAGs, and comments),
     and `9` audited + board-verified annotation equivalences (`0`
     `semantic_failed`, `0` decode errors, `0` annotation read errors):
     - `3` raw CP1252 figurine leaks in ChessBase's export (`§¬¤¦` vs `cbvault`'s
       valid ChessBase PUA figurines; games `32733`, `32762`, `32774`);
     - `2` standalone diagram bytes `0x04` (ChessBase's export leaked literal
       `\u{0004}` where `cbvault` emits `[#]`; games `103922`, `131472`);
     - `1` unlabeled `lang=0` (`ANY`) CP1251 Russian comment decoded by `cbvault`
       as CP1252 (`77890`);
     - `3` identical multilingual comments emitted in different language order
       (`218450`, `254237`, `301759`, `26` segment comparisons).
2. **Classic `verify` 5 source-damaged records (`11,151,119` records)**:
   - The local agent reported these five physical records and diagnostics.
     The observed missing/truncated structure or repeated prefix supports
     source damage in several cases; an unsupported mode alone does not
     independently establish corruption:
     - `489834`: `.cbg` `0x04c5d034` (`head4=0a000005`, `mode=10`, no `0x40`
       start-position flag, `5` bytes total / `1`-byte body `0x91`);
     - `3079389`: `.cbg` `0x13bcb053` (`head4=00000095`, `149` bytes); its own
       record prefix (`00000095 ffbc0d3841caa451...`) is spliced into its tail
       near byte 105, causing `move 108: no Queen number 2`;
     - `3079410`: `.cbg` `0x13bcbcf3` (`head4=0100009e`, unsupported `mode=1`,
       `158` bytes);
     - `7168922`: `.cbg` `0x2e3e3164` (`head4=00000042`, `66` bytes); move stream
       ends at byte 62 without tree termination (`move 63: tree not terminated`);
     - `8076798`: `.cbg` `0x351b90c9` (`head4=01000004`, unsupported `mode=1`,
       `4` bytes total / `0`-byte body).
   - `scripts/final-acceptance.sh` continues to run `cbvault verify` unmodified
     and checks that any nonzero classic `verify` exit contains strictly these
     5 known source-damaged record IDs.


## Board96 dependency qualification

The next candidate starts from private-validation commit cb71216, upgrading
GigaChess 0.2.0 to the published 0.3.0 (same production source as 0.2.1).
The previously passed private gold reports apply to cb71216, not this
dependency upgrade. Repeat the acceptance script with the same private
databases and independent exports. Public paired workflows compare directly
against cb71216, including the same training rendering fixes.

### Final Board96 qualification gates

- 442 public tests/doctests passed, 0 failed, 2 ignored at ad5d9d4.
- Linux/macOS/Windows, fuzz and other CI checks passed at ad5d9d4
  ([run 46300295149](https://github.com/itshak/cbvault/actions/runs/46300295149)).
- Full CTG verification and paired probes passed
  ([run 46300295246](https://github.com/itshak/cbvault/actions/runs/46300295246)).
  Both decoded 85,834,993 entries and 87,463,673 moves, with all children
  found and no unexplained differences.
- The public paired database benchmark run 46300295235 must finish.
- The final qualification branch hardens the private acceptance script
  to require the entire reported Mega record/game/ply counts, matching
  diagnostics across all four worker/I/O combinations, and all 419,385
  classic gold games actually compared. The five known classic failures
  are not hidden from the CLI; the gate accepts only the expected
  reference counts and diagnostics, not arbitrary databases.
- The local report recorded 11,151,119 classic records (an earlier
  documentation line incorrectly said 11,151,120). If a new run differs,
  investigate the actual JSON rather than relaxing the count.
- Private acceptance is not yet established for GigaChess 0.3.0; the
  Mac is unavailable to the server agent. Re-run the private script on
  the final qualification commit. Do not publish before reviewing it.

Known limitations must remain visible: the unlabeled CP1251 comment is
byte-reconcilable, not identical displayed text; modes 1 and 10 with
the reported anomalous payloads remain explicit unsupported/invalid
record failures. The previous local verdict accepted these as documented
exceptions for that dataset, not universal format compatibility.
