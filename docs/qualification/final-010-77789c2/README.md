# Independent CBVault 0.10 candidate evidence (77789c2)

Candidate source: `77789c2f6ba0738f2dbf43a15160f1a425abf8ba`.
This evidence resides on a separate diagnostic branch; neither the
candidate nor original hosted artifacts are amended. No publication or
transfer authorization is implied.

## Correctness and package admission

- Native local Rust 1.88 all-feature workspace: 621 passed, 0 failed,
  3 ignored. Strict native all-feature/all-target Clippy; portable build
  and Node exact parity; checked shared tag policy native three regression
  tests passed. OpenSpec 27/27 strict. Hosted native run 52569263567
  initially 9/10 green; macos-15 never allocated a runner (empty runner
  name, zero steps, cancelled after 15m17s); failed-only retry requested.
- Hosted registry package run 52569262643 success; independently
  repackaged and ran clean external consumers Rust 1.88 and 1.97.1,
  both mapped and positioned classic/modern, exact 125 member results.
  Every hosted archive was byte-identical to local archive; exact VCS SHA,
  MIT and published dependency checksums verified.
- Hosted npm run 52569263719 success 7/7: archive build verified exact
  clean notice inventory, rejects planted unadmitted directory, repeated
  packaging identical. All six runtime jobs verified same archive
  hash and revision before install. Chromium, Firefox and WebKit installed
  tarball Vite Worker/WASM parity; Node 20/22/24 installed classic/v2/Greek
  fixture explicit counts (five scanned, two games, one each deleted,
  non-game and invalid; first useful game batch one). Native fixture
  move/PGN/IDs exact and mid-read replacement rejected. Downloaded archive
  SHA-256 `456dbc795ad2863004b6cce161091c03888e14869be40025a7fd820483409502`,
  914,369 bytes, 105 files, 44 exact notice inventory entries verified
  file-by-file, WASM binary 4,056,186 bytes and independently verified
  hard linear-memory maximum 268,435,456 bytes. See pack.json for all file
  names/digests. No production registry publication or actual downstream
  migration is claimed.

## Actual native performance versus published 0.9.1

Hosted run 52569263629 completed 4/4. Verified all seven interleaved
pairs of all 28 native export cells (196 pairs) against the historical
hash, game count and zero failures; every CPU/RSS/wall median and
geometric ratio/bootstrap CI was independently recomputed.

| Tier/architecture | Worst paired geometric wall increase | Worst p95 increase | Worst median RSS increase |
|---|---:|---:|---:|
| rich 100K x86-64 | 2.81% | 8.62% | 0.16% |
| rich 100K ARM64 | 2.17% | 7.19% | 0.16% |
| standard 1M x86-64 | 5.00% | 15.10% | 0.14% |
| standard 1M ARM64 | 2.66% | 4.89% | 0.29% |

Three p95 misses are explicit: rich x86-64 CBH positioned 4-thread,
rich ARM64 2CBH mmap 1-thread, standard x86-64 CBH mmap 1-thread.
With seven samples the p95 estimator is the maximum, not a robust tail
quantile; the largest miss is one measured candidate run 8.974s versus
its 7.702s pair (CPU 8.972s/7.701s), while six other ratios were
1.011–1.055; none is discarded. The consistent median increase is real.
No universal no-regression claim. One bounded diagnostic with ten balanced
blocks and identical-binary A/A is required to distinguish stable cost
from tail noise, with exact published and immutable candidate binaries
and prior admitted source/registry-only control. No correctness guard
is weakened in the release candidate.

## Manoeuvre comparison versus original contributor PR #28

All 28 cells and 196 raw pairs had exact ordered ID digests, full matched
counts and replay counts versus the original contributor (53d3de3).
All geometric ratios and bootstrap intervals independently recomputed.
The bounded source-wave refinement recovers earlier rich x86-64
CBH common-all +8.2% slowdown to −1.2% (CI includes no change).
At 1M common-all worst x86-64 CBH +3.6% (CI +2.3% to +4.6%) and
ARM64 2CBH +2.6% (CI +2.0% to +3.2%). At 1M dense retain-one CBH
RSS improved 5.5–5.6%, while wall time remained approximately unchanged.
All-match output allocation remains caller-owned; intermediate processing
is bounded and complete counts/cancellation/late-corruption semantics
are preserved. Native paired raw reports are in the evidence directory.

## Portable full corpus observations, not paired speed claims

Hosted run 52569263570 completed 4/4. Exact historical full output
for 100K rich (167,245,397 bytes, SHA-256
`60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c`)
and 1M standard (625,728,560 bytes, SHA-256
`b0142bc62c541615fbbc4bfca539155d083f73c7cea1966368da7f65eeca947a`);
all four architecture/tier jobs and both formats matched native.

| 1M format/architecture | Node export s | Native CLI wall s | Node OS max RSS MiB | Native OS max RSS MiB |
|---|---:|---:|---:|---:|
| CBH x86-64 | 30.16 | 6.34 | 244.4 | 192.5 |
| 2CBH x86-64 | 43.37 | 6.24 | 221.4 | 881.3 |
| CBH ARM64 | 25.20 | 4.69 | 239.4 | 191.6 |
| 2CBH ARM64 | 37.60 | 4.05 | 259.8 | 880.2 |

