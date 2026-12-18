# Read a game's moves without its names

## Why

`Database::game` resolves the white and black players, the event, site,
annotator and source of every game it reads. A caller that reads many games
and shows none of them, such as a position search over a filtered set of ids,
pays for those lookups on every game: on a 2CBH set they are five `.2lid`
reads per game, scattered across a file larger than many page caches.

## What Changes

- `Database::game_moves(id, buf)` returns the header, start position and main
  line of game `id` with empty names and no annotations, through the same
  record frame and scratch handling as `Database::game`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `cbvault`: a moves-only game read.

## Impact

Additive public method. Existing reads are unchanged.
