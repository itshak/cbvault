# Experiment with a native shared chess database foundation

## Why
CBVault and PlyByte are jointly maintained pre-1.0 libraries. Common native
query types and high-performance primitives can eliminate semantic drift
without replacing native storage or readers.

## What changes
- Experimental direct re-exports from a pinned unpublished shared crate.
- Extract the existing compiled bitboard matcher and branch-local tracker.
- Investigate unified public GameId(u64), borrowed native records, metadata,
  occurrence and result types; keep compact physical slots and native scans.
- Qualify both native implementations and independently verify semantics.
- Keep the experiment in draft branches until practical PlyByte maturity,
  migration documentation, performance acceptance and owner approval.

## Non-goals
No ChessBase writes, no wrapper library, no publication, no main merge,
no new contributor policy, no downstream production migration.
