## Why
Independent MIT-licensed Brett uses CBVault Format, our move tables and CBVault as a validation oracle. Its documented divergences and native read/write implementations are valuable independent evidence, not proven defects or performance wins.

## What Changes
- Reproduce the reported 90 non-ASCII player-name discrepancies and 134 missing Annotator tags against current CBVault; establish exact version, encoding, record and expected result independently.
- Compare Brett classic CBH and 2CBH parsing, annotations, entity resolution, move decoding, lazy headers, streaming, postings, wide offsets and large-database acceleration against current qualified readers. Evaluate each change separately and integrate only independently correct improvements with no regression.
- Audit classic and modern ChessBase writers as candidates for future native new-database export; test interoperability in disposable databases and explicitly map limitations. This proposal does not override the existing read-only product policy: production writer implementation requires an approved follow-on change.
- Preserve shared ChessDB/GigaChess, original notices, MIT-only boundary and public contributor credit.

## Capabilities
### New Capabilities
- `brett-format-qualification`: independent differential evidence and adoption gates.

### Modified Capabilities
None until the accepted implementation is specified.

## Impact
Read paths, tests, benchmarks, provenance and future-write roadmap. Coordinate with active API consolidation; no release, source mutation, outreach or private database redistribution.

## Expanded scope — permanent external baseline
- Keep an immutable Brett pin, separate headless native workers, and a reusable paired differential harness; use versioned public corpus manifests and independent local-only qualification for licensed databases.
- Measure actual work and label non-equivalent operations. Include startup, raw and resolved headers, entity lookup, lazy projections, mainline and full trees, annotations, Chess960/custom starts, wide offsets, parallel decoding, search, conversion, memory and allocation measurements.
- Audit classic and modern new-database writers, including all representable records, native annotation content, entity/tree consistency, index regeneration and transactional failure behavior. Do not treat Brett-only sidecars as native support.
- Maintain a candidate decision ledger and a separately approved, phased new-database writing proposal; existing database mutation remains outside creation scope.
