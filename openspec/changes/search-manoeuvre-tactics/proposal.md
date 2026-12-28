# The "Tactics" boxes of the "Manoeuvres" page

## Why

The page can also ask that a step be a sacrifice, a pin, a double attack and so on.
`search-manoeuvres` left these boxes out. ChessBase does not publish their rules.

## What Changes

- `cbvault::query` gains `Themes` and `move_themes`: which of fifteen classical
  themes, *Loses material* and *Sacrifice* a legal move has, by explicit definitions
  over the position before and after it, on GigaChess 0.6's exchange evaluation,
  pins and x-rays.
- `ManoeuvreStep` gains `themes` and `sacrifice`, and the step notation the letters
  ChessBase shows (`pin`, `frk`, `soh`, `!`…), which may be combined with each other
  and with the other suffixes. No option is added to the CLI.

## Not mapped by this change

- ChessBase's own selection. Its boxes behave like an engine search; the documented
  definitions do not promise its results, and their distance is reported.
- **Win** and **Only move** stay refused.
- **Sacrifice** on the "Position" page stays refused: it is another box.

## Evidence

The box names and letters shown by ChessBase '27, and the contributor's searches over
single moves in the same program, summarized as counts in `docs/search.md`. No licensed
database content is committed.
