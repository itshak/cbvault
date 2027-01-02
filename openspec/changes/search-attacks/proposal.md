# The "Attacks" page of the search dialog

## Why

ChessBase finds games in which a chosen man is attacked and defended by a given
number of men of each kind. CBVault has the replay and the attack geometry for it
but no such search.

## What Changes

- `cbvault::query` gains `Attacks`, `AttackForce`, `aimed_at` and
  `NativeQuerySession::search_attacks`: a second stage over the records a canonical
  query keeps, optionally together with a manoeuvre. The change is additive.
- `cbvault search` gains `--attacked`, `--attacked-by`, `--defended-by` and
  `--attack-exact`, and honours `--include-variations` for them. They are listed by
  `search --help attacks`; `search --help` stays byte-identical.

## Not mapped by this change

- A page without any attacker or defender: ChessBase does not activate it; refused.
- Three habits of ChessBase '27 that its help does not mention: skipping the position
  right after a capture, dropping a man attacked once by a man of the same or greater
  value, and listing the game before the one found. CBVault reports every position
  that meets the boxes.
- A shared ChessDB predicate: to be proposed to `forceply/chessdb`.

## Evidence

ChessBase's public help ("Attacks", ChessBase 18) and the ten searches the contributor
ran in ChessBase '27 over 600 random games generated for the purpose, listed in
`docs/search.md`. No licensed database content is committed.
