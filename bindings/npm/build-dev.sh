#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
target="${CARGO_TARGET_DIR:-target}"
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="${CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS:-} -C link-arg=--max-memory=268435456"
cargo +1.97.1 build --locked --release -p cbvault-wasm --target wasm32-unknown-unknown
test "$(wasm-bindgen --version)" = "wasm-bindgen 0.2.131"
wasm-bindgen --target web --out-dir bindings/npm/generated "$target/wasm32-unknown-unknown/release/cbvault_wasm.wasm"

python3 bindings/npm/verify-wasm-memory.py bindings/npm/generated/cbvault_wasm_bg.wasm
python3 bindings/npm/collect-notices.py
