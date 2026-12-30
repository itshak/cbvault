# Searching a database: the "Game data", "Position", "Material" and "Annotations" pages

This guide describes the dialog/CLI semantics and the canonical ChessDB 0.2 query API for the 0.5 candidate. Earlier library query forms are intentionally removed; no compatibility wrappers are shipped.

`cbvault::query` answers the supported fields of the **Game data** and
**Position** pages of ChessBase's search dialog, combined, over a raw classic
(`.cbh`) or 2CBH (`.2cbh`) database. `cbvault search` is the same query from the command line.

A task-oriented guide for command-line users is in [search-guide.md](search-guide.md); what is done and planned for the remaining dialog pages is in [search-roadmap.md](search-roadmap.md).

```rust,no_run
use cbvault::{bridge::Database, query::{NativeQuerySession, contracts as q}};
let db = Database::open("Mega Database 2026.2cbh")?;
let text = |field, value: &str| q::Expr::atom(q::RecordAtom::Metadata(
    q::MetadataAtom::Text { field, mode: q::TextMatch::Prefix, value: value.into() }
));
let first = text(q::TextField::WhiteLastName, "Carlsen")
    .and(text(q::TextField::WhiteFirstName, "Magnus"))
    .and(text(q::TextField::BlackLastName, "Caruana"));
let swapped = text(q::TextField::BlackLastName, "Carlsen")
    .and(text(q::TextField::BlackFirstName, "Magnus"))
    .and(text(q::TextField::WhiteLastName, "Caruana"));
let rating = |field| q::Expr::atom(q::RecordAtom::Metadata(
    q::MetadataAtom::Number { field, min: Some(2700), max: None }
));
let query = q::Query::new(first.or(swapped)
    .and(rating(q::NumberField::WhiteElo))
    .and(rating(q::NumberField::BlackElo))
    .and(q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(q::Score::Draw)))));
let session = NativeQuerySession::new(&db)?;
println!("{} games", session.count(&query, q::Cancellation::default())?);
# Ok::<(), Box<dyn std::error::Error>>(())
```

```bash
cbvault search "Mega Database 2026.2cbh" --white "Carlsen, Magnus" --black Caruana \
  --ignore-colours --elo 2700- --elo-mode both --result 1/2 --pgn found.pgn
```

## The fields

Every supported criterion is optional; an empty query matches every live game. Score selections are OR within the score group, final-position selections OR within the ending group, and the two groups combine with AND. This preserves the contributor's Rust behavior; independent ChessBase verification of mixed groups remains pending.

| Dialog | Canonical expression | `cbvault search` | Meaning |
|---|---|---|---|
| White / Black | `TextField::{White,Black}{Last,First}Name` | `--white "Last, First"`, `--black` | The last name and/or forename, by default **from their start** (`names_match`: prefix, contains, exact) |
| Ignore colours | OR with colour-swapped expression | `--ignore-colours` | The two lines may name either side |
| Wins only | Side-specific `Score` predicate | `--wins-only` | The player of the White line won, with the colour they had; needs a White line |
| Tournament | `TextField::Event` OR `Site` | `--tournament` | The title **or the place** contains the text (`texts_match`) |
| Annotator | `TextField::Annotator` | `--annotator` | The annotator contains the text |
| Year | `MetadataAtom::Date` | `--year 2020-2026.11` | `year`, `year.month` or `year.month.day` at either end; an upper bound without a month keeps the whole year. A game without a date is outside every range |
| ECO | `MetadataAtom::EcoRange` | `--eco A00-E99/99` | Codes with optional sub-codes; an upper bound without a sub-code keeps them all. A game without an ECO code (or a Chess960 game) is outside every range |
| Moves | `NumberField::ReportedMainlineMoves` | `--moves 0-22` | The header's move count; the classic format caps it at 255 |
| Elo + mode | `NumberField::{WhiteElo,BlackElo}`, `RatingPair` | `--elo 2500-3500 --elo-mode one\|both\|avg` | One rating, both, or their average in the range ("None" is no `elo`). Missing ratings never satisfy numeric ranges; both/average need both ratings; average uses the exact half-point value |
| Difference | `RatingRelation::AbsoluteDifference` | `--elo-diff-max N`, `--elo-diff-min N` | The gap between the ratings, both of which must be known |
| 1-0, 0-1, ½, 0-0 | `MetadataAtom::Score` | `--result 1-0,0-1,1/2,0-0` | Any ticked result; a forfeit counts with the result it gave |
| Mate, Stalemate, Check | `RecordAtom::Terminal` | `--result mate,stalemate,check` | The final position of the main line (see below) |
| Text | `Eligibility::GuidingTexts` | `--text` | Guiding texts instead of games; only date is supported by the CLI, other criteria are rejected |
| Any text + Not | OR of text predicates; explicit presence guards for CLI negation | `--any-text T [--not]` | The text in a player, the tournament (title or place), the annotator or the source; "Not" keeps the games where it appears nowhere |
| Time control | `MetadataAtom::TimeControl` | `--time-control classical\|rapid\|blitz\|correspondence` | From the tournament's type byte: **2CBH only**. A classic database answers `QueryError::Unsupported` (its `.cbt` type byte is not decoded) |

Texts are compared case-insensitively and with the accents of Latin letters
removed, so `gonzalez` finds `González` and the decomposed Latin spelling. Canonical Unicode decomposition and recomposition also equate composed/decomposed non-Latin spellings without dropping non-Latin accents. This is lowercasing with the documented Latin expansions and Greek sigma equivalence, not full Unicode case folding.

Use the shared expression to compose portable predicates. Native physical ID bounds are available through `NativeQuerySession::search_range`; external ID selections can be intersected by the caller.

## The "Position" page

