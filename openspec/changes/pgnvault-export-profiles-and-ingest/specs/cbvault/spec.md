# pgnvault-export-profiles-and-ingest

## ADDED Requirements

### Requirement: Explicit PGN export profiles preserve the ChessBase default and Rust 1.88 default build
CBVault SHALL keep ChessBase-style PGN (`PgnExportProfile::ChessBase`) as the default export profile, SHALL preserve Rust `1.88` compatibility on the default feature set, and SHALL expose an opt-in canonical profile (`PgnExportProfile::Canonical` under the `pgnvault` feature) powered directly by `pgnvault-driver` over decoded ForcePly records with zero intermediate PGN rendering or reparse.

#### Scenario: Default export remains unchanged
- **WHEN** a caller runs `cbvault pgn <db>` or `export_span_report_with_profile` with `PgnExportConfig::default()`
- **THEN** the emitted bytes SHALL be byte-identical to CBVault's existing ChessBase-style export

#### Scenario: Opt-in canonical export is deterministic across workers
- **WHEN** a caller exports a heterogeneous annotated database with `PgnExportProfile::Canonical` across 1, 2, 4, and 8 workers
- **THEN** every worker count SHALL emit byte-identical canonical Edwards 1994 PGN in exact ascending record order

#### Scenario: Unrepresentable content and non-strict annotation omissions are never silent
- **WHEN** canonical export encounters a null move, a before-move comment, an incompatible `--gui-tags` flag, or (in strict mode) ChessBase-only non-PGN annotations or unresolved attachments
- **THEN** CBVault SHALL return an explicit error, and in non-strict mode SHALL report exact omitted annotation counts via `CanonicalLossReport` and CLI stderr/JSON diagnostics

### Requirement: Transactional persisted PGN ingest validates before durable manifest publication
CBVault SHALL provide a read-only-ChessBase-preserving persisted PGN ingest comparison (`LegacySplit` vs `PgnVaultNative`) backed by `PgnDatabase`'s single durable manifest commit protocol under identical input, parse mode, budget, and cancellation policies.

#### Scenario: Preexisting destination survives invalid Strict ingest and cancellation
- **WHEN** a valid workspace receives a subsequent `Strict` ingest containing an illegal move or a cancelled ingest request
- **THEN** the call SHALL return an error, the preexisting destination generation and bytes SHALL remain intact and readable on reopen, and no invalid row SHALL be persisted or counted as committed

#### Scenario: Tolerant ingest commits only valid games with exact diagnostics
- **WHEN** `Tolerant` ingest processes mixed valid and invalid games
- **THEN** only valid games SHALL be durably committed, `games_committed`, `total_games`, `rejected_records`, and `diagnostics` SHALL match exact counts, and reopening SHALL return identical `PlayableRecord`s across both engines
