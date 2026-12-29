# CBVault JavaScript binding development

Private, non-publishable work in progress. This is not a qualified npm release.
The same Rust CBH/2CBH wire decoder runs in WASM; no database parsing in JS.
Build with Rust and the pinned wasm-bindgen CLI via `./build-dev.sh`.

The Node prototype uses one dedicated worker per database session, opens explicit local companion paths using read-only descriptors,
checks immutable file identities before and after operations, and uses BigInt
positioned reads. A dedicated browser Worker reads only user-selected File snapshots
using bounded FileReaderSync calls. No network upload is implemented. Only the
bundled WASM asset is loaded by the binding.

Initial APIs: info, getPgn, getMoves, getStartBoard96, getRecordJson (canonical ChessDB tree and coverage), bounded unfiltered pageIds, and continuable pages and exact total of an explicit metadata and Board96 position filter subset, native opening statistics, and selected-ID PGN streaming with pull-based 64 KiB chunks. PGN uses the
existing native export, including the still-pending checked native tag policy
dependency. Full native metadata/annotation inventory, typed logical JSON schema, broader ChessDB query,
further export profiles, worst-case memory/host request
budgets, cooperative progress/cancellation, browser
engine test matrix, release packaging and native performance matrix remain
open. Both Node and browser APIs are async (one request at a time). Session cancellation terminates only its Worker and releases its owned resources.
No production compatibility or performance claim is made yet.
