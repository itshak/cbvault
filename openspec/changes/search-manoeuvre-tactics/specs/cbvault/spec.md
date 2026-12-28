# search-manoeuvre-tactics

## ADDED Requirements

### Requirement: A step may ask for tactical themes

A manoeuvre step SHALL accept `!` and the letters of the documented themes. A move
satisfies the step only if it has at least one of the themes given, is a sacrifice when
`!` is given, and satisfies every other part of the step.

#### Scenario: Two themes
- **WHEN** `--manoeuvre "w?????pinfrk"` is given
- **THEN** a white move that is a pin or a double attack satisfies the step

#### Scenario: Theme and check
- **WHEN** `--manoeuvre "wN????+frk"` is given
- **THEN** only a knight move that gives check and is a double attack satisfies the step

#### Scenario: Unknown or repeated letters
- **WHEN** a step ends in letters that name no theme, or names one twice
- **THEN** the search fails with an invalid error before reading a record

### Requirement: Themes are explicit definitions

The definition of every theme SHALL be documented, with the statement that it does not
promise ChessBase's results, and SHALL depend only on the position before the move, the
move, and for *Zwischenzug* the previous capture.

#### Scenario: Exchange sacrifice
- **WHEN** a rook takes a protected knight
- **THEN** the move is a sacrifice and loses material

#### Scenario: Even trade
- **WHEN** a bishop takes a protected knight
- **THEN** the move is neither