`RecordAtom::Exists(PositionSearch)` over a `BoardAtom::Fragment` adds the "Position" page: a
partial position that must stand on the board at some point of the main line.
It combines with every field above, which are checked first, on the header.

```bash
cbvault search "Mega Database 2026.2cbh" --look-for "Bh7 kg8" --mirror v \
  --elo 2600- --elo-mode both --result 1-0
```

| Dialog | Canonical fragment/window | `cbvault search` | Meaning |
|---|---|---|---|
| "Look for" board | `look_for` (`Fragment`) | `--look-for BOARD` | Every man set stands on its square; other squares are free |
| "Or" board | `alternatives` | `--or BOARD` | At least one of its men stands on its square, together with "Look for". A square may hold several men |
| "Exclude" board | `exclude` | `--exclude BOARD` | None of its men stands on its square. A square may hold several men |
| White and black jokers | `Man::Any(colour)` | `X`, `x` | Any man of that colour, pawn or piece |
| Mirror: Horizontal | `mirror_horizontal` | `--mirror h` | Also the fragment reflected across the horizontal axis (1↔8), with the colours swapped |
| Mirror: Vertical | `mirror_vertical` | `--mirror v` | Also the fragment reflected across the vertical axis (a↔h). Both boxes add the reflection through the centre as well |
| First, Last | `first`, `last` | `--first-move N`, `--last-move N` | Bounded inclusive move window `First..=Last` (defaults 1 and 40). Both initial and final positions are evaluated whenever their move number lies in `First..=Last`. `Last` is never silently expanded and no extra White move beyond `Last` is searched |
| Move numbering | `numbering` (`MoveNumbering`) | `--move-numbering fen\|relative` | `fen` (default) uses the initial FEN fullmove number; `relative` starts at move 1 regardless of the initial FEN counter. The initial board has that label; subsequent boards use the number of the move just played. Both sides of move 1 belong to move 1, and the next move number increments after Black, including a null move |
| Length | `length` | `--length N` | The fragment stands in this many consecutive counted positions (plies) within `First..=Last` (a persistence run cannot start before `First` or extend past `Last`). Each position may match a different enabled mirror orientation (confirmed against ChessBase 26). Default 1 |
| Variations | `VariationScope::AllVariations` | `--include-variations` | Also search variation branches with branch-local move numbering and persistence state (persistence never spans unrelated branches; matching game IDs are deduplicated). Default `false` (main line only) |
| Record scope | `Query::with_eligibility` | `--records games\|analysis\|all` | Playable record kinds: `games` (default, `RecordKind::Game`), `analysis` (`RecordKind::Analysis`), or `all` (games and analysis). Deleted records and guiding texts are always excluded |
| Sacrifice | `sacrifice` | `--sacrifice` | Refused with `QueryError::Unsupported`: no independently specified sacrifice algorithm is implemented |

`BOARD` is men and squares separated by spaces or commas: `KQRBNP` are White's
pieces, `kqrbnp` Black's, `X` and `x` the jokers; one letter may take several
squares (`Kg1 Rf1 Pf2g2h2 bh7`). `parse_fragment` reads the same text.

By default, only the **main line** of live game records (`Eligibility::Games`)
is searched, from its start position. Set `Eligibility::GamesAndAnalysis`
(`--records all`) to include analysis records, and `VariationScope::AllVariations`
(`--include-variations`) to search variations. Missing metadata on analysis
records never silently satisfies header criteria (such as Elo, players, date,
or ECO). A board with two men on one "Look for" square, empty boards, First
after Last, or combining `--text` with a non-default record scope are refused
with `QueryError::Invalid`.

The fragment compiles to bitboards, one set per orientation, so testing a
position is a dozen integer operations. The main line is replayed with the
same walk as the ending stage, and stops as soon as the answer is known: at
the first match (including the validated start board, before decoding moves, unless the final position is also asked for), when the configured window is exhausted, or at the end of the main line.

Historical measurements (pre-consolidation) on Mega Database 2026 (2CBH, 11,740,862 records), warm,
`CBVAULT_QUERY_REPORT=1 cargo bench -p cbvault --bench query`:

| Query | Matches | 1 thread | 10 threads |
|---|---:|---:|---:|
| White bishop on h7, moves 1-40 (replays every game) | 211,902 | 44.680 s | 7.120 s |
| White pawn on e2, move 1 (stops after the first move) | 11,737,194 | 2.597 s | 0.448 s |
| White bishop on h7, Elo ≥ 2700 both (the header stage keeps 35,561) | 611 | 0.440 s | 0.084 s |

A fragment over the whole database costs about what a full main-line replay
costs (ADR-007 §3); header criteria in the same query cut it to the games they
keep. An ending-only query keeps its own sink: "mate, 2025 on" measured
2.70 s / 0.416 s before this change and 2.67 s / 0.407 s after (one / ten
threads, mean of three alternating runs). On the 20,000-game fixture, one
thread: `query_mate_1_thread` 3.60 ms before, 3.53 ms after;
`query_position_1_thread` 4.01 ms.

The public native-corpus CI additionally measures the candidate position search
on both generations, in mapped/positioned mode with 1/4 workers, comparing exact
ordered membership fingerprints within each generation and match counts across
the equivalent corpora. Integration PR CI also alternates candidate and original
contributor binaries on common queries, records membership differences
and records median timings. Canonical bounds intentionally differ from legacy
heuristics. Timings are
diagnostics, not universal speed gates.

## The "Material" page

`BoardAtom::Material(MaterialCondition)` adds the "Material" page: how
many men of each kind each side has, and the shape of the pawns, at some point
of the main line. It combines with the fields above and with the "Position"
page; each page keeps its own window and both must hold. The rules follow
ChessBase's own help (the "Material search" page of the ChessBase 18 help and
the ChessBase 9 workshop articles), and what that help leaves open was settled
by independent membership and semantic checks, with historical contributor measurements below.

