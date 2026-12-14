## ADDED Requirements

### Requirement: Transactional append on decoding errors
Public archive decoding functions SHALL preserve the original output prefix and discard all appended bytes on returned error.

#### Scenario: Malformed block follows valid output
- **WHEN** a decoder appends valid bytes before encountering a returned decoding error
- **THEN** the output bytes equal the pre-call prefix

### Requirement: Historical qualification
The release candidate SHALL preserve exact results and pass the existing paired historical performance gates on GitHub Actions.

#### Scenario: Candidate has adverse performance
- **WHEN** an independently measured historical cell fails its existing gate
- **THEN** publication is blocked pending correction or explicit owner trade-off approval
