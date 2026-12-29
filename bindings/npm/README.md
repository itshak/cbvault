# CBVault JavaScript binding development

Private, non-publishable work in progress. This is not a qualified npm release.
The same Rust CBH/2CBH wire decoder runs in WASM; no database parsing in JS.
Build with Rust and the pinned wasm-bindgen CLI via `./build-dev.sh`.

The Node prototype opens explicit local companion paths using read-only descriptors,
checks immutable file identities before and after operations, and uses BigInt
positioned reads. A dedicated browser Worker reads only user-selected File snapshots
using bounded FileReaderSync calls. No network upload is implemented. Only the
bundled WASM asset is loaded by the binding.

Initial APIs: info, getPgn, getMoves, getRecordJson (canonical ChessDB tree and coverage), bounded unfiltered pageIds, and first page/total of an explicit metadata filter subset. PGN uses the
existing native export, including the still-pending checked native tag policy
dependency. Full native metadata/annotation inventory, typed logical JSON schema, cursor continuation, broader ChessDB query,
opening positions, bounded streaming export, worst-case memory/host request
budgets, efficient read cache, cooperative progress/cancellation, browser
engine test matrix, release packaging and native performance matrix remain
open. Node calls are currently synchronous inside the session; browser calls
are async (one request at a time). Browser cancellation terminates the Worker.
No production compatibility or performance claim is made yet.
