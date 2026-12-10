# Attribution and provenance register

Brett: https://github.com/Lakis01/Brett/tree/61cf21fa7f9a05f7031df5287e20b04741d9a7be
MIT, Copyright (c) 2026 Markus Hinterreiter (LICENSE). Read upstream
THIRD_PARTY_NOTICES.md and docs/PROVENANCE.md, noting provenance audit predates
this pin's newer writer and append changes. Independently authored test
adapters here call Brett, not copied implementation code.

| Component | Origin / independence | Adoption |
| --- | --- | --- |
| Classic name discrepancy | Brett report; CBVault's own allocating decoder and byte fixture | one-line CBVault correction candidate; credit Brett |
| Classic move translation tables | Brett attributes to CBVault MIT, upstream CBVault notices include MIT-era oschess-cb-bridge | not independent table oracle; no import |
| Classic decoder, entity reading, writer | Brett MIT code subject to component-specific source history review | investigation only |
| Modern decoder/encoder, accelerator, annotation sidecar | Brett MIT code subject to source history review | investigation only |
| Archive dependency | cbvault-format 0.1.4, MIT | shared implementation, not independent |
| Rules | cozy-chess 0.3.4 (Brett dependency) | test-only process, never production CBVault dependency |
| Polyglot constants | Brett credits gigachess 0.1.9 | no import |
| External format references | cbh2pgn, MIT; upstream CBVault MIT-era oschess ca9e8f8e | respect historical notices; no later AGPL source import |
| ICCF and user databases | separate data rights; MIT source license does not license chess corpora | excluded unless separately redistribution-authorized |

Before any copied code is adopted, record exact source path, immutable commit,
blob SHA, source lines, original copyright and MIT permission text, transitive
origins, destination path, modification summary and independent qualification
evidence. No production writer code has been imported by this investigation.
