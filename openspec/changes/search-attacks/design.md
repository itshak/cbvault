# Design

## What aims at a square

`aimed_at` starts from the men of both sides that attack the square. Every pawn,
bishop, rook and queen among them is then taken off its line, and the men that
appear behind it are added, until nothing new appears. A king or a knight opens no
line. This is the count measured in ChessBase: a line passes through a man of either
side that itself aims at the square. Pins and the legality of a king's capture are
not considered. Each round adds at least one man, so the loop is bounded.

## Matching

One rule covers both forms of the page: each kind is present at least as often as
asked, and the total is at least the sum asked plus *Additional*, or exactly that sum
with *No other attackers or defenders*. Both sides are read on the same man in the same
position.

A position is rejected before any line is computed when the target is absent or a side
has fewer men than asked.

## Replay

The predicate reads one board, so a line keeps no state: the starting position and
every position after a move are tested. Without variations the walk stops at the end
of the main line. Nothing is allocated and no cached hash or checkers are asked for.

## Sharing the second stage

The bounded waves of `search_manoeuvre` move to one private function that takes the
test to run on each kept record, so both pages, alone or together, share the order,
limit, cancellation and diagnostics contract. Records are replayed once per page.
