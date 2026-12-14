# search-annotations

## ADDED Requirements

### Requirement: The "Annotations" page maps to shared annotation predicates

`cbvault search` SHALL translate each supported Annotations box into the
existing ChessDB 0.4 annotation predicates and SHALL keep a record only when
every ticked box holds, together with every other criterion of the query.
The library API and the shared contract SHALL NOT change.

#### Scenario: Text in a comment
- **WHEN** `--annotation-text dramatic` is given
- **THEN** exactly the records with a stored text annotation containing "dramatic" are kept, on both classic and 2CBH fixtures

#### Scenario: Two texts
- **WHEN** two `--annotation-text` values are given
- **THEN** a record is kept when its annotations contain either text

#### Scenario: Whole word
- **WHEN** `--annotation-text dramatic --whole-word` is given
- **THEN** a record whose only match is "dramatically" is not kept

#### Scenario: Symbols
- **WHEN** `--symbols "!!"` is given
- **THEN** exactly the records with the corresponding NAG on a move or position are kept

#### Scenario: Colours
- **WHEN** `--annotations colours` is given
- **THEN** records with a coloured square or a coloured arrow are kept

#### Scenario: Presence boxes
- **WHEN** `--annotations training,pawn-structure` is given
- **THEN** only records holding both a training annotation and a pawn-structure annotation are kept

### Requirement: The 0.6 CLI contract is unchanged

`search --help` and every existing option and output SHALL stay byte-identical;
the new options SHALL be described by `search --help annotations`.

#### Scenario: Help topics
- **WHEN** `cbvault search --help` is run
- **THEN** its output does not mention the Annotations options, and `cbvault search --help annotations` lists them

### Requirement: Unknown and corrupt annotation data are never absence

The CLI SHALL preserve the native three-valued semantics: unknown kinds,
unresolved attachments and corrupt annotation data SHALL NOT be reported as
no match, and a partial result SHALL NOT be reported as complete.

#### Scenario: Corrupt annotation record
- **WHEN** an annotation box needs a record whose annotation data is corrupt
- **THEN** the search reports the failure instead of dropping the record silently

### Requirement: Unsupported boxes are refused

Boxes the shared contract cannot express SHALL be refused with a typed
unsupported error, never guessed.

#### Scenario: Critical position by phase
- **WHEN** a critical position of a given phase is requested
- **THEN** the search stops with an unsupported error naming the box

#### Scenario: Deleted, Variations, Position, 960
- **WHEN** `--annotations deleted`, `variations`, `position` or `960` is given
- **THEN** the search stops with an unsupported error

#### Scenario: Several symbols
- **WHEN** `--symbols "!! ?"` is given
- **THEN** the search stops with an invalid-argument error

#### Scenario: Blank text
- **WHEN** `--annotation-text " "` is given
- **THEN** the search stops with an invalid-argument error
