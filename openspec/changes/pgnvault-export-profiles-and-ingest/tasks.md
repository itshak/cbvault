## 1. Export Profiles & MSRV Preservation
- [x] Add `PgnExportProfile::{ChessBase, Canonical}`, `PgnExportConfig`, `CanonicalLossReport`, `format_native_record_canonical_with_report`, `export_span_report_with_profile`, and `Database::game_pgn_with_profile_report` behind an opt-in `pgnvault` feature while preserving Rust `1.88` default compatibility and the ChessBase export default.
- [x] Expose `--profile chessbase|canonical` and `--strict-canonical` on `cbvault pgn` and `cbvault search --pgn` (with truthful stderr/JSON `export` + `canonical_loss` reporting separated from search results) without altering `search --help` (verified in independent review & CI `51563404813`).

## 2. Transactional Persisted Ingest & Qualification
- [x] Verify transactional `cbvault::pgn::ingest` (`LegacySplit` vs `PgnVaultNative`) over `PgnDatabase`'s single durable manifest commit protocol (all 25,000 reopened records match, passthrough bytes identical, exact `realistic-25000.cbh` SHA-256 `6e6eb235...`, `special-120` non-bracket tag diffs `0` / bracket-only `51` `.cbh` & `66` `.2cbh`, independent accessible downstream workflow smoke `pass_bytes=771`, `canon_bytes=768`).
- [x] Complete independent review of strengthened three-way export parity, heterogeneous 1/2/4/8-worker determinism, full-corpus 25k/100k/1M semantic digests, and verified ChessBase byte parity prior to release (CI `51563404813` 10/10 PASS; `>=10M` deferred to `0.2.0` roadmap).
- [ ] Owner approved `0.8.0` release scope (2026-12-24; `0.7.0` untouched at `39bddee0`); switch `pgnvault-core` / `pgnvault-driver` workspace pins from `e98cada547023eda8551da48f8f7cc7174e6a9f7` to published crates.io `=0.1.0` via `scripts/transition-pgnvault-registry.py` after PgnVault `0.1.0` is published, requalify, and push `v0.8.0`.

## 3. Owner-directed release performance gate

- [ ] Run paired same-hardware 0.7.0 vs 0.8.0 ChessBase-style PGN export on pinned native corpora, including both CBH and 2CBH, mapped and positioned reads, and one and four workers. Require exact published output SHA-256 and counts on every measured arm.
- [ ] Measure equivalent PGN boundary splitting and durable ingestion separately, with no claim of a 0.7 persisted-ingest API. Require exact range and reopened output equality; distinguish correctness improvements on malformed or previously mis-split inputs from speed comparisons.
- [ ] Measure any canonical exporter optimization against the unoptimized registry-pinned 0.8 candidate with identical canonical bytes, annotation-loss diagnostics and worker determinism; document statistically supported gains and regressions in the release changelog.
- [ ] Rehearse the unpacked published-dependency archives with both the default and opt-in PgnVault feature, without publishing.
