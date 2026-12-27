## Context

Published baseline v0.9.0 (fc048a013fbf9301b8942e13b37c4412116b9f0a).
Read-only drivers, shared ChessDB types and existing PGN output contract
remain in force. The two defects are independent.

## Decisions

1. Use the established classic string-decoding policy consistently in owned
   and buffered paths; never truncate an otherwise representable terminal
   legacy character because the ASCII prefix is valid UTF-8.
2. Do not infer an individual 2CBA item length from the enclosing record
   length. Require admissible, versioned evidence before accepting 0x0028,
   including a following item or validated end marker. Opaque handling may
   omit only a proven framed item with no represented PGN semantics and
   must be documented as such. Unproven or malformed input remains a typed
   corruption failure; no blanket skip-unknown mode.
3. Targeted generated reproduction and public regression corpus only in
   hosted CI; licensed sources stay on the owner's machine.
4. Registry dependency identities remain fixed; compare unaffected output
   SHA-256, sequential/parallel and mmap/positioned equivalence and paired
   runtime/resource results before owner release approval.

## Non-goals

No new driver API, broad refactoring, guessing proprietary fields,
unrelated performance optimization or publication before approval.

## Evidence checkpoint

Issue #27: exhaustive terminal CP1252 coverage reproduced the incomplete-UTF-8 branch in the buffered decoder. The full field now follows the existing owned decoder fallback when the valid prefix contains ASCII only. All 21 targeted unit/integration tests and targeted Clippy passed, including a generated classic CLI fixture and mapped/positioned, single/parallel parity.

Issue #26: no proven 0x0028 framing in the released parser. OpenChessDB v1.9.0 [reader](https://github.com/masodj/openchessdb/blob/371bcc9457ee0164ec86efdb3f8aa9dffad80fdb/openchessdb-core/src/main/java/cz/technecium/openchessdb/db/cbh/Cb2Database.java#L271-L351) and v1.9.6 [reader](https://github.com/masodj/openchessdb/blob/449e08e1aba684bfa219be9c221e8a1646388e6a/openchessdb-core/src/main/java/cz/openchessdb/db/cbh/Cb2Database.java#L357-L359) return from annotation decoding on unrecognized kinds, so success counts do not establish framing or suffix preservation. No source copied. Reporter offered a sample; request posted with owner approval.

### Reproduced evidence (December 27)

Maintainer-controlled ChessBase 18 built-in Lichess retrieval produced three local public-game samples. Released 0.9.0 failed on 89 annotations: 5/5 for the initial sample and 84/114 for a second; the 71-game control exported correctly. Verified frames establish a four-byte payload (LE 180 and 60), one item at game position −1; 23 records have a separate subsequent 0x27 block with a two-byte payload, proving the item boundary independently of the final marker. ChessBase displays Blitz 3min and Bullet 1min for targeted games, but clipboard PGN omits these items. The targeted following 0x27 displays Time forfeit in the GUI and is also omitted in clipboard PGN. Preserve both items in the raw native API without extending semantic classification or output tags. See [qualification receipt](../../../docs/qualification/CBVAULT-091-COMPATIBILITY-RECEIPT.md).
