# PR #16 material semantics and native convergence handoff

Status: public implementation qualification passed at
252ea14d50392a7daf08a700238a60d17b584730. Independent licensed-data gate and
owner release approval remain open. This document is not a new public API.

## Source and evidence

- CBVault production baseline: 09326bbcd8232ac766ff0d5530d38267db956930.
- Contributor: f4a804895a71fc91644a2733f7c9a1e6c17e7ee9 (both original commits retained).
- Corrected reference: 97128f54cd9cb2242ff553330d808ddfbb63f6d6.
- Optimized public-qualified implementation: 252ea14d50392a7daf08a700238a60d17b584730.
- CI: https://github.com/itshak/cbvault/actions/runs/47601678592
- Native qualification: https://github.com/itshak/cbvault/actions/runs/47601678439
- Archived public receipts: benchmarks/material-search/evidence/47601678439/
- Expanded 31-case PGN oracle and bounded million-game screen: ddc46ac;
  separate workflow results pending at time of writing.

Two public tiers (25k, 100k), each 136 workload/format/IO/worker combinations,
five measured samples after a warmup. Candidate and corrected reference have
identical ordered membership and replay/failure/record counters in all 272
rows. All four 512-game independent PGN slices pass 22 queries. The oracle
uses independent coordinate arithmetic and python-chess replay, not the
production bitboard primitives. Rust fixtures cover both native generations,
special moves, variations, record scope, persistence and corrupt suffixes.
Generated pawn tests cover 8192 masks (4096 pairs x two orientations),
all 32 subsets of five facts, and inverted nonempty subsets (516096 assertions).
No private data is represented in the public receipts.

## Canonical current predicate contract

Count is inclusive signed i8 min/max; omitted box is unconstrained. Text
open endpoints use i8::MIN/MAX. Nonnegative absolute count ranges are
validated (MIN sentinel allowed as open minimum); difference Black ranges
may be signed. Per-side roles Q,R,B,N,P; M=B+N; T=1+Q+R+B+N on legal boards,
NOT pawn count or weighted material value. from_board sets exact Q/R/B/N/P
for both sides, not square identity. Counts outside physical reach may simply
yield no match; validation is not a chess feasibility solver.

- Absolute: compare both sides to their boxes.
- Difference: White absolute; Black boxes compare assigned Black minus
  assigned White, including M and T.
- Total: White count boxes compare sum of both sides; Black count boxes
  ignored (well-formed ranges still required). Pawn flags stay side-specific.
- Ignore colours: try direct assignment OR swapped side assignment, with
  every side-specific count and pawn condition satisfied together. Geometry
  uses each actual side's forward direction. No orientation coupling to
  metadata name swaps or Position mirror selection. In persistence, the
  satisfying orientation can change between consecutive positions.
- Total+Difference invalid; opposite/even, symmetric/not-symmetric,
  both/one-wing conflicts invalid. Zero Length/Last invalid. Repeated
  fields in one material or pawn specification invalid.
- Tablebases, Blocked, Not Blocked return Unsupported; do not infer meaning.

Pawn flags: None unconstrained; true means at least one qualifying pawn of
assigned side; false means none. Multiple flags can be witnessed by different
pawns in the same board. Doubled: more than one friendly pawn on a file.
Passed: no enemy pawn strictly ahead on own or adjacent file. Connected:
any friendly pawn on an adjacent file, regardless of rank. Isolated:
none on adjacent files. Backward: no friendly pawn on adjacent file at same
rank or behind, and next forward square attacked by an enemy pawn.
Isolated pawns may qualify. No requirement that the advance square is empty;
this is the explicitly documented geometric predicate, not a complete
positional evaluation or verified commercial classifier. Zero pawns gives
false for all positive flags and true for all negated flags.

Opposite/even bishops: exactly one bishop on each side, different/same square
colour. Good/bad: at least one bishop of a side with strict majority of own
pawns off/on its square colour and strict majority of enemy pawns on/off that
colour respectively. Ties or absent pawns cannot establish a strict majority.
Both good and bad flags require opposite sides to satisfy the respective
classification (not two bishops of one side). These are documented
approximations; no commercial classifier equivalence claimed.

Symmetric: equal pawn counts by file across sides (not square equality).
Pawnless positions are symmetric. Both wings: any pawn on each half a-d,
e-h. One wing: nonempty pawn set on exactly one half. Negation of both wings
is not identical to one wing on pawnless positions.

