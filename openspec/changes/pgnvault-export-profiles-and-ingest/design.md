# Design: Explicit PGN Export Profiles & Persisted PGN Ingest Qualification

## Export Profiles
1. **ChessBase-style (`PgnExportProfile::ChessBase`, default):** Delegates verbatim to CBVault's existing `PgnWriter` / `export_span_report_with_options` with zero behavior change.
2. **Canonical (`PgnExportProfile::Canonical`, opt-in):** Reads decoded ForcePly `NativeRecord`s via `NativeRecordReader` (both classic `.cbh` and modern `.2cbh`) and serializes directly through `pgnvault_driver::format_game_canonical` using `CanonicalWriterConfig::default()`. No intermediate PGN text is produced or reparsed.
   - Explicit error policy: null moves (`--`), programmatic `before`-move comments, `Score::BothLost`, illegal moves, and (under `strict_canonical = true`) ChessBase-only non-PGN annotations (`unrepresented_items > 0` such as coloured squares/arrows/medals/timing) or unresolved annotation attachments return clear typed errors rather than silent data loss.
   - `--gui-tags` with `--profile canonical` and `--strict-canonical` with `--profile chessbase` are explicitly rejected at validation time.
   - Parallel Rayon execution renders record chunks independently and emits in exact ascending record ID order, guaranteeing byte-identical output across 1, 2, 4, and 8 workers.
3. **Original PGN passthrough boundary:** Binary `.cbh`/`.2cbh` databases contain no original PGN text bytes and never claim passthrough; original-byte passthrough remains the exclusive domain of retained PGN sources in `pgnvault-driver`.

## Persisted PGN Ingest Comparison
- CBVault remains read-only for ChessBase binary databases.
- `cbvault::pgn::ingest` compares `PgnIngestEngine::LegacySplit` (`cbvault::pgn::split_game_ranges`) and `PgnIngestEngine::PgnVaultNative` (`pgnvault_core::scan_partition`) under identical `DriverIngestConfig`, `ParseMode`, `ResourceBudget`, and `Cancel` policies writing into the exact same writable `pgnvault_driver::PgnDatabase` workspace target (`ingest_pgn_to_workspace` via `DurableBatchWriter::commit_batch` and `ingest_pgn_bulk_to_workspace` for 1M-game scale).
- Persisted readback parity (game order, `GameId`s, headers, move trees, nested variations, comments, NAGs, rejections/diagnostics, cancellation, and reopen recovery) is verified before timing.
