# search-material

## ADDED Requirements

### Requirement: The "Material" page is answered on the main line

The library SHALL accept a `MaterialQuery` on `GameDataQuery::material` and SHALL keep a game when the material and pawn boxes hold in `length` consecutive main-line positions from the start through move `last`, combined with every other criterion of the query.

#### Scenario: Rook endings
- **WHEN** both sides ask for no queen, one rook, no bishop and no knight
- **THEN** exactly the games whose main line reaches such a position are kept
- **AND** the start position counts

#### Scenario: Difference
- **WHEN** "Difference" is ticked
- **THEN** Black's boxes are compared with Black's count minus White's

### Requirement: Canonical material geometry and temporal semantics

Material matching SHALL use ADR-009 inclusive move labels, start eligibility,
record scope and consecutive-position persistence, on the main line only.
Combined Position and Material pages SHALL be independently existential
within the same record and share one replay; Position may traverse variations
without evaluating Material in those variations. The library SHALL reject
different numbering modes for the two pages. Pruning SHALL never discard
a possible match, including a future promotion.

#### Scenario: Backward pawn support
- **WHEN** a pawn's advance square is attacked by an enemy pawn and no friendly pawn lies beside or behind it on an adjacent file
- **THEN** the pawn satisfies Backward under the documented canonical definition
- **AND** an unrelated friendly pawn on a distant file does not change that result

#### Scenario: Colour-independent total
- **WHEN** Total and Ignore colours are enabled with side-specific pawn boxes
- **THEN** combined piece counts are independent of orientation and the pawn boxes may match in either orientation

#### Scenario: Invalid modes
- **WHEN** Total and Difference are both enabled or an absolute count requires a negative value
- **THEN** the query fails validation before database I/O

#### Scenario: Variation-only material change
- **WHEN** the Position page matches in a variation but Material requires a capture that occurs only in a variation
- **THEN** the game does not match the combined query

### Requirement: Unestablished boxes are refused

The library SHALL refuse "Tablebases", "Blocked" and "Not blocked" with an unsupported-query error rather than guess what ChessBase finds.

#### Scenario: Blocked is asked for
- **WHEN** a query ticks "Blocked"
- **THEN** the search fails with `QueryError::Unsupported` before reading the database
