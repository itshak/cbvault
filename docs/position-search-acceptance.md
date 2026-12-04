# Private position-search acceptance (maintainer)

Use a licensed local ChessBase installation and matching immutable source files.
Never upload proprietary databases, private IDs, or their fingerprints to GitHub.
The CI corpora are public CC0 fixtures; they are not substitutes for this oracle.

## Build and collect baseline

Fetch the integration branch and build the candidate CLI in release mode. Use
the same database revision in ChessBase and cbvault, not merely the same product
year. Check whether the database has analysis, deleted, text, or damaged records.
Write outputs outside the database directory.

```sh
git fetch origin integration/position-search-pr11
git switch --detach origin/integration/position-search-pr11
cargo build --locked --release -p cbvault-cli
DB="/absolute/path/to/Mega Database 2026.2cbh"
OUT="/absolute/private/results"
mkdir -p "$OUT"
target/release/cbvault info "$DB" --json > "$OUT/info.json"
target/release/cbvault verify "$DB" --threads 4 --json > "$OUT/verify.json"
target/release/cbvault search "$DB" --look-for Pe2 --last-move 1 --ids-only --limit 0 --threads 4 > "$OUT/pe2.ids" 2> "$OUT/pe2.stats.json"
```

Record the build SHA, source revision, source record count, ChessBase version,
search settings, and timings. Reproduce the contributor's eleven documented
cases first on the identical Mega revision if available. Do not infer that a
different edition's counts are wrong just because they differ.

## Independent ChessBase cases

Run each with Include lines in search disabled unless intentionally testing it.

| Case | Look for | Or | Exclude | Mirror | First/Length/Last |
|---|---|---|---|---|---|
| Initial board | Pe2 | | | none | 1/1/1 |
| Horizontal axis | Bh7 | | | horizontal | 1/1/40 |
| Vertical axis | Bh7 | | | vertical | 1/1/40 |
| Or | Bc4 | Nf5 | | none | 1/1/40 |
| Window endpoint | Pe4 pe5 Nf3 | | | none | 1/1/1 and 1/1/2 |
| Castling | Kg1 | | | none | 1/1/5 and 1/1/10 |
| Black castling | kg8 | | | none | 1/1/10 |
| First behavior | Kg1 | | | none | 10/1/10 and 10/1/40 |
| Persistence | Bc4 | | | none | 1/2/10 and 1/3/10 |
| Exclusion only | | | Xd5 xd5 | none | 1/2/10 |
| Joker and exclusions | Xf3 | | Nf3 | vertical | 1/2/10 |
| Mixed orientation | Ke1 | | | vertical | 1/2/5 |

The mixed-orientation case should also be checked on a tiny controlled database
where a white king changes from e1 to d1 on its first move, with no other pieces
satisfying the predicate and no later qualifying positions. Set Length=2.
Distinguish an orientation that persists from a union of per-position matches.
Also include a controlled custom-start game with Black to move on move 10;
a zero-move record, an analysis record, and a variation-only hit. Record whether
the ChessBase dialog includes these records by default.

## Exact membership

Export or otherwise obtain ChessBase's independent result membership with a
verified mapping to physical cbvault IDs, not result-list row numbers or
renumbered copies. If only counts are obtainable, record that limitation;
counts are diagnostic evidence, not an exact membership pass.

