# Registry publication authentication

The four established CBVault packages (format, chess, library and CLI)
were published as 0.10.0 from `forceply/cbvault`, repository ID 1390974230,
using the owner-approved inherited organization `CARGO_REGISTRY_TOKEN`.
The former repository-level override was removed after it returned HTTP 403.
The previous Trusted Publishing registration did not follow the repository
transfer; the canonical registration is not configured. For future releases,
select the owner-approved authentication route explicitly; Trusted Publishing
requires valid registrations for all four crates under `forceply/cbvault`,
`release.yml`, environment `crates-io`. Preserve the environment restrictions.

A future first-time crate must use the existing Cargo registry
credential for its initial publication. Plan that bootstrap separately
if a release mixes configured and first-time crates; do not switch
the whole existing family to another authentication method silently.

The release workflow still requires the exact approved source/tag,
successful registry-only rehearsal, strict test suite, reproducible
package checks and independent registry archive verification.
The authentication default is not authorization to release a driver
whose upstream dependencies or native qualification are incomplete.

## npm package

CBVault npm publication uses the existing organization `NPM_TOKEN` secret,
not npm Trusted Publishing. The credential is available only to the actual
publication step in the protected `npm-registry` job, and is not used for
PRs, builds, packaging or external consumer qualification. Preserve the
manual, explicit `PUBLISH_NPM` release approval on the exact tag in
`forceply/cbvault` (repository ID 1390974230). The successful consumer
rehearsal must produce and install the same distributable archive for the
exact source revision. Verify its SHA-256 and package identity before upload,
then independently compare the published registry bytes. GitHub Actions
provenance uses a separate job identity (`id-token: write`), not npm Trusted
Publishing. A pre-existing version is accepted only if its bytes match.
