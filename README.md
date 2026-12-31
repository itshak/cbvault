<p align="center">
  <img src="https://raw.githubusercontent.com/forceply/cbvault/main/assets/logo.webp" width="220" alt="CBVault logo" />
</p>

<h1 align="center">CBVault</h1>

<p align="center">
  <strong>Read ChessBase databases and opening books directly. Native Rust and portable JavaScript bindings.</strong><br />
  Native, read-only .cbh, .2cbh and .ctg · search · PGN export · parallel conversion · .cbv/.cbz extraction.
</p>

<p align="center">
  <a href="https://github.com/forceply/cbvault/actions/workflows/ci.yml"><img src="https://github.com/forceply/cbvault/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://crates.io/crates/cbvault"><img src="https://img.shields.io/crates/v/cbvault?style=flat-square&color=blue" alt="crates.io version"></a>
  <a href="https://www.npmjs.com/package/cbvault"><img src="https://img.shields.io/npm/v/cbvault?style=flat-square&color=blue" alt="npm version"></a>
  <a href="https://docs.rs/cbvault"><img src="https://img.shields.io/docsrs/cbvault?style=flat-square" alt="API documentation"></a>
  <a href="https://github.com/forceply/cbvault/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="https://forceply.com/libraries/cbvault"><strong>Project website</strong></a> · <a href="https://forceply.com/developers">Developer recipes</a> · <a href="https://forceply.com/benchmarks">Benchmarks</a>
</p>

---

**Read native ChessBase databases and opening books without converting them.** cbvault is designed for chess software, opening explorers, research tools, batch-processing pipelines and anyone who needs to work with large ChessBase collections **without ChessBase itself**. It is an independent MIT-licensed project, not affiliated with ChessBase.

## Why cbvault?

| What you need | What cbvault provides |
|---|---|
| **Read existing databases** | Open classic **`.cbh`** and modern **`.2cbh`** file sets *in place*. Keep stable source game IDs; no imported copy or proprietary runtime required. |
| **Explore opening books** | Open **`.ctg`** books directly, probe positions and legal moves, inspect game/result/rating statistics and annotations, and verify complete books. |
| **Build chess applications** | One generation-aware `Database` API for headers, players and events, moves, variations, annotated games and PGN. |
| **Search millions of games** | Indexed-style metadata filters and name lookups, plus on-demand position replay and Polyglot position keys, with cancellation and early stopping. |
| **Process without loading everything** | Borrowed game records, optional keys and annotations, memory-mapped reads where supported, and deterministic **parallel** conversion/export. |
| **Recover ChessBase archives** | Extract **`.cbv`** and password-protected **`.cbz`** using all four archive compression modes. |
| **Own your integration** | Pure Rust, **MIT**, read-only source access, typed errors, and `gigachess` as the sole chess-rules engine. |

Unlike a workflow that requires importing an entire collection into a new database format, **cbvault can read the original files directly**. It is a library and CLI rather than a full chess GUI. The downstream application chooses how to store, index or display the results.

## CBVault releases

