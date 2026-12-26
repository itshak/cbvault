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
