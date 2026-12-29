#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
target="${CARGO_TARGET_DIR:-target}"
cargo +1.97.1 build --locked --release -p cbvault-wasm --target wasm32-unknown-unknown
test "$(wasm-bindgen --version)" = "wasm-bindgen 0.2.131"
wasm-bindgen --target web --out-dir bindings/npm/generated "$target/wasm32-unknown-unknown/release/cbvault_wasm.wasm"

python3 bindings/npm/collect-notices.py
