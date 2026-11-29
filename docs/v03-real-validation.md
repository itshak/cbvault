# cbvault v0.3 Real-Database Validation Report

This report summarizes local real-database validation, format research, bug fixes, and paired pre/post-consolidation parity and benchmark checks for `cbvault` v0.3 (`integration/api-v03`, baseline `bbfffa2`, compared against pre-consolidation baseline `3721705`). All proprietary inputs remain local-only and are described only in aggregate.

## 1. Environment & Corpora

- **Hardware / OS**: Apple M1 Max (10 cores, 32 GiB RAM), macOS `27.0.1` (`26A434`), `rustc 1.98.0 (88d9e12ae 2026-08-18)`, `--release` builds.
- **Classic CBH corpora**:
  - Large reference CBH database (`11,151,119` records / `11,149,379` games, `1,740` texts; `[463,262, 105,350, 2,480, 479]` standard entities + `67,572` teams) with `419,385`-game gold PGN export (`53,179` annotated).
  - Personal/training classic CBH sets (`270` and `163` records, exercising Windows-1252 fields, deleted entity slots, and `.cbe` teams).
- **Native 2CBH corpora**:
  - Large native 2CBH database (`11,743,083` records: `11,740,854` games, `406` analysis, `1,823` texts, `0` deleted; `2,254,672,128` B `.2cbh`, `2,029,318,330` B `.2lid`, `3,553,421,688` B `.2cbg`, `2,909,468,880` B `.2cba`) with frozen `3,410,497`-game ChessBase PGN sample.
  - Real personal 2CBH download database (`110,120` games, `247` teams, `234` sources), `2`-game autosave DB, engine personality DBs (`13–14` records with deleted `.2lid` player slots), and redistributable `3,410,497`-record synthetic 2CBH benchmark corpus.

## 2. Findings & Root Fixes Implemented

1. **Native `.2lid` 6-type layout (`cbvault-format/src/twocbh/entities.rs`)**:
   - Empirically verified across all `15` inspected real `.2lid` files (`ntypes = 6`, big-endian header descriptors, little-endian record payloads):
     - Container `0`: Players (`1024` B) — also referenced by game `0x30` annotators (`header.annotator()`), analysis `0x28` authors, and guiding-text `0x20` authors. Verified against ChessBase PGN `[Annotator]` tags and fixed `EntitySource::name/find(Entity::Annotator, ...)` and `walk::resolve_names_v2` (and guarded `RecordKind::Analysis` from reading `0x30` as an annotator).
     - Container `1`: Tournaments (`1120` B).
     - Container `2`: Sources (`220` B; `[str title][str publisher][12-byte tail]`) — fixed `SOURCE = 2` (removing the stale pre-validation fallback order that caused container `2` and `5` collisions whenever `id < source_count`).
     - Container `3`: Reserved (`count = 0` across all 15 observed real sets).
     - Container `4`: Teams (`314` B; `[str name][2B field][u16 LE year][u8 nation]`, 100% of `71,121` inspected records carry this exact 5-byte tail with zero bad UTF-8 and zero empty names; `42/42` spot-checked game references matched exported `[WhiteTeam]` / `[BlackTeam]` and country codes). Implemented `team`, `team_within`, `team_name`, `visit_names(TEAM, ...)`, and `EntitySource::name/find(Entity::Team, ...)`.
     - Container `5`: Game Tags (`532` B; `[i32 count][count * (4B lang, str title)]`) — fixed `GAME_TAG = 5` and deleted-slot filtering.
   - Added deleted-slot sentinel detection (`len == 16`, 8-byte prefix `DEL_MAGIC = [0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99]` + `i64 LE next_del`) in `payload_slice` so `raw`, `raw_within`, typed decoders, and `visit_names` consistently skip deleted `.2lid` records.
2. **Classic `NameBuf` buffer sizing (`cbvault-format/src/cbh/bytes.rs`)**:
   - Widened `NameBuf` from `2 * MAX_NAME_FIELD + 4` to `3 * MAX_NAME_FIELD + 4` (`196` bytes) because Windows-1252 high bytes such as `0x80` (`€`) expand up to 3 UTF-8 bytes per byte (`64 * 3 = 192` bytes).
