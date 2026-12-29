# CBVault JavaScript binding development

Private, non-publishable work in progress. This is not a qualified npm release.
The same Rust CBH/2CBH wire decoder runs in WASM; no database parsing in JS.
Build with Rust and the pinned wasm-bindgen CLI via `./build-dev.sh`.

The Node prototype uses one dedicated worker per database session, opens explicit local companion paths using read-only descriptors (or `openPath` for bounded same-directory companion discovery),
checks immutable file identities before and after operations, and uses BigInt
positioned reads. A dedicated browser Worker reads only user-selected File snapshots
using bounded FileReaderSync calls. No network upload is implemented. Only the
bundled WASM asset is loaded by the binding.

Initial APIs: info, getPgn, getMoves, getStartBoard96, getRecordJson (canonical ChessDB tree and coverage), bounded unfiltered pageIds, and continuable pages and exact total of an explicit metadata and Board96 position filter subset, native opening statistics, and selected-ID PGN streaming with pull-based 64 KiB chunks. PGN uses the
existing native export, including the still-pending checked native tag policy
dependency. Full native metadata/annotation inventory, typed logical JSON schema, broader ChessDB query,
further export profiles, full worst-case memory/host request
budgets, cooperative progress/cancellation, browser
engine test matrix, release packaging and native performance matrix remain
open. Both Node and browser APIs are async (one request at a time). Session cancellation terminates only its Worker and releases its owned resources. Release-preview WASM linear memory has a hard 256 MiB maximum; process RSS includes additional host/JS memory and is measured separately. A WASM engine trap closes the affected session rather than pretending a complete result.
No production compatibility or performance claim is made yet.


## Explicit legacy text fallback

`openFiles(primary, files, { legacyEncoding: "windows-1253" })` selects the
Greek single-byte fallback for that one immutable source. The default remains
the historical UTF-8-first / Windows-1252 policy. Valid UTF-8 always wins.
Undefined CP1253 bytes produce U+FFFD; underlying bytes remain read-only.
A mixture of ambiguous Western and Greek *single-byte* fields cannot be
disambiguated without source metadata: the binding does not guess. Native
2CBH entity fields defined as UTF-8 retain their native semantics. The explicit
fallback propagates through classic namebases, query/metadata resolution,
PGN annotation text, structured quotations/training and guiding text.

`importBatch(first, limit)` visits at most 128 raw record slots and returns
the first available native PGN games plus explicit deleted, non-game and
isolated invalid-record counts. It never treats source I/O or truncation as
an ordinary skipped game. This independently generated consumer workflow is
not an announcement of any downstream migration.
