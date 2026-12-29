# Portable development evidence (not release qualification)

Public admitted 25,000-game Lichess CC0/maintainer-original corpus, both
native families, validated through the pinned archive SHA-256
`e876bcdf98527f254ca4c4f6e0562a1ac0a0c9b7fc892f7c4783ff35ff0c7e04`.
Every record was exported; both output digests matched the historical native
gold exactly (`6e6eb235825d0d44891765b173333afeb48048a65b83cc3097ef66a168f13995`).
No private databases or restricted comparator source were accessed.

- `direct-node.jsonl`: release WASM at 1e7da6b, synchronous Node host, both
  families sequentially in one process. The second process RSS is cumulative.
- `worker-node-isolated.jsonl`: same release WASM code with development
  dedicated Node Worker adapter, one family per process. Main-thread-only
  heap/external counters are explicitly labelled; process RSS includes
  the worker. Both runs used repeated native query pages to enumerate IDs,
  before the later span/batch optimization.

These are single observational local runs on Node 24.13.0, not paired
comparisons or cold/warm performance claims. Browser engine fixture parity
6/6 was independently hosted on exact 1e7da6b (run 52548364575; Node 20,
22, 24, Chromium, Firefox, WebKit). Large browser device qualification
and release performance/resource budgets remain open.

## Hosted 100k / 1M qualification

