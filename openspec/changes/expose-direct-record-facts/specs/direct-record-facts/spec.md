## ADDED Requirements

### Requirement: Direct native facts
The reader SHALL expose complete borrowed native annotation facts and canonical attachment identities without PGN.

#### Scenario: Cancellation
- **WHEN** cancellation occurs during replay
- **THEN** the operation SHALL report cancellation instead of successful partial completion

#### Scenario: Unresolved attachment
- **WHEN** a native index has no resolved move
- **THEN** the raw identity SHALL remain explicit
