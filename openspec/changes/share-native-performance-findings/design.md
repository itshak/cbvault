# Design

Audit CBH/2CBH annotation coverage, localized text, unresolved attachments and symbols before adopting compact scopes. Unknown must not become No. Measure demand-directed decoding, folded names/postings and immutable-handle cache lifetime against existing optimizations. Retain all typed header facts; use native packed projections. Test cancellable scans and native vs shared ranked selection; do not mandate rewrites. CBVault remains read-only; no changes to the release candidate or published ChessDB migration.

## Decision rules
Exact source revisions, equivalent logical operation and corpus, independent membership/witness/fact/error parity; same runner/compiler A/A and paired A/B, median/p95, allocation/RSS, preparation and retained bytes. Isolate codegen/layout effects. No credible regression accepted without owner approval. Record existing equivalents and rejected hypotheses, not just successful optimizations. Update this WIP with new findings, origin revision, applicability and disposition.

**Status: WORK IN PROGRESS.** [ScidVault 609d077 performance report](https://github.com/forceply/scidvault/blob/609d07720d64ffd145c8c6f5e4ff24432c1eb3d2/docs/qualification/native-performance-refinement.md), [independent run 48014570927](https://github.com/forceply/scidvault/actions/runs/48014570927), [comparative run 48011190082](https://github.com/forceply/scidvault/actions/runs/48011190082).

F01: membership-only target descriptors 24→1 byte on 64-bit; actual paths retained for witnesses. Rich 1k games any-text 31.080→27.834 ms, absent-text 39.969→38.516 ms, mixed scope 44.765→42.867 ms, exact parity. Demand-directed text decoding.
F02: format-specific direct packed Elo/date projections; all 65,536 SCID rating words match general projection; keep shared fact/calendar/sort semantics.
F03: folded exact names, dense CSR postings, immutable-handle lifetime; 100k event first page 4.130→0.785 µs; player first 1932.459→1.366 µs; build 2.781 ms, retained 1,334,360 B. Actual scoped 1339-game event first 217.188→13.001 µs, one-time build 269.169 µs.
F04: cancellation-aware traversal interrupts long records and tails, uncancelled path specializes polling away.
F06: native bounded ranked collector and standardized sort keys; all seven non-ID sorts agree, some 100k timings 1–2% slower. No adoption waiver. Separate count-free pages, exact counts, opening rows and aggregates.
These are ScidVault observations, not transferable speed claims.

## 2026-12-08 incremental findings (WIP)

F07: compare existing both-player and player-plus-event search against direct intersection of sorted native postings (smallest candidate set, monotonic range advances, no full intermediate materialization). ScidVault synthetic 100k metadata fixture: both-player first page 92.843→2.347 µs, count 18.949→0.0415 ms; player-event first 203.134→3.622 µs, count 16.966→0.1193 ms. Exact full enumeration/count/resume parity; no real-corpus speed claim yet. First audit whether CBVault already achieves this. Preserve undecodable/ambiguous fallback, cancellation, deleted states and shared cursor semantics. F08: use the same explicitly projected corpus across formats; SCID4 site cardinality differs from ChessBase.

Origin and status: https://github.com/forceply/scidvault/blob/38fd0b9fd371a4f07b04ffd58b2b10f43d80d6e5/docs/qualification/cross-library-performance-ledger.md


## Follow-up: F09 and F10 (experimental, not accepted)

F09: one-pass annotation + mainline position membership, reusing the existing matcher and ReplayState. On the official local 1,339-game SCID fixture, absent-text OR position 31.671→16.662 ms; negated absent-text AND position 30.077→16.886 ms; selective annotation conjunctions regress roughly 2–3%. Exact result/error parity; do not force fusion universally. Evaluate cost/selectivity and retain annotation-first short circuit when advantageous. Preserve malformed inventory errors, Unknown, Boolean error precedence, cancellation, actual witness paths and variation-local state. Larger independent corpora pending.

F10: verified standard-start mainline home-pawn departure sequence, nine bytes/game. Derived by full legal replay; all 1,339 local sequences matched SCID's meaningful stored summary. Initial search 11.463→11.770 ms (regression, no exclusions), e4 11.793→2.218 ms (1070 excluded), d4 12.407→7.744 ms (443 excluded), c4 12.363→1.103 ms (1216 excluded), e4-e5 11.640→0.827 ms (1240 excluded). Build 14.190 ms, 12,051 retained bytes. Only exact mainline membership tested, no automatic pruning or raw-index trust. Unknown/custom starts remain candidates; source identity, prior complete physical validation, budget and invalidation essential. These are ScidVault-local diagnostics, not recipient performance claims.

F07 real 100k: both-player first 10.707 ms→4.375 µs and count 10.660 ms→4.328 µs, one result; player/event first 1.955 ms→2.876 µs, count 10.652 ms→17.749 µs, 143 results. Prepared accelerator; exact parity. Audit existing CBH/2CBH reachability and annotation execution first; compare only equivalent workloads, including selective AND regressions and missing/untrusted summaries.

Evidence: https://github.com/forceply/scidvault/blob/c8785f3e7c554f2cac3c83f7d2a49667c0996490/docs/qualification/cross-library-performance-ledger.md


### F10 refinement: validate native evidence once, retain a certification bit

ScidVault's local 1,339-game research comparison verified all meaningful native home-pawn departure sequences against complete physical replay. Reusing the original native index with a per-record certification bitmap retains 168 bytes rather than 12,051 bytes for copied sequences. Build 13.552 ms (both research representations); bitmap e4 12.495→2.259 ms, c4 12.084→1.088 ms, e4-e5 12.324→0.828 ms. Unconditional pruning of the initial position regresses; direct initial-existence proof for fully validated standard-start records reduced 11.531 ms to 0.018807 ms. Exact membership only, no continuation or witness claim. This is a local experiment, not a release capability. Where equivalent native evidence already exists, investigate certification rather than copying summary data; never trust stale native fields, and bind certification to verified immutable source or transactional generation. Unknown, mismatched, custom and corrupt records cannot be excluded by such a certificate. Audit existing mechanisms first and require paired independent qualification. No mandatory shared layout. [Origin](https://github.com/forceply/scidvault/blob/49474b5e7039b095a42f8e182241bc3f7b437286/docs/qualification/cross-library-performance-ledger.md).


### F09/F10 qualified large-corpus research and scoped driver integration (WIP)

ScidVault 100k real corpus run 48020356587: all 100k native home-pawn sequences verified; 12,504 B bitmap, 421.724 ms combined research build. Bitmap e4 419.824→257.381 ms, d4 416.652→107.684, c4 408.590→18.105, e4-e5 416.767→154.266; exact parity. Fused mixed queries: selective annotation AND regress 1–2%; absent OR and negated absent AND improve about 47%. Rich 1k any-text AND improves 67.238→42.574 ms; absent AND regresses 60.468→61.229. Preserve adaptive/selectivity policy; fusion remains experimental.

Integrated source-bound certification into explicitly prepared immutable ScidVault handle (not auto-built; not release-qualified). Local real file-backed 1339-game sessions, build 16.948 ms, 168 B: exact e4 count 14.288→2.574 ms, c4 14.256→1.229; opening e4 count 17.700→3.509, c4 15.115→1.311. Exact initial membership count 16.095→0.049851 ms. Actual opening rows and witnesses never fabricated from summary evidence. Wrong summaries/custom starts remain unpruned, corrupt body aborts preparation, deleted records not certified. Source must be immutable by contract. Use a small retained certificate only when existing native evidence is independently validated; mutable storage must bind validity to generation. Audit existing equivalents first.

Million-game run 48017187185 passed at 38fd0b9, exact 66,636,922 move fingerprint, paired physical scan B/A +0.43% vs A/A +0.23%, window +0.08% vs A/A +0.05%; no established regression or speedup. Prepared both-player count 117.207 ms→16.210 µs, player/event count 117.332 ms→12.320 µs (one and 15 matches); build 33.310 ms, 13,161,932 B. Corpus projection receipt confirms 1M distinct Site URLs versus SCID4 limit 524287; use identical projected logical inputs for cross-driver comparisons. No production normalization. [Origin and raw evidence](https://github.com/forceply/scidvault/blob/cf29b7d0e36bfbfa64fefe95b3af141249e9b5a3/docs/qualification/cross-library-performance-ledger.md).


### F11: certificate-gated successful prefix traversal (WIP)

After prior complete physical validation tied to an immutable source or transaction generation, an exact membership hit needs no further moves, and first-mainline opening occurrence needs only its actual next move (or terminal endpoint). ScidVault const-specializes the full path so ordinary unprepared reads still validate all bytes. No fabricated continuation, no annotation or witness shortcut. Unknown, corrupt or mismatched evidence must not confer a certificate. Cancellation is a separate error, scratch reusable. Local 1339-game pruned full vs pruned prefix opening row parity, 21 pairs: initial 11.060→0.223 ms, e4 2.200→0.133, d4 7.520→0.388, c4 1.115→0.463. Both use same exclusion bitmap. Latest actual scoped sessions prepared vs unprepared, exact count e4 10.992→0.158 ms, d4 10.958→0.379, c4 10.990→0.505; opening count e4 13.097→0.203, d4 13.183→0.528, c4 13.063→0.607. Preparation 16.900 ms, retained 168 B. Per-record exact membership and row parity, larger independent and regression gates pending. Evaluate existing equivalent native prefix/witness code before adopting; preserve error semantics and source-bound validity. No shared mandatory traversal abstraction. [Origin](https://github.com/forceply/scidvault/blob/d3fc979d8976d5572887c83dd544b30b6963744c/docs/qualification/cross-library-performance-ledger.md).
