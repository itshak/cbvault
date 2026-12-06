## ADDED Requirements

### Requirement: One canonical native query contract
CBVault SHALL use the ChessDB query contract for its public search operations.

#### Scenario: Unsupported query on an empty source
- **WHEN** a query contains unsupported semantics, even beneath negation
- **THEN** validation SHALL reject the query before record execution

#### Scenario: Release of the consolidated public API
- **WHEN** a release candidate is approved for publication
- **THEN** qualified search functionality SHALL be available through the canonical model
- **AND** obsolete public query models SHALL be absent

### Requirement: Native annotation evidence
Native annotation execution SHALL preserve structural errors and provenance.

#### Scenario: Scoped annotation predicates
- **WHEN** multiple scoped predicates require attachment topology for the same record
- **THEN** the native session SHALL reuse the decoded topology without inventing paths
- **AND** required malformed facts SHALL fail closed

### Requirement: Qualified release authorization
Registry publication SHALL require exact-revision qualification and explicit owner authorization.

#### Scenario: Ordinary branch push
- **WHEN** development commits are pushed
- **THEN** no package SHALL be published automatically
