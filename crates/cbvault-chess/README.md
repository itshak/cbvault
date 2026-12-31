# cbvault-chess

Release family: 0.10.0. All CBVault crates must use the same release family.

The sole chess-rules bridge for **classic `.cbh` and modern `.2cbh`** database move records and **`.ctg` opening-book moves**. This MIT-licensed crate converts their move tokens to 16-bit `moves2`, validates legal replay and variations, and emits SAN/FEN/UCI and incremental Polyglot position keys using [`gigachess`](https://crates.io/crates/gigachess).

For CTG books, `cbvault_chess::ctg` normalizes side-to-move and board orientation, maps raw book move codes into legal `gigachess::Move`s, and preserves typed errors for unsupported bytes. Its companion `cbvault::book` API provides the higher-level indexed queries. [CTG validation](https://github.com/itshak/cbvault/blob/main/docs/ctg-validation.md) was performed using a separate full-PGN replay and three real books.

`cbvault-format` handles bytes; `cbvault-chess` handles board state. There is no second chess engine. Synthetic tests cover castling and Chess960; large-scale ChessBase PGN parity was reported on a 3.41-million-game Mega Database 2026 sample, not on every possible native feature.

The underlying classic/2CBH parsing work derives from pinned **MIT versions of `oschess-cb-bridge`** (v1.0.0/v1.0.3); **no code from later AGPL-licensed releases was reused**. See the [provenance ledger](https://github.com/itshak/cbvault/blob/main/docs/provenance.md).

[Main README](https://github.com/itshak/cbvault/blob/main/README.md) · [API docs](https://docs.rs/cbvault-chess)

### License and attribution

MIT. Portions derive from MIT-era oschess-cb-bridge; retain the accompanying `LICENSE`, `LICENSE.oschess-cb-bridge`, `LICENSE.cbh2pgn` and `THIRD_PARTY_NOTICES.md` when redistributing source or compiled products containing substantial portions. The later AGPL upstream is not incorporated.
