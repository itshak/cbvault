## Context and constraints

Baseline is origin/main cc18767e6de210d3113db2244c29d6a616a769ab (0.9.1).
`cbvault-format/src/file.rs` provides DbFile backed by File, memmap2 and
platform positioned I/O, with direct slice_at/as_slice. Classic
cbh/{mod,wide,flags,cbj,entities,annotations,batch}.rs and
twocbh/{mod,entities,segment}.rs open companions and may read directly from
maps. `cbvault/src/bridge/mod.rs::Database::open_with_mode` chooses a
generation from filesystem paths, resolves companions and lazily opens
additional readers. Native search/execution in query/native.rs, logical
records in logical.rs, the native PGN bridge and Rayon paths are already
qualified. These are not opportunities to implement a second engine.
Review remaining active reader-parity and native-query changes, archived
native 2CBH/read-only and memory-mode decisions, and exact public contract
before implementation. Coordinate with parallel maintenance; do not
refactor unrelated CTG or archive paths.

## Decisions

### 1. A single Rust decoder, two access boundaries

Start with a small `ReadAt`-like interface (names illustrative: len -> u64,
read_exact_at(offset:u64, dst:&mut [u8]), optional borrow_range for stable
native slices), companion role/provider enumeration, and stable source
identity. The provider selects a coherent immutable generation and resolves
companion role + declared relative stem; Rust owns mandatory/optional
validation, typed errors and exact decoded records. Inventory every direct
std::fs, path/existence/discovery, mmap assumption and lazy worker open;
route only affected source access through the provider. Test file-backed,
memory-buffer and short-read/fault-injecting providers against the same
logical corpus. No path traversal, implicit directory crawl, remote URL
loading, or case-fold ambiguity. Use checked 64-bit offsets and length
arithmetic before converting a bounded request to usize. A short/read failure
must preserve documented destination and error semantics, not synthesize
zeros; reject stale/changed sets or require reopen on an immutable snapshot.

Maintain the current specialized native backend (monomorphized or explicitly
separate source dispatch outside record loops). Native mmap remains default,
existing positioned mode stays independent, optional borrowed slices stay
borrowed, no compulsory per-game allocations, trait-object lookup, copy,
JS adapter, async machinery or lock on the native hot path. Do not introduce
a copy of binary, chess, query or PGN logic; split I/O policy from decoding
only as necessary. Prefer feature/target isolation of native File, mmap,
Rayon and CLI from portable code. Single-threaded portable builds first; no
requirement for SharedArrayBuffer/cross-origin isolation, no silent
downgrade of native parallelism. Any parallel portable pipeline needs
measured benefit, deterministic ordering, bounded worker count and later
qualification. Existing native allocation-count tests stay mandatory.

### 2. Browser storage, worker, bounded memory

Primary design: user-supplied File objects selected in a web app, with
explicit companion manifest and dedicated Worker. File/Blob slicing
plus FileReaderSync in a supported Worker can issue bounded synchronous
reads without blocking UI or requiring whole-file ArrayBuffer; test support
on the declared browsers. Never promise synchronous access from the main
thread. Where it is beneficial, investigate explicit user-approved OPFS
staging using a worker-only synchronous access handle: report full copy
latency, extra disk bytes/quota, cleanup and failure, never write original
files. A read-only snapshot is disposable and protected against stale
identity; OPFS quota or unsupported capabilities produce a typed failure
or an explicitly supported bounded File provider, never unbounded fallback.
No automatic upload.

Avoid one host callback per tiny field: coalesce contiguous requests,
read into reusable buffers, bounded per-handle block cache (initial target
64–256 KiB blocks, aggregate default <=64 MiB, configurable maximum
<=256 MiB with explicit memory budget), and batch records/results. Measure
cold and warm I/O, number/size of reads, host crossings/cache-hit, copies,
memory growth and eviction. No giant String/JSON serialization of whole
database; no >2 GiB contiguous buffers/32-bit indexing or assumptions that
WASM memory equals available disk. Require synthetic sparse >4 GiB offset
and >2 GiB file tests, under declared supported APIs; if a browser cannot
admit the file, fail before allocation, preserve source. BigInt offset
and count APIs where needed; no lossy Number conversion beyond 2^53-1.
A default Worker heap cap target <=256 MiB for bounded scan/query/export
excluding browser-owned Blob storage; cap configurable, measure actual
WASM linear memory peak, JS heap where observable, process RSS and host
read bytes separately. Browser tests MUST report instrumentation
limitations rather than treating unavailable metrics as zero. On memory
pressure, reject explicitly or stream, never silently return partial
logical results.