See [GitHub releases](https://github.com/forceply/cbvault/releases) and [crates.io](https://crates.io/crates/cbvault) for the latest published version. Benchmark claims retain their original version and test context.

### CBVault 0.10.0 — native and portable release

[GitHub release](https://github.com/forceply/cbvault/releases/tag/v0.10.0) · [Rust](https://crates.io/crates/cbvault/0.10.0) · [npm](https://www.npmjs.com/package/cbvault/v/0.10.0)

Install the portable binding with `npm install cbvault`, or the native library with `cargo add cbvault`. For the native CLI: `cargo install cbvault-cli --locked`.

- **Node.js and browser workers:** the same Rust reader for classic CBH and modern 2CBH; local read-only file access, bounded memory and streaming annotated PGN, metadata/position queries and opening statistics. No JS binary decoder or server upload. See the [JavaScript API](bindings/npm/README.md).
- **Native manoeuvre search:** multi-step, variation-aware patterns and tactical themes, contributed by Tulio Vianna ([PR #28](https://github.com/forceply/cbvault/pull/28)); bounded intermediate storage and exact ordered result counts.
- **Text fidelity:** explicit Windows-1253 fallback for legacy Greek data (UTF-8 first, Windows-1252 remains the default); checked legacy PGN tag emission via published PgnVault Core 0.4.1 and one GigaChess 0.6.1 identity. Native binary decoding remains CBVault's job.
- **Measured release evidence:** byte-identical complete 100K rich and 1M standard PGN output for both database families on Linux x86-64 and ARM64. All 28 paired native export workloads preserved bytes; primary 1M native latency increased 2.60% (x86-64) and 2.96% (ARM64) versus 0.9.1. Portable operation is slower than native Rust. See [final qualification and limitations](docs/qualification/CBVAULT-010-PUBLISHED-RECEIPT.md).

The portable API is intentionally read-only CBH/2CBH. Native CTG, archive extraction and the complete native query grammar are not advertised as portable features. Both native and portable 0.10.0 packages are published.

### CBVault 0.9.1 — compatibility fixes

- Classic CBH terminal Windows-1252 characters (for example ß and é) are now preserved in metadata, name lookup and PGN ([#27](https://github.com/forceply/cbvault/issues/27)).
- ChessBase Lichess-download 2CBH games containing the four-byte 0x0028 annotation can be exported without dropping subsequent annotations ([#26](https://github.com/forceply/cbvault/issues/26)). Independently reproduced 89 previously failing games, with all 119 affected-set games now exporting and an additional 71-game control byte-identical. Existing public API and default ChessBase-style output remain unchanged.

### CBVault 0.9.0 — Mega Database 2027 (2CBH revision 6)

CBVault adds read-only support for **2CBH revision 6** (208-byte `.2cbh` headers and filled-string `0x13` quoted games as shipped in Mega Database 2027), originally contributed by José Antonio Aguilar in [PR #25](https://github.com/forceply/cbvault/pull/25) and completed with maintainer qualification and follow-up fixes on top of CBVault 0.8.0 / PgnVault Core 0.2.0:

- **Full Mega Database 2027 verification & export:** **12,605,522 records** (12,603,309 games, 1,850 guiding texts, 363 analysis) verified with **0 failures** in both mapped and `--no-mmap` modes; full-stream PGN export (**8,843,136,403 bytes**, **0 failures**) produced matching SHA-256 digests across mapped and `--no-mmap` modes.
- **Targeted ChessBase 18 oracle check:** **zero unexplained semantic differences across 24 targeted records** compared against ChessBase 18 clipboard PGN (explicitly excluding clipboard-omitted GUI tags/shapes/medals/training/evp, `[%emt]` formatting, ChessBase pinned-piece SAN disambiguation, and `Z0` vs `--` null move). This is targeted semantic verification, not a claim of full-database ChessBase PGN byte parity.
- **Preserved 0.8.0 performance & compatibility:** identical SHA-256 across all 11,741,259 previously exported Mega Database 2026 games (plus 1 recovered unnamed-`[1, 2]` game, bringing Mega 2026 to 0 failures) and identical SHA-256 with no material regression on paired `rich-100000` synthetic benchmarks against v0.8.0.

### CBVault 0.8.0 — faster native PGN export

Published CBVault 0.9.1 uses [PgnVault Core 0.2.0](https://crates.io/crates/pgnvault-core/0.2.0) for direct native PGN emission while retaining ownership of ChessBase binary decoding and the default ChessBase-style output. Version 0.10.0 adopts published Core 0.4.1 and its checked native tag API without introducing a second PGN parser, a PGN storage driver or a Git dependency.

- **24.1% (1.32×) / 28.7% (1.40×) lower export time** on the primary one-million-game workloads (x86-64 / ARM64 respectively; geometric wall-time reduction).
- **31.1–47.8% lower export time** on rich 100K annotated games, up to **1.91×** the baseline throughput.
- **Identical output bytes** across all 28 tested cells (392 measured runs); no wall-time or p95 regressions, maximum +2.20% peak RSS.

These results compare published CBVault 0.7.0 against the registry-pinned 0.8.0 runtime, using seven interleaved pairs per cell. See the [qualification report](docs/performance-native-emission-0.8.md) and [raw CI evidence](https://github.com/forceply/cbvault/actions/runs/52000513049). These are PGN export measurements, not a claim of faster queries or universal supremacy.

### CBVault 0.6.0 — faster search, unified architecture

[Version 0.6.0](https://github.com/forceply/cbvault/releases/tag/v0.6.0) is published on crates.io. It is a major step forward for native ChessBase database access: a faster query engine, reusable opening exploration, and a common database contract designed for interoperable chess applications.

- **Faster searches in every tested configuration:** 64/64 paired CLI configurations improved compared with published 0.5.0, with identical ordered result IDs. Median latency across all configurations fell by **24.3%**; combined position and material searches improved by **36.1%**.
- **Up to about 7× faster repeated opening exploration:** the new optional prepared explorer reuses work across related requests instead of scanning the same database again. See the measured million-game sequences below.
- **One shared database API, native execution:** [ChessDB 0.4.0](https://crates.io/crates/chessdb) defines typed queries, logical records, capabilities, ordered pagination and cancellation. CBVault keeps its own optimized ChessBase reader and executor, with no required import or intermediate PGN.
- **Direct binary interoperability:** [GigaChess 0.5.1](https://crates.io/crates/gigachess) supplies the single chess-rules engine, Board96 positions and compact 16-bit moves2. Borrowed, cancellable move and annotation traversal supports native data pipelines.
- **Correctness and a stable integration target:** corrected modern 2CBH annotation attachments, six-platform qualification of the production implementation, and a frozen 0.6 public API baseline with automated contributor compatibility checks.

This is a breaking pre-1.0 release. See the [migration guide](docs/release-0.6.md), [public API contract](docs/public-contract-0.6.md), and [search roadmap](docs/search-roadmap.md).

## Get started

Requires **Rust 1.88+**. Install the latest published matching release family:

```bash
cargo add cbvault
cargo install cbvault-cli --locked
```

For an earlier published version, use its matching documentation.

Open a database with Rust. Pass either a classic `.cbh` file, a modern `.2cbh` file, or an unambiguous database base path:

```rust
use cbvault::bridge::{Database, GameBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::open("MyDatabase.2cbh")?;
    println!("{}: {} records", db.generation(), db.records());

    let mut buffer = GameBuf::new();
    // Include annotations in the PGN for game record 1.
    let pgn = db.game_pgn_with(1, &mut buffer, true)?;
    println!("{pgn}");
    Ok(())
}
```

Or export games without writing Rust:

```bash
cbvault info "MyDatabase.2cbh" --games 5
cbvault verify "MyDatabase.2cbh" --threads 8
cbvault pgn "MyDatabase.2cbh" games.pgn --threads 8
cbvault archive list "Collection.cbv"
cbvault archive extract "Collection.cbv" ./extracted --threads 8
cbvault search "MyDatabase.2cbh" --white "Carlsen, Magnus" --ignore-colours --elo 2700- --elo-mode both --pgn found.pgn
cbvault search "MyDatabase.2cbh" --look-for "Bh7 kg8" --mirror h --result 1-0
```

The same database commands also work with classic `.cbh` files; archive commands accept `.cbz` with `--password`. The CLI can emit machine-readable JSON and redirect PGN to stdout.

**CTG opening books are supported.** Probe a position, inspect its moves and result/rating statistics, or verify the book's keys, move decoding and child positions:

```bash
cbvault book info "MyBook.ctg"
cbvault book probe "MyBook.ctg" --moves e4 c5 Nf3 --json
cbvault book verify "MyBook.ctg" --children --json
```

## What you can build

**Direct database browsing.** List games, inspect player/event metadata, open a game with its annotations and variations, or export a selected record to PGN. Headers can be read independently of move decoding.

**Search and preparation.** Filter by players, ECO, result, year, rating or round. `cbvault::query` and `cbvault search` support composable ChessBase-style Game data criteria: names with "ignore colours" and "wins only", tournament, annotator, date and ECO ranges, move count, Elo in each mode with a rating difference, results including mate, stalemate and check, guiding texts, "any text" and native 2CBH time control, combined with canonical partial-position search: "Look for", "Or" and "Exclude" boards, jokers, mirrors, inclusive move windows, FEN or relative numbering, optional analysis records and branch-local variations ([search guide](docs/search.md), [validation](docs/search-validation.md)). Resolve multiple matching player IDs instead of silently picking one. Scan positions with legal replay, stop when enough results are found, or generate Polyglot keys for a separate opening index.

**High-throughput data pipelines.** Use `GameSink` with `for_each_game`, `for_each_range` or `convert_parallel`. Each callback receives borrowed game data; the sink can request moves, keys and/or native annotations as needed. Parallel processing **preserves source record order**, so consumers do not need to reorder games afterward.

**Portable PGN export.** Export entire sets or game ranges from **both `.cbh` and `.2cbh`**, including supported annotations and variations. Sequential and parallel paths are regression-tested for deterministic output.

**Opening books.** The read-only CTG reader was originally contributed by [Tulio Vianna](https://github.com/tuliovianna-lab) in [PR #8](https://github.com/forceply/cbvault/pull/8), with subsequent maintainer review and compatibility fixes. Open a ChessBase `.ctg` book and probe positions for legal moves, game/result and rating statistics, move annotations and evaluations. Verify every position key and move, optionally checking that each move leads to another indexed position. The normal `Book` reader uses native CTO/CTB routing with validation and automatic scan fallback; valid native books need no synthesized index. CTG-only sets fall back to a scan (about eight bytes per position).

**Archive migration and recovery.** List or extract `.cbv`/`.cbz` members without implementing a ChessBase archive reader yourself. On the tested reference archive, cbvault reproduced **all 3,871 members (3.61 GB extracted) byte-for-byte** against the reference extraction.

See [Rust API documentation](https://docs.rs/cbvault), [CLI crate](https://crates.io/crates/cbvault-cli), and the [consumer API guide](https://github.com/forceply/cbvault/blob/main/docs/bridge.md).

## Performance and qualification

### CBVault 0.6.0 vs. 0.5.0 — published release comparison

| CLI workload | Median latency reduction | Reduction across tested configurations |
|---|---:|---:|
| Combined position + material | **36.1%** | 30.6–38.7% |
| Position | **24.3%** | 18.4–26.1% |
| Metadata | **23.7%** | 7.2–46.4% |
| Material | **6.5%** | 1.9–14.3% |

All 64 configurations improved, with exact ordered-ID parity and no statistically adverse latency flags. The median reduction across configurations was 24.3%. The paired benchmark used the exact published source tags, generated 25,000- and 100,000-game databases, classic CBH and modern 2CBH, mapped and positioned I/O, four workers, two seeds and 30 repetitions per configuration. Median peak RSS increased by 1.31% (185 KiB median absolute increase). Full methodology, raw evidence links and resource trade-offs are in the [release performance report](docs/performance-0.6.md).

### Prepared opening exploration

Repeated opening requests can reuse a snapshot-bound preparation rather than repeat native traversal. On a million-game generated corpus, the 0.6 implementation at `0146b1b` measured:

| Interactive sequence | Ordinary queries | Prepared (including setup and disposal) | Speedup |
|---|---:|---:|---:|
| Classic CBH, mapped, dense root | 738 ms | 195 ms | 3.79× |
| Modern 2CBH, mapped, dense root | 865 ms | 342 ms | 2.53× |
| Classic CBH, mapped, selective opening | 17.94 s | 2.54 s | 7.06× |
| Modern 2CBH, mapped, selective opening | 14.96 s | 2.14 s | 6.98× |

[Explorer qualification](https://github.com/forceply/cbvault/actions/runs/49159584490). The dense mapped sequences retained about 16 MiB, and the selective sequences about 512 KiB. Preparation is optional and intended for repeated requests, not a guaranteed speedup for single queries.

### Ordered metadata pages

Focused paired native benchmarks of the final performance implementation (`53db757c`) against the pre-unification 0.6 engineering baseline (`aefa31f`):

| Workload | Measured median latency change |
|---|---:|
| Classic CBH Score | 48.9–68.3% lower |
| Classic CBH Date | 39.1% lower to 0.3% higher |
| Modern 2CBH Score | 0.8% lower to 1.7% higher |
| Modern 2CBH Date | 8.1–13.4% lower |

Source: [focused Score recovery run 49181424905](https://github.com/forceply/cbvault/actions/runs/49181424905), exact candidate [`53db757c`](https://github.com/forceply/cbvault/commit/53db757c37c918bf07bf147ea8cd08dd3519a87b). Eight paired measurements per workload across four corpus tiers and two seeds; ranges are median paired latency ratios, not throughput guarantees. For complete benchmark boundaries and remaining engineering limitations, see the [0.6 migration and release guide](docs/release-0.6.md#known-qualification-limitations).

The final performance implementation passed [six-platform exact archive qualification](https://github.com/forceply/cbvault/actions/runs/49181610656), [contributor API and CLI checks](https://github.com/forceply/cbvault/actions/runs/49181610569) and [live registry rehearsal](https://github.com/forceply/cbvault/actions/runs/49186431878). The published source retains the same production code and dependency lockfile; its final documentation-inclusive archives passed the [live registry rehearsal](https://github.com/forceply/cbvault/actions/runs/49187217737).

### Historical performance

Game Data search was originally contributed by [Tulio Vianna](https://github.com/tuliovianna-lab) in [PR #9](https://github.com/forceply/cbvault/pull/9). Earlier v0.3 search acceleration and cross-platform results remain documented in [v0.3 release validation](docs/v03-release-validation.md) and [run 46332645439](https://github.com/forceply/cbvault/actions/runs/46332645439). Those measurements are historical, not current release benchmarks.

## Verification: measured, not assumed

| Area | Evidence | Boundary |
|---|---|---|
| **Native `.2cbh` read and PGN** | **3,410,497 games** in a frozen Mega Database 2026 / ChessBase 18 exported PGN sample; **zero reported unexplained canonical-byte differences** after counted, audited presentation exceptions. **Mega Database 2027 (2CBH revision 6):** full-set `cbvault verify` (**12,605,522 records**, **12,603,309 games**, **0 failures** in mapped and positioned modes) and full-stream PGN export (**12,603,672 games+analysis**, **1,850 guiding texts**, **8,843,136,403 bytes**, **0 failures**, matching SHA-256 across mapped and `--no-mmap`), plus **zero unexplained semantic differences across 24 targeted records** compared against ChessBase 18 clipboard PGN (original revision-6 support contributed by José Antonio Aguilar in PR #25, followed by maintainer qualification and fixes). | The Mega 2026 sample is **not raw PGN byte identity** or a comparison of the later **8,330,763 eligible games**. For Mega 2027, full-set runs verify header, move, and annotation decoding/emission with zero failures; the 24-record ChessBase 18 clipboard PGN comparison excludes clipboard-omitted GUI annotations (`[%csl]`/`[%cal]`/`[%mdl]`/`[%tqu]`/`[%evp]`), `[%emt]` format, ChessBase pinned-piece SAN disambiguation, and `Z0` vs `--` null move, and does **not** claim full-database ChessBase PGN byte parity. |
| **Archive extraction** | **3,871 / 3,871** members, **3.61 GB** extracted, byte-identical to reference on the tested archive | Verified on the stated reference corpus, not every possible archive |
| **Classic `.cbh` throughput** | **1.17–1.20× faster** than the MIT `cbformat` reference during like-for-like *verify* benchmarks on a 10-core Apple Silicon machine | A measured classic-CBH workload, **not** a universal speed comparison or a benchmark for 2CBH |
| **CTG opening books** | Exhaustive checks across nine commercial, Mega-derived, CC0-scale, and controlled `.ctg`/`.cto`/`.ctb` books: **228,697,037 positions** and **232,736,748 decoded moves** with zero bad keys, key mismatches, duplicate keys, illegal/unknown moves, missing children, or missed `.cto`/`.ctb` routes. Controlled full-tree parity matched **212 / 212 (100%)** normalized nodes on `special-ctg-standard-v3` and `special-ctg-coverage-v3`; **338,673 / 339,155 (99.86%)** sampled Mega positions matched eight statistics after CTG symmetry. | Controlled `special-*-v3.ctg` books truncate at ply 33 and exclude `SetUp` games; fourth-piece (`ordinal >= 3`) codes are unobserved, and underpromotions cannot be encoded in parent CTG move bytes. See [independent CTG validation](docs/ctg-validation.md). |
| **Modern annotation attachment correction (0.6)** | 25,000 paired native games, zero normalized attachment mismatches after correction (previously 512 affected records) | The independent paired corpus does not establish support for every proprietary annotation type |
| **Platform and correctness** | GitHub CI on **Windows, macOS and Linux**, generated malformed-input tests, fuzz targets, Clippy and example tests | Real proprietary ChessBase oracle data stays local; CI cannot rerun it |

**Known limits (opening books):** `Book` reads `.cto`/`.ctb` natively with automatic fallback to `ScanBook`. `NativeBook` is the explicit directory-only reader. Move symbols, colours, the "Main move"/"Don't play" marks, and common position evaluations are decoded; unknown annotation bits and `raw_tail[1]`/`raw_score` anomalies are exposed raw. Book move encoding omits underpromotions (`0` decoded, `587` underpromotion-only child omissions), and V4 establishes 228 fixed move codes plus a non-fixed overflow marker (0x1f); overflow children are discoverable but not stored continuations. Complete numerical parity on commercial/Mega exports remains bounded where original ChessBase import settings are unavailable.

**Known limits:** cbvault is read-only and does **not** edit/write ChessBase databases, parse PGN as an input format, or provide a GUI. Other real 2CBH corpora, rare native annotations and multimedia, ChessBase-specific GUI/training metadata and real-world Chess960 need further verification. The project remains pre-1.0. For exact comparisons and exclusions, see the [archived 2CBH acceptance report](https://github.com/forceply/cbvault/blob/main/openspec/changes/archive/2026-11-10-native-2cbh-release-hardening/closeout.md).

## Architecture and package family

CBVault separates native format decoding, chess replay and application-facing database operations. The [ChessDB](https://github.com/forceply/chessdb) contract lets applications share typed query and logical-record interfaces with other native database drivers while each driver retains its storage-specific execution. [ChessDB Exec](https://crates.io/crates/chessdb-exec) supplies reusable execution primitives; it does not require a common storage engine.

- **Native reads:** metadata-first search, selective replay, ordered results and bounded parallel processing.
- **Interactive applications:** discover capabilities, request exact results and pagination, cancel work, or prepare a snapshot-bound opening explorer for repeated operations.
- **Direct exchange:** transfer structured logical records with explicit coverage, move trees and supported annotations without serializing them through PGN. PGN remains available as an export format.

| Crate | Responsibility |
|---|---|
| [`cbvault`](https://crates.io/crates/cbvault) | Public read-only API: classic/2CBH databases, CTG book probing/verification, search, game sinks, PGN and conversion |
| [`cbvault-format`](https://crates.io/crates/cbvault-format) | Binary records for `.cbh`/`.2cbh`, `.ctg` books and `.cbv`/`.cbz` archives |
| [`cbvault-chess`](https://crates.io/crates/cbvault-chess) | Legal move replay and 16-bit moves2 conversion using [`gigachess`](https://crates.io/crates/gigachess) |
| [`cbvault-cli`](https://crates.io/crates/cbvault-cli) | CLI for database inspection, CTG book probing/verification, PGN export and archive extraction |

No second chess engine is bundled. The library reads source databases without modifying them, leaving index/storage design to consumers.

## ForcePly ecosystem

CBVault is the native ChessBase reader and opening-book library.

- [ChessDB](https://github.com/forceply/chessdb) — Shared typed query, record and capability contracts.
- [GigaChess Rust](https://github.com/forceply/gigachess-rs) — Native chess rules, Board96 and moves2.
- [PgnVault](https://github.com/forceply/pgnvault) — Parse, validate, stream and edit PGN; optional native ChessDB driver.
- [ScidVault](https://github.com/forceply/scidvault) — Read SCID v3/v4/v5 and export fresh SI4 databases.

PgnVault is a separate PGN library; native emission is integrated in CBVault 0.8 and is not part of the 0.7 release. Choose only the libraries you need. Each is independently distributed; check the compatibility matrix before combining different published Rust versions.

[Explore ForcePly](https://forceply.com/libraries) · [Architecture and compatibility](https://forceply.com/developers#compatibility)

## Provenance and license — important

**cbvault is MIT-licensed and based on the MIT-era `cbformat` implementation from [oschess-cb-bridge](https://github.com/asavis/oschess-cb-bridge).** The pinned upstream foundations are:

- **Classic CBH:** MIT [v1.0.0, commit `ca9e8f8e`](https://github.com/asavis/oschess-cb-bridge/tree/ca9e8f8e4389edd6430f02a14b33ff53552bcadc).
- **Native 2CBH:** MIT [v1.0.3, commit `bffebfc4`](https://github.com/asavis/oschess-cb-bridge/tree/bffebfc498d52b4e4631aed32b2f8e8194d125ff).

**We did not copy, vendor, link or port the upstream code introduced after its switch to AGPL-3.0.** Later format observations were reconciled as independently verified facts, not source-code reuse. The MIT notice and modifications are tracked in the [provenance ledger](https://github.com/forceply/cbvault/blob/main/docs/provenance.md) and [third-party notices](https://github.com/forceply/cbvault/blob/main/THIRD_PARTY_NOTICES.md). The archive codecs were independently implemented from format facts. No ChessBase proprietary code or databases are distributed.

**License:** [MIT](https://github.com/forceply/cbvault/blob/main/LICENSE). Portions derive from MIT-era oschess-cb-bridge; see [third-party notices](THIRD_PARTY_NOTICES.md) and [the complete upstream MIT permission notice](LICENSE.oschess-cb-bridge). The credited cbh2pgn move-table material also retains [Dominik Klein’s complete MIT notice](LICENSE.cbh2pgn). Every published Rust and npm package carries these notices; downstream source or binary distributions must preserve them alongside CBVault's own license. ChessBase is a trademark of its owner; cbvault is independent and not affiliated with or endorsed by ChessBase.

## Contributing

The 0.6 public API is frozen for compatible maintenance. Read the [public contract](docs/public-contract-0.6.md) and [migration guide](docs/release-0.6.md) before extending the shared query surface. Contributions are welcome, especially reproducible format-compatibility reports, small redistributable test fixtures, correctness tests, performance comparisons and documentation. Start with [CONTRIBUTING.md](CONTRIBUTING.md) or [open an issue](https://github.com/forceply/cbvault/issues). Please avoid sharing copyrighted or private database contents; describe the affected format and version and provide a minimal legal fixture where possible.

## More information

[API guide](https://github.com/forceply/cbvault/blob/main/docs/bridge.md) · [CTG validation](docs/ctg-validation.md) · [Format specifications](https://github.com/forceply/cbvault/blob/main/SPEC.md) · [2CBH research and limitations](https://github.com/forceply/cbvault/blob/main/docs/format-spec-2cbh.md) · [Performance/codec reference](https://github.com/forceply/cbvault/blob/main/docs/cbv-reference.md) · [Changelog](https://github.com/forceply/cbvault/blob/main/CHANGELOG.md) · [Contributing](https://github.com/forceply/cbvault/blob/main/CONTRIBUTING.md)

Development plans: [roadmap](docs/roadmap.md), [public benchmark corpus](docs/benchmark-corpus.md), and [deferred write support](docs/future-write-support.md).
