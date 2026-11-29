#!/usr/bin/env bash
# Public checks plus optional private ChessBase gold validation.
# Reports stay outside the repository; no private artifacts are uploaded.
set -euo pipefail
cd "$(dirname "$0")/.."
report="${1:?Usage: scripts/final-acceptance.sh /absolute/private/report-dir [--private]}"
case "$report" in /*) ;; *) echo "Use an absolute report directory" >&2; exit 2;; esac
private="${2:-}"
if [[ -n "$private" && "$private" != --private ]]; then exit 2; fi
mkdir -p "$report"
export CARGO_INCREMENTAL=0
git rev-parse HEAD > "$report/commit.txt"
git status --porcelain > "$report/worktree.txt"
rustc --version > "$report/toolchain.txt"
run() { local name="$1"; shift; "$@" 2>&1 | tee "$report/$name.log"; }
run fmt cargo fmt --all -- --check
run clippy cargo clippy --locked --release --workspace --all-targets --all-features -- -D warnings
run tests cargo test --locked --release --workspace --lib --tests --examples --all-features -- --skip real
run doctests cargo test --locked --release --workspace --doc --all-features
run spec openspec validate audit-upstream-reader-parity --strict
run specs openspec validate --all --no-interactive
if [[ "$private" != --private ]]; then exit 0; fi
: "${CBVAULT_TEST_DB:?Set the private classic database stem/path}"
: "${CBVAULT_TEST_DB_2CBH:?Set the private native database stem/path}"
: "${CBVAULT_2CBH_GOLD_PGN:?Set the independent native gold PGN path}"
: "${CBVAULT_QUERY_GOLD_MANIFEST:?Set the absolute independent private ChessBase query manifest path}"
export CBVAULT_STRICT_GOLD_EXPECTED_GAMES=3410497
export CBVAULT_CLASSIC_GOLD_EXPECTED_GAMES=419385
run real cargo test --locked --release --workspace --all-features real
run build-cli cargo build --locked --release -p cbvault-cli
cli="${CARGO_TARGET_DIR:-target}/release/cbvault"
[[ -x "$cli" ]] || cli="$cli.exe"
fail=0
# Verify full counts, exact known diagnostics and parity across modes.
# Exceptions belong only to this private acceptance dataset, never the reader.
for mode in mapped positioned; do
    opts=()
    [[ "$mode" != positioned ]] || opts+=(--no-mmap)
    for threads in 1 4; do
        classic_exit=0
        "$cli" verify "$CBVAULT_TEST_DB" --threads "$threads" ${opts[@]+"${opts[@]}"} --limit-failures 100 --json > "$report/classic-$mode-$threads.json" 2> "$report/classic-$mode-$threads.err" || classic_exit=$?
        printf '%s\n' "$classic_exit" > "$report/classic-$mode-$threads.exit"
        native_exit=0
        "$cli" verify "$CBVAULT_TEST_DB_2CBH" --threads "$threads" ${opts[@]+"${opts[@]}"} --limit-failures 100 --json > "$report/native-$mode-$threads.json" 2> "$report/native-$mode-$threads.err" || native_exit=$?
        printf '%s\n' "$native_exit" > "$report/native-$mode-$threads.exit"
    done
done
python3 scripts/check-private-verification.py "$report" | tee "$report/verification-gate.log" || fail=1
# Classic gold now runs gigachess legal-move-tree + audited annotation
# verification and exits nonzero on any unexplained discrepancy or error.
run classic-gold cargo run --locked --release -p cbvault --example gold_pgn -- --cbh --out "$report/classic-gold.txt" || fail=1
export CBVAULT_STRICT_GOLD_DUMP_DIR="$report/native-diffs"
mkdir -p "$CBVAULT_STRICT_GOLD_DUMP_DIR"
run native-gold cargo run --locked --release -p cbvault --example strict_gold_2cbh || fail=1
run query-membership python3 scripts/query-private-acceptance.py --manifest "$CBVAULT_QUERY_GOLD_MANIFEST" --cli "$cli" --report "$report/query-membership.json" || fail=1
echo "Inspect classic-gold.txt and verification JSON; private acceptance requires explicit review. Query performance/resource acceptance remains a separate required gate."
exit "$fail"
