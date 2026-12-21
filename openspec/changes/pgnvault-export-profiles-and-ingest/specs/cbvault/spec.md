# pgnvault-export-profiles-and-ingest

## ADDED Requirements

### Requirement: Explicit PGN export profiles preserve the ChessBase default
CBVault SHALL keep ChessBase-style PGN (`PgnExportProfile::ChessBase`) as the default export profile and SHALL provide an explicit opt-in canonical profile (`PgnExportProfile::Canonical`) powered directly by `pgnvault-driver` over decoded ForcePly records with zero intermediate PGN rendering or reparse.

#### Scenario: Default export remains unchanged
- **WHEN** a caller runs `cbvault pgn <db>` or `export_span_report_with_profile` with `PgnExportConfig::default()`
- **THEN** the emitted bytes SHALL be byte-identical to CBVault's existing ChessBase-style export

#### Scenario: Opt-in canonical export is deterministic across workers
- **WHEN** a caller exports a heterogeneous annotated database with `PgnExportProfile::Canonical` across 1, 2, 4, and 8 workers
- **THEN** every worker count SHALL emit byte-identical canonical Edwards 1994 PGN in exact ascending record order

#### Scenario: Unrepresentable content is rejected explicitly
- **WHEN** canonical export encounters a null move, a before-move comment, an incompatible `--gui-tags` flag, or (in strict mode) ChessBase-only non-PGN annotations or unresolved attachments
- **THEN** CBVault SHALL return an explicit error instead of silently dropping data

### Requirement: Persisted PGN ingest parity compares equal work into the same writable target
CBVault SHALL provide a read-only-ChessBase-preserving persisted PGN ingest comparison (`LegacySplit` vs `PgnVaultNative`) writing into the same durable `PgnDatabase` workspace target under identical input, parse mode, budget, and cancellation policies.

#### Scenario: Identical persisted readback after reopen
- **WHEN** both `LegacySplit` and `PgnVaultNative` ingest the same valid annotated PGN corpus into fresh workspaces and both workspaces are reopened
- **THEN** both reopened targets SHALL return identical game counts, `GameId`s, order, headers, move trees, variations, comments, and NAGs
