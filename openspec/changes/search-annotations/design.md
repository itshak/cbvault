# Design: the "Annotations" page

## Box → predicate mapping

Every box becomes a `RecordAtom::Annotation(Predicate { scope, criterion })`
or a lifecycle selection. Scope is `Scope::Any` unless the evidence shows
ChessBase ignores annotations inside variations, in which case it becomes
`MainlineMove` plus `Record`/`Initial` as measured.

| Dialog box | CLI | Expression (existing shared types) |
|---|---|---|
| Text1, Text2 | `--annotation-text` ×1–2 | `Text{value, Contains}`; two texts: OR (help: "either"), to confirm |
| Whole word | `--whole-word` | replaces `Text` with `WholeWord(value)` for each text |
| Symbols | `--symbols "!! ??"` | one `Symbol(nag)` per symbol; AND or OR as measured |
| Colours | `--annotations colours` | `Kind(ColoredSquare)` OR `Kind(ColoredArrow)`, to confirm |
| Training | `training` | `Kind(Training)` |
| Multimedia | `multimedia` | `Kind(Multimedia)` (sound, picture, video, video stream) |
| Pawn structure | `pawn-structure` | `Kind(PawnStructure)` |
| Piece path | `piece-path` | `Kind(PiecePath)` |
| Critical position (any phase) | `critical` | `Kind(CriticalPosition)` |
| Any text | `any-text` | `Kind(Text)` |
| Any symbols | `any-symbols` | `Kind(Symbol)` |
| Deleted | `--deleted` | `StateSelection::MarkedDeleted`, if confirmed |

Ticked boxes combine with AND (to confirm), and with every other page's
criteria with AND, as today.

## Symbol parsing

The CLI maps the typed symbols to NAG codes with a fixed table taken from the
PGN standard's NAG list (public), restricted to the symbols the ChessBase
dialog offers. An unknown symbol is an invalid-argument error (exit 1), never a
silent no-match.

## Truth and errors

Nothing new: the native session already gives the three-valued semantics
(unknown kinds, unresolved attachments and corrupt annotation data are not
absence; a zero pointer is known absence). The CLI reports them the same way
as other pages: errors are not converted to no matches, and partial results
are not reported as complete.

## Performance

Header-first evaluation and on-demand annotation reading already exist. The
change adds no hot-path code in the library; the CLI only builds expressions.
Evidence: a Criterion bench for representative annotation queries on the
generated fixtures, and a paired run (base revision vs. this branch) of the
existing Game data / Position / Material searches, which must not change.
