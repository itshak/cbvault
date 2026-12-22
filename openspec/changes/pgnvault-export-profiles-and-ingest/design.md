# Design: Explicit PGN Export Profiles & Transactional Persisted PGN Ingest

## MSRV & Feature Architecture
- **Default build (MSRV `1.88`):** Preserves CBVault's existing `rust-version = "1.88"` contract and ChessBase-style default export without pulling in `pgnvault-core` / `pgnvault-driver` (which require Rust `1.89` for `std::fs::File::lock`). Selecting `PgnExportProfile::Canonical` without the `pgnvault` feature returns a clear, explicit error naming the opt-in feature.
- **Opt-in `pgnvault` feature (MSRV `1.89+`):** Enables `pgnvault-core` and `pgnvault-driver`, unlocking direct canonical export (`PgnExportProfile::Canonical`) and transactional persisted PGN ingestion (`cbvault::pgn::ingest`). Both MSRV `1.88` (default) and MSRV `1.89` (`--all-features`) are verified in CI.

## Export Profiles & Truthful Loss Diagnostics
1. **ChessBase-style (`PgnExportProfile::ChessBase`, default):** Delegates verbatim to CBVault's existing `PgnWriter` / `export_span_report_with_options` with zero behavior change.
2. **Canonical (`PgnExportProfile::Canonical`, opt-in):** Reads decoded ForcePly `NativeRecord`s via `NativeRecordReader` (`.cbh` and `.2cbh`) and serializes directly through `pgnvault_driver::format_game_canonical` (zero intermediate PGN text).
   - **Strict mode (`strict_canonical = true`):** Rejects null moves (`--`), before-move comments, `Score::BothLost`, illegal moves, and any ChessBase-only non-PGN annotations (`unrepresented_items > 0`) or unresolved annotation attachments (`unresolved_attachments > 0`).
   - **Non-strict mode (`strict_canonical = false`):** Rejects unrepresentable move/placement semantics (null moves, before-move comments, `Score::BothLost`, illegal moves) and explicitly returns exact `CanonicalLossReport { affected_games, unrepresented_items, unresolved_attachments }` counts in library APIs (`format_native_record_canonical_with_report`, `Database::game_pgn_with_profile_report`, `ExportStats::canonical_loss`) and CLI stderr/JSON reports.
   - Parallel Rayon execution emits in ascending record ID order, yielding byte-identical output across 1, 2, 4, and 8 workers.
3. **Original PGN passthrough boundary:** Binary `.cbh`/`.2cbh` databases contain no original PGN text bytes and never claim passthrough.

## Transactional Persisted PGN Ingest
- CBVault remains strictly read-only for ChessBase binary databases.
- `cbvault::pgn::ingest` validates all candidate slices from either `PgnIngestEngine::LegacySplit` or `PgnIngestEngine::PgnVaultNative` under identical `DriverIngestConfig`, `ParseMode`, `ResourceBudget`, and `Cancel` policies **before** committing through `PgnDatabase`'s single durable two-phase manifest transaction (`commit_batch`, `commit_bulk_batch`, or `commit_bulk_idempotent`).
- Invalid input in `Strict` mode or cancellation leaves any preexisting destination workspace intact and readable; `Tolerant` mode commits only valid games and reports exact `games_committed`, `total_games`, `rejected_records`, and `diagnostics`.
