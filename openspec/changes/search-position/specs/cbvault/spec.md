## ADDED Requirements

### Requirement: A ChessBase-style "Position" search

The library SHALL answer the "Position" page of ChessBase's search dialog,
combined with the "Game data" fields, over a classic or a 2CBH database: a
"Look for", an "Or" and an "Exclude" board of men on squares, where a man is a
piece of a colour or any man of a colour; horizontal and vertical mirrors; and
First, Length and Last. A game SHALL match when, among the positions of its
main line counted by ChessBase's window (from the start through move
max(Last, First + 1), plus the position after White's following move), the
fragment holds in at least Length consecutive positions. The results SHALL be the same at any
thread count and SHALL equal an exhaustive gigachess replay of the main line.

#### Scenario: Boards and jokers
- **WHEN** the "Look for" board holds men, the "Or" board alternatives and the "Exclude" board men
- **THEN** a position holds the fragment when every "Look for" man stands on its square, at least one "Or" man (if any) stands on its square, and no "Exclude" man does
- **AND** a joker matches any man of its colour, and squares left empty are unconstrained.

#### Scenario: Mirrors
- **WHEN** "Horizontal" is set
- **THEN** the fragment reflected across the horizontal axis (ranks 1↔8), with the colours swapped, also matches
- **AND** with "Vertical" set, the fragment reflected across the vertical axis (files a↔h) also matches.

#### Scenario: First, Length and Last
- **WHEN** First, Length and Last are given
- **THEN** the positions from the start through move max(Last, First + 1) count, and the position after White's following move
- **AND** the fragment must hold in Length consecutive counted positions.
- **AND** an explicit strict window instead counts only positions labelled with a move number in First..=Last (the start board is labelled with its own fullmove number).

#### Scenario: Only the main line
- **WHEN** a fragment stands only in a variation
- **THEN** the game does not match.

#### Scenario: Unanswerable pages are refused
- **WHEN** "Sacrifice" is set
- **THEN** the query is refused with `QueryError::Unsupported`
- **AND** empty boards, two men on one "Look for" square, or First after Last are refused with `QueryError::Invalid`.

#### Scenario: The replay stops early
- **WHEN** the answer is known before the end of the main line
- **THEN** the replay of that game stops, unless a matching fragment still needs the final position checked.
- **AND** a validated initial board is evaluated before decoding the first move; a corrupt unneeded suffix does not invalidate a settled answer.