Use the existing schema in [search.md](search.md#local-reference-manifest-private-only).
For ChessBase comparison, use `--records all --move-numbering relative` in each manifest query. These settings align record eligibility and numbering without restoring incorrect move-window behavior. Set the environment paths to the same licensed source files and execute:

```sh
export CBVAULT_TEST_DB_2CBH="$DB"
python3 scripts/query-private-acceptance.py --gate accountability --position-only \
  --manifest "$OUT/position-manifest.json" \
  --cli target/release/cbvault --report "$OUT/position-report.json"
```

A classic source may be supplied with CBVAULT_TEST_DB. The diagnostic supports
one or more independently mapped sources. It checks mapped/positioned modes
and available worker configurations, and reports missing/extra counts and
bounded ID samples. A position-only report is not the full release gate.

Investigate the Pe2 differences first: classify discrepant IDs as live games,
analysis, deleted/guiding text, custom setups, malformed initial boards,
corrupt move streams or mapping differences. Compare the original contributor
revision with the candidate to isolate the initial-board early-stop effect.
See [ADR-009](../openspec/adr/009-canonical-chess-search-semantics.md) for the
canonical search contract (`RecordScope`, `MoveNumbering`, exact bounded
`First..=Last`) and [search-validation.md](search-validation.md) for the
completed 11-case Mega Database 2026 validation report.

A release decision requires Gate A (100% exact parity against independent
`python-chess` replay), Gate B (`--gate accountability` binding exact streaming
SHA-256 fingerprints of ordered missing/extra IDs to mutually exclusive,
collectively exhaustive discrepancy evidence with `cbvault_defects == 0` and
`unexplained == 0`), public CI, and fresh paired performance measurements.
Preserve the contributor's original results as historical measurements.

## Automated local audit

Use a separate worktree for the contributor (pinned revision
`0c6e42642eb06809bb2a114f6fd81059f1573adc`). Build each executable independently,
and use its absolute path. Keep the database closed for edits throughout the
audit. The following outputs may include licensed game data and must stay local.

```sh
python3 -m venv "$OUT/position-venv"
"$OUT/position-venv/bin/pip" install -r scripts/requirements-position-audit.txt
PY="$OUT/position-venv/bin/python"
CANDIDATE="/absolute/candidate/target/release/cbvault"
CONTRIBUTOR="/absolute/contributor/target/release/cbvault"
"$PY" scripts/position-audit.py fixture --out "$OUT/controlled"
"$PY" scripts/position-audit.py collect --db "$DB" --candidate "$CANDIDATE" \
  --contributor "$CONTRIBUTOR" --case pe2-last1 --out "$OUT/pe2-initial"
```

Start with Pe2 before spending time on all eleven cases. The collector records
binary and source SHA-256 hashes, statistics, complete ordered IDs and exact
missing/extra lists. Native record counts exclude the reserved header slot 0.
It checks source file size and modification time after scanning. This is an
additional immutability check, not a replacement for keeping the DB closed.

Import controlled.pgn into **new scratch databases** in both ChessBase formats.
Use the unique CBV-audit-* Event tags for identity, not copied row numbers.
expected.json gives candidate semantics and alternative fixed-orientation
semantics independently evaluated with python-chess. The zero-move import may
be dropped by ChessBase: record that as an import limitation. Create analysis,
deleted and guiding-text records separately in the ChessBase GUI; PGN cannot
preserve these record kinds. Record all settings and observed memberships.
Do not claim that expected.json is actual ChessBase output.

For the real source, place one independently mapped sorted physical ID per line
in each ChessBase result file, named by case (for example pe2-last1.ids).
Do not copy result-list row numbers. Verify source identity and mapping against
a representative selection of original records. If there is no reliable
mapping, record counts only and keep the exact-membership gate blocked.

```sh
"$PY" scripts/position-audit.py collect --db "$DB" --candidate "$CANDIDATE" \
  --contributor "$CONTRIBUTOR" --chessbase-ids "$OUT/chessbase-ids" \
  --id-mapping "Describe the verified mapping method here" --out "$OUT/full-comparison"
"$PY" scripts/position-audit.py inspect --db "$DB" --candidate "$CANDIDATE" \
  --contributor "$CONTRIBUTOR" --case pe2-last1 --direction missing \
  --ids "$OUT/full-comparison/pe2-last1.vs-chessbase.missing.ids" \
  --out "$OUT/pe2-missing-inspection"
```

Repeat inspect for the extra ID file with --direction extra. Where possible,
export each disputed original game directly from ChessBase to a separate
<physical-id>.pgn file, in UTF-8, and rerun inspect into a new output directory
with --chessbase-pgn-dir pointing to those exports. evidence.jsonl contains
record-kind/deletion metadata, per-record search results from each revision,
independent replay witnesses of the exported PGN and a provisional classification.
Corruption, invalid PGN and absent independent exports are evidence gaps, not
proof of a false negative. Compare game identity before interpreting a decoder
discrepancy. Each pair of readable exports also receives an export_comparison containing
tag comparisons, mainline lengths, and the first divergent ply with both
FENs and moves. Counter-only, board-state, variant, move-encoding and
length differences are distinguished. A tag conflict or insufficient tags
requires source identity review before blaming either search implementation.
Legal en passant normalization avoids differences caused only by PGN
exporter conventions. Matching tags are only a plausibility check, not proof
of correct physical-ID mapping. A differing mainline takes precedence over
an apparent agreement in query membership.

Classifications require human adjudication; the script does not
automatically certify either search engine.

The public CI smoke tier runs a separate python-chess oracle on 512 verified
contiguous records per format. This independently tests fragment evaluation,
not decoding: its PGN is exported by the candidate. Independent ChessBase PGN
is needed for decoder adjudication. The controlled fixtures and their expected
results are published only as synthetic CI artifacts. The private collector
and inspection output must not be uploaded.

## Exact-position index cross-check

The downstream hash index stores distinct Polyglot keys and game IDs, not
fragment masks or ply ordinals. For disputed games, extract the exact witness
FEN from independent replay and query the existing index for that FEN. Compare
membership with a full exact-position replay, under the same mainline and record
eligibility policies. Verify full positions to rule out hash collisions and
remember that Polyglot includes turn, castling and en passant state but not
move counters. The witness need not represent every board satisfying a fragment.
An index derived from CBVault is not an independent decoder oracle, and complete
game indexing can exclude a game whose early fragment matched before corruption.
Never require a full Mega index rebuild to start this investigation.

## Merge gate

Public tests, including the paired benchmarks and cross-generation mapped and
positioned (`CBVAULT_NO_MMAP=1`) regression suites, run automatically in GitHub
CI. Canonical bounded `First..=Last` semantics are enforced everywhere per
[ADR-009](../openspec/adr/009-canonical-chess-search-semantics.md); do not
reintroduce commercial search bugs to imitate ChessBase's indexed quirks.
See [search-validation.md](search-validation.md) for the completed Gate A,
66-check Gate B, and paired benchmark results.

For an executable exact-key replay comparator (one unique source ID per line):

```sh
cargo build --locked --release -p cbvault --example exact_position_ids
FEN="independent witness FEN here"
target/release/examples/exact_position_ids "$DB" "$FEN" 4 "$OUT/exact-replay.ids" 2> "$OUT/exact-replay.json"
"$PY" scripts/position-audit.py compare --actual "$OUT/exact-replay.ids" \
  --reference "$OUT/exact-index.ids" --records SEARCHABLE_RECORD_COUNT \
  --out "$OUT/exact-comparison"
```

Export exact-index.ids using the downstream index lookup for the identical FEN,
as sorted unique original game IDs. Check the index manifest against the same
source snapshot. exact_position_ids reports replay failures separately; a
complete search with failures is not evidence of index completeness. Inspect
differing games and full boards, rather than treating key equality as collision-
free proof.

The public smoke gate additionally verifies the full pinned 25,000-game PGN
against three independent python-chess Polyglot-key memberships, in both
formats and both I/O modes, with one and four workers. It exercises the actual
collector and per-record inspector against public data. Equivalent public
native generations must agree on ordered fragment IDs, not just counts.
These tests do not establish licensed ChessBase parity.

The synthetic public negative controls replace one matching ID with one
nonmatching ID (equal total counts) and compare both identical and deliberately
altered PGN exports. These are explicitly test doubles, never actual ChessBase
results. They verify that an apparently correct count cannot hide missing and
extra memberships and that a differing decoded board is not attributed to
ChessBase search semantics.
