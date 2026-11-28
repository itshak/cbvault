# CTG V4 acceptance and native-only verification experiment

## Validated integration baseline

Revision `a68bffd78d088b762371503280d6d0ab39d5ff07` on
`integration/ctg-v4-acceptance` passed all six cross-platform CI jobs
(run 46193377955), the public whole-book acceptance (46193377960),
paired CTG benchmarks (46193377905) and smoke/standard CBH/2CBH
benchmarks (46193377909).

The public CTG acceptance verified 85,834,993 positions and 87,463,673
fixed moves, all children present, no unknown/overflow/illegal moves,
key mismatches, damage or duplicate keys. All 1,938,035 CTB leaves and
CTO page references agreed. Raw and decoded streams in both reading
modes matched the independent physical traversal fingerprint.

Paired CTG benchmark versus local-validation revision 6128641, four
workers, deterministic probe workload, median of three measured runs:

| Metric | Baseline | V4 integration |
| --- | ---: | ---: |
| Index open, s | 2.404391 | 2.331778 |
| Probe workload, s | 0.353130 | 0.317102 |
| p50, ns | 1084 | 940 |
| p95, ns | 1903 | 1681 |
| p99, ns | 2111 | 1871 |

CBH/2CBH paired speedup versus the established database baseline
4bdcb5b (higher is faster):

| Workload | Smoke | Standard |
| --- | ---: | ---: |
| CBH verify | 1.0104 | 0.9982 |
| CBH PGN | 1.0437 | 0.9809 |
| 2CBH verify | 1.0946 | 1.0039 |
| 2CBH PGN | 1.1270 | 1.0249 |

## Native-only verification experiment

`NativeBook::verify(children)` and `book verify --native-only` are
explicit alternatives to constructing a scan index. They first require
CTB leaf coverage and unique page references. Each physical key must
have exactly one occupied candidate, pointing to its own page. This
excludes cross-page duplicate keys; same-page duplicates are counted
by sorting borrowed key slices in a page-bounded array. The child
existence check uses a transient mapped or buffered CTO slot table and
compares exact keys, including the pawnless normalization candidates.
No per-position index is allocated. The positioned path still requires
memory proportional to CTO slots, not constant memory overall.

The existing scan verifier remains available for missing, unsupported
or damaged native companions and reports structural errors independently.
The native-only path returns an error for inconsistent native routing
instead of silently substituting an index. It does not repair sources.

Local release regression tests: 12 native/validation tests and 8 CTG
regressions passed. Strict local Clippy passed. V4 native-only verification
in mapped and positioned modes matched the earlier scan report: 5,599
keys, 3,142 fixed moves/children, 467 overflow markers, 121 CTB leaves,
zero unknown/illegal bytes, missing children, duplicate keys or damage.
The explicit overflow policy accepted the book; fully_decoded remained
false.

Public scale performance and memory gates are pending. The experiment
alternates scan/native order, comparing exact verification counters,
wall time and peak RSS in mapped full-child verification and positioned
verification without child probes. No proprietary data is included.


## Completed public scale benchmark (46195749960)

All verification counters matched. Mapped child verification: 159.150 s
scan versus 130.850 s native-only (1.216x); peak RSS 8,432,472 versus
7,786,000 KiB (mapped pages included). Positioned verification without
children: 70.573 s versus 72.312 s (0.976x), peak RSS 680,018 versus
32,824 KiB (20.7x reduction). Retained native verification for the 0.3
integration, with scan verification available for damaged companions.
