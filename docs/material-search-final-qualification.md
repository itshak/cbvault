# Material search acceptance — final public qualification and private receipt summary

## Source status

- Contributor PR #16: f4a804895a71fc91644a2733f7c9a1e6c17e7ee9; original commits preserved.
- Independently private-accepted correction: 97128f54cd9cb2242ff553330d808ddfbb63f6d6.
- Public-qualified optimized Rust implementation: 252ea14d50392a7daf08a700238a60d17b584730.
- Expanded public verification revision: ddc46ac5e387826bbbae6bb37213e40b6b24a14e (identical production Rust source to 252ea14).
- Public CI: https://github.com/itshak/cbvault/actions/runs/47604137390 (success).
- Three-tier public native qualification: https://github.com/itshak/cbvault/actions/runs/47604137379 (all jobs successful).
- Semantic and native extraction contract: docs/material-search-acceptance.md.
- Status: independent private correctness accepted for 97128f5, all public qualification passed for optimized code; final optimized private equivalence/performance gate passed (see final receipt below). No merge or release approval.

## Public scale qualification

All 136 configurations each on smoke and rich tiers, and all 20 focused
million-game configurations, passed. Million-game screen uses four workers,
mapped I/O, three measured repetitions, two formats and ten representative
workloads. All candidate/corrected ordered membership and record/replay/failure
signatures agree. Independent 31-case oracle on 512 contiguous PGN-exported
records per format per tier (186 query comparisons) passed. Full public
backward delta witness audit was performed on 25k and 100k, not on the
entire million-game changed set. At scale, contributor backward count
25456 vs corrected 28282; both corrected implementations agree exactly.
No independent exhaustive witness claim for that larger delta.

Million-game 2CBH, mapped, four workers, median seconds:

| Workload | 0.4.0 | Contributor | Corrected | Optimized |
|---|---:|---:|---:|---:|
| Rare position | 1.257582 | 1.400297 | 1.310524 | 1.282906 |
| Bounded position | .527225 | .570557 | .556251 | .531810 |
| Metadata | .009844 | .010090 | .009814 | .009997 |
| Ending | 1.233266 | 1.227829 | 1.223673 | 1.261462 |
| Rook ending | n/a | 1.838707 | 1.836158 | 1.756209 |
| Backward | n/a | 4.109884* | 1.990927 | 1.898468 |
| Passed + not doubled, length 3 | n/a | 3.532024 | 3.860639 | 1.772249 |
| Signed difference | n/a | 1.714657 | 1.722408 | 1.606754 |
| Total | n/a | 1.475291 | 1.454360 | 1.375160 |
| Combined | n/a | 1.923409 | 1.896910 | 1.889358 |

* Different membership before geometry correction; not equivalent-work timing.
Passed workload: identical 421806 matches in all material-capable revisions;
2.18x faster than corrected baseline. Existing rare position retains ~2%
overhead relative to 0.4.0 at scale; ending also retains modest overhead.
Sub-millisecond absolute metadata differences must not be overinterpreted.
Public performance does not establish private Mega performance for optimized code.

## Independent licensed acceptance (owner-supplied local agent summary)

The local agent reported ACCEPTED for 97128f5 on 2026-12-06: zero confirmed
implementation defects, zero decoding/replay failures, zero unexplained
discrepancies. The full local report, raw licensed results and physical ID
sets have not been transferred to this repository. This is a summary of
the agent's reported evidence, not a new independent execution or exhaustive
commercial-classifier proof. No licensed game contents are included.

- ChessBase '26 26.0.0.0; Mega 2026 11743083 slots, 11740854 live games,
  406 analysis, 1823 guiding text. Seven exact physical-ID query dumps
  completed. Signed difference without Ignore Colours: exact 527090/527090
  under all playable records; two Analysis records explain difference
  with default Games. 
