# Independent local qualification — licensed ChessBase data

This is a local-only protocol. No proprietary corpus, export, raw comparison
row, annotation, player name, private path or archive may enter public CI,
Git commits, logs or artifacts. Even aggregate receipts stay local unless
the owner explicitly approves disclosure. Use disposable copies and keep
originals read-only. Do not invoke Brett's existing-database merge function.

## Revisions and setup
Check out the experiment's exact candidate, the pinned baseline and Brett
from scripts/brett-qualification/pins.json in three sibling directories.
Verify SHA and lockfiles; use Rust 1.97.1 release, identical compiler flags,
native architecture and separate target directories. Copy only the harness
examples as in .github/workflows/brett-native-qualification.yml. Brett's
normal package brings GUI build dependencies, but no window is opened.
Retain actual CPU, RAM, storage, OS, compiler, build identity and hashes locally.

## Native differential
Run scripts/brett-qualification/compare.py with --database pointing to a
copied .cbh or .2cbh, --baseline and --candidate pointing to their
brett_qualification binaries, --brett to brett_worker, --limit at least
the complete physical header slot count (required for search), --repetitions
30, and --report to a local non-repository path. For example:

    python3 scripts/brett-qualification/compare.py --database /local/copy/Mega2026.2cbh --baseline /local/base/brett_qualification --candidate /local/head/brett_qualification --brett /local/brett/brett_worker --limit 20000000 --repetitions 30 --report /local/evidence/mega.json

Example limit is illustrative, not Mega's asserted count; determine the
actual physical slots. Use .exe paths on Windows. Start with five repeats
and a small range for headers/tree; omit search with --ops if limiting slots.
Large complete trees produce large temporary row files; ensure free space
and run bounded samples or the full corpus only when capacity allows.
On Linux the runner uses GNU time RSS; on Windows record peak working set
separately. Warm/cold runs must be distinguished; do not clear global cache
on a shared machine. Run same-binary A/A first; isolate noisy measurements.

Use lawfully available Mega Database 2026, at least one classic database,
rich annotated and non-ASCII fixtures, Chess960/custom starts, wide-offset
database, guiding/analysis/deleted records. Repeat all reported 90 name and
134 Annotator differences using the original record identities and equivalent
GUI tag settings, preserving raw discrepancy evidence locally. Distinguish
actual defect, presentation/coverage difference, unsupported reference and
unresolved. Verify independent expected content in ChessBase, not just
agreement between readers. Record native annotations, languages, positions,
roles and opaque/unsupported payload separately; PGN is secondary evidence.

## Writer interoperability
Run brett_writer_probe in a brand new local directory (synthetic examples).
Run writer_check.py against the CBVault worker. Do not reuse any original
database target. For each generated family, use a licensed ChessBase Windows
installation and record application version/build, OS and format generation.
Open the family, count games and record types, inspect white/black and
annotator/event/source metadata, browse player/event indexes, search for
entities and positions, inspect all variations, comments, NAG, evaluations,
clock data, drawings and special starts. Export to a new disposable database
of the same generation and compare native field/attachment inventory with
independent expected records. A successful open or matching PGN is not
sufficient; verify entity count/root/link traversal, references, index order,
missing/derived companions, native frames and exact metadata. Test modern
annotations without .brettann and report the difference. Test actual >4GiB
offsets separately from a forced CBJ on tiny files.

Test failure/iterator error, cancellation, destination collisions, permission
denial, disk exhaustion and process interruption only against disposable
new targets in a test filesystem. Snapshot all target companions before/after,
record cleanup, partial exposure, durable recovery and whether independent
readers can reopen the family. Do not claim crash safety from a caught error.

Deliver per-case status, reproducible procedure, exact binary/source hashes,
expected vs observed result, local evidence paths and aggregate performance
tables with A/A variability, sample counts and confidence intervals. Mark
unsupported/unrun honestly. Do not publish any private content.
