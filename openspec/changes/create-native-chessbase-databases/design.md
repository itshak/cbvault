# Design

## Architecture
Use the final qualified ChessDB native record model (including annotations,
coverage and native extension identities); GigaChess is the sole production
rules, board and move implementation. Accept streaming logical records
from any conforming driver. Keep format-specific encoding in a separate crate
with no default reader dependency, feature, global state or hot-path changes.
Use typed format generation, representability errors and structured receipt.
Resolve API signatures only against the independently accepted ChessDB contract.

## Creation transaction
Validate record, fields and exact representability, construct bounded staging
files on the destination filesystem, intern entities deterministically and
maintain checked offsets and counts. Preserve original content in the source.
Validate every companion reference, entity tree/index, frame boundary and
decoded semantic record against an independent verifier. Flush files and
staging directory; publish into a previously nonexistent dedicated directory
using a platform-qualified no-replace atomic primitive. Never pretend individual
companion renames are atomic. If guarantees are unavailable, refuse publication.
Cancellation or error removes owned staging data or leaves clearly identified
recoverable staging; no partially published target. Qualify process interruption
and durability with fault injection. Receipt includes format, count, coverage
and commit status.

## Milestones
M0: freeze per-generation field/annotation/record matrix from reader inventory,
Brett source and independent ChessBase-created examples. Audit licenses and
golden encodings. Unsupported generations remain unsupported.
M1: classic native creation, complete supported record and annotation coverage,
entity table/tree/count/collation consistency, CBJ wide offsets, custom/960,
native readback and real ChessBase interoperability. No partial release.
M2: modern 0x26 native creation, full native 2CBA encoding including attachment
roles, languages, evaluations, clocks, training, drawings and other representable
inventory; entity references, framed records, game-list/index consistency.
Explicitly qualify other generations before claiming them. Sidecars not accepted.
M3: archive creation only after independent container-format, compression,
manifest/name and extract/reopen parity, size bounds and fault qualification.
M4 (out of scope): separate existing database mutation proposal, including
exclusivity, transactional recovery, unknown record preservation and coordination
with readers/application. Do not copy Brett's in-place append path.

## Verification
Independent expected logical records and native bytes, Brett differential
where coverage matches, CBVault reader and a ChessBase Windows local agent.
Cross-platform locked CI, 25k/100k/1M and rich/extreme public corpus,
real licensed data only local. Test invalid records, allocation bounds,
format capacity, cancellation, disk full, interruption, permissions and races.
Record all differences and dispositions; no aggregate compensation for
per-operation reader regressions. Use identical release reader feature graph
and paired A/A and A/B, p50/p95/p99, allocations, memory and I/O.
