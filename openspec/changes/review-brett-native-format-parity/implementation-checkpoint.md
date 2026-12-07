# Implementation checkpoint

- Original draft PR head ca818fd157511163e95ddb763ed637fe72e12c10.
- Qualified published dependency checkpoint fa7e011a67ad0e2f4329be5a7e5723e273898a62.
- Initial implementation 6d8e1e3fb6a70cd16ffc8c71464c2dd4debb1e71.
- Local original name regression failed as expected: Ji instead of Jií for
  bytes 4A 69 ED 00. Corrected: 8 decoder tests, 5 namebase tests, mapped
  and positioned end-to-end fixture passed. Strict targeted Clippy, fmt and
  OpenSpec validation passed.
- Hosted 47910420546: both CBVault release workers built; Brett Cargo workspace
  nesting failed before any comparison. Fix 4570653 isolates upstream checkout
  outside CBVault workspace; repeat 47911278143.
- Separate writer proposal is unapproved. No writer or external implementation
  dependency added to production. No private input accessed.
- This is partial qualification; no numerical baseline acceptance,
  complete writer roundtrip or actual ChessBase interoperability claim.
