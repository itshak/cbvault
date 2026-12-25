# Change: Adopt PgnVault 0.2 native emission in CBVault

## Why

The owner postponed CBVault 0.8.0 on 2026-12-25. The previous integration only added opt-in canonical formatting and a transactional PGN ingestion experiment while retaining the existing fast ChessBase-style writer. The primary goal is faster creation of the exact PGN users already receive, with PgnVault as the shared PGN engine rather than a secondary optional serialization path.

The authoritative companion design is [PgnVault accelerate-native-pgn-emission](https://github.com/forceply/pgnvault/tree/37bd164ebaa6d7ec3731b83b8ff57776c907772f/openspec/changes/accelerate-native-pgn-emission). CBVault must not release 0.8.0 on its earlier integration alone. Published 0.7.0 remains the baseline and current version.

## What changes

- Build a direct, borrowed native CBH/2CBH producer for PgnVault Core's ChessBase-compatible writer. CBVault remains responsible for decoding proprietary files and projecting resolved facts; PgnVault owns PGN serialization and lexical processing.
- Preserve established output, default CLI/library behavior, annotation ordering/encoding and failure semantics exactly. Use existing GigaChess before/after board walk and ordered worker scheduler, not a newly materialized logical game or export/reparse loop.
- Coordinate native boundary handling with PgnVault so CBVault need not maintain redundant production PGN splitters. Preserve the existing API boundary and historical supported inputs or document and test intentional correctness fixes on malformed inputs separately from byte-equivalent comparison.
- Compare published 0.7.0, mechanically extracted writer and optimized PgnVault candidate with exact pinned corpus output and paired 100k/1M performance results. Do not claim a speedup without equal data and supported uncertainty.
- Keep CBVault a read-only ChessBase library. PgnVault's durable PGN driver is independently usable; do not require it in CBVault's default dependencies just to export. Canonical formatting in CBVault is optional only if useful and cheap; it is not the release justification.
- Requalify against the published PgnVault 0.2.0 core registry package before separately seeking release approval.

## Non-goals

No rewriting published releases, unnecessary new app-facing APIs, proprietary writer support, storage engine redesign, blind adoption of a slower shared implementation, or silent loss of ChessBase-only formatting or annotations. Contributor PR #25 is a distinct compatibility change and remains under independent review.
