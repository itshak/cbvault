# Consolidate CBVault 0.5 native query execution

Replace the experimental session and occurrence interfaces with ChessDB 0.2
native contracts. Keep the independently qualified search semantics and native
execution optimizations, not deprecated API signatures. Reject unsupported
semantics before execution, preserve native errors, and qualify six platforms
and the four package dependency graph before an explicitly authorized release.

The remaining common metadata semantics are coordinated with P0 in PlyByte
issue 7. This change remains active and publication is blocked until the
legacy query model can be removed without loss of qualified functionality.
