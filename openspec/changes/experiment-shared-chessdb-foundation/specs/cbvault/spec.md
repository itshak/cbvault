## ADDED Requirements

### Requirement: Experimental native shared foundation
CBVault SHALL retain independent native storage, decode and search while
experimenting with direct shared types and pure query primitives.

#### Scenario: Shared query accepted
- **WHEN** the caller supplies a supported shared position predicate
- **THEN** the native search accepts that nominal type directly
- **AND** it does not require a wrapper or owned record conversion.

### Requirement: Coordinated deferred API adoption
Breaking convergence changes SHALL remain in a dedicated experimental branch
until the owner approves the mature coordinated release.

#### Scenario: Ordinary contributor development
- **WHEN** normal CBVault development continues
- **THEN** the convergence branch is synchronized without rewriting other branches
- **AND** native production APIs are not changed by the experiment.

#### Scenario: Qualification completed
- **WHEN** experimental correctness and performance tests pass
- **THEN** the branch remains unmerged until practical maturity, migration and owner readiness gates pass.

### Requirement: Native semantic and performance qualification
The experiment SHALL compare equivalent native queries with independent
membership and occurrence verification, allocation and latency evidence.

#### Scenario: Result identity width change
- **WHEN** a wider public identifier is evaluated
- **THEN** it is emitted directly without a second full result vector
- **AND** source-local identity and checked native narrowing are preserved.