### 3. Node and typed package surface

Use the same portable engine with bounded fs.readSync/read-at adapter and
stable opened read-only descriptors in Node (use documented supported
BigInt offset behavior, validate safe integers, snapshot identity).
No Node native mmap emulation via full readFile; optional native N-API
only as separate evidence-backed proposal if JS/WASM cannot meet important
workload needs. The native Rust CLI remains the natural highest-throughput
path. Package candidate naming `cbvault` subject to npm ownership and
owner decision. Provide ESM plus documented compatible Node entry, type
declarations, worker and asset URL exports for bundlers; no CDN/runtime
network dependency. Declare async initialization and operation lifetimes,
dispose, cancellation, per-handle source/limits, and structured errors.

Example proposed API (names not frozen): `openFiles(manifest, options)` /
`openPath(path, options)` (Node-only), `info()`,
`getMetadata(id)`, `getGame(id, {annotations})`,
`queryCount(query)`, `queryPage(query, page)`,
`queryWitnesses/openingRows` for admitted native capabilities,
`exportPgn(idsOrQuery, profile)` as bounded async byte chunks, `close()`.
Use bounded paging/filters/native ChessDB query semantics (three-valued
logic, ordered errors, typed unavailable facts); no JS post-filter on full
records. Freeze feature matrix and public typed contracts after reviewing
actual native API; unsupported query/format returns explicit capability
error, not an approximate result. Use typed records with versioned
schema, exact game IDs, full metadata (missing vs unknown), move stream
as Uint16Array with explicit little-endian bytes where serialized,
Board96 as Uint8Array incl strict validation; annotations, RAV parent and
attachment coordinates preserve full legal tree. Batch small calls;
transfer owned arrays between worker/UI without unnecessary copies.
No TypeScript binary decoder, duplicate PGN syntax or chess rules.

Use upstream GigaChess for legal semantics, ChessDB logical schema/native
executor where applicable, and qualified published PgnVault 0.4.0 or
later owner-approved exact version for PGN emission via its existing
checked native sinks/record writer. PgnVault owns syntax/serialization
and profile semantics; CBVault owns binary-to-logical conversion.
Document actual existing CBVault PGN profiles and any remaining
upstream gap; do not silently substitute canonical for ChessBase-style.
Separate published dependency upgrade prerequisite, exact checksum and
consumer parity; don't make permanent Cargo patch/path/Git pins or
reverse dependencies. Ensure same nominal versions across native and
portable engine when possible; do not upgrade third-party dependencies
without independent evidence.

### 4. Failures and user control

Bound file discovery, companion count, record/index/name lengths, comments,
variation depth, per-game and total scratch, page and export chunk sizes,
memory, I/O requests and worker queue. Test malformed data, unsupported
generation, duplicate/case-colliding stems, absent required or optional
files, inconsistent sizes/cross-file offsets, corrupt/deep annotations,
truncation/short reads, and malicious arithmetic overflow.
Worker isolation is not a substitute for limits: use cooperative
cancellation checks at bounded record/chunk intervals and allow cancel or
explicit termination for stuck workers; cancellation must end operation with
typed status and no false complete export. Add backpressure, progress
counts and deterministic cleanup on close, cancel, read failure, and
concurrent/disposed handles. Do not leak paths/content to telemetry/logs.
No source writes; no request to external services; browser local-only
examples and private corpus policy unchanged.
Initial scope excludes CTG, CBV/CBZ and archive unpacking, source
mutation/editor, proprietary formats, arbitrary filesystem access,
HTTP-range remote DBs, browser durable indexes, and native addon.

### 5. Correctness and performance gates

