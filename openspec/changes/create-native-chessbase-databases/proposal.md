# Create native ChessBase databases — proposed, not approved

## Why
The pinned Brett implementation demonstrates candidate classic and modern
native encoders, but its structural and semantic limitations preclude wholesale
adoption. The comparative audit in review-brett-native-format-parity identifies
the evidence and missing gates. CBVault should eventually offer loss-refusing
native creation from ChessDB records, allowing direct exports from other drivers
without a PGN intermediary.

## What changes
- Introduce separately built, opt-in writer implementation consuming the
  qualified ChessDB logical record/annotation model and GigaChess primitives.
- Qualify classic CBH creation, then modern 2CBH creation, then native archives
  as independent milestones. No production exposure of an incomplete milestone.
- Publish a complete newly created companion family from a staged directory;
  never overwrite an existing database in this change.
- Reject unrepresentable input explicitly before publication and preserve all
  representable content. No proprietary sidecar as a substitute for encoding.
- Retain reader-only default dependencies, behavior and performance.

## Impact and approval
Affected specs: native-chessbase-creation. Affected components: new writer
crate, optional CLI integration, ChessDB native export consumer, fixture
and independent qualification infrastructure. No production code authorized
by this draft. Owner approval and completion of comparative baseline gates
precede implementation. Existing database mutation, compaction, deletion,
index repair on existing databases and CTG writing are separate later changes.
