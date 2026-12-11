# GigaChess 0.5.1 adoption preflight

Development-only branch. GigaChess candidate: 76dab009047e4e852b204f230fa4eb25ac49e82c.
ChessDB foundation candidate: a913f906c3a618217d4cbc083f96389dc08804e0.
The public dependency demand is 0.5.1; temporary exact-source overrides
allow source migration before actual registry publication. The old lock
is retained for comparison and must be regenerated during hosted
qualification. Do not publish these manifests or claim locked CI success.

This branch migrates Square construction/index access to public APIs.
Historical benchmark sources remain unchanged. Registry checksum,
ordinary registry-only resolution, native correctness/performance, and
final downstream release qualification remain mandatory.

## Published foundation

GigaChess 0.5.1 and the three ChessDB 0.3.0 crates are published and
independently archive-verified. The workspace now uses ordinary
registry requirements, with no foundation source overrides. Complete
CBVault 0.6 version alignment, consolidation, and native qualification
before publication. This is not the final 0.6 candidate.
