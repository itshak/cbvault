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
  - `--symbols SYMBOLS` (commentary symbols such as `!!`, `??`, `+-`);
  - `--annotations LIST` for the presence boxes: `colours`, `training`,
    `multimedia`, `pawn-structure`, `piece-path`, `critical`, `any-text`,
    `any-symbols`.
- `--deleted` selects records marked for deletion through the existing shared
  `lifecycle::StateSelection::MarkedDeleted`, if the evidence below confirms
  the native deleted flag on both formats. Otherwise it is refused as
  unsupported.
- `docs/search.md`, `docs/search-guide.md` and `docs/search-roadmap.md`
  document each box: its exact semantics, its predicate, and what stays
  unsupported.

## Boxes that this change does not map

They need facts the published contract cannot express. Each is refused with a
typed unsupported error, and is proposed to `forceply/chessdb` first if wanted:

- **Critical position by phase** (opening / middlegame / endgame): the shared
  `Kind::CriticalPosition` has no phase value. `--annotations critical` maps
  only to "any critical position".
- **Variations** (the game has variations), **Position** (the game starts from
  a set-up position) and **960**: these are record/move facts, not
  annotations, and the shared contract has no atom for them.
- **A single blank as Text1**, which ChessBase's help describes as "a lot of
  text commentary": the threshold is unpublished, and the shared predicate
  rejects blank text.

## Evidence

- Box meanings come from ChessBase's public help ("Search mask –
  Annotations", ChessBase 18) and the shared contract's definitions.
- What the help leaves open is settled by exact membership, not totals: the
  contributor builds a small database in ChessBase whose games each carry one
  controlled annotation, runs each box in the ChessBase GUI, and records which
  game numbers match. That database stays local; the same cases are rebuilt as
  synthetic CBH/2CBH fixtures for the tests.
- Open points to settle this way: whether multiple ticked boxes combine with
  AND; Text1/Text2 combination (the help says either); case, accent and
  whole-word boundaries; how several symbols combine and which NAG each typed
  symbol means; whether annotations inside variations count (the help says
  all variations are considered for text); whether "Colours" means squares,
  arrows or either; the deleted flag on 2CBH.

## Non-goals

- No change to the shared ChessDB contract, the 0.6 public API, existing CLI
  flags or output.
- Medals (their own page and change), annotation writing, and ChessBase's
  per-language text selection beyond what the readers already expose.