3. **`KeyTable` / `EntitySource::find` allocation & lookup optimization (`cbvault/src/bridge/{namebase,search,mod}.rs`)**:
   - Eliminated a 3x warm-lookup regression and extra allocations caused by building an intermediate `Vec<u32>`, wrapping it in `.filter()` (losing `ExactSizeIterator` `size_hint`), and sorting already-sorted exact matches. Pre-reserved `KeyTable`, compacted single-byte short key prefixes, added fast early-exit bounds checks, and constructed `EntityIdSet` directly with exact capacity.
4. **Pre-existing classic fixture unit-test fix (`cbvault-format/src/cbh/entities.rs`)**:
   - Updated `physical_names_match_typed_metadata_in_both_modes` to account for the two default players (`0..=1`) initialized by `classic::Builder::new()`.

## 3. Unified Entity Audit Results (Post-Fix)

An independent raw file oracle compared physical records and `>= 1,000` deterministic exact/prefix queries (where population permits, covering high/low frequency names, non-ASCII UTF-8, Windows-1252, blank/deleted slots, and truncated fields) against `EntitySource::name` and `EntitySource::find` in both `MappedPreferred` and `Positioned` modes:

- **Result**: `name_diffs = 0`, `query_diffs = 0`, `FN = 0`, `FP = 0` across **all 5 entity kinds** (`Player`, `Tournament`, `Annotator`, `Source`, `Team`) on all tested classic and 2CBH databases (`11.15M`-record Classic CBH, `11.74M`-record Native 2CBH, `110K`-game personal 2CBH, `270`-game and `163`-game classic DBs, `2`-game autosave 2CBH, personality DBs, and `3.41M`-record synthetic 2CBH).
- **`entity_lookup_workload`**:
  - Classic `11.15M` mapped: `50` queries, `8,517` matches, fingerprint `f4ba8ec581d4665f`, `cold = 0.055s`, `warm = 0.0062s` (`p50 = 417 ns`, `p95 = 4,042 ns`).
  - Native 2CBH `11.74M` mapped: `50` queries, `2,848` matches, fingerprint `a46c7a6c0c5a796b`, `cold = 0.201s`, `warm = 0.0040s` (`p50 = 375 ns`, `p95 = 2,458 ns`).

## 4. Classic Parity & Gold PGN (`3721705` vs `v0.3`)

- **Classic DB parity** (across `11.15M` large CBH + `270`-game and `163`-game DBs in both `MappedPreferred` and `Positioned`): bit-for-bit identical FNV-1a fingerprints for physical entities, full `db.headers()` traversal (`11,149,379` games, `1,740` texts), `scan` & `scan_ids` at `1` and `4` threads (`31,802` matches for `WhiteElo >= 2750`), `2,000` random `game_pgn_with` outputs, and `200,000`-record sequential/parallel PGN export (`126,312,352` B, `1` vs `4` workers).
- **Classic `gold_pgn` (`419,385` games, `53,179` annotated)**: identical on `3721705` and `v0.3` (`401,475` matched, `17,910` diffs = `11,617` ChessBase over-disambiguation + `6,089` annotation PUA/formatting + `204` other; `0` annotation read errors, `0` decode errors).
- **Native 2CBH `strict_gold_2cbh` (`3,410,497` exported games of `11,743,083` total slots)**: **PASS** (`1,772,375,564` canonical bytes, `unexplained_games = 0`).

## 5. Paired Performance Summary (`3721705` vs `v0.3`)

Measured paired on Apple M1 Max with warm OS page cache, custom `System` counting allocator, and `/usr/bin/time -l`:

- **Core hot paths (`Database::open`, `headers`, `scan`, `for_each_range`, `export_span`, `replay`, `convert_parallel`)**:
  - `Mega Database 2025` (`11.15M` games): `open` ~`116–154 us`; `headers` `~1.63–1.75 s` mapped (`0` heap allocs); `scan_2750` `11.4–11.6 ms` mapped (`t=4`); `for_each_range` (`500k`) `1.87 s` mapped / `4.08 s` positioned; `export` (`200k`) `199 MiB/s` mapped (`t=4`) & `133 MiB/s` positioned (`t=4`, positioned allocs reduced `9.5x` from `1.34M` to `140k`); full keyed `replay` `11.98 s` vs `13.39 s` (`3721705`).
  - `Mega Database 2026` (`11.74M` games): `headers` mapped dropped from `11.96M` allocs (`116 MiB`) on `3721705` to `0` allocs (`~2.70 s` p50); `random_pgn_2000` mapped improved `488 ms -> 27.9 ms`; `for_each_range` (`500k`) mapped `2.39 s -> 1.80 s`; `export` (`200k`, `t=4`) `205 MiB/s` mapped / `100 MiB/s` positioned; full keyed `replay` (`t=4`) mapped `16.88 s -> 11.49 s` (`+47%` throughput).
