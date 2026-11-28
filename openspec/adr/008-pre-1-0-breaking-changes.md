# ADR-008: Breaking changes before 1.0

- **Status:** Accepted
- **Date:** 2026-11-29
- **Decides:** API evolution and versioning before the first stable release
- **Applies to:** all cbvault workspace crates, public library APIs, CLI interfaces,
  and other cbvault-owned consumer contracts

---

## Context

cbvault is still at version 0.x. Its APIs and implementation boundaries are
being refined for correctness, performance and maintainability. Preserving
obsolete public interfaces at this stage would add complexity and make the
eventual stable API worse.

## Decision

**1. Breaking changes are explicitly allowed before 1.0.** Choose the best
current architecture and API. Backward compatibility is not an acceptance
criterion for 0.x API changes.

**2. Do not maintain backward compatibility layers before 1.0.** When replacing
an interface, remove the old interface in the same change. Do not introduce
or retain legacy aliases, deprecated forwarding wrappers, dual API paths,
compatibility flags, or adapters whose sole purpose is preserving an obsolete
cbvault contract. Update callers, examples, tests and documentation directly.
An interface that independently serves a current functional need may remain;
unchanged interfaces need not be broken for their own sake.

**3. Every breaking release must increment the minor version and reset the
patch version to zero.** For a released version `0.MINOR.PATCH`, the next
breaking release is `0.(MINOR+1).0`. For example:

- `0.1.4` → `0.2.0`
- `0.2.0` → `0.3.0`

Never publish a breaking change as a patch release. Set the correct target
version before releasing; multiple breaks accumulated in one unreleased
minor version may ship together in that version. Do not bump the minor for
every intermediate development commit. Keep the workspace package version,
published internal dependency requirements, lockfile, release tag and
release notes consistent.

**4. Make breaks explicit.** Describe the old and new contracts, why they
changed and how to migrate in the change proposal and changelog/release
notes. Update in-tree callers and tests in the same change; coordinate
downstream dependency and caller updates, including BlindBase when relevant.
Run the existing correctness and performance gates. This policy does not
waive any of them.

**5. Scope.** The policy concerns cbvault-owned APIs and contracts. It does
not permit regressions in supported ChessBase input formats, unsafe parsing,
incorrect output, or changes to the read-only source-data contract. It
expires at 1.0; stable API compatibility policy must be established before
that release.

## Consequences

- Prefer a single clean interface over old/new API variants retained only
  for compatibility.
- Breaking changes are not a reason to defer a justified architectural
  improvement during 0.x.
- Consumers migrate to the new minor version rather than relying on
  compatibility shims.
- A documentation-only adoption of this ADR is not itself a breaking
  release and does not require a version bump.
