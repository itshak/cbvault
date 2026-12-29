## Why

Published CBVault 0.9.1 resolves PgnVault Core 0.2.0, while the current standalone PGN ecosystem publishes 0.4.0. Native consumers using both resolve two independent PgnVault core implementations. CBVault already delegates native PGN writing and lexical range splitting directly to Core, but updating this exact registry dependency requires independent output and performance qualification. CBVault must remain a read-only ChessBase binary driver, not an independent PGN storage engine or a second parser.

## What Changes

- Pin exact published `pgnvault-core =0.4.0`, remove the 0.2.0 lock entry, retain `gigachess =0.6.0` and existing ChessDB identities. No unpublished pin or additional PGN driver dependency.
- Keep the existing native binary-to-PgnVault writer adapter, public ChessBase-style export, annotations and errors, range delegation and compatibility. Verify actual assigned native text fixtures and ordered worker output.
- Compare exact 0.9.1 baseline and pure repin on public pinned ChessBase native corpora derived from public CC0 data (25k/rich100k/standard1M; classic+2CBH, mmap and positioned, 1/4/8 worker where appropriate) with existing byte-hash and paired benchmark harness.
- Record the separate upstream checked legacy-tag fidelity gap rather than replacing the default with a policy that changes valid historical output bytes. Await an explicitly qualified later upstream shared policy and separately approved convergence before considering that security/correctness change closed.

## Impact

- Affected specs: cbvault-pgn-convergence
- Affected code: Cargo dependency/lock, PGN integration tests, qualified proof/docs, hosted benchmark configuration. No binary decoder/query/source API change, no contributor PR changes.
- No CBVault 0.10 publication, repo transfer or merge until final qualified dependency and explicit owner approval; published 0.9.1 remains unchanged.
