# Explicit PGN Export Profiles & Persisted PGN Ingest Qualification via PgnVault

## Why

CBVault 0.7.0 aligns with `gigachess =0.6.0` and `chessdb =0.5.0`, and is a coordinated release dependency of PgnVault `0.1.0` (`forceply/pgnvault`, OpenSpec change `qualify-pgn-acceleration-and-release`, Addendum `82ffa23`). Consumers need an explicit opt-in canonical Edwards 1994 PGN export profile generated directly from decoded CBVault records without changing CBVault's existing ChessBase-style PGN default, plus an equal-work persisted PGN ingestion parity harness comparing CBVault's legacy splitter against PgnVault into the same writable target while keeping CBVault a strictly read-only ChessBase reader.

## What Changes

- Preserve CBVault's existing ChessBase-style PGN output as the default (`PgnExportProfile::ChessBase`).
- Add opt-in canonical PGN export (`PgnExportProfile::Canonical`) powered directly by `pgnvault-driver::format_game_canonical` over decoded `NativeRecord`s with zero intermediate PGN text rendering or reparse.
- Expose library entry points (`PgnExportProfile`, `PgnExportConfig`, `format_native_record_canonical`, `export_span_report_with_profile`, `Database::game_pgn_with_profile`) and CLI flags (`--profile chessbase|canonical`, `--strict-canonical` on `cbvault pgn` and `cbvault search --pgn`) without changing legacy defaults or `search --help`.
- Keep byte-preserving passthrough scoped strictly to retained original PGN text (binary `.cbh`/`.2cbh` databases never claim passthrough).
- Add `cbvault::pgn::ingest` (`PgnIngestEngine::{LegacySplit, PgnVaultNative}`, `ingest_pgn_to_workspace`, `ingest_pgn_bulk_to_workspace`) to qualify equal-work persisted PGN ingestion into a shared writable `PgnDatabase` workspace without adding any ChessBase writer.
- Update workspace MSRV from `1.88` to `1.89` (matching `pgnvault-driver`'s stabilized `std::fs::File::lock` / `lock_shared` requirement).

## Impact

- Pre-publication qualification pins `pgnvault-core` and `pgnvault-driver` to the immutable `forceply/pgnvault` qualification commit; prior to `cbvault 0.7.0` crates.io publication, those pins switch to published `=0.1.0` crates in strict release order (`pgnvault-core =0.1.0` -> `pgnvault-driver =0.1.0` -> `pgnvault =0.1.0` -> `cbvault 0.7.0`).
- Neither branch auto-publishes; CBVault remains read-only for ChessBase `.cbh`/`.2cbh` files.
