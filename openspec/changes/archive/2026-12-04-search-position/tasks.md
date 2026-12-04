# Tasks

## 1. Implement

- [x] 1.1 `PositionQuery`, `Fragment`, `Man`; validation and the `Sacrifice` refusal
- [x] 1.2 Bitboard compilation per orientation (vertical a↔h, horizontal 1↔8 with colours swapped, both)
- [x] 1.3 One replay for endings and fragment, main line by default, optional variations, with early stop
- [x] 1.4 `parse_fragment` and the `cbvault search` options

## 2. Tests

- [x] 2.1 Each board, jokers, mirrors, First/Length/Last, combinations with names and endings, on a classic and a 2CBH fixture; thread-count invariance
- [x] 2.2 A fragment standing only in a variation does not match by default; opt-in matches with branch-local state
- [x] 2.3 Refusals and cancellation
- [x] 2.4 CLI options and bad options
- [x] 2.6 Review follow-up: 2CBH variation, both mirrors, a set-up start (Black to move, move 10), Length up to Last, Look for / Exclude on one square, a corrupt move right after Last, and an exhaustive square-by-square gigachess reference (every man on every square, plus 2,000 pseudo-random combinations)
- [x] 2.5 Spot checks against ChessBase on Mega Database 2026 (counts in `docs/search.md`): mirror axes, "Or" and the start position agree; historical observations superseded by the canonical contract and exact membership audits in section 5

## 3. Measurements

- [x] 3.1 Fixture gates: the ending stage before and after, and the position stage
- [x] 3.2 Whole-database report on Mega Database 2026 (2CBH), 1 and 10 threads

## 4. Documentation

- [x] 4.1 `docs/search.md`, README, CHANGELOG, provenance row

## 5. Maintainer integration acceptance

- [x] 5.1 Evaluate the validated start board before decoding moves; retain ending-only behavior.
- [x] 5.2 Expose an explicit strict move window (subsequently superseded by canonical bounded `First..=Last` semantics in 5.6 / ADR-009).
- [x] 5.3 Add corrupt-first-move, strict-window and ordered visit/page regression cases, and run position tests in positioned-read CI.
- [x] 5.4 Cross-platform CI on the integrated candidate (8/8 jobs green on `dd53dfd`; re-verified on final head).
- [x] 5.5 Independent licensed ChessBase exact-membership comparisons, record-kind and replay-failure adjudication, Length/mirror semantics.
- [x] 5.6 Final release acceptance (canonical bounded window, `MoveNumbering`, `RecordScope`, `include_variations`, strengthened 1,213-record stratified Gate A 22/22 PASS, hardened exact-discrepancy-identity 66-check Gate B across all 11 Mega 2026 cases, paired Mega 2026 benchmarks, ADR-009, `docs/search-validation.md`, and standalone GigaChess issue draft).
- [x] 5.7 Add generated special-move, strict oracle, Chess960, corrupt-alternative, and cross-generation CBH/2CBH synthetic regression tests (custom FEN, Black-to-move, analysis/missing metadata, mirror-switch, nested/sibling variations, null-move combinations).
- [x] 5.8 Add public native corpus position diagnostics and private acceptance runbook.
- [x] 5.9 Prepare complete local discrepancy capture, independent python-chess oracle, controlled PGN and record adjudication tooling.
- [x] 5.10 Verify independent ChessBase exports, controlled cases and all disputed memberships before merge.
- [x] 5.11 Verify public cross-generation ordered fragment memberships, independent PGN matcher (44 case/format checks), full 25,000-game exact-key oracle (24 configurations) and public audit tooling.
- [x] 5.12 Run synthetic external-ID, divergent-export, and Gate B exact-discrepancy-identity negative controls in CI (`test-query-private-acceptance.py` 9/9 PASS, `test-position-audit.py` PASS).

- [x] 5.13 Revalidate against published GigaChess 0.3.1: 8/8 hosted jobs, 40/40 server position tests, private Gate A 22/22, Gate B 66/66, whole-database verification zero failures, exact-membership paired upgrade measurements. PR #12 merged at eb3e8a3.
