## ADDED Requirements

### Requirement: Shared published PGN core convergence
CBVault SHALL consume the exact qualified published PgnVault Core 0.4.0 for native ChessBase-style serialization and lexical range splitting without retaining an older duplicate Core dependency or introducing a PGN database driver into its binary read path.

#### Scenario: Valid historical ChessBase output
- **WHEN** a valid existing classic or 2CBH record is serialized after the pure dependency convergence
- **THEN** its historical PGN output bytes, ordering, annotations and success/failure semantics remain unchanged

#### Scenario: Exact shared dependency identity
- **WHEN** a consumer resolves CBVault alongside the qualified PgnVault 0.4.0 ecosystem
- **THEN** only one PgnVault Core 0.4.0 nominal implementation is required, with existing exact chess core and ChessDB identities

### Requirement: Verified compatibility and independent tag-policy scope
CBVault SHALL qualify exact native PGN output and performance against the published release baseline without adopting a checked writer policy that alters valid legacy bytes or implementing local escape rules.

#### Scenario: Checked policy incompatibility
- **WHEN** an existing checked writer policy generates different bytes for a valid legacy literal interior backslash
- **THEN** retain the compatibility output in the pure repin and record a separate upstream shared policy requirement before claiming malformed tag cases fixed

#### Scenario: Native paired qualification
- **WHEN** both classic and 2CBH export workloads execute on the same pinned public native corpus and release builds
- **THEN** compare exact output hashes, game/failure counts, and paired wall/CPU/RSS evidence against published 0.9.1; investigate measurable material regression before release
