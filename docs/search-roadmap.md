# Search roadmap: ChessBase's search dialog in cbvault

**Goal:** offer every search of ChessBase's search dialog, over classic
(`.cbh`) and 2CBH (`.2cbh`) databases, through `cbvault::query` and
`cbvault search`.

This document tracks, page by page:
- what is done;
- what is refused and why;
- what is planned;
- the open questions.

**Other documents:**
- For users: [search-guide.md](search-guide.md).
- Semantics, API and measurements of what is done: [search.md](search.md).

**Status (0.6):** Game data, Position and Material have qualified native implementations. The shared ChessDB 0.4 typed contract and CBVault native annotation inventory, predicates and borrowed visitors are available in the 0.6 release source. The Annotations page is mapped in `cbvault search` (`search-annotations`), and the core of the Manoeuvres page is implemented (`search-manoeuvres`), and so is the Attacks page (Unreleased, `search-attacks`); the other pages remain future work. Use the [public contract](public-contract-0.6.md) and [migration guide](release-0.6.md); a roadmap proposal is not a supported API.

## How we decide what a box means

1. **ChessBase's public help comes first:** the ChessBase 17/18 help and the
   ChessBase articles. Each source is cited in the OpenSpec change of the page.
2. **Independent qualification.** Compare exact ordered physical-record IDs
   on identified database snapshots, not merely totals. Retain ordered hashes,
   classify every delta where possible, and verify semantic witnesses against
   independent oracles and synthetic edge cases. Record revisions and corpus
   fingerprints; report sampling limits and unresolved differences explicitly.
   Licensed checks are scoped to changed semantics, not repeated by default.
3. **Guessing is not implementing** (CONTRIBUTING rule 5). A box whose meaning
   cannot be established returns `QueryError::Unsupported`.
4. **Explicit definitions for the opaque boxes.**
   - **Where the idea is geometric:** some boxes come from classifiers
     ChessBase never published, and the ideal would be to match its results.
     Where such a box is geometric (a pin, a fork, an outpost, opposite
     castling…), we write an explicit classical definition in `search.md`,
     measure the distance to ChessBase and report it, but never tune the
     definition to the count. This is the policy already used for the
     canonical backward-pawn definition.
   - **Where the box needs an evaluation:** such boxes (which side stands
     better, or whether a move is the only good one) need an engine and
     stay `Unsupported`.
5. **Performance is part of correctness** (ADR-001/002).
   - Every hot path is allocation-free.
   - Every hot-path change gets a paired benchmark.
   - A new page must not slow down the existing ones.

## Status by page

Legend:
- ✅ done;
- ✅* done with an explicit definition that is not claimed equal to ChessBase;
- ⛔ refused (`Unsupported`);
- 🔜 planned;
- 🔜* planned with an explicit definition;
- ❓ meaning still to be measured.

### Game data: ✅ done (PR #9, v0.3)

