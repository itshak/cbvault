# Qualification checkpoint 03 — 2026-12-15 Israel

## Million-game combined candidate F0

Exact d5ff8cbac738c5e7fb8ca7b6aa7386cc32713869; hosted 49397720495 both jobs PASS, artifact 16815752031. Verified 24 complete signature groups and 2232 raw rows, 30 shuffled blocks per arm, full ordered-ID vector and sampled witness digests. Raw SHA256 4c41bddf34df4ba38b070a989a0b75dbc8ad09fb5b45f8785fe7d1ccedc304fa; summary 6216f3be61c0f30ad0beba6c8dd09f3109040f31a9accb4d921492650a682b36. A/A2 are P/P2 corrected contributor baseline b2e31a7, B=F0. Not a published-baseline comparison. No A/A2 adverse or beneficial interval excludes parity. Only adverse B/P interval is modern root: 58.724→60.467 ms, paired CI 1.015159–1.035443; 1M IDs identical, all 1M records replay-admitted in both arms. Modern material inconclusive; other 22 cells latency improved by paired interval. Classic opening 667.948→70.138 ms, late 1383.239→92.896, Boolean 1260.353→139.942, material 1394.261→1378.091, combined 2805.239→2514.656, mirror 2309.963→1703.068, annotation+position 1010.500→182.971. Modern opening 599.911→84.997, late 1205.983→104.354, Boolean 1181.804→155.313, material 1238.189→1235.724, combined 2618.777→2340.969, mirror 2117.008→1531.405, annotation+position 1006.607→227.664. Metadata-labelled worker case includes exact position; not pure metadata. No root regression waiver; this harness has no RSS gate.

## Private actual dataset F0
All four workloads exact ordered IDs against A/A2/P/F0, full 11,743,083 slots, three shuffled timed blocks. Medians seconds A/A2/P/F0:
- metadata (3,148,813) .091084/.089041/.088890/.091423
- material (1,130,654) 10.705359/10.952763/10.734623/10.666429
- position (487,147) 10.815892/11.265956/11.325713/8.753890
- combined (15,276) 11.610496/11.778082/11.680850/10.901677.
Read-only owner-authorized Mac, raw IDs remain local; single machine diagnostic only, no statistical gate.

## Follow-ups
- CLI boundary 99bd9e1, 49400210149 both timed jobs FAIL; artifacts 16812564932/16812644176. 32 exact membership cells; 8 smoke and 2 rich adverse flags vs A, and 2 smoke/3 rich adverse R/P intervals. Reject as standalone production remediation; preserve branch.
- F1 9746d38 run 49400398292 both timed jobs FAIL, correctness PASS. Artifacts 16814085192/16813194382. All 32 exact membership cells, no adverse latency intervals versus A; 2 smoke RSS flags (mapped CBH position, positioned 2CBH position) and 1 rich RSS flag (positioned CBH material). Rich material F1 vs A paired ratio .99828/.99492 classic mapped/positioned and .95050/.95287 modern; modern position .71893/.73882. Combined remains faster vs A but slower than F0 in 7/8 paired latency cells. No strict acceptance. F1 remains research control rather than automatic merge.
- New F2 candidate 3fdb84f58c58b42b5c2ac76ecd8507eb0bc5978c uses known retained ID counts to reserve exact capacity per ordered parallel wave, reuses first unbounded vector, preserves bounded membership, totals and ordering. Ownership: driver-local native result buffer, no new shared semantics or reusable API; no claims on allocation peak until measured. Added generated 12K classic and modern dense/selective, single/multi-worker, mapped/positioned, 0/1/2049/10000/unbounded exact IDs and totals tests. Research-only harness 2021ac4e1f8a78f7993085d5026fdc98203f3525, run 49405511891 dispatched; correctness and A/A2/F1/F2 paired gate pending.

Brett historical pin 61cf21fa7f9a05f7031df5287e20b04741d9a7be smoke 47911278143 covered 25k records each, five repetitions only; 276 modern full-tree discrepancies remain unresolved. Current Brett main d64d6d41dc7175271d73067cb340acde6d552560 not qualified. Public RuruChess repository located is static tournament catalog, not converter; no equivalent native benchmark claimed. GigaChess full research HOLD remains; no import. Shared annotation helper adoption and ChessDB frozen source acceptance remain coordinator-dependent. No production merge or publication.
