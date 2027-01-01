## [Unreleased]

### Added
- **Attacks page search** (original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab), [#32](https://github.com/forceply/cbvault/pull/32)): `cbvault search --attacked bN --attacked-by RB --defended-by P` finds games with a position in which a man is attacked and defended by the men given, with a square, *Additional* men (`*`), *No other attackers or defenders* (`--attack-exact`) and variations; `search --help attacks` lists the options. Batteries and pinned men count, as measured in ChessBase; [docs/search.md](docs/search.md#the-attacks-page) states the rules and the measured distance. In the library: `NativeQuerySession::search_attacks`, alone or together with a manoeuvre, with `Attacks`, `AttackForce` and `aimed_at`. `search --help` and existing searches are unchanged.

## [0.10.1]

### Fixed
- Correct the distribution-level attribution of the MIT-era [oschess-cb-bridge](https://github.com/asavis/oschess-cb-bridge) contributors ([#30](https://github.com/forceply/cbvault/issues/30)). The surviving known ported source files also retain the exact original copyright header. Every published Rust crate now includes the original complete MIT permission notice, the complete credited cbh2pgn (Dominik Klein) MIT notice and third-party notices alongside CBVault's own MIT license. The npm/WASM package already carried the upstream permission notice in the generated distribution; the patch also includes it at the package root and checks all copies.
- Require exact notice contents during non-publishing package rehearsal and release archive verification. Downstream distributors of binaries or derived packages must retain the applicable copyright and permission notices.
- No API, database behavior, algorithms or upstream dependency changes. The MIT-era provenance boundary is unchanged; no later AGPL source is incorporated.

## [0.10.0]

### Added
- **Manoeuvres page search**: `cbvault search --manoeuvre "wB??h7xP+; bKg8h7xB; wN??g5"` finds games by a sequence of moves in the notation of ChessBase's own list, with a move window, a length in plies, any order, mirror, a trailing negated step and variations; `search --help manoeuvres` lists the options. In the library, `NativeQuerySession::search_manoeuvre` with `Manoeuvre`, `ManoeuvreStep` and `parse_manoeuvre`. Boxes that need an engine, and combinations whose meaning is not established, are refused as unsupported. `search --help` and existing searches are unchanged.
- **Tactics boxes of the Manoeuvres page**: a step may ask for a sacrifice (`!`), for *Loses material* (`soh`) or for one of fifteen themes, such as `pin`, `frk` (double attack) or `skw` (skewer): `--manoeuvre "aN????+frk"`. ChessBase does not publish its rules, so these are CBVault's own documented definitions and find other games than ChessBase; [docs/search.md](docs/search.md#the-tactics-boxes) states them and the measured distance. In the library: `Themes`, `move_themes`, `ManoeuvreStep::themes` and `ManoeuvreStep::sacrifice`.


- **Portable Node.js/browser bindings:** the same native Rust CBH/2CBH decoders compiled to WASM, bounded source reads into a dedicated worker, typed read/query APIs, opening statistics, import batches with explicit rejected/deleted/non-game counts, and pull-based annotated PGN streaming. No native CTG/archive API is exposed in this portable scope.
- **Explicit Windows-1253 fallback** for classic Greek legacy text (UTF-8-first and Windows-1252 defaults unchanged), shared end to end by native and portable consumers.
- Borrowed checked PGN view for efficient batch consumers; existing owned API unchanged.

### Changed
- Exact registry-only PgnVault Core 0.4.1 / GigaChess 0.6.1 foundation; preserve historical valid ChessBase PGN bytes and explicitly reject unrepresentable legacy tag values with no duplicate parser or chess engine.
- Bound manoeuvre intermediate storage and preserve exact ordered IDs, cancellation and truthful full-count/replay diagnostics (PR #28, Tulio Vianna).
- Cap WASM linear memory at 256 MiB, bounded file-provider reads and query/export response sizes, and isolate invalid/stale source or engine traps to the affected worker session.

### Qualification
- Development native and portable full 100K/1M output parity on Linux x86-64 and ARM64; [measured evidence and tradeoffs](docs/qualification/portable-development-20261229/README.md). Native Rust remains materially faster than WASM. Final dependency-pinned and package qualification is reported in the release evidence.

## [0.9.1]

### Fixed
- Preserve terminal Windows-1252 characters in classic CBH names and related entities across metadata, lookup, and PGN export ([#27](https://github.com/itshak/cbvault/issues/27)). Existing UTF-8 handling and public API remain unchanged.
- Recover ChessBase Lichess-download 2CBH games containing the game-level 0x0028 annotation ([#26](https://github.com/itshak/cbvault/issues/26)). The four-byte opaque payload is retained, subsequent annotations remain readable, and malformed or unknown items still fail closed. Two independently downloaded databases went from 30/119 to 119/119 exported games; an unaffected 71-game control remained byte-identical. The observed values correspond to 60- and 180-second time controls; ChessBase 18 clipboard PGN omits these GUI-only items, so no new output tag is invented.
- Combined patch qualification: 12 paired rich-100K export cells (360 observations, x86-64 and ARM64) retained identical output SHA-256 and zero failures versus 0.9.0. Maximum paired wall-time increase 0.33%, maximum p95 increase 4.24%, maximum median peak RSS increase 0.14%. These are bounded regression checks, not a faster-reader claim.

## [0.9.0]

### Added
- **Mega Database 2027 (2CBH revision 6)** (original support contributed by José Antonio Aguilar in PR #25, with maintainer qualification and follow-up fixes):
  - `.2cbh` files stating 208-byte records open transparently; the first 192 bytes of each record are read as the revision-5 layout while any other record size is still refused. `twocbh::Headers::mapped_records` borrows packed 192-byte records from the mapping and returns `None` for revision 6, and every batch header reader goes through it.
  - Additive `Quotation::chessbase_text_with_source_into` and `Quotation::parse_v2_chessbase_text_into` helpers format 2CBH quoted games' source title and `[annotator]` in PGN without changing the `Quotation` struct layout, while preserving `Quotation::parse_v2`'s partial-header contract.
  - `.2cba` type `0x000a` (observed carrying WDL JSON in Mega Database 2027) is walked as opaque known framing (`i32 LE` byte length, payload bytes, 4-byte trailer) and omitted in PGN; it is not exposed as a decoded evaluation API.

### Fixed
- 2CBH quoted games (`0x13`) with a source title, publisher or annotator (Mega Database 2027): the annotation walk and `Quotation::parse_v2` / `parse_v2_with_moves` read the three strings by length and the ratings, result and rounds after them; PGN export appends the non-empty source title and `[annotator]` (`[Last,F]` when comma-separated) and omits structurally valid unnamed `[1, 2]` payloads (rejecting truncated or malformed unnamed payloads). This also resolves 1 pre-existing unnamed-`[1, 2]` failure in Mega Database 2026 while keeping all other 11,741,259 Mega 2026 games and classic CBH output SHA-256 byte-identical.
- **Qualification summary:** Full Mega Database 2027 `verify` (12,605,522 records, 12,603,309 games) and full-stream PGN export (8,843,136,403 bytes, matching SHA-256 across mapped and `--no-mmap`) completed with 0 failures. A 24-game targeted comparison against ChessBase 18 clipboard PGN showed zero unexplained semantic differences (excluding clipboard-omitted GUI tags/shapes/medals/training/evp, `[%emt]` formatting, ChessBase pinned-piece SAN disambiguation, and `Z0` vs `--` null move). Paired synthetic benchmarks against v0.8.0 showed identical output SHA-256 and no material regression (controlled 15-pair repeat of `rich cbh T=4 mmap`: median −0.28%, p95 +0.99%).

## [0.8.0]

### Changed
- Use the published PgnVault Core 0.2.0 for direct native PGN emission and token-aware PGN boundary splitting. CBVault continues to decode its own binary formats and remains a standalone read-only database library.
- Preserve the default ChessBase-style PGN bytes and worker ordering; the qualification compares the actual file output against published CBVault 0.7.0.

### Performance
- Registry-pinned seven-pair qualification measured 24.09% lower primary 1M export wall time on Linux x86-64 (1.32×) and 28.70% on ARM64 (1.40×); richly annotated 100K workloads improved by 31.05–47.76% (up to 1.91×). All 392 observations across 28 cells retained identical output bytes and zero failures; maximum peak RSS increase 2.20%, no wall or p95 regression. See [the qualification report](docs/performance-native-emission-0.8.md).

## [0.7.0] — 2026-12-16 — ChessDB 0.5.0, GigaChess 0.6.0 and Annotations search

### Breaking
- Upgrade public foundation dependencies to published `chessdb 0.5.0`, `chessdb-exec 0.5.0`, `chessdb-conformance 0.5.0`, and `gigachess 0.6.0` (ADR-008 minor bump; single nominal `Board` and `chessdb` type identity).

### Added
- **Annotations page search (`cbvault search`)**: Map ChessBase's Annotations search page (text comments, symbols/NAGs, variations, coloured squares/arrows, training, multimedia, medals, and negation/composition) onto canonical shared `chessdb` predicates and shared `chessdb` annotation notation/conformance helpers (originating from Tulio Vianna's PR #22, with typed invalid-argument validation, active-record eligibility, and legacy CLI error preservation).

## [0.6.0] — 2026-12-14 — unified native database contracts

- Adopt the ChessDB 0.4.0 contracts and GigaChess 0.5.1 with native execution.
- Prepared opening explorer and specialized ordered Date/Score pagination, including classic Score recovery.
- Frozen contributor public API baseline and compatibility checks.
- Cancellable borrowed variation traversal and corrected modern annotation attachment coordinates.
- Resolved native annotation payload visitation retains language, symbol slots, provenance and unresolved attachment identity.

# Changelog

## [0.5.0] — 2026-12-07 — coordinated ChessDB foundation

- Published with the ChessDB 0.2 and GigaChess 0.4 foundation.
- Native shared Material, metadata, position and annotation queries with explicit source inventory.
- Preserve explicit Chess960 starting variant through native conversion.
- Remove prototype and legacy dialog query APIs without compatibility aliases; execute CLI searches through the canonical typed session. Required corruption and cancellation return errors rather than successful partial results.
- Reuse scoped annotation replay and native attachment paths, retain underlying errors, and distinguish analysis title/author from game metadata.
- Require a manually approved exact release revision, protected publishing environment, and qualified registry dependencies.


All notable changes to **cbvault** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The project is pre-1.0.

## [Unreleased]

### Added

- **"Annotations" search page in the CLI.** `cbvault search` gains `--annotation-text` (Text1/Text2, either), `--whole-word`, `--symbols` (one commentary symbol or `$N`) and `--annotations` (`colours`, `training`, `multimedia`, `pawn-structure`, `piece-path`, `critical`, `any-text`, `any-symbols`), compiled to the existing shared `RecordAtom::Annotation` predicates with no library API change. Critical position by phase, Variations, Position, 960, Deleted and a blank text are refused as unsupported. The options are documented in `cbvault search --help annotations`; `search --help` is unchanged. Semantics and ChessBase measurements are in [search.md](docs/search.md#the-annotations-page).

- **"Material" search.** `BoardAtom::Material` uses the shared canonical `MaterialCondition`: per-side minimum and maximum of queens, rooks, bishops, knights, pawns, minor pieces and the total (king and pieces), the pawn boxes Doubled, Passed, Connected, Isolated and Backward and their negations, Ignore colours, Difference, Total, opposite / even and good / bad bishops, symmetric pawns, one or both wings, and `Length` / `Last`. It is tested on the main line in the same replay pass as the "Position" page, through specialized native replay, and stops a game as soon as a minimum can no longer be reached. "Tablebases", "Blocked" and "Not blocked" are refused as unsupported. `cbvault search` gains `--white-material`, `--black-material`, `--white-pawns`, `--black-pawns`, `--material-flags`, `--material-length`, `--material-last` and `--material-from-fen`; `parse_material_side` and `parse_pawn_flags` read the same text. Independent predecessor evidence is in [Material qualification](docs/material-search-final-qualification.md); the Material functionality shipped in 0.5.0.

## [0.4.0] - 2026-12-04

### Breaking

- Exhaustive `GameDataQuery` struct literals must include the new `position` and `record_scope` fields (or use `..Default::default()`). See [the search guide](docs/search.md). Existing header-only defaults are preserved.

### Added

- **Canonical "Position" search.** `GameDataQuery::position` takes a `PositionQuery`: "Look for", "Or" and "Exclude" boards of men (a piece, or a colour-specific joker), horizontal and vertical mirrors, bounded inclusive `First..=Last` move windows, consecutive-position `Length`, `MoveNumbering` (`Fen` or `Relative`), and optional branch-local `include_variations`. `GameDataQuery::record_scope` (`RecordScope::Games`, `Analysis`, or `GamesAndAnalysis`) controls playable record eligibility. The fragment compiles to bitboards and is evaluated in the same single replay pass as mate, stalemate and check, stopping early once settled. "Sacrifice" is refused as unsupported. `cbvault search` gains `--look-for`, `--or`, `--exclude`, `--mirror`, `--first-move`, `--length`, `--last-move`, `--move-numbering`, `--include-variations`, and `--records`; `parse_fragment` reads the same board text (`Kg1 Rf1 Pf2g2h2 bh7`). Also fixes White null-move move-number tracking in position replay and updates GigaChess to 0.3.1, which corrects the upstream fullmove counter.

### Validation and contributors

- Position search originates from [Tulio Vianna's PR #11](https://github.com/itshak/cbvault/pull/11), integrated with maintainer improvements in PR #12.
- Canonical semantics and independent validation are documented in [ADR-009](openspec/adr/009-canonical-chess-search-semantics.md) and [search validation](docs/search-validation.md). Both native formats have public synthetic regression coverage; the private Mega acceptance uses independently collected ChessBase references and exact discrepancy fingerprints.

## [0.3.0] - 2026-11-30

### Breaking

- ADR-008: replace obsolete APIs without compatibility shims; next breaking
  release is 0.3.0.
- Replace public `SearchName` variants with opaque `EntityName`. Use
  `last_text`, `first_text`, `push_text`, and raw field accessors.
  `HeaderRef` now uses the same type; `Match::player` is removed.
- `GameHeaderRef` hides storage variants; use its accessors or `From`
  conversions from wire header types. Remove `Database::headers_file`,
  `entities`, `try_classic_headers`, `try_classic_entities`,
  `twocbh_headers` and `twocbh_entities`; use `header_source` and
  `entity_source` with optional format-specific access or unified name resolution.
- `Book` is now the adaptive facade (formerly `AdaptiveBook`), and the
  previous scan-only reader is `ScanBook`. `Probe` replaces `NativeProbe`.
  Default lookups validate routing before the first answer; use
  `BookOptions` to select explicit latency/validation policy.

- Replace narrow and overlapping player selectors with `PlayerSide`,
  `Filter::players` and `EntityIdSet` (64-bit entity IDs, distinct from
  game record IDs); tournament, annotator and source predicates accept sets.

- Remove classic-only reverse lookup methods and obsolete Found/Via types.
  `EntitySource::find(Entity, query, NameMatch)` returns all matching
  full-width IDs across both generations and I/O modes.

### Added and fixed

- Upgrade the sole chess engine to GigaChess 0.3.0 (Board96 v1). Its compact 96-byte
  aligned Board replaces the old 144-byte layout in replay, variation
  stacks, PGN, search and CTG. No native Board memory images are stored;
  existing valid moves2 words and Polyglot keys need no migration.

- Adaptive default verifier task sizing for small parallel workloads;
  explicit batch sizes remain exact.
- Bounded native read-ahead in keyed conversion, preserving ordered
  delivery and cancellation.
- Remove redundant classic batch offset allocations and mapped span scans.

- Bounded native move and annotation read-ahead for sequential search and
  export: scale positioned search 1.16x, PGN export 1.07–1.08x.

- Bounded 64 KiB sequential native verifier read-ahead (1.188x positioned
  four-worker throughput on the public scale corpus).
- Cache order-preserving eight-byte key prefixes during large Unicode
  entity-index builds; keep the compact final table.

- Real native 2CBH validation establishes the six entity containers:
  players (including annotators/authors), tournaments, sources, reserved,
  teams and game tags. Correct native metadata resolution and skip deleted
  entity payloads. Expose native team lookup and correct CLI info counts.
- Fix classic Windows-1252 name-buffer expansion and reduce reverse-index
  construction and warm lookup allocations.
- Reuse native frame buffers and batch verification headers. Public scale
  verification improves 1.086x positioned at one and four workers with
  identical replay counters and PGN hashes (run 46205889178).

- Bounded named metadata pages over reusable exact-count queries; no
  full-result materialization is required for browsing.
- Share positioned native name storage within a bounded chunk or page,
  preserving mapped zero-copy fields.

- Consolidate classic namebase parsing in the format crate; reuse its
  open files for bridge search and individual PGN export. Read fixed
  metadata prefixes without full-record allocations in positioned mode.

- Shared lazy sorted Unicode name index, including classic Windows-1252
  decoding, bounded native entity windows and lock-free warm queries.

- Parallel PGN export and verification retain the earliest bounded
  diagnostics in record order regardless of worker scheduling, including
  a corrected classic writer high-water statistic and zero-worker handling.

- Native-only CTG verification with strict CTB and exact route validation.
- Positioned classic name resolution, enumeration and named scans.
- Unified bounded header windows and resolved names for both CBH generations.
  Exact game counts scan only headers and propagate read errors.
- Full-depth CTG V4: 228 fixed codes, pawnless symmetries and overflow discovery.
- Per-database read modes, bounded ID pagination and index-free book streaming.

See [v0.3 migration](docs/api-v03-migration.md) for examples and test status.


### Added

- **`cbvault::query`: the "Game data" page of ChessBase's search dialog**, every field combined, over classic and 2CBH databases: White and Black (last name and forename, from their start or anywhere), ignore colours, wins only, tournament (title or place), annotator, date ranges to the day, ECO ranges with sub-codes, move count, Elo in the modes one, both and average with a rating difference, results 1-0, 0-1, ½ and 0-0, mate, stalemate and check on the final position, guiding texts, any text with "not", and the time control (2CBH). Names resolve to id sets once and the header scan compares integers; only mate, stalemate and check replay games, and only the ones the scan kept. Texts compare without case and accents. The module builds on the bridge's public API only; a bridge `Filter` can be one more criterion. See `docs/search.md`.
- **`cbvault search`**, the same query from the command line, printing the matches, JSON, or their PGN.

### Search integration and validation

- Credit [Tulio Vianna's PR #9](https://github.com/itshak/cbvault/pull/9) for Game Data search.
- Reusable compiled queries and bounded page plans, explicit cancellation and replay failure accounting, Unicode canonical normalization, and specialized all/Elo/tournament/no-match predicates.
- Reuse selected headers and bounded native positioned read-ahead for final-position queries, while preserving the mapped fast path.
- All nine cross-platform integration CI jobs passed on the released Rust source. Real-database and independent gold PGN validation passed on the preceding consolidated revision. See [release validation and limitations](docs/v03-release-validation.md); the maintainer directed release without the outstanding full independent ChessBase query manifest or a repeat of the entire private matrix on the last no-match optimization.

## [0.2.0] - 2026-11-17

### Added

- **Read-only ChessBase opening books (`.ctg`)**, originally contributed by [Tulio Vianna](https://github.com/tuliovianna-lab) in [PR #8](https://github.com/itshak/cbvault/pull/8), with subsequent maintainer review and verification fixes. `cbvault::book::Book` opens a book, builds an in-memory index (8 bytes per position) by scanning the `.ctg` once, and answers `probe(&Board)` with the book moves and the statistics of the position (games, wins, draws, losses, and the average ratings of each side). Move symbols `!`, `?`, `!!`, `??`, `!?` and `?!` are decoded (`Annotation`), the colour ChessBase gives each move (`colour`: green, blue, red or black), the "Main move" and "Don't play in tournament" marks (`Stats::main_move`, `Stats::dont_play`), and the position evaluations (`Evaluation`: ∞ ⩲ ⩱ ± ∓ +− −+ ↑ → ⇆ N and compensation, oriented for the side to move). `book probe` matches ChessBase's N, %, =%, Av and colours on HIARCS 15 and Fritz 20. `Book::verify` checks a whole book. The CLI adds `cbvault book info | probe | verify`.
- The format was established clean-room from bytes, with no third-party CTG code or specification read. The facts and their evidence are in `docs/research/ctg-observations-2026-11-14.md`.

### Fixed

- **CTG verification correctness.** Detect data pages whose entries do not end at the declared bytes-used boundary, and fail CLI verification when indexing finds damage. Unknown move codes fail strict verification; missing child positions fail when `--children` is requested.
- **Rare promoted-piece CTG move codes.** Added `0x19`, `0x2b`, `0x89`, `0xb4` and `0xbc` with synthetic regression cases, closing the final seven unknown-move occurrences in the tested 88.1-million-move golden book.
- **Documentation link quality.** Fixed stale/ambiguous Rustdoc references in the 2CBH and CTG API.

### Documentation and contributors

- Expanded the API landing page with a compile-checked CTG book example, documented all four crate packages, and published a standalone compatibility/statistical validation report with explicit limitations.
- Added crate descriptions and discoverability keywords for CTG support. Archived the completed CTG OpenSpec change and updated the permanent requirements.
- **Thanks to [Tulio Vianna](https://github.com/tuliovianna-lab)** for originally contributing the clean-room CTG opening-book reader in [PR #8](https://github.com/itshak/cbvault/pull/8), and for collaborating on its verification and final corrections.

### Verification and limitations

- Independent full scans of three additional large CTG books (Fritz PowerBook 2025, HIARCS 14zm and a Mega Database PGN-derived golden tree) verified **139,230,592 positions** and **141,577,797 decoded moves**, with no unknown/illegal moves, malformed pages, key mismatches or missing children. A separate full PGN replay matched all eight tested statistics in **338,673 / 339,155 (99.86%)** CTG-present sampled positions after position-symmetry normalization; this is **not** a claim of full numerical parity. See [CTG validation](docs/ctg-validation.md).
- On ten real books (up to 32.3 million positions each, HIARCS 15 included): every key round-trips byte for byte, and every move byte decodes to a legal move whose resulting position is also in the book.
- Not established, so not used or exposed only as raw values: the `.cto` hash, the `.ctb` bitmap, the header page, the annotation class and symbol codes other than `!`, `?`, `!!`, `??`, `!?` and `?!`, and statistics offset 31. A pawn reaching the last rank decodes as a queen promotion, because the move byte carries no promotion piece.

## [0.1.7] - 2026-11-10

### Added

- **Native read-only ChessBase 2CBH support.** Open `.2cbh`, `.2cbg`, `.2cba` and `.2lid` via the generation-aware `Database` API, including game trees, variations, annotations, names, legal replay and PGN export.
- **Unified 2CBH search and conversion.** Entity/tag filters, unindexed position search, cancellation, early-stop, structured native annotations and ordered bounded multiworker conversion.
- **Strict ChessBase PGN gold verification.** A locally frozen **3,410,497-game** ChessBase 18 export from Mega Database 2026 passed the canonical-byte comparison, reporting zero unexplained differences after counted and tested presentation exceptions.

### Fixed

- Fail-closed validation of unknown, malformed, truncated or trailing 2CBA annotation records rather than silently exporting unannotated games.
- Corrected multilingual comment and quotation ordering, visual glyphs/diagrams, SAN overqualification and null-move differences.
- Strengthened golden comparisons: duplicate tags and unsafe comment permutations fail; source record identities and counts are audited; all database header slots are classified.

### Documentation and packaging

- Updated package descriptions, featured README, live crates.io version badge, and all crate-local docs to present a fully independent Rust library with classic and native 2CBH reading.
- Scrubbed downstream application names from the current source and archived OpenSpec/ADR history, with CI protection against recurrence.
- Clarified MIT-era `oschess-cb-bridge` v1.0.0/v1.0.3 provenance; no later AGPL-licensed upstream code was used.

### Verification and limitations

- Linux, macOS and Windows builds/tests, generated adversarial tests, fuzzing, Clippy and OpenSpec validation passed in GitHub CI.
- The **3,410,497-game export is a sample**; the remaining **8,330,763 eligible games** in Mega Database 2026 were header-classified, not independently compared against ChessBase PGN. Raw exporter PGNs are **not identical** (`raw_equal=false`): ChessBase-specific GUI headers, training directives and other individually counted presentation differences are explicitly excluded from canonical parity.
- Real Chess960, unusual native annotations, multimedia and other 2CBH corpora are not universally verified. Writing/editing native ChessBase databases remains out of scope.

---

## [0.1.6] - 2026-10-28

### Fixed

- **Unindexed position search honours cancel.** `for_each_position_key` and
  `for_each_position_key_range` asked `PositionQuery::cancel_with` only after
  every chunk had been replayed, so a cancelled search still walked the whole
  set (minutes on the Mega Database) before reporting `complete = false`. The
  cancel is now asked before each chunk and every 256 games within one; a
  cancelled run replays no further games. Found when integrating an
  unindexed `.cbh` explorer onto this API with the early-stop predicate, and a
  superseded query kept every core busy.

## [0.1.5] - 2026-10-28

Sorted key tables for namebases with prefix lookups, early-stop replay pruning,
pipelined parallel conversion with an ordered reorder buffer, and `gigachess` 0.1.10.

### Added

- **Namebase sorted key table (`KeyTable`).** Replaced the $O(N)$ tree walk in
  `Namebase::find_all` with an in-memory flat sorted key table built on first lookup.
  For ~1M players, builds in < 300 ms and gives $O(\log N)$ binary search lookup
  (under 5 ms warm), completely resilient against damaged binary tree links in the file.
- **Prefix lookup on namebases.** Added `Entities::find_players_prefix`,
  `find_tournaments_prefix`, `find_annotators_prefix`, `find_sources_prefix`, and
  `find_teams_prefix` for fast prefix searches.
- **Early-stop walk predicate (`Flow`).** Added `Flow::{Continue, SkipGame, Stop}`
  and `PositionQuery::early_stop_with`, allowing per-game pruning during unindexed
  position search (e.g. via `gigachess::reach::ReachSignature`).
- **Parallel conversion walk with ordered reorder buffer.** Pipelined chunk decoding
  and delivery through a bounded reorder buffer, eliminating wave-barrier synchronization
  while preserving strict output order, deduplication, and recycling chunk allocations.
- **Dependency bump:** Upgraded `gigachess` to `0.1.10`.

---

## [0.1.4] - 2026-10-02

Cooperative walk cancellation and one PGN game splitter, both driven by
live-set position search: a 50-game answer over an 11M-game set no
longer costs a full decode.

### Added

- **`GameSink::cancelled`** (default `false`), polled per record by
  `for_each_game` / `for_each_range` and per wave by `convert_parallel`.
  A cancelled run returns its prefix stats with `ConvertStats::complete = false`,
  mirroring `PositionSearch::complete` — a prefix is never mistaken for a whole answer.
- **`cbvault::pgn::split`** (`split_games`, `split_game_ranges`): the one
  boundary rule (blank line outside a comment whose next non-blank line is a
  tag pair), byte-based with lossy UTF-8, with verified test
  vectors. The rule has one owner now so both sequential and streaming callers split the
  same bytes the same way.

---

## [0.1.3] - 2026-10-01
 
Direct PGN extraction on Database façade, high-performance binary-search multi-player filtering (`Filter::PlayerSet`), and 0-ply score-only game contract.
 
### Added
 
- **`Database::game_pgn` & `Database::game_pgn_with`**, generating complete, valid PGN strings (Seven-Tag Roster, optional event/site/eco/round metadata, and formatted move text) directly from raw `.cbh` and `.cbg` bytes without requiring consumer-side move re-encoding.
- **`Filter::PlayerSet(IdSet)`**, providing zero-allocation $O(\log K)$ binary-search matching over sorted candidate player IDs for multi-name queries.
- **Score-only (0-ply) game contract**, ensuring games without move bytes (e.g. historical games like Staunton–Hughes 1858) emit valid PGN headers with `[PlyCount "0"]` matching official ChessBase export behavior instead of silently skipping them.
 
---

## [0.1.2] - 2026-09-30

Search vocabulary for a raw ChessBase database, so a consumer can express the
query its UI actually sends.

### Added

- **Rating ranges, and the other header predicates a search form needs.**
  `Filter` gains `WhiteEloBetween`, `BlackEloBetween`, `EloBetween`,
  `YearBetween`, `Result`, `Round` and `Eco`, over a `Range` type whose absent
  end is **open** rather than zero. A threshold is not a range: "rating from
  2800" and "rating at least 2800" are different questions, and mapping one onto
  the other either loses the upper bound or invents one. `Range::at_least`
  makes a threshold a special case of a range, so both answer through one
  comparison. `Filter::eco_text("B20")` parses the text form a UI holds and
  returns `None` for text that is not a code, so a typo can be reported rather
  than becoming a predicate that matches nothing.
- **`Entities::find_players` / `find_tournaments` / `find_annotators` /
  `find_sources` / `find_teams`**, which resolve a name to **every** id it names.
  `.cbp` is keyed by *last name*, so one key can have many records; the existing
  `find_player` answers "an id", and a filter built from one silently omits
  every other player's games — which reads to a user as "this player has fewer
  games than I thought" rather than as a bug. `find_player` is kept for a caller
  that wants only an answer.
- **`AllOf`**, a conjunction builder, and **`any_player`**, which turns a
  resolved id set into one filter. An empty conjunction matches every game, so
  clearing a consumer's search form does not become a zero-result query; an
  empty id set matches nothing, so a misspelt name does not return the whole
  database. Those two are opposites on purpose, and both are cheap to get
  backwards.
- **`GameRef::plies()`** and **`has_keys()`**. The ply count is `moves.len()` and
  the walk already knows it, so it is free. It is named because the obvious
  shortcut is wrong: the header's `move_count()` is a `u8` capped at 255 and
  counts *moves*, so `2 * move_count()` is wrong for any game with a set-up
  start, and silently so.

### Fixed

- **The test fixtures wrote the namebase tree root at the wrong header offset,
  and wrote no tree at all.** The reader reads the root at `0x04`, the second
  header field; the fixture wrote it fifth. Every fixture namebase therefore had
  a root of the literal `0` — a valid-looking leaf — so a namebase lookup searched
  record 0 and returned a plausible answer. Nothing noticed, because record 0 is
  often the right one. Separately, every child link was `-1`, so the tree was a
  single node and a reader walking it found one record however many existed. The
  tree-descent path was therefore never exercised by a fixture. Fixtures now
  write a balanced tree over the name fields, and the root lands at the offset
  the reader reads.
- **`find_all` — the new multi-id lookup — did not terminate.** The tidy
  three-push in-order walk re-pushes each node, which puts its left child on the
  stack a second time and that child's left child on again; a seven-record
  fixture spent its whole budget popping one leaf and returned a single id. It is
  a pre-order walk with a `seen` set, which is also correct on a damaged tree
  rather than merely bounded.

### Not changed

- **No new traversal.** The plan assumed this release would add a key-emitting
  walk with pluggable sinks. It does not need to: `GameSink` already receives a
  `GameRef` carrying the record number, the `moves2` main line and one Polyglot
  key per position, driven by `for_each_game` and `convert_parallel`, with
  `wants_keys` as the make-selection contract ADR-003 moved up a level. A
  consumer's index build, opening tree and position search become three sinks on
  one existing walk.
- **Additive API only.** No existing item changed behaviour or signature, and
  nothing here decodes a move differently, so the byte-equality gates
  (ADR-002, ADR-003) are untouched.

## [0.1.1] - 2026-09-30

A build fix, and a CI change that is the more important half of it.

### Fixed

- **`cbvault-format` did not compile on Windows.** `DbFile::open` called
  `memmap2::Advice` behind the crate's default-on `mmap` feature, gated on the
  feature and not on the target. `Advice` and `Mmap::advise` are `#[cfg(unix)]` in
  `memmap2`, so on Windows the crate failed with `E0433: cannot find Advice in
  memmap2` and `E0599: no method named advise found for &Mmap` and nothing
  depending on it could be built. Found during a Windows release build on
  `windows-x64`; the corresponding `macos-arm64` job passed. The advisory
  `Sequential` hint is now gated `#[cfg(unix)]`, so where `memmap2` offers no
  equivalent the mapping is used as it is. No decoding, API, error or output
  change on any platform, and no change at all on Unix.
- **`DbFile::reopen` was lint-dirty.** Windows-only, and — with no Windows job in
  CI — never compiled by anything. Its `unsafe extern "system"` block and two
  `unsafe` blocks now carry `#[allow(unsafe_code)]` (each already has a `SAFETY`
  comment), and the `///` on the extern block, which rustdoc does not document, is
  a plain comment. Four warnings, zero now.

### Changed

- **CI runs on `windows-latest`.** Both operating systems were Unix, which is why
  a green tree published a version that did not compile on one of the two desktop
  platforms its only consumer ships: a Unix-only matrix cannot see a Unix-only
  API, and every `#[cfg(windows)]` line in this crate was unbuilt by CI. The
  Windows job compiles all targets, lints with `-D warnings`, runs the suite and
  compiles the benchmarks, like the other two.
- **The CI job's steps run under bash on all three platforms.** The toolchain
  check uses bash parameter expansion and `sort -V`; PowerShell is the Windows
  default and would have failed the job for a reason unrelated to the code.

### Not changed

- No format, decoding path, public API, error type or output byte.
- No dependency added, removed or upgraded.
- No benchmark-affecting change: the dropped call is an advisory hint, and it is
  dropped only where it does not exist.

### Provenance

No new module and no third-party material. The two touched functions are already
in `docs/provenance.md`.

---

## [0.1.0] - 2026-09-30

The first public shape of the library. It is a **work in progress**: the classic
`.cbh` family is read and exported, `.cbv`/`.cbz` archives unarchive in full, and
2CBH yields tags but no moves. `README.md` § "What is not supported yet" is the
authoritative list of what is missing.

### Added

- **The consumer façade** (`cbvault::bridge`). `Database::open` takes a base name or
  any member file, resolves siblings case-insensitively, validates the mandatory
  set (`.cbh .cbg .cba .cbp .cbt .cbc .cbs`) and reports the generation, the record
  count and which optional members were found. `Database::headers` lists games
  from `.cbh` and the namebases alone and **never opens the moves file**; asserted
  two ways, by renaming `.cbg` away after open and for a tag scan.
- **A sink-based conversion contract.** `GameSink` declares once per run what it
  needs (`wants_keys`, `wants_annotations`) and is then handed one entirely borrowed
  `GameRef` per game in ascending game-number order. `for_each_game` walks
  sequentially; `convert_parallel` cuts the id space into 8,192-record chunks and
  has one writer stage deliver them **in id order**, so the sink sees the same
  games, in the same order, with the same payloads, at one thread or ten — asserted
  over 4,096 fixture games at 1, 2, 3 and 10 threads and batch sizes 1, 7 and
  8,192. A sink that only counts games reaches the allocator **zero times per
  game**, asserted with a per-thread counting allocator.
- **Tag search over the raw set.** `Entities::find_player` and friends resolve a
  name to an id once; `scan` / `scan_range` then compare that id per record and
  return matches in ascending game order. ChessBase's tournament namebase is not a
  valid BST, so a descent that misses falls back to a verified scan of the 10 MB
  `.cbt`; `Found::via` says which path answered.
- **Position search, unindexed.** `for_each_position_key` replays the source and
  reports where a Polyglot key occurs, in parallel, with `PositionQuery::every`
  for progress and `PositionQuery::cancel_with` for a cancel that takes effect
  within one chunk. Measured at 19.9 M plies/s on one thread, 109.6 M/s on ten.
- **The `cbvault` CLI** with four commands: `info`, `verify`, `pgn` and
  `archive list` / `archive extract`, all with stable `--json`. The PGN report
  always goes to stderr so stdout stays pure PGN.
- **PGN export**, sequential and Rayon-parallel, byte-identical either way.
  `export_parallel`, `export_range`, `export_range_from` and `export_span`.
  **407,350 of 419,385 games match a ChessBase export byte for byte (97.1 %)**;
  §10 of `docs/format-spec.md` lists the five deliberate deviations.
- **`.cbv` archive container and codec, complete.** Magic, the 173-byte member
  table, the self-describing member count derived from the geometry, per-record
  validation against the table's own redundant 32/64-bit copies, and the block
  framing. **All four block modes are decoded** — stored, LZ, Huffman, and
  Huffman-then-LZ — so extraction yields **3,871 of 3,871 members and 100 % of
  the reference archive's 3.61 GB**, including the 512 MB `.cbh` and the 1.25 GB
  `.cbj`. Listing touches no part of the data pool. Extracting the archive takes
  **7.1 s on four threads (504 MB/s decoded), against 70.1–72.6 s for `uncbv`** on
  the same machine.
- **Parity with `uncbv` measured, not asserted.** Every member of every corpus —
  `twic1134.cbv`, the 3,871-member reference archive and the three `.cbz` samples
  — is **byte-identical to the reference process's own output**, in both
  directions (including files the reference wrote that the table does not name).
  Reached under a documented two-room clean room; see
  `docs/research/03-clean-room-audit.md`.
- **`.cbz`, fully.** DES in ECB with **three** key rules depending on the
  password's length — as-is at eight bytes, **repeat** below, **fold** above —
  each verified against the reference's own sample for that rule. The password
  check is one eight-byte read, so opening a protected archive never deciphers it.
- **A 2CBH reader** (`cbvault_format::twocbh`): fixed 192-byte records, headers,
  annotations, and record framing verified over 220,418 records with zero
  violations. `GameMoves::is_decoded()` is `false` by design — the move codec is
  not decoded, so no `moves2` is fabricated from it.
- **DES (FIPS 46-3)** implemented and checked against the standard's published
  test vectors.
- **The test-only fixture builder** (`cbvault-fixtures`, `publish = false`), so
  the format round-trips are exercised in CI with no real database.


### Changed

- **The chess core is `gigachess` and only `gigachess`.** The ported ancestor's
  `chesscore` layer was replaced wholesale: move generation, legality, FEN/SAN/UCI,
  Chess960 and incremental Polyglot Zobrist all come from `gigachess`, and the
  internal move currency is its 16-bit `moves2`. A CI job fails the build if a
  second chess implementation appears in the tree.
- **Moved to `gigachess` 0.1.9 and let the engine own the null move**, so a CBH
  pass (`0xffff` in the `moves2` stream) is handled by `Move::NULL` rather than by
  cbvault code.
- **The walk dispatches on what the sink asked for**, not per game: no keys means
  the fast `play_fast` make, keys means the hash-maintaining `play_hashed`,
  annotations off means `.cba` is never opened. Asking for keys costs 4–8 % of a
  pass, which is roughly 12× cheaper than the second pass it replaces.
- **The PGN export was optimised** from 171.9 s (64,899 records/s) to
  128.1–130.0 s (87,029 records/s) single-threaded, and to 19.7–20.6 s at ten
  threads, for byte-identical output — the SAN body inlined into its node, no
  per-game `String` or `Vec`, one buffer and one `write_all` per game, tag heads
  as string literals, and an ASCII fast path in the name buffer.
- **The project is named `cbvault`**, including every crate, path, binary, env var
  and document. Format names keep their `cbh` spelling (`cbvault_format::cbh`).

### Fixed

- **The `.cbv` key derivation for a password that is not eight bytes was wrong**,
  and wrong silently: a short password was zero-padded and a long one truncated,
  where the format repeats and folds. Two of the reference's three `.cbz` samples
  were unopenable as a result. A wrong DES key is still a valid key, so it
  deciphers to noise rather than failing — the existing test had asserted the
  wrong behaviour. Fixed, and all three rules are now pinned by tests against the
  reference's own samples.
- **A stale-cache bug in the fast make**, where a pass turn was validated against
  a `checkers` value `play_fast` had left behind. Fixed in `gigachess` and
  adopted here.
- **SAN over-disambiguation**, which was placing a file or rank hint on every
  candidate. The writer now emits the minimal qualifier per the SAN standard,
  verified equivalent to the per-candidate test over 13,908,447 moves with zero
  differences. Gold parity is unchanged.
- **`is_legal` on a null move** was answered by the wrong question, testing the
  opponent's king; it now has a dedicated branch upstream.

### Known limitations

These are real and are not fixed; each is described in `README.md` § "What is not
supported yet".

- **`.cbh` reading beats the ancestor it was ported from on every path and every
  thread count.** Both at the same thread count on 11,151,119 records: `verify`
  39.84 s against 46.79 s single-threaded (1.17x), PGN export 94.43 s against
  142.44 s single-threaded (1.51x) and 11.23 s against 33.69 s at ten threads
  (3.0x). Both spec budgets are met: parallel export at most 25 s at 8+ threads
  and under 8 GiB (13.00 s, 3,107 MB), single-threaded at least 65,000
  records/s (94.43 s, 1.8x inside it). Memory is the one place the ancestor
  leads, and it is mapped pages rather than allocation: `cbtool` has no mmap
  dependency and preads into caller buffers, so it holds 13-14 MB where we hold
  1,520 MB of which `cat .cbg > /dev/null` shows 1 MB is accounted as the page
  cache rather than resident memory.
- **Memory clarified against the ancestor's, by measurement rather than
  inference.** The ancestor has no `mmap` dependency and `pread`s, so its
  resident set is its buffers: 13-14 MB against our 1,520 MB. A control
  (`cat .cbg > /dev/null`, reading all 1.25 GB) measures 1 MB, which shows the
  pages are file-backed and evictable rather than ours. The mapping still wins on
  time - 39.5 s against 46.3 s single-threaded - so this is a trade-off, not a
  defect.
- **`DbFile::read_exact`, and the allocation it removes.** `Wide::offsets` read
  24 bytes per record through `DbFile::read`, which allocates a `Vec` — 11
  million times on a whole-database walk, the hottest path in the `.cbj`
  reader. It now reads into a stack buffer. `cbvault pgn` also reports
  `peak_writer`, the library's own high-water mark for a worker's writer
  buffers, which measures 0 MB after all 11.1 M games.
- **The 2CBH `.2cbg` move codec is not decoded**, and a specific list of 2CBH
  header fields remains unknown. A 2CBH database yields tags and annotations but
  no `moves2`.
- **`Database::open` refuses a 2CBH set** with a typed `MissingFile`; reading 2CBH
  behind the same façade and the same sink is not done.
- **A game with variations costs one allocation each**, in the decoder's per-game
  variation stack.
- **`Filter` has no "starts from a set-up position" predicate**; the bit is in the
  move record and a tag search does not open the moves file.
- **No fuzzing has been done, no crate is published to crates.io**, and the
  `.cbv` container layout is verified on two containers and one 1.74 GB archive.

### Notes

- **No licensed database content is in this repository.** The performance figures
  in `README.md` come from an 11.1 M-record ChessBase set the maintainer holds a
  licence for. Every test that needs it is gated on an environment variable and
  skips with a visible "this test did not run; it did not pass" message, so CI is
  never silently green for want of data. Database paths are git-ignored.
- **Read-only, permanently.** cbvault never opens a source file for writing, never
  creates or deletes anything in a database's directory, and never writes bytes it
  did not decode. It is not affiliated with, endorsed by or connected to ChessBase;
  ChessBase formats are the input and the implementation is original.
