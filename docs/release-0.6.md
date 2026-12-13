# CBVault 0.6.0 release and migration guide (candidate)

Current published family: 0.5.0. Planned family: 0.6.0, conditional on
acceptance. No tag, upload or contributor handoff is authorized by this
document.

## Package identity

Publish cbvault-format, cbvault-chess, cbvault and cbvault-cli in dependency
order at 0.6.0, with exact registry ChessDB/chessdb-exec 0.4.0 and
GigaChess 0.5.1. cbvault-fixtures is private test tooling, not a package.
No Git patches, duplicate common package identities or local dependencies
in consumer graphs. MSRV 1.88 remains mandatory.

## Migration

Replace old ChessDB imports with the 0.4 shared contracts and use the
optional chessdb-exec crate for reusable execution. Keep NativeQuerySession
as the native entry point; respect session capabilities, canonical metadata,
occurrence and cancellation semantics. No compatibility aliases for obsolete
dialog APIs. For contributor-defined features use native algorithms and
versioned extension contracts; arbitrary extension atoms are not implicitly
supported. The final migration examples must compile against actual archives.

## Acceptance

- Final selected source and identical native output across both generations.
- All original and consolidated latency/resource gates; no compensating gains.
- Final contributor event and extension profile, independent review.
- Correct package versions/README/CHANGELOG/manifest metadata, registry-only
  rehearsal and actual archive consumers on supported platforms.
- Record exact source, archives, checksums, benchmark receipts and limitations.
- Publish only after foundation packages are verified and owner gates pass.
- Send the contributor the final tag, migration and search roadmap only then.

Current qualified performance receipts are source-specific; do not copy
experimental speedups into release claims before final requalification.

## Downstream adoption checklist

- PlyByte: keep ChessDB 0.4 shared schema and native execution; pin GigaChess
  0.5.1 and CBVault 0.6.0 together after release. Check exact position and
  logical transfer parity and benchmark both native drivers independently.
- ScidVault: use common 0.4 contracts; do not copy CBVault-specific native
  implementation. Recheck catalogue, typed errors, pagination and cancellation.
- PlyBridge: use direct native logical records and borrowed variation/annotation
  visitors rather than an intermediate PGN; preserve coverage reporting.
- Desktop chess application: migrate query construction and native session entry points, verify
  capabilities, page totals and cancellation, and re-run CBH/2CBH integration.

The archive decode contract preserves the pre-call output prefix on returned
errors, with successful calls appending decoded bytes. Buffer capacity and
scratch contents are not transactional. StartCache retains at most 1024
nonstandard starts per instance; saturation falls back to reconstruction.
The exact breaking-API inventory and downstream compile receipts are pending
qualification; these are adoption requirements, not completion claims.

## Known qualification limitations (candidate)

Prepared explorers are useful for repeated mapped and selective queries. Until
dense positioned 2CBH parity and performance are independently confirmed, prefer
ordinary opening operations for dense positioned workloads. The historical CLI
RSS flags are unresolved: a small peak RSS delta is not evidence that the
difference comes from executable text. No exception is approved here.

The current integration uses an explicit development Git pin for the unpublished
ChessDB 0.4 foundation. This is not the production package graph. The central
release must provide the exact staged foundation archives and registry identity,
and the final CBVault source must have registry-only resolution before release.
See [public contract](public-contract-0.6.md) for migration entry points.
