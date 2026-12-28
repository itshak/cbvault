## ADDED Requirements

### Requirement: One portable decoder and native fast path

CBVault SHALL expose a read-only random-access source/provider boundary for
classic CBH and 2CBH companion sets while using the same admitted binary
decoder, GigaChess semantics and existing native search logic. Native
mapped and positioned APIs SHALL retain their zero-copy/zero-allocation
hot-path contracts. Portable code SHALL not require native OS mmap, CLI
or Rayon, network, a second decoder, or a second chess implementation.

#### Scenario: Three providers read one database
- **GIVEN** an identical complete fixture exposed by native mapped/positioned, in-memory, and bounded portable providers
- **WHEN** records are read and queries executed
- **THEN** IDs, complete logical records, Board96/moves2, annotations, query results and typed failures agree
- **AND** native allocation and performance gates remain satisfied.

#### Scenario: Ambiguous companion sets
- **GIVEN** classic and 2CBH members share a stem, or a manifest contains case-colliding members
- **WHEN** an explicit generation is requested or a bare ambiguous stem supplied
- **THEN** only the explicitly selected coherent set is opened or a typed ambiguity is returned.

### Requirement: Bounded browser and Node admission

The npm facade SHALL support user-selected local files via a dedicated browser
Worker and bounded Node positioned reads. Every host read SHALL use checked
64-bit positions and bounded lengths, with no implicit whole-database load.
Optional OPFS staging SHALL be explicitly selected and use a disposable
snapshot, never mutate source. Unsupported storage APIs or capacity SHALL
fail with typed, documented errors without partial results.

#### Scenario: Multi-gigabyte companion
- **GIVEN** a source contains valid record offsets across the 4 GiB boundary
- **WHEN** a bounded record or page is fetched
- **THEN** actual reads target the correct offsets and memory stays within the declared limit
- **AND** lengths and identities are not truncated by WASM/JS conversions.

#### Scenario: Missing or changed source
- **GIVEN** a required companion is missing, truncated, or the source snapshot changes
- **WHEN** admission or read occurs
- **THEN** a typed missing/truncated/stale error is returned without invented records or data exposure.

### Requirement: Typed query and export semantics

The npm package SHALL provide typed database and game access, admitted
native queries, complete logical records, and bounded streamed PGN export
via qualified published PgnVault for the requested profile. No duplicate
PGN or binary decoding logic SHALL exist in TypeScript.

#### Scenario: Annotated variation and exact PGN
- **GIVEN** classic and 2CBH fixtures with annotations and nested branches
- **WHEN** native and portable engines retrieve the same records and export the same profile
- **THEN** complete trees, exact Board96/moves2 and PGN bytes match
- **AND** error counts/unsupported annotations are reported identically.

#### Scenario: Query capability is not admitted
- **GIVEN** a query or format is outside the supported matrix
- **WHEN** it is requested through npm
- **THEN** a typed unsupported-capability error is returned rather than silently approximating or scanning all records in TypeScript.

### Requirement: Local isolation and bounded operations

The package SHALL be read-only and local by default, with no telemetry or
implicit uploads; resource budgets, cancellation, backpressure, worker
cleanup, disposed handles and malformed input SHALL be exercised.
Untrusted data MUST NOT panic, hang indefinitely, cross the selected-set
boundary, exceed configured limits, or silently return incomplete output.

#### Scenario: Cancel long export
- **GIVEN** a large export with consumer backpressure
- **WHEN** cancellation is requested
- **THEN** output is stopped with a typed cancelled/incomplete status and resources are cleaned
- **AND** no source file is changed and no completed export claim is made.

#### Scenario: Malformed offset and deep annotations
- **GIVEN** an overflowing offset, short read, or over-limit annotation tree
- **WHEN** decoding proceeds
- **THEN** a bounded typed error is returned, without crash or invented records.

### Requirement: Reproducible parity, performance and package gates

The candidate SHALL pass existing native CI and parity/allocation gates,
portable parity across Chromium/WebKit/Firefox and declared Node versions,
external typed offline consumer and package rehearsals, and paired
performance/resource tests against identical work and pinned baselines.
Claims MUST be limited to measured cases.

#### Scenario: Performance comparison
- **GIVEN** pinned native baseline and candidate with identical corpus, query, output and cold/warm state
- **WHEN** at least seven interleaved pairs are measured
- **THEN** medians/p95, ratio/confidence, memory/read metrics and raw evidence are reported
- **AND** native regressions are investigated and no unfavorable result silently omitted.

#### Scenario: Private real-data qualification
- **GIVEN** a locally authorized commercial database and native oracle
- **WHEN** browser/Node parity and benchmark tests execute
- **THEN** sources and reference exports remain local
- **AND** only admitted aggregate receipts and synthetic fixtures may enter public CI or repository.

#### Scenario: Release rehearsed without registry publication
- **GIVEN** a candidate npm package with offline browser/Node consumers and verified dependency checksums
- **WHEN** all architecture, correctness and packaging gates pass
- **THEN** release readiness may be reported, not npm/crates publication, transfer or tagging until separately authorized.
