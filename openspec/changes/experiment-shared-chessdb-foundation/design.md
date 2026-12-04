# Experimental CBVault native convergence

CBVault v0.4.0 09326bb is the reproducible baseline. This branch extracts
query definitions and the existing compiled Pattern/Tracker without changing
the native SelectedReplay, MoveSink, mapped/positioned readers, header
scan, opening books or native error details. Pin the unpublished dependency
to the exact PlyByte experimental source revision. Retain u32 record
slots, Found alias and SearchOptions fields in the first experimental
stage. Future full convergence may intentionally change public types.
Compare direct u64 result emission versus u32 emission before deciding;
do not convert a complete materialized vector simply for API compatibility.
A source-local ID never identifies a game across different databases.

Shared primitives are pure Board predicates, window/persistence transitions
and validation. GigaChess remains sole chess computation. Format decoding,
native planning, terminal predicate short-circuiting and traversal stay
native unless a measured reusable implementation is superior. PlyByte's
active-mask and summary strategy remain native; only common bitboard
primitive reused. Common metadata, exact query, occurrence visitor,
pagination, borrowed game/header and read/write/transaction capabilities
are incremental experimental design, not already complete. CBVault stays
read-only; future writing must not imply LMDB guarantees.

## Branch and release discipline
Base normal CBVault development on main. Independently useful nonbreaking
changes get separate review PRs; convergence stays draft. Controlled merges
from current main into the experimental branch, no rewriting others' refs.
Record source pins, API changes, conflicts and synchronization cost.
Run pinned native benchmarks and a separate evolving compatibility
matrix. Existing #8 CTG, #9 Game Data integration and #11 position search
are preserved and credited. No public contributor-policy announcement.
Consolidate justified breaking changes into one deliberate future minor
release under ADR-008 after PlyByte maturity (roughly 0.3.x, not sufficient
by itself), common independent conformance, native performance, usable
application workflows, distribution and migration guide, contributor
review, coordinated release plan and explicit owner approval. No merge
or publication authorized by tests alone. Preserve ADR-001/002/009.
