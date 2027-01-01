## Why
CBVault 0.10.0 already qualified reader and annotation fidelity and uses the checked PgnVault output layer. Its native `.2lgd` and `.2lcd` auxiliary members are recognized, but their full semantics are not yet established. The source's presence labels are not evidence that either file is an exact query index. Investigate whether a separately qualified read-only path would improve useful workloads, without repeating the completed reader-parity initiative.

## What Changes
- Establish the roles, supported variants, consistency conditions and limitations of these two auxiliary members using admissible evidence and isolated external oracles.
- Compare independently derived membership/order with the authoritative existing typed scan; prototype an optional acceleration path only if independently proven safe and useful.
- Preserve existing public API, exact results, read-only behavior, and fallback semantics. No production decoder, new dependency, performance claim, or release is authorized by this proposal alone.

## Impact
A bounded research and qualification proposal for the `cbvault` capability. No source-format writes, redistribution, protected-format implementation reuse, or private data in hosted CI. If neither member supports an admitted useful acceleration, record the negative conclusion and stop.
