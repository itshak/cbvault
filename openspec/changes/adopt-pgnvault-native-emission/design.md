# Design: PgnVault as the native PGN engine, CBVault as the decoder

## Inputs and baseline

Published CBVault 0.7.0 SHA 39bddee01a6045bf4784da4d42662327d44fe536. Previous qualified but unpublished 0.8 experiment `qualify/cbvault-080-pgn-performance` SHA f7d16ae4b529352e29a33afb243d7546f22dc55e. Do not publish or merge the experimental branch wholesale. Reuse its verified tests, exact output evidence and appropriate corrections only.

PgnVault 0.1.0 tag SHA 73873c76c467f0bd55fb960e13b6573e1fade577; new 0.2 proposal 37bd164ebaa6d7ec3731b83b8ff57776c907772f. The historical native boundary result was 2.48x on the 25k same ranges, while durable ingestion was ~1.013x with a confidence interval spanning equality. All 8 default export cells reproduced the old byte hash; no meaningful overall default export speedup established. The recent canonical clone reduction is baseline research only. It must not be counted as a 0.7 default export improvement.

The [CBVault performance ADR](https://github.com/itshak/cbvault/blob/39bddee01a6045bf4784da4d42662327d44fe536/openspec/adr/001-performance-primacy-and-zero-allocation.md) already identified move walking/board work as dominant in historical profiling, and [ADR-004](https://github.com/itshak/cbvault/blob/39bddee01a6045bf4784da4d42662327d44fe536/openspec/adr/004-parallel-export-is-byte-identical-by-construction.md) requires identical record order and bytes. A general owning Game -> canonical writer is the wrong hot path for our primary use case. Profile again, then choose the implementation.

## Responsibility boundary

CBVault keeps:
- native mapped/positioned decoding, original binary game/analysis classification, deletion handling, entity lookup and typed errors;
- source-specific annotation extraction, stored attachment positions, exact GUI metadata and original identifiers;
- native legal/checked GigaChess before/after board traversal, native branch and stored move coordinates, original error semantics;
- batch and worker scheduling; bounded wave buffers remain ordered by record ID.

PgnVault core owns:
- profile-specific PGN layout, tag serialization, escaping, SAN emission from already validated native facts, move numbers/null notation, variation/branch output, comment grouping and annotation-extension spelling, results and game separators;
- reusable general emission buffer/tree or measured mainline fast path without second replay, generic native source callback protocol and typed resource errors;
- shared lexical range scanning and PGN parser APIs. Preserve public splitting semantics on qualified normal inputs; if the old token-aware fallback is still needed for unsupported malformed inputs, move the compatibility behavior into PgnVault with explicit coverage and tests rather than duplicate it in production CBVault.

No part may require constructing a complete ChessDB PlayableRecord merely to export. No pre-existing original text exists in CBH or 2CBH, so no PgnVault passthrough call can substitute for native serialization. Do not call an old CBVault serializer from PgnVault or feed it pre-rendered PGN and describe that as migration. Adapter may expose the real source annotation values as borrowed tokens/data, not opaque output of the old writer.

Translate `PgnWriter` and `export_span_report_with_options` into compatible facades over the shared writer after the prototype has passed. Keep existing single-game, `pgn` CLI and `search --pgn` paths, GUI tags, counts, deterministic output and diagnostics. Preserve the public feature/CLI policy after review; no default dependency on the durable driver or compulsory canonical mode. The old direct writer may exist as a pinned test oracle or isolated benchmark implementation until qualification passes; it must not be the selected normal path in the new release. Do not remove it until all parity gates pass.

## Plan and performance gate

1. Freeze baseline, exact corpus and independent output oracle. Profile representative classic and modern databases by read/decode, GigaChess walk/SAN, tree/annotation projection, header lookup and sink stages. Preserve old one-walk SAN body/suffix behavior and hot scratch reuse.
2. Prototype minimally admitted native producer and shared writer against exact PgnVault 0.2 development revision. Test direct event output without additional replay, extra tree copies or metadata conversion. Profile and optimize only demonstrated bottlenecks. Evaluate unannotated mainline fast path only on proven eligible inputs; complex data uses exact bounded general path.
3. Require byte-identical defaults against pinned historical SHA-256s on every complete fixture and every measured arm. Test actual complete annotated move tree, tags, Unicode, numeric/string sentinel formatting, nulls, Chess960, analysis and guiding texts, nested variations, quoted text/moves, arrows/squares, original directive placement, unknown/error policy, deleted records and boundary limits. Compare individual vs bulk, mapped vs positioned, 1/2/4/8 workers and across OS; compare CLI search exports, failure counts and bytes to old writer. Use private commercial data only when explicitly authorized and local, never publish it.
4. Benchmark same compiler/features/sink and corpus on x64 and ARM64 hosted runners; common primary 1M CBH/2CBH, 1/4 workers mapped, plus rich 100k and positioned/8-worker variants. Proposed minimum 10% geometric reduction on four primary cells, at least two primary cells with paired CI-supported >=5% improvement; no material >5% wall/p95 or >10% RSS regression on any mandatory default workload; strive for zero regression. More paired samples resolve ambiguous results, no averaging away losses. Record wall/CPU/RSS/allocations, games/second, source and output SHA, repetitions and uncertainty. A moved writer without a measurable benefit is HOLD.
5. New native PGN range scanning should at least retain the previously measured improvement on equal ranges; the new default exporter must improve in its own right. Separate any enduring canonical or durable ingest use case from primary claims. Keep 0.7 read-only guarantees and no default 1.89 driver dependency; qualify core 1.88 or request explicit owner MSRV decision. Verify licensing and exact single GigaChess/ChessDB dependency identity.
6. PgnVault 0.2 first, after independent review and owner approval. Convert temporary pin to published exact core registry version/checksum, lock and rerun complete CI, native bytes/benchmarks and clean external archive consumer/CLI rehearsal. Update release notes with actual workload measurements and supported output contract. CBVault 0.8 owner release approval is independent. Preserve prior tag and source, no publication until passed.

If paired evidence fails, keep the original production writer at v0.7; document the prototype's measurements and technical reason. Do not roll both projects forward solely for optional features or to make source layouts look cleaner.
