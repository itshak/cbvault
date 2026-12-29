# Generated native tag probes

These tiny probes use only independently authored synthetic CBH/2CBH fixtures, no licensed input. To run `assigned-native-tag-probe.rs`, create an isolated scratch Cargo binary with local path dependencies `cbvault` and `cbvault-fixtures`, plus exact `pgnvault-core=0.4.0` and `gigachess=0.6.0`. The fixture assigns the authored white-player entity to each real physical header. For the Core-only probe create a scratch Cargo binary with exact `pgnvault-core=0.4.0`. Do not add these research executables to runtime or release archives.

| Source case | Actual classic and 2CBH export / strict parser | Policy disposition |
|---|---|---|
| `Staunton\Owen` | Exact historical single interior slash bytes; original value, zero diagnostics | Preserve |
| terminal slash | Native API returns output, scanner reports `UnclosedTag` | Fix reversibly or reject atomically upstream |
| LF | Native API returns output, scanner reports `UnclosedTag` | Reject atomically upstream |
| CR | Native API returns output, structurally accepted | Checked legacy policy disallows CR |
| NUL | Classic physically terminates name at NUL; modern preserves embedded NUL, strict reader reports `NulByte` | Validate actual decoded text, keep physical semantics separate |
| two consecutive literal slashes | Both writers emit two, parse one: silent literal loss | Fix reversibly upstream |
| slash then quote | Both writers emit malformed tag, `UnclosedTag` | Fix reversibly upstream |

Pure repin does not fix these preexisting malformed/lossy cases. `ChessBaseChecked` currently changes valid interior slash bytes. The explicit checked legacy-fidelity policy must be implemented in PgnVault independently and use actual consumer qualification before any default migration. No duplicate escape logic is added here.
