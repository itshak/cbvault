## ADDED Requirements

### Requirement: Native loss-refusing creation
The writer SHALL consume native ChessDB logical records using GigaChess as the
sole production chess core, and preserve all representable content in its
qualified target generation without requiring PGN or nonnative sidecars.

#### Scenario: Unsupported content
- **WHEN** a record or field cannot be represented completely in the selected generation
- **THEN** creation SHALL fail explicitly without publishing a partial database.

#### Scenario: Native rich annotations
- **WHEN** a supported annotated record is written
- **THEN** independent native readers SHALL observe the same annotation values and attachment identities.

### Requirement: Complete companion set
The writer SHALL validate checked offsets, entity references, entity indexes,
metadata and record counts, and publish only a complete new companion family.

#### Scenario: Destination already exists
- **WHEN** any existing destination conflicts with the new database
- **THEN** publication SHALL refuse replacement and preserve existing content.

#### Scenario: Interrupted creation
- **WHEN** cancellation, disk failure or process interruption occurs
- **THEN** no partial database SHALL be exposed as successfully created; recovery SHALL distinguish owned staging from published output.

### Requirement: Independently qualified milestones
Classic CBH, modern 2CBH and archive creation SHALL each be independently
qualified before production exposure, with actual ChessBase interoperability,
field-level native round trips, fault injection and paired reader non-regression.

#### Scenario: Incomplete milestone
- **WHEN** a milestone has an unqualified representable field or reader regression
- **THEN** it SHALL remain experimental and disabled in production.

### Requirement: Reader and mutation isolation
Writer dependencies SHALL remain isolated from default reader paths.
Existing database mutation SHALL remain outside this creation change.

#### Scenario: Read-only consumer
- **WHEN** a consumer builds without writer support
- **THEN** its reader dependency graph, API semantics and qualified performance SHALL remain unchanged.
