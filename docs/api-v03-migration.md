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
normalization is implied. The native team entity layout remains unsupported.
Each lazy per-kind index is built once from physical records and shared
across concurrent searches. Low-level classic raw-name enumeration and
native container access remain available for diagnostic uses.
