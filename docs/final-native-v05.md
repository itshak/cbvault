# CBVault 0.5 native consolidation — development checkpoint

**Not a release candidate.** Started from corrected CBVault e98d8c5;
ChessDB 0.2 development pin 06b34e0605ed675696d503db1a7aa21e497fbc6e;
GigaChess 0.4.1 development pin d7aa8387acf9ed6e838248e6b3607b377ce652af (independently qualified; coordination approval pending).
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

## Canonical metadata and CLI migration

ChessDB 0.2 supplies independent name components, rating relations, ECO ranges,
reported mainline move counts and analysis fields. The CLI now constructs typed
expressions and uses the same native execution session. Removed library query
types and methods: GameDataQuery/MetadataQuery, QueryPlan, QueryPagePlan,
MaterialPage, dialog PositionQuery, SearchOptions, and the legacy search
functions. No backward-compatibility wrapper. The separate bridge key probe
remains a low-level Polyglot key operation, not a portable query predicate.
Guiding-text date/eligibility is supported; body/title predicates are not
advertised until a multilingual policy is qualified.
Physical ID ranges and caller-side selection intersection replace the former
backend-specific extra filter. Required errors and cancellation now fail the
whole operation rather than returning a partial success.

## Semantics and limits

- Preserve native structural errors and causes. Missing facts are unknown
  except for explicit presence predicates. Unsupported semantics are rejected
  before scanning, including empty sources and negation.
- Scoped annotation resolution reuses per-query replay buffers and caches the
  per-record index-to-path mapping. Predicates of the same scope class share a validated frame scan and cached truth. Scoped and unscoped batches remain separate so an unused scoped predicate cannot demand a corrupt move tree.
- Board replay and annotation topology/payload records have distinct diagnostics. Older receipts combine replay work.
- Header-first witness rejection avoids unnecessary decoding. Bounded replay
  does not promise validity of a suffix outside the requested evidence; use
  explicit full verification when source integrity is required.
- Native analysis title and author are separate borrowed fields. Deleted or
  guiding-text records cannot be borrowed as playable games or variations.
  Native 2CBH analysis title/author predicates use the shared contract.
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

The four CBVault archives now contain the MIT license. The isolated
development-upstream archive rehearsal built all six normalized packages
with a locked staging graph and independently tested typed and CLI query
consumers over both generated native formats. See
[development package receipt](qualification/34cc994/README.md). Actual
registry-only qualification remains blocked by unpublished upstream
ChessDB 0.2.0 and GigaChess 0.4.1. Once published, replace the development
Git pins with the exact versions, regenerate and verify the lock, then
dispatch the read-only registry-rehearsal workflow on the exact candidate.
It has no publication permissions.

The release workflow requires a manually dispatched version tag, exact
approved SHA, PUBLISH approval, the protected crates-io environment,
registry-only dependencies and completed consolidation tasks. The GitHub
environment is configured with the owner as required reviewer, version-tag
deployments only and no administrator bypass. The owner must register
Trusted Publishing for each of the four crates (repository itshak/cbvault,
workflow release.yml, environment crates-io). Publish order:
cbvault-format, cbvault-chess, cbvault, cbvault-cli. All package archives
are rehearsed before the OIDC token is requested; a different dry-run or
already-published archive aborts publication.
Do not dispatch publication until P0 and the owner accept the exact source,
dependency pins, public qualification and registry package rehearsal.

## Public qualification evidence

The predecessor 97fd219 passed 192 paired comparisons on the 25k and 100k
corpora, with identical ordered membership/counts. Raw evidence and environment:
[qualification/97fd219](qualification/97fd219/). Typed material median ratios
(candidate / corrected baseline): 0.985 (25k) and 0.999 (100k); scoped mainline
annotation ratios 0.759 and 0.941. Whole-word annotation 100k median ratio
1.123 was a performance investigation at that checkpoint. These do not qualify the final
canonical API revision.

The previous c83277a Windows ARM64 diagnostic isolated a CLI main-thread stack
overflow in PGN export (0xc00000fd); the candidate reserves 8 MiB for the Windows
MSVC executable. The unmodified integration test passed on both Windows architectures at fdb778f and 6efc503.


Canonical checkpoint [fdb778f](qualification/fdb778f/README.md) and scalar
optimization [6efc503](qualification/6efc503/README.md) each passed all nine
CI jobs and both public corpus tiers. Typed metadata and whole-word search
improved substantially at 6efc503; 100k parallel CLI Position/combined latency
remained 25%/29% above the paired baseline. The following mainline-only
adapter uses the same shared ReplayState with less bookkeeping. Its exact
public performance and platform qualification are still required.
