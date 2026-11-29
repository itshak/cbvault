# Direct GigaChess Board96 import candidate

Development branch based on cbvault v0.3 final-validation commit 503416c.
Pinned GigaChess 0.3.0 git revision 5f91cd9551d59c63741348ffa8a8a2599fd15a1b
(unpublished). CBVault continues using GigaChess's Board directly, with no
second board implementation. Setup/Chess960 and CTG position import build
role/color masks and exact rights through the validated Board96Fields API,
instead of serializing a temporary FEN. Existing ChessBase move number and
EP normalization policies are retained. This also makes malformed
castling rights or EP that do not describe a playable board fail explicitly.

Local cbvault-chess test suites: 50 passed; new 960 roundtrip contract test
passed. Full public workspace matrix and private Mega database gold tests
remain required before merging/publishing; no private data is sent to CI.
After GigaChess 0.3.0 is published, replace temporary pinned git dependency
with the exact registry version and refresh lockfile.
