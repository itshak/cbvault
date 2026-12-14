# Canonical metadata adoption and scalar page evidence

Status: experimental, not qualified for release or independent final review.
No regression may be compensated by another workload's improvement.

Source revisions:
- A: a3b1da762ee865e103e9992fd5cf465dd1da2357
- B: cb462a029446ed114267d84a7366bcd2c00335d4
- C: f8eeb0abd4c6f48f0916f0c6f1f0dda8bc23b5d6
- D: 8d28a1b4857dcaa277d3a81287da7cec14751f3e (scalar projection and typed stream errors, not yet performance measured)
- Shared candidate: 4824d4f28e882f6aa26b9aeaaebc5ece69d97860

Hosted runs 48043474516 (B) and 48044326395 (C) both completed successfully
across smoke, rich, standard and scale. Each uses 30 paired rounds per
cell, A/A control, and matching output fingerprints. Workflow success
is not a performance acceptance decision. The raw artifacts are compressed
losslessly here, together with corpus member hashes and dependency locks.
B has 25 positive lower-bound confidence intervals out of 80 cells.
C has 19 out of 80; none are metadata-date or metadata-score.
C reduces score page median latency by 61.94–87.38% and date page
median latency by 5.25–54.27%; classic scale date CI overlaps zero.
Decoder and owned retrieval flags remain blocking. Changes to native
decoder source were not needed for these flags to appear; compiler
code generation and linkage are hypotheses, not established causes.

Local corroboration uses the verified public realistic-25000 corpus,
CPU 3, Rust 1.97.1, 20 randomized paired rounds per format/operation,
A/A2/B/C, five workloads per format. Every timed cell has identical
count, units and fingerprint across all arms. Each format's additional
logical-facts sample of 2048 deterministic random records matched
across A/B/C (CBH 8ab19e2211269a1b; 2CBH 96d08c6b31a30bcf).
It includes canonical metadata, start position, complete annotated
tree, tags, record kind and provenance. The timed logical-owned
sample traverses 133223 plies per format. Allocator diagnostics have
identical allocation counts (38057 classic, 40361 modern) and
180224 fewer requested bytes for B/C. These are sample results, not
exhaustive format equivalence. Local C score/date improvements repeat;
C classic owned retrieval and both random PGN cells retain positive
intervals. The prior baseline retains raw source count access. The
new canonical count query uses provable bounds: unspecified modern
counts are unknown, rather than silently treated as exact. Raw
reported-value filtering may need a distinct explicit native capability.

Local builds used locked dependencies. A failed attempt on the full
RAM-backed /tmp produced no measurements. A stale shared target build
was discarded; saved A executable was built before that attempt and B/C
used separate targets. The local probe source is included. For
reproduction, build metadata_contract_probe and native_workload in
separate target directories at the above revisions with --release
--locked. Place executables as A, B, C and A-native etc. The local
pair.py corpus path and CPU affinity are host-specific. Decompress
report.json.gz and local/paired.json.gz before running summarize.py
from an equivalent evidence directory with the original hosted paths.
No proprietary database contents or executable binaries are committed.
