# Implementation checkpoint

- Original draft PR head ca818fd157511163e95ddb763ed637fe72e12c10.
- Qualified published dependency checkpoint fa7e011a67ad0e2f4329be5a7e5723e273898a62.
- Initial implementation 6d8e1e3fb6a70cd16ffc8c71464c2dd4debb1e71.
- Local original name regression failed as expected: Ji instead of Jií for
  bytes 4A 69 ED 00. Corrected: 8 decoder tests, 5 namebase tests, mapped
  and positioned end-to-end fixture passed. Strict targeted Clippy, fmt and
  OpenSpec validation passed.
- Hosted 47910420546: both CBVault release workers built; Brett Cargo workspace
  nesting failed before any comparison. Fix 4570653 isolates upstream checkout
  outside CBVault workspace; repeat 47911278143.
- Separate writer proposal is unapproved. No writer or external implementation
  dependency added to production. No private input accessed.
- This is partial qualification; no numerical baseline acceptance,
  complete writer roundtrip or actual ChessBase interoperability claim.

## Completed public smoke run 47911278143

Successful workflow, exact candidate 4570653; five paired repetitions on
25k games in each generation. Artifact JSON and environment/member receipts
are preserved under evidence/47911278143. Both original source sets unchanged.
Header and mainline projections matched 25,000/25,000 in both formats;
classic trees matched 25,000/25,000; modern trees matched 24,724/25,000.
276 modern full-tree discrepancies remain unclassified (including possibility
of adapter path normalization). Zero reported row decode errors. Baseline
and candidate agreed on all compared rows; no material slowdown established
in the timed scan operations, but five samples cannot qualify equivalence.
Brett full Game construction is not equivalent decoder-only work.

Writer probe completed and its iterator-error rollback and default modern
annotation refusal assertions passed. Classic 0/4/5/10 expected trees
observed, and plain classic Unicode + annotator tags preserved. Every classic
entity file examined reports zero stated count and invalid/cyclic links;
two-player examples expose just one reachable node. Classic rich comment,
branch comment and NAG are observed in CBVault extended PGN output; clock
marker absent (native attachment-level confirmation remains required).
Modern plain+960: two header rows and two game decode errors. Modern sidecar:
one header row and one game decode error. Consequently no modern move or
annotation fidelity conclusion can be drawn from successful header opening.
Actual failure messages must be captured in the follow-up run; do not
attribute errors to one implementation without independent native bytes.
Actual ChessBase application checks, broad corpus, matching native annotation
projections, wide-offset stress, conversion and allocation gates remain open.
