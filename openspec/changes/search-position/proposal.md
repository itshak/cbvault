## Why

The "Game data" search answers the header fields of ChessBase's search dialog,
but its **Position** page is the one a player reaches for when studying a
structure or a pattern: a partial position ("a white bishop on h7 with the
black king on g8", "an isolated d-pawn") that must stand on the board at some
point of a game. The page has three boards ("Look for", "Or", "Exclude"),
jokers for any man of a colour, horizontal and vertical mirrors, and a window
of moves with a minimum length. Roadmap item 5,
`advanced-position-search-and-index-feeds`, asks for exactly this kind of
explicitly defined partial-board predicate, with gigachess replay as the
oracle; this change delivers the dialog's page as one such predicate.

## What Changes

- `cbvault::query::PositionQuery`, one value per control of the page, set on
  `GameDataQuery::position` and combined with every "Game data" field:
  - `Fragment`s of `Man`s (a piece of a colour, or a joker) on squares;
  - `mirror_horizontal` (ranks, colours swapped), `mirror_vertical` (files);
  - `first`, `length`, `last`, with the dialog's defaults (1, 1, 40);
  - `sacrifice`, refused with `QueryError::Unsupported` (ChessBase's own
    look-ahead; not established).
- The fragment compiles to bitboards per orientation, and the existing replay
  stage (the one that classifies mate, stalemate and check) tests it on every
  position of the main line in the same single replay, stopping as soon as the
  answer is known.
- `parse_fragment`: the text form of a board (`Kg1 Rf1 Pf2g2h2 bh7 xe5`).
- `cbvault search` gains `--look-for`, `--or`, `--exclude`, `--mirror h|v|hv`,
  `--first-move`, `--length`, `--last-move` and `--sacrifice`.
- Fixture and whole-database benchmarks for the position stage, and a
  before/after measurement of the shared replay stage.

**Not changed:** the header stage, the bridge, and the replay walker. The
ending stage's sink is extended, not replaced: an ending-only query does the
same work as before.

## Capabilities

### Modified Capabilities
- `cbvault`: the ChessBase-style search gains the "Position" page.

## Impact

- New: `crates/cbvault/src/query/position.rs`,
  `crates/cbvault/tests/query_position.rs`.
- Touched: `query/{mod,header,scan,ending,parse}.rs`,
  `crates/cbvault-cli/src/search.rs`, `crates/cbvault-cli/tests/cli_search.rs`,
  `crates/cbvault/benches/query.rs`, `docs/search.md`, README, CHANGELOG,
  `docs/provenance.md`.
- Additive API: one new field on `GameDataQuery` (a struct literal without
  `..Default::default()` must add it). No new dependency.
