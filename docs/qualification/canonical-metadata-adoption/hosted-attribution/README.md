# Hosted regression attribution, December 8 2026

Acceptance remains blocked. All execution was GitHub-hosted. The source
server only edits and inspects evidence. No change to the regression gate.

Source 2ea75f7, run 48104688814: 10/10 correctness/MSRV/fuzz jobs
successful, eight paired jobs flagged. Scale classic broad search +1.03%
and +1.51%, with both intervals above one; repeated allocation passes
needed for parallel scheduling-dependent counts. Source c078fa9 adds
indexed parallel collection and native counting. Run 48111581685 has
all ten correctness jobs successful, one of eight paired jobs successful.

Diagnostic 44752bb, run 48111820781, six successful jobs, 96 cells
(three corpus tiers, two seeds, sixteen cells each). Forty randomized
blocks per cell; CPU affinity; independent source-identical rebuild R,
same executable repeat A2, previous P, corrected B and its repeat B2.
Both executables of base and rebuild have identical SHA256 hashes in
all six jobs. The observed R/A differences therefore cannot be attributed
to different generated executable bytes. R/A had 25 intervals excluding
one (21 positive), A2/A five (two positive), B2/B five (three positive).
These are measurements of control variability, not permission to waive
a candidate regression. File identity, process/OS state, scheduling and
runner conditions are possible factors; precise causal attribution remains
open. Do not pool absolute times across machines.

Five B/A positive intervals: rich classic owned, scale classic and
modern owned, scale classic headers, scale classic four-worker broad.
Three remain positive in all four contrasts B/A, B2/A, B/R, B2/R:
rich classic owned +0.53%, scale classic headers +4.55%, scale classic
broad +1.39%. For scale headers B/P +4.67% [4.41%,5.15%] implicates the
new counting path on that runner; modern direct counting improved.
Broad B/P -0.06% [-0.30%,0.11%], so indexed collection alone does not
resolve the earlier broad latency flag on that runner. The other scale
runner improved, not compensation.

05aa308 (run 48112168028) restores direct rendered UTF-8 PGN return,
but all eight paired jobs still flagged, nine correctness jobs passed,
macOS ARM64 cancelled. No release acceptance. e0dfccd restores concrete
modern header references and caches exact immutable standard Board96
bytes; run 48117795062 six platforms and MSRV pass, paired flags remain
at time of inspection. fc43ce0 restores previous classic count path,
retains modern direct count, and hoists stable classic namebase access
policy outside the inner loop. New run 48118653060 started. This latest
source has not yet passed correctness or benchmark gates.

Artifacts here are exact compressed reports, dependency locks where
available, processor and corpus receipts and binary digests. Original
diagnostic scripts at 44752bb. The secondary four-contrast analysis
uses paired medians and 4000 bootstrap samples; this is a diagnostic
classification, not a change to release acceptance criteria.
