# Freeze CBVault 0.6 and prepare contributor-ready publication

## Why

The unified ChessDB 0.4 foundation and native CBVault 0.6 implementation are the intended base for external contributions. Existing ADR-008 permits deliberate pre-1.0 breaks, but ordinary contributions should no longer accidentally reshape the API. Finish the release with a bounded performance remediation program and an explicit, enforceable contribution boundary.

## What changes

- Reconcile final qualification with the central finalize-unified-release-publication change.
- Restore native Date/Score performance, attribute other adverse cells, preserve CLI gains and produce a bounded exception ledger if needed.
- Freeze a manifest of the public API, feature/MSRV contract, CLI options/output, query semantics and downstream examples on the accepted 0.6 revision.
- Add contributor guide, PR checklist and machine-enforced compatibility gate; retain clean-room and read-only constraints.
- Stage and verify all four CBVault archives, including CLI; publication only after exact-revision independent acceptance and owner authorization.

## Capabilities

- New: cbvault-contributor-contract

## Impact

No proposed new public signatures, storage format change or compatibility wrappers. Intentional future breaking evolution requires a separate owner-approved minor release, consistent with ADR-008.
