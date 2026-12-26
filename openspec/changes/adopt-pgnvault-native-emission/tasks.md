## 1. Baseline and API contract
- [x] Freeze published 0.7.0 baseline and paired comparison plan; inspect prior 0.8 artifacts without treating them as final release evidence.
- [x] Inventory all public PGN export, search, split, GUI tag and error paths, annotation extensions, and public contract tests; pin exact reference bytes.
- [x] Coordinate admission ledger and borrowed-source contract with PgnVault change accelerate-native-pgn-emission.

## 2. Native integration
- [x] Build direct before/after board producer, borrowed ordered metadata and annotation adapters without intermediate PGN or owning logical-game conversion.
- [x] Qualify byte-identical single/parallel default output and pass full error, variant, annotation and worker parity matrix.
- [x] Profile and optimize measured native stages with PgnVault; maintain bounded scratch and legacy output.
- [x] Migrate qualified public PGN range splitting to PgnVault's native and compatible boundary handling; preserve intentionally corrected edge cases and tests.
- [x] Keep default read-only CBVault and core-only dependency; review necessity of optional canonical/ingest API from unpublished candidate rather than porting it wholesale.
- [x] Establish core MSRV compatibility and single nominal shared types; no unsupported implicit MSRV change.

## 3. Release performance and packaging
- [x] Run exact paired primary and regression cells on public pinned native corpora (25k smoke, rich 100k, standard 1M, special and edge cases), x86-64 and ARM64; preserve byte equality and report individual metrics.
- [x] Meet proposed meaningful speed/no-regression/resource gates; report HOLD rather than publish on a tie or unsupported claim. (Hosted 7-pair run `51974577350` at `c6a881e4` / PgnVault `5eee4c26`: x86-64 1M primary 4-cell geo −25.56% / 1.34×, 4/4 cells CI95 ≥5%; ARM64 1M primary 4-cell geo −25.25% / 1.34×, 4/4 cells CI95 ≥5%; rich-100k x86-64 1.48–1.68×, ARM64 1.58–1.93×; zero wall/p95 regression; peak RSS ≤+1.38%; 100% byte-identical SHA-256.)
- [ ] Confirm PgnVault 0.2 published following its independent review and owner release approval; repin exact crates.io version/checksum, lock and requalify end-to-end.
- [ ] Complete independent review, hosted platform CI/fuzz, registry-only package/clean consumer rehearsal and exact evidence changelog/README.
- [ ] Obtain independent owner authorization for the exact CBVault release revision; only then tag/publish using existing workflow.
