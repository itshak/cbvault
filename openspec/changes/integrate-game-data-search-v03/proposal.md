## Why

PR #9 by Tulio Vianna (tuliovianna-lab) adds a useful ChessBase-style Game data query and CLI over classic CBH and native 2CBH. Its original head is 4cd5bb5cf8963799debacb8ca52d3e38f1823929. The v0.3 release candidate (initial base 2d15c7caa088d9a94f4fd630b2665f6e0654588e) has since evolved to GigaChess 0.3.0, signed 64-bit entity IDs, generation-aware name access, cached indexes, reusable SearchContext, bounded IdPagePlan and streaming replay. Preserve the contribution's complete functional coverage while correcting its edge cases and consolidating execution rather than shipping competing search engines.

## What Changes

- Import both original PR commits with authorship preserved; retain the original branch and review record. Adapt on a maintainer-owned integration branch in separately attributable commits. Do not force-push the contributor's branch.
- Preserve GameDataQuery, search/search_with, CLI search, all supported matching fields, combinations, range selection, ordered IDs, cancellation, diagnostic counters and PGN/JSON/text output. Preserve tested behavior except documented, tested corrections; maintain an explicit per-field parity ledger.
- Integrate typed predicates, signed entity IDs, canonical entity readers, exact/prefix/contains name matching with consistent folding, reusable search context, bounded pages, streaming mainline final-position classification and responsive cancellation. Expose generic extension points for future board-pattern/material/manoeuvre/annotation searches without implementing them now.
- Fix false positives under cancellation, ignored guiding-text predicates, invalid query inputs, ambiguous result combination semantics, missing ratings, source/tag confusion, custom Chess960 replay and incomplete CLI export reporting. Verify uncertain ChessBase behavior independently; do not present unverified guesses as parity.
- Establish generated cross-platform correctness and paired performance gates in GitHub Actions plus mandatory private real ChessBase acceptance, integrated with existing v0.3 acceptance; no private files or raw results in GitHub.
- Retain existing reader, CTG, archive, annotation, gold PGN, Board96 and dependency gates. Document results, limitations, provenance and contributor credit.

## Capabilities

### New Capabilities
- None.

### Modified Capabilities
- `cbvault`: composable Game data search, shared search execution, cancellation, pagination, CLI and measurable acceptance.

## Impact

Affected modules: crates/cbvault/src/query, bridge/search, bridge/namebase, canonical format entity readers, native replay/start helpers, CLI search and existing CI/acceptance scripts. New tests, benchmark harness and evidence documentation. GigaChess 0.3.0 remains the sole chess core; do not introduce another chess implementation. No private database contents, proprietary implementation code, or unlicensed code may enter the repository. PR #9 is MIT; preserve copyright, authorship and docs/provenance.md.

Non-goals: new search dialog pages, UI integration, speculative format-bit decoding, publishing or merging the release before all existing and new gates pass. The original search-game-data change from PR #9 must be reconciled with this superset; archive only after requirements and evidence are accounted for, not as a shortcut to completing tasks.