- Rook endings: zero missing, 2425 extra; pawn endings: zero missing,
  4178 extra; difference+ignore: zero missing, 66 extra (all playable).
  The independent agent observed underpromotions in 10/10 sampled rook
  extras, 100/100 stratified pawn-ending extras and all 66 difference
  extras. These support the agent's classification as a ChessBase fast
  booster omission; the sampled cases are not exhaustive proof for all
  rook/pawn extras. No attempt to reproduce that external omission.
- Backward correction: candidate strict superset of contributor, 41791
  extra (ignore colours) and 66933 extra (White only); zero removals.
  50/50 stratified delta cases independently witnessed with python-chess.
  For ignore-colours comparison with ChessBase, missing 85549 -> 58635,
  symmetric difference 174814 -> 162777. Remaining difference attributed
  by local agent to proprietary definition not requiring enemy pawn
  attack on the stop square. Canonical geometric definition remains
  explicit; no claim of exact ChessBase backward equivalence.
- Blocked: ChessBase 90536, CBVault deliberately returns Unsupported
  for Blocked and Not Blocked. Tablebases likewise unsupported.
- Gate A: 22/22 synthetic queries on each CBH and 2CBH; extended
  underpromotion, EP, Chess960, custom FEN, White null, variation and
  record scope tests, 14/14 invalid/unsupported rejections; 82/82 checks
  (41 queries x two I/O modes) over 1239 explicitly mapped licensed records.
- 72 alternating paired benchmark configurations (0.4.0, contributor,
  corrected), 1/4/10 workers, mapped/positioned I/O. Piece-filtered
  isolated-pawn endings 1.77–1.83x speedup with equal membership.
  Residual passed-length3 +7.8–10.9% and Bh7 moves1–40 +2.8–5.3% vs
  respective references were observed on the corrected revision, not
  the optimized one. Positioned peak RSS 6.3–93.3 MB (agent report).
  Public optimized data demonstrate the proposed fix; private measurement
  remains required. Full raw sample/p95 and hashes stay with local agent.

## Historical final-gate assignment (now completed)

The designated local agent should reuse its existing reports and exact
private ID mappings, adding only the optimized 252ea14 build (or ddc46ac
whose production Rust sources are identical). Repeat the prior 72 paired
configurations against 97128f5 with exact membership/diagnostic parity,
and retain 0.4.0 comparisons for old workloads. Prioritize passed length3,
Bh7 1–40, isolated-pawn ending and backward. Do not repeat the seven
ChessBase GUI searches or re-adjudicate known discrepancies unless actual
membership changes. Run the independent 41-query oracle against optimized
code; verify the same frozen database snapshot and zero new errors.
Report medians/p95, raw samples, RSS and exact ordered membership hashes.
Resolve material regressions or semantic differences, not merely hide
them behind aggregate performance. This gate may be conducted in the
local agent's existing authorized private test environment only.

P0/P3 may already work toward shared native predicates using 252ea14 as
public reference, with full private correctness evidence tied to 97128f5.
Convergence is not a dependency of independent material acceptance.
Contributor's future roadmap remains unconfirmed. A separate CBVault
minor release is possible if unified API development takes longer;
owner must approve version, merge and publication. Do not use private
dataset contents in public CI or change other agents' worktrees.



## Final optimized licensed acceptance — 2026-12-06

The owner supplied the designated independent local agent's consolidated
acceptance report for 252ea14d50392a7daf08a700238a60d17b584730. Verdict:
ACCEPTED. This closes the optimized private technical gate. The accepted
Rust source remains exactly 252ea14; no new implementation change is
introduced by this evidence update.

- Licensed Mega Database 2026 (native 2CBH): 11743083 physical records,
  11740854 games, 406 analysis, 1823 text, no deleted records.
- Release binary SHA-256 for optimized arm:
  59b9d4ca40b041f0b71d9d41bf29e9830707f1413b77d3e605cf77b20d868d2f.
