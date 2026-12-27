## ADDED Requirements

### Requirement: Classic fixed-width name decoding retains terminal legacy characters

A classic CBH name decoder SHALL preserve representable legacy-encoded
terminal characters in a NUL-terminated field and SHALL not discard that
character merely because the preceding bytes are ASCII. Existing valid UTF-8
and bounded truncation rules SHALL remain intact.

#### Scenario: Terminal legacy byte
- **GIVEN** a classic player-name field consisting of ASCII characters followed by a Windows-1252 character and a NUL terminator
- **WHEN** the record is returned or emitted as PGN from either read mode
- **THEN** the terminal character is retained and the same name is emitted from each supported path

#### Scenario: Valid UTF-8 name
- **WHEN** a complete UTF-8 name is read
- **THEN** the name is returned unchanged

### Requirement: Modern 0x0028 annotation compatibility is evidence bounded

The 2CBA reader SHALL accept a previously unknown annotation kind only
when its item framing has been independently established. It SHALL never
infer item boundaries from the enclosing record alone or silently suppress
an unproven kind. The observed 0x0028 item SHALL consume exactly four payload bytes after its type code and SHALL be preserved as the existing opaque Other representation without inventing PGN output semantics.

#### Scenario: Proven framing followed by supported annotation
- **GIVEN** an admissible generated fixture for a newly supported item followed by an existing supported annotation
- **WHEN** the record is walked and exported in either read mode
- **THEN** following annotations retain their content and attachment; omission of an opaque item is limited to its documented representation

#### Scenario: Unproven or malformed framing
- **WHEN** the item kind or length is unknown, invalid or outside the bounded record
- **THEN** a typed error is returned without guessing or consuming unrelated items
