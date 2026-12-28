# The "Manoeuvres" page of the search dialog

## Why

ChessBase finds games by a sequence of moves: a sacrifice on h7 followed by a
knight check, or a knight's walk to an outpost. CBVault has the replay for it but
no such search. ChessDB 0.5 publishes the vocabulary (`chessdb::events`) without an
executable predicate.

## What Changes

- `cbvault::query` gains `Manoeuvre`, `ManoeuvreStep`, `StepCapture`,
  `StepPromotion`, `parse_manoeuvre` and `NativeQuerySession::search_manoeuvre`:
  a second stage over the records a canonical query keeps. The change is additive.
- `cbvault search` gains `--manoeuvre`, `--manoeuvre-moves`,
  `--manoeuvre-length`, `--manoeuvre-any-order` and `--manoeuvre-mirror`, and
  honours `--include-variations` for them. They are listed by
  `search --help manoeuvres`; `search --help` stays byte-identical.

## Not mapped by this change

- **Win** and **Only move**: ChessBase evaluates positions; refused.
- **Not** anywhere but on the second of two ordered steps, or with a narrower move
  window: not measured; refused.
- **Sacrifice**, **Loses material** and the tactical motifs: later changes.
- A shared ChessDB predicate: to be proposed to `forceply/chessdb`.

## Evidence

ChessBase's public help ("Manoeuvres", ChessBase 18) and twelve searches the
contributor ran in ChessBase '27 over 31 invented games, listed in
`docs/search.md`. No licensed database content is committed.