- Full-database parity: all 12 reproduction checks (six predicates x
  Games/All playable scope), identical ordered membership and replay
  diagnostics to accepted 97128f5, zero reported replay failures.
- Independent Mega oracle: 82/82 (41 queries x two I/O modes), 1239
  explicitly mapped records. Synthetic oracle: 22/22 each native format;
  bug contrast 4/4; extended special-move/temporal/scope checks 16/16;
  invalid/unsupported 14/14.
- All 72 paired configurations have identical ordered membership and
  replay diagnostics to 97128f5, and 0.4.0 where applicable.
- Read-only integrity: agent verified member sizes and timestamps
  unchanged. This is a metadata integrity check, not a full bytewise
  hash comparison of every licensed member.
- ChessBase discrepancies retain the previously documented explanations;
  no new discrepancies due to optimization. The agent reports zero
  unexplained discrepancies and zero confirmed implementation defects.
  Sampled witnesses remain sampled evidence, not exhaustive commercial
  classifier equivalence.

Local measurements: Apple M1 Max, SSD, three alternating measured runs,
internal search time. Representative median seconds:

| Workload | IO/workers | 97128f5 | 252ea14 |
|---|---|---:|---:|
| Passed length 3 | mapped/4 | 26.544 | 12.438 |
| Passed length 3 | mapped/10 | 13.977 | 7.433 |
| Passed length 3 | positioned/4 | 27.222 | 13.501 |
| Passed length 3 | positioned/10 | 14.539 | 7.361 |
| Rook ending | positioned/10 | 7.378 | 7.097 |
| Pawn ending | positioned/10 | 7.948 | 7.652 |
| Difference ignore colors | positioned/10 | 6.460 | 6.127 |
| Backward pawn ending | mapped/10 | 9.549 | 9.466 |
| Bh7 moves 1–40 | positioned/10 | 6.396 | 5.737 |

Passed length3 has exact 5439269 matches, 1.88–2.13x speedup over
97128f5 in the four measured configurations. Bh7 moves1–40 is faster
than 0.4.0 in all six configurations, though mapped/10 is slightly slower
than 97128f5. Positioned peak RSS 5.6–88.2 MB; mapped 2.15–5.38 GB,
per agent report. Median ratio of optimized/corrected per-configuration
medians across all 72 configurations = 0.9781 (2.19% lower; unweighted,
not an overall application speedup).

Retained residuals: recalculating from the 72 report rows, combined
material+position mapped/10 is 8.531 vs 7.974 s (+7.0%); Bh7 Elo2700
mapped/10 is .097 vs .091 s (+6.6%) against corrected. Against 0.4.0,
metadata positioned/4 is .107 vs .099 s (+8.1%, 8 ms absolute),
Bh7 Elo2700 positioned/10 .116 vs .103 s (+12.6%, 13 ms absolute).
Other timing differences are not zero; the isolated combined mapped/10
regression has an opposite-direction positioned/10 improvement
(9.112 vs 9.741 s). Three samples are insufficient to establish a
population p95 or confidently attribute the differences to scheduling.
No systematic regression identified; retain these cases for convergence
A/B, not a reason to reopen the accepted implementation absent new
reproducible evidence.

Evidence provenance: owner-supplied final local report, including 72
individual timing rows; maintainer checked row count and ratios. The
public record intentionally contains aggregate results only, not
licensed records or raw ID dumps. The raw report uses SHA-256 prefixes
in membership tables; full ordered hashes are reported as verified by
the local agent, not independently recomputed here.

## Decision

Independent PR #16 technical acceptance is complete. The owner has not
authorized integration into main, package publication, API freeze or
production migrations. Contributor future-roadmap response remains
pending, not a correctness blocker. P0/P3 may adopt the exact semantic
reference 252ea14 in isolated native convergence work; maintain shared
contract/implementation boundaries in docs/material-search-acceptance.md.
The standalone release fallback remains available on explicit owner
approval. No new general research phase is required.
