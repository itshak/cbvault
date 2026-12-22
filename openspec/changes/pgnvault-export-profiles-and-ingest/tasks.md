## 1. Export Profiles & MSRV Preservation
- [x] Add `PgnExportProfile::{ChessBase, Canonical}`, `PgnExportConfig`, `CanonicalLossReport`, `format_native_record_canonical_with_report`, `export_span_report_with_profile`, and `Database::game_pgn_with_profile_report` behind an opt-in `pgnvault` feature while preserving Rust `1.88` default compatibility and the ChessBase export default.
- [x] Expose `--profile chessbase|canonical` and `--strict-canonical` on `cbvault pgn` and `cbvault search --pgn` (with truthful stderr/JSON `canonical_loss` reporting) without altering `search --help`.

## 2. Transactional Persisted Ingest & Qualification
- [ ] Verify transactional `cbvault::pgn::ingest` (`LegacySplit` vs `PgnVaultNative`) over `PgnDatabase`'s single durable manifest commit protocol (valid import, preexisting generation preservation on Strict failure, mixed Tolerant rejections/diagnostics, malformed annotations, cancellation, valid retry, idempotency/conflict, and reopened readback parity) via independent review.
- [ ] Complete independent review of strengthened three-way export parity, heterogeneous 1/2/4/8-worker determinism, full-corpus 25k/100k/1M semantic digests, and verified ChessBase byte parity prior to release.
- [ ] Obtain owner approval for proposed next CBVault version `0.8.0` (since `0.7.0` is published at `39bddee0`), and switch `pgnvault-core` / `pgnvault-driver` workspace pins from the immutable qualification git SHA to published crates.io `=0.1.0` after PgnVault `0.1.0` publication.
