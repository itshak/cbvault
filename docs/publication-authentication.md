# Registry publication authentication

The four established CBVault packages (format, chess, core and CLI)
use the configured crates.io Trusted Publishing registrations for
itshak/cbvault, release.yml, environment crates-io. Select the trusted
authentication mode for the established family. The maintainer has
removed required deployment reviews; preserve the environment and
its branch restrictions.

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
