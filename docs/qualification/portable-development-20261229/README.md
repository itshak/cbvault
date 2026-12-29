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
