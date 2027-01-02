## ADDED Requirements

### Requirement: 2CBH annotator reference identity regression

The generated correctness suite SHALL distinguish a real named player record from a valid allocated empty player record and an explicitly absent negative annotator reference. Numeric ID 0 or 2 SHALL NOT imply absence independently of the record it identifies.

#### Scenario: Empty and named annotator references in multi-player games
- **WHEN** an ordinary generated 2CBH database records an allocated empty annotator name, a real named annotator at ID 0 or 2, or an explicitly absent signed reference
- **THEN** the mapped and positioned readers SHALL resolve the actual stored name, preserve participant names, omit empty or absent annotators from direct logical facts and extended PGN, retain the real named annotator, and return exactly the corresponding records for exact-name and present/missing annotator queries.
