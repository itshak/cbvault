## Evidence

All facts come from byte inspection of the licensed local Mega Database 2026
(revision 5) and Mega Database 2027 (revision 6) sets. No database content is
committed; the tests use generated fixtures.

- `.2cbh`: the 2027 file header states 208 at `0x0a` and 6 at `0x0d`. Each
  208-byte record's first 192 bytes hold every revision-5 field at the same
  offset; the remaining 16 were observed as eight `ff` bytes and a
  little-endian 64-bit integer, usually 88. `.2cbg` states version 6 with
  unchanged framing; `.2cba` and `.2lid` open unchanged.
- Quotations (`0x13`): after the event come 12 bytes (the date and event
  type first), the source title, the publisher, 10 bytes, the annotator, and
  25 bytes holding the ratings (0, 2), result (6), round (15) and subround
  (16). The three strings have a one-byte length that counts the NUL. A
  block that states its own length follows, then the set-up flag. Empty
  strings (`01 00`) put the ratings and block length at the old fixed offsets
  (28 and 53 bytes after the event); filled strings shift both.
- A contributor run of whole-set `cbvault verify` on the licensed Mega
  Database 2027 (Linux x86-64, December 18, 2026, revision-6 reader at
  `209c623`) reported 12,605,522 records, 12,603,309 games and zero failures.
  In this check `verify` validates headers and move replay; it does not verify
  quotation output or PGN parity against ChessBase.
