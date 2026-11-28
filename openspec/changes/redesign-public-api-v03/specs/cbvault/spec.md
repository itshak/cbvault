## ADDED Requirements

### Requirement: Unified generation-aware metadata API
The bridge SHALL expose storage-independent entity names and game-header views.
Format-specific wire access SHALL be explicit and non-panicking. Named header
traversal SHALL use bounded windows, preserve record order, and resolve supported
names without reading moves or annotations in either read mode.

#### Scenario: Browse both database generations without mapping
- **GIVEN** an immutable classic or 2CBH database opened in positioned mode
- **WHEN** the consumer lists game headers and displays entity names
- **THEN** resolved metadata SHALL agree with the mapped reader, and the
  consumer SHALL NOT need to match borrowed or owned storage variants

#### Scenario: Invalid header window
- **GIVEN** a header window that cannot be read completely
- **WHEN** iteration or exact game counting reaches that window
- **THEN** a typed error SHALL be returned instead of a fabricated record

### Requirement: Default adaptive opening-book reader
The public Book facade SHALL prefer native CTO/CTB routing with automatic scan
fallback, and SHALL establish complete native routing before its first lookup
by default. An explicit lookup policy MAY opt in to unvalidated exact hits.
Verification SHALL use the strict native-only path when supported.

#### Scenario: Stale native positive hit
- **GIVEN** a native directory that reaches a duplicate but misses its preferred copy
- **WHEN** the default reader first probes that position
- **THEN** it SHALL validate routing and fall back to the scan reader before answering

#### Scenario: Verification of a complete native book
- **GIVEN** a book with strict CTB leaf coverage and unique native routes
- **WHEN** the facade verifies all entries and optional child positions
- **THEN** its verification report SHALL match the scan verifier without building a per-position index

### Requirement: Full-width entity filtering

Entity filters SHALL preserve nonnegative 64-bit IDs and support explicit white, black, or either-player selection.

#### Scenario: Native entity IDs exceed 32 bits
- **WHEN** a native entity ID exceeds 32 bits
- **THEN** filtering SHALL distinguish it from an entity sharing its low 32 bits.

### Requirement: Deterministic bounded diagnostics

Parallel export and replay SHALL report the earliest failures in record order up to the diagnostic limit independently of worker scheduling.

#### Scenario: Failures exceed the diagnostic limit
- **WHEN** failures exceed the requested limit
- **THEN** changing worker count SHALL NOT change the reported earliest failures or successful exported records.


### Requirement: Bounded resolved metadata pages

A prepared immutable metadata query SHALL support resolved result pages with the same record order, header bytes, names and complete match count as a full named scan. It SHALL retain only chunk counts and the requested page, and SHALL NOT read move or annotation records.

#### Scenario: Browse a broad query across chunk boundaries

- **GIVEN** an immutable classic or native database with a prepared query
- **WHEN** a caller requests a bounded page crossing matching chunks
- **THEN** the page SHALL contain exactly the corresponding slice of the full named result and the exact total match count.

#### Scenario: Empty or out-of-range page

- **WHEN** the requested limit is zero or the offset exceeds the total
- **THEN** the result SHALL be empty while preserving its requested offset and total count.


## MODIFIED Requirements

### Requirement: Namebase exact and prefix lookup via key table

The library SHALL lazily build a sorted decoded Unicode key index in either
mapped or positioned mode. The unified EntitySource::find API SHALL return
every matching ID in ascending order, with case-sensitive exact and prefix
matching, for classic players, tournaments, annotators, sources and teams,
and supported 2CBH player, tournament, annotator and source entities.
Native team decoding remains unsupported. Concurrent first lookups SHALL
coalesce index construction.

#### Scenario: Damaged namebase tree

- **WHEN** a classic namebase's root link or child pointers are severed or corrupt
- **THEN** EntitySource::find SHALL return every matching physical record.

#### Scenario: Legacy code-page name and native UTF-8 name

- **WHEN** equivalent surnames are stored in classic Windows-1252 and native UTF-8
- **THEN** the same decoded exact or prefix query SHALL find the matching IDs in either mode.
