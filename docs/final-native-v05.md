# CBVault 0.5 native consolidation — development checkpoint

**Not a release candidate.** Started from corrected CBVault e98d8c5;
ChessDB 0.2 development pin 93af12d679a58d30bb6d12ff4c005ce1d55371a7;
GigaChess development pin 12217a72a3b01edacddb2513dcebc4ffa0e34003.
Both native backends use the same chess implementation. The owner has not
authorized a merge or publication.

## Native API

```rust,no_run
use cbvault::{bridge::Database, query::{NativeQuerySession, contracts as q}};

let db = Database::open("games.2cbh")?;
let session = NativeQuerySession::new(&db)?;
let query = q::Query::new(q::Expr::True);
let page = session.page(&query, &q::PageRequest::new(100)?.with_total(),
                        q::Cancellation::default())?;
println!("{:?}", page.ids);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The session implements ChessDB QuerySession. Its page capabilities describe
ID projection; witness_capabilities describes the first/all attributed
witness operations on individual records. Use the shared BorrowedRecords
and BorrowedVariations traits for decoded mainlines and canonical branch
paths. Native annotation kinds and scope are explicitly validated. Native
inventory is not the same as a consumer's stored annotation subset.

Removed: MetadataSession, MetadataCapabilities, public native_expression
module, ReadSearch implementation/export, OccurrenceOptions and
visit_position_occurrences, the duplicate occurrence walker, the prototype
dependency name and the empty shared-poc feature. The typed witness executor
replaces the old occurrence operation.

## Release blocker: common metadata coverage

The remaining GameDataQuery/MetadataQuery, QueryPlan, QueryPagePlan and
MaterialPage/search entry points still support the qualified CLI.
They are not intended to survive 0.5 publication. Removing them immediately
would discard previously qualified semantics. P0 owns the common contract;
see [coordination issue](https://github.com/itshak/plybyte/issues/7#issuecomment-7466068234).
Required decisions include separate name components and missing fact rules,
Elo average/difference, ECO range and subcodes, capped native move count
versus exact plies, guiding-text metadata and analysis title/author.
Do not introduce a private competing query model or a compatibility shim.

## Semantics and limits

- Preserve native structural errors and causes. Missing facts are unknown
  except for explicit presence predicates. Unsupported semantics are rejected
  before scanning, including empty sources and negation.
- Scoped annotation resolution reuses per-query replay buffers and caches the
  per-record index-to-path mapping. Each predicate still validates its
  annotation frame; whole-expression annotation frame reuse remains open.
- A scoped replay increments replayed_records once per examined record, even
  when only attachment topology is needed. Older receipts may exclude it.
- Header-first witness rejection avoids unnecessary decoding. Bounded replay
  does not promise validity of a suffix outside the requested evidence; use
  explicit full verification when source integrity is required.
- Native analysis title and author are separate borrowed fields. Deleted or
  guiding-text records cannot be borrowed as playable games or variations.
  Distinct analysis title/author query predicates require P0's contract.
- Native Chess960 identity is explicit even with no castling rights. The
  generated classic/2CBH fixtures distinguish identical piece placements by
  variant and verify exact canonical path and ply witnesses.
- Contributor PR17 is a roadmap, not authorization to implement proprietary
  classifiers. Annotations/Medals/Attacks follow shared independently
  verified definitions; unknown native types remain unknown/unsupported.

## Qualification and publication

The first checkpoint 7b53bbd124781c68f3d13b2211b7d5fb0bccd296 passed
the public 25k smoke gate (96 rows, exact ordered membership/count checks):
[run 47710205287](https://github.com/itshak/cbvault/actions/runs/47710205287).
Its mapped Material median was 96.85 -> 95.97 ms classic and
93.43 -> 94.27 ms modern. Scoped mainline annotation median was
11.17 -> 10.87 ms classic and 44.06 -> 42.07 ms modern.
These are intermediate receipts, not exact-final-revision results.
Windows checkout failed on the long GigaChess Git path; the next CI
shortens Cargo home and enables Git long paths.

Local package rehearsal: cargo package --list succeeded for all four
publishable crates. cbvault-format 0.5.0 packaged and verified; a joint
four-crate no-verify rehearsal packaged format and chess, then refused
unpublished ChessDB 0.2. Standalone dependent packages also correctly
refused unavailable sibling 0.5.0 registry versions. Full registry
package and consumer rehearsal remains blocked; no packages uploaded.

The publication workflow requires a manually dispatched version tag, an
exact approved SHA, PUBLISH approval, protected crates-io environment,
registry-only dependencies and completed consolidation tasks. Owner must
configure required environment reviewers and Trusted Publishing for each
crate. Publish order: cbvault-format, cbvault-chess, cbvault, cbvault-cli.
Do not dispatch until P0 accepts exact source/dependency pins, public
qualification and complete package rehearsal.
