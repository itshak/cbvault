## ADDED Requirements

### Requirement: Frozen maintenance contract
CBVault 0.6 SHALL preserve its accepted public library and CLI surface and observable semantics in routine maintenance and contributor changes. Intentional breaking evolution SHALL require a separate owner-approved minor-release change consistent with ADR-008.

#### Scenario: Routine change breaks the API
- **WHEN** a PR removes an accepted public item, tightens a bound, breaks an external implementation, or changes established behavior
- **THEN** compatibility or behavioral qualification SHALL fail
- **AND** the change SHALL NOT merge as routine 0.6 maintenance.

#### Scenario: Additive extension
- **WHEN** a contributor proposes a compatible extension
- **THEN** existing callers and canonical behavior SHALL remain valid
- **AND** shared chess and database contracts SHALL remain owned by their respective upstream projects.

### Requirement: Reproducible contributor qualification
Contributors SHALL be able to run documented tests on public generated or redistribution-approved fixtures without private data or credentials.

#### Scenario: External fork PR
- **WHEN** a contributor opens a PR
- **THEN** read-only hosted checks SHALL verify compatibility, correctness, provenance and applicable performance
- **AND** required review and status checks SHALL prevent unqualified merge or publication.

### Requirement: Complete CBVault package qualification
The release SHALL include verified registry-only archives for cbvault-format, cbvault-chess, cbvault and cbvault-cli.

#### Scenario: External installation
- **WHEN** the four candidate archives are staged
- **THEN** library consumer and CLI installation and execution SHALL pass with one canonical foundational type identity
- **AND** nonpublish fixture crates and production source overrides SHALL be excluded.
