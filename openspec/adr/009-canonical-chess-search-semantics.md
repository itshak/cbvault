# ADR-009: Canonical chess search semantics and independent correctness

- **Status:** Accepted
- **Date:** 2026-12-04
- **Decides:** Semantic contract, API defaults, and independent correctness criteria for position search across `.cbh` and `.2cbh`
- **Applies to:** `cbvault::query::position`, `cbvault::query`, CLI `cbvault search`, and position-search acceptance gates

---

## Context

`cbvault` aims to provide fast, useful ChessBase-style position search — piece-fragment matching (`Look for`, `Or`, `Exclude`, jokers), board mirrors (horizontal, vertical, both), move-window bounds (`First` / `Last`), consecutive half-move persistence (`Length`), and optional variation traversal — directly over read-only `.cbh` and `.2cbh` databases without building a separate index.

### Original contributor implementation (PR #11)

The initial position-search implementation in PR #11 established a strong architectural foundation:

- **Zero-allocation hot path:** incremental 64-bit `Fragment` bitboards (`12` piece-color planes plus occupancy) updated in place during `Board96` single-pass decoding, with zero heap allocation per game and zero `core::fmt` formatting.
- **Unified query pipeline:** position predicates compose cleanly with tag filters (`--white`, `--black`, `--elo`, `--eco`, `--year`, etc.) and ending predicates inside a single database pass, preserving ADR-001 (zero-allocation), ADR-004 (deterministic ordered parallel output), and ADR-007 (single-pass query execution).
- **Rich ChessBase-style feature set:** exact-board and fragment matching, `Or` alternatives, `Exclude` patterns, horizontal/vertical/both mirrors, jokers (`any`, `white`, `black`), `Length` persistence, and move-window filtering.

### Initial review findings and the independent Mega Database investigation

During maintainer review and subsequent independent local validation against **ChessBase '26 (`26.0.0.0`)** on **Mega Database 2026** (`11,743,083` records in native `.2cbh`) plus controlled synthetic `.2cbh` and unindexed PGN databases, two distinct classes of discrepancy emerged:

1. **Confirmed `cbvault` defects (fixed during integration):**
   - **Initial-position evaluation:** `First = 1` must evaluate the starting position before ply 1 is decoded (including games with 0 moves and games with corrupt first moves).
   - **White null-move fullmove increment:** `gigachess` 0.3.0's `Board::null_transition()` unconditionally incremented `fullmove` on every null move rather than only after Black's turn, causing a White null move (`--`) to advance the fullmove number prematurely. Fixed locally in `cbvault`'s query replay; the upstream defect was then corrected in Rust PR #46 and JS PR #2.
   - **Variation persistence scope:** persistence streaks (`Length > 1`) and move numbers must be branch-local, saved on variation entry and restored on branch exit rather than leaking across sibling branches.
   - **Mirror-orientation persistence:** `Length > 1` with mirrors must count consecutive plies matching any enabled mirror orientation without silently breaking when orientation switches or leaking across moves.
   - **Record eligibility:** native `.2cbh` contains `RecordKind::Analysis` records (`406` in Mega Database 2026) that live alongside `RecordKind::Game` records; callers need explicit control over whether games, analysis records, or both are searched.

2. **Demonstrated ChessBase '26 search inconsistencies and bugs:**
   - **Indexed vs. unindexed disagreement:** Controlled experiments in ChessBase '26 proved that the same games yield different results depending on whether the database has a position index (`.2cbh` indexed vs. unindexed PGN).
   - **Silently ignored `First` bound:** In indexed `.2cbh` searches (e.g., `Kg1`, `First=10`, `Last=10` and `First=10`, `Last=40`), ChessBase returned hundreds of thousands of games that matched *only* before move 10.
   - **Silently extended `Last` bound:** ChessBase silently extended `Last` to at least `First + 1` (e.g., `First=1, Last=1` behaved identically to `First=1, Last=2`, returning `1,313,752` games for `Pe4 pe5 Nf3` when only `15` match at move 1) and consistently included an extra White move at `Last + 1` (ply `2 * Last + 1`).
   - **Black-to-move custom setup numbering bug:** For custom starting positions with Black to move, ChessBase miscounted fullmove turns relative to White-to-move games.

Reproducing these ChessBase quirks would require deliberately implementing buggy, self-contradictory move-window logic that violates the user's own `First`/`Last` parameters and disagrees with ChessBase's own unindexed PGN search.

### Alignment with cbvault's PGN-generation philosophy

