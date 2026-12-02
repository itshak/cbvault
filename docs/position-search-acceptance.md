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
Set the environment paths to the same licensed source files and execute:

```sh
export CBVAULT_TEST_DB_2CBH="$DB"
python3 scripts/query-private-acceptance.py --position-only \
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
Do not include analysis records by changing the public API until independent
ChessBase evidence establishes the intended eligibility. Strict move windows
are a separate library contract, not a ChessBase parity claim.

A release decision requires exact memberships or individually explained
differences, public CI, and fresh performance measurements. Preserve the
contributor's original results as historical measurements.
