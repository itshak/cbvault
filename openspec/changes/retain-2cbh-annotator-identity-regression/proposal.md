## Why

A separately implemented fresh 2CBH writer assigned a fixed numeric annotator ID for absent annotations; in a multi-player database the ID instead resolved to a real participant. The published CBVault 0.10.1 reader correctly distinguished the explicit named reference from a genuine allocated blank name. Retain that behavior as a generated regression; do not teach the reader to reinterpret an otherwise valid player ID based on another writer's bug.

## What Changes

Add a synthetic, multi-player 2CBH regression covering both allocated empty player-name records and allocated real named player records at IDs 0 and 2, plus the signed absent reference. Exercise mapped and positioned readers, native metadata, direct logical records, extended PGN and exact annotator search / present-missing query predicates. No external database or exported proprietary data, no production code, API, version or publishing changes. Qualify during the next planned CBVault release, not a standalone patch release for this reader-correct case.
