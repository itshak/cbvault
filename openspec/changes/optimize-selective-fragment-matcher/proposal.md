# Optimize native selective fragment matching

## Why
The paired 25k annotated native experiment showed a selective bitboard
kernel can improve position matching without changing semantics.

## What changes
Compile only nonempty piece/occupancy lanes into a fixed-size active list.
Preserve all released public types, query validation, native replay,
branch handling, metadata filtering and read-only behavior. No new
dependency. Verify native membership, replay counters, performance and
allocation behavior against exact v0.4.0. Review only; no merge/release.
