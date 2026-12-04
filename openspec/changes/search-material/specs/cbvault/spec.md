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

### Requirement: Unestablished boxes are refused

The library SHALL refuse "Tablebases", "Blocked" and "Not blocked" with an unsupported-query error rather than guess what ChessBase finds.

#### Scenario: Blocked is asked for
- **WHEN** a query ticks "Blocked"
- **THEN** the search fails with `QueryError::Unsupported` before reading the database
