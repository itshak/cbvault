# GigaChess 0.2.0 upgrade: paired public benchmark evidence

Baseline: 7bed2910ba1c6e9e8eda086aa59ddbd334cbe8ff (GigaChess 0.1.10).
Candidate: 2e107a265397e1f4920fd95ef75244903668570f (GigaChess 0.2.0).
The isolated upgrade comparison does not include the subsequent local
training-question rendering fixes at 503416c.

- [Cross-platform CI](https://github.com/itshak/cbvault/actions/runs/46257566999): passed.
- [Public database benchmarks](https://github.com/itshak/cbvault/actions/runs/46257566990): all four jobs passed.
- [Public CTG benchmarks](https://github.com/itshak/cbvault/actions/runs/46257566915): passed.

All 176 paired configurations checked output equivalence. The figures
below use the geometric mean of baseline/candidate wall-time ratios,
giving each measured configuration equal weight. A win is strictly
greater than 1; no significance threshold is implied.

| Corpus | Configurations | Faster | Geomean speedup |
|---|---:|---:|---:|
| Extreme (10,000) | 44 | 43 | 1.305x |
| Rich (100,000) | 44 | 43 | 1.597x |
| Standard (1,000,000) | 44 | 40 | 1.691x |
| Scale (3,410,497) | 44 | 39 | 1.650x |
| Total | 176 | 165 | 1.553x |

## Scale corpus, mapped, four workers

| Workload | Baseline s | Candidate s | Ratio |
|---|---:|---:|---:|
| Classic verify | 4.3472 | 4.1013 | 1.060 |
| Native verify | 4.1495 | 3.8700 | 1.072 |
| Classic position search | 4.8324 | 4.4645 | 1.082 |
| Native position search | 4.4132 | 4.0186 | 1.098 |
| Classic PGN export | 16.6384 | 16.2929 | 1.021 |
| Native PGN export | 16.3043 | 15.7623 | 1.034 |

Random samples contain 2,048 reads in a fresh process, so the large
wall-time gains include initialization, not just steady-state request
latency. Peak RSS is generally similar despite Board shrinking from
144 to 96 bytes on Linux x86_64.

## Material regressions

Single-worker classic stream-keys:
- Standard mapped: 0.947x.
- Scale mapped: 12.7341 -> 13.9032 seconds (0.916x).
- Scale positioned: 19.8749 -> 20.8922 seconds (0.951x).

No claim of universal speedup. These are unresolved measured regressions;
a controlled rerun is appropriate before attributing them to a particular
kernel or cache behavior.

## CTG

Both revisions verified 85,834,993 entries, 87,463,673 decoded moves,
and all children, with zero damaged pages, invalid positions, unknown
moves, illegal moves, or missing children. Full verification wall time
158.936 -> 158.877 s. Median probe workload 0.318373 -> 0.163023 s,
p50 1182 -> 1122 ns, p95 1853 -> 1844 ns, p99 2094 -> 1994 ns.
The identical probe fingerprint is eb4269e23148c512. Full-workload
timings include initialization; individual probe latency is separate.

## Local Mac evidence reported by the owner’s agent

At 503416c, Criterion reported 5.7520 ms moves-only one thread (-20.77%
time), 5.6270 ms indexed one thread (-24.16%), 4.2662 ms indexed two
threads (-23.67%), and 268.80 ms single-thread annotated export (-16.18%).
The eight-worker export change was not statistically significant.
The local comparison methodology and raw reports have not been
independently reviewed on aiserver; do not combine these ratios with
the public paired aggregate.
