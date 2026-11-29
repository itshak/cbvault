## ADDED Requirements

### Requirement: ChessBase-style Game data queries retain complete functional coverage

The library SHALL expose composable Game data queries over classic CBH and native 2CBH and retain PR #9's supported fields, matching modes, range/thread options, extra Filter, result statistics and CLI outputs. Unestablished semantics SHALL be documented, tested and never guessed.

#### Scenario: All contributor predicates remain available
- **WHEN** a consumer queries surname and forename, colour and wins-only, tournament title/place, annotator, date/ECO/move ranges, Elo one/both/average/difference, results/endings, guiding text, any-text with negation or supported time control
- **THEN** each supported predicate works alone and in documented combinations on both applicable generations
- **AND** every original test is retained or explicitly mapped to an equivalent or stronger test.

#### Scenario: Unsupported or conflicting criteria
- **WHEN** a query asks for classic time control, an unestablished field, impossible date, invalid bounds, incompatible text criteria, wins-only without a White line or invalid negation
- **THEN** the library returns a typed error instead of silently guessing or dropping criteria
- **AND** existing lower-level Filter contracts remain unchanged.

#### Scenario: Search semantics are independently established
- **WHEN** missing ratings, average rounding, mixed result/endings, wins-only, contains matching, check versus mate, or time-control and guiding-text semantics are evaluated
- **THEN** expected record membership follows independently documented behavior
- **AND** unverified distinctions are clearly identified rather than claimed as ChessBase parity.

### Requirement: Game data uses shared generation-aware search execution

Game data SHALL use the existing v0.3 search infrastructure and canonical entity/replay paths, retain ordered complete IDs and support bounded pages and cancellation without introducing a separate chess core.

#### Scenario: Entity identity and text normalization
- **WHEN** a search matches player, tournament, annotator or source names with sparse or 64-bit IDs and equivalent Unicode spellings
- **THEN** no valid entity ID is truncated
- **AND** canonical readers and consistent folding resolve all appropriate IDs without conflating sources, tags, deleted slots or missing entities.

#### Scenario: Header-only search and listing
- **WHEN** a query needs no final-position condition and moves are inaccessible
- **THEN** counting, filtering and metadata listing succeed without reading moves
- **AND** full results, streamed results and concatenated pages match the same ordered ID sequence across worker counts and I/O modes.

#### Scenario: Bounded pages
- **WHEN** a broad query is used to count or retrieve a small page from a large source
- **THEN** header-page allocation scales with chunk count and page size, not total matching IDs
- **AND** the page memory budgets in the design are met without an all-match ID vector.

#### Scenario: Native final-position replay
- **WHEN** a query requires check, mate or stalemate for standard, setup or Chess960 games
- **THEN** the shared GigaChess replay path preserves the actual start and evaluates the final mainline once
- **AND** unreadable games are explicitly accounted for and never reported as confirmed matches.

#### Scenario: Cancellation never returns false matches
- **WHEN** cancellation occurs before work, during name resolution, header scanning, final-position replay or result delivery
- **THEN** the result reports incomplete status and accurate work counters
- **AND** every delivered ID satisfies all criteria
- **AND** cancellation acknowledgement meets the latency budgets in the design, with no subsequent delivery after acknowledgement.

#### Scenario: Corruption and concurrent execution
- **WHEN** input is malformed, a page source changes or independent queries share a search context
- **THEN** the system fails safely or reports explicit diagnostics without panics, silent corruption or cross-query cancellation.

### Requirement: Game data CLI preserves reliable search and export

The CLI SHALL expose all supported contributor options and use shared library execution for text, JSON and PGN output.

#### Scenario: Metadata output without moves
- **WHEN** a header-only CLI query displays selected rows
- **THEN** names, dates, results and events are read without decoding moves
- **AND** guiding texts have explicit representation.

#### Scenario: Export has failures
- **WHEN** any selected game fails PGN export or the destination cannot be written
- **THEN** the command reports the failed record or write error and exits nonzero
- **AND** no successful complete export is reported.

### Requirement: Integration is gated on equivalent workload benchmarks and independent real data

The final candidate SHALL pass the quantitative public and private gates defined in design.md as well as all previously required v0.3 gates. No missing result, skipped corpus or incompatible baseline SHALL count as a pass.

#### Scenario: Cross-platform public CI
- **WHEN** the final candidate runs on Linux, macOS and Windows
- **THEN** generated fixtures validate every supported query and regression
- **AND** paired equivalent benchmarks meet the CI regression budgets with exact ordered ID digests
- **AND** only generated or approved redistributable assets are used.

#### Scenario: Private real ChessBase databases
- **WHEN** the same frozen candidate is validated locally against the licensed classic and native databases
- **THEN** independent reference membership and exact accounting confirm supported search semantics
- **AND** both I/O modes, specified thread counts, latency, throughput, memory and cancellation meet the private gates
- **AND** existing PGN, reader, CTG, archive and Board96 acceptance remains intact.

#### Scenario: Evidence is incomplete or a gate fails
- **WHEN** a required fixture, reference, benchmark, platform or private data check is absent or fails
- **THEN** release and archival remain blocked pending correction or a separately approved revision of a performance threshold
- **AND** private inputs and detailed private outputs never leave the authorized host.

### Requirement: Contributor attribution and clean-room provenance remain intact

The integration SHALL preserve original authorship, MIT notices, the contributor's tests and independently established research, with separate maintainer adaptations and provenance records.

#### Scenario: Maintainer integration changes the implementation
- **WHEN** PR #9 is adapted to the release architecture
- **THEN** original commits remain attributable, the contributor's fork is not overwritten, functional changes are documented and the contributor can review the resulting integration.
