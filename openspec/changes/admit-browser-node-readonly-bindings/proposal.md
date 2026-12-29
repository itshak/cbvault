# Admit CBVault browser and Node read-only bindings (0.10.0)

## Why

JavaScript chess applications should be able to open user-supplied ChessBase
classic CBH and modern 2CBH databases without a server upload, proprietary
runtime, second format decoder, or full database conversion. Existing native
Rust users must retain their qualified performance and correctness. A single
portable CBVault engine surfaced through a typed npm package offers this
capability to browser and Node consumers, including independent chess tools.
The project remains read-only, BYOD and MIT.

## What Changes

- Extract a bounded random-access companion-set provider boundary from the
  existing native file layer while preserving its mmap/positioned zero-copy
  paths and all logical decoding. Explicit generation, same-stem collision,
  optional-member and error contracts remain owned by Rust.
- Qualify a portable Rust target and a small TypeScript/WASM facade exposing
  open/close/info, record metadata, full annotated games, Board96/moves2,
  bounded native ChessDB queries, opening/witness rows where already supported,
  and streaming exact-profile PGN export.
- Provide a browser dedicated Worker integration using user-selected File
  handles and bounded synchronous reads within that Worker, with an optional
  OPFS read-only snapshot path after qualification; Node uses the same WASM
  engine with an fs positioned-read provider. A native N-API path is deferred
  unless measured evidence shows a necessary gap.
- Establish explicit resource, cancellation, worker and stale-source contracts,
  browser/Node platform matrix, provenance, package/consumer checks, and
  reproducible same-workload performance comparison against native CBVault
  and any eligible competing readers. Target a new minor version, not a
  claim that WebAssembly matches native mmap throughput.

## Capabilities

### Added Capabilities

- `cbvault-browser-node`: portable read-only companion providers, npm typed
  API, safe incremental decoding/search/export, cross-runtime parity and
  performance qualification.

## Impact

Affects `cbvault-format/src/file.rs`, companion discovery and lazy opens in
classic and 2CBH readers, `cbvault/src/bridge` and query/export adapters,
feature/target boundaries, npm packaging, CI and docs. Native path APIs and
default native mmap behavior remain supported. Follow CBVault ADR-001–004,
008, 009 and the shared ForcePly [ADR-001](https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md)
and [ADR-006](https://github.com/forceply/.github/blob/main/docs/adr/006-native-upstream-first-and-versioning.md).
Separate prerequisite: independently adopt the owner-approved latest published PgnVault 0.4.1 in
CBVault and qualify exact native PGN output and performance before binding
release admission. No browser-specific PGN parser/emitter, no new chess core,
no runtime patch to a maintained dependency.

Initial browser/Node scope is opened CBH/2CBH companion sets, not CTG, CBV/CBZ
extraction, CBONE, CBCloud, source writes, background network fetch, or
commercial dataset distribution. Native CTG/archive behavior remains unchanged.
No public release, tag, repository transfer or npm publisher setup is authorized
by this proposal itself.
