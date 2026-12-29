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
