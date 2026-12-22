# Explicit PGN Export Profiles & Transactional Persisted PGN Ingest via PgnVault

## Why

CBVault `0.7.0` (`39bddee0`) is already published on crates.io with `gigachess =0.6.0`, `chessdb =0.5.0`, and Rust `1.88` MSRV. Because `0.7.0` cannot be republished, this change targets CBVault's next owner-approved minor release (`0.8.0`) as a coordinated dependency of PgnVault `0.1.0` (`forceply/pgnvault`, OpenSpec change `qualify-pgn-acceleration-and-release`, Addendum `82ffa23`). Consumers need an explicit opt-in canonical Edwards 1994 PGN export profile generated directly from decoded CBVault records without changing CBVault's existing ChessBase-style PGN default or breaking CBVault's Rust `1.88` default build contract, plus a transactional persisted PGN ingestion parity harness comparing CBVault's legacy splitter against PgnVault into the same durable writable target while keeping CBVault a strictly read-only ChessBase reader.

## What Changes

- Preserve CBVault's existing ChessBase-style PGN output as the default (`PgnExportProfile::ChessBase`) and preserve CBVault's Rust `1.88` MSRV on the default feature set.
- Gate the `pgnvault-core` / `pgnvault-driver` integration behind an opt-in `pgnvault` crate feature (`cbvault` and `cbvault-cli`, requiring Rust `1.89+` when enabled).
- Add opt-in canonical PGN export (`PgnExportProfile::Canonical`) powered directly by `pgnvault-driver::format_game_canonical` over decoded `NativeRecord`s with zero intermediate PGN text rendering or reparse.
- Surface explicit omitted-annotation diagnostics via `CanonicalLossReport` (`format_native_record_canonical_with_report`, `Database::game_pgn_with_profile_report`, `ExportStats::canonical_loss`, and CLI stderr/JSON reporting) whenever non-strict canonical export omits ChessBase-only non-PGN annotations or unresolved attachments; strict mode (`--strict-canonical`) rejects such games explicitly.
- Keep byte-preserving passthrough scoped strictly to retained original PGN text (binary `.cbh`/`.2cbh` databases never claim passthrough).
- Add transactional `cbvault::pgn::ingest` (`PgnIngestEngine::{LegacySplit, PgnVaultNative}`, `ingest_pgn_to_workspace`, `ingest_pgn_bulk_to_workspace`, `ingest_pgn_idempotent_to_workspace`) backed by `PgnDatabase`'s single durable two-phase manifest transaction (`commit_batch` / `commit_bulk_batch` / `commit_bulk_idempotent`) so invalid input or cancellation never corrupts a preexisting destination workspace.

## Impact

- Targets proposed next release version `0.8.0` (owner approval required before tagging or publishing; `0.7.0` remains published at `39bddee0`).
- Pre-publication qualification pins `pgnvault-core` and `pgnvault-driver` to the immutable `forceply/pgnvault` qualification commit; prior to `cbvault 0.8.0` crates.io publication, those pins switch to published `=0.1.0` crates in strict release order (`pgnvault-core =0.1.0` -> `pgnvault-driver =0.1.0` -> `pgnvault =0.1.0` -> `cbvault 0.8.0`).
- Neither branch auto-publishes; CBVault remains strictly read-only for ChessBase `.cbh`/`.2cbh` files.
