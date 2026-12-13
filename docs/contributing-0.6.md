# Contributing to the unified CBVault 0.6 release

**Status: proposed contributor contract; not yet the accepted release baseline.**
The final maintainer-approved commit and published archive identities will be recorded here before the 0.6 contributor handoff. Until then, coordinate against the release integration candidate rather than assuming main or the registry exposes the new API.

## What belongs where

| Area | Owning project |
|---|---|
| Native CBH/2CBH/CTG/archive decoding, header access, native planner and CLI | CBVault |
| Universal database API, capability and query semantics, reusable optional execution | ChessDB / ChessDB Exec |
| Chess rules, Board96, moves2, SAN/FEN | GigaChess |
| Cross-driver golden checks | ChessDB Conformance |

Start with the smallest driver-specific change. If a new shared primitive is actually needed, propose it upstream rather than introducing a second contract or chess core. Preserve direct binary processing, read-only source data and documented error/coverage semantics.

## API expectations

Routine 0.6 contributions must preserve accepted public items, signatures, trait implementations, feature combinations, MSRV, query semantics, CLI flags and machine-readable output. Additive improvements are welcome if existing consumers still compile and behave correctly. A new required trait item, tightened type bound or changed error behavior can be breaking. No routine PR may redefine the shared API. Deliberate future breaking changes remain possible under ADR-008 through a separate owner-approved minor-release OpenSpec proposal. Do not add compatibility shims for obsolete pre-0.6 APIs.

## First contribution

1. Read CONTRIBUTING.md, AGENTS.md, docs/provenance.md and the relevant format spec. Read the active OpenSpec change; propose a new scoped change if needed.
2. Fork and branch from the maintainer-designated accepted 0.6 base after release; before release coordinate the target with the maintainer. Do not work on release tags.
3. Build and test using Rust 1.88 or later, with generated fixtures. Run:
   - cargo fmt --all -- --check
   - cargo test --locked --workspace --all-features
   - cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
   - openspec validate <change-id> --strict (for a new change)
4. For a format feature, attach an original generated fixture and provenance. Never upload proprietary databases or private exports. Preserve unknown values and typed errors; do not guess unsupported layouts.
5. For hot paths, provide a reproducible same-runner paired workload and ordered output/semantic parity; maintainers can dispatch the appropriate hosted benchmark. Existing performance gates are not loosened by a release-specific owner exception.
6. Document any observable behavior, limitations and affected consumers. Use the PR template.

## Release and contribution gate

The final 0.6 baseline requires a public API/CLI inventory, external consumer compatibility tests, feature/MSRV qualification, semantic tests and maintainer-required CI. The checks must work for forks without registry secrets or private datasets. This guide alone is not proof that those gates have been implemented. Publication and protected-branch settings remain maintainer-controlled.

### Required checks proposed for maintainer approval

- Contract policy, public API, external consumer and CLI contract jobs in
  contributor-contract.yml; normal correctness CI including platform, MSRV and
  generated fixtures; relevant maintainer-dispatched native performance gates.
- The contract compares a pinned, immutable baseline using cargo-semver-checks
  0.52.0 and rustdoc JSON from Rust 1.100.0; consumer/MSRV checks independently
  use Rust 1.88. The complete machine-readable item inventories are uploaded.
- Negative controls execute only in disposable worktrees in release CI. They
  must reject actual incompatible changes for the expected diagnostic, not
  merely fail to build for an unrelated reason.
- Ordinary PRs must not change baseline/check definitions. Any policy change
  requires separate maintainer review. Before enabling required checks, freeze
  the independently accepted baseline and qualify the workflow from an isolated
  contributor checkout. No repository rules or permissions are changed here.
- The provisional baseline is for pre-freeze testing only. A green comparison
  against it does not constitute final release acceptance.

Run the external consumer locally (requires a public checkout and Rust 1.88):

    python3 scripts/contributor-contract/consumer.py --source . --fixture-source scripts/contributor-contract/consumer.rs

Before publication this is explicitly a source-based check, not proof of a
registry-only consumer. See [public contract](public-contract-0.6.md).
