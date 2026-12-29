# CBVault 0.10.0 flagship convergence

Owner direction (2026-12-29): one meaningful minor release, not an interim patch. CBVault remains read-only, MIT, BYOD, native-first. Licensed datasets stay local. No tag, release, repository transfer or npm publisher change without separate final owner approval.

| Phase | Scope and evidence input | Exit gate |
|---|---|---|
| A | Native registry-only baseline: main cc18767e and PgnVault 0.4.0 repin 3c37d031 | Reproduce dependency tree, native exact output and paired qualification |
| B | Checked legacy native tag policy (qualification 677d9a30, runtime 47603f5, upstream 092d14ee), independently review contributor PR #28 (53d3de3) | Adopt only published matching PgnVault, disclose measured safety tradeoffs, independently qualify manoeuvres/tactics and preserve contributor authorship |
| C | [Portable bindings](../openspec/changes/admit-browser-node-readonly-bindings/proposal.md), original b8666dd | One decoder, bounded immutable random-access provider and companion-set identity, both CBH generations, native no regression |
| D | WASM/npm, browser dedicated Worker File and Node fs positioned access | Actual browser/Node tests, bounded memory/offset/cancel, typed queries, exact full game and PGN parity, no duplicate parser |
| E | Combined native+portable release qualification | Six native platforms/MSRV/fuzz, same-SHA 25K/100K/1M paired matrix, private local gold, clean npm/crate archives, independent review, separate owner decision |

## Branches and dependencies

Retain all existing branches and contributor PR until a reviewed successor preserves unique tips and evidence. 677d9a30 contains a qualification-only Git patch and must not be merged or published as-is. Preserve the [independent checked triad audit](https://github.com/itshak/cbvault/blob/677d9a30046d234569e55005128e6d7f958fcb2e/docs/qualification/checked-legacy-triad-independent-audit.md). Pure published 0.4.0 baseline was separately qualified on runs 52484216521 and 52484216396. Revalidate on combined candidate. Pin new GigaChess/PgnVault only after registry existence, digest and consumer qualification. No prospective or Git/path production pins.

PR #28 introduces native manoeuvre patterns and tactics beside the canonical query. Preserve both contributor commits, independently review correctness, performance and shared ChessDB boundary before acceptance. No contributor branch edits or automatic merge. Existing old proposals remain historical/active inputs; do not mark incomplete actions closed. Reproduce date, encoding, annotation, guiding-text and native-query defects material to 0.10.0. Native CTG and archives remain supported; neither is in the initial browser binding scope. No source writing. Avoid parallel speculative feature branches.

## Measurements

Native open, metadata/search/position, annotated fetch and exact PGN export independently on mmap and positioned I/O. Portable equal outputs plus host crossings, cache, initialization, peak memory and responsiveness. Optimize measured bottlenecks, never weaken correctness or count partial outputs as speedups. Follow existing ADRs and OpenSpec gates, preserve all historical evidence. No blanket fastest claims.