```bash
# Rook endings, any pawns (the dialog: Q 0, R 1, B 0, N 0 on both sides).
cbvault search "Mega Database 2026.2cbh" --white-material "Q0 R1 B0 N0" --black-material "Q0 R1 B0 N0"
# Black has one fewer rook and one more pawn than White.
cbvault search "Mega Database 2026.2cbh" --material-flags difference --black-material "R-1 P1"
```

| Dialog | `MaterialCondition` (unless window) | `cbvault search` | Meaning |
|---|---|---|---|
| Q, R, B, N, P boxes | `white`, `black` (`SideMaterial`, each box an `Option<Count>`) | `--white-material "Q0 R1 P0..8"` | Minimum and maximum of that man. An empty box accepts any number |
| Minor pieces | `minors` | `M` | Bishops and knights together |
| Total | `total` | `T` | The king and the pieces, **pawns not counted** (measured: "No pieces" with Total 1-1 is exactly the games without pieces) |
| Doubled, Passed, Connected, Isolated, Backward | `pawn_flags` (`PawnFlags`, `Some(true)`) | `--white-pawns "isolated,passed"` | At least one pawn of the side is so. Several boxes must all hold |
| ! Doubled … ! Backward | `Some(false)` | `--white-pawns "!doubled"` | No pawn of the side is so |
| Ignore colours | OR with colour-swapped expression | `--material-flags ignore-colours` | The sides may be swapped, pawn boxes included |
| Difference | `difference` | `difference` | Black's boxes hold Black's count minus White's (measured); White's stay absolute |
| Total (box) | `total` | `total` | White count boxes hold both sides together; Black count boxes are unused; pawn flags retain side-specific meaning |
| Opposite / Even bishops | `opposite_bishops`, `even_bishops` | `opposite-bishops`, `even-bishops` | Each side has a single bishop, on squares of different / the same colour |
| Good / Bad bishop | `good_bishop`, `bad_bishop` | `good-bishop`, `bad-bishop` | A side has a bishop with a strict majority of its own pawns on the other colour and of the enemy's on its own (good), or the reverse (bad). Both boxes: one side good, the other bad |
| Symmetric / Not symmetric | `symmetric`, `not_symmetric` | `symmetric`, `not-symmetric` | As many pawns of each side on every file, or not |
| Both wings / One wing | `both_wings`, `one_wing` | `both-wings`, `one-wing` | Pawns (either colour) on files a-d and e-h, or all pawns on one half |
| Length, Last | `length`, `last` | `--material-length N`, `--material-last N` | The material stands in `length` consecutive positions (plies) from the start through move `last` (defaults 1 and 999). Main line only; numbering as on the "Position" page |
| Position Setup | `MaterialCondition::from_board` | `--material-from-fen FEN` | Exactly the material of a position |
| Tablebases, Blocked, Not blocked | `tablebases`, `blocked`, `not_blocked` | | Refused as unsupported (below) |

The definitions of the pawn boxes: *doubled*, two pawns of the side on one
file; *passed*, no enemy pawn ahead on its file or the neighbouring ones;
*connected*, a pawn of the side on a neighbouring file; *isolated*, none on
the neighbouring files; *backward*, no pawn of the side beside or behind it on
a neighbouring file (an isolated pawn included) and its square in front
attacked by an enemy pawn.

The dialog's "Reset", "Any pieces", "No pieces" and "Examples" buttons only
fill the boxes; with the library or the command line the boxes are written
directly. After "Reset" ChessBase shows Q, R, B, N 0-0, P 0-8, Minor pieces
0-4, Total 1-8 and Ignore colours ticked: pawn endings.

The canonical query rejects simultaneous Total and Difference, negative absolute
counts (open lower bounds remain allowed), and repeated fields in a single
material/pawn specification. Ignore colours also swaps the side-specific pawn
flags in Total mode. Material and Position are independently existential on a
game, not required to match the same position. Material remains mainline-only.
Use the shared typed query directly. For simultaneous matching,
put both board predicates inside a single Exists. For independent matching,
AND two record-level Exists clauses. Initial and post-move positions are included
when their label is within the window; the FEN or relative initial label is
advanced only after Black moves (including null moves).

### Historical contributor measurements (Mega Database 2026, Length 1, Last 999)

Source: PR #16 revision f4a804895a71fc91644a2733f7c9a1e6c17e7ee9.
Contributor-owned Mega Database 2026 snapshot; exact member fingerprints were
not supplied for these historical measurements. They are not candidate results.

| Search | ChessBase | cbvault |
|---|---:|---:|
| Q 0, R 1, B 0, N 0, P 0-8 on both sides | 1,141,586 | 1,141,583 |
| "No pieces", Total 1-1 on both sides | 536,372 | 536,372 |
| Difference, Ignore colours; White R 2; Black Q -1..1, R -1..1, B/N -2..2, P -8..8, M -4..4, T -7..7 | 1,316,196 | 1,316,191 |
| The same with Black R -1, Ignore colours off (the sign of the difference) | 531,997 | 531,995 |
| "Reset" (pawn endings), White Backward | 297,740 | 298,254 |
| "Reset" (pawn endings), Blocked | 92,722 | refused |

Speed on the same database (`CBVAULT_QUERY_REPORT`, release build): rook
against rook through move 999, 94.2 s on 1 thread and 12.0 s on 10; pawn
endings with a white backward pawn, 173.1 s and 23.2 s. The "Position" page
keeps its speed: white bishop on h7, moves 1-40, 8.46 s against 8.34 s for
v0.4.0 on 10 threads (mean of five alternating runs, same matches).

