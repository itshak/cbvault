## Why
Direct logical conversion must not serialize and reparse PGN. Existing query facts omit language and native symbol slots.

## What Changes
Expose cancellable native variation traversal and resolved raw annotation facts; retain native errors and unresolved attachments.

## Capabilities
### New Capabilities
- `direct-record-facts`: borrowed native conversion facts.

### Modified Capabilities
None.

## Impact
Candidate 0.5.1; no new format or query vocabulary.
