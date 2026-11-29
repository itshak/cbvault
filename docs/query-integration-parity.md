# PR #9 integration parity ledger

Original author: Tulio Vianna (tuliovianna-lab), original PR head
`4cd5bb5cf8963799debacb8ca52d3e38f1823929`. Original commits imported with
author preserved as `00ef9a3` and `6041d97` after correcting mistaken
maintainer identity across branches. Baseline B changed identity only:
`2d15c7c` → `e823067c7665ad5270036ac9c5528031ad24c3cd`.
All source trees are unchanged by that history rewrite. Original PR A remains
the comparison baseline (GigaChess 0.1.10); B/C use GigaChess 0.3.0.

| Contributor capability | Integrated contract / evidence |
|---|---|
| Player surname, forename; prefix/contains/exact | Original shared_checks; canonical cached field reader; decomposed Latin accent test |
| Ignore colours, wins-only | Original shared_checks; exact original behavior; private ChessBase oracle pending |
| Tournament title/place, annotator | Original shared_checks; native annotators use player identity |
| Date including partial bounds, ECO subcodes, moves | Original shared_checks; invalid calendar/range validation |
| Elo one/both/average/difference | Original shared_checks; missing ratings do not match numeric ranges; exact half-point average; independent ChessBase semantics pending |
| Result boxes | Original shared_checks; OR within scores and endings; AND across groups retained, CLI help corrected |
| Mate/stalemate/check | Native final mainline replay; fool's mate, non-mate and cancellation tests; custom Chess960 setup, positive check/stalemate/mate, unreadable record fixtures added |
| Guiding text | Original classic fixture; date/extra supported; incompatible criteria explicitly rejected; native guiding text and date test added |
| Any text and negation | Original shared_checks; source uses canonical SOURCE, not unrelated GAME_TAG. Synthetic source/tag collision and large signed ID tests added; independent source membership oracle pending |
| Time control | Original native fixture; classic unsupported unchanged; inferred classical classification remains unverified |
| extra Filter, ranges, threads | Original shared_checks plus stream/page/range/read-mode tests |
| Ordered IDs and diagnostics | Original tests plus cancellation/plan tests |
| CLI listing, JSON, PGN | Original CLI tests retained; metadata-only listing, exact count with bounded list, error on invalid options or partial export, safe output, ID-only listing for local oracle |
| Original docs and benchmark | Retained, labeled original; paired exact-ID generated harness added |

Canonical Unicode normalization and cancellable page reads are implemented; remaining malformed/setup cases, timed concurrency,
full paired workloads and RSS,
and real ChessBase membership are outstanding. No release or archival until
the corresponding OpenSpec gates are met. This ledger is implementation
coverage, not a claim of complete ChessBase parity.

### Bridge optimization follow-up

The first expanded generated run passed 156/156 equivalent A comparisons
and 39/48 equivalent B comparisons. The 36 remaining A cases were explicitly
unsupported by the original classic positioned reader; candidate exact-ID
checks passed. The B failures motivated specializing all-game and minimum-Elo
predicates outside the record loop, decoding only fields needed by a filter,
and passing concrete native headers directly through the shared Head contract.
A local paired rerun of all 48 B comparisons (20k, 100k, 1M; both formats and
I/O modes; 1/4 workers; 2 warmups, 7 samples) passed every existing median
and p95 threshold with unchanged exact ID fingerprints. Full A and
cross-platform revalidation and private acceptance are still required.

### Simple-predicate and scheduling follow-up

Candidate 6819e05 passed 198/204 equivalent comparisons, with six timing
failures (four A classic all/Elo and two B native positioned ID cases).
All generated correctness and eight resource groups passed. The follow-up
uses the same specialized bridge traversal for exactly equivalent simple
Game Data predicates, excludes missing ratings even for nonpositive lower
bounds, removes per-chunk result allocation for serial materialization,
reserves the exact final ID capacity for parallel bridge scans, and
amortizes scheduling only on the uncancellable materializing path.
The streaming and bounded page paths retain their prior resource budgets.

A focused local experiment covering all six previous failures, separately
with seven and twenty-one measured paired samples and two warmups, passed
12/12 timing comparisons and exact result checks. This is diagnostic
evidence, not a substitute for the complete frozen-candidate benchmark
matrix or private acceptance. Thresholds are unchanged.