This situation directly parallels `cbvault`'s established PGN-generation principle:

- In [ADR-003](003-fast-primitives-and-stale-caches.md), `cbvault` encountered five games where an under-disambiguated SAN move agreed with ChessBase's own buggy PGN export. Rather than preserve bug-for-bug parity with ChessBase, `cbvault` fixed the SAN disambiguation to conform to standard chess rules: *"the bug agreed with the gold and still was wrong."*
- Similarly, [docs/bridge.md](../../docs/bridge.md) defines PGN validation around **strict canonical parity** after documented exceptions rather than byte-for-byte reproduction of ChessBase export quirks.

`cbvault` is an independent, modern chess database library. Its goal is useful ChessBase-style search functionality with **correct, predictable, format-independent chess semantics**, not bug-for-bug reproduction of commercial search defects.

---

## Decision

**1. One canonical, format-independent search model.**
Position search has a single canonical semantic contract shared identically across classic `.cbh`, native `.2cbh`, mapped and positioned (`CBVAULT_NO_MMAP=1`) I/O, and single-threaded or parallel execution:

- **Exact bounded move window (`First..=Last`):** Every position whose search move label `m` satisfies `first <= m <= last` is evaluated — including the starting position before the first move and the final position after either side's last move. `First` is always respected; `Last` is never silently extended to `First + 1` or `Last + 1`.
- **Two explicit, well-defined move-numbering policies (`MoveNumbering`):**
  - `MoveNumbering::Fen` *(default)*: labels the initial board with the initial FEN fullmove number and each later board with the number of the move just played. White and Black's moves share a label; the next label advances after Black, including null moves. Thus the position after 1...e5 belongs to move 1 although its FEN fullmove field is 2.
  - `MoveNumbering::Relative`: re-anchors the starting position at move `1` while preserving the starting side to move (so a Black-to-move setup starts at `1...`, and White's next move is `2.`).
- **Explicit record-kind scope (`RecordScope`):**
  - `RecordScope::Games` *(default)*: searches live `RecordKind::Game` records only (excluding deleted records, guiding texts, and `RecordKind::Analysis`).
  - `RecordScope::Analysis`: searches live `RecordKind::Analysis` records only (returns empty on classic `.cbh`, which has no analysis record kind).
  - `RecordScope::GamesAndAnalysis`: searches both live games and live analysis records.
- **Branch-local variation traversal (`include_variations`):** Disabled by default (`false`). When enabled (`true`), variations in both `.cbh` and `.2cbh` are searched with branch-local persistence streaks and move numbers restored cleanly on branch exit.
- **Persistence (`Length`) and mirrors:** `Length` counts consecutive evaluated positions matching the predicate (after applying any enabled mirror orientation: `None`, `Horizontal`, `Vertical`, or `Both`). A game matches as soon as a contiguous run of `Length` matching positions occurs within `First..=Last` along a single line (mainline or variation branch).

**2. Remove compatibility-bug modes rather than maintain dual semantics.**
Following [ADR-008](008-pre-1-0-breaking-changes.md), the intermediate `PositionWindow` enum (`ChessBaseCompatible` vs. `Strict`) was removed instead of retained as a legacy compatibility flag. There is no "bug-compatible" search mode.

**3. Dual-gate acceptance architecture.**
Position-search correctness is verified by two complementary gates:
- **Gate A (Semantic Correctness Oracle):** Independent `python-chess` replay over public synthetic fixtures and stratified real-database PGN slices must achieve **100% exact membership parity** (zero missing, zero extra).
- **Gate B (External Accountability Gate):** Comparisons against independently extracted ChessBase '26 results on real licensed databases verify exact streaming SHA-256 fingerprints of ordered missing/extra ID sets against mutually exclusive, collectively exhaustive discrepancy evidence — requiring **0 confirmed `cbvault` defects** and **0 unexplained discrepancies**.

---

## Semantic and Architectural Changes Made During Integration

1. **Removed `PositionWindow` (`ChessBaseCompatible` / `Strict`)** and enforced exact `First..=Last` evaluation everywhere.
2. **Added `MoveNumbering` (`Fen` default, `Relative`)** with CLI `--move-numbering fen|relative`.
3. **Added `RecordScope` (`Games` default, `Analysis`, `GamesAndAnalysis`)** with CLI `--records games|analysis|all`.
4. **Fixed White null-move fullmove drift** in `cbvault::query::ending::MainLine` so `--` by White does not increment `fullmove_number`.
5. **Fixed initial-position evaluation** so `First = 1` checks the starting board before decoding ply 1 (preventing spurious decode of corrupt first moves and matching 0-move games).
6. **Made variation traversal branch-local** for both persistence counters and move-number state in `.cbh` and `.2cbh`.
7. **Unified `.cbh` and `.2cbh` search behavior** and pinned cross-generation equivalence with permanent synthetic CI regression tests covering both mapped and `CBVAULT_NO_MMAP=1` positioned I/O.

---

## Alternatives Considered and Rejected

| Alternative | Why rejected |
|---|---|
| **Reproduce ChessBase's indexed `.2cbh` bugs by default** | Violates `First` and `Last` parameters, silently returns out-of-window games, disagrees with ChessBase's own unindexed PGN search, and contradicts `cbvault`'s independent correctness philosophy (ADR-003). |
| **Keep `PositionWindow::ChessBaseCompatible` alongside `Strict`** | Adds permanent API surface and branch complexity solely to emulate commercial bugs that vary by ChessBase version and index state; explicitly disallowed by ADR-008 before 1.0. |
| **Default `RecordScope` to `GamesAndAnalysis`** | Most chess database workflows expect game counts to match `RecordKind::Game`; analysis records are distinct entities in `.2cbh` (and absent in `.cbh`), so opt-in `--records all` / `RecordScope::GamesAndAnalysis` is cleaner and consistent across formats. |
| **Default `MoveNumbering` to `Relative`** | Standard FEN/PGN semantics define move numbers from the position's FEN fullmove counter. `MoveNumbering::Fen` matches `python-chess` and standard PGN tools by default, while `MoveNumbering::Relative` remains available when searching setup fragments relative to move 1. |
| **Couple `cbvault`'s release to an upstream `gigachess` patch** | The interim branch-local counter resolved the defect independently of an upstream release. The owner subsequently requested coordinated Rust and JS patch releases before integration; retain the counter for relative numbering and branch restoration. See `docs/upstream-gigachess-null-move-fullmove.md`. |

---

## Final API, Defaults, and Rationale

- `PositionQuery` defaults:
  - `first: 1`, `last: 40` — familiar ChessBase default search window, enforced strictly.
  - `length: 1` — single-position match by default; `> 1` requires consecutive half-moves.
  - `mirror_horizontal: false`, `mirror_vertical: false` — exact board orientation unless `Horizontal`, `Vertical`, or `Both` is requested.
  - `numbering: MoveNumbering::Fen` — standard FEN fullmove numbering by default.
  - `include_variations: false` — mainline-only by default for speed and clarity.
- `Query` default:
  - `record_scope: RecordScope::Games` — live games only by default; `Analysis` and `GamesAndAnalysis` opt-in.

---

## Backward-Compatibility Implications

Per [ADR-008](008-pre-1-0-breaking-changes.md), `cbvault` is pre-1.0 (`0.x`) and does not retain compatibility shims for obsolete or intermediate APIs. Removing `PositionWindow` and finalizing `MoveNumbering` and `RecordScope` before release avoids shipping a temporary compatibility enum in the first released version containing position search. All in-tree callers, CLI flags, tests, and documentation were updated in the same change.

---

## Performance Consequences

Paired benchmarks on Mega Database 2026 (`11,743,083` records, Apple M1 Max, 1/4/10 workers, mapped and positioned I/O) confirm that canonical semantics preserve the zero-allocation hot path with broadly comparable performance; several workloads improve, while some are slower (the workloads can also differ in membership):

- **Initial-position scan (`Pe2`, `Last=1`, mapped, 10 threads):** `0.274 s` internal (`0.565 s` wall) vs. `0.329 s` contributor (`1.20x` faster), and `0.474 s` positioned at `70 MB` peak RSS.
- **Rare-fragment scan (`Bh7`, mapped, 4/10 threads):** `10.575 s` / `5.677 s` vs. `10.956 s` / `6.051 s` intermediate candidate (slightly faster because strict `Last=40` avoids decoding ply 81).
- **Combined tag + position (`Bh7`, Elo >= 2700 both, mapped, 10 threads):** `0.101 s` internal (`0.128 s` wall).
- **Tag/ending-only regression check (`ending-mate-2025`, mapped, 10 threads):** `0.285 s` vs. `0.301 s` on `main` (this measured non-position workload).

See [docs/search-validation.md](../../docs/search-validation.md) for the complete 11-case validation tables, controlled reproductions, Gate A/B results, and paired benchmark details.
