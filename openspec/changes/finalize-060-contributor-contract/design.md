# CBVault 0.6 contributor contract design

## Baseline and scope

Starting revision 35092e52d84cd56a3a60df6f1793c124e182b746. Compare against aefa31fd2343219eafd315f73eef0c92af0587a2 and historical e98d8c510040808ef33489167b572e164fb43d42. Do not freeze an unqualified candidate as a release. Use the final independently accepted 0.6 revision as the immutable ordinary-PR baseline, then tag the exact publication source. Compare any pre-freeze changes against the current candidate; owner approves necessary API corrections explicitly.

## Performance closure

Central change controls two bounded remediation rounds. 49146434547: 256 CLI cells, 131 RSS flags, no adverse timing flags. 49146436120: 160 native cells, 85 latency flags, 34 allocation-count and 32 allocation-byte flags. Restore specialized Date/Score page paths with canonical semantics; preserve flat Elo, replay, compact IDs and material gains. Compare all ordinary and prepared operations, mapped and positioned; check 0.47x dense positioned prepared scenario and avoid unbounded memory. Reconcile original CR and OPT inventory, provenance and archives. Revert losing optional changes if simpler. No exception for semantic loss. All performance exceptions require independent review and explicit owner approval with exact evidence and follow-up. Do not change gates or call failed runs green.

## API freeze and checks

Inventory every public item/re-export of cbvault-format, cbvault-chess and cbvault, all documented feature combinations, traits (including associated types, bounds and downstream implementations), error variants/exhaustiveness, iterator/borrow lifetimes, canonical record/coverage semantics and CLI flags, exit behavior and machine-readable output. Record intentionally experimental profiles and unsupported capabilities accurately; experimental does not mean routine PRs may silently break them. Do not promise binary ABI stability for Rust.

Use pinned public API comparison tooling (e.g. cargo-semver-checks with a compatible toolchain and explicit baseline root or published archive) across supported features; before choosing tooling prove negative controls (removed re-export, tightened bound, trait break) fail. Supplement tooling with external compile fixtures for published entry points and shared Board96/ChessDB identity; exercise read, metadata/position/material/annotation queries, prepared handles, archive error rollback, CTG, CLI JSON and error behavior. Verify on Rust 1.88 and current stable, actual published dependency graph and supported platform matrix. Add behavioral fixtures for unknown/missing facts, ordering, pagination, stale cursors and cancellation. Do not rely on API diff alone; compile tests alone do not detect all API changes.

Run the checks on pull_request against protected baseline, using read-only permissions, synthetic/approved public fixtures and no private credentials. Pin tool/action versions; do not use pull_request_target to execute contributor code. Keep private gold validation maintainer-only. Test clean external fork workflow and negative controls. Maintainer verifies repository rulesets/required status contexts, owner review for public contract and shared-dependency changes, no automatic publication. PR checks must not need access to a private candidate repository; before release use a documented public or authorized maintainer staging path, after release use registry-only packages. Confirm publication policy and grant contributor access only as authorized.

## Extensibility

CBVault owns physical formats, decoders and native execution. ChessDB owns universal contracts and optional shared execution; GigaChess owns Board96/moves2 and chess rules. Route proposed shared changes upstream before driver adoption. Additive extensions must preserve old callers and behavior (adding a required trait method is not additive). Do not add a second chess core, duplicated generic API, legacy wrapper or undocumented capability. ADR-008 remains valid for separately authorized future minor releases, never ordinary 0.6 maintenance. Keep public API and CLI migration guide updated and use a frozen consumer fixture from the final release.

## Packaging

All four archive identities must match the final source: format, chess, library, CLI. Verify exact registry-only external install/run of CLI plus external library consumer; no fixture archive. Retain owner-controlled dependency-ordered publication and verified receipts.
