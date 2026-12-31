## Why
Issue #30 identified the MIT-era oschess-cb-bridge notice missing from separately distributed Rust crate archives despite its presence in the repository and compiled npm/WASM distribution.

## What Changes
- Carry the exact original MIT copyright and permission text, CBVault's own MIT license and third-party provenance notice in all four published Rust archives, and both the root and generated npm/WASM paths.
- Verify source copies and archive content, including a negative missing/altered-notice test; make publication reproduce the accepted archive.
- Document downstream source and compiled binary obligations and preserve the existing MIT-to-AGPL boundary.
- Synchronize the attribution-only patch versions at 0.10.1 and keep the same registry dependencies and MSRV.

## Impact
- Affected specs: cbvault
- Affected code: packaging and release verification only. No public API, decoder, parser, performance or data changes. No AGPL source reused.
