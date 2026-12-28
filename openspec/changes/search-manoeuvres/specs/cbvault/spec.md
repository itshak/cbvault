# search-manoeuvres

## ADDED Requirements

### Requirement: Games are found by a sequence of moves

`cbvault search --manoeuvre` and `NativeQuerySession::search_manoeuvre` SHALL
keep a record only when the query holds and one of its searched lines
contains a distinct move for every step, inside the move window and with at
most the given length in plies between the first and the last.

#### Scenario: Ordered steps
- **WHEN** `--manoeuvre "bPh7h6; wNg1f3" --manoeuvre-length 3` is given
- **THEN** a game is kept only if Nf3 follows h6 within three plies

#### Scenario: Any order
- **WHEN** `--manoeuvre-any-order` is given
- **THEN** the steps may occur in any order, and one move never satisfies two steps

#### Scenario: Move window
- **WHEN** `--manoeuvre-moves 4-10` is given
- **THEN** 3...h6 is inside the window and 10...h6 is outside

#### Scenario: Negated step
- **WHEN** `--manoeuvre "wP????=N; ~b?????xN"` is given
- **THEN** a game is kept when White promotes to a knight and no black capture of a knight follows within the length

#### Scenario: Variations
- **WHEN** `--include-variations` is given
- **THEN** every variation is searched as one line from the start of the game, without the moves it replaces

### Requirement: Undefined manoeuvres are refused before reading records

Boxes that need an engine and combinations whose meaning is not established
SHALL return a typed unsupported error, and malformed steps a typed invalid error.

#### Scenario: Win box
- **WHEN** `--manoeuvre "wNb1a3^"` is given
- **THEN** the search fails with an unsupported error and prints no match

### Requirement: The existing CLI contract is unchanged by manoeuvres

`search --help` and every existing option and output SHALL stay byte-identical.

#### Scenario: Help topic
- **WHEN** `cbvault search --help manoeuvres` is run
- **THEN** the options of the page are listed, and `cbvault search --help` does not mention them
