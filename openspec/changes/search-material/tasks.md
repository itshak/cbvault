# Tasks

## 1. Implementation and verification

- [x] 1.1 `MaterialQuery`, its validation and the compiled predicate (`query/material.rs`).
- [x] 1.2 A `Predicate` trait and a generic window `Tracker`; the replay stage follows the "Position" and "Material" pages together.
- [x] 1.3 Text parsers and `cbvault search` options.
- [x] 1.4 Unit tests per box, classic and 2CBH integration tests, CLI test, benchmark entries.
- [x] 1.5 ChessBase measurements on Mega Database 2026 recorded in `docs/search.md`; provenance and changelog.

## 2. Maintainer acceptance (ADR-009)

- [x] 2.1 Correct adjacent-file backward pawn geometry, mode validation, colour swapping and parser duplicates.
- [x] 2.2 Add independent coordinate oracle for generated pawn masks, targeted regressions and early-stop correction.
- [x] 2.3 Cross-generation temporal/special-move, scope, cancellation and corruption regressions.
- [x] 2.4 Public CI and paired native performance against 0.4.0 and contributor head; resolve measured position-only and passed-pawn regressions.
- [x] 2.4a Exact public backward-pawn delta witnesses and optimized-vs-corrected parity.
- [x] 2.4b Million-game scale screen and extended independent material oracle.
- [x] 2.5 Private independent membership oracle and ChessBase discrepancy accounting for 97128f5 (owner-supplied local agent acceptance summary; sampled underpromotion/backward witnesses documented).
- [x] 2.5a Final optimized private membership and paired performance equivalence against accepted correction (252ea14, owner-supplied final local receipt; 12/12 parity, 82/82 oracle, 72/72 paired configurations).
- [ ] 2.6 Owner approval of API and release integration (separate from qualification).