Public fixture suite: generated classic/2CBH companions (incl fixes
from 0.9.1, full annotations/variations, names/time controls, FEN/Chess960
where supported, metadata/guide/deleted classifications, offset bounds,
unknown facts, corrupt records), pinned hashes and semantic expectations.
Use licensed public real-game data only when provenance and redistribution
are explicitly approved (see benchmark-corpus.md). Private real classic
and modern sets remain strictly local; obtain owner-supplied read-only
source, no fixture upload, no filenames/content/PGN exports in public logs.
Signed/recorded aggregate receipts, counts, diagnostic classes, digests,
and permitted synthetic reproducers only. Test fresh native and portable
against exact same bytes/fixtures and zero sampled omissions at qualification
scale; cross-runtime compare all record IDs, complete logical records/trees,
metadata, Board96/moves2 bytes, search count/page/sort/position/witness and
opening queries, exact PGN bytes per matching profile + equal diagnostics.
Independent allowed reader/oracle only as test process, never linked/copied
nor production fallback. Native private gold gate per ADR-002, parallel
byte-identical, allocation count and regressions must remain.

Measure representative workflows separately: cold startup/module load
(raw/gzip size and parse/instantiate), open first result, sequential and
random 25/100/1000 record page, entity and metadata scans, exact position
and selective/combined queries, full annotated game fetch, PGN export
through real sink, cancellation, repeated sessions/cache, transport and
OPFS staging. Same SHA/toolchain, same admitted corpus/format/query, same
annotations/validation/error handling/output bytes, distinct warm/cold
state; never compare headers-only output to annotated game/exact PGN.
Local 25K + 100K and hosted 100K/1M for both formats; private representative
>=1M DB, multi-GB sparse offset probes and a separate 10M bounded-memory
stress qualification before any 10M claim (otherwise explicitly defer).
Include ordinary mobile-class hardware where possible; record device,
CPU, RAM, OS, browser/engine/version, filesystem, build flags and corpus
manifest. Use pinned native 0.9.1 baseline plus separately qualified
PgnVault-upgraded native baseline, >=7 randomized interleaved pairs,
warmup, medians/p95, paired ratios/confidence range, allocation and
peak memory metrics. Re-run noisy cells; no cherry-picked runs.
Native default and positioned paths: no confirmed hot-path regression
per ADR-001/002; screening thresholds p95 +5%, RSS +10%, zero allocation
count increase. Investigate any exceedance; require owner disposition if
tradeoff survives independent retest, no automatic waiver. Preserve
existing historical native throughput budgets when using the same gold
workload/host. Portable working targets (to ratify from initial pilot
before optimization): median first metadata page <=250 ms desktop once
opened, p95 <=500 ms warm 25-record page, cancellation acknowledgement
<=250 ms excluding a measured non-interruptible host read, bounded
cache/heap as above, compressed npm WASM payload target <=2 MiB
(exclude explicitly optional assets), no main-thread long task from
engine work (>50 ms). These are admission targets, not current claims;
report exceptions with measured cause and scope and require disposition.
For throughput, establish native/WASM same-host ratio by workflow and
improve dominant hot spots; compare to any available qualified competing
browser/Node reader only when output contracts, datasets and licenses
permit. If no equivalent competitor exists, report missing comparison
rather than inventing superiority. Keep native Rust baseline separate
from browser transport and startup. Publish raw timings/manifest and
a concise tradeoff table; no blanket fastest claims or hidden slower cells.

### 6. Distribution and provenance

Existing MIT binary decoder stays in Rust; each new provider, binding,
Worker harness and tests are original project work; no imported competitor
code/text/tables; record SPDX, dependency/license inventory and provenance
in docs/provenance.md/THIRD_PARTY_NOTICES where needed. Add isolated
wasm32-unknown-unknown compilation, strict native CI six OS/architectures
and MSRV, Chromium/Firefox/WebKit browser tests, Node 20/22/24 supported
versions as declared, TypeScript clean external consumers and offline
bundler test. Real Safari and mobile smoke should be recorded separately
when available; emulation is not native-device proof. Verify package
exports, deterministic build/lock/registry tarball checksums, no accidental
native dependencies/fixtures/secrets, no publication during rehearsal.
Release and repository transfer require separate owner authorization.
