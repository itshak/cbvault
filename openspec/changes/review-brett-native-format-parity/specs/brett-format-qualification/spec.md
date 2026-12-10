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

### Requirement: Permanent independent comparison infrastructure
The qualification suite SHALL pin the independent reference and baseline revisions, retain corpus provenance and exact member hashes, distinguish native result mismatches from unsupported projections, and report paired operation-level timing distributions with identical-work controls.

#### Scenario: A comparison covers a private database
- **WHEN** a local agent runs the suite against a licensed database
- **THEN** inputs, exports, raw names, annotations and reference output remain on the local machine and no public workflow receives them.

#### Scenario: A reference operation omits content
- **WHEN** a reference driver cannot decode a required annotation kind or performs different work
- **THEN** results SHALL state the coverage difference and SHALL NOT claim equivalent throughput or complete parity.

### Requirement: Writer acceptance
A production writer SHALL NOT be enabled by this investigation. Any proposed writer SHALL use native ChessDB logical records, GigaChess, explicit loss refusal, isolated staging and separately qualified creation scopes.

#### Scenario: A sidecar is needed to recover representable annotations
- **WHEN** a proposed writer stores annotations outside the ChessBase native files
- **THEN** the implementation SHALL NOT qualify as complete native writing support.

#### Scenario: A staged companion replacement is interrupted
- **WHEN** an error, cancellation or process termination occurs before or during publication
- **THEN** the qualification SHALL independently establish whether the target remains complete and recoverable, and SHALL NOT infer crash atomicity from rollback on returned errors.
