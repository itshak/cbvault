# Design and evidence protocol

## Immutable recovery
Start from PR #18 head 7731a72bbe6711d446cb8406f6aacbd009ed7e27,
Brett 61cf21fa7f9a05f7031df5287e20b04741d9a7be, CBVault baseline
fa7e011a67ad0e2f4329be5a7e5723e273898a62, and public smoke evidence
47911278143. Recover later legitimate revisions; preserve source pins and
raw artifacts. Coordinate with the ChessDB universal API work; do not reset
or modify its worktrees. Record the latest failed expanded CI diagnostics.

## Independent differential oracle
Separate record selection, physical IDs, initial board/variant/castling/EP,
move numbering, null moves, tree topology, branch ordering, move tokens,
annotation attachment/role/language and opaque coverage. Never normalize away
a meaningful discrepancy. Produce a per-slot ledger for ALL 276 modern tree
differences with minimal public reproductions and expected trees. Compare
independent decoder output, raw token interpretation and actual ChessBase
where needed. Test nested and sibling alternatives, empty lines, repeated
moves, custom starts, promotions, underpromotions, Chess960, long games,
deleted/analysis/guiding/unknown records and malformed data. A fix must fail
before and pass afterwards; rerun original full population. Upstream bugs
get precise reproducible reports and pinned corrected revision if available.
Harness bugs are fixed separately. Preserve unresolved cases; no invented parity.

## Writer investigation
Capture exact record errors from all three modern read-back failures; compare
native framing, generation, offsets, entity references, start markers and
annotation record inventory against independently produced examples.
Inspect classic counts, root/child links, collation, reference integrity and
native field loss (including clock/annotator). Test default loss refusal,
sidecar absent/present, valid boundary cases and failure behavior in isolated
disposable targets. A Brett-only sidecar is not native annotation support.
A caught error or header reopen is not crash durability or application
interoperability. Use independent native records and application round-trip
checks, not PGN as the only oracle. Any experimental writer correction stays
test-only. Production creation requires separately approved milestones.

## Local independent agent
Provide a self-contained immutable handoff: exact source/build hashes,
minimal public reproductions, per-case questions, commands, expected
outputs, independent oracle and local evidence receipt schema. The owner
forwards it to the authorized local agent with actual ChessBase installation
and licensed data access. Ask for Mega Database 2026, original 90 name and
134 Annotator cases if lawfully available, classic/modern/960/custom-start,
wide-offset and rich-annotation cases. Preserve originals, work on copies,
record ChessBase version and field/tree/attachment comparisons. Never
transfer proprietary inputs, extracts, paths, raw names or annotations to
public CI or Git. Only owner-approved sanitized aggregate results may leave
the local environment. Record unavailable cases explicitly; no fabricated
verification. See existing local-qualification.md for procedures.

## Permanent performance and correctness gate
Use public licensed tiers and separately local corpora. Separate open,
raw/resolved headers, lazy lookup, native mainline/full-tree/annotation decode,
parallel, exact/advanced search and direct logical conversion. Compare same
work and selected record scope; label unsupported reference operations.
Run baseline A/A, candidate A/B, independent Brett R, randomized paired
repetitions, cold/warm as appropriate, one/four workers, 30+ samples and
100+ for p99, raw timings, allocations/bytes, RSS, I/O and replay/coverage
counters. Include 25k/100k/1M/scale and rich/extreme fixtures. Reproduce any
slowdown and resolve it before accepting; no aggregate compensation.
Execute six-platform correctness and existing CBVault tests/Clippy/format,
strict OpenSpec, provenance and registry graph. Public workflows are never
given private data. Maintain exact revision/evidence receipts.
