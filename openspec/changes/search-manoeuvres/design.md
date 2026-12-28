# Design

## State per line

A line of play is a stream of moves; each move yields the set of steps it
satisfies. The matcher keeps one ply per cell:

- **Ordered:** cell `i` is the latest start of a match of steps `0..=i`. The
  latest start is enough: any continuation that fits an earlier start fits it.
  Steps are updated last to first, so a move never serves two steps.
- **Any order:** one cell per subset of steps (at most 8 steps), with the
  latest first ply, updated from larger to smaller subsets.
- **Trailing Not:** the earliest first step still waiting. It matches once the length
  has passed, or the line ends, without the absent move.

Mirror runs a second, exchanged copy of the steps with cells of its own.

## Cost

Origin square and side are tested before the move event is built. Check, mate and
stalemate are computed only for a move that passed every cheaper test. Buffers
are reused, so a move allocates nothing. The main-line replay stops at the first
match or once the window has passed.

## Variations

The state before each move is kept; an alternative starts from the state
before the move it replaces. Each line is thus read as played from the start of the
game.

## Why a separate method

`RecordAtom::Extension` needs a schema agreed with the shared contract, and
Not per step does not fit `SequenceShape`. A method beside the query adds the
search without deciding that.
