# CBVault 0.8.0 PGN qualification (in progress)

## Baselines and exact scope

- Published 0.7.0: commit 39bddee01a6045bf4784da4d42662327d44fe536.
- Unoptimized 0.8.0 registry-only candidate: dfb226ccc78dc26149a241899856701052f9ecdd.
- The published PgnVault 0.1.0 core and driver archives are pinned by checksum in Cargo.lock.
- Default ChessBase-style export compares exact bytes, not only mainline moves. Native canonical export is a separate new format profile; its optimization compares with the unoptimized canonical path, including exact loss diagnostics.
- Persisted ingest is new in 0.8.0. Compare LegacySplit and PgnVaultNative with the same durable destination and output, not an imaginary 0.7.0 persisted-ingest API.
- The original 25k native fixture is pinned in native-manifest.json. The initial measurement used the exact 0.7.0 ChessBase output as PGN input; every range and every reopened output byte matched. Four paired samples, diagnostic only, aiserver Linux x86-64, Rust 1.97.1, warm file cache.

## Initial diagnostic (before owned canonical export optimization)

| Workload | Previous | Current | Ratio |
|---|---:|---:|---:|
| PGN range splitting, 0.7 vs native Scanner | 27.14 ms | 10.93 ms | 2.48x |
| 0.8 token-aware legacy vs native Scanner | 47.53 ms | 10.93 ms | 4.35x |
| 0.8 durable ingest, legacy vs native | 4300.63 ms | 4246.28 ms | 1.013x |

The durable-ingest improvement is inconclusive (paired bootstrap interval 0.995–1.062). Do not present the scanner speedup as an end-to-end ingest/export speedup. All eight default export cells reproduce the published byte hash, but several feature-enabled export cells are slower on this small diagnostic. Require larger paired measurements including the default-feature build before claiming regression closure.

[Raw diagnostic results](cbvault-080-pgn-smoke-preoptimization.json).

## Release gate

The 100k x86-64 / ARM64 and 1M x86-64 benchmark jobs will compare exact native output and canonical bytes for each worker configuration; the 1M run excludes durable ingest due to its independently qualified resource envelope. No release assertion or changelog performance claim is made until the final artifacts are reviewed.

## Final historical baseline (owner postponed 0.8.0)

The paired workflow [51780804532](https://github.com/itshak/cbvault/actions/runs/51780804532) succeeded on all three jobs: rich 100k x64/ARM64 and standard 1M x64. Independent recomputation verified 41 equal-output cells, all raw medians and canonical-loss diagnostics. CI [51780804530](https://github.com/itshak/cbvault/actions/runs/51780804530) passed 10/10 and registry-only rehearsal [51780804512](https://github.com/itshak/cbvault/actions/runs/51780804512) passed including the opt-in feature. Scope is frozen historical evidence, not release authorization.

| Workload | 100k x64 | 100k ARM64 | 1M x64 |
|---|---:|---:|---:|
| 0.7 vs 0.8 default export, all 8 median ratio geomean | 1.002x | 0.997x | 0.993x |
| 0.7 vs 0.8 feature-enabled ChessBase output, geomean | 0.997x | 1.002x | 0.992x |
| 0.7 native splitter vs PgnVault scanner (same exact ranges) | 1.258x | 0.922x | 2.429x |
| 0.8 legacy vs PgnVault durable ingest, identical reopened bytes | 1.006x | 1.000x | not measured |
| Initial vs clone-reduced canonical export, individual median ratios | 1.000–1.002x | 1.000–1.008x | 0.985–1.001x |

These results support the owner's decision: default export is effectively unchanged, the scanner speedup is corpus/platform-dependent, and removing copies does not materially improve large canonical exports. Do not infer a generic PGN-export speed claim from the scan or small local smoke. The next effort should target the actual native walk/serialization hot path, with exact previous-output parity.

Raw hosted receipts, local optimized smoke, registry rehearsal, and independent hash/count summary are retained in [pgn-baseline-20261225](pgn-baseline-20261225/). This branch remains unpublished.