Actual linear memory ~2.9/5.4 MiB respectively, not process RSS.
Native CLI wall includes startup/output; Node export excludes separately
measured startup/query/explorer. Do not claim identical timing boundary,
native performance parity or competitor speed. Browser large-corpus
real-device tests, 10M portable and private corpus are not established.
The read-only portable public contract and user-selected local files/Worker
test coverage are actual; no automatic external consumer migration claim.

## Bounded tail diagnostic and final performance disposition

[Run 52575725970](https://github.com/itshak/cbvault/actions/runs/52575725970)
completed 3/3, isolated at diagnostic commit
`f925693c68f55abd10fefc5ad98471939aef87b8`. No release source was changed.
Measured actual published v0.9.1, prior admitted prechecked development
source, that same prior source with **only** the exact final published
Cargo manifest and lock (not a Git patch), and immutable final candidate
twice using the identical executable. All five labels occur twice in each
block position; ten measured blocks and one warm-up per cell, 150 measured
and 15 warm-up complete exports. Every full hash, zero failure count, and
game count was rechecked; all paired bootstrap intervals independently
recomputed from the preserved raw blocks.

| Workload | Original p95 miss | Repeat final/published wall (95% CI) | Repeat p95 | Repeat median CPU | A/A p95 |
|---|---:|---:|---:|---:|---:|
| Rich x86-64 CBH positioned 4T | +8.62% | +0.84% (+0.64 to +1.07) | +0.83% | +0.78% | +3.73% |
| Rich ARM64 2CBH mmap 1T | +7.19% | +0.30% (−0.15 to +0.77) | +0.10% | −0.22% | +0.26% |
| 1M x86-64 CBH mmap 1T | +15.10% | +0.34% (−0.10 to +0.81) | +0.89% | +0.06% | −0.13% |

The registry-only repin vs prior source was +0.91%, +1.19% and +0.17%
respectively; the checked adapter vs registry-only prior source was
−0.49% (CI includes zero), −0.61% (CI −1.03 to −0.14), and +0.36%
(CI includes zero). The three originally adverse tails did not reproduce;
no stable material checked-tag adapter regression appears in the bounded
diagnostic. A/A illustrates fluctuation on identical binaries. The original
full matrix remains in the public evidence, including adverse tails and
small significant throughput costs in some cells. Do not erase the
original history or claim a universal no-regression result. Performance
disposition: **ACCEPT** the narrowly bounded, measured tradeoffs; no
further speculative rewrite is justified.

## Remaining owner decision

The single failed-only Apple Silicon retry (job 162677683991) also
cancelled after exactly 15 minutes with no allocated runner and no job
steps. Nine other native jobs, including macOS Intel, both Windows/Linux
architectures, strict MSRV/docs and fuzz, succeeded on exact candidate
77789c2. This is infrastructure non-execution, **not** a compiler/test
failure and **not** a green Apple Silicon result. Further automatic retry
was not performed. Owner must explicitly accept the disclosed incomplete
hosted cell or supply a real equivalent same-commit Apple Silicon run.

Contributor PR #28 remained OPEN, rechecked at exact original head
`53d3de34544595007f24e54c455cb5a3270f7b3e` with two original commits
`4af54e4ad0571deb6618505299d532c9204d3975` and
`53d3de34544595007f24e54c455cb5a3270f7b3e`; both already integrated
preserving contributor authorship. No PR comment or closure made.

Technical correctness and native/npm package/portable performance
readiness: **ACCEPT**, conditional on explicit Apple Silicon infrastructure
disposition. Overall release and transfer: **HOLD for owner decision**,
including earlier documented scope limits (large real-device browser,
private real-corpus and 10M portable cells are not represented as
qualified) and actual registry publisher authorization. The exact
candidate remains unchanged, unmerged, untagged and unpublished.

## Equivalent Apple Silicon hardware qualification

On 2026-12-29 an isolated fresh checkout of the exact candidate
77789c2 was independently verified on an actual ARM64 macOS 27.2.1
machine using Rust 1.97.1. This was ordinary source compilation and
synthetic tests, not a private database or GUI test. The exact lock and
registry checksums were verified; the first offline attempt failed only
because the new dependency was not yet cached, then one locked online
retry succeeded. Commands:

- `cargo +1.97.1 fmt --all -- --check` — exit 0.
- `cargo +1.97.1 test --locked --workspace --all-features -j1` —
  **620 passed, 0 failed, 3 ignored**, 61 harness summaries, exit 0.
- `cargo +1.97.1 clippy --locked --workspace --all-targets --all-features -j1 -- -D warnings` —
  exit 0.

The Linux-only 64-bit sparse 4 GiB annotation fixture
(`classic_annotation_fidelity.rs::annotation_at_exactly_four_gib_is_not_absent`)
accounts for the Linux test count of 621 rather than 620. The actual
macOS suite was complete for its platform. The run used one low-priority
build job, two test threads, no incremental or debug artifacts, isolated
source and target, and a fixed minimum disk-space floor. No existing
worktree or desktop application was modified. See
`apple-silicon-equivalent.json` for sanitized command-result receipt,
runtime, log hashes and exact dependency checksums.

**Updated disposition:** the Apple Silicon *technical hardware coverage*
condition is satisfied by actual equivalent exact-candidate native
tests and strict Clippy. Hosted CI remains truthfully 9/10 due to twice
unallocated runners; do not describe that hosted run as 10/10 green.
The owner must explicitly accept the equivalent local evidence as the
resolution of the hosted infrastructure anomaly. No tag, publication,
repository transfer or contributor communication was performed.
