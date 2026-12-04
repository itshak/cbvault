## ADDED Requirements

### Requirement: Canonical ChessBase-style "Position" search

The library SHALL answer ChessBase-style partial-position searches combined
with the "Game data" fields over a classic (`.cbh`) or 2CBH (`.2cbh`)
database: a "Look for", an "Or" and an "Exclude" board of men on squares
(piece of a colour or colour-specific joker); horizontal and vertical mirrors;
a bounded inclusive move window `First..=Last`; consecutive-position
persistence `Length`; configurable move numbering (`MoveNumbering::Fen` or
`MoveNumbering::Relative`); configurable playable record eligibility
(`RecordScope::Games`, `RecordScope::Analysis`, or
`RecordScope::GamesAndAnalysis`); and optional variation traversal
(`include_variations`). The results SHALL be independent of physical format,
search indexes, I/O mode, and worker thread count, and SHALL match an
independent canonical oracle.

#### Scenario: Boards and jokers
- **WHEN** the "Look for" board holds men, the "Or" board alternatives and the "Exclude" board men
- **THEN** a position holds the fragment when every "Look for" man stands on its square, at least one "Or" man (if any) stands on its square, and no "Exclude" man does
- **AND** a joker matches any man of its colour, and squares left empty are unconstrained.

#### Scenario: Mirrors
- **WHEN** "Horizontal" is set
- **THEN** the fragment reflected across the horizontal axis (ranks 1↔8), with the colours swapped, also matches
- **AND** with "Vertical" set, the fragment reflected across the vertical axis (files a↔h) also matches.

#### Scenario: Bounded First, Length and Last
- **WHEN** First, Length and Last are given
- **THEN** only positions whose assigned move number lies in the bounded inclusive interval `First..=Last` are counted (including initial and final positions when their move number lies in `First..=Last`)
- **AND** `Last` is never silently expanded to `First + 1`, nor is an extra White move beyond `Last` searched
- **AND** the fragment must hold in `Length` consecutive counted positions within `First..=Last` (a persistence run cannot begin before `First` or extend past `Last`)
- **AND** `MoveNumbering::Fen` (default) labels positions from the initial board's FEN fullmove number while `MoveNumbering::Relative` labels the start position and first move as move 1, advancing the next move number only after Black moves (including null moves). A reached board is labelled with the move just played, not the next move in its FEN; e.g. both boards after 1.e4 and 1...e5 belong to move 1.

#### Scenario: Record eligibility
- **WHEN** `record_scope` is `Games` (default), `Analysis`, or `GamesAndAnalysis`
- **THEN** only live records of the selected playable kind(s) are searched
- **AND** deleted records and guiding texts are excluded from position searches
- **AND** missing metadata on analysis records does not silently satisfy header filters that require it.

#### Scenario: Mainline and variations
- **WHEN** `include_variations` is `false` (default)
- **THEN** a fragment standing only in a variation does not match
- **AND** when `include_variations` is `true`, variations are evaluated with branch-local move numbering and persistence state so persistence never spans unrelated branches, and matching game IDs are deduplicated and ordered.

#### Scenario: Unanswerable pages are refused
- **WHEN** "Sacrifice" is set
- **THEN** the query is refused with `QueryError::Unsupported`
- **AND** empty boards, two men on one "Look for" square, First after Last, or combining `text_records` with a non-default `record_scope` are refused with `QueryError::Invalid`.

#### Scenario: The replay stops early
- **WHEN** the answer is known before the end of the line
- **THEN** the replay of that game stops, unless a matching fragment still needs the final main-line position checked
- **AND** a validated initial board is evaluated before decoding the first move; a corrupt unneeded suffix does not invalidate a settled answer.
