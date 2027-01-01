# search-attacks

## ADDED Requirements

### Requirement: Games are found by the men aiming at a man

`cbvault search --attacked` and `NativeQuerySession::search_attacks` SHALL keep a
record only when the query holds and one position of a searched line, the starting
position included, has the chosen man, on the chosen square if one is given, with at
least the men asked for attacking and defending it.

#### Scenario: Attackers and defenders
- **WHEN** `--attacked bN --attacked-by RB --defended-by P` is given
- **THEN** a game is kept only if one black knight is, in one position, attacked by a rook and a bishop and defended by a pawn

#### Scenario: Additional
- **WHEN** `--attacked-by "P**"` is given
- **THEN** the man is attacked by a pawn and by at least two more men of any kind

#### Scenario: No other attackers or defenders
- **WHEN** `--attack-exact` is given
- **THEN** the totals of attackers and of defenders equal the men asked for, `*` included

#### Scenario: Battery
- **WHEN** a rook stands behind another man that aims at the target along the same line
- **THEN** the rook counts too, whichever side that man belongs to, unless it is a king

#### Scenario: Pinned man
- **WHEN** an attacker or defender is pinned
- **THEN** it still counts

#### Scenario: Variations
- **WHEN** `--include-variations` is given
- **THEN** the positions of every variation are searched too

### Requirement: Undefined attack pages are refused before reading records

A king as target, a malformed list, a force totaling more than sixteen men (including a directly constructed Rust force), and a page without attackers or defenders SHALL
return a typed invalid error, and never an unfiltered result.

#### Scenario: Nothing asked
- **WHEN** `--attacked bN` is given alone
- **THEN** the search fails and prints no match

### Requirement: The existing CLI contract is unchanged by attacks

`search --help` and every existing option and output SHALL stay byte-identical.

#### Scenario: Help topic
- **WHEN** `cbvault search --help attacks` is run
- **THEN** the options of the page are listed, and `cbvault search --help` does not mention them

#### Scenario: Geometric rather than legal capture multiplicity
- **WHEN** a pawn can capture with four promotion choices, or en passant has an empty destination
- **THEN** the pawn is counted once where it geometrically aims, and an empty destination does not match a target-man query

#### Scenario: Initial witness and unresolved corrupt suffix
- **WHEN** a valid starting position proves the existential match
- **THEN** the native query may stop before an irrelevant corrupt first move; a position not yet witnessed requires checked decoding and propagates a typed database error
