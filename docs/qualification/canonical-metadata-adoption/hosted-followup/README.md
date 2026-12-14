# Hosted qualification follow-up

All measurements use GitHub-hosted Actions. Source server used for
editing, git operations and reading hosted artifacts, not test execution.

fc43ce0 (48118653060): 10/10 correctness, 16/160 positive latency
intervals: 8 owned, 3 classic count, 3 random moves, 2 classic broad.
No positive PGN or allocation flags.

ChessDB 78c70c5 replaces full legal move list generation plus checked
application with one checked application. Initial exhaustive packed-word
oracle run 48123615179: six platforms. Expanded all 960 Chess960 starts,
both colors, Board96 roundtrips, 112 sparse castling geometries and legal
successors at f051d37: run 48125317092 6/6. Contract run 48125317162
cancelled mac ARM64, other six jobs passed; failed job rerun requested.
CBVault uses registry GigaChess 0.4.1, whereas ChessDB workspace test
uses the pinned Git revision: separately repeat the oracle against the
actual CBVault graph, not presume identical dependency source.

CBVault 1f592cc (48124250170): exact dependency-only experiment;
10/10 correctness, all 16 owned cells improved by 36.95-54.81%.
Seven other latency flags: modern PGN four, classic headers two,
classic random moves one. No compensation.

Normalized launch experiment cc6303c (48124445232) completed four
jobs. Fixed affinity, randomized process blocks, resource receipts,
same-path symlink launches, baseline rebuild and duplicate arms.
Classic count is repeatedly flagged, including +5.71% at scale.
Classic broad 4 workers at scale +1.79% in one job, confirmed against
both baseline and candidate repeats. Modern PGN positive intervals
on one rich and one scale job; control effects remain possible.

4811961 (48126921485) unrolls classic count and skips standard PGN
tag-board copying. All eight classic count medians improve
0.58-12.96%; modern count 21.62-45.30%. No count latency flags.
Six modern PGN flags, one classic PGN, two smoke random-moves flags,
one scale broad 4-worker flag remain. bcdc6a3 adds bounded last-event
memo and direct round formatting, with signed-boundary oracle.
New full run 48128756259; not yet qualified.

Original native baseline e2106f6 comparison branch 6415c4f uses
identical worker source, locked original graph and fresh immutable
fixtures. Run 48127947901 includes actual registry move oracle and
six native/replay jobs. First rich native job clean; smoke and
standard native flag retrieval; smoke replay flags classic stream
and position-root, modern position-root/e4, plus single allocation
sample flags in parallel streaming. These are additional blockers,
not dismissed by improvement of owned retrieval. Remaining original
jobs pending when recorded. Replay flags need controlled attribution.
All reports here preserve the raw observations and available receipts;
no threshold waiver, no release acceptance.

No physical format, production or release changes.
