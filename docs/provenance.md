# Provenance ledger

Every module in this repository belongs to exactly one of five regimes. This ledger
is normative: a change that adds or moves a module MUST add or move its row here
(AGENTS.md; the CI check of task 1.3 enforces the mechanical part).

## Regimes

| Regime | Sources | Allowed | Mechanics |
|---|---|---|---|
| **Port (MIT)** | `cbformat` in `oschess-cb-bridge` | copy + modify | Keep the upstream MIT notice; add a per-file "modified by cbvault" note; ledger row here; listed in `THIRD_PARTY_NOTICES.md` |
| **Clean-room** | A specification of *facts* written under the two-room protocol below (for `.cbv`/`.cbz`: `docs/format-spec-uncbv.md`) | implement from the specification alone | The implementer never sees the GPL source, never runs the GPL binary, and neither role sees the other's work; the specification is a reviewed, frozen artefact in `docs/`; parity against the reference run as a separate process is the acceptance test; ledger rows here; audit trail in `docs/research/03-clean-room-audit.md` |
| **Facts-only** | Morphy's `format/v1`/`format/v2`/modern specs, ChessBase help pages, public reverse-engineering threads, the ancestor's own `docs/format-notes.md` (MIT, for its *facts*) | Re-express facts in our own words and code | Cite the source per fact in `SPEC.md`; never copy text or code; raw format data (e.g. byte permutations) carries its source in the source file |
| **Oracle-only** | `scidb`/`cbh2si4`, `libcbh`, `uncbv`, `Source2Metal` (GPL), `asdfjkl/cbh2pgn` (MIT), `morphy` (unlicensed), ChessBase's own PGN exports | Run as separate processes in tests | Scripts under `scripts/oracles/`; env-gated (`CBH_ORACLE=1`); never linked, never vendored into the build; no code copied — the single exception is the 256-byte table data from the MIT `asdfjkl` project, attributed in `THIRD_PARTY_NOTICES.md` |
| **Original** | This project | — | Ledger row; no external source to cite |

Clean-room and Oracle-only are different regimes and must not be blurred. An
**oracle** supplies *behaviour* to compare against and is run, never read.
Clean-room work reads a GPL reference, but only in Room 1 and only to write down
facts; what reaches the tree is Room 2's implementation, written from the
specification alone.

The pinned ancestors for Port rows (`oschess-cb-bridge`, MIT, "Copyright (c) 2026 the oschess-cb-bridge contributors"):
- Classic `.cbh` baseline: commit `ca9e8f8e4389edd6430f02a14b33ff53552bcadc` (v1.0.0, 2026-09-27)
- 2CBH `.2cbh` foundation: commit `bffebfc498d52b4e4631aed32b2f8e8194d125ff` (annotated tag v1.0.3, 2026-09-28)
**License boundary:** only these pinned MIT-era ancestors were ported. No source code from upstream revisions after its subsequent switch to AGPL-3.0 is copied, linked, vendored or redistributed. New facts documented after that switch were independently established and implemented through the clean-room/facts-only processes above. This applies to classic CBH and modern 2CBH alike.

Historical local snapshot in `vendor/upstream-snapshot/`, classification in `docs/port-inventory.md`.

## `.cbv` / `.cbz` clean-room protocol

The container readers (`cbvault-format` archive reader, `.cbz` decryption, the
`Archive` façade) are **original** code written under this protocol:

1. **Facts first.** Before any implementation, `docs/research/00-cbv-facts.md`
   records every fact the implementation relies on — header fields, member table
   layout, block flags, compression modes, Huffman tables, `.cbz` DES key
   derivation — each with an evidence note: byte-level inspection with our own
   tools, output of `uncbv` run as a separate process, or a published description.
2. **No GPL reading while implementing.** `uncbv` (GPL-3.0) and other GPL sources
   are never opened during implementation; their *outputs* are compared after the
   fact. No identifiers, comments, tables or structure are copied.
3. **Implementation from the facts sheet only.** Code is written from
   `00-cbv-facts.md` and the change's own specification.
4. **Differential proof.** A real `.cbv` is extracted and its member bytes are
   compared (SHA-256) against `uncbv` output produced in a separate process;
   `.cbz` likewise with the password. The comparison is opt-in (`CBH_ORACLE=1`),
   never part of the default build.
5. **Damage and password tests are ours.** `WrongPassword`, truncated archives and
   malformed member tables are covered by our own fixtures (tasks 5.2, 6.3).
