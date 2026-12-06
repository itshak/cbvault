## ADDED Requirements

### Requirement: Published common identity
CBVault SHALL use one published ChessDB and GigaChess identity.

#### Scenario: Shared consumer
- **WHEN** the same common query is passed to compatible native readers
- **THEN** nominal types SHALL agree and existing logical results SHALL remain unchanged

#### Scenario: Ordinary branch push
- **WHEN** a release candidate branch is pushed
- **THEN** registry publication SHALL NOT occur
