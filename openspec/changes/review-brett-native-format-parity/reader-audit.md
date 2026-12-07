# Reader comparative audit and decision ledger

Pins: Brett 61cf21fa7f9a05f7031df5287e20b04741d9a7be; CBVault qualified
fa7e011a67ad0e2f4329be5a7e5723e273898a62 (registry 0.5.0 dependency
checkpoint). Isolated from concurrent ChessDB consolidation.

| Component (Brett paths) | Observed approach | Disposition |
| --- | --- | --- |
| cbh/mod.rs classic open | read entire CBH, build indexed headers, intern strings; optional lowercase cache | compare open + query cost and RSS; do not replace lazy CBVault startup with eager indexing |
| cbh/mod.rs names / EntityFile | CP1252 fallback / valid UTF-8 detection, name tree lookup with fallback | reproduce final-byte discrepancy; compare names and collation separately |
| cbh/mod.rs load / with_cbg_record | full tree load reads record; mmap fast streaming path | test both APIs; CBVault direct moves2 is distinct work |
| cbh/decoder and fast_index | independent reader with shared translation tables, streaming search | keep as oracle; qualify exact output/variations, special moves and unsupported modes before borrowing any technique |
| twocbh/mod.rs TwoCbhFile and TwoCbhLibrary | generation 0x26; up to 50M indexed slots, lazy paths for larger data | benchmark real and synthetic startup/lazy lookup; reject extrapolation to 0x22 |
| twocbh/accelerator.rs | derived 2LGD accelerators | defer until native index coverage, missing/stale behavior and costs qualified |
| twocbh fast index | standard-start optimized index stream; position scan also handles custom/960 | distinguish unsupported fast path from failed read |
| annotations | classic rich subset; modern sidecar does not implement native 2CBA | retain CBVault native coverage; do not replace complete paths with narrower projections |
| archive | cbvault-format 0.1.4 dependency | not an independent archive oracle |

The reported 90 name and 134 annotator discrepancies are upstream observations
on private data, not verified counts here. NameBuf dropped a legitimate final
CP1252 byte when incomplete UTF-8 had an ASCII-only valid prefix: original
Ji + ED + NUL decoded Ji in reusable path, while allocating text decoded Jií.
The regression failed before the one-line fix and passed afterwards. Test four
prefixes × all 256 final bytes, allocating and reused buffer, plus mapped and
positioned native DB and PGN output. Preserve valid UTF-8 and the documented
genuine incomplete UTF-8 rule. Credit Brett for identifying the discrepancy;
no upstream implementation code copied. Candidate only until performance gate.

Annotator is preserved by native metadata and GUI-tag PGN output in the
synthetic fixture. Default PGN intentionally omits it. Repeat 134 cases with
the same options; do not label all 134 reader defects.

## Comparison contract

Rows use physical record IDs, active game selection and explicit errors;
UTF-8 metadata hex, canonical king-to-rook UCI, ordered branch path and moves.
No PGN intermediate for native reader comparisons. Both engines use their own
native chess core. Search compares IDs and plies for the position after e4,
not internal hash numbers. Four-worker tree runs use bounded ordered batches.
Full-tree and mainline APIs may perform different work: Brett load builds
a Game, SAN, and annotation state; CBVault uses direct move words. Report this
difference; do not call their raw elapsed ratio a decoder-only speedup.
Header projection normalizes only absent/question-mark text. Source tags,
result conventions, date precision, analysis/deletion and record selection
differences must be classified, not silently reconciled. All mismatches remain
visible in counters. Native annotation inventory, exact FEN/start-state
comparison, lazy random entity projections, conversion throughput, allocator
counts and independent special-case corpus checks remain incomplete.

Baseline A and A2 are identical executable controls; B is candidate, R Brett.
Randomize paired execution, check deterministic output, preserve raw samples,
medians/p95, paired bootstrap intervals, RSS and source hashes. Five repetitions
are smoke only; 30+ for decisions, 100+ for p99. A/B non-regression requires
matched results and repeated measurements within measured A/A noise on each
qualified operation. No regression can be compensated by another improvement.
No numerical performance acceptance is asserted from this source audit.
