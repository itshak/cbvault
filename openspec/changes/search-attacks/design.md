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

## Ownership and future cross-format contract

The battery rule is a useful, explicitly documented ChessBase-page geometric
predicate, not an alternate legal-capture or ordinary defended-square rule.
GigaChess remains the owner of chess geometry; its existing
`attackers_with_occupancy` is sufficient here. The current CBVault API is a
native second-stage capability, consistent with manoeuvre search. The entire
position predicate is independent of CBH and should eventually be proposed as
an additive shared ChessDB typed predicate (with explicit battery, exact/additional
and target-man semantics) before other drivers implement it. Such an upstream
change requires independently qualified PGN/SCID/PlyByte implementations and
a separately approved published dependency; do not silently convert this
native predicate into an unsupported shared query or expose inconsistent
semantics. No other installed format can be claimed to support it yet.

The typed API accepts the same force-size domain as the CLI, including
directly constructed forces. Invalid pages are refused before record I/O;
the public Boolean `holds` never returns true for an invalid page. The
validated native scan avoids revalidating the whole page at each position.
An additional population lower bound discards positions that cannot meet
wildcard totals without computing rays. It cannot reject a satisfying position.

The qualification compares existing metadata/manoeuvres against current
published-source main and new attack membership against the immutable
integrated original contributor implementation, using the same public
100K corpus, exact ordered physical IDs, replay diagnostics, and mapped and
positioned workloads. Feature comparisons do not pretend the old release
supports the new predicate. Performance disposition must review raw paired
wall/CPU/RSS and the observed maximum of seven samples (not a robust p95 estimate); no private database transfer or unsupported speed claim.

The paired causal study of the original integrated contributor change found
a small repeatable x64 dense-2CBH manoeuvre cost (particularly positioned),
while the annotator-only binary was byte-identical to current main.
Preserve the original direct typed manoeuvre partition hot call; use one
shared bounded outer wave coordinator and one source visitation loop
expanded into typed inner lanes so order/count/cancel/error semantics do
not drift. This does not change attack semantics or promise a performance
recovery until requalified. Repeat the existing dense mapped and positioned
2CBH workloads with fifteen balanced comparisons and a same-base A/A arm;
other attack and old workload controls remain unchanged.
