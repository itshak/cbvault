# Coordinated native consolidation (unreleased)

The candidate is based on P0's qualified CBVault revision
9a11eed03b600be7dd110165fa478233064dbb4e, with common native contracts pinned to
a8226404199d97de4160e0cd15ee8588090c18eb. P0's corresponding PlyByte revision is
a3cc8acf6d9239f105ec2300eb8a36078bbba0e9. Coordination reference: [PlyByte #7](https://github.com/itshak/plybyte/issues/7).
The independent optimized Material source is 252ea14d50392a7daf08a700238a60d17b584730;
its final evidence checkpoint f32b19d3a5b3bfe3fef4cc0987803fe3d827c886 is retained
as an ancestor. See [independent acceptance](material-search-final-qualification.md).
This is not a release or authorization to migrate production consumers.

## Incorporation

* PR #14: shared native foundation via P0 ancestry; not a separate engine.
* PR #15: selective matcher experiment remains a reference; shared canonical
  matcher is authoritative. Further paired qualification is required.
* PR #16: contributor ancestry and evidence preserved; legacy CLI parsing and
  specialized native execution reconciled with shared canonical Material.
* PR #17: original author commit retained by cherry-pick, with subsequent
  documentation corrections separately attributed.

## Consumer migration

The legacy CLI remains supported. Existing GameDataQuery fields use shared
metadata contracts; the native filter previously carried in extra is passed
via QueryPlan::new_with_filter or search_with_filter. Unreleased PR #16's
MaterialQuery field is replaced by MaterialPage and QueryPlan::new_with_material.
Its condition is the shared MaterialCondition. The dialog combines Position
and Material independently; simultaneous matching is available through one
typed Exists with a conjunction of board atoms.

The experimental native_expression::MetadataSession exposes page, count,
opening_statistics, opening_count, opening_rows, opening_page and record_witnesses.
Use the independent count and statistics operations rather than requiring them
on every ranked page. Optional exact totals are explicitly requested. Cursors
bind source and query identity and must not be reused across different snapshots
or requests. Typed witnesses have clause and variation identity. Existing
released functions and native positioned/mapped readers remain available.

## Annotations contributor foundation

Database::visit_annotation_facts provides native borrowed facts without move
or PGN materialization, using resolved header pointers and reusable scratch.
A missing pointer is Absent; a readable referenced frame is Present(count);
a corrupt or missing referenced frame is an error. Native Kind is normalized
through the existing decoder; unknown classic kinds retain raw payload, and
unknown unframed modern types fail closed. Raw attachment identity distinguishes
record from stored move index; offsets are frame-relative for classic and
content-relative for 2CBH. Database::resolve_annotation_move selectively resolves
a stored index to a variation path and local move index. An unresolved attachment
is not silently assigned to the mainline. These facts are not a semantic search
page and do not establish any medal mapping.

The original qualified shared pin does not define an annotation search contract. The isolated successor is documented in [native annotation foundation](native-annotation-foundation.md). P0 must agree the
canonical logical kinds, predicate semantics and capability representation;
the contributor implements the actual page against that contract. No-pointer
records must remain eligible for non-annotation and appropriate negative
criteria. Unknown and undecodable payloads are not evidence of absence.

## Acceptance

The consolidation uses the public CI suite and coordinated Material workflow
with released, original contributor and independently accepted optimized arms.
The historical reports are immutable evidence, not new results. New performance,
ordered membership and native occurrence qualification must pass before adoption.
Licensed GUI acceptance is not repeated. If a semantic delta occurs, request
only the necessary independent differential checks. No main merge or publication
without explicit owner approval.
