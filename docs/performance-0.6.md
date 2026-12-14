# CBVault 0.6.0 performance evidence

## Published 0.5.0 → 0.6.0 CLI search

Exact source tags: [0.5.0](https://github.com/itshak/cbvault/tree/fa7e011a67ad0e2f4329be5a7e5723e273898a62) and [0.6.0](https://github.com/itshak/cbvault/tree/1833ee88e2c6ceab53e8ad470e2fe2abadc0e4a9). The [four-job hosted run](https://github.com/itshak/cbvault/actions/runs/49188878201) used isolated locked release builds, generated checksum-verified 25k and 100k corpora, both native formats, both I/O modes, four search workloads, two seeds and 30 repetitions. The harness randomizes A/A2/B order, requires exact ordered ID parity, and calculates a median paired latency ratio per configuration with a bootstrap 95% interval. The summary below gives equal weight to each configuration, not a traffic-weighted application speedup.

| Workload | Median reduction | Range | Configurations faster |
|---|---:|---:|---:|
| Combined | 36.06% | 30.57–38.66% | 16/16 |
| Position | 24.28% | 18.36–26.07% | 16/16 |
| Metadata | 23.70% | 7.19–46.41% | 16/16 |
| Material | 6.48% | 1.89–14.29% | 16/16 |

All 64 measured configurations were faster; the median paired ratio was 0.757229 (24.28% lower latency), with zero adverse timing flags. Two A/A timing intervals and two A/A RSS intervals excluded unity; the complete control results remain in the artifacts. No causal assertion about the source of RSS change is made.

### Resource trade-offs and CI status

All four jobs completed the measurements but failed the strict RSS gate: 47 of 64 configurations had an adverse peak-RSS interval. No timing flag or ordered-ID mismatch caused the red status. Median relative peak RSS increased 1.31%; median absolute change was +185 KiB. Maximum relative increase was 7.30% (+308 KiB median absolute change in that configuration); maximum absolute increase was +354 KiB (4.42% paired ratio). Relative and absolute maxima are different configurations. These are process peak-memory measurements on the stated workloads, not retained explorer memory or a universal memory bound.

### Raw evidence

The original workflow status and reports remain unmodified. Each artifact contains the arms, locks, corpus checksums, environment, binary hashes, samples and gate flags. Report SHA-256 checksums:

| Artifact | cli.json SHA-256 |
|---|---|
| published-pair-rich-19471 | `caae52afa646b8ffca5d89200bea96de5060d9bf070ec7eb98d553da0b9a06e6` |
| published-pair-rich-4824 | `7b8243038b82620158a76ec8e89abe3aea9c646ac65390b58429a563644e15a2` |
| published-pair-smoke-19471 | `33cc249c8694ceba0e742ab0fc9e9a43b33b396f88ef91f9601492147e5f5824` |
| published-pair-smoke-4824 | `5525f266a962a5e48464d1bc7e04b3d5926e6b7fee87348be7f8df3497c2a7ac` |

## Other 0.6 measurements (different comparisons)

- [Prepared explorer run 49159584490](https://github.com/itshak/cbvault/actions/runs/49159584490): ordinary versus prepared sequences within development source 0146b1b; one-million-game mapped selective sequences 6.98–7.06× faster including setup and disposal. Dense mapped sequences 2.53–3.79×. Not a direct comparison with 0.5.0.
- [Final Score recovery run 49181424905](https://github.com/itshak/cbvault/actions/runs/49181424905): final performance source 53db757c against engineering baseline aefa31f; classic Score 48.9–68.3% lower median latency, modern Score roughly unchanged with four adverse timing cells.
- [Earlier native/CLI qualification 49180810882](https://github.com/itshak/cbvault/actions/runs/49180810882): near-final development source d730ef5, multiple earlier baselines. Includes small native random retrieval and RSS trade-offs; not a full final published-version native microbenchmark.

For known limitations and API migration see [release-0.6.md](release-0.6.md).
