# CBVault final performance remediation — 2026-12-09

The owner requires no supported regression in any native workload. These
experiments retain full validation, native fidelity and all original gates.
No candidate is released or merged on an isolated speedup. All builds, tests
and measurements use hosted GitHub Actions; aiserver is used for source editing
and artifact inspection only.

## Independent review and selected baseline

Reviewer checkpoint 5dbbce7 retains F05 as a release blocker; it independently
passed the corrected common contract integration at CBVault f172827.
The original native reference is e2106f6, and the consolidation comparison
uses a3b1da7. Preserve both. The rejected 9c858ba projection produced six
failed consolidated jobs. Do not select it.

## One-variable attribution

Classic matched attribution [48236900746](https://github.com/itshak/cbvault/actions/runs/48236900746)
passed both diagnostic jobs. P=f172827, B=9c858ba, C=ordinary classic sink,
D=original classic frame access, F=original name decoder. On the rich corpus,
P/A full retrieval 0.98228 CI [0.98071,0.98383], D/A 0.96398
[0.96133,0.96542]; smoke P/A 0.97944, D/A 0.97612
[0.97446,0.97701]. The observed stage differences include whole-program
code layout effects; not all can be attributed to the edited function.
Arm B is not selected. The old frame access is isolated at 2503c3c
([consolidation](https://github.com/itshak/cbvault/actions/runs/48247747972),
[original](https://github.com/itshak/cbvault/actions/runs/48247751838)).
Original native standard classic random-moves still flags CI
[1.002367,1.023875]. Retain the negative receipt.

## Active alternatives

- **Mapped classic scans** 5af96f1a5c4f6d6a0bb78cdc82a3349004f55048:
  mapped header references instead of owned header copies; exact match
  count preallocates result vectors; mapped names avoid positioned branch,
  positioned mode unchanged. [48247982290](https://github.com/itshak/cbvault/actions/runs/48247982290)
  smoke 4824 and standard 19471 passed. Standard classic broad 1/4 worker
  B/A 0.84617/0.87254; selective 1/4 0.65540/0.69413. Alloc calls
  1370→136, 1595→189, 956→138, 1183→191. Exact output and mapped/positioned
  parity; full qualification pending.
- **Modern packed projection** 422a4cc5ba5f8c15a9756da29d9cc7c8db5ebb02:
  generates 32-bit descriptor from the authoritative move table; checked
  role and capture bitboards, prepacked moves2. Exhaustive 65,536-word
  differential test on five boards. [48247696128](https://github.com/itshak/cbvault/actions/runs/48247696128)
  correctness jobs 10/10, all eight performance jobs fail allocation gates.
  Modern random retrieval rich 19471 B/A 0.88724 CI [0.88498,0.89775],
  smoke 19471 0.90615 CI [0.90379,0.91260], smoke 4824 0.96139
  CI [0.95984,0.96531]. The runtime table adds one allocation; it is rejected.
  Superseded original run 48247700241 canceled after retaining adverse jobs.
- **Static modern projection** 22ad6d55eb1689882bc71dae1fc95f1da33d8d49:
  deterministic build-time table generated using existing wire enumeration,
  no new runtime heap initialization. All normal generated words independently
  checked against actual GigaChess Move::new. Special and inconsistent words
  retain reference error path; ordinary castling directly decodes its known
  index. Earlier c9ccde1 lint failed on manual parity; corrected using
  MSRV-compatible is_multiple_of, superseded jobs canceled. Current
  [consolidated](https://github.com/itshak/cbvault/actions/runs/48248785619)
  and [original](https://github.com/itshak/cbvault/actions/runs/48248790039)
  pending. Cold-read allocation and complete latency gates must pass.
- **Classic compact delta** 46e3fb136f281c62c6e1e643d0aac81971ad9654:
  captures required source/target piece facts before each checked move,
  applies only after legal transition, avoids per-ply whole-board copy.
  Original implementation retained as differential test oracle. Hosted
  [48248631301](https://github.com/itshak/cbvault/actions/runs/48248631301)
  correctness 10/10, rich 4824 classic random-moves flags CI
  [1.002546,1.014645]. Do not accept as-is. Original [48248635248](https://github.com/itshak/cbvault/actions/runs/48248635248)
  pending.
- **Classic slot reuse** f6a6874ec30b8571f7ccfcca0472ca790cffc673:
  compact move decoder supplies existing piece ordinal, board confirms
  exact role/color; update uses verified slot, otherwise original search.
  Full legality and piece-list checks remain. Differential all legal
  transitions from randomized trajectories with correct/incorrect hints.
  [48249926648](https://github.com/itshak/cbvault/actions/runs/48249926648)
  targeted qualification pending; must pass full suites before selection.
- **Predicate-free position replay** ab1d5fa24766f21bdd2c56f83110f4743c590f98:
  monomorphized early-stop mode selected once per query, no per-ply dynamic
  predicate/checkers demand in ordinary key search. No changes to checked
  transitions, provisional-hit rollback or cancellation. Test compares
  explicit Continue callback and no-predicate output/stats.
  [48249463980](https://github.com/itshak/cbvault/actions/runs/48249463980)
  targeted original replay and strict workspace correctness pending.

Parallel maintainer experiments 7b4d365 (measured classic frame plus count)
and 03b78a1 (different packed modern projection) are independent and must
not be overwritten. Compare exact results before consolidation. Our
static variant avoids runtime allocation by construction; the competing
packed variant uses a separate runtime table and exact piece-code checks.

## Acceptance

Select only individually supported changes; combine in one new worktree
and rerun full original/consolidation matrices with all cells, output
fingerprints, tail metrics and allocation gates unchanged. Preserve failed
evidence, A/A drift, and intervals spanning parity. Inconclusive is not
proof of equivalence. Record final exact commits, run IDs and artifact hashes.
Do not publish CBVault or change the common contract to compensate for a
native performance failure. No final qualification or release yet.
