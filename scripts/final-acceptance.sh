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
export CBVAULT_STRICT_GOLD_EXPECTED_GAMES=3410497
run real cargo test --locked --release --workspace --all-features real
run build-cli cargo build --locked --release -p cbvault-cli
cli="${CARGO_TARGET_DIR:-target}/release/cbvault"
[[ -x "$cli" ]] || cli="$cli.exe"
fail=0
# Known classic corrupt records are not silently waived. Keep the complete
# diagnostic reports; final approval requires independent source evidence.
for mode in mapped positioned; do
    opts=()
    [[ "$mode" != positioned ]] || opts+=(--no-mmap)
    for threads in 1 4; do
        "$cli" verify "$CBVAULT_TEST_DB" --threads "$threads" ${opts[@]+"${opts[@]}"} --limit-failures 100 --json > "$report/classic-$mode-$threads.json" 2> "$report/classic-$mode-$threads.err" || fail=1
        "$cli" verify "$CBVAULT_TEST_DB_2CBH" --threads "$threads" ${opts[@]+"${opts[@]}"} --limit-failures 100 --json > "$report/native-$mode-$threads.json" 2> "$report/native-$mode-$threads.err" || fail=1
    done
done
# Classic gold produces a report rather than a strict exit status; inspect all
# categories, including skipped records, instead of treating exit zero as pass.
run classic-gold cargo run --locked --release -p cbvault --example gold_pgn -- --cbh --out "$report/classic-gold.txt" || fail=1
export CBVAULT_STRICT_GOLD_DUMP_DIR="$report/native-diffs"
mkdir -p "$CBVAULT_STRICT_GOLD_DUMP_DIR"
run native-gold cargo run --locked --release -p cbvault --example strict_gold_2cbh || fail=1
echo "Inspect classic-gold.txt and verification JSON; private acceptance requires explicit review."
exit "$fail"
