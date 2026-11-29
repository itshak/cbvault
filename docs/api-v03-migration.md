# Migrating to cbvault 0.3

This is the unreleased integration target. See ADR-008 for the pre-1.0 policy.

## Metadata

```rust
use cbvault::bridge::{Database, ReadMode};
use cbvault_format::cbh::Entity;
let db = Database::open_with_mode("MyDatabase.2cbh", ReadMode::Positioned)?;
for row in db.headers() {
    let row = row?;
    println!("{} – {}", row.white.last_text(), row.black.last_text());
}
let name = db.entity_source().name(Entity::Player, 1)?;
let mut display = String::new();
name.push_text(&mut display);
```

No public storage variants remain in EntityName or GameHeaderRef. For raw
format-specific inspection, use the optional as_classic/as_twocbh methods
on header views, header_source or entity_source. EntityName::last and first
return raw bytes; the text methods decode classic code-page fields.
Equality compares decoded fields rather than storage representations.
The former Match::player helper is replaced by EntityName::push_text.

## Opening books

```rust
use cbvault::book::{Book, Probe};
let book = Book::open("MyBook.ctg")?;
match book.probe(&gigachess::Board::startpos())? {
    Probe::Found(position) => println!("{}", position.stats.games),
    Probe::Absent => println!("Not in book"),
    Probe::UnverifiedMiss => println!("Damage prevents a definitive answer"),
}
let report = book.verify(true)?;
assert!(report.ok(true));
```

Book replaces AdaptiveBook. The original Book (scan-only) is now ScanBook.
NativeBook requires native companions. Book::open_with_options accepts
BookOptions { read_mode, lookup }; VerifyOnFirstLookup is the default,
VerifyAtOpen establishes routing eagerly and rejects damaged fallback,
and VerifyOnMiss opts in to quick but potentially non-preferred hits.
NativeProbe becomes Probe. No compatibility aliases are retained.

A known CTG overflow marker is not a decoded move. Opt in to discovery of
possible child positions separately; do not present those as recorded edges.

## Full-width entity filters

Game record IDs remain u32 and use IdSet. Entity IDs now have a separate
EntityIdSet of nonnegative i64 values, so valid native keys cannot alias
their low 32 bits. Filter::players(PlayerSide::White / Black / Either, ids)
replaces the overlapping Player, Opponent, Either and player-set variants.
Filter::player(id) is a single-entity convenience. Tournament, Annotator
and Source predicates take EntityIdSet, supporting multiple matching
entities. Negative IDs denote missing entities and do not match.

## Reverse name lookup

```rust
use cbvault::bridge::{Entity, NameMatch, Filter, PlayerSide};
let ids = db.entity_source().find(Entity::Player, "Kasparov", NameMatch::Exact)?;
let filter = Filter::Players { side: PlayerSide::Either, ids };
```

The former classic-only find_player/find_players/find_tournament families
and Found/Via diagnostic types are removed. EntitySource::find returns
all matching IDs, not an arbitrary first match. Exact and prefix queries
operate on decoded UTF-8 names in both formats; no case folding or Unicode
normalization is implied. Both classic and native 2CBH support player,
tournament, annotator, source, and team lookup (in verified 6-type `.2lid`
sets, annotators resolve from container 0, sources from container 2, and
teams from container 4). See [v0.3 real-database validation](v03-real-validation.md)
for extended 1,000+ query oracle audits and paired benchmark results.
Each lazy per-kind index is built once from physical records and shared
across concurrent searches. Low-level classic raw-name enumeration and
native container access remain available for diagnostic uses.


### Preliminary entity lookup measurements

Local aiserver measurements on the existing redistributable realistic
25K, 1M and 3,410,497-game CBH/2CBH sets: each of 50 sampled exact/prefix
queries matched independent physical ID enumeration, with identical
fingerprints between mapped and positioned readers for each generation.
The largest corpus produced 40,517 summed query matches for CBH and 40,629
for 2CBH (entity IDs and sample names are format-local, not cross-format
identifiers). Second runs on warm filesystem pages measured:

| Format / mode | Cold per-handle index build + 50 queries | Warm median | Warm p95 |
|---|---:|---:|---:|
| CBH mapped | 20.60 ms | 1.08 us | 85.79 us |
| CBH positioned | 28.88 ms | 1.06 us | 83.10 us |
| 2CBH mapped | 38.71 ms | 0.78 us | 78.39 us |
| 2CBH positioned | 68.20 ms | 0.79 us | 79.83 us |

Each warm distribution contains 5,000 calls. This is preliminary local
evidence, not a paired speedup against the prior classic index. First
mapped 2CBH construction took 1.116 s with colder filesystem pages, so
warm-cache construction must not be described as cold-disk startup.
The public CI benchmark repeats each mode three times and records RSS
for the entire process, including the independent oracle.

## Large result browsing

Use `IdPagePlan::metadata_page(offset, limit)` instead of materializing
every named match. The plan retains exact chunk counts and each response
contains the selected headers and names plus total count. The source must
remain immutable throughout the plan's lifetime.

Public 3,410,497-game CI, broad filter with 1,512,321 matches, four workers:
positioned CBH setup fell from 663.028 to 19.160 ms and RSS from 539,524
to 4,108 KiB. Positioned 2CBH setup fell from 764.318 to 57.325 ms and RSS
from 983,368 to 10,244 KiB. P95 for 100-row pages was 0.569 and 1.148 ms,
respectively. All 48 sampled pages matched complete materialization.
Full-result slicing is faster once the full result is already in memory.

