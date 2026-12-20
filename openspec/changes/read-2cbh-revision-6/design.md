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
