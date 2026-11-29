## 1. Freeze and import

- [x] 1.1 Record original PR #9 head and both original commit authors; freeze latest release candidate B, document any divergence from initial 2d15c7c; inspect PR #9 status and contributor feedback. Import preserving authorship and license, no fork writes.
- [ ] 1.2 Reconcile imported search-game-data OpenSpec with this superset; create feature/flag/test parity ledger and record intentional corrections. Validate both deltas; avoid conflicting requirements. Do not archive unfinished work.
- [ ] 1.3 Establish reproducible independent A/B/C benchmark runner and correctness oracle before optimization. Capture A and B on identical generated data; minimal instrumentation only, recorded separately.
- [ ] 1.4 Inventory existing final-acceptance, CI, benchmark and provenance rules; add candidate branch/PR or workflow_dispatch coverage. Preserve prior gates; automatically test intermediate integration pushes and use additional CI experiments as useful.

## 2. Correctness first

- [ ] 2.1 Implement regression tests for cancellation in header/replay/name compilation/delivery; deterministic staged injection and concurrent isolation. Fix incomplete results to return only verified matches; verify counters and no post-ack delivery.
- [x] 2.2 Define and test guiding-text predicates and incompatible combinations; fix silent ignored criteria; retain guiding-text support in both applicable formats.
- [x] 2.3 Validate typed Rust queries and CLI input: actual calendar dates, partial dates, reversed bounds, invalid ECO, blank negation, negative rating differences, conflicting CLI options; preserve legacy Filter contracts.
- [ ] 2.4 Validate independent reference semantics for wins-only, missing Elo, average rounding, difference, mixed result/endings, check vs mate, tournament contains, time-control unknown/mixed and guiding-text combinations. Document unestablished fields and explicit errors; no invented format bits.
- [ ] 2.5 Add complete Unicode canonical folding tests, including decomposed accents, original Latin expansions, non-Latin casing and exact/prefix/contains behavior; share normalization and retain all original tests.
- [ ] 2.6 Add sparse/deleted/missing/zero/large i64 entity-ID tests, correct 2CBH source/tag and annotator identity; preserve corrected existing PGN metadata.
- [ ] 2.7 Fix native setup/Chess960 handling, null moves, castling, promotions and final-position error accounting. Add genuine mate, check, stalemate, custom setup and corrupt-record cases; no double decode/replay.

## 3. Unified architecture and functionality

- [x] 3.1 Migrate contributor's GameDataQuery and CLI to current EntitySource, EntityIdSet, canonical visitors, SearchHeader, shared predicate and range machinery. Remove duplicate wire decoding and duplicate scanner infrastructure.
- [x] 3.2 Factor shared execution across Filter and GameDataQuery; use SearchContext, bounded scheduling and cancellation; support reusable query compilation, deterministic full-ID/stream/page APIs and exact counts. Maintain existing consumers.
- [ ] 3.3 Reuse cached normalized indexes where semantics agree; extend shared indexing/visitors as needed for first/last, title/place and contains/negated matching. Benchmark cold, warm, repeated and changed queries; memory bounds and cancellation during name work.
- [ ] 3.4 Integrate native Start/StartCache and MoveSink for final mainline classification; no unnecessary metadata/annotations or FEN roundtrip. Provide generic extension boundaries for future search categories, without implementing them.
- [ ] 3.5 Provide bounded page plans and metadata lookup; verify first/deep/empty pages, exact counts, range clipping, immutable source requirement and equivalence to full results. Measure header and replay page strategies separately.
- [x] 3.6 Preserve all CLI flags and output modes, add documented I/O-mode behavior, correct text display, no-moves listing, failed PGN export exit status, JSON correctness, safe output destination. Add CLI integration tests.
- [x] 3.7 Finish per-field parity ledger, original and new tests, API/CLI docs and changelog; record provenance and contributor credit. Document every intentional behavior change and unsupported field.

## 4. Public verification and paired benchmarks

- [ ] 4.1 Build deterministic generated CBH/2CBH fixtures, original 20k workload and 100k/1M workloads; independent expected ID sets/digests, malformed input, special starts and concurrency; verify all field/combination cases, thread counts and read modes.
- [ ] 4.2 Add automated paired A/B/C benchmark gates described in design.md: exact digest/counters, warm repetitions, per-case p50/p95, memory/allocations, paging, cancellation, existing reader/PGN/position performance; record all evidence and enforce thresholds.
- [ ] 4.3 Integrate Linux/macOS/Windows functional jobs, Linux full paired benchmarks, macOS/Windows representative paired smoke runs, fuzz/dependency checks and OpenSpec validation. Enforce generated/approved assets only, bounded disk and artifact retention; repeat cross-platform CI and benchmark experiments whenever needed; CI minutes are not a constraint.
- [ ] 4.4 Run locked release fmt, clippy, all workspace tests/examples/doctests, fuzz, benchmarks, strict change validation and all-spec validation; run the consolidated CI suite against the frozen candidate, verify each required job actually passed.

## 5. Private local real ChessBase acceptance

- [ ] 5.1 Prepare immutable source fingerprints and independent ChessBase query membership reference manifests for both licensed Mega databases and special private datasets; distinguish contributor's source revision from local revision. Validate reference completeness, ID mapping and expected count; do not rely on count alone.
- [ ] 5.2 Compare every supported query field and representative combined/broad/empty/negative query against independent gold, exact membership and deterministic IDs across modes/thread counts. Include final positions and custom starts; adjudicate every discrepancy, do not waive unexplained failures.
- [ ] 5.3 Run same-host paired A/B/C full-database benchmarks under design.md gates, cold/warm, 1/4/10 or hardware max, mapped/positioned; include name cache, final replay, first/deep page, complete count, peak RSS, heap, cancellation p95/max and existing workloads. Fail on missing cases or threshold breach; retain detailed reports locally.
- [ ] 5.4 Extend scripts/final-acceptance.sh --private to enforce the search gates with mandatory inputs and fail-closed result accounting; rerun existing full classic/native verifier, independent gold PGN, Board96, annotation, CTG and archive gates for the same SHA. Record any owner/hardware-dependent blockers explicitly, never mark them passed.
- [ ] 5.5 Review sanitized aggregate benchmark and parity report; distinguish verified facts from hypotheses and not-run checks. No licensed data, raw per-game IDs, reference exports or private paths in GitHub.

## 6. Final integration and release readiness

- [ ] 6.1 Invite contributor review of maintainer adaptation, acknowledge original commits and research; preserve provenance and record semantic feedback.
- [ ] 6.2 Confirm all original functionality mapped, no second search engine/chess core, no outstanding regression, all public and private evidence pinned to final candidate, and every prior release gate satisfied. Obtain explicit approval for any changed performance budget before acceptance.
- [ ] 6.3 Validate and reconcile OpenSpec, record complete benchmark results and provenance, archive only when all tasks and gates truly complete. Prepare v0.3 integration for maintainer review; no publishing or main merge authorized by this proposal alone.
