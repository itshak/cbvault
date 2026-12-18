## ADDED Requirements

### Requirement: Moves-only game read

`Database::game_moves` SHALL return a game's header, start position and main
line exactly as `Database::game` does, on both classic and 2CBH sets, without
resolving entity names or reading annotations. The names in the returned game
SHALL be empty, including when the buffer was used by an earlier full read.

#### Scenario: Same moves, no names
- **GIVEN** a game whose full read resolves its players and event
- **WHEN** the same buffer is then used for `game_moves` of that game
- **THEN** the moves, start position and header id are the full read's
- **AND** the white, black and event names are empty
