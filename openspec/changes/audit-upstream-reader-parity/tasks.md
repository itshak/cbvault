# Tasks

## 1. Implementation and verification

- [x] 1.1 Create matrix of upstream facts, current support, fixtures and gaps with pinned revisions.
- [x] 1.2 Specify and independently test analysis headers, setup positions, guiding texts and multilingual/codepage cases.
- [x] 1.3 Audit structured annotation and metadata parity; include field-level expected values and unsupported-type diagnostics.
- [x] 1.4 Implement only independently established gaps; retain raw values for unknown semantics and add malformed regressions.
- [ ] 1.5 Run strict validation, fmt, clippy, tests, fuzz, public paired benchmarks and private gold when available; update format spec and provenance.


## 2. Remaining release gates

- [ ] Resolve all 72 remaining native training-question discrepancies against the private source and independently exported gold; do not suppress missing questions or changed answers.
- [ ] Resolve or independently classify all nine remaining classic annotation discrepancies and verify all SAN-only differences against legal move trees.
- [ ] Establish source-corruption evidence for the five classic replay failures; report record IDs and diagnostics, never silently skip them.
- [ ] Rerun full private fidelity gates on the cumulative integration branch, and public synthetic cross-platform CI. No proprietary records in CI.
