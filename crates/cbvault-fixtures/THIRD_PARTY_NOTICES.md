# Third-party notices

`cbvault` is MIT licensed. It contains code derived from the following work, and references others as test oracles and format-fact sources without reusing their code or text.

## Ported with attribution

### oschess-cb-bridge — `cbformat`, `chesscore`

- Source: https://github.com/asavis/oschess-cb-bridge
- License: MIT — "Copyright (c) 2026 the oschess-cb-bridge contributors"
- Pinned commits:
  - `ca9e8f8e4389edd6430f02a14b33ff53552bcadc` (tag `v1.0.0`, 2026-09-27): classic `.cbh` reader, codepage, database items, PGN output.
  - `bffebfc498d52b4e4631aed32b2f8e8194d125ff` (tag `v1.0.3`, 2026-09-28): 2CBH `.2cbh` framing, move-word table, `.2lid` entities, `.2cba` annotations.
- **MIT-to-AGPL upstream boundary:** both pinned commits above are MIT-licensed. No code from later AGPL-licensed upstream revisions is copied, linked, vendored or redistributed; independently observed format facts are handled under clean-room provenance rules.
- Usage: the on-disk format readers, codepage handling, database items, view/replay structure and PGN output are **ported and modified**: the `chesscore` chess layer is replaced by `gigachess`. Ported files retain the upstream MIT notice and are listed in `docs/provenance.md`. The workspace conventions (`rustfmt.toml`, lints, release profile) follow the ancestor's; no code is copied for them, and the test-only fixture builder is a port of the ancestor's `fixture`/`fixture_cbh` modules.

## Dependencies

### gigachess

- License: MIT. Version 0.6.1 in the 0.10 release family. Chess rules, move generation, 16-bit `moves2`, FEN/SAN/UCI, Polyglot Zobrist hashing, Chess960.

### PgnVault Core

- License: MIT, exact registry 0.4.1 in the 0.10 release family. Checked legacy
  tag emission, PGN serialization and lexical boundaries; binary decoding
  remains in CBVault.

### JavaScript/WASM portable binding (0.10 release family)

- `wasm-bindgen` and its macro/shared support crates 0.2.131; `js-sys` 0.3.108.
  MIT OR Apache-2.0, exact registry checksums in Cargo.lock; used only by
  the wasm32-target internal, non-publishable crate. Build-time helpers
  `bumpalo` 3.20.4 and `rustversion` 1.0.23 also offer MIT OR Apache-2.0.
  No third-party parser source adapted for the host binding. Release archive
  license/notice inventory for generated glue and WASM is produced from the exact locked dependency graph and checked during package rehearsal.

## Facts-only references (no code or text reused)

- **morphy** (`Yarin78/morphy`, Java/Python) and the 2009 TalkChess "CBH file format" post — **unlicensed (all rights reserved)**; format facts only, never text or code.
- ChessBase 18 help pages and public articles (file extensions, booster behaviour, 2CBH rationale).

## Test oracles (separate processes; never linked or copied)

- **scidb** (`cbh2si4`) — GPL-2.0.
- **libcbh** — GPL-2.0 (license transition in progress upstream).
- **uncbv** — GPL-3.0; also the provenance of `.cbv`/`.cbz` container *facts*, reimplemented here clean-room.
- **Source2Metal** — GPL-3.0.
- **asdfjkl/cbh2pgn** (Dominik Klein) — MIT; also the credited provenance source for the 256-byte move-table data. See the complete MIT notice below; the copyright applies to that credited material, not independently authored CBVault work.
- **FelixKling/cbh2pgn** — AGPL-3.0; avoided entirely.

No GPL code is linked, copied, or distributed by this project.


## MIT permission notice for ported oschess-cb-bridge code

The pinned MIT-era source attribution above is preserved in source headers.
The complete permission notice is included here and in the standalone
`LICENSE.oschess-cb-bridge` file. Both accompany each published Rust crate
and the npm/WASM distribution. Downstream binary distributors must preserve
these notices with their copies or substantial portions.

```text
MIT License

Copyright (c) 2026 the oschess-cb-bridge contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## MIT permission notice for credited cbh2pgn move-table data

Source: https://github.com/asdfjkl/cbh2pgn/blob/main/LICENSE (public GitHub LICENSE page indexed December 2026, checked 2027-01-01). The upstream raw/API endpoint returned 404 at verification time; the complete publicly displayed MIT license below preserves its exact wording and copyright, with standard MIT line wrapping normalized. The standalone `LICENSE.cbh2pgn` accompanies each distribution. No upstream implementation source was accessed or newly reused.

```text
MIT License

Copyright (c) 2022 Dominik Klein

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