The original contributor measurements predate the adjacent-file correction.
The independent acceptance of revision 252ea14d50392a7daf08a700238a60d17b584730
is documented in [Material qualification](material-search-final-qualification.md),
including underpromotion discrepancies and a substantial backward-pawn
divergence (162,777 records in the ignore-colours symmetric difference). For *Blocked*, no reading came close: every pawn of one side
facing an enemy pawn gave 100,366, of both sides 30,807, with no capture
possible 99,027, by any man 170,849.

## The "Annotations" page

`cbvault search` builds the "Annotations" page from the shared ChessDB 0.4
annotation atoms, `RecordAtom::Annotation(Predicate::new(Scope::Any, …))`; the
library gains no new query type. A record matches when its stored annotations
satisfy every filled box. Scope is `Any`: a text on the record (before the
first move), after any main-line move or inside a variation all count.

| Dialog box | `cbvault search` | Expression |
|---|---|---|
| Text1, Text2 | `--annotation-text TEXT` (at most twice) | `Text { value, Contains }`; two texts: either (`Any`) |
| Whole word | `--whole-word` | `WholeWord(value)` for each text; needs a text |
| Symbols | `--symbols SYMBOL` | `Symbol(nag)`: `!` `?` `!!` `??` `!?` `?!` `=` `∞` `+=` `=+` `+/-` `-/+` `+-` `-+`, or `$N` |
| Colours | `--annotations colours` | `Kind(ColoredSquare)` or `Kind(ColoredArrow)` |
| Training | `--annotations training` | `Kind(Training)` |
| Multimedia | `--annotations multimedia` | `Kind(Multimedia)` |
| Pawn structure | `--annotations pawn-structure` | `Kind(PawnStructure)` |
| Piece path | `--annotations piece-path` | `Kind(PiecePath)` |
| Critical position (any phase) | `--annotations critical` | `Kind(CriticalPosition)` |
| Any text | `--annotations any-text` | `Kind(Text)` |
| Any symbols | `--annotations any-symbols` | `Kind(Symbol)` |

Several boxes, and this page with the other pages, combine with AND. Text
matching uses the shared contract's case and accent folding. `--symbols`
takes one symbol: how ChessBase combines several is not established. The
options are listed by `cbvault search --help annotations`; `search --help`
itself is unchanged.

Refused as unsupported (exit 1), because the shared contract cannot express
them: `critical-opening`, `critical-middlegame`, `critical-endgame` (the shared
kind has no phase), `variations`, `position`, `960` (record facts, not
annotations), `deleted` (the native session selects active records only) and
a blank `--annotation-text` (ChessBase's "a lot of text" threshold is not
published).

### Contributor measurements (Mega Database 2026, `--records all`)

The contributor ran five searches in the ChessBase 26 GUI on a licensed local
Mega Database 2026 and recorded the totals; CBVault ran the same queries on
the same snapshot.

| Search | ChessBase | CBVault |
|---|---|---|
| Text1 `dramatic` | 190 | 215 |
| Text1 `dramatic`, Whole word | 115 | 133 |
| Text1 `dramatic`, Whole word, Include lines | 115 | 133 |
| Colours | 39,383 | 49,209 |
| Training and Any text | 2,156 | 2,162 |

- CBVault matches more in every search; every inspected ChessBase match is in
  the CBVault list. Two of the extras were opened in ChessBase, which
  **displays** the matching comment but does not find the game: Ljubojevic –
  Khalifman, Manila Interzonal 1990 (comment after 7.Bf1, "…before anything
  too dramatic happens") and Stamatopoulos – Alexopoulos, Athens 1978 (comment
  after 11…Be6, "…Alexopoulos' dramatic victory…"). CBVault reports what is
  stored; ChessBase's exclusion rule is not known.
- Excluding record-level texts (main line and variations only) gives 202 and
  121: it does not explain the gap. The text's language and the 2CBH header
  flags at 0x84 do not explain it either.
- "Include lines in search" did not change ChessBase's total (115 both ways).
- No Colours reading reproduces ChessBase: squares only 40,064, arrows only
  42,324, both 33,179, either 49,209. CBVault uses "either", the dialog's
  meaning of coloured squares and arrows.
- Training and Any text differ by six records (0.3%), which supports AND for
  ticked boxes.

## The "Manoeuvres" page

`NativeQuerySession::search_manoeuvre` takes a `Manoeuvre` next to the
canonical query: the query runs first, and only the records it keeps are
replayed for the manoeuvre. ChessDB 0.5 publishes the vocabulary of move
sequences (`chessdb::events`) but no predicate a query could hold, so the
search is a native CBVault stage and `capabilities()` does not announce it.
`cbvault search` builds it from these options (`search --help manoeuvres`):

| Dialog box | `cbvault search` | Meaning |
|---|---|---|
| The list of moves | `--manoeuvre "STEP; STEP"` | Notation below |
| Moves | `--manoeuvre-moves N-M` (0-200) | Every step lies in the window |
| Length | `--manoeuvre-length N` (6) | At most N plies from the first step to the last |
| Check move order | on; `--manoeuvre-any-order` | In the order given, or in any order with a move for each step |
| Mirror | `--manoeuvre-mirror` | Also with colours and ranks exchanged: `wNg1f3` and `bNg8f6` |
| Include lines in search | `--include-variations` | Also each variation, as one line from the start of the game without the moves it replaces |

A step is `[~]SIDE PIECE FROM TO [xPIECE] [=PIECE] [SUFFIXES]`, the notation
ChessBase shows in its own list:

- side `w`, `b` or `a` (either); piece `K Q R B N P` or `?`;
- each character of a square may be `?` or `-`: `wB??h7`, `?3?3`;
- `xP` captures a pawn (en passant too), `x?` anything, `x0` nothing;
- `=Q` promotes to a queen, `=?` to anything;
- `+` check, mate included; `#` mate. `++` double check and `$` stalemate are
  CBVault's own symbols: ChessBase's were not observed;
