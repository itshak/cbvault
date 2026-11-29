# v0.3 cumulative performance candidate

Baseline: c69c55c. Separate from the fidelity-review branch until paired
performance and correctness gates finish. All twelve latest experimental
workflow runs completed successfully after the mainline-cache fixture fix.
A passing correctness benchmark does not automatically establish a speedup.

Selected:

| Experiment | Paired run | Evidence |
|---|---|---|
| Native entity scratch | 46229521581 | Scale positioned keyed conversion 1.076x (1 worker), 1.084x (4); allocations 30,887,000 to 192,549 at 1 worker. Standard positioned PGN 1-worker 0.967x, monitor cumulatively. |
| Sequential header reuse | 46229855437 | Positioned native full stream 1.082–1.084x across three tiers; classic 1.015–1.022x. Short cancellation timing variable. |
| Mainline cache policy | 46232168866 | Extreme native mapped keyed conversion 1.081–1.105x, standard classic positioned 4-worker 0.974x. No variation validation skipped. |
| Packed pawn slots | 46233442723 | All 48 classic paired comparisons faster; 1.003–1.178x. |
| Random game scratch, warmed | 46228559666 | 8192 random IDs; scale classic positioned moves allocations 16,772 to 483, annotated PGN 32,862 to 16,573; wall time broadly neutral across all three tiers. |

Not selected: prepared board replay (46231230617 standard mapped single-worker
keyed conversion 0.947x); classic move facts (46233070689 standard regressions);
classic compact descriptors (46233892956 mixed/neutral); geometry
(46234825637 standard mapped 4-worker keyed conversion 0.926x); native
direct bitboard validation (46235137404 standard mapped 1-worker keyed
conversion 0.958x); native packed table (46235483589 standard mostly neutral);
compact conversion rows (46232258427 smaller memory but standard positioned
cancellation 0.905x; revisit with more stable cancellation measurements).

Random-access merge preserves the shared native frame decode helper for
streamed read-ahead, restores scratch before returning errors and keeps
entity scratch independently. Cumulative CI and paired comparisons against
c69c55c must pass before integrating. No proprietary corpora are used in CI.

## Combined candidate

The combined branch retains both fidelity and performance histories, including
full-length Unicode PGN metadata (no classic fixed-size truncation). Its
paired workflows compare against fidelity-only a362868, avoiding attribution
of rendering changes to performance. The original performance-only candidate
still compares against c69c55c. Private gold and cumulative regression gates
remain open. A clean merge is not release acceptance.
