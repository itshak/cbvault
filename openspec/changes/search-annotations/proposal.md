# The "Annotations" page of the search dialog

## Why

CBVault 0.6 already answers stored-annotation predicates natively: the shared
ChessDB 0.4 `annotation::Predicate` (`Criterion::{Any, Kind, Text, WholeWord,
Symbol}` with a `Scope`), the classic and 2CBH readers, and the borrowed
annotation visitors. What is missing is the mapping from the boxes of
ChessBase's "Annotations" page to those predicates, and the `cbvault search`
options that build them. This change adds that mapping without changing the
shared API.

## What Changes

- `cbvault search` gains the Annotations options. Each builds a canonical
  ChessDB expression of existing `RecordAtom::Annotation` atoms; no CLI string
  is parsed inside the library:
  - `--annotation-text TEXT` (at most twice: Text1 and Text2) and `--whole-word`;
  - `--symbols SYMBOL` (one commentary symbol such as `!!`, `??`, `+-`, or `$N`);
  - `--annotations LIST` for the presence boxes: `colours`, `training`,
    `multimedia`, `pawn-structure`, `piece-path`, `critical`, `any-text`,
    `any-symbols`.
- The new options are listed by a separate help topic, `cbvault search --help
  annotations`, so that `search --help` stays byte-identical to the 0.6 CLI
  contract.
- `docs/search.md`, `docs/search-guide.md` and `docs/search-roadmap.md`
  document each box: its exact semantics, its predicate, and what stays
  unsupported.

## Boxes that this change does not map

They need facts the published contract cannot express. Unsupported boxes are refused with typed unsupported errors; malformed symbol
and text arguments are invalid. Missing shared semantics are proposed to `forceply/chessdb` first if wanted:

- **Critical position by phase** (opening / middlegame / endgame): the shared
  `Kind::CriticalPosition` has no phase value. `--annotations critical` maps
  only to "any critical position".
- **Variations** (the game has variations), **Position** (the game starts from
  a set-up position) and **960**: these are record/move facts, not
  annotations, and the shared contract has no atom for them.
- **Deleted**: the native session selects active records only
  (`StateSelection::Active`); selecting marked-deleted records is a separate
  lifecycle change.
- **Several symbols at once**: how ChessBase combines them is not established.
- **A single blank as Text1**, which ChessBase's help describes as "a lot of
  text commentary": the threshold is unpublished, and the shared predicate
  rejects blank text.

## Evidence

- Box meanings come from ChessBase's public help ("Search mask –
  Annotations", ChessBase 18) and the shared contract's definitions.
- The few points the help leaves open are checked against ChessBase on a
  licensed local Mega Database 2026: the contributor ran five searches in the
  ChessBase GUI and recorded the totals. CBVault runs the same queries on the
  same snapshot; the contributor inspected selected discrepancies. An independent
  local audit reproduced the CBVault aggregate totals and scope/colour set
  relationships, but did not independently reproduce ChessBase GUI membership
  or classify every discrepancy. Synthetic CBH/2CBH fixtures exercise the
  documented semantics; no licensed database content is committed.
- Checked this way: the whole-word boundary, whether "Include lines in
  search" changes the annotation search, whether "Colours" means squares,
  arrows or either, and whether ticked boxes combine with AND.
- Outcome: CBVault finds more records in every search (215/190, 133/115,
  49,209/39,383, 2,162/2,156). Two extras opened in ChessBase show the
  matching comment on screen although ChessBase's search omits them, so
  CBVault keeps "every stored annotation" and documents the difference.
- Defined from the help and the shared contract, and documented as such:
  Text1/Text2 as OR (the help says "either"), accent folding as in the
  existing text search, and the symbol-to-NAG table from the PGN standard.

## Non-goals

- No change to the shared ChessDB contract, the 0.6 public API, existing CLI
  flags or output.
- Medals (their own page and change), annotation writing, and ChessBase's
  per-language text selection beyond what the readers already expose.