- CBVault's PGN writer uses `Quotation::parse_v2` for the quotation's text
  label. `parse_v2_with_moves` also decodes the embedded moves and optional
  setup position, but the PGN writer does not emit that move stream. Comparing
  exports of the same licensed games would require an independent reference
  export, such as one made with
  [ChessBase's PGN export](https://help.chessbase.com/CBase/18/Eng/saving_games_in_pgn.htm).

### Quotation counts

One contributor run on the licensed sets (Linux x86-64, Rust 1.100.1,
December 20, 2026, reader `ccf451b` compared with the `39bddee` decoder)
walked game-referenced `.2cba` frames and fed the same `0x13` payloads to both
versions of `parse_v2_with_moves`.

| Set | Walked `0x13` items | With marker `1` | Marker `1` with ≥1 filled string | Recognized quotation header (either decoder) | `parse_v2_with_moves` old | `parse_v2_with_moves` new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mega Database 2026 | 19,725 | 19,725 | 0 | 19,629 | 19,629 | 19,629 |
| Mega Database 2027 | 249,793 | 249,793 | 229,457 | 249,634 | 20,324 | 249,634 |

The marker is not sufficient to identify a quotation: the `0x13` item can
also hold ordinary metadata. The decoders expect `[1, 1]` or `[1, 2]` and at
least one player surname. All 19,629 recognized 2026 quotations returned the
same header, setup and moves in both decoders. The 2027 walker stopped early
in one annotation frame after an item error; all referenced frames opened.
The table counts items the walker actually yielded, not annotations after an
error. These are decoder counts, not PGN parity measurements.

## Decisions

- Read the first 192 bytes of a revision-6 record rather than widen
  `GameHeader`: every consumer keeps its 192-byte record type, and the 16
  trailing bytes stay unknown instead of guessed.
- One place knows the stride. Code that borrowed header windows straight from
  the mapping now asks `Headers::mapped_records`, which only borrows packed
  192-byte records. A revision-6 window is copied: from the mapping when the
  file is mapped, otherwise 64 records per positioned read rather than one
  read per record.
- Skip the quotation's self-sized block by its length rather than walk its
  inner fields: its inner layout differs between the two sets and nothing
  reads it.
- Do not expose the source title, publisher and annotator on `Quotation`:
  adding public fields to that struct would break consumers that build it.
  Instead, provide additive helpers (`Quotation::chessbase_text_with_source_into`
  and `Quotation::parse_v2_chessbase_text_into`) so PGN export emits the
  ChessBase-verified `<source>` and `[<annotator>]` suffix without breaking the
  `Quotation` struct layout.

## Maintainer qualification and follow-up fixes (Mega Database 2027 + ChessBase 18)

Original revision-6 header and quotation support was contributed by José Antonio
Aguilar (`jaguilar992`, PR #25). Maintainer qualification on top of CBVault 0.8.0
(PgnVault Core 0.2.0 native emission) independently reproduced all counts on a
local licensed Mega Database 2027 (Apple Silicon macOS, December 26, 2026) and
compared 24 targeted games against ChessBase 18 PGN exports:

- **Record classification (12,605,522 data records):** 12,603,309 active `Game`,
  1,850 active `Text` (guiding text), 363 active `Analysis`, 0 deleted, 0 unknown.
- **Full `cbvault verify` (both mapped and `--no-mmap`, 8 threads):** 12,605,522
  records, 12,603,309 games, 1,850 guiding texts, 363 analysis (`unknown_kind`),
  6,136 Chess960, 2,721 setup positions, 991,258,401 main-line plies
  (1,005,053,846 total plies), **0 failures** in both modes (8.80 s mapped cold,
  4.43 s positioned warm).
- **Independently reproduced `0x13` quotation counts:** 249,793 walked `0x13`
  items (249,793 marker 1; 234,647 `[1, 1]`, 15,146 `[1, 2]`), 229,457 with ≥1
  filled string, 249,634 recognized by `parse_v2` and `parse_v2_with_moves`,
  15,162 carrying embedded moves (11 with filled strings), 1 carrying a setup
  board, 158 unnamed `[1, 1]` items, and 1 unnamed `[1, 2]` item.
- **Three maintainer follow-up fixes verified against ChessBase 18:**
  1. **Quotation `<source>` and `[<annotator>]` in PGN:** ChessBase 18 exports
     the non-empty source title and `[annotator]` (`[Last,F]` when
     comma-separated, verbatim otherwise) after the round, while omitting the
     publisher and **never** emitting embedded quoted move lines in PGN.
     Implemented via additive `Quotation::chessbase_text_with_source_into` and
     `Quotation::parse_v2_chessbase_text_into` (preserving `Quotation` struct
     compatibility and byte-identical Mega 2026 / classic output).
  2. **Unnamed `[1, 2]` `0x13` payload:** One Mega 2027 game carries a
     structurally valid `[1, 2]` `0x13` payload with empty player surnames and
     10 embedded moves. ChessBase 18 omits it cleanly; `Quotation::parse_v2_chessbase_text_into`
     validates the complete trailing structure of unnamed payloads before
     returning `Some(false)`, returning `None` on truncated or malformed inputs
     (preserving `Quotation::parse_v2`'s partial-header behavior for named
     quotations).
  3. **`.2cba` type `0x000a` (opaque known framing):** One Mega 2027 game
     carries 10 items of type `0x000a` (`i32 LE` byte length + payload bytes,
     observed carrying WDL JSON, + 4-byte trailer). ChessBase 18 omits it in
     PGN; CBVault walks `0x000a` as opaque `Annotation::Other { code: 0x0a, .. }`
     (not a decoded evaluation API) while rejecting negative, oversized, or
     truncated-trailer payloads.
- **Full Mega 2027 PGN stream export after fixes (8 threads):** 12,605,522
  records (12,603,672 games+analysis, 1,850 guiding texts), **8,843,136,403
  bytes**, **0 failures** in both mapped and positioned `--no-mmap` modes, with
  matching full-stream SHA-256
  `f9ad894dd13b93f01a205da58822b42942e1c65abda183c4074c7077e9d34e6b`.
- **Full Mega 2026 PGN stream parity (v0.8.0 vs 0.9.0, 8 threads):**
  11,743,083 records; prefix `1..=5561105` and suffix `5561107..=11743083`
  produce identical SHA-256 digests (`e0855b296bf4aa45d1c91199e6f02613fe1ac3053fe164d3655edd554015d998`
  and `137e40e553675b864a056979f64875fa335958fd1ff60cb7b33f1686f0ce0485`), while
  game `5561106` (which previously failed in v0.8.0 with an unnamed `[1, 2]`
  quotation payload) now exports cleanly, bringing Mega 2026 from 1 failure to
  **0 failures**.
- **24-record ChessBase 18 clipboard PGN semantic comparison:** Zero unexplained
  semantic differences across 24 targeted records (quotations with/without
  filled strings and embedded moves, following annotations, rare `0x03` symbol
  bytes including `$130`/`$133`/`$136`/`$165`, multilingual comments, training,
  setup position, analysis record, boundary IDs, and both previously failing
  games). Excluded presentation differences are documented explicitly: ChessBase
  18 clipboard copy omits GUI annotations (`[%csl]`/`[%cal]`/`[%mdl]`/`[%tqu]`/
  `[%evp]`), formats elapsed move time as bare seconds rather than `[%emt]`,
  over-disambiguates pinned pieces in SAN (`Nge2` vs minimal `Ne2`), and writes
  `Z0` instead of `--` for null moves. This does not claim full-database
  ChessBase PGN byte parity.
- **Paired synthetic benchmark (`rich-100000`, v0.8.0 vs 0.9.0):** All 6 cells
  in the 7-pair run produced identical SHA-256 (`60fb20a5261a`). A controlled
  15-pair interleaved repeat of `rich cbh T=4 mmap` measured median wall
  `484.8 → 483.4 ms` (−0.28%), p95 `505.0 → 510.0 ms` (+0.99%), median CPU
  `1690.0 → 1683.1 ms` (−0.41%), and median RSS −0.38%.
