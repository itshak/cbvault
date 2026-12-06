## Decisions
Keep existing Rust import alias internally for compatibility, pointing exclusively to chessdb 0.1.0. Exact GigaChess pin preserves nominal board identity. Do not change query or evidence shapes during migration. Future typed extensions require shared OpenSpec, independent semantic oracles, additive APIs and backend capability checks. Legacy search remains available. Only an owner-accepted version tag reachable from main may publish.

## Qualification
Native correctness, annotation corpus and archive rehearsal; registry-only downstream smoke after publication. Existing licensed corpora remain private. No publication on branch pushes.