The compact native-name experiment independently reduced positioned
broad four-worker search from 1.3554 to 0.5666 s (2.39x), with matching
fingerprints and peak RSS 1,193,676 to 977,360 KiB. Mapped performance
was within 3% across tested workloads. Both experiments passed standard
and scale CI (runs 46202424897 and 46202532817).


## Native entity layout and verification I/O

The six-container mapping and deleted-slot sentinel are validated against
15 private real entity files. See [real validation](v03-real-validation.md)
for aggregate evidence and known classic PGN differences. Native annotators
share the player table; team names and sources use their own containers.
CLI `info --json` now reports `game_tags` and `teams`, not a fabricated
separate native annotator count. Classic info retains its own annotator count.

The public 3,410,497-game native I/O benchmark (46205889178) confirmed
positioned verification 13.432 -> 12.364 s (one worker), 5.209 -> 4.793 s
(four workers), exact replay counters and PGN hashes. Four-worker
positioned verifier peak RSS rose from 5,396 to 10,732 KiB. Mapped
verification improved 2.4–3.4%; PGN throughput was essentially unchanged.
The variation-stack experiment is not retained because throughput gains
were negligible. Single-pass pagination refinement remains separate
because mapped pages regressed in some workloads.


### Sequential read-ahead and entity sorting

Paired CI runs 46208804626 and 46208951471 against 5780265 confirmed
64 KiB per-chunk read-ahead was the fastest tested positioned verifier
configuration on rich, standard and scale corpora. Scale four-worker
verification 4.858 -> 4.089 s, RSS 10,664 -> 11,004 KiB, with exact
counters. The mapped path remains borrowed and does not allocate a
read-ahead window. The production verifier uses a fixed 64 KiB budget;
the environment-controlled sweep is retained in its experimental branch
only.

Transient eight-byte sort prefixes accelerated scale index construction
9.641 -> 7.817 ms (mapped classic), 10.252 -> 8.070 ms (positioned
classic), 22.866 -> 21.369 ms (mapped native) and 26.712 -> 25.204 ms
(positioned native). Warm lookups remain near baseline. Synthetic 500K
name sorting improved 37.10 -> 31.19 ms. Prefix collisions are compared
using full decoded keys; the final index representation is unchanged.


### Native search and export read-ahead

Paired run 46212059800 validated the 64 KiB move windows and independent
annotation windows in native position search and PGN export. On the
3,410,497-game corpus, positioned search improved 12.836 -> 11.058 s
(one worker) and 5.229 -> 4.491 s (four workers). Positioned export
improved 47.532 -> 43.920 s and 19.343 -> 18.048 s, respectively.
All ordered hit fingerprints and golden PGN hashes matched; mapped
performance stayed within 1.2% of baseline. Four-worker positioned search
RSS fell from 7,148 to 6,416 KiB; export RSS rose from 59,020 to 59,868 KiB.


### Adaptive verification, native conversion, and classic span planning

Run 46213548267 confirms adaptive automatic batch sizing, keeping explicit
nonzero sizes unchanged. On the extreme 10K-game corpus with four workers,
speedups are 1.555x/1.720x for mapped/positioned classic and 1.675x/1.638x
for native. Positioned classic peak RSS falls from 17,920 to 7,360 KiB.
Standard corpus throughput stays within about 1.1%. Batch-level diagnostics
on malformed classic files may reflect the chosen task boundaries.

Run 46213673045 confirms native keyed conversion read-ahead with exact
ordered fingerprints: positioned scale 23.841 -> 22.118 s (one worker),
9.071 -> 8.280 s (four workers). Mapped full conversion varies by at most
3.1% across these tiers. Short cancellation wall-clock results are noisy;
exact delivery prefix and cancellation semantics are retained. Continue
monitoring cancellation tail latency.

Run 46214781862 validates classic batch planning without an intermediate
offset vector, or any offset scan for mapped files. Throughput is
essentially unchanged; retain the smaller implementation, not a speed
claim. Random game scratch reuse remains experimental: allocation counts
improve, but the measured whole-operation times are inconsistent.


## GigaChess 0.2.0

Use the same GigaChess 0.2 dependency in consumers that exchange `Board`
or `Move` values with cbvault. The upstream Board is now 96 bytes with
32-byte alignment (measured on Linux x86_64; previous 144/8).
Do not persist its native memory representation. cbvault's physical
ChessBase readers, FEN/moves2 interchange and position keys are not a
Board ABI and do not need re-encoding. Checked play now rejects malformed
promotion aliases; cbvault continues to validate untrusted moves.
The corpus generator deliberately remains pinned to its original 0.1.10
version to preserve independent reproducible benchmark inputs.


## GigaChess 0.3.0 / shared Board96

The published 0.2.1 and 0.3.0 packages have identical production source and
build script as inspected on 2026-11-29. CBVault targets the newer 0.3.0
release to share the Board96 contract with downstream applications.
Use GigaChess 0.3 in consumers exchanging native Board or Move values.
The Board remains 96 bytes, aligned to 32. For portable snapshots use
the upstream checked `to_board96`, `encode_board96_into` and
`from_board96` APIs; never transmute a Rust Board to bytes.
Existing ChessBase physical records and moves2 streams retain their own
encodings. CBVault keeps the validated FEN setup path for this migration:
direct logical field import is available upstream but is not needed for
layout consistency and must not change historical setup interpretation
without private corpus evidence. Board96 serialization requires current
hash/checker caches, so it is not inserted into fast replay hot paths.
