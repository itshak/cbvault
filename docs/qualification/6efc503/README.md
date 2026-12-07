# Scalar metadata optimization receipt

Exact source: 6efc5033b9063931392d1910e0848fba86b9e304.
[All nine CI jobs passed](https://github.com/itshak/cbvault/actions/runs/47775737818).
[Both benchmark tiers passed](https://github.com/itshak/cbvault/actions/runs/47775737900):
192 exact ordered membership/count rows and mapped/positioned equivalence.

Median candidate/baseline latency ratios over four format/mode combinations:

| Case | 25k | 100k |
|---|---:|---:|
| Typed metadata | 0.410 | 0.464 |
| Typed Material | 1.038 | 1.004 |
| Typed Position | 1.022 | 0.972 |
| Typed whole word | 0.912 | 0.636 |
| Typed annotation OR Material | 0.155 | 0.175 |
| CLI metadata | 1.039 | 1.126 |
| CLI Material | 0.736 | 0.861 |
| CLI Position | 1.195 | 1.250 |
| CLI combined | 1.195 | 1.294 |

The scalar path uses ChessDB's CompiledMetadata with direct native header
facts, not a second expression evaluator. The CLI Position/combined performance
regressions remain; do not claim universal performance parity.
