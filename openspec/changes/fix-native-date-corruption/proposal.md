## Why
Independent pre-publication review found that the shared native date view
normalizes corrupt packed months into absent components.

## What Changes
Preserve all nonzero native date components for shared calendar validation.
Preserve underlying error sources in NativeQueryError.

## Capabilities
### New Capabilities
- `native-date-integrity`: distinguish unknown dates from malformed native data.

### Modified Capabilities
None.

## Impact
Existing valid dates remain unchanged. Needed corrupt date facts are errors,
including under presence and negated predicates. No publication authorization.
