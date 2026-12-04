# Position search: independent correctness and compatibility validation

This report records the **2026-12-03 – 2026-12-04** independent local validation of `cbvault`'s read-only position search across classic `.cbh` and native `.2cbh` databases, originating from [PR #11](https://github.com/itshak/cbvault/pull/11) and integrated in [PR #12](https://github.com/itshak/cbvault/pull/12). See [ADR-009](../openspec/adr/009-canonical-chess-search-semantics.md) for the architectural decision establishing canonical, format-independent search semantics.

The commercial test databases, extracted ChessBase membership files, PGN slices, raw comparison artifacts, and private evidence manifests are **not distributed**. They are proprietary or derived from proprietary material; none is required to build, test, or use `cbvault`.

---

## Database snapshot (aggregate, non-proprietary)

Whole-database validation was performed on a local licensed **Mega Database 2026** snapshot in native `.2cbh` format, verified read-only before and after all runs (all member file sizes and timestamps unchanged):

| Metric | Value |
|---|---:|
| Total physical records | `11,743,083` |
| Live game records (`RecordKind::Game`) | `11,740,854` |
| Guiding text records (`RecordKind::Text`) | `1,823` |
| Analysis records (`RecordKind::Analysis`) | `406` |
| Deleted records | `0` |
| Chess960 starting positions | `4,481` |
| Custom setup positions (`[SetUp "1"]`) | `2,398` |
| Structural / move-decode verify failures | `0` |

---

## Independent ChessBase automation and physical-ID verification

To establish an independent external reference without relying on `cbvault`'s own decoder:

1. **Automated ChessBase '26 (`26.0.0.0`) searches:** Eleven position queries were executed in ChessBase '26 inside a local Windows 11 VM (Parallels) against a read-only mount of the exact same `.2cbh` snapshot.
2. **Direct Win32 result extraction:** Match lists were read directly from ChessBase's Games List Control (`GLC`, column `0` = `Number`) via Win32 `LVM_GETITEMTEXTW` and written as sorted 1-based physical-ID streams.
3. **Physical-ID mapping verification:** Sampled and boundary physical IDs across the database were cross-checked 1:1 against independent metadata (players, event, year, move count, setup flag, record kind) to confirm that ChessBase's `Number` column corresponds directly to `cbvault`'s 1-based physical record index.

---

## All eleven search configurations: evolution from PR #11 to canonical

All eleven queries were evaluated on the full `11,743,083`-record snapshot against the independently extracted ChessBase '26 ID sets (`M` = missing relative to ChessBase '26, `E` = extra relative to ChessBase '26):