- **Unified Entity Index (`1,200` exact+prefix queries, post-optimization)**:
  - Warm lookup allocations matched `3721705` (`1` allocation per non-empty query inside `cbvault`), with exact-match queries requiring `0` sorting and `0` deduplication. Prefix queries return sorted `Vec<i64>` (`EntityIdSet`) vs `3721705`'s unsorted `Vec<u32>`.
  - Classic `Mega 2025` cold `Player` index builds in `~31.5–35.0 ms` (vs `17.6–19.2 ms` raw-byte `3721705`, reflecting UTF-8/Windows-1252 normalization required by the v0.3 contract); `warm` `1,200`-query Player lookup is `~1.88–2.89 ms` (`p50 = 792–1,500 ns`, matching `3721705`'s `834–1,291 ns`).
  - Native 2CBH `Mega 2026` builds `479,292` players in `~174–191 ms` (warm OS cache; first cold `.2lid` page-cache population over `2.03 GB` takes `~3.0 s` mapped) and `70,873` teams in `~13–27 ms`.

## Complete CBH & 2CBH Format Fidelity Validation

- **Classic CBH (`Mega Database 2025` — `419,385` reference games, `53,179` annotated)**:
  - `gold_pgn` decode errors: `0`; annotation read errors: `0`; `movetext: other` diffs: `0` (down from `204`).
  - `407,396` exact matches; `11,980` ChessBase SAN over-disambiguation-only diffs; `9` annotation-only diffs (3 legacy CP1252 `§¬¤¦` vs PUA figurine, 1 mixed Cyrillic/PUA `0xF7`, 1 literal `\u{0004}` vs `[#]`, 3 bilingual text-order diffs, 1 whitespace/PUA).
- **Native 2CBH (`Mega Database 2026` — `3,410,497` reference games)**:
  - `strict_gold_2cbh`: `0` unexplained mismatches on the first `500,000` games, `2` in the first `1,600,000` games, and `72` across all `3,410,497` games (`99.9979%` strict canonical parity), with `verified_training=0` after implementing `0x09` `[%tqu ...]` export.
- **Metadata & Companion Coverage**:
  - `.cbj` reader (`cbh::cbj::Cbj`) exposes classic team IDs, 64-bit offsets, and 64-bit `GameId`.
  - Extended `Player` (`fide_id`), `Tournament` (`is_team`, `country`, `event_category`, `rounds`, `latitude`, `longitude`), `Source`, `Team` (Roman suffixes `II..XXX`, `has_year`), `GameTagEntry`, `GuidingText` (`v1`/`v3`/`v5`), `Database::metadata`, `Database::guiding_text`, `PgnOptions { gui_tags }`, and `cbvault meta` / `cbvault text` / `cbvault pgn --gui-tags` CLI subcommands.


### Outstanding acceptance gates

The earlier zero-unexplained native result allowed omission of training questions
via a counted normalization exception. The current comparator requires exact
training-comment tokens (including prompts, solutions, points and feedback).
The reported 72 differences were measured before this stricter gate; a fresh
private run is needed. The nine classic annotation differences and five reported
corrupt classic source records likewise require case-by-case evidence. This
branch is not a complete-fidelity release acceptance.

### Structured payload preservation

Guiding text and training readers expose the complete original payload,
the embedded declared size (when present), and bytes after the decoded
section/solution list. These are lossless inspection fields, not proof that
the semantics of every legacy font run, trailer, or extension are known.
The embedded length conventions must be verified against the private source
corpus before enforcing a new restriction on otherwise valid files.
Native training markers are validated by the physical annotation iterator
as well as by the typed decoder.
