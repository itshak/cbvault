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

**Status:** Game data and Position are released in v0.4.0. Material was independently accepted on its integration branch; the shared-native consolidation is unreleased and must pass its own gates. All later pages are proposals, not supported public API. See [consolidation](coordinated-native-consolidation.md).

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

### Material: independently accepted (PR #16, unreleased consolidation candidate)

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

### Annotations: 🔜 planned

**What it is:** a search over **stored annotations**. It is deterministic,
because the boxes only check what the annotation file holds.

**Native decoder foundation and canonical annotation membership/evidence exist in the integration candidate; individual UI-box meanings still require independent qualification:**
- the readers are `cbh/annotations.rs` and `twocbh/annotations.rs`;
- the type table is `Kind` in `cbvault-format/src/game/annotations/mod.rs`;
- the payload decoders are in `game/annotations/details.rs`.

| Box | Plan | Data |
|---|---|---|
| Text1 / Text2, Whole word | 🔜 Reuse `Needle` and the existing folding. ❓ whether the two texts combine with OR or AND, and what a single blank means ("much text") | Types 02 / 82 |
| Symbols | 🔜 Move and position NAGs | Type 03 |
| Colours | 🔜 | Types 04 / 05 |
| Training | 🔜 | Type 09 |
| Multimedia | 🔜 | Types 0a, 0b, 20, 25 |
| Pawn structure | 🔜 | Type 14 |
| Piece path | 🔜 | Type 15 |
| Variations | 🔜 The game has variations | Moves file |
| Any text / Any symbols | 🔜 | Types 02 / 82 / 03 |
| Critical opening / middlegame / endgame position | 🔜 | Type 18, value 1 / 2 / 3 |
| Deleted | 🔜 ❓ the bit's position on 2CBH | Header |
| Position | 🔜 The game starts from a given position | Header + start position |
| 960 | 🔜 ❓ what 0 means | `Eco::Chess960(n)` |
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

### Attacks: 🔜 planned

**What it is:** a static attack and defence count on each position. It is
deterministic.

**Query shape:**

```text
AttackQuery { piece: (Color, Role), square: Option<Square>,
              attacked_by: [u8; 6], defended_by: [u8; 6],
              additional_attackers: u8, additional_defenders: u8,
              exact: bool }   // "No other attackers or defenders"
```

**Plan:**
- Count direct attacks with gigachess `attackers_to` and the real occupancy.
- X-rays and pins are not counted; this is documented, and one control
  search checks it ❓.
- Window: the main line, plus variations with "Include lines".

### Manoeuvres: 🔜 planned

#### The core (deterministic)

**Query shape:**

```text
ManoeuvreQuery { steps: Vec<Step>, not, check_move_order, mirror,
                 first_move, last_move, length }      // dialog defaults 0, 200, 6
Step { side: White | Black | Any, piece: Option<Role>,
       from: SquareMask, to: SquareMask,               // "?" per character
       capture: Any | Nothing | Role, promotion: Option<Option<Role>>,
       check, double_check, mate, stalemate }
```

**Wildcards:** ChessBase's per-character `?` (`??h7`: any square to h7;
`?3?3`: any move along the 3rd rank) compiles to a 64-bit square mask.

**Matching, allocation-free:**
- Each ply computes the mask of the steps it satisfies (at most 16 steps).
- A ring buffer keeps the last `length` plies.
- **Check move order:** the steps must appear in order inside the window.
- **Without order:** each step needs a distinct ply. This is a small bitmask
  dynamic program, cheap because there are few steps.
- **Not:** negates the game's result.
- **Mirror (g1 = g8):** also tries the colour-mirrored steps.

**CLI:** ChessBase 15's expert notation, e.g. `--manoeuvre "wB??-h7xP+"`,
with steps separated by `;`.

| Box | Plan |
|---|---|
| Check, Double check, Mate, Stalemate | 🔜 From `checkers_bb` and `legal_moves`, computed only when asked |
| Promotion (and to what) | 🔜 |
| Sacrifice / Loses material | 🔜* The material swing (P1 N3 B3 R5 Q9) across the window |
| Win, Only move | ⛔ They need an engine evaluation |