6. **Review gate.** The commit that lands the container reader is reviewed against
   this protocol; ledger rows stay **original** with the facts-sheet reference.

### The second round: the two-room clean room

The protocol above was enough to read the container and to decode mode `0x02` by
inference, and **not** enough to reach mode `0x03` — with the GPL source off
limits, the block framing had to be guessed from statistical evidence and was
not. So the process was tightened rather than the rule relaxed
(`openspec/changes/uncbv-clean-room-parity/`):

1. **Room 1 — the specifier** reads the GPL reference and writes
   `docs/format-spec-uncbv.md`: byte offsets, field widths, endianness,
   constants, algorithms as procedures, control flow as *observable behaviour*,
   and error conditions. No code, no pseudocode mirroring the source's structure,
   no identifier, module or file names, no comments, no error strings.
2. **The hygiene review** applies one test to every paragraph of that document:
   *could this sentence have been written by someone who never opened the
   reference?* If not, it comes out.
3. **Room 2 — the implementer** receives the frozen specification and the
   existing tree, and nothing else. It does not read the reference's source or
   tests, and does not run its binary.
4. **The parity run is the lead's**, after Room 2 finished — so the party that
   wrote the code never ran the program it is compared against.
5. **The audit trail** is `docs/research/03-clean-room-audit.md`, written after
   the fact and checked against the repository.

This is now the project's **template for any future parity work** against a
reference implementation whose licence forbids copying: the artefact is a
specification of facts, and the claim is behavioural parity, measured.
## Architecture decision records

`openspec/adr/` holds the decisions this tree is held to, each with the numbers
and the failure that motivated it:

| ADR | Decision |
|---|---|
| ADR-001 | Performance is a correctness constraint; the hot path allocates nothing, and an allocator count — not a clock — is the gate |
| ADR-002 | Measure on the real workload, in process, paired; gate every output-touching change on bytes, and treat a differing byte count as a finding |
| ADR-003 | A fast primitive that skips a cache a later call trusts is a bug: `play_fast`'s stale `checkers` under-disambiguated five games in eleven million |
| ADR-004 | The parallel export is byte-identical by construction: id-ordered chunks, private writers, one serial writer stage |

## Ledger

### Ported modules (MIT — `cbformat` @ `ca9e8f8e`)

State: `planned` until the porting task lands; then `ported`/`ported (chess swap)`.