**Done:** all fields except those below. See [search.md](search.md#the-fields).

| Box | Status | Note |
|---|---|---|
| Time control on classic databases | ⛔ | The `.cbt` type byte is not decoded |
| Good games / Beautiful games | ⛔ | The header, flag or medal bits used are not established |
| In repertoire | 🔜 | See [In repertoire](#in-repertoire-planned) |

### Position: ✅ done (PR #11, v0.4.0)

**Done:**
- Look for / Or / Exclude;
- jokers and mirrors;
- First / Last / Length;
- move numbering;
- variations;
- record scope.

ChessBase's own window quirks are deliberately not reproduced (ADR-009).

| Box | Status | Note |
|---|---|---|
| Sacrifice | ⛔ | ChessBase's look-ahead is not published. The material swing planned for Manoeuvres might later give it an explicit definition |

### Material: implemented (PR #16 and 0.6 consolidation)

**Done:**
- the count boxes Q, R, B, N, P, Minor and Total;
- the pawn boxes and their "!" forms;
- Ignore colours, Difference and the Total checkbox;
- opposite and even bishops, good and bad bishop;
- symmetric and not symmetric, both wings and one wing;
- Length, Last and Position Setup.

| Box | Status | Note |
|---|---|---|
| Backward | ✅* | Classical definition; substantial documented divergence from ChessBase, not exact equivalence |
| Tablebases | ⛔ | Not defined in the help |
| Blocked | ⛔ | No reading matched ChessBase's count |
| Not blocked | ⛔ | The help's two descriptions disagree |

### Annotations: ✅ mapped (`search-annotations`), some boxes refused

**What it is:** a search over **stored annotations**. It is deterministic,
because the boxes only check what the annotation file holds.

**Done in `search-annotations`:** each box below maps onto the shared ChessDB 0.4 annotation predicates; semantics and the Mega measurements are in [search.md](search.md#the-annotations-page). The native pieces it reuses:
- the readers are `cbh/annotations.rs` and `twocbh/annotations.rs`;
- the type table is `Kind` in `cbvault-format/src/game/annotations/mod.rs`;
- the payload decoders are in `game/annotations/details.rs`.

| Box | Plan | Data |
|---|---|---|
| Text1 / Text2, Whole word | ✅ Either text; whole word optional. A single blank ("much text") ⛔ threshold not published | Types 02 / 82 |
| Symbols | ✅ One symbol per search; several ⛔ combination not established | Type 03 |
| Colours | ✅ Squares or arrows | Types 04 / 05 |
| Training | ✅ | Type 09 |
| Multimedia | ✅ | Types 0a, 0b, 20, 25 |
| Pawn structure | ✅ | Type 14 |
| Piece path | ✅ | Type 15 |
| Variations | ⛔ Not an annotation; needs a shared record atom | Moves file |
| Any text / Any symbols | ✅ | Types 02 / 82 / 03 |
| Critical position, any phase | ✅ | Type 18 |
| Critical opening / middlegame / endgame position | ⛔ The shared kind has no phase | Type 18, value 1 / 2 / 3 |
| Deleted | ⛔ The native session selects active records only | Header |
| Position | ⛔ Not an annotation; needs a shared record atom | Header + start position |
| 960 | ⛔ Not an annotation; needs a shared record atom | `Eco::Chess960(n)` |
| Include lines in search (dialog footer) | ✅ Already `include_variations` | |

### Medals: 🔜 planned

**What it is:** sixteen boxes. When several are ticked, all must be present
(ChessBase help).

**Where medals are stored:**
- the classic header has a u16 at 0x25 (`GameHeader::medals`);
- the 2CBH location is still to be found;
- there are also per-move type 22 annotations.

**The bit mapping is not established.** The names in `details.rs` differ from
the dialog's order from bit 8 on.

**Plan:**
- compute a per-bit histogram over Mega Database 2026;
- anchor it with 2–3 ChessBase searches on rare medals;
- any bit that is not confirmed stays `Unsupported`.

### Attacks: ✅ done (`search-attacks`)

**What it is:** a static attack and defence count on each position. It is
deterministic.

**Done:** the man and its square, *Attacked by*, *Defended by*, *Additional*, *No
other attackers or defenders* and *Include lines*, with the semantics measured in
ChessBase: see [search.md](search.md#the-attacks-page). The control search showed
that men behind others on the same line do count, contrary to the first plan, and
that pinned men count. It is a native stage
(`NativeQuerySession::search_attacks`); a shared predicate is left to a ChessDB
proposal.

### Manoeuvres: ✅ done (`search-manoeuvres`, `search-manoeuvre-tactics`)

#### The core

Steps, Moves, Length, Check move order, Mirror, Include lines and Not per
step, with the semantics measured in ChessBase: see
[search.md](search.md#the-manoeuvres-page). It is a native stage next to the
query (`NativeQuerySession::search_manoeuvre`). A shared predicate is left to
a ChessDB proposal, which must also decide how to express Not per step.

| Box | Plan |
|---|---|
| Check, Double check, Mate, Stalemate | ✅ From `checkers_bb` and `legal_moves`, computed only when asked |
| Capture, Promotion (and of or to what) | ✅ |
| Not in other places, or with a move window | ❓ Refused until measured |
| Sacrifice / Loses material | ✅* The exchange on the destination (P1 N3 B3 R5 Q9) loses at least one pawn / two |
| Win, Only move | ⛔ They need an engine evaluation |

#### Tactics motifs (explicit definitions)

✅* Each box is a move predicate with a documented classical definition, stated in
full, with its measured distance to ChessBase, in
[search.md](search.md#the-tactics-boxes). In short:

| Motif | Definition |
|---|---|
| Pin / Skewer | A line through a less / more valuable man to a target behind it; also a move a pinned man cannot answer |
| Double attack | The moved man attacks two targets that are more valuable or undefended |
| Discovered attack | The move opens a line of attack for another man |
| X-ray attack | Support along a line through the enemy man that could take |
| Back rank | Mate along the king's first rank, now or if the moved man is taken |
| Promotion | A promotion, now or against any reply |
| Trapped piece | An attacked piece with no safe square (by SEE) |
| Remove defender, Deflection, Decoy, Overworked piece | A capture or check that removes, lures or overloads the only defender of a target |
| Zwischenzug | The move skips an available recapture for a check or a bigger threat |
| Clearance | A man leaves a square or line that another man uses next |
| Demolition | A sacrifice on the king's pawn shelter |
| Loses material | The exchange or more is lost on the destination |

GigaChess 0.6 supplies the exchange evaluation, pins and x-rays they need. Most
motifs also require that the move wins material within three plies.

### Strategy: 🔜 planned, partly

**Rule (ChessBase help):** all ticked themes must appear in the game, "not
necessarily at the same time". We add a persistence of N plies per theme,
with N to calibrate ❓.

| Group | Box | Plan |
|---|---|---|
| Structure | Open / Closed position | 🔜* No locked pawns on files c–f / a locked central chain |
| | Space advantage | 🔜* Squares controlled in the enemy half behind the pawn chain |
| | Pawn majority king / queen side | 🔜* |
| | Passed pawn | 🔜* Reuses shared canonical Material predicates |
| | Isolated d-pawn | 🔜* An isolated pawn on the d-file |
| | Backward pawn | 🔜* Reuses shared canonical Material predicates |
| | Symmetry / Asymmetry | 🔜* |
| | Pawn tension | 🔜* Pawns attacking each other |
| Pieces | A strong pair of bishops | 🔜* One side has both bishops and the other does not |
| | Opposite bishops | 🔜* Reuses shared canonical Material predicates |
| | Bad bishop | 🔜* Reuses shared canonical Material predicates |
| | Strong knight | 🔜* A pawn-supported outpost that no enemy pawn can attack |
| | Strong bishop | 🔜* An open long diagonal |
| | Strong rooks | 🔜* An open file or the 7th rank |
| | Reckless king | 🔜* An exposed king in the middlegame (definition to write) |
| | Strong square | 🔜* An empty outpost |
| Plans | Opposite castling | 🔜* Kings castled on opposite wings |
| | Gambit | 🔜* A side a pawn down for N plies in the opening |
| | King's attack, Queen side play, Center play | 🔜* Where the activity concentrates (definition to write) |
| | Successful defense, Counter play, Attack weakness, Winning sacrifice, Sharp, Sharp opening, Calm | ⛔ They need an evaluation |
| Result | Better / Worse / Equal | 🔜 ❓ The side showing the theme won / lost / drew |
| Colour | Both / White only / Black only | 🔜 |

**Not reproduced:** ChessBase's "theme strength" ordering. This is documented.

### In repertoire: planned

**What it is:** a box on the Game data page.

**Plan:**
- Read a repertoire database (any database the user names) into a set of
  eligible non-root positions, with an explicit minimum ply or selected anchors.
- Exclude trivial shared initial positions and define variant, side-to-move,
  castling and en-passant identity, scope and transposition policy. Verify
  equality beyond the lookup hash. Matching rules still require acceptance.

## Shared foundations (before the new pages)

1. **Move events.** Manoeuvres and the tactics need the move, not only the
   board. Extend `Pages`, or add a sibling trait, with
   `(before: &Board, mv, after: &Board, number, main)`.
   - Preserve shared canonical board predicates and specialized replay.
   - Check state is computed only when asked, through `wants_checkers`.
2. **An annotation stage.**
   - Header-first evaluation and selective native replay are implemented.
   - Annotation predicates request native annotation facts only when needed.
   - No pointer is known absence of stored annotation facts, not automatic
     rejection: negation and header/replay-only criteria may still match.
   - Unreadable data and unsupported kinds are distinct from absence.
   - Use borrowed annotation facts and resolve move attachments only when needed.
   - The stage order is decided by benchmark.
3. **Combining pages.** Use the shared typed record/board expression semantics.
   - Each page keeps its own window.
   - It stops at the first failure.
   - It stays statically specialised, so unused pages cost nothing.
4. **Shared typed contracts.** Use the existing published ChessDB 0.4 typed query and annotation contracts. Propose additive shared extensions upstream only when an existing contract cannot express the verified semantics. Do not fork the common query types; CBVault supplies native facts and its own execution.

## Delivery

**Each page is one PR and one OpenSpec change,** with:
- unit tests per box;
- synthetic classic and 2CBH fixtures (the fixture builder gains annotation
  records);
- a CLI test;
- a paired benchmark against the base revision;
- updates to `search.md`, `search-guide.md`, this roadmap, the CHANGELOG and
  `provenance.md`.

**Suggested order:**

| # | OpenSpec change | Why this position |
|---|---|---|
| 1 | `search-annotations` | Stored data, self-contained; builds the annotation stage |
| 2 | `search-medals` | Reuses the annotation stage |
| 3 | `search-attacks` | ✅ Static predicate; the attack helpers serve the tactics later |
| 4 | `search-manoeuvres` | Builds the move events, where the API shape matters most |
| 5 | `search-manoeuvre-tactics` | ✅ Uses the SEE and pin helpers of GigaChess 0.6 |
| 6 | `search-strategy` | Reuses the shared canonical pawn geometry |
| 7 | `search-repertoire` | Independent; needs a repertoire database |

## Open questions

1. **API shape:** what form will the query API shared with PlyByte take, and
   where should a new page plug in?
2. **Base branch:** should new work start from the material integration
   branch, or wait for its merge?
3. **Explicit definitions:** are explicit, documented definitions acceptable
   for the geometric tactics and strategy boxes?
4. **gigachess:** answered: 0.6 has SEE and pin / x-ray helpers.
5. **ChessBase's criteria:** is there any way to discover the criteria behind
   the opaque boxes, beyond exact membership and independently verified witnesses?
