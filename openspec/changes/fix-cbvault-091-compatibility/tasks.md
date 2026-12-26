## 1. Evidence and implementation
- [x] Reproduce #27 in the released reader and fix the shared name decoder.
- [x] Test terminal legacy bytes, valid UTF-8, truncation/termination and real classic reader/CLI paths in both read modes.
- [ ] Establish independently admissible framing evidence for #26 and document exact known/unknown semantics; add safe parser and malformed/following-item tests only where supported.

- #26 evidence pending: unknown item boundaries cannot be inferred from the overall .2cba frame. Owner-approved request posted on [#26](https://github.com/itshak/cbvault/issues/26#issuecomment-8106881992). Do not close this task or claim support without representative evidence.

## 2. Qualification
- [ ] Strict OpenSpec validation, fmt, strict Clippy and full six-platform CI including MSRV, docs and fuzz.
- [ ] Verify unaffected public corpus output, read/worker-mode parity and bounded paired performance against 0.9.0; do not claim private corpus requalification absent actual local data.
- [ ] Update changelog, version and package rehearsal with unchanged foundation pins.
- [ ] Obtain independent review and owner authorization before merge/tag/publication.
