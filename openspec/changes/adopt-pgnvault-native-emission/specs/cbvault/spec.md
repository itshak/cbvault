# CBVault native PGN emission

## ADDED Requirements

### Requirement: Default PGN export uses the native shared writer

CBVault SHALL route qualified default PGN generation through PgnVault Core's ChessBase-compatible emission without an obligatory owning logical game or text reparse.

#### Scenario: Binary native record
- **WHEN** CBVault decodes a supported CBH or 2CBH record
- **THEN** its borrowed native producer SHALL feed the shared writer using the already validated GigaChess facts
- **AND** binary decoding and storage-specific annotation resolution SHALL remain in CBVault

### Requirement: Published output and failure behavior remain exact

CBVault SHALL preserve the published default ChessBase-style PGN bytes and native failure semantics on admitted inputs.

#### Scenario: Equal export across read modes and workers
- **WHEN** the previous published writer and candidate export the same admitted database
- **THEN** bytes, ordering, records, failures and applicable GUI tag output SHALL match
- **AND** parallel workers SHALL emit the same bytes as the sequential path

#### Scenario: Unsupported or malformed native record
- **WHEN** a record cannot be safely decoded or formatted
- **THEN** CBVault SHALL preserve the previous explicit failure behavior without reporting a silently truncated successful export

### Requirement: Shared PGN splitting remains compatible

CBVault SHALL use PgnVault's reusable PGN lexical boundary processing rather than a second production splitter when parity is qualified.

#### Scenario: Existing PGN inputs
- **WHEN** callers split admitted PGN inputs
- **THEN** the established byte ranges SHALL match on equivalent inputs
- **AND** intentionally corrected edge behaviors SHALL have independent tests and explicit documentation

### Requirement: Release requires comparable end-to-end export improvement

CBVault SHALL demonstrate meaningful speedup of its actual default output against 0.7.0 while preserving exact correctness and resource budgets.

#### Scenario: Pinned corpus qualification
- **WHEN** the registered dependency candidate is run in paired 100k and 1M native export tests
- **THEN** byte parity, individual performance measures, regressions and confidence intervals SHALL be reported
- **AND** a failed performance or compatibility gate SHALL hold release pending owner disposition
