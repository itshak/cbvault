## ADDED Requirements

### Requirement: Selective native fragment evaluation
The fragment matcher SHALL evaluate only relevant bitboard lanes without
changing public query types or canonical semantics.

#### Scenario: Compiled query with sparse board
- **WHEN** required, alternative or excluded pieces occupy a subset of lanes
- **THEN** the native matcher evaluates those lanes without per-position allocation
- **AND** the ordered membership and replay semantics agree with the reference implementation.
