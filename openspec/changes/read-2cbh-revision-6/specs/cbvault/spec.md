## ADDED Requirements

### Requirement: 2CBH revision 6 headers

The 2CBH header reader SHALL accept a `.2cbh` whose file header states a record
size of 192 (revision 5) or 208 (revision 6), SHALL read the first 192 bytes of
each record as the revision-5 record, and SHALL refuse any other stated size
with a typed corruption error. No reader SHALL borrow a revision-6 header file
as packed 192-byte records.

#### Scenario: Revision 6 reads like revision 5
- **GIVEN** a 2CBH set, and the same set with every `.2cbh` record grown to 208 bytes and the file header stating 208 and revision 6
- **WHEN** a caller lists, counts, retrieves, verifies and exports the games, mapped or positioned, singly or in batches
- **THEN** both sets give the same records, games, counts and PGN bytes

#### Scenario: Unsupported record size
- **WHEN** the file header states a record size other than 192 or 208
- **THEN** opening fails with a typed error naming the stated size

### Requirement: 2CBH quoted-game source, publisher and annotator

The 2CBA decoder SHALL read a quoted game's source title, publisher and
annotator as strings with a one-byte length, SHALL read the quoted game's
ratings, result and rounds relative to the end of the annotator, and SHALL skip
the following block by its stated length.

#### Scenario: Empty or filled strings
- **GIVEN** the same quoted game stored with the three strings empty (Mega Database 2026) and filled (Mega Database 2027)
- **WHEN** the annotations are iterated and the quotation is decoded
- **THEN** both give the same players, event, date, ratings, result, rounds, set-up board and moves, and the same PGN text

#### Scenario: Truncated quotation
- **WHEN** a quotation ends before its annotator
- **THEN** its names, event and date are kept, its ratings, result and rounds are unknown, and no moves are decoded
