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
- [x] 5.4 Compare a 24-game targeted annotated sample with ChessBase 18 PGN exports; keep all licensed games and exports private

## 6. Maintainer qualification and follow-up fixes (on top of CBVault 0.8.0)
- [x] 6.1 Merge PR #25 onto CBVault 0.8.0 (preserving PgnVault Core 0.2.0 native emission and contributor commits)
- [x] 6.2 Emit quotation `<source>` and `[<annotator>]` in PGN via additive `Quotation` helpers; verify ChessBase does not emit embedded quoted moves in PGN
- [x] 6.3 Handle `.2cba` type `0x000a` WDL JSON payloads and structurally valid unnamed `[1, 2]` `0x13` payloads cleanly (zero failures across all 12,605,522 Mega 2027 records)
- [x] 6.4 Add synthetic regression tests for source/annotator formatting, `0x000a` WDL, unnamed `[1, 2]` quotations, and revision-6 position/material native query parity
- [x] 6.5 Run paired synthetic benchmarks (v0.8.0 vs candidate, including controlled 15-pair `rich cbh T=4 mmap` repeat), full Mega 2027/2026 SHA-256 stream parity, full workspace tests, strict Clippy, rustdoc, MSRV 1.88, and OpenSpec strict validation
- [x] 6.6 Validate complete unnamed `[1, 2]` payload structure in `Quotation::parse_v2_chessbase_text_into` with negative tests and add truncated-trailer regression for opaque `0x000a` framing
- [x] 6.7 Bump workspace crates and internal pins to `0.9.0`, update release rehearsal, and verify non-publishing registry rehearsal + hosted CI on the final candidate revision