| Ours | Upstream | Regime | State |
|---|---|---|---|
| `cbvault-format` — `file`, `codepage` | `file.rs`, `codepage.rs` | port | **ported** (2.1, 2.4); `file` extended with original zero-copy `mmap` reads (`memmap2`, default-on feature) in `maximum-single-thread-decode`; `codepage` extended with Windows-1251 Cyrillic auto-detection and ChessBase PUA symbol/figurine translation (`translate_pua` Table 5.2 from `2cbh-after-mit-facts.md`) |
| `cbvault-format` — `tables` (move-mode byte tables) | `cbh/tables.rs` | port (raw format data; MIT `asdfjkl/cbh2pgn` credit kept) | **ported** (0.6) |
| `cbvault-format` — `cbh::{bytes, record, entities, wide}` | `cbh/{bytes,record,entities,wide}.rs` | port | **ported** (2.1–2.3); `record` extended with original zero-copy `GameHeaderRef` in `maximum-single-thread-decode` |
| `cbvault-format` — `cbh::batch` | `cbh/mod.rs` (batching concepts) | port | **ported** (`fast-decode-and-parallel-replay`); extended with original zero-copy header borrowing and mmap span reads in `maximum-single-thread-decode` |
| `cbvault-format` — `cbh::{annotations, text, window}` | `cbh/{annotations,text,window}.rs` | port | **ported** (3.4–3.5, 4.1). `text.rs` and `window.rs` were later reorganised into the original `cbh/textblocks.rs` and `cbh/batch.rs`, which carry their own notices |
| `cbvault-format` — `cbh::moves` (record split, start decode) | `cbh/moves.rs` | port + chess swap (start board via `gigachess`) | **ported** (3.1, 3.3) |
| `cbvault-format` — `twocbh::{bytes, record, frame, entities, moves, header, segment, annotations}` | `v2/**` | port (MIT @ `bffebfc4`) | **ported & clean-room corrections** (`native-2cbh-readonly` tasks 2.1–2.4, 3.4). Checksum, framing, 192-byte headers (with Analysis and Guiding Text variants, result byte mapping), dynamic-endian `.2lid` containers with tournament `event_type` and source namebase, move record parsing, setup castling rights, and `.2cba` annotations (including TimeSpent layout, evaluation curves, game quotations), implemented strictly from facts in `docs/research/2cbh-after-mit-facts.md`. |
| `cbvault-format` — `game::{head, fields, entities}` | `game/{head,fields,entities}.rs` | port | **ported** (2.1–2.3) |
| `cbvault-format` — `game::{start, annotations}` | `game/{start,annotations}.rs` | port | **ported** (3.3, 4.1–4.2) |
| `cbvault-chess` — `movetable`, `v2` | `movetable/**`, `v2/**` | port + chess swap (`gigachess`, 16-bit `moves2`, king→rook castling `e1h1`/`e1a1`, `Board::play_fast`) | **ported** (`native-2cbh-readonly` task 2.2). The move-word table decodes 2CBH tokens into `moves2` currency directly without intermediate data structures. |
| `cbvault-chess` — `decode`, `pieces`, `tree`, `start` | `cbh/{decode,pieces}.rs`, `replay/**`, `game/start.rs` | port + chess swap (`moves2`, `gigachess` legality incl. null moves via `make_null_move`, king→rook castling, Polyglot keys) | **ported** (3.1–3.4) |
| `cbvault` — `view` | `view.rs` | port | **not ported**: no `view` module exists. The same role is filled by `cbvault::bridge` (the `Database` façade and its sink contract), which is original — see its row below |
| `cbvault` — `pgn::{san, tree, commands, comments, classic, mod}` | `pgn/**` | port + chess swap (streaming writer, SAN via `gigachess` at the boundary; null moves as `--`) | **ported** (3.5); extended with 2CBH streaming PGN writer in `native-2cbh-readonly` (task 2.5) |
| `cbvault-fixtures` — classic writer | `fixture_cbh.rs`, `fixture_cbh/builder.rs` | port + chess swap | **ported (0.6)** |
| `cbvault-fixtures` — 2CBH writer | `fixture_v2.rs` | port + chess swap | **ported** (`native-2cbh-readonly` task 2.5). Generates valid `.2cbh`, `.2cbg`, `.2cba`, and `.2lid` synthetic fixtures. |

### Facts-only records

| Fact area | Source | Where recorded |
|---|---|---|
| Classic `.cbh` records, `.cbg` framing, `.cba`, namebases, move modes | Morphy `format/v1` (unlicensed; facts only) + ancestor `docs/format-notes.md` (MIT facts) + our own file inspection | `SPEC.md` (0.5) |
| 2CBH `.2cbh` family, `.2lid`, `.2cba`, move words | Morphy `format/v2` (facts only) + ancestor `docs/format-notes.md` + our own file inspection | `SPEC.md` (0.5) |
| 2CBH post-MIT layout diffs, PUA glyphs, setup castling, annotation wire layouts | Room 1 reverse-engineering facts report | `docs/research/2cbh-after-mit-facts.md` (3.2) |
| `.cbv`/`.cbz` container layout, DES-CBZ scheme | File inspection of the local archive + `uncbv` outputs | `docs/research/00-cbv-facts.md` (0.3) |
| Real-database behaviours (holes, `.ini`, dual-format pairs) | Our own measurements on local assets | `docs/research/01-real-database-report.md` (0.4, 0.8) |
| Byte-order/codepage behaviours of old databases | Public discussions, our measurements | `SPEC.md` (2.4) |
| 2CBH revision 6 (208-byte `.2cbh` records) and quoted games' source title, publisher and annotator | Our own byte inspection of the local Mega Database 2026 and 2027; quotation fields cross-checked between the two editions. No third-party reader consulted | `docs/format-spec-2cbh.md`, `openspec/changes/read-2cbh-revision-6/design.md` |

### Oracle-only tooling

| Tool | License | Use | Gate |
|---|---|---|---|
| `uncbv` | GPL-3.0 | `.cbv`/`.cbz` extraction diffs; container facts via outputs | `CBH_ORACLE=1` |
| `scidb` (`cbh2si4`) | GPL-2.0 | Independent classic decode/`si4` diff | `CBH_ORACLE=1` |
| `asdfjkl/cbh2pgn` | MIT | Independent `.cbh`→PGN diff; table data (attributed) | `CBH_ORACLE=1` |
| `morphy` | unlicensed | Optional third decode/PGN diff | `CBH_ORACLE=1` |
| ChessBase exports (`.pgn`, `.html`) | proprietary output | Golden equality for real games (local-only) | local env, never committed |

