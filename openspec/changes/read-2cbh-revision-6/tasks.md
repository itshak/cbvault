# Tasks

## 1. Evidence
- [x] 1.1 Inspect the Mega Database 2027 `.2cbh`, `.2cbg`, `.2cba` and `.2lid` headers against Mega Database 2026
- [x] 1.2 Dump every quotation of both sets at the fixed and the annotator-relative offsets; cross-check the quoted games present in both (`design.md`)
- [x] 1.3 Run the `main` and revised quotation decoders on the same payloads in both sets and distinguish all walked `0x13` items, marker `1`, recognized headers, and decoded move payloads ([counts and limits](design.md#quotation-counts))

## 2. Headers
- [x] 2.1 Accept a stated record size of 192 or 208; refuse any other with a typed error
- [x] 2.2 Read the first 192 bytes of each revision-6 record, singly and in batches (mapped: one copy; positioned: 64 records per read)
- [x] 2.3 Add `Headers::mapped_records`; route the bridge header windows, the verifier and the parallel PGN export through it
- [x] 2.4 Validate packed and raw batch lengths before reading, and document the range and raw-file contracts

## 3. Quotations
- [x] 3.1 Read the source title, publisher and annotator by length in the `.2cba` walk
- [x] 3.2 Read the ratings, result and rounds after the annotator in `Quotation::parse_v2`, and skip the self-sized block by its length in `parse_v2_with_moves`

## 4. Tests
- [x] 4.1 Format: revision-6 records equal revision-5 records, mapped and positioned, across span boundaries and at the end of the file; other sizes refused
- [x] 4.2 Bridge: list, count, read and export the same games as revision 5 and 6 with explicit mapped and positioned modes
- [x] 4.2a CLI child processes: verify equal counts and export byte-identical PGN in both revisions and read modes with one and three workers across multiple batches
- [x] 4.3 Quotations: empty and filled strings decode to the same header, board, moves and PGN text; a truncated quotation keeps its names
- [x] 4.4 Header ranges: reject borrowing record 0 and empty or partial ranges; handle short batches and reject both shapes of truncated revision-6 files
- [x] 4.5 The filled quotation and the text that immediately follows it survive both PGN paths, and native text search returns the annotated game in both revisions and read modes
- [x] 4.6 Reject an invalid self-sized block length in both the 2CBA walker and `Quotation::parse_v2_with_moves`
- [x] 4.7 Confirm the batch ID-0, annotation lookup, bridge, parallel export and invalid-length regression tests fail when the corresponding behavior is reverted or mutated in isolation

## 5. Docs
- [x] 5.1 `docs/format-spec-2cbh.md`, corrected quotation row in `docs/research/2cbh-after-mit-facts.md`, unknowns in `SPEC.md`
- [x] 5.2 `docs/provenance.md`, `CHANGELOG.md`
- [x] 5.3 `openspec validate read-2cbh-revision-6 --strict`
- [ ] 5.4 Compare a small annotated sample with a ChessBase export; keep all licensed games and exports private