## Record and temporal semantics

Let H(g) be eligible live record plus compiled header/metadata predicates.
Let P(g) be existence of a fragment persistence run on an eligible line
(mainline by default, optional branches). Let M(g) be existence of a material
persistence run on the mainline only. Let E(g) be accepted final mainline
classification (mate, stalemate, check; requested ending alternatives OR).
An absent predicate is true. Current result is H(g) AND P(g) AND M(g) AND E(g).

Material subconditions are conjunctive on the same board. P and M are NOT
required to hold on the same board, nor to have overlapping windows.
Metadata is record-level; ending is final mainline, independent of both
existential witnesses. A variation can satisfy P but never M or E. A future
same-position predicate must be explicit and must not reinterpret this API.
When Position and Material coexist their numbering policies must agree,
but their windows and persistence lengths are independent.

Material window labels 1..=Last, default Last=999, Length=1. Initial board
counts if its label is inside the window. Each later board is labelled with
the number of the move just played; fullmove advances after Black only.
Relative starts at 1 preserving initial side to move; FEN starts at the
initial fullmove label. Null moves count as positions and obey the same
numbering. A consecutive run resets on any failed or out-of-window position.
Promotion can increase nonpawn counts, so conservative hopelessness allows
all remaining pawns to promote. No variation rescues mainline material failure.
Default record scope Games; Analysis and GamesAndAnalysis explicitly opt in.
Deleted records and guiding texts are excluded from playable searches.
Cancellation is an incomplete result, not an empty complete match set;
unreadable required replay increments failed, not a match. Successful
early termination need not decode irrelevant corrupt suffixes.

Regression fixture references (all under crates/cbvault/tests):
- query_material.rs: starting board, count transitions, temporal windows,
  independent page witnesses (P8/P8 at start, Pd5 later), cancellation,
  incompatible numbering.
- query_position.rs: both native formats, en passant and all promotion roles,
  custom starts, null moves, Chess960, record scope, corrupt first/suffix,
  material_remains_mainline_only_when_fragment_searches_variations.
- query/material.rs: pawn coordinate oracle, backward distant-file regression,
  signed/open validation, total/color swap, bishop and wing controls.
- scripts/bench-corpus/material-oracle.py: independent PGN evaluation and exact
  changed backward ID witness export; explicit private ID mapping required.

## Native performance qualification

Median of paired candidate/reference median ratios across eight execution
configurations (two formats, mapped/positioned IO, 1/4 workers), rich tier:

| Workload | Candidate/original | Candidate/corrected |
|---|---:|---:|
| Rook | .963 | .974 |
| Pawn ending | .963 | .975 |
| Backward | .517* | .970 |
| Passed + not doubled, length 3 | .530 | .492 |
| Signed difference | .957 | .963 |
| Total | .946 | .969 |
| Combined position/material | .987 | 1.001 |
| Early window | .996 | .987 |
| Symmetry | .982 | .984 |

* Original backward membership is different: no equivalent-work speedup
claim against it. Corrected comparison has exact equality.
Relative to 0.4.0, rich-tier existing position medians are 0.992 start,
1.012 rare, 1.010 window, 1.018 mirror/persistence, 1.008 combined metadata,
1.000 ending+position. Metadata-only 1.009; ending-only 1.014.
Residual small timing differences remain visible; no claim of literally
zero regression. Original 3–4% consistent position overhead and 8.7%
passed-pawn overhead were addressed by static replay specialization and
board-wide requested-fact evaluation. Passed-pawn workload is ~2.03x faster
than corrected reference, with identical results. Absolute CPU attribution
requires a separate profile; do not infer it solely from these A/B timings.

Backward changed membership: smoke 621->679, rich 2413->2637, zero removals;
58/224 added records respectively have independently replayed FEN/ply
witnesses in EACH format. Exact set fingerprints and witnesses archived.
This proves the original distant same-rank pawn suppression defect under
canonical geometry, not ChessBase commercial membership equivalence.

## P0 extraction recommendations (provisional, no API freeze)

The pure code in query/material.rs is already independent of CBVault I/O.
Move Count, PawnFlags, SideMaterial, MaterialQuery (or agreed replacement),
validation, compiled count/shape/structure predicates and conservative
hopelessness into the shared semantic foundation once P0 approves exact
types. Keep one implementation; re-export the same nominal shared types
instead of introducing translations between backend-owned copies.
Validation currently uses CBVault QueryError; migrate to a common typed
validation/capability error without allocating strings in hot loops.
Separate supported criteria from unknown ChessBase dialog switches at the
boundary; never silently drop requested predicates.

