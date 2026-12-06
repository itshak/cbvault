# Native annotation foundation (isolated development)

This branch is based on qualified coordinated CBVault f27a74a (P0 9a11eed
plus independent Material f32b19d and PR #17). It incorporates the P0
experimental annotation adapter 84fa110 and pins the exact shared contract
7a17b0c2ed5bfcd860c067a5c512c775532321ec. The related experimental
PlyByte adapter is 8e03a47e1beda14170d3d5dc49bbffcf13d412d0, documented
at 1f4ca33. Do not replace the accepted a3cc8ac / a822640 application
dependency or the existing production CBVault 0.4.0 bridge.

## Capability catalogue for Annotations and Medals

The canonical record atom is `RecordAtom::Annotation(Predicate)`, with
`Criterion` and attachment `Scope` from the common query foundation.
No second search model or ChessBase-dialog classifier is introduced.

| Native facts | Qualified interpretation | Not yet a verified search feature |
|---|---|---|
| Comment 02 / 82 | Individual text, before/after move, decoded UTF-8 or existing Windows-1252 fallback | Proprietary language selection and exact ChessBase text-search equivalence |
| Symbols 03 | Native on-move, on-position and prefix NAG group; nonzero NAG membership | ChessBase dialog-specific NAG categories, thresholds, UI grouping |
| Squares 04 / arrows 05 | Kind presence; validated coordinate layout; raw colored payload | Particular diagram/color/geometry predicates |
| Training 09 | Recognized training record kind; modern known framing | Content, question type, solution, grading classifiers |
| Sound/picture/video 0a/0b/20; stream time 25 | Recognized native multimedia-related type; classic size-framed sound/picture, modern video/stream time | Media decoding/playback, existence of external media file, unframed modern sound/picture payload layouts |
| Pawn structure 14; piece path 15 | Recognized native kind | Search by structure/path or interpreting proprietary payload |
| Critical position 18 | Recognized native kind | Opening/middlegame/endgame subtype search |
| Time spent 07 / clocks 16/17 | Recognized time annotation kind | Numeric time/clock predicates and time-control logic |
| Evaluation 21/26 | Recognized native evaluation kind | Numeric evaluation and evaluation-series predicates |
| Medal 22 | Native medal record presence | Logical medal identity, bit mapping, color/type classifications, multi-medal Boolean dialog behavior |
| Unknown classic code | Borrowed raw code and data; opaque kind | No invented interpretation |
| Unknown modern code or malformed framing | Typed failure, no partial callback | Not a negative result or a complete inventory |

Kind recognition is not payload-semantic validation. An empty native symbol
group still constitutes a recognized annotation item; individual NAG predicates
require a nonzero symbol. Multimedia-kind presence is not proof that an external
media asset exists. Known kinds outside the current shared vocabulary remain
OtherKnown. A classic opaque item prevents a definitive negative criterion
when it might represent a relevant logical kind. Modern unknown types with
unproved boundaries fail closed. Do not advertise a negative logical PGN
projection as complete original-source native coverage.

## Attachment and provenance contract

* Raw reader: `Database::visit_annotation_facts`. Borrowed payloads, physical
  ID, generation, resolved 64-bit annotation-record offset, frame-relative
  item offset (classic) or content-relative item offset (2CBH), native index.
  A zero **resolved** pointer is Absent; a readable empty frame is Present(0).
* Typed reader: `MetadataSession::visit_annotations`. It uses the same
  validated raw reader; Demand selects text and/or symbols. No move replay.
  Native move indices are explicit UnresolvedMove values. Shared provenance
  offset is now absolute file item-start offset; classic type code is three
  bytes after the item start, modern type code is at the item start.
* Navigation: `MetadataSession::visit_resolved_annotations` gathers only
  referenced move indices, then resolves them in one selected native walk
  (no full game/PGN or variation tree materialization). It supplies borrowed
  canonical paths and record-relative plies; all payloads are still borrowed.
  `Database::resolve_annotation_move` supplies the same mapping for one index
  plus the native moves2 word.
* Paths are alternating zero-based branch anchor and sibling ordinal.
  Ply is one-based from the record's initial position, including branch
  prefixes, independent of the FEN fullmove counter; null moves count.
  Native before/after text placement is preserved, symbols/kinds have
  Unspecified placement.
* A record-level (-1) item stays Record. The native reader has no independently
  verified distinct initial-position marker; do not relabel record comments
  or before-first-move comments as Initial. Scope::Initial is unsupported.
  An index beyond the decoded move tree remains UnresolvedMove; this includes
  trailing annotations tolerated by existing PGN paths. No guessed mainline
  or terminal attachment. Corrupt move streams cause errors when resolution
  needs them.
* Typed queries support Any, Record, MainlineMove and VariationMove; only the
  last two require topology. Annotation-specific navigation uses the borrowed
  annotation visitor; existing record_witnesses remains board-existential
  evidence, not annotation witnesses. Negative predicates cannot turn
  Unknown into Yes. Exact totals count definite matches, not unknowns.
* Raw direct reads are not record-eligibility queries. Consumers must select
  eligible records via the typed query before navigation.
* Resolver limits: 65,536 requested indices per record and 16 MiB retained
  path descriptors; bounded pending branches and path length. Existing
  decoder record-size limits remain in force. Cancellation is polled before
  native I/O, between facts and during selective topology traversal.

## Contributor usage

Use the common contract re-export, not another enum or database abstraction:

```rust
use cbvault::query::native_expression::{MetadataSession, contracts as q};
use q::annotation::{Criterion, Kind, Predicate, Scope};
let annotated = q::Expr::atom(q::RecordAtom::Annotation(Predicate {
    scope: Scope::Any,
    criterion: Criterion::Kind(Kind::Text),
}));
let medal = q::Expr::atom(q::RecordAtom::Annotation(Predicate {
    scope: Scope::Any,
    criterion: Criterion::Kind(Kind::Medal),
}));
let query = q::Query::new(annotated.and(medal));
let cancel = q::Cancellation::default();
let session = MetadataSession::new(&db)?;
let page = session.page(&query, &q::PageRequest::new(50)?.with_total(), cancel)?;
for id in page.ids {
    session.visit_resolved_annotations(id, q::annotation::Demand::ALL,
        &mut scratch, |item| {
            // Borrowed item. Copy only selected display/navigation facts.
            // Move path/ply/placement is not a FEN move number.
            Ok(())
        }, cancel)?;
}
```

For a plain text search use Criterion::Text { value, mode } (common
TextMatch Exact/Prefix/Contains) or WholeWord(value). The latter uses the
shared explicit word-boundary rule, not a claim of ChessBase equivalence.
For a negative predicate, negate the atom with the shared Boolean expression;
never negate an empty/erroring iterator. Combine with metadata and independent
Exists board clauses for Material/Position; do not conflate annotation
attachment scope with record eligibility. Ask `session.capabilities().annotation(&predicate)`
via the q::Capabilities trait before enabling a UI control. Preserve and
display Unsupported/Undecodable/Cancelled rather than converting to zero matches.

The contributor should implement UI/API composition, independently document
proprietary search-box definitions, and supply exact-ID oracles for further
semantic predicates (medal identities first). Native annotation reader, typed
Boolean execution and move-attachment infrastructure are not to be duplicated.
P0 owns shared contract changes and cross-backend capability alignment.
Future geometry/strategy/motif classifiers are outside this assignment.

## Qualification and status

Generated tests in query_annotations_shared.rs (nine suites at implementation
c165e94) cover positive/negative criteria, opaque/unknown handling,
native kind inventory, zero/empty/missing references, invalid modern tag
and trailing unknown type, exact source offsets, no move reads for
annotation-only criteria, nested/sibling topology, custom FEN and null moves,
terminal and unresolved indices, metadata/Material/Position conjunctions,
cursors, cancellation and mapped/positioned parity. The Unix sparse-wide
test writes one small annotation record at 4 GiB to verify the low-word-zero
case. Targeted local regression suite: 50/50; strict library/test Clippy passed.
Public 25k/rich100k workflow native-annotation-qualification.yml compares
ordered full IDs and exact counts against P0 on equivalent predicates,
candidate I/O modes, Boolean set identities, complete annotation-presence
partition, cross-format differences, raw timings and peak RSS.
Legacy Position/Material/metadata/combined regression uses qualified f27a74a.
No licensed database was used or uploaded. Completed prior Material acceptance
is retained, not repeated.

Code is experimental. Final public benchmark results, cross-platform CI,
the distinct initial-position mapping, opaque payload semantics, and coordinated
P0/P7 dependency acceptance are not implied by local tests. No main merge,
publication or production dependency replacement without authorization.
