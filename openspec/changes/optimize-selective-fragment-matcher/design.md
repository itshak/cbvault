# Native selective matcher, nonbreaking candidate

Use the selective active-lane kernel evaluated in the coordinated PlyByte
experiment (MIT, provenance: itshak/plybyte 0a3a2df,
research/shared-api-poc/src/matcher.rs; original native CBVault fragment
algorithm by Tulio Vianna and maintainer integration). The kernel is
private, and only touched at compile/match boundaries. Keep existing
native query API, branch/window semantics, early stops and decoder.
Fixed-size list has no separate heap allocation. Test both classic and
2CBH, mirrors, alternatives, jokers, exclusions, windows and branch
persistence. Measure on identical annotated corpus and actual native
query path, one/four workers, median/tail, ordered IDs and replay counts.
Prior shared experiment is evidence motivating candidate, not proof that
this independent build has identical performance. Owner approval required.
