# Fix CBVault 0.9.1 compatibility issues

## Why

Two external reports identify independent gaps in CBVault's reader: classic
CBH terminal non-ASCII name bytes are lost (#27), and modern 2CBH imports
created by ChessBase's Lichess download encounter an unrecognized 2CBA
annotation type 0x0028 (#26). A bounded patch should preserve the existing
public contract, not change binary layout, invent annotation semantics or
compromise the qualified 0.9.0 release.

## What Changes

- Correct classic fixed-width name decoding for terminal legacy-encoded
  characters, respecting terminators and existing valid UTF-8 behavior.
- Independently verify the 0x0028 item's framing from admissible evidence and
  support only the proven framing and semantics. If evidence is missing,
  the unknown annotation remains a typed error and #26 remains open.
- Add generated fixtures, CLI and reader regression coverage, paired output
  and performance qualification against v0.9.0, and prepare a registry-only
  patch candidate with no breaking API or dependency changes.

## Capabilities

### Modified Capabilities
- `cbvault`: Correct classic names and safely handle the proven modern
  annotation representation without misaligning following items.

## Impact

The patch affects name decoding and, subject to evidence, modern annotation
walking. No source database writes, new dependencies, schema changes or
upstream package version changes are in scope.
