## ADDED Requirements

### Requirement: Native date integrity
A reader SHALL distinguish an unknown date from a corrupt native date.

#### Scenario: Invalid month
- **WHEN** a packed date contains a nonzero invalid month
- **THEN** a needed date fact SHALL be undecodable
- **AND** neither a presence test nor negation SHALL convert it into a definite match

#### Scenario: Unknown components
- **WHEN** all native date components are zero
- **THEN** the shared date fact SHALL remain missing
