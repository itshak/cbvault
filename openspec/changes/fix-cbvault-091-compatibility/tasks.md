## 1. Evidence and implementation
- [x] Reproduce #27 in the released reader and fix the shared name decoder.
- [x] Test terminal legacy bytes, valid UTF-8, truncation/termination and real classic reader/CLI paths in both read modes.
- [x] Establish independently admissible framing evidence for #26 and document exact known/unknown semantics; add safe parser and malformed/following-item tests only where supported.

- #26 independently reproduced with ChessBase 18 Lichess downloads: 89 genuine errors, distinct 60 and 180 four-byte payloads; 23 subsequent 0x27 items preserved. No reliance on a reporter response.

## 2. Qualification
- [x] Strict OpenSpec validation, fmt, strict Clippy and full six-platform CI including MSRV, docs and fuzz.
- [x] Verify unaffected public corpus output, read/worker-mode parity and bounded paired performance against 0.9.0; do not claim private corpus requalification absent actual local data.
- [x] Update changelog, version and package rehearsal with unchanged foundation pins.
- [ ] Verify exact documentation-only final revision rehearsal and hosted CI, retain final archive hashes, and obtain owner authorization before merge/tag/publication.