Exact candidate 24a74a7ddad010e848f754b60b5799f1a3ec12a4, [run
52549851251](https://github.com/itshak/cbvault/actions/runs/52549851251) 4/4
success. Full native and Node/WASM PGN output matched the historical corpus
hashes on both architectures and both database families. The original
downloaded raw artifacts are under `hosted-52549851251/`.

| 1M native family / host | Node WASM full export seconds | Native CLI seconds | Node RSS MiB | Native RSS MiB |
|---|---:|---:|---:|---:|
| CBH x86-64 | 43.401 | 5.22 | 228.2 | 192.4 |
| 2CBH x86-64 | 63.124 | 4.90 | 227.0 | 881.0 |
| CBH ARM64 | 111.028 | 6.28 | 226.7 | 191.4 |
| 2CBH ARM64 | 139.611 | 5.79 | 224.2 | 880.2 |

Native is far faster in these observations. WASM 2CBH avoids the native
mapped-file RSS growth, but Node runtime/process costs mean no universal
memory superiority. The observations are single runs, not interleaved
paired CIs and not a performance comparison with any other application.
The Node export timer excludes startup and its separately measured first
query and explorer call; native CLI wall time includes its startup and
file output. These numbers must not be represented as an exact ratio
without a more tightly matched timing boundary. Browser large datasets
have not been independently qualified. Exact 24a74a7 consumer matrix run
52549851195 also passed 6/6.

Later local observations on the same admitted 25k source (one run/family):
`batched-node-isolated.jsonl` at 24a74a7 (native raw span + PGN batching)
and `optimized-node-isolated.jsonl` at abff519 (same native batching,
bounded host copy/cache/stat optimization and contributor integration).
Exact output hashes remained unchanged. The observed export times dropped
from 2.537s to 1.264s (CBH) and 4.855s to 2.469s (2CBH). These are not
paired CI estimates. The abff519 private optimized tarball was locally
installed and passed all three generated desktop-import cases; SHA-256
`0db1c99a803736f27d779e8d1f880749c9b9da8ee72bc08972f3deec2d1bcf1e`
(no publication and not a final candidate archive).

## Bounded WASM and native paired follow-up

Exact code 5dde24df46959574b8a4a6fb129195cb14d2c4d0 completed the
[portable installed-consumer matrix](https://github.com/itshak/cbvault/actions/runs/52555203445)
on all six Node/browser runtimes, and the
[optimized corpus matrix](https://github.com/itshak/cbvault/actions/runs/52555203398)
on both architectures and both corpora. Both native families, every source
slot, historical export SHA-256, and byte count match; raw receipts are
in `hosted-52555203398/`. The 256 MiB WebAssembly maximum was verified
in the actual emitted binary. Node process RSS includes the Worker,
and both families deliberately retain only bounded data windows.
The table uses operating-system maximum RSS from GNU time, rather
than the periodically sampled JSON RSS (which missed a transient
x86-64 2CBH maximum).

| 1M family / host | Node export s | Native CLI wall s | Node RSS MiB | Native RSS MiB | WASM linear memory MiB |
|---|---:|---:|---:|---:|---:|
| CBH x86-64 | 25.12 | 4.73 | 222.0 | 192.6 | 2.6 |
| 2CBH x86-64 | 33.90 | 4.39 | 243.5 | 881.1 | 5.4 |
| CBH ARM64 | 46.09 | 6.14 | 206.6 | 191.5 | 2.6 |
| 2CBH ARM64 | 61.12 | 5.55 | 211.4 | 880.2 | 5.4 |

These are observational cross-run results, not paired CIs; native CLI
includes startup and output while Node export excludes previously measured
startup and query/explorer. Native remains substantially faster. The
100k rich Node export observations were 4.31/6.37s x86-64 and
5.49/8.46s ARM64 (CBH/2CBH); all native and historical hashes match.

The native paired guardrails at abff519
[run 52553963062](https://github.com/itshak/cbvault/actions/runs/52553963062)
complete 4/4. `native-paired-52553963062/` preserves the actual raw
seven-pair observations. Independently rechecked all export hashes,
counts, failures, manoeuvre ID digests, replay counts and geometric
ratios against raw samples. The native default export baseline was
24a74a7; original contributor PR #28 53d3de3 was the manoeuvre baseline.
These results qualify that exact source, not future dependencies.

Native export wall geometric increase was at most 1.16% on 1M and
2.99% on rich 100k; 1M p95 increase at most 1.90% and RSS increase
at most 0.24%. Rich 100k native x86-64 CBH positional 4-thread one
tail measurement was +6.08% p95; geometric paired +1.1% was not
significant (95% wall ratio range about -0.2% to +3.1%). Do not
report a universal no-regression pass.

Manoeuvre candidate membership and full count matched the original PR
for all 28 cells and each interleaved pair. 1M common-all wall increase
was 4.5%/2.7% x86-64 (CBH/2CBH) and 0.4%/1.4% ARM64. Rich x86-64
CBH common-all +8.2% (95% CI +6.9% to +9.6%) is a measurable tradeoff
for bounded intermediate storage. Dense retain-one x86-64 CBH 100k
improved 8.9% (CI 2.0% to 19.9%); 1M retain-one CBH wall ratio
approximately unchanged and RSS 5.5–5.8% lower. These are native
queries comparing the original contributed path to the bounded candidate,
not claims against another database or library.

The full native run 52555203450 initially reported 9/10 pass; macos-15
never allocated a runner (empty runner name and zero job steps).
Only the failed allocation has been retriggered; no code failure
was observed and the exact native final gate is pending.

A bounded-wave experiment retains 65,536 source slots for bounded
results and increases the fixed all-match wave to 262,144 slots (at
most 1 MiB logical candidate IDs); intermediate storage is still
independent of database size. The generated 262,146 slot adversarial
test covers both boundaries, also retain=0, ordered IDs, exact full
counts, cancellation and corrupted final slots. The unchanged test
suite passed under MSRV 1.88 with four tests. A local seven-pair A/B
on the checksum-verified rich 100k corpus compared the 5dde24d
binary to this experiment; all IDs/counts/replay diagnostics matched.
The local runner used Python wait4 for timing resource usage because
GNU time is absent on this development host. Raw measurements:
`local-native-wave-ab.json`. Common-all changes were -5.8% CBH and
-6.9% 2CBH (both CIs include no change); CBH double attack -9.5%
(CI -15.9 to -2.6%). The retain-one case was noisy (+8.6% CBH and
+3.4% 2CBH, CIs include no change) even though the retained wave
size was unchanged. This justifies an independent hosted rerun,
not a proven closure of the earlier performance tradeoff.

A second narrow optimization added a borrowed checked PGN view over
the existing reusable writer buffer (owned API unchanged), removing
the intermediate per-record owned string from portable export batching.
The internal transport now accepts at most 128 IDs per call instead of
32, retaining the same 8 MiB response cap, 64 KiB output chunk cap and
256 MiB WASM linear cap. The actual generated module passed the binary
memory limit verifier, native/portable bridge tests (42/42 on Rust
1.88), both Node family fixtures, a 129-ID repeated-order byte test,
cancellation, stale-source and mid-read replacement isolation. Strict
native and wasm32 Clippy passed. On local interleaved public rich 100k
five-pair A/B (5dde24d baseline vs borrowed/batched candidate), every
SHA-256, game count and byte count matched:

| Family | Median export baseline | Median candidate | Paired wall ratio (95% CI) | Median OS max RSS baseline/candidate |
|---|---:|---:|---:|---:|
| CBH | 8.378s | 7.544s | 0.9013 (0.8856–0.9188) | 146.6/146.2 MiB |
| 2CBH | 12.187s | 11.191s | 0.9234 (0.9177–0.9305) | 192.9/211.3 MiB |

These local results indicate 9.9% and 7.7% shorter export time,
respectively. The 2CBH process RSS increase is a measured tradeoff
(+9.5%, despite unchanged bounded memory contract). Raw observations
in `local-portable-batch-ab.json`. The native/portable changes have
not yet completed same-commit hosted requalification; these measurements
are not a release signoff or a claim of competitiveness with native Rust.
