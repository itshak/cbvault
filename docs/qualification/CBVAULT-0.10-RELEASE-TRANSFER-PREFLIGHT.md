# CBVault 0.10 owner release and transfer preflight

Status: **not authorized for publication or transfer**. This is preparation
only, not a release receipt. Public source repository currently
`itshak/cbvault`, ID **1390974230**; target `forceply/cbvault` did not exist
when checked on 2026-12-29. The candidate workspace and npm distribution
metadata intentionally identify the planned ForcePly canonical repository.
The separate owner-approved transfer must happen before release workflows
can publish 0.10.0; both native and npm workflows verify the target name
and preserved repository ID. Historic URLs retain GitHub redirects.

## Required order

1. Review the final immutable candidate, exact registry dependency hashes,
   native and portable 100K/1M exact-output and paired guard receipts, all
   hosted test jobs, four normalized native archives, MSRV/current external
   consumers and the exact npm archive installed on all six Node/browser
   runtime cells. No waived failure or claim beyond measured evidence.
2. Obtain separate explicit owner transfer and release approval. Transfer
   the repository (never recreate it) and verify unchanged ID, redirects,
   refs, issue/PR continuity and GitHub workflow permissions. Review branch
   and environment protection after transfer.
3. Verify crates.io trusted publishing owner/repository/workflow configuration
   for the four existing crates (or owner-approved token route). The repository
   currently has a CARGO_REGISTRY_TOKEN secret name and crates-io environment;
   no credentials were read and continued access after transfer is not assumed.
4. Configure the npm trusted publisher only after the final owner-approved
   transfer, exact package identity/name and workflow are verified, using
   `forceply/cbvault`, `npm-release.yml` and the owner-approved environment.
   Confirm registry name availability at that time; no placeholder package,
   trust setup or token upload has been performed. The npm source manifest
   remains private, while `pack-rehearsal.mjs` stages the exact distributable
   candidate and the workflow installs that one archive in every runtime.
5. Merge the approved exact qualified commit to main and tag v0.10.0 only
   after explicit authorization. Invoke the protected registry release
   with exact successful rehearsal ID and APPROVED_REVISION, in dependency
   order determined from Cargo metadata. Native fixture and WASM bridge
   crates are `publish=false`.
6. Invoke npm-release.yml only with explicit PUBLISH_NPM approval on that tag
   and exact successful portable rehearsal run. It verifies the approved
   repository ID/SHA and archive digest before the actual publish command.
   Use npm trusted publishing with provenance; no credential fallback is
   built into this workflow. Verify actual registry version/checksums before
   announcing either ecosystem update.
7. Update ForcePly website, repository metadata and downstream guides only
   after actual release; preserve contributor attribution and avoid claiming
   external consumer adoption without their own evidence.
