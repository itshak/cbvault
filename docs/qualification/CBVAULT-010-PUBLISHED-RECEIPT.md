# CBVault 0.10.0 published release receipt

Published source: [63b1d7c](https://github.com/forceply/cbvault/commit/63b1d7c1b9552ed0c74fdff50fb1fb4a0f4a423b), immutable v0.10.0 tag, repository ID 1390974230 preserved through transfer.

## Release qualification

- [Native CI](https://github.com/forceply/cbvault/actions/runs/52602549216): 10/10 green on exact released revision, including Apple Silicon and Intel macOS, ARM64/x86-64 Linux and Windows, Rust 1.88, fuzz and guards.
- [Contributor contract](https://github.com/forceply/cbvault/actions/runs/52602549163): four actual gates passed, PR-only policy intentionally skipped on main. Includes four negative controls and 21 CLI observations. Tulio Vianna's [PR #28](https://github.com/forceply/cbvault/pull/28) and [PR #29](https://github.com/forceply/cbvault/pull/29) preserve original commit authorship.
- [Registry rehearsal](https://github.com/forceply/cbvault/actions/runs/52596933110): exact archives and external consumers at Rust 1.88.0 and 1.97.1; exact released archive bytes reproduced.
- [Installed portable archive consumers](https://github.com/forceply/cbvault/actions/runs/52596935767): Node 20/22/24, Chromium, Firefox and WebKit.
- [Native paired guardrails](https://github.com/forceply/cbvault/actions/runs/52596938496): 28 native export cells × 7 pairs, every game count, byte length and SHA-256 equal to published 0.9.1, zero export failures. A further 28 manoeuvre cells × 7 pairs preserved ordered ID digests, matched counts and replay counts relative to the original contribution.
- [100K rich](https://github.com/forceply/cbvault/actions/runs/52596943655) and [1M standard](https://github.com/forceply/cbvault/actions/runs/52596948998) public corpus portable/native parity on x86-64 and ARM64, both formats.

## Measured boundaries

Compared with published 0.9.1, the four primary 1M native export cells had geometric latency increases of 2.60% on x86-64 and 2.96% on ARM64. Maximum cell geometric slowdown was 4.88%, maximum median peak RSS increase 0.68%; two ARM64 p95 cells increased 5.36% and 5.51%. These are measured tradeoffs, not a native export speedup claim. Million-game dense retain-one manoeuvre RSS decreased approximately 5.5% for classic CBH.

Node 24.13.0 portable 1M full PGN export took 28.85–54.13 s in the measured Linux environments; process RSS was approximately 212–226 MiB. Portable and native output hashes agreed for all eight architecture/format/tier combinations. Neither the Node result nor the browser smoke tests establishes 1M mobile-browser performance. Native CTG/archive APIs and full native query grammar are outside the portable scope.

## Post-publication external consumer

A fresh consumer resolved exclusively from the public registry on Rust 1.88.0.
The external contract compiled and ran on independent generated classic CBH
and modern 2CBH fixtures (256 slots each), exercising metadata, position,
material, annotation, opening and ordered scan queries and playable records.
The resolved graph contained exactly one registry identity each for CBVault
0.10.0, cbvault-chess 0.10.0, cbvault-format 0.10.0, ChessDB/ChessDB Exec 0.5.0,
GigaChess 0.6.1 and PgnVault Core 0.4.1. No workspace paths, Git sources,
CBVault fixture or WASM build crates were present. The published npm manifest
declares no runtime, optional or peer dependencies, supports Node >=20,
and exposes the browser, Node and worker entry points.

## Published immutable artifacts

All four [crates.io](https://crates.io/crates/cbvault/0.10.0) entries are non-yanked, Rust 1.88 MSRV. Independently downloaded registry archives matched rehearsal bytes and sparse-index hashes:

| Package | SHA-256 |
|---|---|
| cbvault-format 0.10.0 | `4d1c5ac49f08620bd202130da40d4562bc919bc82371f1700c450172c8bd6c76` |
| cbvault-chess 0.10.0 | `2172252f5400b23cde6b5919e22b9f153b37cebdc78ac95314ffaefde0419182` |
| cbvault 0.10.0 | `3ddc2d883598e2dc094142999ae44b6792f11a7e57027fcf7112e0d2a81dd966` |
| cbvault-cli 0.10.0 | `7845df31b1d01b5ba5a3fb2c6d2e43585f25986c9c1ffaf902b0608e1f976eb4` |
| npm cbvault 0.10.0 | `456dbc795ad2863004b6cce161091c03888e14869be40025a7fd820483409502` |

Rust publication: [52608146283](https://github.com/forceply/cbvault/actions/runs/52608146283). npm publication: [52602614829](https://github.com/forceply/cbvault/actions/runs/52602614829), exact consumer-tested archive, authentic [SLSA registry attestation](https://registry.npmjs.org/-/npm/v1/attestations/cbvault@0.10.0). The npm attestation identifies the isolated inaugural publication workflow commit `740bb188` (preserved at non-release tag `archive/npm-0.10.0-bootstrap`), which verifies and uploads the exact release-qualified tarball rather than a rebuilt artifact. It does not attest that the workflow commit is identical to the runtime release tag.

[GitHub release and changelog](https://github.com/forceply/cbvault/releases/tag/v0.10.0) · [npm](https://www.npmjs.com/package/cbvault/v/0.10.0)