- **Contributor (`0c6e426`):** original PR #11 implementation (default `RecordKind::Game`, implicit ChessBase-like window heuristics).
- **Intermediate maintainer (`7734f15`):** after initial-position evaluation fix and White null-move fullmove fix, prior to removing `PositionWindow::ChessBaseCompatible`.
- **Final canonical (`dd53dfd`, subsequently hardened in `2a31c08`):** canonical bounded `First..=Last` semantics evaluated with `--records all --move-numbering relative` (matching ChessBase's inclusion of `RecordKind::Analysis` and relative move numbering so every remaining discrepancy isolates move-window and turn-counting differences).

| Case | Query parameters | ChessBase '26 | Contributor `0c6e426` (M / E) | Intermediate `7734f15` (M / E) | Final Canonical (M / E) |
|---|---|---:|---:|---:|---:|
| `pe2-last1` | `Pe2`, `First=1`, `Last=1` | `11,739,846` | `11,739,416` (430 / 0) | `11,739,416` (430 / 0) | `11,739,846` **(0 / 0)** |
| `bh7-horizontal` | `Bh7`, `Mirror=H`, `1..=40` | `341,675` | `341,828` (12 / 165) | `341,829` (11 / 165) | `339,335` (2,340 / 0) |
| `bh7-vertical` | `Bh7`, `Mirror=V`, `1..=40` | `391,441` | `391,701` (14 / 274) | `391,701` (14 / 274) | `386,582` (4,859 / 0) |
| `bc4-or-nf5` | `Look for Bc4; Or Nf5`, `1..=40` | `46,827` | `46,839` (1 / 13) | `46,839` (1 / 13) | `46,621` (206 / 0) |
| `opening-last1` | `Pe4 pe5 Nf3`, `First=1`, `Last=1` | `1,313,752` | `1,313,730` (39 / 17) | `1,313,730` (39 / 17) | `15` (1,313,737 / 0) |
| `opening-last2` | `Pe4 pe5 Nf3`, `First=1`, `Last=2` | `1,313,752` | `1,313,730` (39 / 17) | `1,313,730` (39 / 17) | `1,256,172` (57,580 / 0) |
| `kg1-last5` | `Kg1`, `First=1`, `Last=5` | `2,107,172` | `2,107,363` (431 / 622) | `2,107,363` (431 / 622) | `1,187,675` (919,497 / 0) |
| `kg1-last10` | `Kg1`, `First=1`, `Last=10` | `7,250,988` | `7,251,898` (579 / 1,489) | `7,251,899` (578 / 1,489) | `6,594,293` (656,695 / 0) |
| `black-kg8-last10` | `kg8`, `First=1`, `Last=10` | `6,650,149` | `6,649,571` (578 / 0) | `6,649,572` (577 / 0) | `6,650,148` (1 / 0) |
| `kg1-first10-last10` | `Kg1`, `First=10`, `Last=10` | `7,733,560` | `7,733,942` (601 / 983) | `7,733,947` (596 / 983) | `6,413,481` (1,320,079 / 0) |
| `kg1-first10-last40` | `Kg1`, `First=10`, `Last=40` | `9,167,611` | `9,167,326` (321 / 36) | `9,167,329` (318 / 36) | `9,019,659` (147,952 / 0) |
| **Total** | **11 cases** | — | **3,045 M / 3,616 E** | **3,034 M / 3,616 E** | **4,422,946 M / 0 E** |

Key observation: canonical `cbvault` has **0 extra memberships** across all 11 cases relative to the extracted ChessBase sets (not a universal false-positive proof) and **0 missing memberships** on `pe2-last1` once `RecordScope::GamesAndAnalysis` (`--records all`) is selected. The `4,422,946` missing memberships are accounted for by the documented window and turn-count discrepancy categories; the independent witness replay covers 55 stratified records, not all disputed records.

---

## Discrepancy classification and proof methodology

We explicitly separate **independently demonstrated ChessBase defects** from **full-database disjoint set partitioning**:

1. **Independently demonstrated ChessBase '26 defects:**
   - **Controlled search reproductions:** Controlled synthetic PGN probes and native Mega comparisons established the following ChessBase '26 behavior in the tested configurations (the index and source format are not independently isolated):
     - evaluates an extra White move at `Last + 1` (ply `2 * Last + 1`),
     - silently extends `Last = First` to `Last = First + 1` (so `First=1, Last=1` returns move-2 matches like `1.e4 e5 2.Nf3`),
     - ignores `First` in indexed `.2cbh` queries while respecting `First` on unindexed PGNs of the exact same games, and
     - miscounts turns on Black-to-move custom setup positions.
   - **Independent `python-chess` witness verification:** Across all 10 non-zero discrepancy cases, **55 stratified disputed records** (covering every discrepancy category) were exported to PGN and independently replayed with `python-chess`. All **55 / 55** witnesses confirmed `0` matches inside canonical `First..=Last`, matching exclusively in the documented ChessBase-defect move range.
2. **Full-database mutually exclusive, collectively exhaustive partitioning:**
   - Across all `11,743,083` records, the exact ordered missing ID stream of every case partitions cleanly with zero overlap (`disjoint_verified: true`) and zero remainder (`unexplained: 0`, `cbvault_defects: 0`):

| Discrepancy category | Total records across 11 cases | Cases affected | Explanation |
|---|---:|---|---|
| ChessBase evaluates extra White move at `Last + 1` (ply `2 * Last + 1`) | `2,181,368` | `bh7-horizontal` (`2,340`), `bh7-vertical` (`4,859`), `bc4-or-nf5` (`206`), `opening-last1` (`57,580`), `opening-last2` (`57,580`), `kg1-last5` (`919,497`), `kg1-last10` (`656,695`), `kg1-first10-last10` (`481,083`), `kg1-first10-last40` (`1,528`) | ChessBase includes White's move `Last + 1` beyond the requested `Last` bound. |
| ChessBase silently extends `Last = First` to `First + 1` | `1,914,341` | `opening-last1` (`1,256,157`), `kg1-first10-last10` (`658,184`) | ChessBase clamps `Last` upward to at least `First + 1`. |
| ChessBase ignores `First` bound in indexed `.2cbh` search | `327,236` | `kg1-first10-last10` (`180,812`), `kg1-first10-last40` (`146,424`) | Games matching only at moves `1..First-1` are returned in indexed `.2cbh` searches (contradicting ChessBase's own unindexed PGN search). |
| ChessBase Black-to-move custom setup turn bug | `1` | `black-kg8-last10` (`1`) | Custom setup starting with Black to move where ChessBase miscounts the initial turn offset. |
| **Confirmed `cbvault` defects** | **`0`** | None | All confirmed `cbvault` bugs were fixed prior to final acceptance. |
| **Unexplained discrepancies** | **`0`** | None | 100% of exact ordered missing/extra IDs accounted for and SHA-256 bound. |

---

## Confirmed `cbvault` defects discovered and fixed

Every confirmed `cbvault` defect uncovered during review and Mega Database investigation was fixed and converted into a permanent public CI regression test:

1. **Initial-position evaluation (`First = 1`):** Starting positions (including 0-move games and games with corrupt first moves) are evaluated before ply 1 is decoded.
2. **White null-move fullmove drift:** `gigachess` 0.3.0's `Board::null_transition()` incremented `fullmove` on both White and Black null moves, causing White `--` to advance the fullmove number prematurely. Fixed in `cbvault::query::ending::MainLine`; tracked as an independent upstream issue in [docs/upstream-gigachess-null-move-fullmove.md](upstream-gigachess-null-move-fullmove.md).
3. **Variation persistence and move-number restoration:** `include_variations` now keeps `Length` persistence streaks and move numbers strictly branch-local across nested and sibling variations in both `.cbh` and `.2cbh`.
4. **Mirror-orientation persistence:** `Length > 1` with horizontal, vertical, or both mirrors counts consecutive matching plies cleanly across mirror-orientation switches.
5. **Explicit `RecordScope` and `MoveNumbering`:** Exposed `RecordScope::{Games, Analysis, GamesAndAnalysis}` and `MoveNumbering::{Fen, Relative}` so `.2cbh` analysis records and custom-FEN numbering are explicit and consistent across formats.

---

## Controlled synthetic tests and permanent CI regression suite

1. **Controlled ChessBase '26 reproductions (17 queries):** Verified en passant, promotion, jokers, exclude-only, `Length=2`/`Length=3`, mirror switching, variations, initial position, and move-window edge cases directly in ChessBase '26, isolating indexed-vs-unindexed discrepancies.
2. **Permanent public CI suite (`crates/cbvault/tests/query_position.rs`):** 20 integration tests run automatically in GitHub CI under both mapped I/O and `CBVAULT_NO_MMAP=1` positioned I/O, requiring zero proprietary fixtures:
   - Cross-generation `.cbh` and `.2cbh` equivalence (identical ordered memberships).
   - Custom FEN and Black-to-move numbering (`Fen` and `Relative`) in both formats.
   - `RecordScope` (`Games`, `Analysis`, `GamesAndAnalysis`) and missing-metadata (`Elo = 0`) filtering in both formats.
   - Exact `First..=Last` boundaries (`First` respected, `Last` never extended, final position after either side's move).
   - Mixed mirror-orientation persistence (`Length = 2`) in both formats.
   - Nested and sibling variation persistence in both formats.
   - Combinations of White and Black null moves, custom FENs, and move-window boundaries.
   - Corrupt-move short-circuiting, Chess960 starts, and cancellation.

---

## Regression traceability

Permanent tests in `crates/cbvault/tests/query_position.rs`:

| Finding | Regression |
|---|---|
| Initial position and corrupt first move | `start_position_match_does_not_decode_corrupt_first_move` |
| White null-move counter drift | `white_null_move_does_not_advance_fullmove_number` |
| FEN / relative numbering, bounds and mirror switching | `custom_fen_null_moves_boundaries_and_mirror_switch_agree_across_generations` |
| Nested / sibling variation state | `nested_and_sibling_variation_persistence_in_both_generations` |
| Live games and analysis eligibility | `record_scope_controls_game_and_analysis_eligibility` |
| Classic record scope and missing metadata | `classic_record_scope_and_missing_metadata` |
| Special moves | `special_moves_update_the_fragment_in_both_generations` |
| Strict bounds and visit/page paths | `strict_window_and_execution_paths_agree` |
| Corrupt move beyond Last | `the_search_stops_at_last_before_a_corrupt_move` |
| Chess960 | `chess960_start_is_not_the_standard_board` |
| Cancellation | `cancelled_position_search_reports_incomplete` |
| Bitboard matcher | `bitboards_equal_an_exhaustive_square_by_square_reference` |

## Dual-gate acceptance results

### Gate A — Independent `python-chess` Semantic Oracle

1. **Public synthetic oracle (`scripts/test-position-public.py`):** 100% exact membership parity in GitHub CI.
2. **Strengthened stratified real-database corpus (local-only):** **1,213 real records** sampled across the full `11,743,083`-record Mega Database 2026:
   - Early slice (`1..400`): `398` records
   - Mid slice (`5,000,001..5,000,400`): `400` records
   - Late slice (`11,742,684..11,743,083`): `400` records
   - Targeted edge strata: `7` `RecordKind::Analysis`, `3` high-fullmove custom FENs, `1` Black-to-move custom FEN, `1` White null-move game, `3` move-window boundary games.
   - **PGN provenance:** exported via `cbvault` canonical PGN conversion and independently replayed with `python-chess`.
   - **Result:** **11 / 11 queries × 2 I/O modes (mapped + positioned) = 22 / 22 PASS** (`0` missing, `0` extra).

### Gate B — Exact Discrepancy Identity Accountability Gate

`scripts/query-private-acceptance.py --gate accountability` streams SHA-256 hashes of the exact ordered missing and extra physical-ID streams and validates them against mutually exclusive, collectively exhaustive evidence categories (`disjoint_verified == true`, `cbvault_defects == 0`, `unexplained == 0`).

- **Negative-control unit tests (`scripts/test-query-private-acceptance.py`, 9 / 9 PASS in GitHub CI):** Explicitly verify that swapping a single missing or extra physical ID while preserving the total count is **rejected** by Gate B, as is any non-exhaustive category partition.
- **Full 66-check Mega Database 2026 matrix (local-only):** All **11 cases × 2 I/O modes (`mapped`, `positioned`) × 3 worker counts (`1`, `4`, `10`) = 66 / 66 PASS**, confirming bit-identical ordered memberships across all execution configurations and exact SHA-256 identity of every accounted discrepancy.

---

## Paired performance benchmarks

Measured on Apple M1 Max (32 GB RAM, local SSD) over Mega Database 2026 (`11,743,083` records), paired in process per [ADR-002](../openspec/adr/002-measurement-and-byte-level-gates.md):

| Workload | I/O mode | Threads | Canonical internal median | Canonical wall median | Peak RSS | Contributor `0c6e426` / `main` |
|---|---|---:|---:|---:|---:|---:|
| `pe2-initial` (`Pe2`, `Last=1`) | mapped | 1 | `1.599 s` | `1.896 s` | `5,377 MB` | `1.878 s` (contrib) |
| `pe2-initial` (`Pe2`, `Last=1`) | mapped | 4 | `0.455 s` | `0.749 s` | `5,379 MB` | `0.577 s` (contrib) |
| `pe2-initial` (`Pe2`, `Last=1`) | mapped | 10 | `0.274 s` | `0.565 s` | `5,383 MB` | `0.329 s` (contrib) |
| `pe2-initial` (`Pe2`, `Last=1`) | positioned | 4 | `0.474 s` | `0.737 s` | `70 MB` | `0.559 s` (contrib) |
| `pe2-analysis-all` (`--records all`) | mapped | 10 | `0.316 s` | `0.607 s` | `5,383 MB` | — |
| `bh7-rare` (`Bh7`, `1..=40`) | mapped | 4 | `10.575 s` | `10.622 s` | `5,331 MB` | `10.146 s` (contrib) |
| `bh7-rare` (`Bh7`, `1..=40`) | mapped | 10 | `5.677 s` | `5.731 s` | `5,332 MB` | `5.207 s` (contrib) |
| `bh7-rare` (`Bh7`, `1..=40`) | positioned | 4 | `9.940 s` | `9.955 s` | `24 MB` | `10.332 s` (contrib) |
| `bh7-mirror-hv` (`Mirror=Both`) | mapped | 10 | `6.725 s` | `6.783 s` | `5,336 MB` | `6.639 s` (prev cand) |
| `kg1-10-10-fen` (`First=10, Last=10`) | mapped | 10 | `1.765 s` | `1.944 s` | `5,363 MB` | — |
| `kg1-10-10-relative` | mapped | 10 | `1.629 s` | `1.818 s` | `5,363 MB` | — |
| `bc4-variations-15` (`--include-variations`) | mapped | 10 | `4.983 s` | `5.075 s` | `5,343 MB` | — |
| `persist-exclude` (`Length=2`, `Exclude`) | mapped | 10 | `1.617 s` | `1.852 s` | `5,341 MB` | `1.901 s` (prev cand) |
| `bh7-elo2700-both` (tag + position) | mapped | 10 | `0.101 s` | `0.128 s` | `2,242 MB` | `0.104 s` (contrib) |
| `ending-mate-2025` (tag/ending only) | mapped | 10 | `0.285 s` | `0.309 s` | `2,271 MB` | `0.301 s` (`main`) |
| `ending-plus-pos-2025` | mapped | 10 | `0.295 s` | `0.318 s` | `2,271 MB` | `0.260 s` (prev cand) |

Note on RSS: mapped mode maps the `.2cbg`/`.2cbh` file pages into virtual memory (`~5.3 GB` RSS); positioned mode (`CBVAULT_NO_MMAP=1`) achieves comparable throughput at `24–70 MB` peak RSS.

---

## Repeatable verification commands

Public CI checks (no proprietary data required):

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
CBVAULT_NO_MMAP=1 cargo test -p cbvault --all-features --test query_position
python3 scripts/test-position-audit.py
python3 scripts/test-query-private-acceptance.py
openspec validate search-position --strict
```

Local-only private Gate A / Gate B checks (owner-provided database and manifest):

```sh
CBVAULT_TEST_DB_2CBH="/path/to/Database.2cbh" \
  python3 scripts/query-private-acceptance.py \
    --gate accountability --position-only \
    --manifest /path/to/gate-b-manifest.json \
    --cli target/release/cbvault \
    --report /path/to/gate-b-report.json
```

## Revalidation with GigaChess 0.3.1

The upstream White null-move counter correction was published in Rust GigaChess
0.3.1 and adopted in CBVault commit `beff433`. The search counter remains
branch-local so FEN-relative and record-relative numbering do not depend on a
particular replay entry point.

Fresh validation of this dependency upgrade:

- All 20 synthetic position-search integration tests passed in mapped and
  positioned I/O on aiserver (40 executions). All 15 Python acceptance-tool
  unit tests and strict OpenSpec validation passed.
- Functional GitHub CI passed all six jobs on `beff433`:
  [run 47240221280](https://github.com/itshak/cbvault/actions/runs/47240221280).
- Licensed Mega 2026 Gate A: 22/22 checks over 1,213 stratified records.
  Gate B: 66/66 exact discrepancy-accountability checks, with the same
  independently collected reference lists and no unaccounted memberships.
- Full database verification: 11,743,083 records, 933,185,514 total plies,
  including 3,084 null moves; zero failures.

Three alternating timed repetitions per executable on the same licensed
snapshot, four workers, positioned I/O. Exact ordered result memberships
agreed in every comparison:

| Query | GigaChess 0.3.0 median | GigaChess 0.3.1 median |
|---|---:|---:|
| Pe2, Last=1 | 0.490084 s | 0.466586 s |
| Bh7, default window | 9.777245 s | 9.765316 s |
| Kg1, First=10, Last=10, relative | 2.550084 s | 2.561676 s |

These are internal search times, not wall-clock times; the three workloads
show no meaningful measured regression. This is an upstream dependency
comparison, not a new exhaustive benchmark of every supported search option.

The supplemental server-side public-corpus audit reached verified fixture
fingerprints after the targeted Rust tests but exceeded its 300-second
execution budget; it is not recorded as a pass. Hosted native-corpus checks subsequently passed on `671014d`:
[native smoke and extreme](https://github.com/itshak/cbvault/actions/runs/47241618143)
(96/96 position benchmark configurations, 46/46 independent fragment checks
and 24/24 full 25,000-game exact-key configurations);
[functional CI](https://github.com/itshak/cbvault/actions/runs/47241618350)
passed all six jobs. PR #12 merged into main at `eb3e8a3` with the
contributor commits preserved. No private source data or
membership fingerprints are published.
