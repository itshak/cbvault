# CBVault 0.6 public contract (provisional)

This is the human-oriented inventory, not an accepted API freeze. The
machine-readable inventory is the rustdoc JSON produced from each public
library, with both format feature modes, by contributor-contract.yml. It
includes signatures, re-exports, traits, associated items, bounds and
implementations. Its source identity is the candidate SHA; the baseline
is recorded in scripts/contributor-contract/baseline.toml. No binary ABI
stability is promised. After qualification, maintainers freeze the exact
approved baseline; all routine 0.6 maintenance must preserve that contract.
ADR-008 governs deliberately breaking future minor releases.

## Library surfaces and ownership

| Crate | Public modules and root re-exports |
|---|---|
| cbvault-format | archive, cbh, codepage, ctg, des, error, file, game, tables, twocbh; Error, Result, Role |
| cbvault-chess | ctg, decode, movetable, pieces, start, tree, v2 |
| cbvault | book, bridge, logical, pgn, query, replay; stem_of |

The format crate owns native bytes, headers, entity/namebase access, archive
and CTG representation. The sole optional feature is its default mmap
feature: qualify default, no-default-features and all-features. Positioned
I/O is also explicitly selectable using bridge::ReadMode. Native IDs are
one-based; do not silently substitute zero for missing native references.

The chess crate decodes native tokens against GigaChess Board96/moves2;
do not introduce another chess core. MoveSink requires play, played, branch
and resume; its existing default methods are part of the contract.
Format Head requires Copy + Send + Sync. Header and record iterators retain
their item and error types, ownership/borrowing and iteration order. In
particular the classic RecordBatch yields GameHeader; do not make borrowed
headers outlive their source buffer.

The preferred high-level entry points are bridge::Database,
query::NativeQuerySession and logical::NativeRecordReader. The query module
re-exports ChessDB Count, MaterialCondition, PawnFlags, SideMaterial,
DateRange, EcoCode, EcoRange, Ending, PartialDate, TimeControl, ParseError,
parse_fragment, parse_range, Fragment, GameId, Man, MoveNumbering and
OccurrenceRef; contracts aliases chessdb::query. Local exports are
parse_material_side, parse_pawn_flags, TextMatch, DatabaseFactory,
NativeCapabilities, NativeQueryError and NativeQuerySession. Do not
fork these shared contracts.

Use session capabilities to discover supported queries and witnesses. Keep
canonical query membership, ordering, exact totals, pagination, cursor
snapshot/query/target binding, cancellation and typed unknown/unsupported
facts. The source must remain unchanged for a session. NativeQueryError
preserves the non-exhaustive Contract, Database and Logical distinction.
Errors from corrupted data are not silently converted to no matches.

Use Database::playable_record or NativeRecordReader::read for owned logical
records with projection coverage, and logical::stream_playable_records for
streaming. GameSink::game receives borrowed GameRef records; preserve
established order, failure reporting, opt-in keys and annotations.
for_each_game and convert_parallel support direct native conversion without
intermediate PGN. Use GigaChess moves2 directly.

Archive::decode_into and codec::decode append on success and preserve the
original output prefix on error; buffer capacity and scratch are not
transactional. Book::probe and verification distinguish absence, unknown
and corruption. CTG underpromotion/overflow must not be guessed.

## Entry point examples (hosted compilation required)

The independent source consumer in
[scripts/contributor-contract/consumer.rs](../scripts/contributor-contract/consumer.rs)
exercises metadata pagination, position, material, annotation membership,
opening count, logical records, archive opening and direct conversion.
The detailed generated test suites query_game_data, query_position,
query_material_shared and query_annotations_shared provide additional
examples including witnesses, resolved annotations and cursor errors.
Prefer constructing canonical ChessDB expressions instead of parsing CLI
strings inside the library. Prepared opening handles remain bound to the
session snapshot and explicit retained/working memory limits.

## CLI contract

The cbvault-cli package installs the cbvault executable. Established
commands include info, meta, search, pgn, verify and book operations.
The actual argument parsers in crates/cbvault-cli/src are authoritative;
search --help exposes the supported search flags. Preserve argument names,
defaults, values, exit behavior, output channels and JSON key/type semantics.
Examples:

    cbvault info database.cbh --json
    cbvault meta database.cbh 2 --json
    cbvault search database.cbh --year 2025 --ids-only --limit 0 --json
    cbvault search database.2cbh --elo 2200- --elo-mode both --json
    cbvault search database.2cbh --look-for Pe4 --json
    cbvault pgn database.cbh --from 2 --to 3 --threads 1 --json
    cbvault verify database.2cbh --threads 1 --json

Search returns match count, records, replayed, failed, complete and seconds;
record-list output additionally contains games. The IDs-only representation
must preserve exact ordered membership. PGN stays on stdout with JSON
diagnostics on stderr. Timing and resource diagnostic values can vary but
their fields and types cannot disappear. No-argument and unknown commands
exit 2; successful commands exit 0; command errors exit 1. Do not equate
partial results with completion.

The CLI baseline comparison records exit code, stdout and stderr (JSON
parsed where applicable) on generated CBH/2CBH fixtures, with only explicitly
variable measurement values normalized. Archive and CTG behavior also
require their format-specific tests. An additive public feature must keep
existing consumers compiling and these behavioral contracts intact.
