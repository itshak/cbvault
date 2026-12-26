# Read 2CBH revision 6 (Mega Database 2027)

## Why

Mega Database 2027 ships only as 2CBH, and its `.2cbh` is a new revision:
the file header states revision 6 at `0x0d` and a record size of 208 at
`0x0a`. CBVault refuses to open it (`.2cbh record size 208, expected 192`).
Its quoted games (`.2cba` type `0x13`) also fill three strings that Mega
Database 2026 leaves empty, and both quotation decoders read past them with
fixed offsets: the annotation walk fails on the item, and the PGN text of a
quotation would show bytes from the wrong place as ratings, result and round.

## What Changes

- `twocbh::Headers` accepts a stated record size of 192 or 208, checks the file
  is whole records of that size, and reads the first 192 bytes of each record.
  Any other size is still refused.
- `twocbh::Headers::mapped_records` borrows packed 192-byte records from the
  mapping and returns `None` for revision 6. The bridge, the verifier and the
  parallel PGN export borrow header windows through it instead of slicing the
  mapping themselves, so no path reads a 208-byte file as 192-byte records.
- The `.2cba` walk and `Quotation::parse_v2` / `parse_v2_with_moves` read the
  quoted game's source title, publisher and annotator by their length, take
  the ratings, result and rounds relative to the annotator, and skip the
  following block by its stated length.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `cbvault`: 2CBH header records may be 208 bytes (revision 6); quoted games
  may carry a source title, publisher and annotator.

## Impact

For the Mega Database 2026 quotations observed in the contributor run,
the three strings are empty and the revised decoder reads the same fields as
before (see [counts and limits](design.md#quotation-counts)). Additive public
item: `twocbh::Headers::mapped_records`. The error text for an
unsupported record size changes. The trailing 16 bytes of a revision-6 record
and the inner layout of the quotation's self-sized block stay uninterpreted.
