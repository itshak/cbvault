## ADDED Requirements

### Requirement: Independent format parity
CBVault SHALL establish reproducible independent evidence for reported discrepancies and preserve correct native record semantics.

#### Scenario: Reported discrepancy is not reproduced
- **WHEN** the current reader is compared with independently expected fixture content
- **THEN** record the observed result and version without labeling an unconfirmed report a current defect.

### Requirement: Provenance and performance gate
Adopted implementations SHALL retain compatible original notices and pass semantic parity and paired performance qualification.

#### Scenario: Candidate fails parity or performance
- **WHEN** an upstream candidate changes expected content or regresses an existing qualified workload
- **THEN** reject the candidate until corrected and requalified.

### Requirement: Writer feasibility boundary
The investigation SHALL preserve read-only production policy pending separately approved write scope.

#### Scenario: Partial writer loses annotations
- **WHEN** an external writer cannot represent required annotations or records
- **THEN** document that loss and withhold production adoption.
