# Writer feasibility at Brett 61cf21fa7f9a05f7031df5287e20b04741d9a7be

Status: source audit, not release acceptance. Production CBVault remains read-only.
The upstream README/CBH notes lag the pinned implementation. Conclusions below refer to
source at this exact revision; generated readback and real ChessBase observations are
separate evidence.

## Format and feature matrix

| Capability | Classic writer | Modern writer |
| --- | --- | --- |
| Container generation | classic CBH companions, modes 0/4/5/10 | 192-byte 2CBH generation 0x26; 0x22 unqualified |
| Main lines / variations | recursive native encoding | recursive native encoding and framed moves |
| Starts | standard, custom, Chess960 via supported modes | standard, custom, recognized Chess960 start |
| Large offsets | CBJ wide offsets, optional forced mode | native 64-bit offsets; actual boundary qualification open |
| Entities | player/tournament/annotator/source interning | player/event/source interning, FIDE IDs |
| Annotator | stored ID | header field 0x30..0x34 constant 2; no per-game interning |
| Annotation | selected CBA kinds: comments, NAG, drawings, eval, elapsed time, medals | native 2CBA empty records only |
| Rich modern annotation | N/A | default rejection; opt-in loss or Brett-only gzip JSON sidecar |
| Other records | deleted flags; game input, not complete text/analysis record model | deleted flags; game input, not complete text/analysis record model |
| Derived indexes | classic namebase structural gap below | creation and append paths differ; index coverage unqualified |
| Archives | not established | not established |
| Existing database update | replacement by staged companion renames | separate in-place merge/append function; excluded from creation scope |
| Real ChessBase acceptance | not performed | not performed |

Source anchors: src/cbh/writer.rs (CbhWriter::add_game, finish, write_entity_file,
fixed_utf8, encode_game_annotations, replace_companion_set); src/twocbh/writer.rs
(TwoCbhWriter::add_game, game_record, finish, detect_start, merge_updates_into_2cbh).
Source audit is not proof of all supported permutations or interoperable output.

## Blocking findings

1. Native modern annotations: TwoCbhWriter::add_game writes an empty framed 2CBA
   record even when write_brett_annotations_sidecar is enabled. The sidecar is
   not part of the ChessBase native record model. CBVault must encode complete
   representable native annotations, not introduce a sidecar or silently drop them.
2. Classic entities: write_entity_file emits zero counts/root and zero child
   links; a zero root with zero children can point to itself. The record sizes
   also omit metadata tails relative to CBVault fixture builders (58/90/53/59
   bytes versus Brett 50/74/45/25). Sequential readback alone cannot establish
   valid entity trees, metadata, collation or derived index consistency.
3. Loss: fixed_utf8 truncates at the field boundary. Classic structured clock
   fields are not consumed by encode_game_annotations; NAGs at root are skipped.
   Round/fullmove/evaluation bounds and unsupported tags require explicit
   representability decisions. Modern game_record does not carry annotator
   identity and fills some fields with sentinels. Team, source, training,
   language/attachment distinctions, analysis and guiding text need independent
   coverage inventory, not assumed support.
4. Bounds: audit classic 24-bit record lengths and annotation positions/IDs,
   including exactly 2^24, narrow fullmove and round fields, wide CBJ consistency,
   frame lengths, modern 64-bit offsets and entity ID capacity. These are boundary
   review items, not proven corruptions of observed databases.
5. Publication: both replace_companion_set implementations rename files one
   at a time, with best-effort backup restoration on returned errors. No
   demonstrated durable journal, file and directory fsync protocol, crash-safe
   multi-file atomic publication or concurrent-reader protocol. Iterator failure
   testing is only one of the required cases. Existing modern merge opens
   companions read-write for append and rebuilds accelerators; do not port it
   as a creation primitive.
6. Custom starts: test start positions, castling and fullmove/halfmove clocks,
   promotions, en passant, null moves, variation topology and exact attachment
   coordinates. Same-board and same-movetext are insufficient for preservation.

## Reuse decisions

Conditional candidates: native move emission / token and frame algorithms,
wide offset construction, entity interning and native name-record facts, and
classic annotation encoding for already verified kinds. Port only after
independent golden bytes and field-level verification; rebase on GigaChess and
ChessDB, not Brett Game/PGN/cozy-chess. Preserve original and transitive MIT
notices. Reject wholesale writer adoption, native-annotation-loss switches,
Brett annotation sidecars as native output, unqualified entity/tree creation,
and in-place update or backup renames as a durability guarantee.

A separate gated creation proposal is justified by existing encoder work,
not by evidence of a production-ready complete writer. Do not implement or
enable a writer under this investigation.

## Observed public synthetic readback

Hosted run 47911278143 (evidence/47911278143/writer.json) confirms classic
mode 0/4/5/10 move-tree examples and plain classic player/annotator metadata.
All tested classic entity tables have zero declared counts and invalid/cyclic
child links. Classic rich comments and NAGs appear in extended PGN, but the
clock marker is absent. Modern 2CBH header opening succeeds; all three game
readback attempts (two plain/960, one sidecar) return errors, so full
interoperability is not established. The writer test also verifies default
modern rich input refusal and classic iterator-failure preservation of an
existing target; neither establishes crash durability.
