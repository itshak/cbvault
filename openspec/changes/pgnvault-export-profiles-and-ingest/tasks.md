## 1. Export Profiles
- [x] Add `PgnExportProfile::{ChessBase, Canonical}`, `PgnExportConfig`, `format_native_record_canonical`, `export_span_report_with_profile`, and `Database::game_pgn_with_profile` preserving the ChessBase default.
- [x] Expose `--profile chessbase|canonical` and `--strict-canonical` on `cbvault pgn` and `cbvault search --pgn` without altering `search --help`.

## 2. Persisted Ingest & Qualification
- [x] Implement `cbvault::pgn::ingest` (`LegacySplit` vs `PgnVaultNative`) into a shared durable `PgnDatabase` workspace without adding a ChessBase writer.
- [ ] Complete independent review of three-way export parity, heterogeneous 1/2/4/8-worker determinism, persisted ingest parity/timing, and scale export qualification prior to release.
- [ ] Switch `pgnvault-core` / `pgnvault-driver` workspace pins from the immutable qualification git SHA to published crates.io `=0.1.0` after PgnVault `0.1.0` publication and owner release approval.
