## ADDED Requirements

### Requirement: Distributed MIT-era upstream attribution
Every CBVault Rust package and npm/WASM package SHALL contain the complete applicable MIT copyright and permission notice for the admitted MIT-era oschess-cb-bridge portions, CBVault's own license, and the corresponding third-party provenance notice. No later AGPL source SHALL be reused.

#### Scenario: Independently downloaded package
- **WHEN** any individually published library, format, chess or CLI crate, or npm/WASM package is unpacked
- **THEN** it SHALL contain the exact pinned upstream permission text and provenance notice without requiring access to the original repository.

#### Scenario: Missing or modified notice
- **WHEN** any required notice is absent or changed in a staged distribution unit
- **THEN** qualification SHALL fail before publication.

#### Scenario: Downstream binary redistribution
- **WHEN** an integrator distributes compiled CBVault or substantial derived portions
- **THEN** documentation SHALL require retention of applicable upstream copyright and permission notices with the distributed product.
