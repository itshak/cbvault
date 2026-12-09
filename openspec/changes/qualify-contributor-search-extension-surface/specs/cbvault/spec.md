## ADDED Requirements

### Requirement: Native move-event extension profile

CBVault SHALL expose checked native move events using the existing ChessDB
borrowed event, occurrence and demand contracts without requiring owned game
materialization. Ordinary built-in queries SHALL NOT require the extension
visitor or compute unused event facts.

#### Scenario: Contributor defines a native operation
- **WHEN** a downstream crate defines a versioned read-only operation over a native session
- **THEN** it can negotiate and execute the operation using existing ChessDB types and CBVault native events
- **AND** unrequested facts are not materialized

#### Scenario: Canonical move identity
- **WHEN** native replay visits a checked move in a custom start, mainline or nested variation
- **THEN** the event carries the snapshot, canonical occurrence path, before and after boards, move identity and requested numbering
- **AND** requested derived facts follow GigaChess semantics

### Requirement: Explicit extension boundaries

CBVault SHALL reject unsupported generic extension predicates before native
scanning. Typed native operations SHALL preserve request, driver and visitor
error distinctions and cooperative cancellation.

#### Scenario: Unsupported extension
- **WHEN** a query contains an unimplemented extension predicate
- **THEN** capability validation refuses the query before scanning

#### Scenario: Committed callback prefix
- **WHEN** a visitor fails or cancels after receiving native events
- **THEN** the traversal does not report complete success
- **AND** visitor failures retain their independent type

### Requirement: No regression on existing native paths

The extension profile SHALL retain exact output and all existing correctness,
latency and resource qualification gates before publication.

#### Scenario: Existing workload qualification
- **WHEN** the final candidate is compared with the accepted native baselines
- **THEN** all applicable correctness and performance gates must pass without compensating improvements or relaxed thresholds
