## ADDED Requirements

### Requirement: Evidence-led cross-driver performance transfer
The project SHALL evaluate relevant measured discoveries from sibling drivers while preserving canonical semantics and native performance.

#### Scenario: Sibling reports an improvement
- **WHEN** a finding has a pinned source revision and measured evidence
- **THEN** inventory existing coverage and test applicability using independent semantic parity and paired performance
- **AND** retain the existing implementation if the experiment imposes a credible regression

#### Scenario: Evidence is incomplete
- **WHEN** an applicable correctness or performance gate is missing
- **THEN** the finding remains work in progress and does not change release acceptance