#### Tactics motifs (explicit definitions)

Each box becomes a move predicate with a documented classical definition:

| Motif | Definition (draft) |
|---|---|
| Pin / Skewer | A line through a less / more valuable man to a target behind it |
| Double attack | The moved man attacks two targets that are more valuable or undefended |
| Discovered attack | The move opens a line of attack for another man |
| X-ray attack | An attack through an enemy man along a line |
| Back rank | Mate or a mating threat on the last rank, with the king hemmed in by its own pawns |
| Promotion | A promotion is part of the combination |
| Trapped piece | An attacked piece with no safe square (by SEE) |
| Remove defender, Deflection, Decoy, Overworked piece | A capture or check that removes, lures or overloads the only defender of a target |
| Zwischenzug | The move skips an available recapture for a check or a bigger threat |
| Clearance | A man leaves a square or line that another man uses next |
| Demolition | A sacrifice on the king's pawn shelter |
| Loses material | Negative SEE for the move |

All motifs are 🔜*. They need SEE and pin / x-ray helpers in **gigachess**,
which is the only chess core allowed (CONTRIBUTING rule 3). A separate
gigachess PR is proposed.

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

The shared contract is [ChessDB](https://github.com/forceply/chessdb).
The 0.3 candidate is undergoing final acceptance. Do not introduce a second
public search language or change common types for ordinary feature development.

1. **Move events.** The optional native event visitor in this integration
   candidate supplies ChessDB MoveEventRef, demand-driven facts, checked
   before/after boards, canonical branch paths, numbering and typed visitor
   failures. It is isolated from ordinary built-in plans. SequenceShape and
   SequenceWitnessRef define bounded sequence evidence without mandating
   a matching algorithm. The hosted nested-variation fixture is the first
   acceptance check; custom starts, null moves, special move facts, mate,
   cancellation, resource/performance gates and real contributor operation
   coverage must pass before the handoff is called complete.
2. **Annotation stage.** Native canonical membership and borrowed raw/resolved
   annotation evidence are available. Distinguish missing, unsupported,
   undecodable and unresolved attachments. Specific medal/critical-position
   values are native evidence until their mappings are independently proven.
3. **Combining pages.** Keep typed common Boolean semantics, independent
   windows, record scope, witnesses and explicit capability refusal. A driver
   extension can define its own canonical parameters and typed coarse operation.
   Generic RecordAtom::Extension remains unsupported by the ordinary native
   planner until a specific extension is implemented and qualified. Do not
   advertise arbitrary extension composition merely because the envelope exists.
4. **Shared typed contracts.** ChessDB owns caller-visible meaning; GigaChess
   owns move/geometry/SEE rules; CBVault owns native replay and search logic.
   New features use additive, driver-specific versioned extension schemas
   before promoting proven cross-driver semantics. A compatibility-breaking
   change requires explicit owner review, not a routine search-page PR.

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
| 3 | `search-attacks` | Static predicate; the attack helpers serve the tactics later |
| 4 | `search-manoeuvres` | Builds the move events, where the API shape matters most |
| 5 | `search-manoeuvre-tactics` | Needs the gigachess SEE and pin helpers |
| 6 | `search-strategy` | Reuses the shared canonical pawn geometry |
| 7 | `search-repertoire` | Independent; needs a repertoire database |

## Open questions

1. **API shape:** resolved architecturally: ChessDB shared contract and optional native execution. Complete the contributor profile acceptance before freezing the public integration surface.
2. **Base branch:** wait for the final tagged, performance-qualified CBVault release consuming the published ChessDB 0.3 family. Do not start from a temporary experiment pin.
3. **Explicit definitions:** are explicit, documented definitions acceptable
   for the geometric tactics and strategy boxes?
4. **GigaChess:** qualified geometry, pin/x-ray, SEE and move-event primitives exist; use the approved published version and check the particular required semantic fixtures.
5. **ChessBase's criteria:** is there any way to discover the criteria behind
   the opaque boxes, beyond exact membership and independently verified witnesses?
