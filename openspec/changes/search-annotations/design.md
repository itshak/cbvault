# Design: the "Annotations" page

## Box → predicate mapping

Every box becomes a `RecordAtom::Annotation(Predicate { scope, criterion })`
with `Scope::Any`. Restricting the scope to moves (main line and variations)
gave 202/121 against ChessBase's 190/115 and did not explain the gap, and
ChessBase displays comments it does not find, so no narrower scope is
justified.

| Dialog box | CLI | Expression (existing shared types) |
|---|---|---|
| Text1, Text2 | `--annotation-text` ×1–2 | `Text{value, Contains}`; two texts: `Any` (help: "either") |
| Whole word | `--whole-word` | replaces `Text` with `WholeWord(value)` for each text |
| Symbols | `--symbols "!!"` | `Symbol(nag)`; one symbol only |
| Colours | `--annotations colours` | `Kind(ColoredSquare)` OR `Kind(ColoredArrow)` (no reading reproduces ChessBase's 39,383; "either" is the dialog's meaning) |
| Training | `training` | `Kind(Training)` |
| Multimedia | `multimedia` | `Kind(Multimedia)` (sound, picture, video, video stream) |
| Pawn structure | `pawn-structure` | `Kind(PawnStructure)` |
| Piece path | `piece-path` | `Kind(PiecePath)` |
| Critical position (any phase) | `critical` | `Kind(CriticalPosition)` |
| Any text | `any-text` | `Kind(Text)` |
| Any symbols | `any-symbols` | `Kind(Symbol)` |

Ticked boxes combine with AND (Training and Any text: 2,162 against
ChessBase's 2,156), and with every other page's criteria with AND, as today.
A lone term compiles to the atom itself; several to `Expr::All`.

Refused with `unsupported --annotations box`: `critical-opening`,
`critical-middlegame`, `critical-endgame`, `variations`, `position`, `960`,
`deleted`. Unknown names are an invalid argument. Both exit 1.

## Help

`search --help` is part of the 0.6 CLI contract
(`scripts/contributor-contract/cli.py` compares it byte for byte), so it is
unchanged. `search --help annotations` prints the new options, and the
legacy usage shown after an argument error remains unchanged.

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
Evidence:

- Criterion, `query_annotations` (20,000 generated annotated games, one
  thread): text 5.07 ms, whole word 5.74 ms, colours 5.56 ms, text and
  symbols 5.26 ms.
- Paired release run on the Mega Database 2026, base `bf1f852` against this
  branch, three runs each, identical matches: year 401–406 / 404–410 ms, Elo
  363–371 / 359–370 ms, White player 1040–1054 / 1039–1052 ms, Position
  4111–4144 / 4093–4157 ms, Material 871–911 / 893–931 ms.
- Annotation searches on the same database: 0.9–1.2 s each.
