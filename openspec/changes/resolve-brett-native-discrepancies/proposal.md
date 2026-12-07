# Resolve Brett native reader and writer discrepancies

## Why
PR #18 established an independent pinned Brett baseline and identified an
actual CP1252 name-decoding defect, 276/25,000 modern full-tree differences,
three modern writer read-back failures, and classic entity-tree inconsistencies.
Agreement alone is not an oracle. The first comparison covered selected
projections and five repetitions, not complete semantic or performance
qualification. Close these findings, retain permanent reproducible evidence,
and qualify corrections without changing the production read-only policy.

## Scope
- Recover review-brett-native-format-parity and its immutable evidence.
- Classify every observed mismatch using exact source bytes, independent
  expected records and reproducible minimal fixtures; correct whichever
  component is demonstrably wrong (CBVault, Brett, or comparison harness).
- Verify complete native annotation, start-state, entity and lifecycle coverage,
  decoder/search/transfer work equivalence, and non-regression.
- Investigate writer failures and experimentally validate proposed corrections
  on disposable data; no production writer implementation or release.
- Involve the independent local agent with licensed actual ChessBase databases
  and application access when public fixtures cannot settle the question.
- Coordinate upstream issues and MIT attribution, not blind code import.

## Impact
Affected specs: brett-format-qualification. Existing proposal
create-native-chessbase-databases remains separate and unapproved. No merge,
archive, publication, or partial writer exposure before owner acceptance.
