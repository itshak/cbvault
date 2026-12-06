## ADDED Requirements
### Requirement: Shared native metadata expression pages
An experimental read session SHALL use the nominal shared query and
page types, validate before I/O and scan native header windows only.
Event and site SHALL be separate fields. Missing values SHALL NOT
satisfy an ordinary negated comparison. The stored move count SHALL
NOT be interpreted as exact mainline plies. Cursor identity SHALL
be session-local; callers must hold immutable source files. No
external-write detection or MVCC is implied.

#### Scenario: Native metadata query with absent site
- **GIVEN** two eligible games with the same event, one with a missing site
- **WHEN** a shared expression requires that event and Missing(Site)
- **THEN** only the game with the missing site matches
- **AND** using its page cursor in another session returns StaleCursor.

#### Scenario: Unsupported exact ply count
- **WHEN** a shared expression requests exact MainlinePlies
- **THEN** the metadata execution path rejects it before reading records.
