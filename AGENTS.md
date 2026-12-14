# AGENTS.md — cbvault AI Agent Instructions

> Canonical "README for AI agents". Read this before making any change.

## Mission

`cbvault` reads ChessBase databases (classic `.cbh` and 2CBH `.2cbh` families), opening books (`.ctg`), and `.cbv`/`.cbz` archives as a fast, MIT-licensed Rust library and CLI. It is a BYOD foundation for downstream chess applications: users bring their own databases; nothing is redistributed. **Read-only, always** — this project never writes ChessBase source data. Future writing is explicitly deferred; see [future write support](docs/future-write-support.md).

## Tech stack

- Rust (stable toolchain, edition 2024); `cargo fmt`, `cargo clippy`, `cargo test`.
- `gigachess` — the only chess core (bitboards, 16-bit `moves2`, FEN/SAN/UCI, incremental Polyglot Zobrist).
- Criterion for benchmarks; `cargo-fuzz` where parsing is involved.

## OpenSpec workflow

- Specs live in `openspec/specs/`; active changes in `openspec/changes/`.
- Before coding: read the active change and the capability spec it touches.
- Prefix every git commit with the change ID: `[bootstrap-cbh-parser] Add cbh index reader`.
- Before declaring done: `openspec validate <change> --strict`, `cargo fmt --check`, `cargo clippy`, `cargo test`.

## Pre-1.0 API evolution and versioning

The proposed 0.6 maintenance contract is in [docs/contributing-0.6.md](docs/contributing-0.6.md). Once the maintainer freezes the accepted release baseline, ordinary contributions must preserve it; ADR-008 permits deliberate breaking evolution only through a separately approved future minor release. The proposal does not yet freeze the candidate.

- Follow [ADR-008](openspec/adr/008-pre-1-0-breaking-changes.md): breaking
  changes are allowed before 1.0; compatibility with obsolete cbvault APIs
  is not an acceptance criterion.
- Do not retain legacy compatibility shims, aliases, deprecated wrappers or
  duplicate APIs solely for backward compatibility. Replace obsolete
  interfaces and update callers, tests and documentation directly.
- Every breaking release MUST increment the minor version and reset the patch
  to zero (e.g. `0.1.4` → `0.2.0`). Never ship a break in a patch release.
  Document breaking changes and migration, and keep all workspace release
  versions consistent.

## Licensing & provenance (non-negotiable)

1. **MIT only in the tree.** Ported `cbformat` code keeps its upstream MIT headers and is listed in `THIRD_PARTY_NOTICES.md`.
2. **Never copy** code, text or tables from unlicensed (`morphy`) or GPL (`scidb`, `libcbh`, `uncbv`, `Source2Metal`) sources. They are *oracles* (separate processes, tests only) and *facts* references — nothing more.
3. Every module records its provenance (ported / clean-room / original) in `docs/provenance.md`.
4. No outreach to third-party authors on behalf of this project; attribution is documented, contact is the owner's call.

## Chess-core rules

- `gigachess` is the single source of chess semantics: move generation, legality, FEN/SAN/UCI, Chess960, Polyglot Zobrist.
- Internal move currency is 16-bit `moves2` (`from | to<<6 | promo<<12`); castling uses king→rook squares (`e1h1`, `e1a1`, including Chess960).
- Never add a second chess implementation (no `chesscore`, no `shakmaty`, no ad-hoc move logic). If something is missing, add it to `gigachess`.

## Performance rules

Performance is a correctness constraint, not a nicety: a change that slows the
hot path is a regression even if every other metric improves. `openspec/adr/`
holds the decisions and the numbers — read ADR-001 (zero-allocation, no
`core::fmt` in hot loops, borrow what is already mapped, build each board once)
and ADR-002 (how to measure and what gates a performance change) before touching
a hot path.

- Zero-allocation hot paths: reuse buffers, stream games, no per-game heap churn, no intermediate strings.
- FEN/SAN/UCI strings only at output boundaries.
- Benchmarks before and after every performance change; budgets live in the change's design and in the spec.
- Measure on the real workload, in process and paired (ADR-002): a Criterion
  bench against its saved baseline, a whole-database run, and a fresh profile.
  Report a range when a number repeats within a few per cent.
- Any change that touches output is gated on bytes: the gold comparison (with
  its annotation-read and move-decode error counts) and the sequential/parallel
  byte-equality test. A differing byte count is a finding to chase, not noise
  (ADR-002, ADR-003).
- A "fast" primitive that skips a cache some later call trusts is a bug, not a
  trade (ADR-003): a move sink declares what it needs of the board it is handed.
- Malformed input must never panic: typed errors, keep parsing what is recoverable.

## Testing & fixtures

- Private/commercial real databases are **local-only** (env var, e.g. `CBVAULT_TEST_DB`); never committed or uploaded.
- Public CI uses generated fixtures. The proposed public real-game corpus is permitted only after the benchmark change establishes explicit redistribution approval, pinned hashes, and provenance; it never replaces the private gold gate. Oracle comparisons are opt-in and run as separate processes.
- Read [docs/roadmap.md](docs/roadmap.md) before selecting work. Establish the reproducible public benchmark baseline before modifying the reader hot paths.

## Related projects

- Downstream chess applications and consumer pipelines: read-only reference databases and streaming conversion.

## GitHub CI policy

CBVault is a public open-source project. Do not apply private-project CI-minute
conservation rules here. Run cross-platform tests and benchmarks frequently,
including intermediate optimization experiments when useful; prioritize correctness,
reproducibility and complete performance evidence. Never upload licensed/private
ChessBase databases or their private reference exports to public CI.

For 0.6 maintenance, follow docs/contributing-0.6.md and
docs/public-contract-0.6.md. Do not change the compatibility baseline or
gate definitions as part of an ordinary contribution. Never bypass failed
checks, invent a parallel shared contract, or freeze a provisional baseline.
