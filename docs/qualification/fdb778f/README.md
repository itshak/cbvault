# Canonical API qualification — fdb778f4fcb5f70c36a2b241f5f21710de17860f

All nine CI jobs passed, including six native platforms:
https://github.com/itshak/cbvault/actions/runs/47715444664

Both public paired jobs passed, 96 rows each:
https://github.com/itshak/cbvault/actions/runs/47715444599

Raw measurements and corpus fingerprints are retained in the compressed
JSON files. Exact ordered membership/count and mapped/positioned parity
passed. Median candidate/baseline ratios across the four format/mode
combinations:

| Workload | 25k | 100k |
|---|---:|---:|
| Typed material | 1.004 | 1.001 |
| Typed position | 1.035 | 0.992 |
| Typed whole word | 0.929 | 0.634 |
| Typed annotation OR material | 0.171 | 0.176 |
| CLI material | 0.667 | 0.849 |
| CLI metadata | 1.778 | 2.446 |
| CLI position | 1.024 | 1.207 |
| CLI combined | 1.055 | 1.281 |

The comparison is not a performance pass/fail threshold. Exact membership
passed; the CLI regressions require targeted optimization before release.
The original Material acceptance is not reopened. No licensed data included.
