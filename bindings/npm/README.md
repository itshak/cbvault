# CBVault JavaScript

Read classic ChessBase `.cbh` and modern `.2cbh` databases in Node.js
and browser workers with the same native Rust CBVault decoder. No JavaScript
binary parser, proprietary runtime, whole-database import or network upload
is required. MIT licensed.

Install from [npm](https://www.npmjs.com/package/cbvault):

```sh
npm install cbvault
```

The [0.10.0 release qualification](../../docs/qualification/CBVAULT-010-PUBLISHED-RECEIPT.md)
covers the exact published archive and all six Node/browser runtime cells.

## Node.js

Node 20, 22 or 24; use the Node entry point:

```js
import { openPath } from "cbvault/node";
const db = await openPath("/chess/Collection.2cbh");
try {
  console.log(await db.info());
  console.log(await db.getPgn(1));
  const page = await db.queryFirstPage([
    { kind: "elo", side: "white", min: 2500 }
  ], 100);
  console.log(page.total, page.ids);
} finally {
  await db.close();
}
```

`openPath` discovers the bounded companion set in the same directory;
`openFiles(primaryName, paths)` permits selecting explicit companions.
Positioned reads use BigInt offsets; the identities of all read-only source
files are verified before and after each operation.

## Browser

Select the local database and its companion files with a file input, then:

```js
import { openFiles } from "cbvault";
const db = await openFiles("Collection.cbh", input.files);
try {
  console.log(await db.getPgn(1));
} finally {
  db.close();
}
```

Use an ESM bundler that supports module Workers and the bundled WASM asset.
The dedicated worker reads the selected immutable File snapshots through
bounded FileReaderSync calls. Files are not uploaded to a server.

## Import, search and export

- IDs are **one-based source slots**, not zero-based indexes into a compacted
  list. `getMoves` returns native 16-bit moves2; `getStartBoard96` returns
  the 96-byte starting position.
- `getRecordJson` returns the native logical ChessDB tree and annotation
  coverage. `queryFirstPage` / `queryNextPage` apply the typed, admitted
  ELO, text and Board96 position conjunctions with exact count and ordered
  IDs. `openingStatistics` returns native move/result/rating counts.
- `importBatch(first, limit)` visits at most 128 raw slots, returns native
  PGN games and explicit deleted/non-game/isolated invalid counts; source
  I/O or truncation errors are fatal, not skipped games.
- `exportPgn(ids, { signal })` is an async iterator of bounded 64 KiB
  chunks, applying backpressure without collecting all IDs or output.
  A session accepts one request at a time; call `close` or supply an
  open-session AbortSignal to terminate its worker. An export signal stops
  iteration at safe boundaries.
- One immutable source may opt into
  `openPath(path, { legacyEncoding: "windows-1253" })` (or `openFiles`).
  UTF-8 always takes precedence; Windows-1252 remains the default. Undefined
  CP1253 bytes become U+FFFD. Mixed ambiguous legacy single-byte encodings
  are not guessed; 2CBH native UTF-8 fields retain their native semantics.

The hard WASM memory maximum is 256 MiB; process RSS also includes host
and JavaScript allocations. Invalid source identity or engine traps close
the affected worker rather than returning apparently successful data.
The portable binding does not claim native Rust performance, native
CTG/CBV/CBZ support, or the complete native query grammar. See
[qualification observations](https://github.com/forceply/cbvault/blob/main/docs/qualification/portable-development-20261229/README.md)
for the admitted 100K/1M public corpus and limitations.

### License and attribution

MIT. Portions derive from MIT-era oschess-cb-bridge; retain the accompanying `LICENSE`, `LICENSE.oschess-cb-bridge`, `LICENSE.cbh2pgn` and `THIRD_PARTY_NOTICES.md` when redistributing source or compiled products containing substantial portions. The later AGPL upstream is not incorporated.
