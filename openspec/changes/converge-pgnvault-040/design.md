## Ownership and existing contract

ForcePly's [single PGN implementation ADR](https://github.com/forceply/.github/blob/main/docs/adr/001-single-pgn-implementation.md) and prior native emission change define the seam. `pgn/mod.rs` is a native adapter: binary metadata projection, annotation extraction, physical move traversal and source-level error context remain CBVault; `pgnvault-core` owns tag encoding, SAN and move-tree emission, comments/NAG/directives, timing/name formatting and lexical range splitting. `pgn/split.rs` deliberately delegates to Core. `pgnvault-driver` owns PGN database storage/query behavior and is not a necessary runtime dependency of a read-only ChessBase binary driver. No duplicate parser, serializer, moves2 logic or PGN materialization/reparse cycle is introduced. Existing `NativePgnWriter` and native callback APIs compile unchanged on 0.4.0.

`pgnvault-core =0.4.0` registry archive checksum `6f4ff0814d06919a9f4f06d92788814ced55e373c34490f62b793e91d9bfca81`; baseline is exact published CBVault 0.9.1 tag `08fa0cf8f1d7eaada9ae72ccc33d017c790daeac` with core 0.2.0. Current main `cc18767e6de210d3113db2244c29d6a616a769ab` differs only in unused workspace package metadata. The candidate lock update changes that single Core package only. Contributor PR #28 (manoeuvres/tactics) is independent, untouched.

## Deferred checked tag policy

Published Core 0.4.0 introduces checked native writer APIs, but `ChessBaseChecked` doubles all literal backslashes. The existing legacy output `[Event "Staunton\Owen"]` strictly reparses to `Staunton\Owen` without errors; the checked writer produces twice the slash bytes for the same value. This violates valid historical byte fidelity. Terminal slash and slash+quote can make a malformed tag, raw LF/NUL fail parsing, and consecutive raw slashes can lose literal data. Independent actual assigned classic and 2CBH fixture probes confirm both producers emit valid unchanged interior slash bytes, but both emit terminal-slash, LF, and slash/quote malformed values; both lose one of two literal slashes in a strict reparse. A raw CR is structurally accepted but disallowed in checked emission. A NUL in classic fixed-width name text truncates at the physical terminator; the 2CBH length-prefixed text preserves embedded NUL and produces an invalid PGN tag. These are inherited existing issues, not newly introduced by the pure repin. Blindly switching to checked policy would change valid legacy bytes; adding local escape logic would duplicate ownership. A separate [upstream policy proposal](https://github.com/forceply/pgnvault/tree/e0a9e68d3a5ef0ccf0c2bb5bbde52b895fcdc583/openspec/changes/preserve-checked-chessbase-legacy-tags) defines the missing checked legacy-fidelity API and malformed/lossy correction qualification. No unpublished pin or downstream workaround. Qualify the final registry version before release.

## Qualification

Use existing audited public native corpus manifest, including its per-member and export hashes. Source is CC0 plus original annotations; do not upload licensed or private ChessBase files. Use exact published 0.9.1 release baseline, pair identical release builds with the candidate in both Linux architectures, existing native-emission harness 7 interleaved pairs and actual game/failure/output SHA. Compare medians, p95, paired log-ratio CIs, CPU/RSS; old release-improvement target is not the objective of a dependency convergence. Investigate any material adverse cell, not silently waive it. Validate actual assigned player/event metadata (classic+2CBH) and read/worker modes, and strict scanner/legacy valid byte equivalence. Retain existing independent private-local gold requirements before final publication if owner requests; no redistribution.


## Final dependency decision (2026-12-29)

The pure 0.4.0 pin and earlier isolated Git-revision experiment are
historical evidence only. The authorized combined 0.10 candidate uses the
published 0.4.1 checked legacy policy and GigaChess 0.6.1; exact registry
checksums, bounded/native adapter ownership, complete parity and actual
consumer packaging are enforced by the final qualification workflows.
No Git patch or local escaping duplication comes into the release.
