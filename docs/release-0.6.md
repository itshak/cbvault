# CBVault 0.6.0 release and migration guide

The owner-approved 0.6.0 release is tagged at [v0.6.0](https://github.com/itshak/cbvault/tree/v0.6.0). All four packages are published on [crates.io](https://crates.io/crates/cbvault/versions). The contributor API baseline is frozen against this exact source.

## Package identity

The release family consists of cbvault-format, cbvault-chess, cbvault and cbvault-cli at 0.6.0, in dependency order, with exact registry ChessDB/chessdb-exec 0.4.0 and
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
- Exact paired latency/resource findings retained; documented residual limitations accepted by the owner.
- Contributor API and CLI contract checks passed; exact API baseline frozen.
- Correct package versions/README/CHANGELOG/manifest metadata, registry-only
  rehearsal and actual archive consumers on supported platforms.
- Record exact source, archives, checksums, benchmark receipts and limitations.
- Published foundation verified; CBVault publication authorized by the owner.
- Use the final tag, migration guide and search roadmap for contributor handoff.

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

## Published-version performance

The [direct paired release comparison](performance-0.6.md) measured lower search latency in all 64 configurations, with identical ordered IDs. Median latency fell 24.3%. The strict RSS gate flagged 47 configurations (median relative increase 1.31%, median absolute increase 185 KiB); no adverse latency flags occurred. The release comparison does not replace the separate native microbenchmarks below.

## Known qualification limitations

Prepared explorers are useful for repeated mapped and selective queries. Until
dense positioned 2CBH parity and performance are independently confirmed, prefer
ordinary opening operations for dense positioned workloads. The historical CLI
RSS flags are unresolved: a small peak RSS delta is not evidence that the
difference comes from executable text. The owner accepted the documented residual performance limitations for 0.6.0. The focused final Score run reported four modern Score cells with about 1–1.7% higher median latency. An earlier near-final native comparison against a pre-unification engineering baseline reported classic random PGN retrieval 3.7–6.6% slower, while CLI query timings improved across the tested historical comparison cells. RSS flags were also recorded (up to about 6.7% in a particular earlier comparison); those are not direct 0.5.0-to-0.6.0 release comparisons. See the exact [CLI and native qualification](https://github.com/itshak/cbvault/actions/runs/49180810882) and [final Score run](https://github.com/itshak/cbvault/actions/runs/49181424905).

The qualified release source uses the published registry-only ChessDB 0.4.0 foundation and GigaChess 0.5.1. The actual live registry rehearsal reproduced all four staged archive checksums; no development Git patch is required.
See [public contract](public-contract-0.6.md) for migration entry points.
