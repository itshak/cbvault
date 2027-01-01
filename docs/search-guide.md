# Searching games with `cbvault search`: a user guide

This guide shows how to run, from the command line, the searches you would
make in ChessBase's search dialog (the "Search mask"). It follows the dialog
page by page. If you know where a box is in ChessBase, you can find its
`cbvault` option here.

- Library users and contributors: the exact semantics, the Rust API and the
  measurements are in [search.md](search.md).
- What is done and what is planned: see [search-roadmap.md](search-roadmap.md).

**0.6 documentation:** Game data, Position and Material are available in the 0.6 release source. The shared native Rust API also supports qualified stored-annotation predicates, and `cbvault search` maps the Annotations page onto them. The Manoeuvres page is available without its tactical boxes (Unreleased). Use the matching release and capability discovery. Other pages remain roadmap items.

## Contents

- [The basics](#the-basics)
- [Game data page](#game-data-page)
- [Position page](#position-page)
- [Material page](#material-page)
- [Annotations page](#annotations-page)
- [Manoeuvres page](#manoeuvres-page)
- [Attacks page](#attacks-page)
- [Combining pages](#combining-pages)
- [Pages and boxes not available yet](#pages-and-boxes-not-available-yet)
- [Differences from ChessBase you may notice](#differences-from-chessbase-you-may-notice)

## The basics

```bash
cbvault search <database> [criteria] [output options]
```

- `<database>` is a ChessBase database, either classic (`.cbh`) or modern
  (`.2cbh`). The file is opened **read-only** and never modified.
- Every criterion is optional. All the criteria you give must hold: they are
  combined with AND, as when you fill several boxes in ChessBase.
- With no criteria at all, every game matches.

**Output options**

| Option | What it does |
|---|---|
| *(nothing)* | Lists the first 50 matches: ID, White, Black, result, date, event. The count and the time go to stderr |
| `--limit N` | Lists the first N matches (`--limit 0` lists all) |
| `--pgn found.pgn` | Writes **every** match to a new PGN file. An existing file is never overwritten |
| `--json` | Prints the result as JSON |
| `--ids-only` | Prints only the game IDs, one per line |
| `--threads N` | Number of worker threads (default: all cores) |
| `--from ID`, `--to ID` | Searches only a range of game IDs |
| `--no-mmap` | Reads the files with ordinary reads instead of memory mapping |

**Typical session**

```bash
# How many games? Look at the count printed at the end.
cbvault search "Mega Database 2026.2cbh" --white "Carlsen, Magnus" --elo 2700-

# Happy with the count? Export them.
cbvault search "Mega Database 2026.2cbh" --white "Carlsen, Magnus" --elo 2700- --pgn carlsen.pgn
```

On Windows PowerShell, write each command on one line, or end lines with a
backtick (`` ` ``) instead of `\`.

## Game data page

These criteria read only the game headers, so they are fast even on
millions of games.

| ChessBase box | `cbvault` option | Example |
|---|---|---|
| White / Black | `--white "Last, First"`, `--black "Last, First"` | `--white "Carlsen, Magnus" --black Caruana` |
| Ignore colours | `--ignore-colours` | Either player may have had White |
| Wins only | `--wins-only` | The White-line player won (needs `--white`) |
| How names match | `--names prefix\|contains\|exact` | Default `prefix`: `Carl` finds Carlsen |
| Tournament | `--tournament TEXT` | Matches the title or the place: `--tournament Wijk` |
| Annotator | `--annotator TEXT` | `--annotator Kasparov` |
| How the texts above match | `--texts prefix\|contains\|exact` | Default `contains` |
| Any text (+ Not) | `--any-text TEXT [--not]` | Text in a player, tournament, annotator or source; `--not` keeps the games where it appears nowhere |
| Year | `--year FROM-TO` | `--year 2020-2026`, `--year 2024.03-2024.06`, `--year 2025-` |
| ECO | `--eco FROM-TO` | `--eco B20-B99`, with sub-codes: `--eco C42/01-C42/99` |
| Moves | `--moves FROM-TO` | `--moves 0-22`: short games |
| Elo | `--elo FROM-TO [--elo-mode one\|both\|avg]` | `--elo 2700- --elo-mode both` |
| Elo difference | `--elo-diff-max N` or `--elo-diff-min N` | `--elo-diff-min 300`: big upsets possible |
| 1-0, 0-1, ½, 0-0 | `--result 1-0,0-1,1/2,0-0` | `--result 1-0,1/2` |
| Mate, Stalemate, Check | `--result mate,stalemate,check` | `--result mate`: the game ends in mate |
| Time control | `--time-control classical\|rapid\|blitz\|correspondence` | `.2cbh` databases only |
| Text (guiding texts) | `--text` | Searches text records instead of games |
| Games / analysis records | `--records games\|analysis\|all` | Default `games` |

**Rules worth knowing**

- **Names and texts:** case and Latin accents are ignored, so `gonzalez` finds
  González.
- **Missing data never matches a range:** a game with no date is outside every
  `--year`, and a game with no rating is outside every `--elo`.
- **Results:** results are combined with OR among themselves, and so are
  mate/stalemate/check; the two groups are combined with AND.
  `--result 1-0,mate` means "White won, and the game ended in mate".

```bash
# Draws between Carlsen and Caruana in either colour, both players 2700+.
cbvault search db.2cbh --white "Carlsen, Magnus" --black Caruana --ignore-colours \
  --elo 2700- --elo-mode both --result 1/2

# Sicilian miniatures won by White.
cbvault search db.2cbh --eco B20-B99 --moves 0-25 --result 1-0
```

## Position page

Looks for a **partial position**: some men on some squares, at some point of
the game. The games are replayed move by move, so this is slower than the
Game data page. Combine it with Game data criteria to make it faster.

**How to write a board**

A board is one letter per man followed by its squares:
- `KQRBNP` are White's men and `kqrbnp` Black's;
- `X` and `x` mean any white or black man;
- one letter may take several squares.

`"Kg1 Rf1 Pf2g2h2 bh7"` means a white king on g1, a white rook on f1, white
pawns on f2, g2 and h2, and a black bishop on h7. Squares you don't mention
may hold anything.

| ChessBase box | `cbvault` option | Meaning |
|---|---|---|
| Look for (main board) | `--look-for BOARD` | All these men stand on these squares |
| Or board | `--or BOARD` | At least one of these men is there too |
| Exclude board | `--exclude BOARD` | None of these men is there |
| Mirror horizontal / vertical | `--mirror h`, `--mirror v`, `--mirror hv` | `h` also finds the board mirrored top-bottom with the colours swapped; `v` mirrored left-right |
| First, Last | `--first-move N`, `--last-move N` | The move window (defaults 1 and 40) |
| Length | `--length N` | The board must stand for N positions in a row (plies). Default 1 |
| Move numbering | `--move-numbering fen\|relative` | Games that start from a set-up position: count from the FEN's move number (default) or from 1 |
| Include lines in search | `--include-variations` | Also search the variations (default: main line only) |

```bash
# A white bishop on h7 with the black king on g8 (the classic bishop sac), White won.
cbvault search db.2cbh --look-for "Bh7 kg8" --mirror v --result 1-0

# Isolated queen's pawn positions: a white pawn on d4 and no white pawn on the c- or e-file.
cbvault search db.2cbh --look-for "Pd4" --exclude "Pc2c3c4c5c6c7e2e3e4e5e6e7" --first-move 10 --last-move 30 --length 6
```

The second example shows a typical use of Length: the position must last 6
plies, which skips short-lived positions in the middle of a tactic.

## Material page

The Material page uses the shared ChessDB 0.4 contract.

Looks for **how many men each side has**, and the shape of the pawns, at some
point of the main line. The initial board and every post-move board are eligible
within the inclusive window. Length counts consecutive positions, not full moves.
FEN numbering starts at the setup fullmove; relative starts at 1; only Black moves
advance the fullmove label, including null moves. Position may search variations,
but Material never does. The CLI numbering switch applies to both pages.

**How to write the material of a side**

One letter and a count per box:
- the letters are `Q R B N P`, plus `M` for minor pieces (bishops + knights)
  and `T` for the total (king and pieces, **not** pawns);
- a count is `n` (exactly), `n..m` (from n to m), `n..` (at least n) or `..m`
  (at most m);
- a letter you leave out accepts any number, like an empty box in ChessBase.

| ChessBase box | `cbvault` option | Example |
|---|---|---|
| White's boxes / Black's boxes | `--white-material SIDE`, `--black-material SIDE` | `--white-material "Q0 R1 B0 N0"` |
| Doubled, Passed, Connected, Isolated, Backward | `--white-pawns BOXES`, `--black-pawns BOXES` | `--white-pawns "isolated,passed"` |
| The "!" pawn boxes ("no pawn is…") | prefix with `!` | `--black-pawns "!passed"` |
| Right-column boxes | `--material-flags FLAGS` | `--material-flags ignore-colours,opposite-bishops` |
| Length | `--material-length N` | Default 1 |
| Last | `--material-last N` | Default 999 |
| Position Setup | `--material-from-fen FEN` | Exactly the material of that position |

**The right-column flags**

| Flag | Meaning |
|---|---|
| `ignore-colours` | The sides may be swapped (pawn boxes included) |
| `difference` | Black's boxes become **Black minus White** and may be negative |
| `total` | White's count boxes count both sides together; Black count boxes are ignored, but both sides' pawn flags still apply |
| `opposite-bishops` / `even-bishops` | Each side has one bishop, on different / the same colour squares |
| `good-bishop` / `bad-bishop` | A side's bishop is good / bad (both flags: one side good, the other bad) |
| `symmetric` / `not-symmetric` | Same number of pawns of each side on every file, or not |
| `both-wings` / `one-wing` | Pawns on both halves of the board (a–d and e–h), or on one half only |

**Pawn box definitions**

| Box | A pawn is so when… |
|---|---|
| Doubled | another pawn of its side is on its file |
| Passed | no enemy pawn is ahead of it on its file or the neighbouring files |
| Connected | a pawn of its side is on a neighbouring file |
| Isolated | no pawn of its side is on a neighbouring file |
| Backward | no pawn of its side is beside or behind it on a neighbouring file, and the square in front is attacked by an enemy pawn |

```bash
# Rook endings: each side has only a rook (and any pawns).
cbvault search db.2cbh --white-material "Q0 R1 B0 N0" --black-material "Q0 R1 B0 N0"

# Pawn endings (ChessBase's "Reset"), in either colour.
cbvault search db.2cbh --white-material "Q0 R0 B0 N0" --black-material "Q0 R0 B0 N0" \
  --material-flags ignore-colours

# Black has one fewer rook and one more pawn than White.
cbvault search db.2cbh --material-flags difference --black-material "R-1 P1"

# Opposite-coloured bishop endings with a white passed pawn, lasting 10 plies.
cbvault search db.2cbh --white-material "Q0 R0 N0 B1" --black-material "Q0 R0 N0 B1" \
  --material-flags opposite-bishops --white-pawns passed --material-length 10
```

## Annotations page

These options find games by what their stored commentary holds. Every filled
option must hold; texts are searched everywhere (introduction, main line and
variations), ignoring case and accents.

```bash
# A comment containing "dramatic" (also "dramatically").
cbvault search db.2cbh --annotation-text dramatic

# Either of two texts, as whole words only.
cbvault search db.2cbh --annotation-text sacrifice --annotation-text exchange --whole-word

# A brilliant move (!!) in a game with coloured squares or arrows.
cbvault search db.2cbh --symbols '!!' --annotations colours

# Training questions together with some text commentary.
cbvault search db.2cbh --annotations training,any-text
```

`--annotations` takes `colours`, `training`, `multimedia`, `pawn-structure`,
`piece-path`, `critical`, `any-text` and `any-symbols`. The full list is in
`cbvault search --help annotations`. Critical positions by phase, Variations,
Position, 960 and Deleted are refused.

## Manoeuvres page

Finds games in which a sequence of moves was played, not necessarily one right
after the other.

```bash
# The Greek gift: Bxh7+, the king takes, a knight reaches g5.
cbvault search db.2cbh --manoeuvre "wB??h7xP+; bKg8h7xB; wN??g5"

# The knight's walk f3-e1-c2-e3-d5, within 20 plies, between moves 5 and 50.
cbvault search db.2cbh --manoeuvre "wNf3e1; wNe1c2; wNc2e3; wNe3d5" --manoeuvre-length 20 --manoeuvre-moves 5-50

# A queen on the g-file and a bishop on h6, in either order, by either side.
cbvault search db.2cbh --manoeuvre "wQ??g?; wB??h6" --manoeuvre-any-order --manoeuvre-mirror

# White promotes to a knight and Black does not take a knight in the next 6 plies.
cbvault search db.2cbh --manoeuvre "wP????=N; ~b?????xN"

# Black takes a protected knight on c3 with a rook (soh: loses at least the exchange).
cbvault search db.2cbh --manoeuvre "bR??c3xNsoh"

# A knight check that is a double attack.
cbvault search db.2cbh --manoeuvre "aN????+frk"
```

Each step is the side (`w`, `b`, or `a` for either), the piece, the square it
leaves and the square it reaches; `?` stands for anything. Then, if wanted,
the captured piece (`xP`), the promotion (`=Q`) and signs: `+` check, `#` mate,
`!` sacrifice, or the letters of a tactical theme such as `pin` or `frk`.

**The tactical themes are CBVault's own.** ChessBase does not publish its
rules, so these searches find other games than ChessBase does, usually more. The
[definitions and the measured distance](search.md#the-tactics-boxes) are documented.
`--manoeuvre-length` is counted in plies (half-moves) from the first step to
the last, 6 by default. The full notation is in
`cbvault search --help manoeuvres`.

## Attacks page

Finds games with a position in which a man is attacked and defended by the men you
choose.

```bash
# A black knight attacked by a rook and a bishop and defended by a pawn.
cbvault search db.2cbh --attacked bN --attacked-by RB --defended-by P

# A black pawn on f7 attacked by three men or more and defended by the king.
cbvault search db.2cbh --attacked bPf7 --attacked-by "***" --defended-by K

# A white queen attacked by one knight, by nothing else, and not defended.
cbvault search db.2cbh --attacked wQ --attacked-by N --attack-exact
```

`--attacked` is the side (`w`, `b`), the piece and, if you want, its square. The
other two take one letter per man; `*` is ChessBase's *Additional*, one more man of
any kind. The numbers are minimums, unless you add `--attack-exact` (*No other
attackers or defenders*). A rook behind another rook or the queen on the same line
counts, and so does a pinned man.

## Combining pages

All pages can be used together. Each page keeps its own move window, and all
must hold. Position and Material may match different positions in the same record.
A simultaneous match instead requires a typed existential containing both board
conditions (see the consolidation developer guide). The cheapest way to search is to give header criteria (players,
year, Elo, ECO…) together with a Position or Material page: the headers are
checked first, so only the games they keep are replayed.

```bash
# Rook endings reached by 2700+ players since 2020.
cbvault search db.2cbh --year 2020- --elo 2700- --elo-mode both \
  --white-material "Q0 R1 B0 N0" --black-material "Q0 R1 B0 N0"
```

## Pages and boxes not available yet

| ChessBase | Status |
|---|---|
| Annotations: critical position by phase, Variations, Position, 960, Deleted | Refused: the shared contract cannot express them |
| **Medals** page | Planned |
| Manoeuvres: Sacrifice, Loses material, tactical motifs | Available, by CBVault's own definitions; not ChessBase's results |
| Manoeuvres: Win, Only move | Refused: they need an engine |
| **Strategy** page | Planned, partly (see the roadmap) |
| In repertoire (Game data) | Planned |
| Good games / Beautiful games | Not offered: the stored data they use is not known yet |
| Sacrifice (Position) | Refused: ChessBase's rule is not published |
| Tablebases, Blocked, Not blocked (Material) | Refused: ChessBase's help does not define them clearly, and no reading matched its counts |
| Time control on classic `.cbh` databases | Refused: that byte is not decoded yet |

A refused box makes `cbvault` stop with an "unsupported" error: it never
guesses silently.

## Differences from ChessBase you may notice

`cbvault` follows ChessBase's published rules, checked against exact membership and independent semantic witnesses where available. Differences are not uniformly small.

- **Analysis records:** ChessBase also counts analysis records. `cbvault`
  counts only games unless you add `--records all`.
- **Move windows:** in some cases ChessBase searches one move beyond "Last" or
  ignores "First". `cbvault` keeps the window exactly as you typed it.
- **Attacks:** ChessBase skips the position right after a capture and a man attacked
  once by a man of the same or greater value. `cbvault` finds those games too; see
  the [measured distance](search.md#the-attacks-page).
- **Backward pawns:** `cbvault` uses the classical definition above.
  ChessBase's own definition is not published. The independently accepted revision has a substantial divergence (162,777 records in the ignore-colours symmetric difference).
- **Underpromotions:** exact membership comparison found additional CBVault matches
  in rook, pawn and signed-difference queries. Underpromotions explained all 66
  difference-query extras and every inspected sample of the other two queries;
  those samples do not establish every remaining case.
- **Annotation text:** `cbvault` finds every game whose stored commentary
  holds the text. ChessBase finds fewer (115 against 133 for "dramatic" as a
  whole word on the Mega Database), and misses games whose comment it
  displays. Colours also differs (39,383 against 49,209).

Historical measurements are in [search.md](search.md); independent evidence and exact source/database identities are in [Material qualification](material-search-final-qualification.md).