- `!` sacrifice, and the three letters of the "Tactics" boxes, defined
  [below](#the-tactics-boxes). Of several letters one is enough; every other
  suffix must hold: `w?????+pinfrk` is a check that is a pin or a double attack;
- `~` (Not) negates that step only: the step before it occurs, and no such
  move follows within the length, or before the game ends;
- castling is the king's move, `wKe1g1`.

A move has the number of the position it leads to, as in ChessBase: 4.Nf3 is
move 4 and 4...h6 is move 5. Null moves count as plies and match no step.

Refused as unsupported (exit 1): *Win* (`^`) and *Only move* (`:`), which are
engine evaluations, and *Not* in any place but the second of two ordered
steps or with a narrower window, which were not measured. Limits: 16 ordered
or 8 unordered steps.

### The Tactics boxes

ChessBase does not publish what these boxes test, and its answers behave like
the output of a small engine search. **CBVault does not reproduce them.** Each box has
the explicit definition below, computed from the position before and after the move
(`cbvault::query::move_themes`); the rest of the game is never consulted. A search
therefore returns other games than ChessBase, usually more.

Terms: pieces are worth 1, 3, 3, 5 and 9 pawns. The *balance* of a move is what it
captures and gains by promoting, less what the best exchange on its square
then loses (GigaChess's legal static exchange evaluation). A *target* is the
enemy king, a piece worth more than its attacker, or one without a defender. A move *wins*
if it mates or if, after every reply, one more move mates or leaves its side at least a
pawn ahead, exchanges on the last square included.

| Box | Letters | The move | Must win |
|---|---|---|---|
| Sacrifice | `!` | has a balance of −1 pawn or less; whether it is sound is not judged | |
| Loses material | `soh` | has a balance of −2 pawns or less: the exchange or more | |
| Pin | `pin` | attacks along a line a piece with the king, or a piece worth more than it and than the attacker, behind it; or goes where only the pin to its king stops an enemy piece from taking | yes |
| Double Attack | `frk` | leaves the moved piece attacking two targets | yes |
| Skewer | `skw` | attacks along a line a king or a piece worth more than the attacker, with a target of no greater worth behind it | yes |
| Discovered Attack | `dis` | opens another piece's line to a target | yes |
| Remove Defender | `rmv` | captures a defender of a piece that can now be taken at a profit, and could not before | yes |
| Overworked Piece | `ovr` | captures something whose defender is also the only defender of another attacked piece | yes |
| Deflection | `dfl` | offers a piece to, or attacks as a target, the only defender of another attacked piece | yes |
| Decoy | `dec` | offers a piece to the king or a piece worth more; taking it allows mate or a safe double attack that includes the taker | |
| Trapped Piece | `trp` | leaves an enemy piece attacked at a profit, with every move of it losing material; not with check | yes |
| Zwischenzug | `zwz` | gives check or attacks something bigger, when the piece that has just captured could have been taken without loss | yes |
| Back Rank | `bkr` | mates with a rook or queen along the king's first rank, or allows that mate if the moved piece is taken | |
| Clearance | `clr` | is a sacrifice; against every reply another piece mates or wins through or on the square it left | |
| Promotion | `prm` | promotes, or against every reply a pawn promotes at a profit | |
| Demolition | `dem` | is a sacrifice, not by a pawn, for a pawn next to a king on its first two ranks | |
| X-Ray Attack | `ray` | is supported by a bishop, rook or queen through the enemy piece that could take | yes |

#### Distance to ChessBase '27

The contributor ran each box over 19,990 single moves sampled from a licensed
database (8,000 at random, the rest chosen for tactical features) and compared the games
within the pages of results read. *Both* counts the moves with both labels. No database
content is in this repository, and the definitions were not tuned to these counts.

| Box | ChessBase | CBVault | Both |
|---|--:|--:|--:|
| Loses material | 160 | 142 | 124 |
| Sacrifice | 207 | 2607 | 205 |
| Double Attack | 240 | 734 | 193 |
| Discovered Attack | 130 | 524 | 94 |
| Skewer | 75 | 129 | 30 |
| Pin | 119 | 729 | 45 |
| Trapped Piece | 5 | 212 | 4 |
| Back Rank | 35 | 95 | 14 |
| Decoy | 40 | 121 | 9 |
| Deflection | 31 | 462 | 12 |
| Remove Defender | 39 | 562 | 11 |
| Promotion | 38 | 191 | 3 |
| Overworked Piece | 31 | 193 | 0 |
| Demolition | 6 | 123 | 0 |
| Clearance | 19 | 24 | 0 |
| Zwischenzug | 0 | 247 | 0 |
| X-Ray Attack | 1 | 1 | 1 |

- *Loses material* is close. *Sacrifice* holds nearly every move ChessBase
  marks, and many it leaves out: it appears to drop sacrifices it judges unsound.
- *Double Attack* and *Discovered Attack* hold most of ChessBase's moves among several times as many.
- *Clearance* and *Zwischenzug* are too rare in ChessBase's answers to compare: 19 moves, all of which
  CBVault calls sacrifices, and none.
- The other boxes agree little. ChessBase marks, for instance, quiet moves long before a
  pawn promotes as *Promotion*, few of the actual promotions, and exactly the same
  moves for *Overworked Piece* as for *Deflection*.
- With two themes ticked, ChessBase found the moves of either (35 of 36), and with a theme and
  Check only checks: CBVault does the same. With a theme and *Sacrifice* it found no move that
  *Sacrifice* alone finds; CBVault requires both, as with any other box.

### Contributor measurements (ChessBase '27)

The rules were settled with 31 invented games, each built to separate two or more
readings of a box. The same games are fixtures in
`crates/cbvault/tests/query_manoeuvre.rs`, with the memberships below.

| Search | ChessBase found | Settles |
|---|---|---|
| `wP????=N; ~b?????xN` | only the games without the recapture and with the promotion | Not negates its step, not the game |
| `bPh7h6; wNg1f3`, moves 5-10, length 3 | three games of seven | Length is the distance in plies |
| the same, moves 8-10 and 4-7 | none; three | Both the first and the last step obey the window |
| `bPh7h6`, moves 4-10 | 3...h6 but not 10...h6 | The number is that of the position after the move |
| `wKe1g1`, Mirror | both sides' short castling, not the one in a variation | King destination; Mirror; Include lines |
| `wQ??f7; w?????+`, any order | three games | Any order; check includes mate |
| `wQ??f7; w?????#`, any order | one game, not the one where Qf7 itself mates | One move never serves two steps |

Totals over Mega Database 2027 (12,605,522 records), run by the contributor:

| Search | ChessBase | CBVault |
|---|--:|--:|
| `wB??h7xP+; bKg8h7xB; wN??g5` | 10,643 | 10,643 |
| the same, mirrored | 14,109 | 14,109 |
| `wNf3e1; wNe1c2; wNc2e3; wNe3d5`, length 20 | 9,901 | 9,901 |
| `aQ??g?; aB??h6` | 132,068 | 132,068 |
| `w?????#` | 516,955 | 516,954 |
| `wP????=N; ~b?????xN` | 4,482 | 4,494 |
| the first search, any order | 11,087 | 11,039 |
| the first search, with variations | 11,013 | 11,055 |

The one game of `w?????#` was not identified. In the last three searches the programs
differ, and CBVault keeps the meaning documented above:

- **Not**: ChessBase decides on the first move that fits the first step. CBVault also finds a
  later promotion that is not recaptured: exactly the 12 games.
- **Any order**: after a move that fits a step, ChessBase tries the next move only on the steps
  further down the list and then skips it. It misses `a3 d3 h6` for `wPa2a3; bPh7h6; wPd2d3`,
  and can accept one ply more than the length (104 games here). This was measured over 150 invented
  games; it does not explain another 56 games that ChessBase leaves out. An independent
  verifier confirms all 11,039 of CBVault's.
- **Variations**: ChessBase finds a manoeuvre inside one line, not one that starts before
  the branch and continues in the variation: none of 46 such games, and all of 10 controls. Four
  games that only ChessBase finds were not identified. ChessBase ignores variations altogether when it
  searches a PGN file.

### Verification and speed (contributor, Mega Database 2027)

- The themes agree with an independent python-chess prototype on 1,800 moves for four boxes, except on one
  castling move, where the prototype wrongly took the rook's move for a discovered attack. Searches without a
  theme did not slow down (Greek gift: 6.40-6.46 s before, 5.94-5.97 s after, interleaved). On 200,000 games
  a sacrifice takes 0.18 s and a double attack 0.34 s.
- On 6,000 consecutive games, ten manoeuvres covering every kind of condition
  except stalemate, Not and Mirror returned the same ordered ids as an independent
  python-chess program reading the exported PGN.
- On the whole database (12,603,309 games replayed, warm, one run each),
  `wB??h7xP+; bKg8h7xB; wN??g5` took 6.3 s and other manoeuvres 5.8 to 7.6 s,
  against 4.5 s for a Position search; with `--elo 2700-`, 0.3 s.
- The Position search itself is unchanged: 4.48-4.55 s against 4.51-4.54 s for
  0.9.1, in three alternating pairs with the same matches.

## The "Attacks" page

`NativeQuerySession::search_attacks` takes an `Attacks` next to the canonical
query and, optionally, a `Manoeuvre`. Like the manoeuvres it is a native second
stage over the records the query keeps, and `capabilities()` does not announce it.
`cbvault search` builds it from these options (`search --help attacks`):

| Dialog box | `cbvault search` | Meaning |
|---|---|---|
| The piece, its colour and square | `--attacked bN`, `--attacked bNe5` | The man under attack, on any square or on one; never a king |
| Attacked by | `--attacked-by RB` | At least these men of the other side aim at it; `RR` is two rooks |
| Defended by | `--defended-by P` | At least these men of its own side aim at it |
| Additional | a `*` for each: `--attacked-by "P**"` | At least that many more men, of any kind |
| No other attackers or defenders | `--attack-exact` | The total of each side is exactly the men given, `*` included; a side left out has none |
| Include lines in search | `--include-variations` | Also the positions of each variation |

One position must have everything on one man. Every position of the searched lines
counts, the starting position included. A man aims at the target when it attacks its
square, and also when it stands behind another man that aims at the target along the
same line (a battery). The line passes through a pawn, bishop, rook or queen of
either side, never through a king. Pinned men count, and so does a king, even when
it could not legally take.

A king under attack, a repeated option and a page without attackers or defenders are
invalid: ChessBase does not activate a blank page, and CBVault never answers one with
the whole database. Guiding texts are unsupported.

### Distance to ChessBase '27

The rules above come from ten searches in ChessBase '27 over 600 random games
generated for the purpose, as a 2CBH database. An independent python-chess program
that adds the first two habits below predicted every game ChessBase listed; without
them it returns the same ordered ids as CBVault.

- **After a capture**: ChessBase skips the position right after a capture.
- **A single attacker**: ChessBase drops a man attacked once by a man of the same or
  greater value (pawn, then knight and bishop, rook, queen, king).
- **The list**: on 2CBH ChessBase lists the game before the one found.

None is in its help, and each hides positions that meet the boxes, so CBVault
does not reproduce them and finds more games:

| Search (600 random games) | ChessBase | CBVault |
|---|--:|--:|
| `bN`, attacked by `RQ` | 20 | 24 |
| `bQ`, attacked by `RB` | 18 | 29 |
| `bQ`, attacked by `K` | 9 | 143 |
| `bN`, attacked by `P**` | 34 | 47 |
| `bQ`, defended by `RB` | 4 | 31 |
| `bN`, attacked by `R`, defended by `P` | 11 | 37 |
| `bN`, attacked by `R`, defended by `K` | 0 | 22 |
| `bN`, attacked by `**`, defended by `**` | 29 | 35 |
| `bN`, attacked by `R*`, exact | 29 | 37 |

In the tenth, `bQ` attacked by `R`, exact, the 40 games on the screen were as
predicted; the total was not read. ChessBase's *Include lines* was not measured for
this page: here it has the meaning it has on the other pages. ChessBase ignores the
page altogether when it searches a PGN file.

### Speed (contributor, Mega Database 2027)

12,603,309 games replayed, warm, one run each: `bN` attacked by `RB` and defended by
`P` 7.4 s (753,763 games), `bNe5` attacked by `QRR` 4.8 s (8,529 games); `bQ`
attacked by `P**`, exact, with `--elo 2700-`, 0.5 s. The shared second stage did not slow the manoeuvres: the
Greek gift took 6.01 and 6.02 s before, 6.19 and 6.02 s after, interleaved, with the
same ids.

## How it runs

1. **Name fields are cached lazily.** Canonical readers populate compact folded fields once per database/name table. Both player lines, annotator (native) and any text share the player scan. Cancelled builds are not published; no lock is held during I/O.
2. **Header scan and worker pool are shared** with the bridge. The native positioned reader uses bounded header windows. A reusable `SearchContext` avoids pool creation on repeated parallel searches. Header-only queries never read move files.
3. **Native ending evaluation** reads the actual record start, including custom Chess960 setups, and uses GigaChess move-walk callbacks to classify the final mainline board without materialized names, annotations, FEN or a second move replay. A required unreadable record aborts the query with its native error; it is never silently skipped.
4. **Ordered streaming and bounded pages**: `NativeQuerySession::page` returns snapshot- and expression-bound cursors; `search_range` returns ordered IDs with an optional retained-result limit and exact total. Cancellation returns a typed error, never a partial exact count.
5. **CLI**: `--no-mmap` uses positioned I/O. Ordinary limited listing retains a bounded prefix while counting all matches; `--limit 0` and PGN export request all IDs. PGN destination must not exist, protecting read-only source files; failed export is nonzero. JSON includes a record kind. `--ids-only --limit 0` emits ordered IDs without resolving metadata and JSON statistics on stderr (or a single JSON object with `--json`).

```rust,no_run
use cbvault::{bridge::Database, query::{NativeQuerySession, contracts as q}};
let db = Database::open("reference.2cbh")?;
let session = NativeQuerySession::new(&db)?;
let query = q::Query::new(q::Expr::True);
let first = session.page(&query, &q::PageRequest::new(100)?.with_total(), q::Cancellation::default())?;
if let Some(cursor) = first.next {
    let next = session.page(&query, &q::PageRequest::new(100)?.after(cursor), q::Cancellation::default())?;
    println!("{:?}", next.ids);
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Original contributor measurements (PR #9; not v0.3 acceptance)

Mega Database 2026 (2CBH, 11,740,862 records), warm,
`CBVAULT_QUERY_REPORT=1 cargo bench -p cbvault --bench query`:

| Query | Matches | 1 thread | 10 threads |
|---|---:|---:|---:|
| bridge `Filter::EloAtLeast(2700)` through `extra` | 140,185 | 0.415 s | 0.093 s |
| Elo ≥ 2700, one | 140,185 | 0.363 s | 0.067 s |
| Elo ≥ 2700, both | 35,561 | 0.362 s | 0.077 s |
| White Carlsen, Black Caruana, ignore colours | 212 | 1.092 s | 0.187 s |
| Tournament contains "Wijk" | 22,843 | 0.545 s | 0.112 s |
| ECO B20–B99, moves ≤ 22 | 259,667 | 0.434 s | 0.072 s |
| Mate, games from 2025 on (replays 487,297 games) | 58,391 | 6.482 s | 0.904 s |

The original name queries paid one pass over the `.2lid`, which interleaves every
entity table (2.0 GB on this database).

On the 20,000-game fixture (`cargo bench -p cbvault --bench query`), one
thread: the bridge's `scan` with `EloAtLeast(1)` 6.34 ms, the same criterion as
a query 0.44 ms, and a query setting every header field 0.48 ms. The two scans
do not do the same work: `scan` resolves the names of every match it returns,
the query returns ids.

## Integrated benchmark evidence

Run `scripts/query-paired-bench.py --report /absolute/private/report.json` for the synthetic A/B/C subset. It pairs equivalent ID-only work and checks exact generated expected IDs. Diagnostic runs are not release gates; the private real-source and remaining memory, latency and reader gates are required by the OpenSpec.

## Not yet established

- The **classic time control**: the `.cbt` type byte is not decoded, so the
  query refuses it rather than guessing.
- **Good games / Beautiful games**: which header, flag or medal bits ChessBase
  uses is not established; they are not offered.
- **In repertoire** needs a repertoire database's positions; it is not offered yet.
- **Sacrifice** on the "Position" page: ChessBase's own look-ahead, refused.
- **Tablebases**, **Blocked** and **Not blocked** on the "Material" page:
  ChessBase's help does not define "Tablebases", its two descriptions of
  "Not blocked" disagree, and no reading of "Blocked" matched ChessBase's
  count; all three are refused.
- The **Position** page implements canonical, format- and index-independent
  semantics: a bounded inclusive move window `First..=Last`, explicit
  `MoveNumbering::Fen` / `Relative`, explicit `RecordScope` (`Games`,
  `Analysis`, `GamesAndAnalysis`), and optional branch-local
  `include_variations`. CBVault deliberately does **not** reproduce
  independently demonstrated ChessBase search bugs observed during private
  acceptance on Mega Database 2026: (1) ignoring `First` on indexed `.2cbh`
  databases while honoring `First` on unindexed PGN; (2) silently expanding
  `Last` to `max(Last, First + 1)`; (3) searching White's move `end + 1`
  except when a game ends on that exact ply; and (4) conflating 0-based ply
  counting with turn handling on Black-to-move custom setups. Historical
  contributor spot-check counts from PR #11 are preserved in the table below
  for reference; independent Gate A (canonical `python-chess` oracle) and
  Gate B (100% ChessBase discrepancy accountability) verify zero CBVault
  defects and zero unexplained discrepancies across all eleven searches.

  | Search (defaults unless stated) | ChessBase | cbvault |
  |---|---:|---:|
  | wBh7, Horizontal | 344,642 | 344,630 |
  | wBh7, Vertical | 395,103 | 395,089 |
  | wBc4, Or wNf5 | 47,245 | 47,244 |
  | wPe2, Last 1 | 11,737,625 | 11,737,194 |
  | wPe4 bPe5 wNf3, Last 1 | 1,323,164 | 1,323,125 |
  | wPe4 bPe5 wNf3, Last 2 | 1,323,164 | 1,323,125 |
  | wKg1, Last 5 | 2,125,503 | 2,125,073 |
  | wKg1, Last 10 | 7,308,826 | 7,308,249 |
  | bKg8, Last 10 | 6,702,349 | 6,701,773 |
  | wKg1, First 10, Last 10 | 7,794,831 | 7,794,229 |
  | wKg1, First 10, Last 40 | 9,239,530 | 9,239,209 |

  Independent exact-membership verification against ChessBase 26 across all
  eleven searches on a current Mega Database 2026 snapshot accounted for 100%
  of the remaining differences: (1) ChessBase includes `Analysis` records while
  `cbvault` defaults to `Eligibility::Games` (`--records all` opts in); (2)
  ChessBase's native-database search counts plies from 0 regardless of a custom
  FEN's starting move number or side to move (and ignores `First` on indexed
  native databases, while honoring `First` on unindexed PGN); and (3) ChessBase
  silently extends `Last` to `max(Last, First + 1)` and searches White's extra
  move `end + 1`. A genuine defect in White null-move move-number tracking (five
  games on the licensed corpus) was fixed in `MainLine` with synthetic classic
  and 2CBH regressions. See
  [ADR-009](../openspec/adr/009-canonical-chess-search-semantics.md) and
  [search-validation.md](search-validation.md) for the complete architecture
  record, 11-case validation tables, Gate A/B results, and paired benchmarks.

## Local reference manifest (private only)

The private membership gate requires `CBVAULT_QUERY_GOLD_MANIFEST`, an absolute
JSON path on the licensed database host. Do not commit it. Schema 1 has
`oracle: "independent-chessbase"` and a `datasets` array with roles classic,
native and special. Each dataset has `db` (absolute header path), `records`,
(one-based searchable records, excluding reserved file header slot 0),
`reference_revision`, `id_mapping` (description of how reference game IDs were
mapped to physical 1-based CBVault records), `members` (all member paths and
SHA-256 hashes), and `cases`. Fingerprint the actual same-stem reader
members, including classic annotations (`.cba`) and every present optional
reader member (classic `.cbj`, `.cbe`, `.flags`, `.cbtt`, `.cbl`; native
`.2cba`, `.2lgd`, `.2lcd`). Reject case-insensitively ambiguous names or
a different database's file even if its extension matches. Each case contains a unique `name`, `covers`
(array of coverage labels enforced by the script), `args` (search criteria,
no execution options), `ids_file` (relative to the manifest, one sorted
physical game ID per line), `ids_sha256`, `expected_count`, and optional
`expected_failed` (default zero; independently adjudicated).

Generate reference IDs from ChessBase or another approved independent oracle
with a verified identity mapping; never generate them from the candidate.
Use the same licensed main databases as existing private gold tests. The
script checks source and reference fingerprints, exact ordered membership,
counts and failure diagnostics across mapped/positioned reads and 1/4/10
workers (bounded by available hardware). This is a correctness gate, not a
substitute for private paired performance and resource acceptance. Position
criteria can be included in the manifest; `--position-only` runs just those
cases on one or more independently fingerprinted sources as a diagnostic,
not as a substitute for the full gate. Reports give exact missing/extra
counts, streaming SHA-256 digests (`missing_sha256`, `extra_sha256`), and
bounded samples of physical IDs for local adjudication.

For **Gate B** (`--gate accountability`), each manifest case includes an
`accountability` object referencing a local `evidence_file` (with its SHA-256)
that binds the exact `missing_sha256` and `extra_sha256` streams to mutually
exclusive, collectively exhaustive `missing_categories` / `extra_categories`
(`disjoint_verified: true`, `cbvault_defects: 0`, `unexplained: 0`). Replacing
a single disputed ID while preserving the total count fails the gate.

## Continuous GitHub acceptance

CBVault is public/open source. CI minutes are not a project optimization
constraint. The integration workflow runs automatically on every push to
the integration branch, on pull requests targeting integration/release,
and on manual dispatch. It calls existing functional, fuzz and standalone
checks, runs full synthetic paired cases with resource gates on Linux,
and representative mapped/positioned paired cases on macOS and Windows.
Expand the matrix and repeat measurements whenever useful for correctness
or performance. It never receives private paths or database contents.
The remaining private paired, existing reader/PGN/replay and RSS gates
are still independently required by the design; a green subset is not
release acceptance.
