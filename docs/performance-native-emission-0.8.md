# CBVault 0.8.0 native PGN export qualification

Baseline: published CBVault 0.7.0, `39bddee01a6045bf4784da4d42662327d44fe536`.
Registry-pinned runtime: `b723a1a16aa07cb4c1b81c658b8e167ce8d4e967`, with PgnVault Core =0.2.0 (registry SHA-256 `bb3c861ccdabf4176cfec5f976f4ea2afd76191c7d3e1e6bd4ebe69e9cf1ef96`).
The subsequent documentation-only commit does not modify runtime code, manifests, lockfile, fixtures or benchmark scripts.

Hosted [run 52000513049](https://github.com/itshak/cbvault/actions/runs/52000513049), Rust 1.97.1, Linux x86-64 and ARM64, same release build, actual file output, 1 warmup and 7 alternating interleaved pairs per cell. The 392 raw observations across 28 cells were independently recomputed (median, nearest-rank p95, paired geometric ratio and deterministic 5,000-resample bootstrap CI, CPU, RSS, game counts, errors, output SHA-256).

| Workload | x86-64 elapsed reduction | ARM64 elapsed reduction |
| --- | ---: | ---: |
| 1M CBH, 1 worker mapped | 23.43% | 27.65% |
| 1M CBH, 4 workers mapped | 21.66% | 25.22% |
| 1M 2CBH, 1 worker mapped | 25.59% | 32.89% |
| 1M 2CBH, 4 workers mapped | 25.59% | 28.83% |
| Primary geometric summary | **24.09% (1.32×)** | **28.70% (1.40×)** |
| Rich 100K six cells | 31.05–40.01% | 36.21–47.76% |

All eight primary cells satisfy the paired CI-supported ≥5% improvement threshold. All 28 cells exceed the no-regression gates: worst elapsed change −16.97%, worst p95 change −16.57%, peak RSS change at most +2.20%. Every export produced exactly the historical baseline bytes, expected game counts and zero failures. SHA-256 of exported 1M PGN: `b0142bc62c541615fbbc4bfca539155d083f73c7cea1966368da7f65eeca947a`; rich 100K: `60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c`.

Raw results JSON SHA-256:
- rich x86-64: `68987569b7e1a3377d675278da9c0d898097cd367741bcb6f07eb61ac8ccf619`
- rich ARM64: `4782c7fa1f7f800ea83291ced946638cb4669a28aba0b9ec92f631ca528e0d64`
- standard x86-64: `2f4bb341711ee9af070cacff1c5d92f49c65acbcb9d2057f2e7c78f5a0ae98d4`
- standard ARM64: `f529f6a7090b44a6b345fd0936f9c4672905090a945e8da752f49b595f23b39b`

The prior prototype result (run 51977347213, temporary git pin) is historical, not substituted for registry-pinned measurement. The scope is native PGN export, not search latency, universal format coverage, or importing PGN into ChessBase databases. CBVault remains read-only; PgnVault is independent and does not decode ChessBase binary records.
