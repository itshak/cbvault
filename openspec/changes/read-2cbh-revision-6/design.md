## Evidence

All facts come from byte inspection of the licensed local Mega Database 2026
(revision 5) and Mega Database 2027 (revision 6) sets. No database content is
committed; the tests use generated fixtures.

- `.2cbh`: the 2027 file header states 208 at `0x0a` and 6 at `0x0d`. Each
  208-byte record's first 192 bytes hold every revision-5 field at the same
  offset; the remaining 16 were observed as eight `ff` bytes and a
  little-endian 64-bit integer, usually 88. `.2cbg` states version 6 with
  unchanged framing; `.2cba` and `.2lid` open unchanged.
- Quotations (`0x13`, every one with a `1` marker): after the event come 12
  bytes (the date and the event type first), the source title, the publisher,
  10 bytes, the annotator, and 25 bytes holding the ratings (0, 2), the result
  (6), the round (15) and the subround (16). The three strings have a one-byte
  length that counts the NUL. A block that states its own length follows, then
  the set-up flag.
- All 19,725 quotations in Mega Database 2026 have the three strings empty
  (`01 00`), which puts the ratings 28 bytes after the event, where the
  existing decoder reads them, and the block length 53 bytes after it, where
  the fixed reads summed to.
- In Mega Database 2027, 229,457 of 249,793 quotations fill at least one string.
  Read at the old fixed offsets, none has a plausible rating pair and result;
  read after the annotator, 229,449 do (the other eight carry ratings such as
  100 or 221). Of 2,706 quoted games with filled strings that also appear in
  Mega Database 2026 (same players, date and event type), 2,273 agree on every
  field with the 2026 copy at the new offsets and none at the old ones; the
  rest differ in round or result only (several games of a match share the
  key) or in a corrected rating.
- Over both whole sets the old and new `parse_v2_with_moves` agree on every
  2026 quotation, and the new one decodes the 2027 quotations the old one
  could not: see the counts in `tasks.md`.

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