### Original modules

| Ours | Notes |
|---|---|
| Workspace layout, `rustfmt.toml`, shared lints (`Cargo.toml`) | Original; conventions adapted from the ancestor (max width 120, small heuristics Max); nothing copied |
| `cbvault-format::error` — typed `Error`/`Result`/`Role` | Original (task 1.2); no panics on damaged input |
| `cbvault-format::cbh::flags` (`.flags`) | Original (task 2.2): layout and the Top Games bits established from the local Mega Database 2025 (facts in `SPEC.md` §2.4 and the real-database report); the ancestor lists `.flags` but reads it nowhere |
| `cbvault-format::cbh::textblocks` (`.cbl`) and `cbh::texttable` (`.cbtt`) | Original (task 2.3): record framing from our inspection of the local Mega 2025; the ancestor reads neither; `.cbtt`'s record content stays unverified (`SPEC.md` unknowns) |
| `cbvault-format::cbh::entities` reading of `.cbe` (teams) | The file uses the ancestor's entity-file framing; reading it as the teams namebase is ours (task 2.3) |
| `cbvault-format` — archive reader (`.cbv`, `.cbz`) | Written from the published format facts; see the two-room protocol above. The `.cbz` scheme was established against a sample/plaintext pair in the oracle's fixtures (`small.cbz` / `decrypted_small.cbv`); the oracle's source was never opened |
| `cbvault-format::archive::codec` — the block walk and the `Codec` seam | **Written from `docs/format-spec-uncbv.md`** alone (`uncbv-clean-room-parity`), the specification being a statement of format facts. Block framing (`u16 LE` payload length, unnamed word, payload whose first byte is the mode) and the mode-per-block rule |
| `cbvault-format::archive::lz` — mode `0x01`, and mode `0x03`'s second stage | As above, from the specification: 16-bit control words, up to 16 tokens per group most-significant-bit first, the tag-nibble length and offset encoding, the whole-member window and the unit copy |
| `cbvault-format::archive::huffman` — mode `0x02`, and mode `0x03`'s first stage | As above, from the specification. It supersedes the earlier `huffman` row (below), whose block structure came from a public reverse-engineering write-up; both decoders are verified against the reference process's output and the owner's extracted files, and every measurement is in `docs/cbv-reference.md` |
| `cbvault-format::archive::blocks` — the block builders the container tests encode from | As above, from the specification: it writes synthetic blocks so the tests state their expected output instead of asserting against a blob. No real archive's bytes are copied into a fixture |
| `cbvault-format::des` — the `.cbz` key derivation | Written from the format facts (`docs/format-spec-uncbv.md` §7.1) and `docs/cbv-reference.md` §9. **Corrected after first landing**: the reader originally zero-padded a short password and truncated a long one, both wrong; it now repeats below eight bytes and folds above eight, verified against three samples exercising one rule each. The FIPS 46-3 tables and the cipher are written from the published standard |
| `docs/research/02-cbv-state-of-the-art.md` — the landscape survey | Facts-only: public documentation, the oracle's public README and `Cargo.toml`, public reverse-engineering, and measurements taken on the owner's own archive. No GPL source was read to produce it. |
| `docs/format-spec-uncbv.md` — the specification the codec was written from | written by an agent that read the GPL reference, and constrained to facts — offsets, widths, constants, algorithms as procedures, observable behaviour. Reviewed by the hygiene test ("could this sentence have been written by someone who never opened the reference?") and frozen before Room 2 started. Its scope, including what it does *not* establish, is in the document itself |
| `docs/cbv-reference.md` — the normative `.cbv`/`.cbz` format description | Original, written in this repository from `docs/format-spec-uncbv.md` and our own measurements; every claim in it is falsifiable and most were falsifiable before it was written (§11) |
| `docs/research/03-clean-room-audit.md` — the two-room audit trail | Original, written after the fact by the lead and checked against the repository: who filled which room, what the barrier was, and what parity was and was not measured |
| `cbvault-format::archive::huffman` — the mode-2 member codec (earlier landing) | Like the reader above: written from the format facts. The block structure came from a public reverse-engineering write-up (CC BY-SA, `reverseengineering.stackexchange.com` q8593, a facts-only source under this ledger); it was then **verified** against the oracle's output and the owner's extracted files, and every measurement it relies on is in `docs/format-spec-cbv.md`. **Superseded** by the two-room `archive::huffman` row above |
| `cbvault` — `Database`, `GameIter`, `decode_game_into`, archive façade | Task 6.1, 5.3 |
| `cbvault::replay` — `verify_parallel`, Rayon chunk worker | Original (`fast-decode-and-parallel-replay`) |
| `cbvault::pgn::parallel` — `export_parallel` / `export_range`, Rayon export pipeline | Original (`pgn-export-sota-performance`): modelled on our own `replay::verify_parallel`, byte-identical to the sequential writer by construction (id-ordered chunks, one `write_all` per chunk) |
| `cbvault-format::cbh::bytes::NameBuf`, `Entities::player_into` / `tournament_into`, `EntityFile::data_ref` | Original: the mmap-borrowed entity record and the reusable name buffer; the decode rules are `text()`'s, unchanged |
| `cbvault-chess::start::StartCache`, `standard_board`, `start_board_cached` | Original: gigachess parses a FEN in `Board::startpos()`, so the standard board is built once per process and set-up/Chess960 boards are cached per start |
| `MoveSink::wants_checkers` | Original: the contract that a sink reading the cached `checkers` (as `check_mate_suffix` does) gets a `Board::play` walk rather than the stale-cache `play_fast` |
| SAN rendering in the writer (`move_to_san_body` + `check_mate_suffix`) | gigachess 0.1.6 (MIT, `itshak/gigachess-rs`); the *split* is upstream's, the ancestor's `write_san_body` / `write_check_suffix` shape was read as a design oracle only — no ancestor code copied. The 0.1.6 disambiguation (ask each candidate directly instead of a full legal movegen) was written here from the pre-filter's exactness, after the `cbvault` study showed the ancestor's cheaper test produces the same qualifiers: gigachess change `turbochess-rs-san-disambiguation-direct`, verified by `tests/san_disambiguation_property.rs` (a movegen oracle over 200,000 moves) and, here, by the gold comparison (407,350 of 419,385 games, unchanged) |
| `cbvault-cli` — `info`, `verify`, `pgn`, `games`, `archive` | Task 5.3, 6.4 |
| `cbvault-format::ctg` (`position`, `moves`, `stats`, page walk) — ChessBase opening books | Original clean-room implementation contributed by [Tulio Vianna](https://github.com/tuliovianna-lab) in [PR #8](https://github.com/itshak/cbvault/pull/8); further compatibility/regression fixes were added by the maintainer with the contributor's permission. Every fact was established by byte probes of books the contributor holds, with the evidence and counts in `docs/research/ctg-observations-2026-11-14.md`. The 2007 partial specification that the Chess Programming Wiki cites was unreachable and was **not** read. No CTG implementation was read: not `sshivaji/ctgreader` (labelled MIT, but its CTG code comes from the unlicensed Daydreamer, which credits Brutus), not `ctgexporter`, not `jja` (GPL-3). The move table was derived by intersecting candidate meanings over occurrences and then by child-position existence. The move symbols, both sides' ratings, N and the move colours (`colour`) were matched against ChessBase's own display of the contributor's books (screenshots), not taken from any documentation |
| `cbvault-chess::ctg` — stored form (colour flip, mirror), keys, move decoding | Original; same evidence. Verified on the whole probed book: 27,592,793/27,592,793 keys round-trip and 28,264,190/28,264,190 decoded moves lead to a position that is in the book |
| `cbvault::book` — `Book`, the in-memory index, `probe`, `verify`; `cbvault-cli` `book` | Original. The index hash (FNV-1a + SplitMix64) is this crate's own choice; the book's `.cto` hash is not established and is not used |
| `cbvault::query` — the "Game data" search; `cbvault-cli` `search` | Original contributor work by Tulio Vianna (PR #9, `search-game-data`); maintainer adaptation in `integrate-game-data-search-v03` shares the bridge execution and canonical entity/replay readers. The fields and their meanings are those of ChessBase's own search dialog as a user sees it; the matching rules are checked against the counts ChessBase gives on a test database. One format fact was established here from the reference database: a 2CBH header's annotator id indexes the **player** table (annotator ids name players such as "ChessBase" and "Kasparov") |
| `cbvault::query::PositionQuery` — partial-board search | Original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab) in [PR #11](https://github.com/itshak/cbvault/pull/11), integrated by the maintainer in PR #12. Canonical semantics, independently replayed python-chess witnesses and exact ChessBase membership comparisons are documented in [search-validation.md](search-validation.md) and ADR-009. No third-party position-search implementation was read. |
| Material search (original PR #16; now shared predicate) — material and pawn-structure search | Original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab). The meaning of each box comes from ChessBase's public help (ChessBase 18 help, "Material search"; ChessBase 9 workshop articles) and, where the help is silent, from counts the contributor measured with ChessBase on a database they hold, listed in [search.md](search.md). No third-party material-search implementation was read. |
| `cbvault-cli` `search` — the "Annotations" page options (`annotations.rs`) | Original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab) (`search-annotations`). Box meanings come from ChessBase's public help ("Search mask – Annotations", ChessBase 18) and the shared ChessDB 0.4 annotation contract; the symbol table is the PGN standard's NAG list. Open points were measured as ChessBase totals on a database the contributor holds, listed in [search.md](search.md#the-annotations-page). No third-party annotation-search implementation was read. |
| `cbvault` `query/manoeuvre.rs`, `NativeQuerySession::search_manoeuvre` and the CLI `manoeuvres.rs` — the "Manoeuvres" page | Original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab) (`search-manoeuvres`). Box meanings and the step notation come from ChessBase's public help ("Manoeuvres", ChessBase 18) and from searches the contributor ran in ChessBase '27 over games invented for the purpose, listed in [search.md](search.md#the-manoeuvres-page). Move facts come from GigaChess. No third-party manoeuvre-search implementation was read. |
| `cbvault` `query/tactics.rs` — the "Tactics" boxes of that page | Original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab) (`search-manoeuvre-tactics`). The definitions are the classical ones of chess literature made explicit; the box names and letters are those ChessBase '27 shows. Exchange evaluation, pins and x-rays come from GigaChess (MIT). Black-box counts from ChessBase measure the distance and did not shape the code. |
| `cbvault` `query/attack.rs`, `NativeQuerySession::search_attacks` and the CLI `attacks.rs` — the "Attacks" page | Original contribution by [Tulio Vianna](https://github.com/tuliovianna-lab) (`search-attacks`). Box meanings come from ChessBase's public help ("Attacks", ChessBase 18) and from searches the contributor ran in ChessBase '27 over random games generated for the purpose, listed in [search.md](search.md#the-attacks-page). Attack geometry comes from GigaChess (MIT). No third-party attack-search implementation was read. |
| `cbvault-chess` — gigachess bridge helpers (start boards, key alignment) | Task 3.3 |
| `scripts/oracles/**`, `scripts/fetch-ancestor.sh`, benchmark harness | Tasks 0.4, 0.7, 6.2 |
| `crates/cbvault-format/fuzz/` (`cbh_record`, `cbg_framing` targets + seed corpus) | Original (`low-memory-footprint` tasks 3.1–3.2): harness calls only the public `GameHeader`/`GameMoves` readers over fuzzer bytes; seeds are zeros, ones and a minimal record head, no database bytes |
| CI workflow, including the one-chess-core guard | Task 1.3 |
| `docs/**`, `SPEC.md`, fixtures builder glue | Tasks 0.5, 0.6 |


- `cbvault-format/src/ctg/cto.rs` (`NativeDirectory`, `native_hash`, `SlotTable`, `validate_headers`, `validate_directory_bytes`): Original clean-room Rust implementation written in `cbvault` from documented Sesse v0.2 CTG public-domain specification notes and independently verified empirically against 9 local `.ctg`/`.cto`/`.ctb` books (`0` missed or ambiguous routes across `228,697,037` positions).
- `cbvault/src/book.rs` (`NativeBook`, `NativeProbe`, `AdaptiveBook`, `LookupMode`, bounded `build_index`, duplicate-key checks): Original clean-room `cbvault` code, verified via differential comparison against scan-based `Book` and physical enumeration.

- `cbvault/src/failures.rs`: original bounded deterministic diagnostic heap; no third-party code.
- `cbvault-format::cbh::cbj` (`.cbj` team IDs, 64-bit offsets, `GameId`): original clean-room implementation verified against local Mega Database files and exports.
- `cbvault-format::game::annotations::training` (`0x09` training decoder), `cbvault-format::game::annotations::details` (`0x08`/`0x14`/`0x15`/`0x18`/`0x1c`/`0x20`/`0x22`/`0x23`), and `cbvault-format::game::guiding` (`GuidingText` `v1`/`v3`/`v5`): original clean-room implementations derived from empirical inspection of local ChessBase databases and exports.

The classic namebase consolidation reuses the existing attributed MIT-derived format parser and original bridge implementation; no additional upstream code was imported.

### Unicode normalization in Game Data search

The external registry dependency `unicode-normalization` 0.1.26 provides
Unicode canonical decomposition/composition and combining-mark classification.
It is licensed (MIT OR Apache-2.0) AND Unicode-3.0; no dependency implementation
or Unicode data tables are copied into the cbvault tree. CBVault's own code
remains MIT. The original contributor's explicit Latin letter expansions
are retained; non-Latin marks remain significant.

- query/native.rs: original coordinated P0 native header adapter; historical shared query contracts from MIT PlyByte chessdb-core-poc 4b6b462; current contracts and optional execution primitives from MIT chessdb and chessdb-exec 0.4.0 (including `PreparedOpeningExplorer`, `NativeHeaderExpr` 2-bit entity truth maps, and zero-allocation `KernelSink` over `MainlineKernel`). Existing CBVault native header/namebase paths reused. The coordinated candidate retains PR #16 ancestry and contributor CLI parsing, with canonical predicate semantics from the shared PlyByte pin a8226404199d97de4160e0cd15ee8588090c18eb. PR #17 guide and roadmap retain Tulio Vianna authorship. Native annotation-only access extends the existing attributed decoders.

### Canonical logical exchange and borrowed native visitors

| Module | Regime | Repository introduction and source boundary |
|---|---|---|
| `cbvault/src/logical.rs` | Original | `cdef25c`; native logical projection into the shared ChessDB schema, using existing attributed format readers |
| `cbvault/src/bridge/annotation_view.rs` | Original | `ed0b496`; selective native annotation facts, derived from existing native annotation primitives |
| `cbvault/src/bridge/variation_view.rs` | Original | `3d27ad6`; borrowed line visitation through the existing native decoder |
| `cbvault/src/failures.rs` | Original | `1c3ccf8`; bounded typed failure diagnostics |

Introduction commits are repository-history evidence; existing ported format
readers retain their preceding ledger entries. Shared ChessDB 0.4 contracts
are registry dependencies, not vendored source. Independent provenance
review of these additions remains required for final publication.

### Native PGN emission adoption (`adopt-pgnvault-native-emission`)

| Module | Regime | Boundary & dependency |
|---|---|---|
| `crates/cbvault/src/pgn/mod.rs` | Original native producer adapter | Decodes CBH/2CBH headers, namebases, move streams (`cbvault-chess` over `gigachess =0.6.0`), and binary annotations; delegates PGN serialization to `pgnvault-core =0.2.0` (MIT, core-only, no `pgnvault-driver` dependency). |
| `crates/cbvault/src/pgn/parallel.rs` | Original | Preserves ADR-004 id-ordered Rayon wave scheduler; recycles classic `ClassicExportChunk` state (output buffer + `PgnWriter` + decode scratch) and writes directly into chunk buffers. |
| `crates/cbvault/src/pgn/split.rs` | Delegation facade | Delegates `split_game_ranges` and `split_games` directly to `pgnvault_core::scan::{split_game_ranges, split_games}`. |

### PgnVault Core 0.4 convergence (development proposal)

The pure `converge-pgnvault-040` candidate keeps all native producer runtime code unchanged and pins the exact published Core 0.4.0 registry checksum `6f4ff0814d06919a9f4f06d92788814ced55e373c34490f62b793e91d9bfca81`. No PgnVault driver package, second chess implementation or unpublished dependency is introduced. Existing legacy unchecked styling remains explicit; the separate PgnVault checked legacy-fidelity policy proposal addresses inherited malformed/lossy cases without altering legitimate historical output. Only the published tag/registry release determines a consumer's available version.


### CBVault 0.10 candidate: portable bindings and checked tag policy

The original CBVault binary producer remains responsible for interpreting
ChessBase records, entity bytes and annotations. All admitted PGN emission
uses the published MIT PgnVault Core 0.4.1 archive
`eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a`;
GigaChess 0.6.1 archive
`5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f`
is the single chess engine. The earlier isolated 092d Git-patch experiment
is not merged; only the independently qualified native checked-tag call
sites and tests are ported to the released API. No new restricted upstream
comparator source is consulted.

The portable adapter, worker/host transport, CP1253 opt-in, and bounded
manoeuvre refinements are original implementation work. PR #28's two
original commits preserve Tulio Vianna's authorship. The npm fixture models
a general desktop import contract with independently generated records;
no third-party consumer source or private data was reused. Public Lichess
CC0 and maintainer-created corpus fixtures are separately checksum-admitted;
the repository includes raw measurements, not corpus files. MIT Rust
dependencies retain their source licenses; the generated npm archive
includes checksum-resolved runtime dependency notices.

### Distribution and current per-file attribution inventory (0.10.1)

Issue #30 highlighted missing archive notices and incomplete source copyright
headers. The following surviving source paths are the union of existing
explicit port declarations, already retained copyright headers, and the
ledger-confirmed 2CBH orchestration/segment and chess tree ports. They carry
the original exact MIT copyright line plus a modification notice. The pinned
upstream permission text is shipped as `LICENSE.oschess-cb-bridge`;
`THIRD_PARTY_NOTICES.md` records scope and contributors. The guard uses this
explicit path inventory without assigning upstream ownership to original
modules merely mentioning the reference.

- `crates/cbvault-chess/src/decode.rs`
- `crates/cbvault-chess/src/lib.rs`
- `crates/cbvault-chess/src/movetable/mod.rs`
- `crates/cbvault-chess/src/movetable/pieces.rs`
- `crates/cbvault-chess/src/pieces.rs`
- `crates/cbvault-chess/src/start.rs`
- `crates/cbvault-chess/src/tree.rs`
- `crates/cbvault-chess/src/v2.rs`
- `crates/cbvault-fixtures/src/classic/builder.rs`
- `crates/cbvault-fixtures/src/classic.rs`
- `crates/cbvault-fixtures/src/lib.rs`
- `crates/cbvault-fixtures/src/twocbh.rs`
- `crates/cbvault-format/src/cbh/annotations.rs`
- `crates/cbvault-format/src/cbh/batch.rs`
- `crates/cbvault-format/src/cbh/bytes.rs`
- `crates/cbvault-format/src/cbh/entities.rs`
- `crates/cbvault-format/src/cbh/mod.rs`
- `crates/cbvault-format/src/cbh/moves.rs`
- `crates/cbvault-format/src/cbh/record.rs`
- `crates/cbvault-format/src/cbh/wide.rs`
- `crates/cbvault-format/src/codepage.rs`
- `crates/cbvault-format/src/file.rs`
- `crates/cbvault-format/src/game/annotations/mod.rs`
- `crates/cbvault-format/src/game/annotations/quote.rs`
- `crates/cbvault-format/src/game/annotations/timing.rs`
- `crates/cbvault-format/src/game/entities.rs`
- `crates/cbvault-format/src/game/fields.rs`
- `crates/cbvault-format/src/game/head.rs`
- `crates/cbvault-format/src/game/mod.rs`
- `crates/cbvault-format/src/lib.rs`
- `crates/cbvault-format/src/tables.rs`
- `crates/cbvault-format/src/twocbh/annotations.rs`
- `crates/cbvault-format/src/twocbh/bytes.rs`
- `crates/cbvault-format/src/twocbh/entities.rs`
- `crates/cbvault-format/src/twocbh/frame.rs`
- `crates/cbvault-format/src/twocbh/header.rs`
- `crates/cbvault-format/src/twocbh/mod.rs`
- `crates/cbvault-format/src/twocbh/moves.rs`
- `crates/cbvault-format/src/twocbh/record.rs`
- `crates/cbvault-format/src/twocbh/segment.rs`

The historical port map includes paths that were reorganized or replaced.
The original `cbh/textblocks.rs`, `cbh/texttable.rs`, `cbh/cbj.rs`, CTG and
archive clean-room modules remain original. The original native producer
`pgn/mod.rs` replaced the historic ported writer modules, as documented above;
`pgn/parallel.rs` and `pgn/split.rs` likewise are original/delegation.
The facade crate's top-level documentation credits its dependencies' ported
portions rather than treating the independent facade as a port. The
original port inventory describes planned selective adaptation of tests,
not a proof each present test file is copied. No blanket copyright assignment
is inferred from test names; preserve any proven ported-source notices if
additional lineage is established.