Pure functions files/neighbours/fill_files/pawn_attacks/pawn_flags_hold,
counts, bishop_kinds, Material::count_boxes/structure/holds/hopeless are
reusable over borrowed GigaChess Board96. Retain short-circuit count
filtering and selective board-wide bit operations. Preserve promotion-safe
pruning and the same validation and orientation semantics. Existing
PlyByte exact pawn mask and material range controls are separate
capabilities, not synonyms for the richer predicates.

Position Window, Predicate, Tracker<P> in query/position.rs are the reusable
temporal pieces; P0's current shared POC matcher.rs has a Pattern-specific
Tracker and simple material_holds/pawns_hold helpers. Reconcile these into
a statically dispatched generic matcher/tracker, without duplicating
production board walks. Independent record-level and explicit simultaneous
position-level composition should be separate typed concepts. Do not expose
the current private Pages trait as the public query model. CBVault's
MainLine<P>, SelectedReplay, MoveSink adapters, header compilation, I/O,
record ID allocation and search planner stay native to CBVault. PlyByte
should keep its borrowed moves2 traversal, summaries, postings, snapshot
and planner. No wrapper, full-game materialization or per-ply dynamic
query interpretation is required. P0 owns shared crate identity/version.

For P3: reuse public corpus manifest and material-bench.py case registry;
compare source-local IDs only with explicit verified equivalent-corpus
mapping. Compare to 252ea14 source, not solely 0.4.0, for the material
capability. Match all record-level witnesses/eligibility and use native
pruning only with proof of conservative reachability; exact position
verification uses shared predicates. Record indexed/pruned/replayed
candidates, plies, latency, RSS, summary footprint, import and mutation
costs. Keep existing compact summary format unless qualified improvement
justifies a versioned change. Current P0 consolidated worktree observed
137c59a; P3 practical worktree fac5ed1. Do not pin either as a new
dependency automatically or modify their worktrees.

## Future contributor features: constraints only

In Repertoire, Annotations, Manoeuvres and Medals were proposed, not
promised. Owner's comment on PR #16 is visible; no contributor reply
observed at review time. Do not freeze their specific semantics.

- Manoeuvres: retain pre-move Board96, moves2/null event, post-move Board96,
  absolute ply, move label, branch path and explicit branch entry/resume
  events. Current MoveSink has pre/post/branch/resume; general sequence
  matching may require branch-local checkpoints larger than a single
  persistence counter. Distinguish record-level witness, same-position
  witness and ordered temporal witnesses. No permanent DSL yet.
- Annotations: selectively borrow metadata/annotation presence, comments,
  NAGs and graphics attached to game/move/variation. Need explicit
  absent vs undecoded vs unsupported; native annotation decoding remains
  backend-owned and opt-in, not required on material-only hot path.
- Repertoire: use an explicit second database/snapshot identity and
  capability-aware membership provider. Define position identity versus
  sequence/path only after semantics are clarified. Cache/Zobrist needs
  must be requested explicitly; default MoveSink fast path need not
  maintain those caches. Avoid per-ply cross-database round trips.
- Medals: typed/provenanced classification data, unknown bits preserved
  where possible; no guessed interpretation or false negative when
  unsupported. Avoid silently ignoring newly added query fields.

## Outstanding licensed acceptance and owner decision

Original contributor's Mega measurements are historical in docs/search.md,
not independently confirmed for this revision. No designated local agent
PR #16 final receipt was available at review time. Private gate requires
exact query definitions/record mapping/eligibility, missing and extra
fingerprints, independent witnesses, discrepancy classification, paired
timings (including existing workloads) and zero unexplained differences.
Use the existing local-agent assignment pinned to 97128f5 for correctness;
the optimized 252ea14 is publicly equivalent in tested cases, but must
receive private equivalence/performance checks before final acceptance.
Do not treat PR #11 receipts as PR #16 evidence.

Independent material release remains possible if convergence is delayed.
Adding a public GameDataQuery field is a source-breaking change; use a
minor version under ADR-008, not a patch release. No release version is
frozen here. No main merge, registry publication, production migration,
or changes to other agents' worktrees authorized by this document.

