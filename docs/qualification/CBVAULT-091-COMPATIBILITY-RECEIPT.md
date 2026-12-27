# CBVault 0.9.1 compatibility qualification — local evidence

Baseline: published v0.9.0, fc048a013fbf9301b8942e13b37c4412116b9f0a.

## Issue #27

Reproduced the ASCII-prefix/incomplete-UTF-8 edge with an exhaustive terminal CP1252-byte matrix. The buffered decoder now agrees with the existing owned decoder; the existing heuristic for valid non-ASCII UTF-8 before a truncated character remains unchanged. 21 targeted decoder, metadata, search and PGN tests passed, including exact and prefix lookups, both read modes, single/parallel output.

## Issue #26

On 2026-12-27, the maintainer's working ChessBase 18 installation downloaded public games using **Load Online Player → Lichess.org**, not importing PGN or re-saving a database. Source databases were kept locally; no database or game content enters the repository or hosted runner. Original revision-5 headers have 192-byte stride. Two observed values, 180 and 60, in little-endian four-byte payloads were independently correlated against the GUI's “Blitz 3min” and “Bullet 1min.” In each of 89 records containing 0x0028, the first block is position −1, item count 1. 66 end immediately and 23 have another block with 0x27 (two payload bytes), demonstrating an actual subsequent boundary. A targeted second-block game displayed “Time forfeit.” No interpretation for other values or broader annotation semantics is asserted.

| Local public-game sample | 0.9.0 export | Patched export | Patched bytes | SHA-256 |
|---|---:|---:|---:|---|
| Blitz compact-time sample | 0/5 | 5/5 | 2881 | 30b5d03e689b47e559742cf2bacaa18ab70d4ebfda12a6c4a02043d4044285fc |
| Bullet mixed sample | 30/114 | 114/114 | 88959 | c9437bd779e890a719e831e44ef017b1a7ae1b18cfba4a434a1c76775924a5d7 |
| Unaffected control | 71/71 | 71/71 | 47539 | b011db9981fee473be07a46b2da5ea8c0e41c145862ea57ca88c22f913ebae28 |

All patched digests identical across mapped/positioned and 1/3 workers. Unaffected control byte-identical to exact published baseline. Native annotation access verified 84 x 60 and 5 x 180 raw Other(0x28) values and all 23 following Other(0x27) position/payload pairs. Two independently copied ChessBase 18 game PGNs (one per affected sample) matched complete normalized movetext and all ten shared header tags; clipboard-only EventDate and PlyCount are known presentation differences. Neither 0x28 nor 0x27 contributed a new TimeControl/Termination tag or text in these copied PGNs. This is targeted clipboard parity, not universal ChessBase export equivalence.

## Regression gates

Generated tests cover a 0x28 item followed by a same-block known annotation, later-position text, realistic subsequent 0x27 framing, malformed payloads, marker-like opaque data, and an unrelated unknown type. The reader and CLI refuse corrupt frames and preserve known suffixes. The CLI move-only verifier checks headers and moves, not annotations; actual full PGN exports and raw native annotation iteration test the annotation path separately.

The interim name-only candidate aa5745a passed CI 52028209881, registry rehearsal 52028209877 and paired rich corpus run 52028209997. Combined code candidate **0c813e1309d6691d6aafa5a1bf6e2c0873304b3f** qualified:
- [CI 52030787861](https://github.com/itshak/cbvault/actions/runs/52030787861): all 10 jobs passed, including six operating-system/architecture jobs, MSRV/docs, naming guards and fuzz.
- [Registry rehearsal 52030787868](https://github.com/itshak/cbvault/actions/runs/52030787868): passed, four archives and unpacked consumers, registry-only upstreams. Independently rebuilt locked archives using Rust 1.97.1; every local byte length, SHA-256 and VCS SHA matched the hosted receipt.
- [Paired benchmark 52030788048](https://github.com/itshak/cbvault/actions/runs/52030788048): both rich-100K x86-64/ARM64 jobs passed; independent recomputation of 12 cells × 15 pairs = 360 measurements confirmed exact output SHA-256 `60fb20a5261abd6f0700f4c575d261ceddcc11db4f3cb4a87405a39b2a884a0c`, equal bytes and zero failures in every measurement. Worst paired geometric wall increase +0.33% (ARM64 classic positioned), p95 +4.24% (x86-64 modern positioned), median peak RSS +0.14% (ARM64 classic single worker). All within the bounded patch guardrails. No generalized speedup claimed.

Archive SHA-256s for **the qualified code commit 0c813e1 only**:
- cbvault-format: e820d13469aa1adad5d18b3a9f35f0e72841017fc22c41d98bb6004c7e3464b5
- cbvault-chess: d1c0a6489b5b18ffbe7e2223cd55371d6737f6d61ca88c660034d79ed805a369
- cbvault: ec3ea65129fa0fcb7a0391efef0f9a306ed2902e41778312d1d1ff96b82a6a02
- cbvault-cli: ea46aaffd7f9b1b75a625108eb7745b3c3c06a8d9a82a5df6200ef4563efaee3

This receipt and completed task status are a documentation-only follow-up; no runtime source, manifests, lockfiles, tests or workflow changes. Final release SHA necessarily changes archive VCS metadata, so the release workflow must use the **exact final commit's** successful registry rehearsal; the prior hashes are historical evidence, not final publish checksums. Owner approval and exact final package verification remain separate gates.
